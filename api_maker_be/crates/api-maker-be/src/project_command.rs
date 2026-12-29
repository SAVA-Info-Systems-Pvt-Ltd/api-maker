//! `api_maker_be project <verb>` : the commands of a project folder (`api_maker/`), and the ones made for Supabase
//! projects (`api_maker_be project supabase <verb>`). The npm `api-maker` passes its verbs here, so every language
//! gets the same commands.
//!
//! The engine of a folder runs once : `dev` in the foreground, `start` in the background (its log in
//! `.run/engine.log`). A running engine describes itself in `.run/engine.json` ; `attach` finds it (it answers on its
//! port), or starts one and waits for it. Exit codes : 0 done, 1 a check failed, 2 the command could not be done.

mod query_output;
mod supabase_database;
mod supabase_functions;
mod supabase_handed;
mod supabase_keys;
mod supabase_migrate;
mod supabase_migrations;
mod supabase_storage;

use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use am_core::supabase::machine::{self, ensure_database_container_said, prepare_fresh_database_said, vault_key};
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
  supabase status [-o pretty|env|json|toml|yaml] [--override-name api.url=MY_URL]
                                              With the names `supabase status` prints. Ends with 1 when no engine runs.
  supabase gen types typescript [--schema=public,…]   The Database type, as `supabase gen types typescript`.
  supabase gen bearer-jwt --role <role> [--sub <id>] [--exp <time>] [--valid-for 30m] [--payload <json>]
                                              A token to try the API with, signed with the project's signing key.
  supabase gen signing-key [--algorithm ES256|RS256] [--append]
                                              A new signing key : into the file signing_keys_path of [auth] names, else printed.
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
  supabase migration new <name>               A new file of ../supabase/migrations, empty or with what the standard input holds.
  supabase migration list | up                The migrations of migrations/ and ../supabase/migrations beside the ones the
                                              database ran ; up : applies the new ones.
  supabase migration down [--last=1]          The database made again without the last migrations it ran (as db reset).
  supabase migration repair [<version> …] --status=applied|reverted
                                              Writes the history right, and runs nothing.
  supabase migration fetch                    The files of the migrations, from the history of the database.
  supabase db push [--dry-run] [--include-all] [--include-seed] [--include-roles] [--skip-vault]
                                              Applies the new migrations, as Supabase's own command does on a project.
  supabase db query [\"<sql>\"] [--file=<file>] [--read-only] [-o table|json|csv]
                                              Runs a statement.
  supabase db start                           The database of the project alone.
  supabase db reset [--no-seed] [--version=<version> | --last=<n>] [--sql-paths=<file> …]
                                              The database made again from the migrations and the seed : what it held is
                                              gone, the files of Storage too. Only the one API Maker runs in Docker for
                                              this folder.
  (--db-url=<url> names another database, for migration list | up | repair | fetch, db push, db query and gen types.)
  supabase test db [<file or folder> …] [--db-url=<url>]
                                              The pgTAP tests of ../supabase/tests, run by pg_prove in Docker.
  supabase test new <name>                    Writes ../supabase/tests/<name>_test.sql.
  supabase functions new <name> [--auth=none|apikey|user] | list | serve
  supabase functions deploy [<name> …] [--no-verify-jwt] [--prune]
                                              The engine serves what ../supabase/functions holds now (its copy in
                                              edge_functions/).
  supabase functions download [<name>]        That copy back into ../supabase/functions.
  supabase functions delete <name>            The engine serves it no longer ; ../supabase/functions stays.
  supabase secrets set NAME=VALUE … [--env-file=<file>]   Secrets of the Edge Functions, in edge_functions/.env
                                              (yours only, never committed) : read within seconds.
  supabase secrets list [-o json]             Their names and SHA-256 digests, never a value.
  supabase secrets unset NAME …
  supabase storage pull --from=<url> [--key=<secret key>] [--bucket=a,b] [--force] [--dry-run] [--parallel=4]
                                              The bytes of Storage's files, from the Supabase project : the database
                                              came with their rows only. Kept under the versions of the rows. The key :
                                              --key, else SUPABASE_SECRET_KEY or SUPABASE_SERVICE_ROLE_KEY.
  supabase storage ls | cp | mv | rm [-r] ss:///bucket/folder/file …
                                              The files of Storage (cp : from this machine, or to it).
  supabase seed buckets                       The buckets of [storage.buckets], with their files.
  supabase logs                               The end of the engine's log, as logs.
  supabase db diff | dump | lint | pull | advisors | schema …, migration squash, inspect …, issues, gen types --lang=…,
  config validate | convert
                                              Done by Supabase's own command line (node_modules/.bin/supabase, or the
                                              one of the machine), told where the database of this project is.
  supabase doctor                             What ../supabase uses, and how each finding is fixed.

