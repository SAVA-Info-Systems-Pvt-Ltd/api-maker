//! `api_maker_be project <verb>` : the commands of a project folder (`api_maker/`), and the ones made for Supabase
//! projects (`api_maker_be project supabase <verb>`). The npm `api-maker` passes its verbs here, so every language
//! gets the same commands.
//!
//! The engine of a folder runs once : `dev` in the foreground, `start` in the background (its log in
//! `.run/engine.log`). A running engine describes itself in `.run/engine.json` ; `attach` finds it (it answers on its
//! port), or starts one and waits for it. Exit codes : 0 done, 1 a check failed, 2 the command could not be done.

mod supabase_migrate;
mod vault_key;

use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use am_core::supabase::{Context, cli, environment_of, read_settings};
use am_supabase::config::Project;
use serde_json::{Value, json};

const HELP: &str = "\
api_maker_be project <verb> [--dir=<api_maker folder>]

API Maker's own verbs :
  init [--force]                 Write api_maker/ : config.toml, .gitignore, AGENTS.md (the ports of the settings of
                                 ../supabase/ kept).
  dev                            Run the engine of the project in the foreground.
  start                          Run it in the background (its log in .run/engine.log), and wait until it answers.
  attach [--json]                The running engine of the folder, else start one : prints .run/engine.json.
  stop                           Stop it.
  status [-o pretty|env|json]    URLs, keys and the process, with API Maker's names.
  logs [--lines=N]               The end of the engine's log.
  doctor                         The folder, the database, Redis, the ports, Deno, how mails and SMS go out, Docker.
  hook new send-sms|send-email [--provider=<name>]
                                 An Edge Function which sends the codes of Auth with your own provider, its hook
                                 switched on in config.toml. SMS : twilio, messagebird, vonage, textlocal, http.
                                 Mail : resend, sendgrid, postmark, smtp, http. Without it, the mail catcher keeps every
                                 mail and SMS on your machine. Run it again on a server : the code brought the function,
                                 its secret is made there.
  hook list                      The hooks of Auth which are on, and why one can not be called.

Supabase verbs (put `npx api-maker` in front of a Supabase command) :
  supabase status [-o pretty|env|json]       With the names `supabase status` prints.
  supabase gen types typescript [--schema=public,…]   The Database type, as `supabase gen types typescript`.
  supabase start | stop                       As start and stop.
  supabase init                               init, then api_maker/ written from ../supabase/ (import --convert-only).
  supabase import [--plan [-o json]] [--db=copy|fresh|url] [--start] …
                                              The whole move : a restore point (the commit of the code, an archive of
                                              Supabase's database), Supabase's containers stopped (--stop-supabase),
                                              api_maker/ written from ../supabase/, API Maker's own copy of the
                                              database, the files of Storage, api_maker/ committed on a branch
                                              (--branch=<name>), the engine started. Run again, it brings api_maker/
                                              up to date and keeps the copy of the database (--copy-again copies again).
                                              --plan says what it would do and what to answer first.
                                              --convert-only : only api_maker/ written from ../supabase/ (no restore
                                              point, no database) ; --dry-run : its report, nothing written.
                                              Options : --commit=<message> [--commit-branch=<name>], --git-init,
                                              --no-git, --db-image=<image>, --db-port=N, --db-url=<url>,
                                              --redis=docker|url, --redis-port=N, --redis-url=<url>, --api-port=N,
                                              --panel-port=N, --no-archive, --copy-again, --no-storage,
                                              --progress=json (one JSON object a line).
  supabase migrate …                          The same as supabase import.
  supabase restore [--list [-o json]] [--id=<id>] [--database] [--delete-copy] [--start-supabase]
                                              Back to a restore point : the engine and API Maker's containers stopped,
                                              the code at its commit (what was committed since kept on a branch),
                                              api_maker/ moved into the restore point, Supabase's database put back
                                              from its archive (--database). --delete=<id> deletes a restore point.
  supabase migration new <name> | list | up   Migrations of migrations/ and ../supabase/migrations (up : apply the new ones).
  supabase functions new <name> | list | serve
  supabase secrets set NAME=VALUE … [--env-file=<file>]   Secrets of the Edge Functions, in edge_functions/.env
                                              (yours only, never committed) : read within seconds.
  supabase secrets list [-o json]             Their names and SHA-256 digests, never a value.
  supabase secrets unset NAME …
  supabase storage pull --from=<url> [--key=<secret key>] [--bucket=a,b] [--force] [--dry-run] [--parallel=4]
                                              The bytes of Storage's files, from the Supabase project : the database
                                              came with their rows only. Kept under the versions of the rows. The key :
                                              --key, else SUPABASE_SECRET_KEY or SUPABASE_SERVICE_ROLE_KEY.
  supabase doctor                             What ../supabase uses, and how each finding is fixed.

--dir : the api_maker folder ; by default ./api_maker (or the current folder when it holds config.toml).
";

/// The options which take no value : `--plan supabase` is never the value `supabase` of `--plan`.
const FLAGS: [&str; 20] = [
    "json",
    "force",
    "dry-run",
    "local",
    "linked",
    "debug",
    "plan",
    "start",
    "stop-supabase",
    "git-init",
    "no-git",
    "no-archive",
    "copy-again",
    "no-storage",
    "list",
    "database",
    "delete-copy",
    "start-supabase",
    "yes",
    "convert-only",
];

/// How long `start` waits for the engine to answer.
const START_PATIENCE: Duration = Duration::from_secs(180);
/// How long `stop` waits for the engine to go.
const STOP_PATIENCE: Duration = Duration::from_secs(30);

/// Runs a verb ; what is said goes to the standard output, errors to the standard error.
pub(crate) fn command(args: &[String]) -> ExitCode {
    let options = Options::parse(args);
    let verbs: Vec<&str> = options.verbs.iter().map(String::as_str).collect();
    let done = match verbs.as_slice() {
        [] | ["help" | "--help" | "-h"] | ["supabase", "help" | "--help" | "-h"] | ["supabase"] => {
            out(HELP);
            Ok(())
        }
        ["init"] => init(&options, false),
        ["dev"] | ["supabase", "functions", "serve"] => return dev(&options),
        ["start"] | ["supabase", "start"] => start(&options).map(|running| say_running(&running, &options)),
        ["attach"] => attach(&options).map(|running| say_running(&running, &options)),
        ["stop"] | ["supabase", "stop"] => stop(&options),
        ["status"] => status(&options, false),
        ["logs"] => logs(&options),
        ["doctor"] => doctor(&options, false),
        ["supabase", "doctor"] => doctor(&options, true),
        ["hook" | "hooks", "new", name] => hook_new(&options, name),
        ["hook" | "hooks"] | ["hook" | "hooks", "list"] => hooks_list(&options),
        ["supabase", "status"] => status(&options, true),
        ["supabase", "gen", "types", "typescript" | "ts"] | ["supabase", "gen", "types"] => gen_types(&options),
        ["supabase", "init"] => init(&options, true).and_then(|()| convert(&options)),
        // `import` and `migrate` are one verb : the whole move. Only the converter : `--convert-only` (or `--dry-run`).
        ["supabase", "import" | "migrate"] if options.flag("convert-only") || options.flag("dry-run") => {
            convert(&options)
        }
        ["supabase", "import" | "migrate"] => supabase_migrate::migrate(&options),
        ["supabase", "restore"] => supabase_migrate::restore(&options),
        ["supabase", "migration", "up"] => migration_up(&options),
        ["supabase", "migration", "new", name] => migration_new(&options, name),
        ["supabase", "migration", "list"] => migration_list(&options),
        ["supabase", "functions", "new", name] => function_new(&options, name),
        ["supabase", "functions", "list"] => functions_list(&options),
        ["supabase", "secrets", "set", given @ ..] => secrets_set(&options, given),
        ["supabase", "secrets", "list"] => secrets_list(&options),
        ["supabase", "secrets", "unset", names @ ..] => secrets_unset(&options, names),
        ["supabase", "storage", "pull"] => storage_pull(&options),
        ["supabase", ..] => Err(Failure::Usage(format!(
            "`supabase {}` is not done by API Maker. The nearest : `npx api-maker supabase --help` lists what is.",
            options.verbs[1..].join(" ")
        ))),
        _ => Err(Failure::Usage(format!(
            "Unknown verb `{}` : `api_maker_be project --help` lists them.",
            options.verbs.join(" ")
        ))),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Check(said)) => {
            err(&format!("{said}\n"));
            ExitCode::from(1)
        }
        Err(Failure::Usage(said)) => {
            err(&format!("{said}\n"));
            ExitCode::from(2)
        }
    }
}

