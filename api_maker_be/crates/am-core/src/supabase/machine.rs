//! What the engine of a project folder needs on its machine before it starts : its Redis and its PostgreSQL in Docker
//! when `config.toml` asks for them (`docker = true`), a fresh database prepared as `supabase start` prepares it, the
//! secrets of the engine. `api_maker_be project dev` does this before it serves the folder, and so does an
//! app which loads the engine into its own process (crate `am-library`) : both start the same engine.

pub mod vault_key;

use std::io::Write as _;
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use am_packed::{Packed, packed};
use am_supabase::config::Project;
use serde_json::json;

use super::{Context, cli, environment_of, read_settings};

/// The folder, made absolute.
///
/// # Errors
///
/// When the folder is not there.
pub fn absolute(folder: &Path) -> Result<PathBuf, String> {
    crate::files::canonical(folder)
        .map_err(|error| format!("{} : {error}. `api_maker_be project init` writes it.", folder.display()))
}

/// The context of the project of a folder : its settings, its keys, its database.
///
/// # Errors
///
/// When the folder or its settings can not be read.
pub fn context_of(folder: &Path) -> Result<Context, String> {
    let folder = absolute(folder)?;
    let environment = environment_of(&folder);
    Context::of_folder(&folder, &|name| environment.get(name).cloned())
}

/// The settings of the project of a folder, without its keys and its database.
///
/// # Errors
///
/// When they can not be read.
pub fn project_of(folder: &Path) -> Result<Project, String> {
    let environment = environment_of(folder);
    let (own, supabase) = read_settings(folder)?;
    Project::read(own.as_deref(), supabase.as_ref(), &|name| environment.get(name).cloned())
}

/// A runtime for what reaches the database, on the thread which asks.
fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|error| error.to_string())
}

/// The settings the engine of a folder runs with, as defaults of its environment : its Redis and its PostgreSQL started
/// in Docker first when the settings ask for them, a fresh database prepared, its secrets made the first time. What is
/// done is said to `say`, a line at a time.
///
/// # Errors
///
/// When the settings can not be read, the project has no Redis, or a container can not be started.
pub fn engine_defaults(folder: &Path, say: &mut dyn FnMut(&str)) -> Result<Vec<(String, String)>, String> {
    let folder = absolute(folder)?;
    let environment = environment_of(&folder);
    let project = project_of(&folder)?;
    let redis = match (&project.redis_url, &project.redis_docker) {
        (Some(url), _) => cli::redis_setting(url).ok_or_else(|| format!("[redis] url is no redis:// URL : {url}"))?,
        (None, Some(docker)) => {
            ensure_redis_container(&project.name, docker)?;
            redis_in_docker(docker.port, address_of_redis(&project.name).as_deref())
        }
        (None, None) => match environment.get("am__redisInternal") {
            Some(setting) => setting.clone(),
            None => {
                return Err("No Redis : set [redis] url = \"env(REDIS_URL)\" with REDIS_URL=redis://127.0.0.1:6379, or [redis] docker = true \
                            (docker run -d -p 127.0.0.1:6379:6379 redis:7-alpine)."
                    .to_owned());
            }
        },
    };
    if project.db_url.is_none()
        && let Some(docker) = &project.db_docker
        && ensure_database_container_said(&folder, &project, docker, say)?
    {
        prepare_fresh_database_said(&folder, &Fresh::default(), say)?;
    }
    let secrets = cli::engine_secrets(&folder).map_err(|error| format!("{}/data : {error}", folder.display()))?;
    Ok(cli::engine_settings(&folder, &project, &redis, &secrets))
}