--dir : the api_maker folder ; by default ./api_maker (or the current folder when it holds config.toml).
";

/// The options which take no value : `--plan supabase` is never the value `supabase` of `--plan`. (`remote` may have one after `=`.)
const FLAGS: [&str; 42] = [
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
    "no-seed",
    "all",
    "append",
    "experimental",
    "ignore-health-check",
    "include-all",
    "include-roles",
    "include-seed",
    "inspect",
    "inspect-main",
    "interactive",
    "legacy-bundle",
    "no-backup",
    "no-verify-jwt",
    "prune",
    "read-only",
    "recursive",
    "remote",
    "skip-vault",
    "use-api",
    "use-docker",
    "use-orioledb",
];

/// The options of one letter.
const SHORT: [(char, &str); 9] = [
    ('f', "file"),
    ('i', "interactive"),
    ('j', "jobs"),
    ('o', "output"),
    ('p', "password"),
    ('r', "recursive"),
    ('s', "schema"),
    ('t', "template"),
    ('x', "exclude"),
];

/// The options any command of Supabase takes, which change nothing here.
const OF_EVERY_COMMAND: [&str; 16] = [
    "agent",
    "create-ticket",
    "debug",
    "dir",
    "dns-resolver",
    "experimental",
    "json",
    "local",
    "log-level",
    "network-id",
    "output",
    "output-format",
    "profile",
    "workdir",
    "yes",
    "stack",
];

/// The options each command of Supabase follows, by its first words. Another one is said, never passed over in silence.
const FOLLOWED: &[(&str, &[&str])] = &[
    ("db push", &["db-url", "dry-run", "include-all", "include-roles", "include-seed", "skip-vault"]),
    ("db query", &["db-url", "file", "read-only"]),
    ("db reset", &["db-url", "last", "linked", "no-seed", "sql-paths", "version"]),
    ("db start", &["from-backup"]),
    // (Nothing is bundled here, and one file goes after the other.)
    ("functions deploy", &["jobs", "legacy-bundle", "no-verify-jwt", "prune", "use-api", "use-docker"]),
    ("functions download", &["legacy-bundle", "use-api", "use-docker"]),
    ("functions new", &["auth"]),
    ("gen bearer-jwt", &["exp", "payload", "role", "sub", "valid-for"]),
    ("gen signing-key", &["algorithm", "append"]),
    ("gen types", &["db-url", "lang", "query-timeout", "schema"]),
    ("logs", &["lines"]),
    ("migration down", &["db-url", "last"]),
    ("migration fetch", &["db-url"]),
    ("migration list", &["db-url"]),
    ("migration repair", &["db-url", "status"]),
    ("migration up", &["db-url", "include-all"]),
    ("secrets set", &["env-file"]),
    ("status", &["override-name"]),
    ("storage cp", &["cache-control", "content-type", "jobs", "recursive"]),
    ("storage ls", &["recursive"]),
    ("storage mv", &["recursive"]),
    ("storage pull", &["bucket", "dry-run", "force", "from", "key", "parallel"]),
    ("storage rm", &["recursive"]),
    ("test db", &["db-url", "jobs", "linked"]),
    ("test new", &["template"]),
];

/// How long `start` waits for the engine to answer.
const START_PATIENCE: Duration = Duration::from_secs(180);
/// How long `stop` waits for the engine to go.
const STOP_PATIENCE: Duration = Duration::from_secs(30);

