//! `supabase db reset`, `supabase test db` and `supabase test new` : the database of a project made again from its
//! migrations and its seed, and the pgTAP tests of `supabase/tests` run on it, as the Supabase CLI does both on the
//! machine of a developer.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use am_core::supabase::machine::Fresh;
use am_core::supabase::{cli, migrations, storage};

use super::{
    Failure, Options, absolute, checked_name, context_of, ensure_database_container_said, out,
    prepare_fresh_database_said, running, runtime, say_running, start, stop_quietly, supabase_folder,
};

/// pg_prove with psql beside it : the image the Supabase CLI runs the tests in.
const PG_PROVE: &str = "public.ecr.aws/supabase/pg_prove:3.36";

/// The test `test new` writes.
const NEW_TEST: &str = "begin;\nselect plan(1); -- how many tests this file runs\n\n-- Examples : https://pgtap.org/documentation.html\nselect ok(true, 'it runs');\n\nselect * from finish();\nrollback;\n";

/// Runs docker : what it wrote, or what it said was wrong.
fn docker(args: &[&str]) -> Result<String, String> {
    let done = Command::new("docker").args(args).output().map_err(|error| format!("Docker is needed : {error}"))?;
    if done.status.success() {
        return Ok(String::from_utf8_lossy(&done.stdout).trim().to_owned());
    }
    Err(format!("docker {} : {}", args.join(" "), String::from_utf8_lossy(&done.stderr).trim()))
}

/// `supabase db reset [--no-seed] [--version=<version> | --last=<n>] [--sql-paths=<file> …]` : the database made again from the
/// migrations and the seed. What it held is gone, the files of Storage and the cached answers with it. Only a database this folder runs
/// in Docker, whose volume nothing else uses : any other one stays as it is.
pub(super) fn reset(options: &Options) -> Result<(), Failure> {
    if let Some(other) = ["linked", "db-url"].iter().find(|name| options.get(name).is_some()) {
        return Err(Failure::Usage(format!(
            "`db reset --{other}` is not done by API Maker : it makes the database of this folder again, and no other one."
        )));
    }
    let files = migrations::files(&absolute(&options.folder())?);
    let last = match (options.get("version"), options.get("last")) {
        (Some(_), Some(_)) => return Err(Failure::Usage("--version and --last : one of the two".to_owned())),
        (Some(version), None) => {
            if files.iter().all(|file| file.version != version) {
                return Err(Failure::Usage(format!("supabase/migrations/{version}_*.sql : no such file")));
            }
            Some(version.to_owned())
        }
        (None, Some(count)) => {
            let count: usize = count.parse().map_err(|_| format!("--last is a number, not {count}"))?;
            // (Before the first one of all : none of them.)
            let last = files.len().checked_sub(count + 1).map_or("-", |at| files[at].version.as_str());
            (count > 0).then(|| last.to_owned())
        }
        (None, None) => None,
    };
    make_again(options, &Fresh { last, without_seed: options.flag("no-seed"), seeds: options.all("sql-paths") })
}

/// `supabase migration down [--last=1]` : the database made again, up to the migration before the last ones it ran.
pub(super) fn down(options: &Options) -> Result<(), Failure> {
    let count = options.get("last").unwrap_or("1");
    let count: usize = count.parse().map_err(|_| format!("--last is a number, not {count}"))?;
    if count == 0 {
        return Err(Failure::Usage("--last must be greater than 0".to_owned()));
    }
    if options.get("db-url").is_some() {
        return Err(Failure::Usage(
            "`migration down` makes the database of this folder again, and no other one (--db-url names one)."
                .to_owned(),
        ));
    }
    let applied = runtime()?.block_on(migrations::applied(&context_of(&options.folder())?))?;
    let Some(last) = applied.len().checked_sub(count + 1).map(|at| applied[at].clone()) else {
        return Err(Failure::Usage(format!(
            "--last must be smaller than total applied migrations: {}\n`supabase db reset` makes the database again with all of them.",
            applied.len()
        )));
    };
    out(&format!("Resetting database to version: {last}\n"));
    make_again(options, &Fresh { last: Some(last), ..Fresh::default() })
}

/// Makes the database of the project again, with what `fresh` says.
fn make_again(options: &Options, fresh: &Fresh) -> Result<(), Failure> {
    let folder = absolute(&options.folder())?;
    let project = context_of(&folder)?.project;
    let Some(settings) = project.db_docker.as_ref().filter(|_| project.db_url.is_none()) else {
        return Err(Failure::Usage(
            "The database of this project is not one API Maker runs in Docker ([db] url names it) : nothing was changed."
                .to_owned(),
        ));
    };
    let (container, volume) = (format!("am-db-{}", project.name), settings.volume.as_str());
    let users = docker(&["ps", "-a", "--filter", &format!("volume={volume}"), "--format", "{{.Names}}"])?;
    let other = users.lines().find(|name| *name != container);
    if volume.starts_with("supabase_db_") || other.is_some() {
        return Err(Failure::Usage(format!(
            "The volume {volume} is not of this project alone ({}) : nothing was changed.",
            other.unwrap_or("Supabase's own containers keep their database in it")
        )));
    }

    out("Resetting local database…\n");
    let ran = running(&folder).is_some();
    if ran {
        stop_quietly(options)?;
    }
    let _ = docker(&["rm", "-f", &container]);
    if docker(&["volume", "inspect", volume]).is_ok() {
        docker(&["volume", "rm", volume])?;
    }
    // The files whose rows went, unless they are kept at a place of their own (`[storage] folder`, S3).
    let files = storage::root_of_settings(&project, &folder);
    if files.starts_with(&folder) && files.is_dir() {
        std::fs::remove_dir_all(&files).map_err(|error| format!("{} : {error}", files.display()))?;
    }
    if project.redis_docker.is_some() && project.redis_url.is_none() {
        // Answers of the database which is gone. No Redis yet : nothing is kept.
        let _ = docker(&["exec", &format!("am-redis-{}", project.name), "redis-cli", "FLUSHALL"]);
    }
    let mut say = |line: &str| out(&format!("{line}\n"));
    if !ensure_database_container_said(&folder, &project, settings, &mut say)? {
        return Err(Failure::Usage(format!("{container} did not start with an empty database")));
    }
    prepare_fresh_database_said(&folder, fresh, &mut say)?;
    if ran {
        say_running(&start(options)?, options);
    }
    out("Finished supabase db reset.\n");
    Ok(())
}

