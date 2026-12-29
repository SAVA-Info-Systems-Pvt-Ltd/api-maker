//! `supabase migration …` and `supabase db push`, `db start`, `db query` : what brings a database to the migrations of a project, and its
//! history to the files, as the Supabase CLI does. The database is the project's own, or the one `--db-url` names.

use am_core::supabase::importer::{self, Seed};
use am_core::supabase::machine;
use am_core::supabase::migrations::{self, Migration};
use am_core::supabase::{Context, cli};
use serde_json::{Value, json};

use super::{
    Failure, Options, absolute, checked_name, confirmed, context_of, err, of_database, out, query_output, runtime,
    supabase_folder,
};

/// `supabase migration new <name>` : an empty file, or what the standard input holds (`supabase db diff | supabase migration new x`).
pub(super) fn new(options: &Options, name: &str) -> Result<(), Failure> {
    write_new(options, name, &standard_input()?)
}

/// What another program writes to this one ; nothing when a person sits there.
fn standard_input() -> Result<String, Failure> {
    use std::io::{IsTerminal as _, Read as _};
    let mut text = String::new();
    let mut input = std::io::stdin();
    if !input.is_terminal() {
        input.read_to_string(&mut text).map_err(|error| format!("the standard input : {error}"))?;
    }
    Ok(text)
}

pub(super) fn write_new(options: &Options, name: &str, text: &str) -> Result<(), Failure> {
    // (The Supabase CLI takes a name of several words ; a slash would name a folder.)
    if name.trim().is_empty() || name.contains(['/', '\\']) {
        checked_name(name)?;
    }
    let folder = supabase_folder(options)?.join("migrations");
    std::fs::create_dir_all(&folder).map_err(|error| format!("{} : {error}", folder.display()))?;
    let path = folder.join(format!("{}_{name}.sql", chrono::Utc::now().format("%Y%m%d%H%M%S")));
    std::fs::write(&path, text).map_err(|error| format!("{} : {error}", path.display()))?;
    out(&format!("Created new migration at {}\n", path.display()));
    Ok(())
}

/// `supabase migration list` : the files beside the history of the database.
pub(super) fn list(options: &Options) -> Result<(), Failure> {
    let context = of_database(options)?;
    let files = migrations::files(&context.folder);
    let applied = runtime()?.block_on(migrations::applied(&context))?;
    let mut lines: Vec<(&str, &str, &str)> = Vec::new();
    for file in &files {
        let remote = if applied.contains(&file.version) { file.version.as_str() } else { "" };
        lines.push((&file.version, remote, &file.name));
    }
    lines.extend(
        applied.iter().filter(|ran| files.iter().all(|file| file.version != **ran)).map(|ran| ("", ran.as_str(), "")),
    );
    lines.sort_by_key(|(local, remote, _)| if local.is_empty() { *remote } else { *local });
    if options.wants_json() {
        let time = |(local, remote, _): &(&str, &str, &str)| time_of(if local.is_empty() { remote } else { local });
        let listed: Vec<Value> =
            lines.iter().map(|line| json!({ "local": line.0, "remote": line.1, "time": time(line) })).collect();
        out(&format!("{}\n", json!({ "migrations": listed })));
        return Ok(());
    }
    out(&format!("  {:<16} | {:<16} | Name\n", "Local", "Remote"));
    for (local, remote, name) in lines {
        out(format!("  {local:<16} | {remote:<16} | {name}").trim_end());
        out("\n");
    }
    Ok(())
}

/// The time of a version, when it is one (`20260101000000`).
fn time_of(version: &str) -> String {
    chrono::NaiveDateTime::parse_from_str(version, "%Y%m%d%H%M%S")
        .map_or_else(|_| version.to_owned(), |time| time.format("%Y-%m-%d %H:%M:%S").to_string())
}