/// Runs a verb ; what is said goes to the standard output, errors to the standard error.
pub(crate) fn command(args: &[String]) -> ExitCode {
    if asks_for_help(args) {
        out(HELP);
        return ExitCode::SUCCESS;
    }
    let options = Options::parse(args);
    let verbs: Vec<&str> = options.verbs.iter().map(String::as_str).collect();
    for said in options.passed_over() {
        err(&format!("Warning: {said}\n"));
    }
    let done = match verbs.as_slice() {
        [] | ["help"] | ["supabase", "help"] | ["supabase"] => {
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
        ["supabase", "gen", "types", language @ ..] if is_typescript(&options, language) => gen_types(&options),
        ["supabase", "gen", "signing-key"] => supabase_keys::signing_key(&options),
        ["supabase", "gen", "bearer-jwt"] => supabase_keys::bearer_token(&options),
        ["supabase", "init"] => init(&options, true).and_then(|()| convert(&options)),
        // `import` and `migrate` are one verb : the whole move. Only the converter : `--convert-only` (or `--dry-run`).
        ["supabase", "import" | "migrate"] if options.flag("convert-only") || options.flag("dry-run") => {
            convert(&options)
        }
        ["supabase", "import" | "migrate"] => supabase_migrate::migrate(&options),
        ["supabase", "restore"] => supabase_migrate::restore(&options),
        ["supabase", "migration" | "migrations", "up"] => supabase_migrations::up(&options),
        ["supabase", "migration" | "migrations", "new", name] => supabase_migrations::new(&options, name),
        ["supabase", "migration" | "migrations", "list"] => supabase_migrations::list(&options),
        ["supabase", "migration" | "migrations", "down"] => supabase_database::down(&options),
        ["supabase", "migration" | "migrations", "repair", versions @ ..] => {
            supabase_migrations::repair(&options, versions)
        }
        ["supabase", "migration" | "migrations", "fetch"] => supabase_migrations::fetch(&options),
        ["supabase", "db", "push"] => supabase_migrations::push(&options),
        ["supabase", "db", "query"] => supabase_migrations::query(&options, None),
        ["supabase", "db", "query", sql] => supabase_migrations::query(&options, Some(sql)),
        ["supabase", "db", "start"] => supabase_migrations::start_database(&options),
        ["supabase", "db", "reset"] => supabase_database::reset(&options),
        ["supabase", "test", "db", paths @ ..] => supabase_database::test(&options, paths),
        ["supabase", "test", "new", name] => supabase_database::new_test(&options, name),
        ["supabase", "functions", "new", name] => supabase_functions::new(&options, name),
        ["supabase", "functions", "list"] => supabase_functions::list(&options),
        ["supabase", "functions", "deploy", names @ ..] => supabase_functions::deploy(&options, names),
        ["supabase", "functions", "delete", name] => supabase_functions::delete(&options, name),
        ["supabase", "functions", "download"] => supabase_functions::download(&options, None),
        ["supabase", "functions", "download", name] => supabase_functions::download(&options, Some(name)),
        ["supabase", "secrets", "set", given @ ..] => secrets_set(&options, given),
        ["supabase", "secrets", "list"] => secrets_list(&options),
        ["supabase", "secrets", "unset", names @ ..] => secrets_unset(&options, names),
        ["supabase", "storage", "pull"] => storage_pull(&options),
        ["supabase", "storage", "ls"] => supabase_storage::list(&options, None),
        ["supabase", "storage", "ls", path] => supabase_storage::list(&options, Some(path)),
        ["supabase", "storage", "cp", from, to] => supabase_storage::copy(&options, from, to),
        ["supabase", "storage", "mv", from, to] => supabase_storage::move_to(&options, from, to),
        ["supabase", "storage", "rm", files @ ..] => supabase_storage::remove(&options, files),
        ["supabase", "seed", "buckets"] => supabase_storage::seed_buckets(&options),
        ["supabase", "logs"] => logs(&options),
        ["supabase", verbs @ ..] if supabase_handed::is_handed(verbs) => supabase_handed::hand_on(&options, args),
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
        Err(Failure::Ended(code)) => ExitCode::from(code),
    }
}

/// `--help` after any verb is a question : `supabase restore --help` says what `restore` does, and restores nothing.
fn asks_for_help(args: &[String]) -> bool {
    args.iter().any(|argument| matches!(argument.as_str(), "--help" | "-h"))
}

/// Writes to the standard output : what a person or a script asked for.
fn out(text: &str) {
    let _ = std::io::stdout().write_all(text.as_bytes());
}

/// Writes to the standard error : what went wrong.
fn err(text: &str) {
    let _ = std::io::stderr().write_all(text.as_bytes());
}

/// Asks before something which can not be taken back. `--yes` says yes ; where nobody sits at a terminal, `by_default` is the answer, as
/// for the Supabase CLI.
fn confirmed(options: &Options, question: &str, by_default: bool) -> bool {
    use std::io::IsTerminal as _;
    if options.flag("yes") || std::env::var("SUPABASE_YES").is_ok_and(|said| said == "1" || said == "true") {
        return true;
    }
    if !std::io::stdin().is_terminal() {
        return by_default;
    }
    err(&format!("{question} [{}] ", if by_default { "Y/n" } else { "y/N" }));
    let mut answer = String::new();
    let _ = std::io::stdin().read_line(&mut answer);
    match answer.trim().to_lowercase().as_str() {
        "" => by_default,
        said => matches!(said, "y" | "yes"),
    }
}

/// Why a verb failed : a check which found problems (1), the verb could not be done (2), or another program did it and ended with this
/// code (it said why).
enum Failure {
    Check(String),
    Usage(String),
    Ended(u8),
}

impl Failure {
    /// What it says.
    fn said(self) -> String {
        match self {
            Self::Check(said) | Self::Usage(said) => said,
            Self::Ended(code) => format!("it ended with {code}"),
        }
    }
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
                    // (`--remote=<url>` is what version 3 of the Supabase CLI calls `--db-url`.)
                    Some(("remote", url)) if url.contains("://") => {
                        options.named.push(("db-url".to_owned(), url.to_owned()));
                    }
                    Some((name, value)) => options.named.push((name.to_owned(), value.to_owned())),
                    // `--schema public,reporting` : a value follows, unless the option is a flag.
                    None if !FLAGS.contains(&option) && given.peek().is_some_and(|next| !next.starts_with('-')) => {
                        let value = given.next().cloned().unwrap_or_default();
                        options.named.push((option.to_owned(), value));
                    }
                    None => options.named.push((option.to_owned(), "true".to_owned())),
                }
            } else if let Some(letter) = argument.strip_prefix('-').and_then(|short| short.chars().next()) {
                // `-o json`, `-o=json`, `-ojson` ; `-r` takes no value.
                let name = SHORT.iter().find(|(short, _)| *short == letter);
                let name = name.map_or_else(|| letter.to_string(), |(_, name)| (*name).to_owned());
                let rest = argument.get(1 + letter.len_utf8()..).unwrap_or_default();
                let value = if FLAGS.contains(&name.as_str()) {
                    "true".to_owned()
                } else if rest.is_empty() {
                    given.next().cloned().unwrap_or_default()
                } else {
                    rest.strip_prefix('=').unwrap_or(rest).to_owned()
                };
                options.named.push((name, value));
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

    /// `-o json`, `--output-format json` (version 3 of the Supabase CLI), `--json`.
    fn wants_json(&self) -> bool {
        self.flag("json") || self.get("output") == Some("json") || self.get("output-format") == Some("json")
    }

    /// The options of a Supabase command which are not followed, each with a word on it : never passed over in silence.
    fn passed_over(&self) -> Vec<String> {
        let words = match self.verbs.as_slice() {
            [first, words @ ..] if first == "supabase" => words.join(" "),
            _ => return Vec::new(),
        };
        let verbs: Vec<&str> = self.verbs.iter().skip(1).map(String::as_str).collect();
        // (`import`, `migrate` and `restore` are API Maker's own ; what is handed on is told everything.)
        let own = ["import", "migrate", "restore", "init", "doctor"].iter().any(|verb| verbs.first() == Some(verb));
        if own || verbs.is_empty() || (supabase_handed::is_handed(&verbs) && !words.starts_with("gen types")) {
            return Vec::new();
        }
        let words = words.replacen("migrations ", "migration ", 1);
        let followed = FOLLOWED.iter().find(|(verbs, _)| words.starts_with(verbs)).map_or(&[][..], |(_, names)| names);
        let mut said: Vec<String> = Vec::new();
        for (name, _) in &self.named {
            if OF_EVERY_COMMAND.contains(&name.as_str()) || followed.contains(&name.as_str()) {
                continue;
            }
            let why = match (name.as_str(), words.as_str()) {
                ("exclude" | "ignore-health-check", _) => "the services of Supabase are one program here",
                ("no-backup", "stop") => "the database is kept : `npx api-maker supabase db reset` makes it again",
                ("all" | "project-id", "stop") => "the engine of this folder is stopped",
                (
                    "env-file" | "import-map" | "inspect" | "inspect-mode" | "inspect-main" | "no-verify-jwt",
                    "functions serve",
                ) => "edge_functions/.env, and [functions.<name>] of config.toml, say it",
                ("remote" | "linked" | "project-ref" | "password", _) => {
                    "it names a project of supabase.com : the project of this folder is meant (--db-url=<url> names a database)"
                }
                _ => "API Maker has no such option",
            };
            said.push(format!("--{name} is not followed by `supabase {words}` : {why}."));
        }
        said.dedup();
        said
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
    machine::absolute(folder)
}

/// The context of the project of a folder : its settings, its keys, its database.
fn context_of(folder: &Path) -> Result<Context, String> {
    machine::context_of(folder)
}

/// The project of the folder on its own database, or on the one `--db-url` names.
fn of_database(options: &Options) -> Result<Context, Failure> {
    let mut context = context_of(&options.folder())?;
    if let Some(url) = options.get("db-url") {
        url.clone_into(&mut context.db_url);
    }
    Ok(context)
}

/// Whether `gen types` is asked for TypeScript : another language is Supabase's own command line's to write.
fn is_typescript(options: &Options, language: &[&str]) -> bool {
    let of_the_option = options.get("lang").is_none_or(|lang| lang == "typescript");
    of_the_option && matches!(language, [] | ["typescript" | "ts"])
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
    // The instance of the project's database, so that the APIs of API Maker and `g.sys.db` reach its tables : the
    // importer writes its own (`supabase init`). An instance which is there already is the developer's.
    if !supabase {
        let instance = am_core::supabase::importer::INSTANCE;
        let path = folder.join("src").join("instances").join(instance).join(format!("{instance}.yaml"));
        if !path.is_file() {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|error| format!("{} : {error}", parent.display()))?;
            }
            let text = am_core::supabase::importer::instance_yaml_written_by("`api-maker init`");
            std::fs::write(&path, text).map_err(|error| format!("{} : {error}", path.display()))?;
            out(&format!("wrote {}\n", path.display()));
        }
    }
    Ok(())
}