/// `supabase test db [path…]` : the pgTAP tests (`*.sql`, `*.pg`) of `supabase/tests`, or of the files and folders named,
/// run by pg_prove in Docker on the database of the project, or on the one `--db-url` names.
pub(super) fn test(options: &Options, named: &[&str]) -> Result<(), Failure> {
    if options.flag("linked") {
        return Err(Failure::Usage(
            "`test db --linked` is not done by API Maker : --db-url=<url> names a database.".to_owned(),
        ));
    }
    let folder = absolute(&options.folder())?;
    let supabase = supabase_folder(options)?;
    let tests = if named.is_empty() { vec![supabase.join("tests")] } else { named.iter().map(PathBuf::from).collect() };
    let tests: Vec<PathBuf> = tests
        .iter()
        .map(|path| {
            am_core::files::canonical(path).map_err(|_| {
                format!("{} : no such file or folder (`supabase test new <name>` writes a test)", path.display())
            })
        })
        .collect::<Result<_, _>>()?;

    let mut context = context_of(&folder)?;
    let own = context.project.db_docker.is_some() && context.project.db_url.is_none();
    let mut run = vec!["run".to_owned(), "--rm".to_owned()];
    let database = match options.get("db-url") {
        None if own => {
            // Beside the database, whatever the machine is.
            run.extend(["--network".to_owned(), format!("container:am-db-{}", context.project.name)]);
            "postgresql://postgres:postgres@127.0.0.1:5432/postgres".to_owned()
        }
        given => {
            if let Some(url) = given {
                url.clone_into(&mut context.db_url);
            }
            if cfg!(target_os = "linux") {
                run.extend(["--network".to_owned(), "host".to_owned()]);
            }
            context.db_url.clone()
        }
    };
    for (name, value) in cli::postgres_environment(&database)? {
        let of_this_machine = name == "PGHOST" && matches!(value.as_str(), "127.0.0.1" | "localhost" | "[::1]");
        let beside = run.contains(&"--network".to_owned());
        let value = if of_this_machine && !beside { "host.docker.internal".to_owned() } else { value };
        run.extend(["-e".to_owned(), format!("{name}={value}")]);
    }
    // The whole folder of the project goes in, for the files a test includes (`\ir ../helpers.sql`).
    let inside = |path: &Path| path.to_string_lossy().trim_start_matches(r"\\?\").replace('\\', "/").replace(':', "");
    let mut mounted: Vec<&Path> = vec![supabase.as_path()];
    mounted.extend(tests.iter().map(PathBuf::as_path).filter(|path| !path.starts_with(&supabase)));
    for path in mounted {
        run.extend(["-v".to_owned(), format!("{}:{}:ro", path.display(), rooted(&inside(path)))]);
    }
    run.extend([PG_PROVE, "pg_prove", "--ext", ".pg", "--ext", ".sql", "-r"].map(str::to_owned));
    if options.flag("debug") {
        run.push("--verbose".to_owned());
    }
    if let Some(jobs) = options.get("jobs") {
        run.extend(["--jobs".to_owned(), jobs.to_owned()]);
    }
    run.extend(tests.iter().map(|path| rooted(&inside(path))));

    // pgTAP for the time of the tests, unless the database has it.
    let rt = runtime()?;
    let ask = |sql: &str| rt.block_on(context.sql(sql, &[])).map_err(|error| error.to_string());
    let had = !ask("SELECT 1 FROM pg_extension WHERE extname = 'pgtap'")
        .map_err(|error| format!("The database does not answer (`supabase start` starts it) : {error}"))?
        .rows
        .is_empty();
    if !had {
        ask("CREATE EXTENSION IF NOT EXISTS pgtap WITH SCHEMA extensions")?;
    }
    let done = Command::new("docker").args(&run).stdin(Stdio::null()).status();
    if !had {
        ask("DROP EXTENSION IF EXISTS pgtap")?;
    }
    match done {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(Failure::Check(format!("supabase test db : pg_prove ended with {status}"))),
        Err(error) => Err(Failure::Usage(format!("Docker is needed for the tests : {error}"))),
    }
}

/// A path inside a container : it begins with a slash.
fn rooted(path: &str) -> String {
    if path.starts_with('/') { path.to_owned() } else { format!("/{path}") }
}

/// `supabase test new <name>` : an empty pgTAP test, where the Supabase CLI writes it.
pub(super) fn new_test(options: &Options, name: &str) -> Result<(), Failure> {
    let path = supabase_folder(options)?.join("tests").join(format!("{}_test.sql", checked_name(name)?));
    if path.exists() {
        return Err(Failure::Usage(format!("{} exists already", path.display())));
    }
    let made = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, NEW_TEST));
    made.map_err(|error| format!("{} : {error}", path.display()))?;
    out(&format!("Created new pgTAP test at {}\n", path.display()));
    Ok(())
}