/// The migrations the database has not run. `strictly` : as the Supabase CLI, not one which is older than one it ran, unless
/// `--include-all`, and none while the history names one without a file.
fn pending(
    options: &Options,
    context: &Context,
    rt: &tokio::runtime::Runtime,
    strictly: bool,
) -> Result<Vec<Migration>, Failure> {
    let compared = migrations::compare(migrations::files(&context.folder), &rt.block_on(migrations::applied(context))?);
    let missing = compared.without_file.join(" ");
    if !missing.is_empty() {
        let said = format!(
            "The database ran migrations which have no file here : {missing}\n\
             Bring your repository up to date, or write the history right :\n  supabase migration repair --status reverted {missing}"
        );
        if strictly {
            return Err(Failure::Check(said));
        }
        err(&format!("Warning: {said}\n"));
    }
    if !compared.earlier.is_empty() && !options.flag("include-all") {
        let files: Vec<String> = compared.earlier.iter().map(|file| format!("  {}", file.file())).collect();
        let said = format!("Migrations older than the last one the database ran :\n{}", files.join("\n"));
        if strictly {
            return Err(Failure::Check(format!("{said}\n--include-all applies them too.")));
        }
        err(&format!("Warning: {said}\nThey are applied now.\n"));
    }
    Ok(compared.pending)
}

fn applying(migration: &Migration) {
    err(&format!("Applying migration {}...\n", migration.file()));
}

/// `supabase migration up` : the migrations the database has not run, the older ones too.
pub(super) fn up(options: &Options) -> Result<(), Failure> {
    let context = of_database(options)?;
    let rt = runtime()?;
    let pending = pending(options, &context, &rt, false)?;
    if pending.is_empty() {
        out("Local database is up to date.\n");
        return Ok(());
    }
    rt.block_on(migrations::apply(&context, &pending, applying))?;
    for migration in pending {
        out(&format!("Applied migration {}\n", migration.version));
    }
    Ok(())
}

/// `supabase db push [--dry-run] [--include-all] [--include-seed] [--include-roles] [--skip-vault]`.
pub(super) fn push(options: &Options) -> Result<(), Failure> {
    let context = of_database(options)?;
    let rt = runtime()?;
    let dry_run = options.flag("dry-run");
    if dry_run {
        out("DRY RUN: migrations will *not* be pushed to the database.\n");
    }
    let pending = pending(options, &context, &rt, true)?;
    let mut seeds: Vec<Seed> = Vec::new();
    if options.flag("include-seed") {
        if !context.project.seed_enabled {
            err("The seed is switched off : [db.seed] enabled = false.\n");
        }
        let (found, warnings) = rt.block_on(importer::pending_seeds(&context))?;
        seeds = found;
        for warning in warnings {
            err(&format!("WARN: {warning}\n"));
        }
    }
    let roles = options.flag("include-roles") && importer::roles_file(&context.folder).is_some();
    if pending.is_empty() && seeds.is_empty() && !roles {
        out("Local database is up to date.\n");
        return Ok(());
    }
    if dry_run {
        if roles {
            out("Would create custom roles supabase/roles.sql...\n");
        }
        if !pending.is_empty() {
            out("Would push these migrations:\n");
        }
        for migration in &pending {
            out(&format!(" • {}\n", migration.file()));
        }
        if !seeds.is_empty() {
            out("Would seed these files:\n");
        }
        for seed in &seeds {
            out(&format!(" • {}{}\n", seed.file, if seed.is_known { " (hash update)" } else { "" }));
        }
        out("Finished supabase db push.\n");
        return Ok(());
    }
    if options.get("db-url").is_some() {
        let names: Vec<String> = pending.iter().map(|migration| format!(" • {}", migration.file())).collect();
        let asks = format!("Do you want to push these migrations to that database?\n{}\n", names.join("\n"));
        if !confirmed(options, &asks, true) {
            return Err(Failure::Check("Nothing was pushed.".to_owned()));
        }
    }
    if roles {
        out("Seeding globals from roles.sql...\n");
        rt.block_on(importer::run_roles(&context))?;
    }
    if !options.flag("skip-vault") && !pending.is_empty() && !context.project.vault.is_empty() {
        out("Updating vault secrets...\n");
        rt.block_on(importer::write_vault(&context))?;
    }
    if pending.is_empty() {
        out("Schema migrations are up to date.\n");
    }
    rt.block_on(migrations::apply(&context, &pending, |migration| {
        out(&format!("Applying migration {}...\n", migration.file()));
    }))?;
    for seed in &seeds {
        out(&if seed.is_known {
            format!("Updating seed hash to {}...\n", seed.file)
        } else {
            format!("Seeding data from {}...\n", seed.file)
        });
        rt.block_on(importer::run_seed(&context, seed))?;
    }
    out("Finished supabase db push.\n");
    Ok(())
}