/// Starts a container when it does not run : the one made before, else a new one (`create` : what `docker create` is
/// told), prepared before its first start.
fn ensure_container(
    name: &str,
    create: &[String],
    prepare: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), String> {
    let start = || {
        let started =
            std::process::Command::new("docker").args(["start", name]).stdout(std::process::Stdio::null()).status();
        match started {
            Ok(status) if status.success() => Ok(()),
            _ => Err(format!("docker start {name} failed")),
        }
    };
    let running = std::process::Command::new("docker").args(["inspect", "-f", "{{.State.Running}}", name]).output();
    match running {
        Ok(output) if output.status.success() && String::from_utf8_lossy(&output.stdout).trim() == "true" => {
            return Ok(());
        }
        Ok(output) if output.status.success() => return start(),
        Ok(_) => {}
        Err(error) => return Err(format!("Docker is needed for {name} : {error}")),
    }
    // `docker create` prints the id of the container : nothing a person (or `--progress=json`) reads.
    let made = std::process::Command::new("docker")
        .arg("create")
        .args(create)
        .stdout(std::process::Stdio::null())
        .status()
        .map_err(|error| format!("docker create : {error}"))?;
    if !made.success() {
        return Err(format!("docker create {} failed", create.join(" ")));
    }
    prepare(name).and_then(|()| start()).inspect_err(|_| {
        // Not left behind half made : the next start makes it again, with the settings of that moment.
        let _ = std::process::Command::new("docker").args(["rm", "-f", name]).output();
    })
}

/// The setting of the Redis of a project in Docker. `beside` : the address of its container, for the sandboxes the code of
/// the account runs in.
#[must_use]
pub fn redis_in_docker(port: u16, beside: Option<&str>) -> String {
    let mut node = json!({ "host": "127.0.0.1", "port": port, "pass": "" });
    if let Some(address) = beside {
        node["sandboxHost"] = json!(address);
        node["sandboxPort"] = json!(6379);
    }
    json!({ "nodes": [node] }).to_string()
}

/// The address of the container of the Redis of a project on the network of the containers, on Linux : its port is open on
/// 127.0.0.1 of this machine alone, which a container does not reach there (it does on Docker Desktop and OrbStack). A
/// sandbox is a container beside it, and needs no rule of a firewall for it.
fn address_of_redis(project: &str) -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let asked = std::process::Command::new("docker")
        .args(["inspect", "-f", "{{range .NetworkSettings.Networks}}{{.IPAddress}} {{end}}"])
        .arg(format!("am-redis-{project}"))
        .output()
        .ok()?;
    let said = String::from_utf8_lossy(&asked.stdout);
    said.split_whitespace().next().filter(|address| address.parse::<std::net::IpAddr>().is_ok()).map(str::to_owned)
}

fn ensure_redis_container(project: &str, docker: &am_supabase::config::DockerRedis) -> Result<(), String> {
    let name = format!("am-redis-{project}");
    let create: Vec<String> = [
        "--name",
        &name,
        "--label",
        &format!("api-maker.project={project}"),
        "-p",
        &format!("127.0.0.1:{}:6379", docker.port),
        &docker.image,
    ]
    .iter()
    .map(|part| (*part).to_owned())
    .collect();
    ensure_container(&name, &create, |_| Ok(()))?;
    wait_for_port(docker.port, Duration::from_secs(20))
        .map_err(|()| format!("Redis of {name} does not answer on 127.0.0.1:{}", docker.port))
}

/// The Supabase baseline : what Supabase's own services make in a fresh database (`auth`, `storage`, `realtime`).
static SUPABASE_BASELINE: Packed = packed!("src/supabase/machine/supabase_baseline.sql");

/// The baseline for a PostgreSQL of this version (`server_version_num`). It was taken from PostgreSQL 17 : an older one,
/// as a project of `[db] major_version = 15` runs, knows neither `transaction_timeout` nor the right `MAINTAIN`.
fn baseline_for(version: u32) -> std::borrow::Cow<'static, str> {
    let baseline = SUPABASE_BASELINE.text();
    if version >= 170_000 {
        return baseline;
    }
    baseline.replace("\nSET transaction_timeout = 0;", "").replace(",MAINTAIN", "").into()
}