/// Writes to the standard output : what a person or a script asked for.
fn out(text: &str) {
    let _ = std::io::stdout().write_all(text.as_bytes());
}

/// Writes to the standard error : what went wrong.
fn err(text: &str) {
    let _ = std::io::stderr().write_all(text.as_bytes());
}

/// Why a verb failed : a check which found problems (1), or the verb could not be done (2).
enum Failure {
    Check(String),
    Usage(String),
}

impl From<String> for Failure {
    fn from(said: String) -> Self {
        Self::Usage(said)
    }
}

/// The arguments : the verbs, and the options (`--name=value`, `--name value`, `-o value`).
#[derive(Debug, Default)]
struct Options {
    verbs: Vec<String>,
    named: Vec<(String, String)>,
}

impl Options {
    fn parse(args: &[String]) -> Self {
        let mut options = Self::default();
        let mut given = args.iter().peekable();
        while let Some(argument) = given.next() {
            if let Some(option) = argument.strip_prefix("--") {
                match option.split_once('=') {
                    Some((name, value)) => options.named.push((name.to_owned(), value.to_owned())),
                    // `--schema public,reporting` : a value follows, unless the option is a flag.
                    None if !FLAGS.contains(&option) && given.peek().is_some_and(|next| !next.starts_with('-')) => {
                        let value = given.next().cloned().unwrap_or_default();
                        options.named.push((option.to_owned(), value));
                    }
                    None => options.named.push((option.to_owned(), "true".to_owned())),
                }
            } else if let Some(short) = argument.strip_prefix('-').filter(|short| short.len() == 1) {
                let name = match short {
                    "o" => "output",
                    "s" => "schema",
                    other => other,
                };
                let value = given.next().cloned().unwrap_or_default();
                options.named.push((name.to_owned(), value));
            } else {
                options.verbs.push(argument.clone());
            }
        }
        options
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.named.iter().rev().find(|(found, _)| found == name).map(|(_, value)| value.as_str())
    }

    fn all(&self, name: &str) -> Vec<String> {
        self.named
            .iter()
            .filter(|(found, _)| found == name)
            .flat_map(|(_, value)| value.split(',').map(|part| part.trim().to_owned()))
            .filter(|part| !part.is_empty())
            .collect()
    }

    fn flag(&self, name: &str) -> bool {
        self.get(name).is_some_and(|value| value != "false")
    }

    /// The api_maker folder : `--dir`, else `./api_maker`, else the current folder when it holds `config.toml`.
    fn folder(&self) -> PathBuf {
        if let Some(dir) = self.get("dir").or_else(|| self.get("workdir")) {
            return PathBuf::from(dir);
        }
        let here = std::env::current_dir().unwrap_or_default();
        if here.join("config.toml").is_file()
            && !here.join("api_maker").is_dir()
            && here.file_name().is_some_and(|name| name == "api_maker")
        {
            return here;
        }
        here.join("api_maker")
    }
}

/// The folder, made absolute.
fn absolute(folder: &Path) -> Result<PathBuf, String> {
    am_core::files::canonical(folder)
        .map_err(|error| format!("{} : {error}. `api_maker_be project init` writes it.", folder.display()))
}

/// The context of the project of a folder : its settings, its keys, its database.
fn context_of(folder: &Path) -> Result<Context, String> {
    let folder = absolute(folder)?;
    let environment = environment_of(&folder);
    Context::of_folder(&folder, &|name| environment.get(name).cloned())
}

/// A runtime for what reaches the database.
fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|error| error.to_string())
}

// ───────────────────────────────────────────── init