/// `supabase migration repair [<version> …] --status applied|reverted`.
pub(super) fn repair(options: &Options, versions: &[&str]) -> Result<(), Failure> {
    let are_applied = match options.get("status") {
        Some("applied") => true,
        Some("reverted") => false,
        _ => return Err(Failure::Usage("--status is applied or reverted".to_owned())),
    };
    let context = of_database(options)?;
    if versions.is_empty()
        && !confirmed(options, "Make the whole history of the migrations what the files here are?", true)
    {
        return Err(Failure::Check("The history stays as it is.".to_owned()));
    }
    let versions: Vec<String> = versions.iter().map(|version| (*version).to_owned()).collect();
    runtime()?.block_on(migrations::repair(&context, &versions, are_applied))?;
    if !versions.is_empty() {
        let status = if are_applied { "applied" } else { "reverted" };
        out(&format!("Repaired migration history: [{}] => {status}\n", versions.join(" ")));
    }
    out("Finished supabase migration repair.\n");
    Ok(())
}

/// `supabase migration fetch` : the files of the migrations the history of the database keeps.
pub(super) fn fetch(options: &Options) -> Result<(), Failure> {
    let context = of_database(options)?;
    let folder = supabase_folder(options)?.join("migrations");
    let history = runtime()?.block_on(migrations::history(&context))?;
    let files: Vec<(String, String)> = history.iter().map(migrations::written_again).collect();
    let differ: Vec<&str> = files
        .iter()
        .filter(|(name, text)| std::fs::read_to_string(folder.join(name)).is_ok_and(|there| there != *text))
        .map(|(name, _)| name.as_str())
        .collect();
    if !differ.is_empty() {
        let asks = format!("Write over these files of supabase/migrations?\n  {}\n", differ.join("\n  "));
        if !confirmed(options, &asks, true) {
            return Err(Failure::Check("Nothing was written.".to_owned()));
        }
    }
    std::fs::create_dir_all(&folder).map_err(|error| format!("{} : {error}", folder.display()))?;
    for (name, text) in &files {
        std::fs::write(folder.join(name), text).map_err(|error| format!("{name} : {error}"))?;
    }
    out(&format!("{} migration(s) of the history are in {}\n", files.len(), folder.display()));
    Ok(())
}

/// `supabase db start` : the database of the project alone, prepared when it is new.
pub(super) fn start_database(options: &Options) -> Result<(), Failure> {
    if options.get("from-backup").is_some() {
        return Err(Failure::Usage(
            "`db start --from-backup` is not done by API Maker : `supabase import` brings a database with its data, `psql` a dump."
                .to_owned(),
        ));
    }
    let folder = absolute(&options.folder())?;
    let project = machine::project_of(&folder)?;
    if let Some(docker) = project.db_docker.as_ref().filter(|_| project.db_url.is_none()) {
        let mut say = |line: &str| out(&format!("{line}\n"));
        if machine::ensure_database_container_said(&folder, &project, docker, &mut say)? {
            machine::prepare_fresh_database_said(&folder, &machine::Fresh::default(), &mut say)?;
        }
    }
    let context = context_of(&folder)?;
    runtime()?
        .block_on(context.sql("SELECT 1", &[]))
        .map_err(|error| format!("the database does not answer : {error}"))?;
    out("The database runs.\n");
    Ok(())
}

/// `supabase db query [<sql>] [--file <file>] [--read-only] [-o table|json|csv]`.
pub(super) fn query(options: &Options, given: Option<&str>) -> Result<(), Failure> {
    let context = of_database(options)?;
    let sql = match (given, options.get("file")) {
        (Some(sql), _) => sql.to_owned(),
        (None, Some(file)) => std::fs::read_to_string(file).map_err(|error| format!("{file} : {error}"))?,
        (None, None) => standard_input()?,
    };
    let word = am_supabase::import::sql::words(&sql).into_iter().next().unwrap_or_default().to_uppercase();
    if word.is_empty() {
        return Err(Failure::Usage(
            "No SQL : `supabase db query \"select 1\"`, --file=<file>, or the standard input".to_owned(),
        ));
    }
    let reads = ["SELECT", "WITH", "VALUES", "TABLE", "SHOW", "EXPLAIN"];
    let read_only = options.flag("read-only");
    if read_only && !reads.contains(&word.as_str()) {
        return Err(Failure::Check(format!("--read-only takes {} (not {word})", reads.join(", "))));
    }
    let found = runtime()?
        .block_on(cli::query(&context, &sql, read_only))
        .map_err(|error| Failure::Check(format!("failed to execute query: {error}")))?;
    out(&query_output::written(found, &sql, options.get("output").unwrap_or("table"))?);
    Ok(())
}