/// What `docker create` is told of the PostgreSQL of a project. `linux` : Docker gives a container no name for its machine
/// there unless it is asked (`host.docker.internal`, as the Supabase CLI asks). A function of the database which calls the
/// project (pg_net) finds the engine by that name.
#[must_use]
pub fn database_container(project: &str, docker: &am_supabase::config::DockerDatabase, linux: bool) -> Vec<String> {
    let mut create: Vec<String> = [
        "--name",
        &format!("am-db-{project}"),
        "--label",
        &format!("api-maker.project={project}"),
        "-e",
        "POSTGRES_PASSWORD=postgres",
        "-p",
        &format!("127.0.0.1:{}:5432", docker.port),
        "-v",
        &format!("{}:/var/lib/postgresql/data", docker.volume),
    ]
    .iter()
    .map(|part| (*part).to_owned())
    .collect();
    if linux {
        create.extend(["--add-host", "host.docker.internal:host-gateway"].map(str::to_owned));
    }
    create.push(docker.image.clone());
    // Supabase's image starts with its own settings (`-D /etc/postgresql` : logical replication, pg_cron and pg_net
    // loaded) ; another PostgreSQL is told to replicate logically, for Realtime.
    if !docker.image.contains("supabase/postgres") {
        create.extend(["postgres", "-c", "wal_level=logical"].map(str::to_owned));
    }
    create
}