// ───────────────────────────────────────────── dev, start, attach, stop

/// The settings the engine of a folder runs with, as defaults of its environment ([`machine::engine_defaults`]) : what
/// it does is printed.
fn engine_defaults(folder: &Path) -> Result<Vec<(String, String)>, String> {
    machine::engine_defaults(folder, &mut |line| out(&format!("{line}\n")))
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
    let mut values = cli::status_values(&context, described.as_ref(), supabase_names);
    cli::rename_status(&mut values, &options.all("override-name"))?;
    let output = if options.wants_json() { "json" } else { options.get("output").unwrap_or("pretty") };
    out(&cli::format_status(&values, output));
    if described.is_some() {
        return Ok(());
    }
    // A script asks with it whether it has to start (`supabase status || supabase start`).
    if supabase_names {
        return Err(Failure::Check(
            "No engine runs for this folder : `npx api-maker supabase start` runs it.".to_owned(),
        ));
    }
    if output == "pretty" {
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
    let context = of_database(options)?;
    let mut schemas = options.all("schema");
    if schemas.is_empty() {
        schemas.clone_from(&context.project.schemas);
    }
    let types = runtime()?.block_on(cli::gen_types(&context, &schemas))?;
    // (Beside the file, which goes to the standard output.)
    for schema in &types.missing {
        err(&format!(
            "Warning: schema \"{schema}\" is missing from the generated types: the database does not have it.\n"
        ));
    }
    out(&types.text);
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

// ───────────────────────────────────────────── what the commands of ../supabase share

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
                let (checked, fine, fix) =
                    rt.block_on(am_core::supabase::functions::home::checked(&context, functions.len()));
                found(checked, fine, fix);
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
    said_differently(&folder);
    if problems > 0 { Err(Failure::Check(format!("{problems} problem(s) found"))) } else { Ok(()) }
}

/// What of Supabase this project does not get as it is : its settings which are not followed, and what its app asked for and the
/// engine does not know. (Told, and no problem of the machine.)
fn said_differently(folder: &Path) {
    for (file, missed) in am_core::supabase::missed_settings(folder) {
        out(&format!("⚠️  {file} : {} : {}\n", am_supabase::import::names_of(&missed), missed.said));
    }
    let unmet = am_core::supabase::unmet::read(folder);
    if unmet.is_empty() {
        return;
    }
    out("⚠️  The app asked for this, and the engine does not know it :\n");
    for seen in unmet.iter().take(20) {
        let times = if seen.times == 1 { "once".to_owned() } else { format!("{} times", seen.times) };
        out(&format!("   {} : {}, {times}\n", seen.service, seen.what));
    }
    if unmet.len() > 20 {
        out(&format!("   and {} more, in {}\n", unmet.len() - 20, folder.join(".run").join("unmet.json").display()));
    }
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

    #[test]
    fn help_after_a_verb_runs_nothing() {
        let asks = |line: &str| asks_for_help(&line.split_whitespace().map(str::to_owned).collect::<Vec<_>>());
        for line in ["--help", "-h", "supabase --help", "supabase restore --help", "supabase import --db=fresh -h"] {
            assert!(asks(line), "{line}");
        }
        for line in ["", "help", "supabase restore --id=1", "supabase secrets set HELP=--help"] {
            assert!(!asks(line), "{line}");
        }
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
        let linux = machine::database_container("shop", &docker, true);
        let told = linux.iter().position(|part| part == "--add-host").expect("told of its machine");
        assert_eq!(linux[told + 1], "host.docker.internal:host-gateway");
        assert_eq!(linux.last(), Some(&docker.image), "the image is the last one : Supabase's own start follows");
        let other = machine::database_container("shop", &docker, false);
        assert!(!other.contains(&"--add-host".to_owned()), "Docker Desktop and OrbStack name it themselves");
        // Another PostgreSQL is told to replicate logically, after its image.
        let plain = machine::database_container(
            "shop",
            &am_supabase::config::DockerDatabase { image: "postgres:17".to_owned(), ..docker },
            true,
        );
        assert_eq!(plain[plain.len() - 4..], ["postgres:17", "postgres", "-c", "wal_level=logical"]);
    }

    #[test]
    fn the_redis_of_a_project_is_told_to_the_sandboxes() {
        let setting = |beside| serde_json::from_str::<Value>(&machine::redis_in_docker(6380, beside)).unwrap();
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
        // `-r` takes no value, `-ojson` holds its own ; what version 3 calls `--remote=<url>` is `--db-url`.
        let options = parsed("supabase storage cp -r docs ss:///files/docs -j 4 --content-type text/plain");
        assert_eq!(options.verbs, ["supabase", "storage", "cp", "docs", "ss:///files/docs"]);
        assert!(options.flag("recursive") && options.get("jobs") == Some("4"));
        assert!(parsed("supabase status -ojson").wants_json() && parsed("supabase status -o=json").wants_json());
        assert!(parsed("supabase migration list --output-format json").wants_json());
        let options = parsed("supabase db push --remote=postgresql://u:p@h:5432/d --dry-run");
        assert_eq!(options.get("db-url"), Some("postgresql://u:p@h:5432/d"));
        let options = parsed("supabase db push --remote --include-all");
        assert!(options.get("db-url").is_none() && options.flag("remote") && options.flag("include-all"));
    }

    #[test]
    fn an_option_which_is_not_followed_is_said() {
        for followed in [
            "supabase db push --include-all --dry-run --debug",
            "supabase migration up --local",
            "supabase migrations list -o json",
            "supabase functions deploy hello --no-verify-jwt --use-api",
            "supabase db diff --use-migra -f name",
            "supabase import --db=fresh --start",
            "supabase gen types --lang=go --swift-access-control=public",
            "start --exclude studio",
            "status -o env",
        ] {
            let said = parsed(followed).passed_over();
            let expected = usize::from(followed.contains("swift"));
            assert_eq!(said.len(), expected, "{followed} : {said:?}");
        }
        for (line, said) in [
            (
                "supabase start -x studio,imgproxy",
                "--exclude is not followed by `supabase start` : the services of Supabase",
            ),
            ("supabase stop --no-backup", "--no-backup is not followed by `supabase stop` : the database is kept"),
            (
                "supabase db push --linked",
                "--linked is not followed by `supabase db push` : it names a project of supabase.com",
            ),
            ("supabase functions deploy --project-ref abc", "--project-ref is not followed"),
            ("supabase functions serve --env-file .env.local", "--env-file is not followed"),
            (
                "supabase migration new x --what",
                "--what is not followed by `supabase migration new x` : API Maker has no such option",
            ),
        ] {
            let found = parsed(line).passed_over();
            assert!(found.len() == 1 && found[0].starts_with(said), "{line} : {found:?}");
        }
        // Each option of the table which takes no value is one the parser knows as such.
        for name in
            ["include-all", "include-roles", "include-seed", "skip-vault", "read-only", "append", "prune", "recursive"]
        {
            assert!(FLAGS.contains(&name) && FOLLOWED.iter().any(|(_, names)| names.contains(&name)), "{name}");
        }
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
            Err(failure) => failure.said(),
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
    fn a_database_is_made_again_only_when_it_is_the_project_s_own() {
        let app = tempfile::tempdir().unwrap();
        let own = app.path().join("api_maker");
        std::fs::create_dir_all(&own).unwrap();
        let settings = "[project]\nname = \"x\"\n\n[db]\nurl = \"postgresql://postgres@127.0.0.1:1/x\"\n";
        std::fs::write(own.join("config.toml"), settings).unwrap();
        let refused = |more: &str| {
            let options = Options::parse(&[format!("--dir={}", own.display()), more.to_owned()]);
            match supabase_database::reset(&options) {
                Err(Failure::Usage(said)) => said,
                _ => panic!("the database of a server is not made again"),
            }
        };
        assert!(refused("supabase").contains("nothing was changed"));
        for option in ["linked", "db-url"] {
            assert!(refused(&format!("--{option}=1")).contains(&format!("--{option}")));
        }
        assert!(refused("--version=20260101000000").contains("no such file"), "before anything is asked");
        assert!(refused("--last=one").contains("--last is a number"));
        assert!(refused("--last=1").contains("nothing was changed"));
    }

    #[test]
    fn a_new_test_of_the_database_is_written_beside_the_others() {
        let app = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(app.path().join("api_maker")).unwrap();
        std::fs::create_dir_all(app.path().join("supabase")).unwrap();
        let options = Options::parse(&[format!("--dir={}", app.path().join("api_maker").display())]);
        assert!(supabase_database::new_test(&options, "tasks").is_ok());
        let written = std::fs::read_to_string(app.path().join("supabase/tests/tasks_test.sql")).unwrap();
        assert!(written.starts_with("begin;\n") && written.ends_with("rollback;\n"), "{written}");
        assert!(supabase_database::new_test(&options, "tasks").is_err(), "a test is not written over");
        assert!(supabase_database::new_test(&options, "../tasks").is_err());
        // Its files are found before Docker or the database is asked.
        let none = supabase_database::test(&options, &["supabase/tests/none.sql"]);
        assert!(matches!(none, Err(Failure::Usage(said)) if said.contains("no such file")));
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
                Err(failure) => Err(failure.said()),
            }
        };
        let today = "{\n  // made by supabase init\n  \"project_id\": \"demo\",\n  \"api\": { \"port\": 54399 },\n  \"local_smtp\": { \"port\": 54398, },\n}\n";
        let config = wrote(&[("config.jsonc", today)]).unwrap();
        assert!(config.contains("name = \"demo\"") && config.contains("[api]\nport = 54399\n"), "{config}");
        assert!(config.contains("\nport = 54398\n"), "{config}");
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
    fn init_without_supabase_gives_the_project_the_instance_of_its_database() {
        let app = tempfile::tempdir().unwrap();
        let folder = app.path().join("api_maker");
        let options = parsed(&format!("init --dir={}", folder.display()));
        assert!(init(&options, false).is_ok());
        let path = folder.join("src/instances/supabase/supabase.yaml");
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.starts_with("# Written by `api-maker init` : the project's database"), "{written}");
        assert_eq!(
            written.replacen("`api-maker init`", "`api-maker supabase import`", 1),
            am_core::supabase::importer::instance_yaml(),
            "the item the importer writes"
        );
        // The developer's own instance is theirs, even with --force.
        std::fs::write(&path, "name: supabase\n").unwrap();
        assert!(init(&parsed(&format!("init --force --dir={}", folder.display())), false).is_ok());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "name: supabase\n");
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
        assert!(supabase_migrations::write_new(&options, "add_things", "select 1;\n").is_ok());
        let made: Vec<String> = std::fs::read_dir(app.path().join("supabase").join("migrations"))
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().into_string().unwrap())
            .collect();
        assert!(
            made[0].ends_with("_add_things.sql") && made[0].len() == "20260101000000_add_things.sql".len(),
            "{made:?}"
        );
        let text = std::fs::read_to_string(app.path().join("supabase").join("migrations").join(&made[0])).unwrap();
        assert_eq!(text, "select 1;\n", "what another command wrote into it");
        assert!(supabase_migrations::write_new(&options, "with words", "").is_ok(), "as Supabase takes it");
        for refused in ["../x", "a/b", " "] {
            assert!(supabase_migrations::write_new(&options, refused, "").is_err(), "{refused}");
        }
        assert!(supabase_functions::new(&options, "greet").is_ok());
        assert!(app.path().join("supabase/functions/greet/index.ts").is_file());
        assert!(supabase_functions::new(&options, "greet").is_err());
    }

    #[test]
    fn functions_are_deployed_deleted_and_brought_back() {
        let app = tempfile::tempdir().unwrap();
        let supabase = app.path().join("supabase");
        std::fs::create_dir_all(supabase.join("functions/_shared")).unwrap();
        std::fs::write(supabase.join("config.toml"), "project_id = \"demo\"\n[api]\nport = 54321\n").unwrap();
        std::fs::write(supabase.join("functions/_shared/cors.ts"), "export const cors = 1\n").unwrap();
        let folder = app.path().join("api_maker");
        let options = parsed(&format!("supabase init --dir={}", folder.display()));
        assert!(init(&options, true).is_ok());
        for name in ["one", "two"] {
            assert!(supabase_functions::new(&options, name).is_ok());
        }
        std::fs::write(supabase.join("functions/one/more.ts"), "export const more = 1\n").unwrap();
        let copy = |path: &str| std::fs::read_to_string(folder.join("edge_functions").join(path)).ok();
        let config = || std::fs::read_to_string(folder.join("config.toml")).unwrap();
        // One of them, with what all of them share.
        assert!(supabase_functions::deploy(&options, &["one"]).is_ok());
        assert!(copy("one/index.ts").is_some() && copy("one/more.ts").is_some() && copy("_shared/cors.ts").is_some());
        assert!(copy("two/index.ts").is_none());
        assert!(supabase_functions::deploy(&options, &["none"]).is_err(), "no such function");
        // All of them, after a change : the new text is there, and a file which went is gone.
        std::fs::write(supabase.join("functions/one/index.ts"), "// changed\n").unwrap();
        std::fs::remove_file(supabase.join("functions/one/more.ts")).unwrap();
        let open = parsed(&format!("supabase functions deploy --no-verify-jwt --dir={}", folder.display()));
        assert!(supabase_functions::deploy(&open, &[]).is_ok());
        assert_eq!(copy("one/index.ts").as_deref(), Some("// changed\n"));
        assert!(copy("one/more.ts").is_none() && copy("two/index.ts").is_some());
        assert!(config().contains("[functions.one]\nverify_jwt = false"), "{}", config());
        // A copy somebody changed in the panel is not written over in silence ; `download` takes it home.
        std::fs::write(folder.join("edge_functions/two/index.ts"), "// of the panel\n").unwrap();
        match supabase_functions::deploy(&options, &[]) {
            Err(failure) => assert!(failure.said().contains("edge_functions/two/index.ts")),
            Ok(()) => panic!("it is said"),
        }
        let yes = parsed(&format!("supabase functions download --yes --dir={}", folder.display()));
        assert!(supabase_functions::download(&yes, Some("two")).is_ok());
        assert_eq!(std::fs::read_to_string(supabase.join("functions/two/index.ts")).unwrap(), "// of the panel\n");
        assert!(supabase_functions::deploy(&options, &[]).is_ok(), "the same in both");
        assert!(supabase_functions::download(&yes, Some("none")).is_err());
        // Deleted : its copy goes, its source stays, and nothing serves it until it is deployed again.
        let served = || am_core::supabase::functions::names(&context_of(&folder).unwrap());
        assert_eq!(served(), ["one", "two"]);
        assert!(supabase_functions::delete(&options, "two").is_ok());
        assert_eq!(served(), ["one"]);
        assert!(copy("two/index.ts").is_none() && supabase.join("functions/two/index.ts").is_file());
        assert!(supabase_functions::delete(&options, "none").is_err());
        assert!(supabase_functions::deploy(&options, &["two"]).is_ok());
        assert_eq!(served(), ["one", "two"]);
        assert!(!config().contains("enabled = false"), "{}", config());
        // `--prune` : the ones the source does not have go, once somebody says so.
        std::fs::remove_dir_all(supabase.join("functions/two")).unwrap();
        assert!(supabase_functions::deploy(&parsed(&format!("x --prune --dir={}", folder.display())), &[]).is_ok());
        assert!(copy("two/index.ts").is_some(), "nobody said yes");
        assert!(
            supabase_functions::deploy(&parsed(&format!("x --prune --yes --dir={}", folder.display())), &[]).is_ok()
        );
        assert_eq!(served(), ["one"]);
        // A function anybody may call.
        let none = parsed(&format!("supabase functions new --auth none --dir={}", folder.display()));
        assert!(supabase_functions::new(&none, "open").is_ok());
        assert!(config().contains("[functions.open]\nverify_jwt = false"));
    }

    #[test]
    fn a_signing_key_is_written_where_the_settings_name_it() {
        let app = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(app.path().join("supabase")).unwrap();
        let settings = "project_id = \"demo\"\n[auth]\nsigning_keys_path = \"./signing_keys.json\"\n";
        std::fs::write(app.path().join("supabase/config.toml"), settings).unwrap();
        let folder = app.path().join("api_maker");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("config.toml"), "").unwrap();
        let of = |more: &str| parsed(&format!("supabase gen signing-key {more} --dir={}", folder.display()));
        let file = app.path().join("supabase/signing_keys.json");
        let keys = || serde_json::from_str::<Vec<Value>>(&std::fs::read_to_string(&file).unwrap()).unwrap();
        // (The file is not there yet : the settings name it, and nothing else of the project can be read.)
        assert!(supabase_keys::signing_key(&of("")).is_ok());
        assert!(supabase_keys::signing_key(&of("--append --algorithm RS256")).is_ok());
        let algorithms =
            |keys: &[Value]| keys.iter().map(|key| key["alg"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        assert_eq!(algorithms(&keys()), ["ES256", "RS256"]);
        let first = keys()[0].clone();
        assert!(supabase_keys::signing_key(&of("")).is_err(), "keys are not thrown away in silence");
        assert_eq!(keys()[0], first);
        assert!(supabase_keys::signing_key(&of("--yes")).is_ok());
        assert!(keys().len() == 1 && keys()[0] != first);
        assert!(supabase_keys::signing_key(&of("--algorithm HS256")).is_err());
        // A token of it, which the project takes.
        let token = |more: &str| {
            supabase_keys::bearer_token(&parsed(&format!("supabase gen bearer-jwt {more} --dir={}", folder.display())))
        };
        assert!(token("--role authenticated --sub 7a1f3c52-5bd0-4c9b-9a3e-0b6f0c0a4d11").is_ok());
        for refused in ["", "--role a --valid-for 5", "--role a --exp tomorrow", "--role a --payload x"] {
            assert!(token(refused).is_err(), "{refused}");
        }
    }
}