fn init(options: &Options, supabase: bool) -> Result<(), Failure> {
    let folder = options.folder();
    let config = folder.join("config.toml");
    if config.is_file() && !options.flag("force") {
        out(&format!("{} is there already : nothing written (--force writes it again).\n", config.display()));
        return Ok(());
    }
    std::fs::create_dir_all(&folder).map_err(|error| format!("{} : {error}", folder.display()))?;
    let (_, settings) = read_settings(&folder)?;
    let environment = environment_of(&folder);
    let from = match &settings {
        Some(settings) => Some(Project::read(None, Some(settings), &|name| environment.get(name).cloned())?),
        None if supabase => {
            return Err(Failure::Usage(format!(
                "{} has no ../supabase/config.jsonc and no ../supabase/config.toml : `supabase init` of the Supabase \
                 CLI makes one.",
                folder.display()
            )));
        }
        None => None,
    };
    let name = from.as_ref().map(|project| project.name.clone()).unwrap_or_else(|| {
        am_core::files::canonical(&folder)
            .ok()
            .and_then(|path| path.parent().and_then(Path::file_name).map(|name| name.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "api-maker".to_owned())
    });
    let written = [
        ("config.toml", cli::config_toml(&name, from.as_ref())),
        (".gitignore", cli::GITIGNORE.to_owned()),
        ("AGENTS.md", cli::AGENTS_MD.to_owned()),
    ];
    for (file, text) in written {
        let path = folder.join(file);
        if path.is_file() && file != "config.toml" && !options.flag("force") {
            continue;
        }
        std::fs::write(&path, text).map_err(|error| format!("{} : {error}", path.display()))?;
        out(&format!("wrote {}\n", path.display()));
    }
    Ok(())
}

// ───────────────────────────────────────────── dev, start, attach, stop

/// The settings the engine of a folder runs with, as defaults of its environment.
fn engine_defaults(folder: &Path) -> Result<Vec<(String, String)>, String> {
    let folder = absolute(folder)?;
    let environment = environment_of(&folder);
    let (own, supabase) = read_settings(&folder)?;
    let project = Project::read(own.as_deref(), supabase.as_ref(), &|name| environment.get(name).cloned())?;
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
        && ensure_database_container(&folder, &project, docker)?
    {
        prepare_fresh_database(&folder)?;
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
fn redis_in_docker(port: u16, beside: Option<&str>) -> String {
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
const SUPABASE_BASELINE: &str = include_str!("supabase_baseline.sql");

/// Starts the PostgreSQL of the project in Docker when it does not run : whether it is fresh, the Supabase baseline
/// applied to it now (a database a Supabase project used already has it).
fn ensure_database_container(
    folder: &Path,
    project: &Project,
    docker: &am_supabase::config::DockerDatabase,
) -> Result<bool, String> {
    ensure_database_container_said(folder, project, docker, &mut |line| out(&format!("{line}\n")))
}

/// What `docker create` is told of the PostgreSQL of a project. `linux` : Docker gives a container no name for its machine
/// there unless it is asked (`host.docker.internal`, as the Supabase CLI asks). A function of the database which calls the
/// project (pg_net) finds the engine by that name.
fn database_container(project: &str, docker: &am_supabase::config::DockerDatabase, linux: bool) -> Vec<String> {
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

/// [`ensure_database_container`], what it does said to `say`.
fn ensure_database_container_said(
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
    // The image ran its own scripts before it listened on TCP : what they made is there now.
    let asked = std::process::Command::new("docker")
        .args([
            "exec",
            &name,
            "psql",
            "-U",
            "supabase_admin",
            "-d",
            "postgres",
            "-At",
            "-c",
            "SELECT to_regclass('auth.identities') IS NULL",
        ])
        .output()
        .map_err(|error| format!("docker exec {name} : {error}"))?;
    if !asked.status.success() {
        return Err(format!("{name} : {}", String::from_utf8_lossy(&asked.stderr).trim()));
    }
    if String::from_utf8_lossy(&asked.stdout).trim() != "t" {
        return Ok(false);
    }
    say(&format!("Applying the Supabase baseline to {name}…"));
    let mut psql = std::process::Command::new("docker")
        .args(["exec", "-i", &name, "psql", "-U", "supabase_admin", "-d", "postgres", "-v", "ON_ERROR_STOP=1", "-q"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|error| format!("docker exec {name} psql : {error}"))?;
    if let Some(mut input) = psql.stdin.take() {
        input.write_all(SUPABASE_BASELINE.as_bytes()).map_err(|error| error.to_string())?;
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

/// A fresh database : what the settings set before the migrations ([`am_core::supabase::importer::prepare`]), the
/// migrations of the project, then its seed, as `supabase start` does the first time.
fn prepare_fresh_database(folder: &Path) -> Result<(), String> {
    prepare_fresh_database_said(folder, &mut |line| out(&format!("{line}\n")))
}

/// [`prepare_fresh_database`], what it does said to `say`.
fn prepare_fresh_database_said(folder: &Path, say: &mut dyn FnMut(&str)) -> Result<(), String> {
    let context = context_of(folder)?;
    let rt = runtime()?;
    for line in rt.block_on(am_core::supabase::importer::prepare(&context))? {
        say(&line);
    }
    let applied = rt.block_on(am_core::supabase::importer::migration_up(&context))?;
    for version in &applied {
        say(&format!("Applied migration {version}"));
    }
    let seeded = rt.block_on(am_core::supabase::importer::seed(&context))?;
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

/// `dev` : the engine of the folder, in this process.
fn dev(options: &Options) -> ExitCode {
    let folder = options.folder();
    let defaults = match engine_defaults(&folder) {
        Ok(defaults) => defaults,
        Err(said) => {
            err(&format!("{said}\n"));
            return ExitCode::from(2);
        }
    };
    let root = am_core::files::canonical(&folder).unwrap_or(folder).join("data");
    if let Err(error) = std::fs::create_dir_all(&root) {
        err(&format!("{} : {error}\n", root.display()));
        return ExitCode::from(2);
    }
    let huge_pages = crate::huge_pages_off();
    crate::init_logging();
    if let Err(error) = huge_pages {
        tracing::warn!(%error, "transparent huge pages could not be turned off : the process may hold more memory");
    }
    crate::serve_program(vec![format!("--appRoot={}", root.display())], defaults, false)
}

/// Whether an engine answers on an address (`http://127.0.0.1:54321`) : its `/ping`.
fn answers(api: &str) -> bool {
    let Some(address) = api.strip_prefix("http://").map(|rest| rest.trim_end_matches('/')) else { return false };
    let Ok(mut addresses) = std::net::ToSocketAddrs::to_socket_addrs(address) else { return false };
    let Some(address) = addresses.next() else { return false };
    let Ok(mut stream) = TcpStream::connect_timeout(&address, Duration::from_secs(2)) else { return false };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    if stream.write_all(b"GET /ping HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").is_err() {
        return false;
    }
    let mut head = [0_u8; 12];
    stream.read_exact(&mut head).is_ok() && head.starts_with(b"HTTP/1.1 200")
}

/// The running engine of a folder, when there is one : `engine.json`, and the engine answers where it says.
fn running(folder: &Path) -> Option<Value> {
    let described = cli::read_engine_json(folder)?;
    answers(described.get("api")?.as_str()?).then_some(described)
}

/// `start` : the engine in the background, once : a lock keeps two starts of one folder from both starting one.
fn start(options: &Options) -> Result<Value, Failure> {
    let folder = absolute(&options.folder())?;
    if let Some(described) = running(&folder) {
        return Ok(described);
    }
    let run = folder.join(".run");
    std::fs::create_dir_all(&run).map_err(|error| format!("{} : {error}", run.display()))?;
    let lock = run.join("engine.lock");
    let held = std::fs::OpenOptions::new().write(true).create_new(true).open(&lock);
    let Ok(mut held) = held else {
        // Another start of this folder runs : its engine is waited for.
        return wait_for_engine(&folder, None).map_err(|said| {
            Failure::Usage(format!("{said} (another start holds {} : remove it when no start runs)", lock.display()))
        });
    };
    let _ = writeln!(held, "{}", std::process::id());
    let started = spawn_engine(&folder).and_then(|mut child| wait_for_engine(&folder, Some(&mut child)));
    let _ = std::fs::remove_file(&lock);
    started.map_err(Failure::Usage)
}

/// Starts `project dev` of the folder as a process of its own, its output in `.run/engine.log`.
fn spawn_engine(folder: &Path) -> Result<std::process::Child, String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let log_path = folder.join(".run").join("engine.log");
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map_err(|error| format!("{} : {error}", log_path.display()))?;
    let errors = log.try_clone().map_err(|error| error.to_string())?;
    // The engine of the folder before : its description goes, the new one is waited for.
    let _ = std::fs::remove_file(cli::engine_json_path(folder));
    let mut command = std::process::Command::new(program);
    command
        .args(["project", "dev", &format!("--dir={}", folder.display())])
        .stdin(std::process::Stdio::null())
        .stdout(log)
        .stderr(errors);
    // Its own group : the end of the terminal which started it does not end it.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        command.process_group(0);
    }
    command.spawn().map_err(|error| format!("the engine could not be started : {error}"))
}

/// Waits until the engine of the folder describes itself and answers. `child` : the engine this command started, which
/// may end before it answers (its log then says why).
fn wait_for_engine(folder: &Path, mut child: Option<&mut std::process::Child>) -> Result<Value, String> {
    let began = Instant::now();
    let pid = child.as_ref().map(|child| child.id());
    while began.elapsed() < START_PATIENCE {
        if let Some(described) = running(folder)
            && pid.is_none_or(|pid| described.get("pid").and_then(Value::as_u64) == Some(u64::from(pid)))
        {
            return Ok(described);
        }
        if let Some(child) = child.as_mut()
            && !matches!(child.try_wait(), Ok(None))
        {
            return Err(format!(
                "the engine stopped as it started : {}",
                tail(&folder.join(".run").join("engine.log"), 20)
            ));
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    Err(format!(
        "the engine did not answer in {} s : {}",
        START_PATIENCE.as_secs(),
        tail(&folder.join(".run").join("engine.log"), 20)
    ))
}

/// Whether a process runs.
fn is_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }
    #[cfg(windows)]
    {
        std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output()
            .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains(&pid.to_string()))
    }
}

/// `attach` : the running engine of the folder, else one started.
fn attach(options: &Options) -> Result<Value, Failure> {
    let folder = absolute(&options.folder())?;
    match running(&folder) {
        Some(described) => Ok(described),
        None => start(options),
    }
}

fn say_running(described: &Value, options: &Options) {
    if options.flag("json") || options.get("output") == Some("json") {
        out(&format!("{}\n", serde_json::to_string_pretty(described).unwrap_or_default()));
    } else {
        let field = |name: &str| described.get(name).and_then(Value::as_str).unwrap_or_default();
        out(&format!(
            "API Maker engine of {} (pid {}) : {}\n",
            field("project"),
            described.get("pid").and_then(Value::as_u64).unwrap_or(0),
            field("api")
        ));
        out(&format!("Admin panel : {}\n", field("panel")));
    }
}

/// `stop` : ends the engine of the folder and waits until it is gone.
fn stop(options: &Options) -> Result<(), Failure> {
    let said = stop_quietly(options)?;
    out(&format!("{said}\n"));
    Ok(())
}

/// [`stop`] : what it did, in words.
fn stop_quietly(options: &Options) -> Result<String, Failure> {
    let folder = absolute(&options.folder())?;
    let Some(described) = cli::read_engine_json(&folder) else {
        return Ok(format!("No engine runs for {}.", folder.display()));
    };
    let Some(pid) = described.get("pid").and_then(Value::as_u64).and_then(|pid| u32::try_from(pid).ok()) else {
        return Err(Failure::Usage("engine.json names no process".to_owned()));
    };
    if !is_alive(pid) {
        let _ = std::fs::remove_file(cli::engine_json_path(&folder));
        return Ok(format!("No engine runs for {} (it had stopped).", folder.display()));
    }
    #[cfg(unix)]
    let sent = std::process::Command::new("kill").args(["-TERM", &pid.to_string()]).status();
    #[cfg(windows)]
    let sent = std::process::Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).status();
    if !sent.is_ok_and(|status| status.success()) {
        return Err(Failure::Usage(format!("the engine (pid {pid}) could not be told to stop")));
    }
    let began = Instant::now();
    while is_alive(pid) {
        if began.elapsed() > STOP_PATIENCE {
            return Err(Failure::Usage(format!(
                "the engine (pid {pid}) did not stop in {} s",
                STOP_PATIENCE.as_secs()
            )));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let _ = std::fs::remove_file(cli::engine_json_path(&folder));
    Ok(format!("Stopped the engine of {} (pid {pid}).", folder.display()))
}

// ───────────────────────────────────────────── status, logs, types

fn status(options: &Options, supabase_names: bool) -> Result<(), Failure> {
    let folder = options.folder();
    let context = context_of(&folder)?;
    let described = running(&context.folder);
    let values = cli::status_values(&context, described.as_ref(), supabase_names);
    let output = options.get("output").unwrap_or(if options.flag("json") { "json" } else { "pretty" });
    out(&cli::format_status(&values, output));
    if output == "pretty" && described.is_none() {
        out("\nNo engine runs for this folder : `api-maker dev` (or `api-maker project start`) runs it.\n");
    }
    Ok(())
}

/// The last lines of a file.
fn tail(path: &Path, lines: usize) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

fn logs(options: &Options) -> Result<(), Failure> {
    let folder = absolute(&options.folder())?;
    let lines = options.get("lines").and_then(|lines| lines.parse().ok()).unwrap_or(100);
    let path = folder.join(".run").join("engine.log");
    if !path.is_file() {
        return Err(Failure::Usage(format!(
            "{} : no log yet (the engine writes it when `start` runs it)",
            path.display()
        )));
    }
    out(&format!("{}\n", tail(&path, lines)));
    Ok(())
}

fn gen_types(options: &Options) -> Result<(), Failure> {
    let folder = options.folder();
    let mut context = context_of(&folder)?;
    if let Some(url) = options.get("db-url") {
        url.clone_into(&mut context.db_url);
    }
    let mut schemas = options.all("schema");
    if schemas.is_empty() {
        schemas.clone_from(&context.project.schemas);
    }
    let text = runtime()?.block_on(cli::gen_types(&context, &schemas))?;
    out(&text);
    Ok(())
}

// ───────────────────────────────────────────── import

/// `supabase import --convert-only` (and `supabase init`) : `api_maker/` written from `../supabase/`, nothing else ;
/// `--dry-run` : its report only. The whole move (`supabase import`) runs this converter as one of its steps.
fn convert(options: &Options) -> Result<(), Failure> {
    let folder = options.folder();
    let dry_run = options.flag("dry-run");
    let report = runtime()?
        .block_on(am_core::supabase::importer::import(&folder, am_core::supabase::importer::Options { dry_run }))?;
    if dry_run {
        out(&report.markdown());
        return Ok(());
    }
    let (works, total) = report.score();
    let written = report.written.iter().filter(|written| written.done == "written").count();
    let theirs = report.written.iter().filter(|written| written.done == "theirs").count();
    out(&format!(
        "Imported {} : {} % compatible ({works} of {total} work as on Supabase).\n",
        report.project,
        report.percent()
    ));
    out(&format!(
        "{written} file(s) written, {theirs} kept as you changed them (the importer's version beside, .import).\n"
    ));
    out(&format!("The report : {}\n", folder.join("reports").join("import.md").display()));
    for note in &report.notes {
        out(&format!("Note : {note}\n"));
    }
    Ok(())
}

fn migration_up(options: &Options) -> Result<(), Failure> {
    let context = context_of(&options.folder())?;
    let applied = runtime()?.block_on(am_core::supabase::importer::migration_up(&context))?;
    if applied.is_empty() {
        out("Local database is up to date.\n");
    } else {
        for version in applied {
            out(&format!("Applied migration {version}\n"));
        }
    }
    Ok(())
}

// ───────────────────────────────────────────── migrations and functions of ../supabase

/// The `supabase/` folder beside the api_maker folder.
fn supabase_folder(options: &Options) -> Result<PathBuf, String> {
    let folder = options.folder();
    let app = am_core::files::canonical(&folder)
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .or_else(|| folder.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    let supabase = app.join("supabase");
    if supabase.is_dir() { Ok(supabase) } else { Err(format!("{} : no supabase folder", supabase.display())) }
}

/// A name of a migration or a function : letters, digits, `-` and `_`.
fn checked_name(name: &str) -> Result<&str, String> {
    if !name.is_empty() && name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '-' || letter == '_') {
        Ok(name)
    } else {
        Err(format!("`{name}` : a name is letters, digits, - and _"))
    }
}

fn migration_new(options: &Options, name: &str) -> Result<(), Failure> {
    let name = checked_name(name)?;
    let folder = supabase_folder(options)?.join("migrations");
    std::fs::create_dir_all(&folder).map_err(|error| format!("{} : {error}", folder.display()))?;
    let path = folder.join(format!("{}_{name}.sql", chrono::Utc::now().format("%Y%m%d%H%M%S")));
    std::fs::write(&path, "").map_err(|error| format!("{} : {error}", path.display()))?;
    out(&format!("Created new migration at {}\n", path.display()));
    Ok(())
}

fn migration_list(options: &Options) -> Result<(), Failure> {
    let folder = options.folder();
    let local: Vec<String> =
        am_core::supabase::importer::migration_files(&am_core::files::canonical(&folder).unwrap_or(folder))
            .iter()
            .filter_map(|path| path.file_name().map(|name| name.to_string_lossy().into_owned()))
            .collect();
    let context = context_of(&options.folder())?;
    let applied: Vec<String> = runtime()?
        .block_on(context.sql("SELECT coalesce(json_agg(version ORDER BY version), '[]')::text FROM supabase_migrations.schema_migrations", &[]))
        .ok()
        .and_then(|rows| rows.rows.first().and_then(|row| row.first().cloned().flatten()))
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    out(&format!("  {:<16} | {:<16} | Name\n", "Local", "Remote"));
    for file in &local {
        let version = file.split('_').next().unwrap_or_default();
        let remote = if applied.iter().any(|found| found == version) { version } else { "" };
        out(&format!(
            "  {version:<16} | {remote:<16} | {}\n",
            file.trim_end_matches(".sql").split_once('_').map_or("", |(_, name)| name)
        ));
    }
    for version in applied.iter().filter(|version| !local.iter().any(|file| file.starts_with(version.as_str()))) {
        out(&format!("  {:<16} | {version:<16} |\n", ""));
    }
    Ok(())
}

fn function_new(options: &Options, name: &str) -> Result<(), Failure> {
    let name = checked_name(name)?;
    let folder = supabase_folder(options)?.join("functions").join(name);
    if folder.exists() {
        return Err(Failure::Usage(format!("{} exists already", folder.display())));
    }
    std::fs::create_dir_all(&folder).map_err(|error| format!("{} : {error}", folder.display()))?;
    let text = format!(
        "// {name} : an Edge Function, served by API Maker at /functions/v1/{name}.\n\
Deno.serve(async (req) => {{\n    const {{ name }} = await req.json().catch(() => ({{ name: 'world' }}))\n    return Response.json({{ message: `Hello ${{name}}!` }})\n}})\n"
    );
    std::fs::write(folder.join("index.ts"), text).map_err(|error| error.to_string())?;
    out(&format!("Created new Function at {}\n", folder.display()));
    Ok(())
}

fn functions_list(options: &Options) -> Result<(), Failure> {
    let context = context_of(&options.folder())?;
    for function in am_core::supabase::functions::listed(&context).as_array().into_iter().flatten() {
        out(&format!(
            "{:<24} verify_jwt={:<5} {}\n",
            function["name"].as_str().unwrap_or_default(),
            function["verify_jwt"].as_bool().unwrap_or(true),
            function["file"].as_str().unwrap_or_default()
        ));
    }
    Ok(())
}

// ───────────────────────────────────────────── the hooks of Auth

/// `hook new send-sms|send-email [--provider=…]` : the function of the project's own provider
/// ([`am_core::supabase::auth::own_providers`]).
fn hook_new(options: &Options, name: &str) -> Result<(), Failure> {
    use am_core::supabase::auth::own_providers;
    let hook = own_providers::hook_of(name)
        .ok_or_else(|| Failure::Usage(format!("`{name}` : write send-sms or send-email")))?;
    let folder = absolute(&options.folder())?;
    let context = context_of(&folder)?;
    let environment = environment_of(&folder);
    let made = own_providers::write(&folder, &context.project, hook, options.get("provider"), &|name| {
        environment.get(name).cloned()
    })?;
    let function = made.function.display();
    out(&if made.was_there {
        format!(
            "✅ {function} is there already : its secret ({}) was made for this machine, in .env.secrets.\n",
            made.secret
        )
    } else {
        format!(
            "✅ {function}\n   It sends the codes with your provider : the hook is on in config.toml, its secret ({}) in .env.secrets.\n",
            made.secret
        )
    });
    if !made.missing.is_empty() {
        let names = made.missing.iter().map(|name| format!("{name}=…")).collect::<Vec<_>>().join(" ");
        out(&format!("   Give it what it needs : npx api-maker supabase secrets set {names}\n"));
    }
    out("   Then start the engine again, and send a test message on the page Mail and SMS of the admin panel.\n");
    out("   To keep the messages on your machine instead : sending = \"catcher\" in [mail] or [sms] of config.toml.\n");
    Ok(())
}

/// `hook list` : the hooks of Auth which are on.
fn hooks_list(options: &Options) -> Result<(), Failure> {
    let context = context_of(&options.folder())?;
    let hooks = am_core::supabase::auth::hooks::Hooks::of(&context.project);
    let mut none = true;
    for (name, hook) in hooks.iter() {
        none = false;
        match hook {
            Ok(hook) => out(&format!("✅ {:<30} {}\n", name.setting(), hook.uri)),
            Err(why) => out(&format!("❌ {:<30} {why}\n", name.setting())),
        }
    }
    if none {
        out("No hook of Auth is on ([auth.hook.<name>] of config.toml).\n");
    }
    Ok(())
}

// ───────────────────────────────────────────── secrets

/// A name of a secret : letters, digits and `_`, not a digit first.
fn checked_secret_name(name: &str) -> Result<&str, String> {
    let fine = name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_')
        && name.chars().next().is_some_and(|first| !first.is_ascii_digit());
    if fine { Ok(name) } else { Err(format!("`{name}` : a name is letters, digits and _, not a digit first")) }
}

/// `supabase secrets set NAME=VALUE … [--env-file=<file>]` : the names Supabase keeps for itself (`SUPABASE_…`)
/// skipped, as its CLI skips them.
fn secrets_set(options: &Options, given: &[&str]) -> Result<(), Failure> {
    let folder = absolute(&options.folder())?;
    let mut pairs: Vec<(String, String)> = Vec::new();
    if let Some(file) = options.get("env-file") {
        let text = std::fs::read_to_string(file).map_err(|error| format!("{file} : {error}"))?;
        pairs.extend(am_supabase::env_file::parse(&text));
    }
    for pair in given {
        let (name, value) =
            pair.split_once('=').ok_or_else(|| format!("`{pair}` : write NAME=VALUE (or --env-file=<file>)"))?;
        pairs.push((name.trim().to_owned(), value.to_owned()));
    }
    if pairs.is_empty() {
        return Err(Failure::Usage("No arguments found. Use --env-file to read from a .env file.".to_owned()));
    }
    let mut values: Vec<(&str, Option<&str>)> = Vec::new();
    for (name, value) in &pairs {
        if name.starts_with("SUPABASE_") {
            err(&format!("Env name cannot start with SUPABASE_, skipping: {name}\n"));
            continue;
        }
        values.push((checked_secret_name(name)?, Some(value.as_str())));
    }
    am_core::supabase::config_file::write_function_secrets(&folder, &values)
        .map_err(|error| format!("{} : {error}", folder.display()))?;
    out("Finished supabase secrets set.\n");
    Ok(())
}

/// `supabase secrets list` : every secret the functions read, by name, with the SHA-256 of its value.
fn secrets_list(options: &Options) -> Result<(), Failure> {
    let context = context_of(&options.folder())?;
    let secrets = am_core::supabase::functions::secrets(&context);
    if options.flag("json") || options.get("output") == Some("json") {
        let listed: Vec<Value> = secrets
            .iter()
            .map(|secret| {
                json!({
                    "name": secret.name,
                    "value": am_core::env_secrets::digest(&secret.value),
                    "source": secret.source,
                })
            })
            .collect();
        out(&format!("{}\n", serde_json::to_string_pretty(&listed).unwrap_or_default()));
        return Ok(());
    }
    let width = secrets.iter().map(|secret| secret.name.len()).max().unwrap_or(4).max(4);
    out(&format!("{:<width$}  DIGEST\n", "NAME"));
    for secret in &secrets {
        out(&format!("{:<width$}  {}\n", secret.name, am_core::env_secrets::digest(&secret.value)));
    }
    Ok(())
}

/// `supabase secrets unset NAME …` : out of `edge_functions/.env`.
fn secrets_unset(options: &Options, names: &[&str]) -> Result<(), Failure> {
    if names.is_empty() {
        return Err(Failure::Usage("Name the secrets to unset : supabase secrets unset NAME …".to_owned()));
    }
    let folder = absolute(&options.folder())?;
    let values: Vec<(&str, Option<&str>)> = names.iter().map(|name| (*name, None)).collect();
    am_core::supabase::config_file::write_function_secrets(&folder, &values)
        .map_err(|error| format!("{} : {error}", folder.display()))?;
    out("Finished supabase secrets unset.\n");
    Ok(())
}

// ───────────────────────────────────────────── doctor

/// One finding : what was checked, whether it is fine, and the command which fixes it.
struct Finding {
    checked: String,
    fine: bool,
    fix: String,
}

// ───────────────────────────────────────────── the files of Storage

/// Bytes as a person reads them : `512 B`, `1.5 KB`, `12 MB`.
fn bytes_text(bytes: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit < units.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 { format!("{bytes} B") } else { format!("{size:.1} {}", units[unit]) }
}

fn storage_pull(options: &Options) -> Result<(), Failure> {
    use am_core::supabase::storage_pull::{Listed, Outcome, PullOptions, pull};
    let context = context_of(&options.folder())?;
    let from = options.get("from").filter(|from| !from.trim().is_empty()).map(str::to_owned).ok_or_else(|| {
        Failure::Usage("--from is the address of the Supabase project : --from=https://<ref>.supabase.co".to_owned())
    })?;
    let key = options
        .get("key")
        .map(str::to_owned)
        .or_else(|| std::env::var("SUPABASE_SECRET_KEY").ok().filter(|key| !key.is_empty()))
        .or_else(|| std::env::var("SUPABASE_SERVICE_ROLE_KEY").ok().filter(|key| !key.is_empty()))
        .unwrap_or_default();
    let parallel = match options.get("parallel") {
        Some(given) => given
            .parse::<usize>()
            .ok()
            .filter(|count| (1..=32).contains(count))
            .ok_or_else(|| Failure::Usage(format!("--parallel is a number from 1 to 32, not {given}")))?,
        None => 4,
    };
    // The project's own engine, running at that address, is no Supabase : a local Supabase on the same port is (the
    // engine stopped, Supabase's stack started).
    let source = am_core::supabase::storage_pull::source_of(&from)?;
    if is_own_engine(running(&context.folder).as_ref(), &source) {
        return Err(Failure::Usage(format!(
            "{source} is the engine of this project, running : --from is the address of the Supabase project."
        )));
    }
    let dry_run = options.flag("dry-run");
    let asked =
        PullOptions { from, key, buckets: options.all("bucket"), force: options.flag("force"), dry_run, parallel };
    out(&format!("Where the files go : {}\n", where_files_go(&context.storage.describe())));
    let said = |file: &Listed, outcome: &Outcome| {
        let line = match outcome {
            Outcome::Copied(bytes) => format!("copied   {} ({})", file.path(), bytes_text(*bytes)),
            Outcome::Kept => return,
            Outcome::Planned => format!("to copy  {}", file.path()),
            Outcome::Missing => format!("missing  {} : Supabase has no such file", file.path()),
            Outcome::Changed(why) => format!("changed  {} : {why}", file.path()),
            Outcome::Failed(why) => format!("failed   {} : {why}", file.path()),
        };
        out(&format!("{line}\n"));
    };
    let report = runtime()?.block_on(pull(&context, &asked, &said))?;
    if dry_run {
        out(&format!(
            "{} of {} file(s) would come ; {} are here already. Nothing was copied (--dry-run).\n",
            report.planned.len(),
            report.listed,
            report.kept
        ));
        return Ok(());
    }
    out(&format!(
        "{} file(s) copied ({}), {} here already, of {} the database names.\n",
        report.copied,
        bytes_text(report.bytes),
        report.kept,
        report.listed
    ));
    if report.whole() {
        return Ok(());
    }
    let mut problems = Vec::new();
    if !report.missing.is_empty() {
        problems.push(format!("{} file(s) Supabase does not have : their rows name no bytes", report.missing.len()));
    }
    if !report.changed.is_empty() {
        problems.push(format!(
            "{} file(s) changed on Supabase since the database was copied : copy the database again, then pull again",
            report.changed.len()
        ));
    }
    if report.failed.iter().any(|(_, why)| why.contains("refused the key")) {
        problems.push(
            "Supabase refused the key : give the secret key of the Supabase project (--key, or SUPABASE_SECRET_KEY)"
                .to_owned(),
        );
    } else if !report.failed.is_empty() {
        problems.push(format!("{} file(s) failed : run the command again", report.failed.len()));
    }
    Err(Failure::Check(problems.join(".\n")))
}

/// Whether an address is the one of the running engine of the project (`engine.json`, its `/ping` answered).
fn is_own_engine(running: Option<&Value>, address: &str) -> bool {
    running
        .and_then(|described| described.get("api"))
        .and_then(Value::as_str)
        .is_some_and(|api| api.trim_end_matches('/').eq_ignore_ascii_case(address.trim_end_matches('/')))
}

/// Where the files of Storage are kept, in words.
fn where_files_go(described: &Value) -> String {
    let text = |name: &str| described.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    if text("kind") == "s3" {
        format!("the bucket {} at {}{}", text("bucket"), text("endpoint"), {
            let prefix = text("prefix");
            if prefix.is_empty() { String::new() } else { format!(", below {prefix}") }
        })
    } else {
        format!("the folder {}", text("folder"))
    }
}

fn doctor(options: &Options, supabase: bool) -> Result<(), Failure> {
    let folder = options.folder();
    let mut findings: Vec<Finding> = Vec::new();
    let mut found =
        |checked: String, fine: bool, fix: &str| findings.push(Finding { checked, fine, fix: fix.to_owned() });
    let config = folder.join("config.toml");
    found(format!("{} is there", config.display()), config.is_file(), "npx api-maker project init");
    match context_of(&folder) {
        Err(said) => found(format!("the settings can be read : {said}"), false, "correct what it names"),
        Ok(context) => {
            let project = &context.project;
            found(format!("settings of the project {}", project.name), true, "");
            let rt = runtime()?;
            let database =
                rt.block_on(context.sql("SELECT current_setting('wal_level'), current_setting('server_version')", &[]));
            match database {
                Ok(rows) => {
                    let row = rows.rows.first().cloned().unwrap_or_default();
                    let wal = row.first().cloned().flatten().unwrap_or_default();
                    found(
                        format!(
                            "the database answers (PostgreSQL {})",
                            row.get(1).cloned().flatten().unwrap_or_default()
                        ),
                        true,
                        "",
                    );
                    found(
                        format!("wal_level is logical (realtime changes) : {wal}"),
                        wal == "logical",
                        "ALTER SYSTEM SET wal_level = logical ; then restart PostgreSQL",
                    );
                    if let Some(vault) = vault_secrets(&rt, &context) {
                        let said = match &vault {
                            Ok(count) => format!("the secrets of Vault can be read ({count})"),
                            Err(why) => format!("the secrets of Vault can not be read : {why}"),
                        };
                        found(
                            said,
                            vault.is_ok(),
                            "they were written with another key : bring the api_maker/data/vault_root.key of that database back and \
                             remove its container, or set each secret again (vault.update_secret)",
                        );
                    }
                    if supabase {
                        let schemas = rt.block_on(context.sql(
                            "SELECT string_agg(name, ',' ORDER BY name) FROM (VALUES ('auth'), ('storage'), ('realtime'), ('extensions')) AS wanted(name) \
                             WHERE NOT EXISTS (SELECT 1 FROM pg_namespace WHERE nspname = name)",
                            &[],
                        ));
                        let missing = schemas
                            .ok()
                            .and_then(|rows| rows.rows.first().and_then(|row| row.first().cloned().flatten()))
                            .unwrap_or_default();
                        found(
                            format!(
                                "Supabase's schemas are there{}",
                                if missing.is_empty() { String::new() } else { format!(" (missing : {missing})") }
                            ),
                            missing.is_empty(),
                            "use the image supabase/postgres, or a database a Supabase project made",
                        );
                    }
                }
                Err(error) => found(
                    format!("the database answers : {error}"),
                    false,
                    "[db] url of config.toml, or SUPABASE_DB_URL",
                ),
            }
            let storage = rt.block_on(context.storage.check());
            found(
                format!(
                    "the files of Storage can be kept in {}{}",
                    where_files_go(&context.storage.describe()),
                    storage.as_ref().err().map(|said| format!(" : {said}")).unwrap_or_default()
                ),
                storage.is_ok(),
                "[storage] and [storage.s3] of config.toml : the bucket, its endpoint and its keys",
            );
            let described = running(&context.folder);
            for (name, port) in
                [("API", project.port), ("admin panel", project.panel_port), ("mail catcher", project.mail_port)]
            {
                let busy =
                    TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_millis(300))
                        .is_ok();
                let fine = !busy || described.is_some();
                found(
                    format!(
                        "the port {port} of the {name} is {}",
                        if busy {
                            if described.is_some() { "this engine's" } else { "taken by another program" }
                        } else {
                            "free"
                        }
                    ),
                    fine,
                    "stop what listens there (supabase stop), or change the port in config.toml",
                );
            }
            let functions = am_core::supabase::functions::names(&context);
            if !functions.is_empty() {
                let deno = rt.block_on(am_core::supabase::functions::deno::find(&context.folder));
                let (said, fine) = match &deno {
                    Ok(deno) => match deno.program() {
                        Some(program) => (program.display().to_string(), true),
                        None => ("downloaded when the engine starts, once for this machine".to_owned(), true),
                    },
                    Err(why) => (why.clone(), false),
                };
                found(
                    format!("Deno runs the {} Edge Functions : {said}", functions.len()),
                    fine,
                    "set AM_DENO_PATH to the program of a Deno 2 (https://deno.com), or unset it",
                );
            }
            for (checked, fine, fix) in messages(&context) {
                found(checked, fine, fix);
            }
            match (&project.redis_url, &project.redis_docker) {
                (Some(url), _) => {
                    let address = url
                        .strip_prefix("redis://")
                        .and_then(|rest| rest.rsplit('@').next())
                        .and_then(|rest| rest.split('/').next())
                        .unwrap_or_default();
                    let address = if address.contains(':') { address.to_owned() } else { format!("{address}:6379") };
                    let fine = std::net::ToSocketAddrs::to_socket_addrs(&address)
                        .ok()
                        .and_then(|mut addresses| addresses.next())
                        .is_some_and(|address| {
                            TcpStream::connect_timeout(&address, Duration::from_millis(500)).is_ok()
                        });
                    found(
                        format!("Redis answers at {address}"),
                        fine,
                        "start Redis : docker run -d -p 127.0.0.1:6379:6379 redis:7-alpine",
                    );
                }
                (None, Some(_)) => {
                    let docker = std::process::Command::new("docker")
                        .arg("version")
                        .output()
                        .is_ok_and(|output| output.status.success());
                    found("Docker runs (for [redis] docker)".to_owned(), docker, "start Docker Desktop or OrbStack");
                }
                (None, None) => found(
                    "Redis is named".to_owned(),
                    false,
                    "[redis] url = \"env(REDIS_URL)\", or [redis] docker = true",
                ),
            }
        }
    }
    let mut problems = 0;
    for finding in &findings {
        if finding.fine {
            out(&format!("✅ {}\n", finding.checked));
        } else {
            problems += 1;
            out(&format!("❌ {}\n   fix : {}\n", finding.checked, finding.fix));
        }
    }
    if problems > 0 { Err(Failure::Check(format!("{problems} problem(s) found"))) } else { Ok(()) }
}

/// Whether the secrets of Vault can be read : how many there are, or why not. `None` : the database has no Vault, or an
/// empty one.
fn vault_secrets(rt: &tokio::runtime::Runtime, context: &Context) -> Option<Result<u64, String>> {
    let asked = |sql: &str| {
        let rows = rt.block_on(context.sql(sql, &[])).map_err(|error| error.to_string())?;
        Ok::<_, String>(rows.rows.first().and_then(|row| row.first().cloned().flatten()).unwrap_or_default())
    };
    if asked("SELECT to_regclass('vault.decrypted_secrets')::text").ok()?.is_empty() {
        return None;
    }
    match asked("SELECT count(decrypted_secret)::text FROM vault.decrypted_secrets") {
        Ok(count) => count.parse().ok().filter(|count| *count > 0).map(Ok),
        // Another error (a role which may not look) says nothing of the key.
        Err(why) => why.contains("ciphertext").then_some(Err(why)),
    }
}

/// How the mails and SMS of Auth go out : each as `doctor` says it (what, whether it is fine, what to do).
fn messages(context: &Context) -> Vec<(String, bool, &'static str)> {
    use am_core::supabase::auth::{Settings, hooks, mail, sms};
    let project = &context.project;
    let mut found = Vec::new();
    for (name, hook) in hooks::Hooks::of(project).iter() {
        if let Err(why) = hook {
            let fix = match name {
                hooks::Name::SendEmail => "npx api-maker hook new send-email makes the secret of this machine",
                hooks::Name::SendSms => "npx api-maker hook new send-sms makes the secret of this machine",
                _ => "[auth.hook.<name>] of config.toml",
            };
            found.push((format!("the hook {} of Auth can not be called : {why}", name.setting()), false, fix));
        }
    }
    let way = match mail::Sending::of(project) {
        mail::Sending::Catcher => "stay in the mail catcher",
        mail::Sending::Hook => "go out by your own provider (the hook send_email)",
        mail::Sending::Nowhere => "go nowhere : the project is on the Internet, and has no provider",
    };
    let fine = !way.starts_with("go nowhere");
    found.push((
        format!("the mails of Auth {way}"),
        fine,
        "npx api-maker hook new send-email --provider=resend (or smtp)",
    ));
    let settings = Settings::of(context);
    if settings.sms {
        let way = match sms::Sending::of(project) {
            sms::Sending::Catcher => "stay in the mail catcher",
            sms::Sending::Hook => "go out by your own provider (the hook send_sms)",
            sms::Sending::Nowhere => "go nowhere : the project is on the Internet, and has no provider",
        };
        let fine = !way.starts_with("go nowhere");
        found.push((format!("the SMS of Auth {way}"), fine, "npx api-maker hook new send-sms --provider=twilio"));
    }
    // The secrets of a function are of each machine : without them every message fails.
    for (hook, function) in [(hooks::Name::SendEmail, "send-email"), (hooks::Name::SendSms, "send-sms")] {
        let unset = am_core::supabase::auth::own_providers::unset(context, hook);
        if !unset.is_empty() {
            let checked = format!("the function {function} has no value for {}", unset.join(", "));
            found.push((checked, false, "npx api-maker supabase secrets set NAME=VALUE …"));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(line: &str) -> Options {
        Options::parse(&line.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
    }

    /// `npx api-maker <verb>` passes the verbs of a project on (the launcher of the engine's package, the command of the
    /// JavaScript client) : a verb they do not know would start a server instead. `init` and `start` are verbs of theirs.
    #[test]
    fn npx_knows_every_verb_of_the_help() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let own =
            HELP.split("API Maker's own verbs :").nth(1).and_then(|rest| rest.split("\n\n").next()).expect("verbs");
        let is_verb = |line: &&str| line.starts_with("  ") && !line.starts_with("   ");
        let verbs: Vec<&str> = own.lines().filter(is_verb).filter_map(|line| line.split_whitespace().next()).collect();
        assert!(verbs.contains(&"hook") && verbs.contains(&"doctor"), "{verbs:?}");
        for file in ["scripts/release/npm/bin/api-maker.js", "clients/js/bin/api-maker.js"] {
            let text = std::fs::read_to_string(root.join(file)).unwrap();
            let known =
                text.split("const PROJECT_VERBS = [").nth(1).and_then(|rest| rest.split(']').next()).expect(file);
            for verb in verbs.iter().filter(|verb| !["init", "start"].contains(verb)) {
                assert!(known.contains(&format!("'{verb}'")), "{file} does not know `{verb}`");
            }
        }
    }

    #[test]
    fn the_database_of_a_project_finds_its_machine_on_linux() {
        let docker = am_supabase::config::DockerDatabase {
            image: "public.ecr.aws/supabase/postgres:17".to_owned(),
            port: 54322,
            volume: "shop_db".to_owned(),
        };
        let linux = database_container("shop", &docker, true);
        let told = linux.iter().position(|part| part == "--add-host").expect("told of its machine");
        assert_eq!(linux[told + 1], "host.docker.internal:host-gateway");
        assert_eq!(linux.last(), Some(&docker.image), "the image is the last one : Supabase's own start follows");
        let other = database_container("shop", &docker, false);
        assert!(!other.contains(&"--add-host".to_owned()), "Docker Desktop and OrbStack name it themselves");
        // Another PostgreSQL is told to replicate logically, after its image.
        let plain = database_container(
            "shop",
            &am_supabase::config::DockerDatabase { image: "postgres:17".to_owned(), ..docker },
            true,
        );
        assert_eq!(plain[plain.len() - 4..], ["postgres:17", "postgres", "-c", "wal_level=logical"]);
    }

    #[test]
    fn the_redis_of_a_project_is_told_to_the_sandboxes() {
        let setting = |beside| serde_json::from_str::<Value>(&redis_in_docker(6380, beside)).unwrap();
        assert_eq!(setting(None), json!({ "nodes": [{ "host": "127.0.0.1", "port": 6380, "pass": "" }] }));
        assert_eq!(
            setting(Some("172.17.0.3")),
            json!({ "nodes": [{ "host": "127.0.0.1", "port": 6380, "pass": "", "sandboxHost": "172.17.0.3", "sandboxPort": 6379 }] })
        );
    }

    #[test]
    fn options_read_as_the_supabase_cli_writes_them() {
        let options = parsed("supabase gen types typescript --schema public,reporting --local");
        assert_eq!(options.verbs, ["supabase", "gen", "types", "typescript"]);
        assert_eq!(options.all("schema"), ["public", "reporting"]);
        assert!(options.flag("local"));
        let options = parsed("supabase status -o env --dir=/x/api_maker");
        assert_eq!(options.verbs, ["supabase", "status"]);
        assert_eq!(options.get("output"), Some("env"));
        assert_eq!(options.folder(), PathBuf::from("/x/api_maker"));
        let options = parsed("supabase gen types typescript -s public -s reporting");
        assert_eq!(options.all("schema"), ["public", "reporting"]);
        let options = parsed("attach --json");
        assert!(options.flag("json"));
    }

    #[test]
    fn secrets_are_set_listed_and_unset_as_the_supabase_cli_does() {
        let app = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(app.path().join("supabase")).unwrap();
        std::fs::write(app.path().join("supabase").join("config.toml"), "project_id = \"demo\"\n[api]\nport = 54321\n")
            .unwrap();
        let folder = app.path().join("api_maker");
        assert!(init(&parsed(&format!("supabase init --dir={}", folder.display())), true).is_ok());
        let options = parsed(&format!("supabase secrets set --dir={}", folder.display()));
        // Supabase's own names are skipped ; a value may hold `=`.
        assert!(secrets_set(&options, &["STRIPE_KEY=sk_test_1", "SUPABASE_URL=skipped", "WEBHOOK=a=b"]).is_ok());
        let env = folder.join("edge_functions").join(".env");
        assert_eq!(std::fs::read_to_string(&env).unwrap(), "STRIPE_KEY=\"sk_test_1\"\nWEBHOOK=\"a=b\"\n");
        let ignored = std::fs::read_to_string(folder.join(".gitignore")).unwrap();
        assert_eq!(ignored.lines().filter(|line| *line == "edge_functions/.env").count(), 1, "{ignored}");
        for refused in [&[][..], &["1BAD=x"][..], &["NO_VALUE"][..], &["A B=x"][..]] {
            assert!(secrets_set(&options, refused).is_err(), "{refused:?}");
        }
        // From a file, as `--env-file` reads it.
        let file = app.path().join("production.env");
        std::fs::write(&file, "# for production\nFROM_FILE=yes\n").unwrap();
        let from_file =
            parsed(&format!("supabase secrets set --dir={} --env-file={}", folder.display(), file.display()));
        assert!(secrets_set(&from_file, &[]).is_ok());
        // The functions and the account read them ; the list shows a digest, never a value.
        let context = context_of(&folder).unwrap();
        let secrets = am_core::supabase::functions::secrets(&context);
        let value = |name: &str| secrets.iter().find(|secret| secret.name == name).map(|secret| secret.value.clone());
        assert_eq!(value("STRIPE_KEY").as_deref(), Some("sk_test_1"));
        assert_eq!(value("FROM_FILE").as_deref(), Some("yes"));
        assert!(value("SUPABASE_URL").is_some_and(|url| url.starts_with("http://127.0.0.1:")), "the engine's own");
        assert!(secrets_list(&parsed(&format!("supabase secrets list --dir={} -o json", folder.display()))).is_ok());
        // Unset : the line goes, the others stay.
        assert!(secrets_unset(&options, &["STRIPE_KEY"]).is_ok());
        assert_eq!(std::fs::read_to_string(&env).unwrap(), "WEBHOOK=\"a=b\"\nFROM_FILE=\"yes\"\n");
        assert!(secrets_unset(&options, &[]).is_err());
        assert!(checked_secret_name("_A1").is_ok() && checked_secret_name("").is_err());
    }

    #[test]
    fn storage_pull_reads_its_options_and_says_what_is_wrong_before_any_request() {
        let options = parsed(
            "supabase storage pull --from https://abc.supabase.co --bucket avatars,docs --bucket files --dry-run",
        );
        assert_eq!(options.verbs, ["supabase", "storage", "pull"]);
        assert_eq!(options.get("from"), Some("https://abc.supabase.co"));
        assert_eq!(options.all("bucket"), ["avatars", "docs", "files"]);
        assert!(options.flag("dry-run") && !options.flag("force"));
        let app = tempfile::tempdir().unwrap();
        let folder = app.path().join("api_maker");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("config.toml"), "[db]\nurl = \"postgresql://nobody@127.0.0.1:1/none\"\n").unwrap();
        let said = |line: &str| match storage_pull(&parsed(&format!("{line} --dir={}", folder.display()))) {
            Err(Failure::Usage(said) | Failure::Check(said)) => said,
            Ok(()) => String::new(),
        };
        assert!(said("supabase storage pull").starts_with("--from is the address of the Supabase project"));
        assert!(said("supabase storage pull --from x --parallel 0").starts_with("--parallel is a number from 1 to 32"));
        assert!(said("supabase storage pull --from x --parallel many").starts_with("--parallel is a number"));
        assert!(said("supabase storage pull --from x --key k").starts_with("--from is the address"), "an address");
    }

    #[test]
    fn a_pull_from_the_running_engine_of_the_project_is_told_apart() {
        let running = json!({ "api": "http://127.0.0.1:54321", "pid": 7 });
        assert!(is_own_engine(Some(&running), "http://127.0.0.1:54321"));
        assert!(is_own_engine(Some(&running), "HTTP://127.0.0.1:54321/"));
        assert!(!is_own_engine(Some(&running), "https://abc.supabase.co"));
        // No engine running : the same port is a local Supabase.
        assert!(!is_own_engine(None, "http://127.0.0.1:54321"));
        assert!(!is_own_engine(Some(&json!({ "pid": 7 })), "http://127.0.0.1:54321"));
    }

    #[test]
    fn sizes_and_places_of_files_are_said_in_words() {
        assert_eq!(bytes_text(0), "0 B");
        assert_eq!(bytes_text(1023), "1023 B");
        assert_eq!(bytes_text(1536), "1.5 KB");
        assert_eq!(bytes_text(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(
            where_files_go(&json!({ "kind": "folder", "folder": "/app/api_maker/data/storage" })),
            "the folder /app/api_maker/data/storage"
        );
        assert_eq!(
            where_files_go(
                &json!({ "kind": "s3", "bucket": "files", "endpoint": "https://s3.eu-central-1.amazonaws.com", "prefix": "" })
            ),
            "the bucket files at https://s3.eu-central-1.amazonaws.com"
        );
        assert_eq!(
            where_files_go(
                &json!({ "kind": "s3", "bucket": "files", "endpoint": "http://minio:9000", "prefix": "stub/" })
            ),
            "the bucket files at http://minio:9000, below stub/"
        );
    }

    #[test]
    fn names_are_checked() {
        assert!(checked_name("on-comment_2").is_ok());
        for refused in ["", "../x", "a b", "a/b"] {
            assert!(checked_name(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn nothing_answers_on_a_closed_port() {
        assert!(!answers("http://127.0.0.1:1"));
        assert!(!answers("not a url"));
    }

    #[test]
    fn init_keeps_the_ports_of_each_settings_file_of_supabase() {
        let wrote = |files: &[(&str, &str)]| {
            let app = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(app.path().join("supabase")).unwrap();
            for (name, text) in files {
                std::fs::write(app.path().join("supabase").join(name), text).unwrap();
            }
            let folder = app.path().join("api_maker");
            match init(&parsed(&format!("supabase init --dir={}", folder.display())), true) {
                Ok(()) => Ok(std::fs::read_to_string(folder.join("config.toml")).unwrap()),
                Err(Failure::Usage(said) | Failure::Check(said)) => Err(said),
            }
        };
        let today = "{\n  // made by supabase init\n  \"project_id\": \"demo\",\n  \"api\": { \"port\": 54399 },\n  \"local_smtp\": { \"port\": 54398, },\n}\n";
        let config = wrote(&[("config.jsonc", today)]).unwrap();
        assert!(config.contains("name = \"demo\"") && config.contains("[api]\nport = 54399\n"), "{config}");
        assert!(config.ends_with("port = 54398\n"), "{config}");
        assert!(config.contains("# The settings of supabase/ (config.jsonc or config.toml) are the defaults"));
        let older = "project_id = \"demo\"\n[api]\nport = 54399\n[inbucket]\nport = 54398\n";
        assert_eq!(wrote(&[("config.toml", older)]), Ok(config.clone()), "the same file");
        // A port of the `.env` file of the Supabase project.
        let from_env = today.replace("54399", "\"env(AM_TEST_API_PORT)\"");
        assert_eq!(wrote(&[("config.jsonc", &from_env), (".env", "AM_TEST_API_PORT=54399\n")]), Ok(config));
        // None, and a file with a mistake.
        let said = wrote(&[]).unwrap_err();
        assert!(said.contains("has no ../supabase/config.jsonc and no ../supabase/config.toml"), "{said}");
        let said = wrote(&[("config.jsonc", "{ \"project_id\" }")]).unwrap_err();
        assert_eq!(said, "supabase/config.jsonc : expected colon at line 1 column 16");
    }

    #[test]
    fn init_writes_the_folder_from_supabase() {
        let app = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(app.path().join("supabase")).unwrap();
        std::fs::write(
            app.path().join("supabase").join("config.jsonc"),
            "{ \"project_id\": \"demo\", \"api\": { \"port\": 54321 }, \"local_smtp\": { \"port\": 54324 } }",
        )
        .unwrap();
        let folder = app.path().join("api_maker");
        let options = parsed(&format!("supabase init --dir={}", folder.display()));
        assert!(init(&options, true).is_ok());
        let config = std::fs::read_to_string(folder.join("config.toml")).unwrap();
        assert!(config.contains("name = \"demo\""), "{config}");
        assert!(config.contains("port = 54321"));
        assert!(folder.join(".gitignore").is_file());
        assert!(folder.join("AGENTS.md").is_file());
        // A second init changes nothing without --force.
        std::fs::write(folder.join("config.toml"), "kept").unwrap();
        assert!(init(&options, true).is_ok());
        assert_eq!(std::fs::read_to_string(folder.join("config.toml")).unwrap(), "kept");
        // Migrations and functions of ../supabase.
        assert!(migration_new(&options, "add_things").is_ok());
        let made: Vec<String> = std::fs::read_dir(app.path().join("supabase").join("migrations"))
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().into_string().unwrap())
            .collect();
        assert!(
            made[0].ends_with("_add_things.sql") && made[0].len() == "20260101000000_add_things.sql".len(),
            "{made:?}"
        );
        assert!(function_new(&options, "greet").is_ok());
        assert!(app.path().join("supabase/functions/greet/index.ts").is_file());
        assert!(function_new(&options, "greet").is_err());
    }
}