/// Starts the PostgreSQL of the project in Docker when it does not run : whether it is fresh, the Supabase baseline
/// applied to it now (a database a Supabase project used already has it). What is done is said to `say`.
///
/// # Errors
///
/// When Docker can not start it, or it does not answer in time.
pub fn ensure_database_container_said(
    folder: &Path,
    project: &Project,
    docker: &am_supabase::config::DockerDatabase,
    say: &mut dyn FnMut(&str),
) -> Result<bool, String> {
    let name = format!("am-db-{}", project.name);
    let create = database_container(&project.name, docker, cfg!(target_os = "linux"));
    let key = vault_key::is_for(&docker.image)
        .then(|| vault_key::of_project(folder, project, &name, &docker.volume))
        .transpose()?;
    ensure_container(&name, &create, |container| key.map_or(Ok(()), |key| vault_key::put(container, &key)))?;
    // Docker's proxy takes connections on the port before PostgreSQL listens : PostgreSQL itself is asked, on TCP inside
    // the container (during its first start the image runs its scripts on a server which listens on no TCP port).
    let began = Instant::now();
    loop {
        let ready = std::process::Command::new("docker")
            .args(["exec", &name, "pg_isready", "-U", "postgres", "-h", "127.0.0.1", "-q"])
            .status()
            .is_ok_and(|status| status.success());
        if ready {
            break;
        }
        if began.elapsed() > Duration::from_secs(120) {
            return Err(format!("PostgreSQL of {name} did not start in 120 s : docker logs {name}"));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    wait_for_port(docker.port, Duration::from_secs(30))
        .map_err(|()| format!("PostgreSQL of {name} does not answer on 127.0.0.1:{}", docker.port))?;
    // The image ran its own scripts before it listened on TCP : what they made is there now. psql asks over TCP too, inside
    // the container : every image of Supabase trusts who comes from there, the older ones want a password on the socket.
    let asked = std::process::Command::new("docker")
        .args([
            "exec",
            &name,
            "psql",
            "-h",
            "127.0.0.1",
            "-U",
            "supabase_admin",
            "-d",
            "postgres",
            "-At",
            "-c",
            "SELECT to_regclass('auth.identities') IS NULL, current_setting('server_version_num')",
        ])
        .output()
        .map_err(|error| format!("docker exec {name} : {error}"))?;
    if !asked.status.success() {
        return Err(format!("{name} : {}", String::from_utf8_lossy(&asked.stderr).trim()));
    }
    let answer = String::from_utf8_lossy(&asked.stdout);
    let Some(version) = answer.trim().strip_prefix("t|") else {
        return Ok(false);
    };
    let baseline = baseline_for(version.parse().map_err(|_| format!("{name} : its version is {version}"))?);
    say(&format!("Applying the Supabase baseline to {name}…"));
    let settings = super::importer::token_settings(folder, project)?;
    if settings.is_some() {
        say(
            "The SQL of the project reads app.settings.jwt_secret or app.settings.jwt_exp : both are set on the database.",
        );
    }
    let mut psql = std::process::Command::new("docker")
        .args(["exec", "-i", &name, "psql", "-h", "127.0.0.1", "-U", "supabase_admin", "-d", "postgres"])
        .args(["-v", "ON_ERROR_STOP=1", "-q"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|error| format!("docker exec {name} psql : {error}"))?;
    if let Some(mut input) = psql.stdin.take() {
        let whole = format!("{baseline}\n{}\n", settings.unwrap_or_default());
        input.write_all(whole.as_bytes()).map_err(|error| error.to_string())?;
    }
    let done = psql.wait_with_output().map_err(|error| error.to_string())?;
    if !done.status.success() {
        return Err(format!(
            "the Supabase baseline could not be applied to {name} : {}",
            String::from_utf8_lossy(&done.stderr).trim()
        ));
    }
    Ok(true)
}

/// What a fresh database gets : everything, unless `supabase db reset` was asked for less.
#[derive(Debug, Clone, Default)]
pub struct Fresh {
    /// Its migrations up to this version only (`--version`).
    pub last: Option<String>,
    /// No seed (`--no-seed`).
    pub without_seed: bool,
    /// These files in the place of `[db.seed] sql_paths` (`--sql-paths`).
    pub seeds: Vec<String>,
}

/// A fresh database : what the settings set before the migrations ([`super::importer::prepare`]), the migrations of the
/// project, then its seed, as `supabase start` does the first time. What is done is said to `say`.
///
/// # Errors
///
/// When a step fails : what failed.
pub fn prepare_fresh_database_said(folder: &Path, fresh: &Fresh, say: &mut dyn FnMut(&str)) -> Result<(), String> {
    let mut context = context_of(folder)?;
    if !fresh.seeds.is_empty() {
        context.project.seed_enabled = true;
        context.project.seed_paths.clone_from(&fresh.seeds);
    }
    let rt = runtime()?;
    for line in rt.block_on(super::importer::prepare(&context))? {
        say(&line);
    }
    // (`[db.migrations] enabled = false` leaves them to a person, as for `supabase start`.)
    let are_applied = context.project.flag("db.migrations.enabled") != Some(false);
    let applied = if are_applied {
        rt.block_on(super::importer::migration_up_to(&context, fresh.last.as_deref()))?
    } else {
        Vec::new()
    };
    for version in &applied {
        say(&format!("Applied migration {version}"));
    }
    if fresh.without_seed {
        return Ok(());
    }
    let seeded = rt.block_on(super::importer::seed(&context))?;
    for warning in &seeded.warnings {
        say(&format!("WARNING: {warning} ([db.seed] sql_paths)"));
    }
    for (file, statements) in &seeded.files {
        say(&format!("Seeded the database from {file} ({statements} statements)."));
    }
    if !context.project.seed_enabled {
        say("No seed : [db.seed] enabled = false.");
    }
    Ok(())
}

/// Waits until something listens on a port of 127.0.0.1.
///
/// # Errors
///
/// When nothing does within `patience`.
fn wait_for_port(port: u16, patience: Duration) -> Result<(), ()> {
    let began = Instant::now();
    while began.elapsed() < patience {
        if TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_millis(500)).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    Err(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_baseline_is_said_in_the_words_of_an_older_postgresql() {
        for word in ["transaction_timeout", "MAINTAIN"] {
            assert!(super::baseline_for(170_012).contains(word));
            assert!(!super::baseline_for(150_019).contains(word), "{word} came with PostgreSQL 17");
        }
        let (newer, older) = (super::baseline_for(170_012), super::baseline_for(150_019));
        assert_eq!(newer.matches("GRANT ").count(), older.matches("GRANT ").count(), "the same rights");
    }
}
