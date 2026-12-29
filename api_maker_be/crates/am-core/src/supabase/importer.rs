//! `api-maker supabase import` : writes the api_maker folder of an app from its `supabase/` folder, and changes nothing
//! else. The statements of the migrations are read and named, the report says what each became
//! ([`am_supabase::import`]) ; the files are written with their owner kept (`import.lock.json`) : a file a person
//! changed stays theirs, the importer's version beside it (`.import`).
//!
//! What is written : `config.toml` (when there is none), `.gitignore`, `AGENTS.md`, each migration of Supabase in
//! `migrations/` (its SQL as it is : they are Supabase's, applied with its history, never API Maker migration scripts),
//! the Edge Functions in `edge_functions/` (with `_shared` : they are not custom APIs), the items of `src/` the account
//! of the project is made of (the instance of the project's database), `types/database.types.ts` (when the database
//! answers), `reports/import.md`, `reports/import.json` and the lock.

use std::path::{Path, PathBuf};

use am_supabase::config::{Project, WebhookMode};
use am_supabase::ident::literal;
use am_supabase::import::classify::{self, Object};
use am_supabase::import::{self as import, Decision, FunctionFound, Lock, Locked, Report, Written};

use super::functions::ENTRIES;
use super::{Context, cli, environment_of, migrations, read_settings};

/// The lock file of the importer.
pub const LOCK: &str = "import.lock.json";
/// The folder of the migrations of Supabase in the api_maker folder.
pub const MIGRATIONS: &str = "migrations";
/// The instance of the project's database in the account of the project.
pub const INSTANCE: &str = "supabase";

/// The item of the instance of the project's database : PostgreSQL, its connection string the value the engine gives
/// the project's code as `SUPABASE_DB_URL` (a secret of the environment, never written in a file).
#[must_use]
pub fn instance_yaml() -> String {
    format!(
        "# Written by `api-maker supabase import` : the project's database, so that its tables have API Maker's APIs too.\n\
name: {INSTANCE}\n\
type: POSTGRE_SQL_DB\n\
# A name of a secret of the environment of the project : its value is never in a file.\n\
connectionString: SUPABASE_DB_URL\n\
connectionStringSandbox: SUPABASE_DB_URL\n\
maxPoolConnections: 10\n\
# Each request of its APIs runs as the role of the caller's token, with its claims : the policies of PostgreSQL\n\
# decide the rows, as on /rest/v1.\n\
rowLevelSecurity:\n  enabled: true\n  claimsFrom: authSupabase\n\
active: true\n"
    )
}

/// [`instance_yaml`], said to be written by `who` (`` `api-maker init` ``) : what a project made without Supabase gets,
/// so that `g.sys.db` reaches its database too.
#[must_use]
pub fn instance_yaml_written_by(who: &str) -> String {
    instance_yaml().replacen("`api-maker supabase import`", who, 1)
}

/// The roles of a project : each one a group of the account, which the API keys of its role stand for.
pub const ROLES: [&str; 3] = ["anon", "authenticated", "service_role"];

/// The item of the group of a role : every API of the instance of the project (the policies of PostgreSQL decide the
/// rows), its WebSocket events, and for `service_role` the custom APIs too.
#[must_use]
pub fn group_yaml(role: &str) -> String {
    let custom = role == "service_role";
    // Plain SQL is the whole database : the project's code has it (`g.sys.system.executeQuery`), a key only when the
    // developer says so.
    let plain = if custom {
        "# To let the secret key send SQL of its own (\"Execute plain query\"), add under queryParams :\n\
#   systemApiNames:\n\
#     - EXECUTE_PLAIN_QUERY\n"
    } else {
        ""
    };
    format!(
        "# Written by `api-maker supabase import` : the role {role} of the project. Its API key stands for an API user of\n\
# this group ; the policies of PostgreSQL decide which rows it reads and writes.\n{plain}\
name: {role}\n\
apisRegex:\n  allInstances: false\n  allDatabases: true\n  allCollections: true\n  allInstanceApis: true\n  allFields: true\n  allCustomApis: {custom}\n  allSystemApis: false\n  allWebSocketEvents: true\n\
queryParams:\n  instanceNames:\n    - {INSTANCE}\n\
active: true\n"
    )
}

/// The item of the provider of the users of the project : its JWTs and API keys, checked with the project's keys.
#[must_use]
pub fn provider_yaml() -> String {
    "# Written by `api-maker supabase import` : the users of the project. Their JWTs (and the project's API keys) come in\n\
# x-supabase-authorization ; the code has their claims in g.req.auth.authSupabase.\n\
name: supabase\ngeneratorType: SUPABASE\n"
        .to_owned()
}

/// What the provider of the users of the project is.
#[must_use]
pub fn provider_code() -> String {
    "// Written by `api-maker supabase import` : the users of the project, checked with the project's own keys.\n\
const provider = { name: 'supabase', generatorType: 'SUPABASE' };\n\
module.exports = provider;\n"
        .to_owned()
}

/// The item of the WebSocket event of the changes of a table of the publication of Realtime.
#[must_use]
pub fn realtime_event_yaml(event: &str, table: &str) -> String {
    format!(
        "# Written by `api-maker supabase import` : the changes of {table}, as Supabase Realtime sends them. API Maker's own\n\
# WebSocket clients hear them too ; the code beside this file says who may.\n\
name: {event}\n\
apiCategory: WEB_SOCKET_EVENT\n\
authProviders:\n  - supabase\n\
versions:\n  - name: Original\n    version: \"-1\"\n    isActive: true\n"
    )
}

/// The item of the WebSocket event of a database webhook.
#[must_use]
pub fn webhook_event_yaml(event: &str, webhook: &str, table: &str) -> String {
    format!(
        "# Written by `api-maker supabase import` : the database webhook {webhook} of {table}. The engine sends it as\n\
# webhooks/{webhook}.json says, and tells this event the same payload. The code beside this file says who may hear it.\n\
name: {event}\n\
apiCategory: WEB_SOCKET_EVENT\n\
authProviders:\n  - supabase\n\
versions:\n  - name: Original\n    version: \"-1\"\n    isActive: true\n"
    )
}

/// Who may hear the changes of a table : the project's secret key, until the developer opens it.
#[must_use]
pub fn realtime_event_code(table: &str) -> String {
    format!(
        "// Written by `api-maker supabase import` : who may hear the changes of {table}.\n\
// Only the project's secret key, until you open it. g.req.auth.authSupabase holds the claims of the caller's token :\n\
// its role (anon, authenticated, service_role), its user (sub), its email...\n\
import * as T from 'types';\n\
\n\
async function main(g: T.IAMGlobal) {{\n\
    const caller = g.req.auth.authSupabase;\n\
    if (caller && caller.role === 'service_role') return {{ canConnect: true, errorText: '' }};\n\
    return {{ canConnect: false, errorText: 'Only the secret key of the project hears the changes of {table}.' }};\n\
}}\n\
module.exports = main;\n"
    )
}

/// The migration files of a project : the ones of `api_maker/migrations` (what the importer copied, or what was
/// written there), then the ones of `supabase/migrations` whose version is not there yet ; in the order of their
/// versions.
#[must_use]
pub fn migration_files(folder: &Path) -> Vec<PathBuf> {
    let version_of = |path: &PathBuf| {
        path.file_stem().map(|stem| stem.to_string_lossy().split('_').next().unwrap_or_default().to_owned())
    };
    let mut found: Vec<PathBuf> = migrations_in(&folder.join(MIGRATIONS));
    let ours: Vec<Option<String>> = found.iter().map(version_of).collect();
    if let Some(app) = folder.parent() {
        for path in migrations_in(&app.join("supabase").join("migrations")) {
            if !ours.contains(&version_of(&path)) {
                found.push(path);
            }
        }
    }
    found.sort_by_key(|path| path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default());
    found
}

/// How an import runs.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// The report only : nothing is written.
    pub dry_run: bool,
}

/// A file the importer makes : its path in the api_maker folder, what it came from, what it holds.
struct Made {
    path: String,
    source: String,
    content: Vec<u8>,
}

/// What the report says of the mails, the SMS and the hooks of Auth : the project's own provider sends them, and a
/// developer's machine needs none.
fn auth_notes(project: &Project) -> Vec<String> {
    use super::auth::hooks::{Hooks, Name, Target};
    let hooks = Hooks::of(project);
    let mut notes = Vec::new();
    match hooks.get(Name::SendEmail) {
        Ok(Some(hook)) => notes.push(format!("Mails : your hook `send_email` sends them, as on Supabase (`{}`).", hook.uri)),
        Ok(None) if project.flag("auth.email.smtp.enabled").unwrap_or(false) => {
            notes.push(
                "Mails : Supabase sent them through the SMTP server of `[auth.email.smtp]`. `npx api-maker hook new send-email` writes a function which does, with the values of these settings : before people use the app on the Internet."
                    .to_owned(),
            );
        }
        Ok(None) if project.flag("auth.email.enabled").unwrap_or(true) => notes.push(
            "Mails : your settings name no provider, and the mail server built into supabase.com is made for tests. Before people use the app on the Internet, set your own provider : `npx api-maker hook new send-email --provider=resend` (or `sendgrid`, `postmark`, `smtp`, `http`)."
                .to_owned(),
        ),
        _ => {}
    }
    let provider = ["twilio", "twilio_verify", "messagebird", "textlocal", "vonage"]
        .into_iter()
        .find(|name| project.flag(&format!("auth.sms.{name}.enabled")).unwrap_or(false));
    let phone = project.flag("auth.sms.enabled").or_else(|| project.flag("auth.sms.enable_signup")).unwrap_or(false);
    match (hooks.get(Name::SendSms), provider) {
        (Ok(Some(hook)), _) => notes.push(format!("SMS : your hook `send_sms` sends them, as on Supabase (`{}`).", hook.uri)),
        (Ok(None), Some(provider)) => {
            let name = provider.trim_end_matches("_verify");
            notes.push(format!(
                "SMS : Supabase sent them with `[auth.sms.{provider}]`. API Maker hands each code to a function of yours : `npx api-maker hook new send-sms --provider={name}` writes it, with the values of these settings."
            ));
        }
        (Ok(None), None) if phone => notes.push(
            "SMS : before people sign in by phone on the Internet, set your own provider : `npx api-maker hook new send-sms --provider=twilio` (or `messagebird`, `vonage`, `textlocal`, `http`)."
                .to_owned(),
        ),
        _ => {}
    }
    notes.push(format!(
        "On your machine nothing has to be set : the mail catcher keeps every mail and every SMS (http://127.0.0.1:{}, and the page Mail and SMS of the admin panel), so any address and any number signs in.",
        project.mail_port
    ));
    for (name, hook) in hooks.iter() {
        match hook {
            Ok(hook) if matches!(&hook.target, Target::Url(url) if url.contains(".supabase.co/functions/v1/")) => {
                let function = hook.uri.rsplit("/functions/v1/").next().unwrap_or_default();
                notes.push(format!(
                    "The hook `{}` still calls a function of your Supabase project. Yours is called with `uri = \"http://127.0.0.1:{}/functions/v1/{function}\"`, on your machine and on your server.",
                    name.setting(),
                    project.port
                ));
            }
            Ok(hook) if !matches!(name, Name::SendEmail | Name::SendSms) => {
                notes.push(format!("The hook `{}` is called as on Supabase (`{}`).", name.setting(), hook.uri));
            }
            Ok(_) => {}
            Err(why) => notes.push(format!("The hook `{}` can not be called yet : {why}", name.setting())),
        }
    }
    notes
}

/// The files of the Edge Functions of `supabase/functions` which are `wanted`, with what all of them share, as they go into
/// `edge_functions/` ; and what each of these functions is.
fn functions_of(
    supabase: &Path,
    project: &Project,
    wanted: &dyn Fn(&str) -> bool,
) -> Result<(Vec<Made>, Vec<FunctionFound>), String> {
    let functions = supabase.join("functions");
    let (mut made, mut found) = (Vec::new(), Vec::new());
    if let Some(name) = settings_of_all_functions(supabase) {
        let text = std::fs::read_to_string(supabase.join(name)).unwrap_or_default();
        made.push(Made {
            path: "edge_functions/deno.json".to_owned(),
            source: format!("supabase/{name}"),
            // The files of `functions/` it names lie beside it then.
            content: text.replace("\"./functions/", "\"./").into_bytes(),
        });
    }
    for entry in sorted_entries(&functions) {
        let name = entry.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        if name.starts_with('.') && name != NPMRC {
            continue;
        }
        if entry.is_file() {
            // `deno.json`, `import_map.json`, `.npmrc` of the functions : beside the converted ones. The secrets stay where they
            // are.
            if matches!(name.as_str(), "deno.json" | "deno.jsonc" | "import_map.json" | "deno.lock" | NPMRC) {
                made.push(Made {
                    path: format!("edge_functions/{name}"),
                    source: format!("supabase/functions/{name}"),
                    content: std::fs::read(&entry).unwrap_or_default(),
                });
            }
            continue;
        }
        let shared = name.starts_with('_');
        if !shared && !wanted(&name) {
            continue;
        }
        // `[functions.<name>] entrypoint` may start it from another file.
        let named = project.functions.get(&name).and_then(|settings| settings.entrypoint.as_deref());
        let entry_of = |file: &str| entry.join(file).is_file();
        if !shared
            && !ENTRIES.iter().any(|file| entry_of(file))
            && !named.is_some_and(|path| supabase.join(path).is_file())
        {
            continue;
        }
        let mut texts = String::new();
        for file in files_of(&entry) {
            let relative =
                file.strip_prefix(&functions).map(|path| path.to_string_lossy().replace('\\', "/")).unwrap_or_default();
            let content = std::fs::read(&file).map_err(|error| format!("{} : {error}", file.display()))?;
            if matches!(
                file.extension().and_then(|extension| extension.to_str()),
                Some("ts" | "js" | "mts" | "mjs" | "tsx" | "jsx")
            ) {
                texts.push_str(&String::from_utf8_lossy(&content));
                texts.push('\n');
            }
            made.push(Made {
                path: format!("edge_functions/{relative}"),
                source: format!("supabase/functions/{relative}"),
                content,
            });
        }
        if !shared {
            let (packages, unsupported) = import::deno_findings(&texts);
            let verify_jwt = project.functions.get(&name).is_none_or(|settings| settings.verify_jwt);
            found.push(FunctionFound { name, verify_jwt, packages, unsupported });
        }
    }
    Ok((made, found))
}

/// What [`deploy_functions`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Deployed {
    /// The functions the engine serves now as `supabase/functions` has them.
    pub functions: Vec<String>,
    /// How many files were written.
    pub written: usize,
    /// The functions `edge_functions/` has and `supabase/functions` has not.
    pub others: Vec<String>,
}

/// Brings Edge Functions of `supabase/functions` (`names`, or all of them) into `edge_functions/` of the project folder, where the engine
/// serves them from, with what they share : a file which went from the source goes there too. A copy somebody changed is said and
/// kept, unless `over` : nothing is written then.
///
/// # Errors
///
/// A function which is not there, the copies somebody changed, or a file which can not be read or written.
pub fn deploy_functions(folder: &Path, names: &[String], over: bool) -> Result<Deployed, String> {
    let app = absolute_parent(folder)?;
    let project = super::machine::project_of(folder)?;
    let (made, found) =
        functions_of(&app.join("supabase"), &project, &|name| names.is_empty() || names.iter().any(|one| one == name))?;
    if let Some(missing) = names.iter().find(|name| found.iter().all(|function| function.name != **name)) {
        return Err(format!("supabase/functions/{missing} : no such function"));
    }
    let mut lock = lock_of(folder);
    let decided: Vec<(Decision, &Made)> = made
        .iter()
        .map(|file| {
            let there = std::fs::read(folder.join(&file.path)).ok();
            (import::decide(&lock, &file.path, there.as_deref(), &file.content), file)
        })
        .collect();
    let theirs: Vec<&str> = decided
        .iter()
        .filter(|(decision, _)| *decision == Decision::Theirs)
        .map(|(_, file)| file.path.as_str())
        .collect();
    if !over && !theirs.is_empty() {
        return Err(format!(
            "Changed in {} since they came from supabase/functions, and not the same there :\n  {}\n\
             `functions download` takes these changes into supabase/functions ; --yes writes over them.",
            folder.join(super::functions::FOLDER).display(),
            theirs.join("\n  ")
        ));
    }
    let mut deployed = Deployed::default();
    for (decision, file) in decided {
        if decision != Decision::Same {
            write(&folder.join(&file.path), &file.content)?;
            deployed.written += 1;
        }
        let locked = Locked { source: file.source.clone(), hash: import::hash(&file.content) };
        lock.files.insert(file.path.clone(), locked);
    }
    deployed.functions = found.into_iter().map(|function| function.name).collect();
    // What the copy has besides : a file whose source went, as long as nobody changed it.
    let of = |path: &str| {
        path.strip_prefix("edge_functions/").and_then(|path| path.split_once('/')).map(|(name, _)| name.to_owned())
    };
    let gone: Vec<String> = lock
        .files
        .keys()
        .filter(|path| of(path).is_some_and(|name| deployed.functions.contains(&name)))
        .filter(|path| made.iter().all(|file| file.path != **path))
        .cloned()
        .collect();
    for path in gone {
        let file = folder.join(&path);
        if std::fs::read(&file)
            .is_ok_and(|there| lock.files.get(&path).is_some_and(|one| one.hash == import::hash(&there)))
        {
            std::fs::remove_file(&file).map_err(|error| format!("{} : {error}", file.display()))?;
        }
        lock.files.remove(&path);
    }
    save_lock(folder, &lock)?;
    // Served again, when `functions delete` had switched it off.
    for name in &deployed.functions {
        serve_function(folder, name, true)?;
    }
    let source = app.join("supabase").join("functions");
    let others = sorted_entries(&folder.join(super::functions::FOLDER)).into_iter().filter(|path| path.is_dir());
    let others = others.filter_map(|path| path.file_name().map(|name| name.to_string_lossy().into_owned()));
    deployed.others = others.filter(|name| !name.starts_with(['_', '.']) && !source.join(name).is_dir()).collect();
    Ok(deployed)
}

/// Takes a function away from the ones the engine serves (`supabase functions delete`) : its copy in `edge_functions/` goes, and it is
/// switched off in `config.toml` when `supabase/functions` has it, which stays as it is. Whether there was one.
///
/// # Errors
///
/// When the folder can not be removed, or the settings not written.
pub fn remove_function(folder: &Path, name: &str) -> Result<bool, String> {
    let copy = folder.join(super::functions::FOLDER).join(name);
    let source = absolute_parent(folder)?.join("supabase").join("functions").join(name);
    let was_there = copy.is_dir();
    if was_there {
        std::fs::remove_dir_all(&copy).map_err(|error| format!("{} : {error}", copy.display()))?;
        let mut lock = lock_of(folder);
        let of_it = format!("{}/{name}/", super::functions::FOLDER);
        lock.files.retain(|path, _| !path.starts_with(&of_it));
        save_lock(folder, &lock)?;
    }
    if source.is_dir() {
        serve_function(folder, name, false)?;
    }
    Ok(was_there || source.is_dir())
}

/// Switches a function on or off in `config.toml` of the project : on is what it is without a word.
fn serve_function(folder: &Path, name: &str, on: bool) -> Result<(), String> {
    use super::config_file::{Toml, write_keys};
    let own = std::fs::read_to_string(folder.join("config.toml")).unwrap_or_default();
    let table = format!("functions.{name}");
    let is_off = am_supabase::config::Project::read(Some(&own), None, &|_| None)
        .is_ok_and(|project| project.functions.get(name).is_some_and(|function| !function.enabled));
    if on != is_off {
        return Ok(());
    }
    let value = (!on).then_some(Toml::Bool(false));
    write_keys(folder, &table, &[("enabled", value)]).map_err(|error| format!("{} : {error}", folder.display()))
}

/// Takes the copies of `edge_functions/` back into `supabase/functions` (`supabase functions download`) : one function, or all of them.
/// The names ; and the files of `supabase/functions` which are not the same, when `over` does not say to write over them (nothing is
/// written then).
///
/// # Errors
///
/// When there is no such copy, or a file can not be read or written.
pub fn download_functions(folder: &Path, only: Option<&str>, over: bool) -> Result<(Vec<String>, Vec<String>), String> {
    let copies = folder.join(super::functions::FOLDER);
    let supabase = absolute_parent(folder)?.join("supabase");
    let names: Vec<String> = sorted_entries(&copies)
        .into_iter()
        .filter(|path| path.is_dir())
        .filter_map(|path| path.file_name().map(|name| name.to_string_lossy().into_owned()))
        .filter(|name| !name.starts_with('.') && only.is_none_or(|only| only == name || name.starts_with('_')))
        .collect();
    let functions: Vec<String> = names.iter().filter(|name| !name.starts_with('_')).cloned().collect();
    if functions.is_empty() {
        return Err(match only {
            Some(name) if supabase.join("functions").join(name).is_dir() => {
                format!("{name} is served from supabase/functions/{name} itself : there is nothing to bring")
            }
            Some(name) => format!("{name} : no such function"),
            None => format!("{} holds no function", copies.display()),
        });
    }
    let mut files = Vec::new();
    for file in names.iter().flat_map(|name| files_of(&copies.join(name))) {
        let relative =
            file.strip_prefix(&copies).map(|path| path.to_string_lossy().replace('\\', "/")).unwrap_or_default();
        let content = std::fs::read(&file).map_err(|error| format!("{} : {error}", file.display()))?;
        files.push((relative, content));
    }
    let differ = files.iter().filter(|(path, content)| {
        std::fs::read(supabase.join("functions").join(path)).is_ok_and(|there| there != *content)
    });
    let differ: Vec<String> = differ.map(|(path, _)| format!("supabase/functions/{path}")).collect();
    if !over && !differ.is_empty() {
        return Ok((functions, differ));
    }
    let mut lock = lock_of(folder);
    for (path, content) in files {
        write(&supabase.join("functions").join(&path), &content)?;
        // The same in both from now on.
        let locked = Locked { source: format!("supabase/functions/{path}"), hash: import::hash(&content) };
        lock.files.insert(format!("{}/{path}", super::functions::FOLDER), locked);
    }
    save_lock(folder, &lock)?;
    Ok((functions, Vec::new()))
}

/// What the importer wrote, and from what ([`LOCK`]).
fn lock_of(folder: &Path) -> Lock {
    let text = std::fs::read_to_string(folder.join(LOCK)).ok();
    Lock { version: 1, ..text.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default() }
}

fn save_lock(folder: &Path, lock: &Lock) -> Result<(), String> {
    write(&folder.join(LOCK), format!("{}\n", serde_json::to_string_pretty(lock).unwrap_or_default()).as_bytes())
}

/// Imports the `supabase/` folder beside the api_maker folder `folder`.
///
/// # Errors
///
/// When `supabase/` has no settings file, or a file can not be read or written.
pub async fn import(folder: &Path, options: Options) -> Result<Report, String> {
    let app = absolute_parent(folder)?;
    let supabase = app.join("supabase");
    let environment = environment_of(folder);
    let (own, settings) = read_settings(folder)?;
    let Some(settings) = settings else {
        return Err(format!(
            "{} has no config.jsonc and no config.toml : the importer reads a folder `supabase init` made",
            supabase.display()
        ));
    };
    let project = Project::read(own.as_deref(), Some(&settings), &|name| environment.get(name).cloned())?;
    let asked = am_supabase::surface::asked_by(&settings.table()?);
    let settings = format!("supabase/{}", settings.name);
    let mut made: Vec<Made> = Vec::new();
    let mut report = Report {
        project: project.name.clone(),
        settings_followed: asked.followed,
        settings: asked.missed.into_iter().chain(super::without_a_value(&project)).collect(),
        ..Report::default()
    };

    // The migrations, in order : the webhooks of one file may be the functions of an earlier one.
    let migrations = migrations_in(&supabase.join("migrations"));
    let mut found_webhooks = false;
    let mut webhooks: Vec<String> = Vec::new();
    // The webhooks of the Dashboard become WebSocket events the engine delivers, unless the settings keep them in the
    // database ; the ones written by hand stay triggers either way (their function runs in PostgreSQL).
    let keep_webhooks = own.is_some() && project.webhooks == WebhookMode::Database;
    let mut dashboard: Vec<classify::DashboardWebhook> = Vec::new();
    for path in &migrations {
        let text = std::fs::read_to_string(path).map_err(|error| format!("{} : {error}", path.display()))?;
        let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
        let file = format!("supabase/migrations/{stem}.sql");
        let statements = import::sql::split(&text);
        if !keep_webhooks {
            dashboard.extend(statements.iter().filter_map(classify::dashboard_webhook));
        }
        let classified = classify::classify(&file, &statements, &mut webhooks, keep_webhooks);
        found_webhooks |=
            classified.iter().any(|object| matches!(object.object, Object::Trigger { webhook: true, .. }));
        report.objects.extend(classified);
        report.migrations.push(file.clone());
        made.push(Made { path: format!("{MIGRATIONS}/{stem}.sql"), source: file, content: text.into_bytes() });
    }
    // The items of the account : the instance of the project's database, so that its tables have API Maker's APIs too,
    // the provider of the project's users, and a group for each role.
    made.push(Made {
        path: format!("src/instances/{INSTANCE}/{INSTANCE}.yaml"),
        source: settings.clone(),
        content: instance_yaml().into_bytes(),
    });
    made.push(Made {
        path: "src/auth_providers/supabase/supabase.yaml".to_owned(),
        source: settings.clone(),
        content: provider_yaml().into_bytes(),
    });
    made.push(Made {
        path: "src/auth_providers/supabase/supabase.ts".to_owned(),
        source: settings.clone(),
        content: provider_code().into_bytes(),
    });
    for role in ROLES {
        made.push(Made {
            path: format!("src/groups/{role}/{role}.yaml"),
            source: "the roles of Supabase".to_owned(),
            content: group_yaml(role).into_bytes(),
        });
    }
    // The tables of the publication of Realtime : each one a WebSocket event of the account, which the change feed tells
    // (section 26.3 of the design).
    let mut published: Vec<String> = Vec::new();
    for object in &report.objects {
        if let Object::Publication { name, tables } = &object.object
            && name == "supabase_realtime"
        {
            for table in tables {
                let table = if table.contains('.') { table.clone() } else { format!("public.{table}") };
                if !published.contains(&table) {
                    published.push(table);
                }
            }
        }
    }
    for table in &published {
        let (schema, name) = table.split_once('.').unwrap_or(("public", table));
        let event = super::realtime::event_name(schema, name);
        let folder = event.replace(['@', '/'], "");
        let folder = crate::git::kinds::folder_name(&folder);
        made.push(Made {
            path: format!("src/web_socket_events/{folder}/{folder}.yaml"),
            source: "supabase/migrations (alter publication supabase_realtime)".to_owned(),
            content: realtime_event_yaml(&event, table).into_bytes(),
        });
        made.push(Made {
            path: format!("src/web_socket_events/{folder}/{folder}.ts"),
            source: "supabase/migrations (alter publication supabase_realtime)".to_owned(),
            content: realtime_event_code(table).into_bytes(),
        });
    }
    // The webhooks of the Dashboard : what the engine delivers, and the WebSocket event each one is told to.
    for webhook in &dashboard {
        let source = format!("supabase/migrations (create trigger {})", webhook.name);
        made.push(Made {
            path: format!("{}/{}.json", super::webhooks::FOLDER, webhook.name),
            source: source.clone(),
            content: format!("{}\n", serde_json::to_string_pretty(webhook).unwrap_or_default()).into_bytes(),
        });
        let event = super::webhooks::event_name(&webhook.name);
        let folder = crate::git::kinds::folder_name(&event.replace(['@', '/'], ""));
        made.push(Made {
            path: format!("src/web_socket_events/{folder}/{folder}.yaml"),
            source: source.clone(),
            content: webhook_event_yaml(&event, &webhook.name, &webhook.table).into_bytes(),
        });
        made.push(Made {
            path: format!("src/web_socket_events/{folder}/{folder}.ts"),
            source,
            content: realtime_event_code(&webhook.table).into_bytes(),
        });
    }
    // The seed : read for the report (its data is the local development's), not written as a migration.
    let seed = supabase.join("seed.sql");
    if let Ok(text) = std::fs::read_to_string(&seed) {
        let statements = import::sql::split(&text);
        report.objects.extend(classify::classify("supabase/seed.sql", &statements, &mut webhooks, keep_webhooks));
    }

    // The Edge Functions, with what they share.
    let (files, functions) = functions_of(&supabase, &project, &|_| true)?;
    made.extend(files);
    report.functions = functions;

    let not_read = not_read_of(&supabase);
    if !not_read.is_empty() {
        report.notes.push(format!("Not read : {}.", not_read.join(", ")));
    }
    if project.number("edge_runtime.deno_version") == Some(1) && !report.functions.is_empty() {
        report.notes.push(
            "The functions ran on Deno 1 on Supabase (`[edge_runtime] deno_version = 1`), and run on Deno 2 here : one which uses what \
             Deno 2 left out (`Deno.run`, `Deno.serveHttp` of its own, import assertions `assert { … }`) says so in the log of the engine as \
             it starts."
                .to_owned(),
        );
    }

    // The settings, the files of the folder.
    if own.is_none() {
        let mut config = cli::config_toml(&project.name, Some(&project));
        if found_webhooks {
            config.push_str(
                "\n[webhooks]\n# The webhooks of the Dashboard are WebSocket events the engine delivers (webhooks/) ; the ones written by\n# hand stay triggers. \"database\" keeps every webhook a trigger : pg_net calls its URL.\nmode = \"events\"\n",
            );
        }
        made.push(Made { path: "config.toml".to_owned(), source: settings, content: config.into_bytes() });
    }
    made.push(Made {
        path: ".gitignore".to_owned(),
        source: "api-maker".to_owned(),
        content: cli::GITIGNORE.as_bytes().to_vec(),
    });
    made.push(Made {
        path: "AGENTS.md".to_owned(),
        source: "api-maker".to_owned(),
        content: cli::AGENTS_MD.as_bytes().to_vec(),
    });

    report.auth = auth_notes(&project);

    // The types of the database, when it answers (not read in a dry run : reading it writes the engine's keys).
    let types =
        if options.dry_run { Err("a dry run reads no database".to_owned()) } else { types_of(folder, &project).await };
    match types {
        Ok(types) => made.push(Made { path: "types/database.types.ts".to_owned(), source: "the database".to_owned(), content: types.into_bytes() }),
        Err(why) => report.notes.push(format!("types/database.types.ts was not written : {why}. `npx api-maker supabase gen types typescript` writes it later.")),
    }
    if !dashboard.is_empty() {
        report.notes.push(format!(
            "{} database webhook(s) of the Dashboard are WebSocket events now : the engine delivers them and disables their triggers at its start (`[webhooks] mode = \"database\"` enables them again).",
            dashboard.len()
        ));
    }

    // Written with their owner kept : each item of `src/` with its guid.
    with_guids(folder, &mut made);
    let mut lock = lock_of(folder);
    for file in made {
        let target = folder.join(&file.path);
        let there = std::fs::read(&target).ok();
        let decision = import::decide(&lock, &file.path, there.as_deref(), &file.content);
        let done = match decision {
            Decision::Write => "written",
            Decision::Same => "same",
            Decision::Theirs => "theirs",
        };
        if !options.dry_run {
            match decision {
                Decision::Write => write(&target, &file.content)?,
                Decision::Same => {}
                Decision::Theirs => write(&PathBuf::from(format!("{}.import", target.display())), &file.content)?,
            }
            if decision != Decision::Theirs {
                lock.files.insert(
                    file.path.clone(),
                    Locked { source: file.source.clone(), hash: import::hash(&file.content) },
                );
            }
        }
        report.written.push(Written { path: file.path, source: file.source, done: done.to_owned() });
    }
    if !options.dry_run {
        let reports = folder.join("reports");
        write(&reports.join("import.md"), report.markdown().as_bytes())?;
        write(
            &reports.join("import.json"),
            format!("{}\n", serde_json::to_string_pretty(&report.json()).unwrap_or_default()).as_bytes(),
        )?;
        save_lock(folder, &lock)?;
    }
    Ok(report)
}

/// `supabase migration up` : applies the migrations of the project ([`migration_files`]) the database has not run, in order, each
/// in a transaction of its own, and writes each in Supabase's history (`supabase_migrations.schema_migrations`), as the
/// Supabase CLI does. The versions applied.
///
/// # Errors
///
/// The first migration which failed (the ones before it stay applied).
pub async fn migration_up(context: &Context) -> Result<Vec<String>, String> {
    migration_up_to(context, None).await
}

/// [`migration_up`], up to a version only (`supabase db reset --version`).
///
/// # Errors
///
/// As [`migration_up`].
pub async fn migration_up_to(context: &Context, last: Option<&str>) -> Result<Vec<String>, String> {
    let files = migrations::files(&context.folder);
    let mut pending = migrations::compare(files, &migrations::applied(context).await?).pending;
    pending.retain(|migration| last.is_none_or(|last| migration.version.as_str() <= last));
    migrations::apply(context, &pending, |_| ()).await?;
    Ok(pending.into_iter().map(|migration| migration.version).collect())
}

/// What the Supabase CLI runs on a new database when `[api] auto_expose_new_tables = false` (`revoke-api-privileges.sql`) :
/// `anon`, `authenticated` and `service_role` get no right by default on what `postgres` makes in `public`. A function
/// stays callable by everyone (`PUBLIC`), as in PostgreSQL.
pub const REVOKE_API_PRIVILEGES: &str = "alter default privileges for role postgres in schema public
  revoke select, insert, update, delete on tables from anon, authenticated, service_role;
alter default privileges for role postgres in schema public
  revoke usage, select on sequences from anon, authenticated, service_role;
alter default privileges for role postgres in schema public
  revoke execute on functions from anon, authenticated, service_role;
";

/// Runs the statements of a script : the first which fails is said with its place. How many ran.
async fn run_script(context: &Context, text: &str, what: &str) -> Result<usize, String> {
    let statements: Vec<String> = import::sql::split(text).into_iter().map(|statement| statement.text).collect();
    let steps: Vec<(&str, Vec<Option<String>>)> =
        statements.iter().map(|statement| (statement.as_str(), Vec::new())).collect();
    migrations::run(context, &steps, what).await?;
    Ok(statements.len())
}

/// What the Supabase CLI does to a new database before its migrations (`supabase start`, `supabase db reset`), in its
/// order : the default rights of the roles of the API taken away (`[api] auto_expose_new_tables = false`), the secrets of
/// `[db.vault]` written into Vault (a secret of the same name changed), `supabase/roles.sql` run. What was done, a line
/// each.
///
/// # Errors
///
/// The step which failed, with the statement.
pub async fn prepare(context: &Context) -> Result<Vec<String>, String> {
    let mut done = Vec::new();
    if !context.project.auto_expose_new_tables {
        run_script(context, REVOKE_API_PRIVILEGES, "[api] auto_expose_new_tables = false").await?;
        done.push(
            "New tables, views, sequences and functions of public are closed to anon, authenticated and service_role until a grant opens them ([api] auto_expose_new_tables = false)."
                .to_owned(),
        );
    }
    let written = write_vault(context).await?;
    if written > 0 {
        done.push(format!("Wrote {written} secret(s) of [db.vault] into Vault."));
    }
    if let Some(ran) = run_roles(context).await? {
        done.push(format!("Ran supabase/roles.sql ({ran} statements)."));
    }
    Ok(done)
}

/// The settings `app.settings.jwt_secret` and `app.settings.jwt_exp` of the database : the Supabase CLI sets them on every one it
/// makes, for SQL which signs tokens itself (`sign(…, current_setting('app.settings.jwt_secret'))`). The statement a superuser
/// sets them with, when the SQL of the project names one : a role which may read a setting reads the secret of the project too, so
/// it stays out of every other database.
///
/// # Errors
///
/// When the keys of the project can not be read.
pub fn token_settings(folder: &Path, project: &Project) -> Result<Option<String>, String> {
    let Some(app) = folder.parent() else { return Ok(None) };
    let seeds = seed_files(app, &project.seed_paths).0;
    let mut files = migration_files(folder)
        .into_iter()
        .chain(seeds.iter().map(|name| absolute_seed(app, name)))
        .chain(roles_file(folder));
    if !files.any(|file| std::fs::read_to_string(file).is_ok_and(|text| text.contains("app.settings.jwt_"))) {
        return Ok(None);
    }
    let environment = environment_of(folder);
    let keys = super::keys::ProjectKeys::load(project, &folder.join("data"), &|name| environment.get(name).cloned())?;
    let expiry = project.number("auth.jwt_expiry").unwrap_or(3600).to_string();
    let set = [("app.settings.jwt_secret", keys.jwt_secret.as_str()), ("app.settings.jwt_exp", expiry.as_str())];
    let set = set.map(|(name, value)| {
        let (name, value) = (literal(name), literal(value));
        format!("EXECUTE format('ALTER DATABASE %I SET %I TO %L', current_database(), {name}, {value});")
    });
    Ok(Some(format!("DO $settings$ BEGIN {} END $settings$;", set.join(" "))))
}

/// The roles a project makes itself : `supabase/roles.sql`, when it has one.
#[must_use]
pub fn roles_file(folder: &Path) -> Option<PathBuf> {
    folder.parent().map(|app| app.join("supabase").join("roles.sql")).filter(|roles| roles.is_file())
}

/// Runs `supabase/roles.sql` : how many statements it had, `None` when there is none.
///
/// # Errors
///
/// The statement which failed.
pub async fn run_roles(context: &Context) -> Result<Option<usize>, String> {
    let Some(roles) = roles_file(&context.folder) else { return Ok(None) };
    let text = std::fs::read_to_string(&roles).map_err(|error| format!("{} : {error}", roles.display()))?;
    run_script(context, &text, "supabase/roles.sql").await.map(Some)
}

/// Writes the secrets of `[db.vault]` into Vault, as the Supabase CLI does : a secret of the same name gets the new
/// value, another one is made. How many.
///
/// # Errors
///
/// When the database refuses them.
pub async fn write_vault(context: &Context) -> Result<usize, String> {
    let secrets = &context.project.vault;
    if secrets.is_empty() {
        return Ok(0);
    }
    let names = am_supabase::ident::array_literal(secrets.keys().map(|name| Some(name.as_str())));
    let found = context
        .sql("SELECT coalesce(json_object_agg(name, id::text), '{}')::text FROM vault.secrets WHERE name = ANY($1::text[])", &[Some(names)])
        .await
        .map_err(|error| format!("[db.vault] : {error}"))?;
    let ids: serde_json::Map<String, serde_json::Value> = found
        .rows
        .first()
        .and_then(|row| row.first().cloned().flatten())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let steps: Vec<(&str, Vec<Option<String>>)> = secrets
        .iter()
        .map(|(name, value)| match ids.get(name).and_then(serde_json::Value::as_str) {
            Some(id) => {
                ("SELECT vault.update_secret($1::uuid, $2::text)", vec![Some(id.to_owned()), Some(value.clone())])
            }
            None => ("SELECT vault.create_secret($1::text, $2::text)", vec![Some(value.clone()), Some(name.clone())]),
        })
        .collect();
    migrations::run(context, &steps, "[db.vault]").await?;
    Ok(steps.len())
}

/// What [`seed`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seeded {
    /// The files which ran, as the Supabase CLI names them (`supabase/seed.sql`), with how many statements.
    pub files: Vec<(String, usize)>,
    /// The paths and patterns which matched no file.
    pub warnings: Vec<String>,
}

/// A file of the seed the database does not know, or knows with another text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seed {
    /// Its name, as the Supabase CLI writes it (`supabase/seed.sql`).
    pub file: String,
    /// The SHA-256 of its text.
    hash: String,
    text: String,
    /// It ran already, with another text : its new hash is noted only, as the CLI does.
    pub is_known: bool,
}

/// The files of `[db.seed] sql_paths` ([`seed_files`]) the database does not have as they are (none when `[db.seed] enabled = false`),
/// and the paths and patterns which matched no file.
///
/// # Errors
///
/// When a file or the database can not be read.
pub async fn pending_seeds(context: &Context) -> Result<(Vec<Seed>, Vec<String>), String> {
    use sha2::Digest as _;
    if !context.project.seed_enabled {
        return Ok((Vec::new(), Vec::new()));
    }
    let app = context.folder.parent().ok_or("the api_maker folder has no parent")?;
    let (files, warnings) = seed_files(app, &context.project.seed_paths);
    let there = "SELECT to_json(to_regclass('supabase_migrations.seed_files') IS NOT NULL)::text";
    let of_the_table = |error: super::SqlError| format!("the table of the seed : {error}");
    let known = if context.sql_json(there, &[]).await.map_err(of_the_table)? == Some(true.into()) {
        let sql = "SELECT json_object_agg(path, hash)::text FROM supabase_migrations.seed_files";
        context.sql_json(sql, &[]).await.map_err(of_the_table)?.unwrap_or_default()
    } else {
        serde_json::Value::Null
    };
    let mut seeds = Vec::new();
    for file in files {
        let path = absolute_seed(app, &file);
        let bytes = std::fs::read(&path).map_err(|error| format!("{} : {error}", path.display()))?;
        let hash = hex::encode(sha2::Sha256::digest(&bytes));
        let was = known.get(&file).and_then(serde_json::Value::as_str);
        if was != Some(hash.as_str()) {
            let is_known = was.is_some();
            seeds.push(Seed { file, hash, text: String::from_utf8_lossy(&bytes).into_owned(), is_known });
        }
    }
    Ok((seeds, warnings))
}

/// Runs a file of the seed in a transaction of its own, and writes it down in `supabase_migrations.seed_files` with its hash. How many
/// statements ran.
///
/// # Errors
///
/// The statement which failed (nothing of its transaction stays).
pub async fn run_seed(context: &Context, seed: &Seed) -> Result<usize, String> {
    for statement in [
        "CREATE SCHEMA IF NOT EXISTS supabase_migrations",
        "CREATE TABLE IF NOT EXISTS supabase_migrations.seed_files (path text NOT NULL PRIMARY KEY, hash text NOT NULL)",
    ] {
        context.sql(statement, &[]).await.map_err(|error| format!("the table of the seed : {error}"))?;
    }
    let statements = if seed.is_known { Vec::new() } else { import::sql::split(&seed.text) };
    let mut steps: Vec<(&str, Vec<Option<String>>)> =
        statements.iter().map(|statement| (statement.text.as_str(), Vec::new())).collect();
    let record = "INSERT INTO supabase_migrations.seed_files(path, hash) VALUES($1::text, $2::text) ON CONFLICT (path) DO UPDATE SET hash = EXCLUDED.hash";
    steps.push((record, vec![Some(seed.file.clone()), Some(seed.hash.clone())]));
    migrations::run(context, &steps, &seed.file).await?;
    Ok(statements.len())
}

/// Applies the seed of the project after its migrations, as `supabase db reset` does : each file the database does not know
/// ([`pending_seeds`]).
///
/// # Errors
///
/// The statement which failed (the files before it stay).
pub async fn seed(context: &Context) -> Result<Seeded, String> {
    let (seeds, warnings) = pending_seeds(context).await?;
    let mut seeded = Seeded { files: Vec::new(), warnings };
    for seed in seeds {
        let statements = run_seed(context, &seed).await?;
        if !seed.is_known {
            seeded.files.push((seed.file, statements));
        }
    }
    Ok(seeded)
}

/// A file of the seed by its name ([`seed_files`]) : `supabase/…` of the app, or a path of its own.
fn absolute_seed(app: &Path, name: &str) -> PathBuf {
    let path = Path::new(name);
    if path.is_absolute() { path.to_path_buf() } else { app.join(path) }
}

/// The files of the seed, as the Supabase CLI finds them : each path of `sql_paths` is relative to `supabase/`, and is a
/// file, a folder (its `.sql` files, and the ones of its folders, in order) or a pattern (`*`, `?`, `[…]` within a name).
/// The files of each path in the order of their names, each file once. Named as the CLI names them :
/// `supabase/seeds/a.sql`. And the paths which matched nothing, in the CLI's words.
#[must_use]
pub fn seed_files(app: &Path, paths: &[String]) -> (Vec<String>, Vec<String>) {
    let mut files: Vec<String> = Vec::new();
    let mut warnings = Vec::new();
    for written in paths {
        let pattern = seed_pattern(written);
        let mut found = matching(app, &pattern);
        if found.is_empty() {
            warnings.push(format!("no files matched pattern: {pattern}"));
            continue;
        }
        found.sort();
        for name in found {
            let path = absolute_seed(app, &name);
            let mut each = Vec::new();
            if path.is_dir() {
                sql_files_below(app, &name, &mut each);
                each.sort();
            } else {
                each.push(name);
            }
            for name in each {
                if !files.contains(&name) {
                    files.push(name);
                }
            }
        }
    }
    (files, warnings)
}

/// A path of `sql_paths` as the CLI reads it : under `supabase/` unless it is absolute, `.` and `..` taken away.
fn seed_pattern(written: &str) -> String {
    let absolute = written.starts_with('/');
    let joined = if absolute { written.to_owned() } else { format!("supabase/{written}") };
    let mut parts: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    let path = parts.join("/");
    if absolute { format!("/{path}") } else { path }
}

/// Whether a name holds a character of a pattern.
fn is_pattern(name: &str) -> bool {
    name.contains(['*', '?', '['])
}

/// The paths a pattern matches, under the app (or absolute), unsorted : one which is no pattern when it is there.
fn matching(app: &Path, pattern: &str) -> Vec<String> {
    let absolute = pattern.starts_with('/');
    let mut found: Vec<String> = vec![if absolute { "/".to_owned() } else { String::new() }];
    let parts: Vec<&str> = pattern.split('/').filter(|part| !part.is_empty()).collect();
    for part in parts {
        let mut next = Vec::new();
        for before in &found {
            let join = |name: &str| {
                if before.is_empty() || before == "/" { format!("{before}{name}") } else { format!("{before}/{name}") }
            };
            if is_pattern(part) {
                let folder = if before.is_empty() { app.to_path_buf() } else { absolute_seed(app, before) };
                let Ok(entries) = std::fs::read_dir(&folder) else { continue };
                for entry in entries.filter_map(Result::ok) {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if glob_matches(part, &name) && !is_beside_a_file(&name) {
                        next.push(join(&name));
                    }
                }
            } else {
                next.push(join(part));
            }
        }
        found = next;
    }
    found.into_iter().filter(|name| !name.is_empty() && name != "/" && absolute_seed(app, name).exists()).collect()
}

/// The `.sql` files of a folder and of its folders ; links aside, as the CLI does.
fn sql_files_below(app: &Path, folder: &str, found: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(absolute_seed(app, folder)) else { return };
    let mut names: Vec<String> =
        entries.filter_map(Result::ok).map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    for name in names {
        let inner = format!("{folder}/{name}");
        let path = absolute_seed(app, &inner);
        let Ok(kind) = std::fs::symlink_metadata(&path) else { continue };
        if kind.file_type().is_symlink() {
            continue;
        }
        if kind.is_dir() {
            sql_files_below(app, &inner, found);
        } else if kind.is_file() && name.ends_with(".sql") && !is_beside_a_file(&name) {
            found.push(inner);
        }
    }
}

/// Whether a name matches a pattern of one name : `*` any letters, `?` one letter, `[abc]`, `[a-z]`, `[!a]` or `[^a]`
/// one of them or none of them, `\` takes the next letter as it is.
#[must_use]
pub fn glob_matches(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    glob_from(&pattern, &name)
}

fn glob_from(pattern: &[char], name: &[char]) -> bool {
    let Some((&first, rest)) = pattern.split_first() else { return name.is_empty() };
    match first {
        '*' => (0..=name.len()).any(|skip| glob_from(rest, &name[skip..])),
        '?' => !name.is_empty() && glob_from(rest, &name[1..]),
        '[' => {
            let Some((&letter, after)) = name.split_first() else { return false };
            let Some(close) = rest.iter().skip(1).position(|&found| found == ']').map(|at| at + 1) else {
                return letter == '[' && glob_from(rest, after);
            };
            let (class, rest) = (&rest[..close], &rest[close + 1..]);
            let (negated, class) = match class.split_first() {
                Some((&('!' | '^'), class)) => (true, class),
                _ => (false, class),
            };
            let mut inside = false;
            let mut at = 0;
            while at < class.len() {
                if at + 2 < class.len() && class[at + 1] == '-' {
                    inside |= class[at] <= letter && letter <= class[at + 2];
                    at += 3;
                } else {
                    inside |= class[at] == letter;
                    at += 1;
                }
            }
            inside != negated && glob_from(rest, after)
        }
        '\\' => match rest.split_first() {
            Some((&escaped, rest)) => name.first() == Some(&escaped) && glob_from(rest, &name[1..]),
            None => name.first() == Some(&'\\') && name.len() == 1,
        },
        letter => name.first() == Some(&letter) && glob_from(rest, &name[1..]),
    }
}

/// The types of the database, as `supabase gen types typescript` writes them for the exposed schemas (Supabase's own
/// `graphql_public` aside).
async fn types_of(folder: &Path, project: &Project) -> Result<String, String> {
    let environment = environment_of(folder);
    let context = Context::of_folder(folder, &|name| environment.get(name).cloned())?;
    let schemas: Vec<String> = project.schemas.iter().filter(|schema| *schema != "graphql_public").cloned().collect();
    cli::gen_types(&context, &schemas).await.map(|types| types.text)
}

/// The settings of Deno beside Supabase's (`supabase/deno.json`), which count for every function : unless `functions/` has some
/// for all of them.
fn settings_of_all_functions(supabase: &Path) -> Option<&'static str> {
    let there = |folder: &Path, names: &[&'static str]| names.iter().copied().find(|name| folder.join(name).is_file());
    match there(&supabase.join("functions"), &["import_map.json", "deno.json", "deno.jsonc"]) {
        Some(_) => None,
        None => there(supabase, &["deno.json", "deno.jsonc"]),
    }
}

/// What lies in `supabase/` and nothing of API Maker reads, as the report names it.
fn not_read_of(supabase: &Path) -> Vec<String> {
    const READ: [&str; 11] = [
        "config.json",
        "config.jsonc",
        "config.toml",
        "functions",
        "migrations",
        "roles.sql",
        "seed.sql",
        "seeds",
        "signing_keys.json",
        "templates",
        "tests",
    ];
    let of_functions = settings_of_all_functions(supabase);
    let named = named_by_settings(supabase);
    let mut names: Vec<String> = std::fs::read_dir(supabase)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.') && !READ.contains(&name.as_str()) && of_functions != Some(name.as_str()))
        .filter(|name| !named.contains(name))
        .map(|name| match name.as_str() {
            "schemas" => {
                "`supabase/schemas` (Supabase's `db diff` reads it : the migrations it wrote are applied)".to_owned()
            }
            _ => format!("`supabase/{name}`"),
        })
        .collect();
    names.sort_unstable();
    names
}

/// The entries of `supabase/` a setting names a path in : the files of a bucket (`objects_path`), a template of a mail.
fn named_by_settings(supabase: &Path) -> Vec<String> {
    use am_supabase::toml::Value;
    fn look(name: &str, value: &Value, found: &mut Vec<String>) {
        match value {
            Value::Table(table) => table.iter().for_each(|(name, value)| look(name, value, found)),
            Value::Array(values) => values.iter().for_each(|value| look(name, value, found)),
            Value::String(path)
                if name.ends_with("path")
                    || name.ends_with("paths")
                    || ["entrypoint", "import_map", "static_files"].contains(&name) =>
            {
                let path = path.strip_prefix("./").unwrap_or(path);
                found.extend(path.strip_prefix("supabase/").unwrap_or(path).split('/').next().map(str::to_owned));
            }
            _ => {}
        }
    }
    // (The folder of API Maker is beside the one of Supabase.)
    let settings = super::read_settings(&supabase.with_file_name("api_maker"));
    let Some(Ok(settings)) = settings.ok().and_then(|(_, file)| file).map(|file| file.table()) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    settings.iter().for_each(|(name, value)| look(name, value, &mut found));
    found
}

/// The app folder : the parent of the api_maker folder.
fn absolute_parent(folder: &Path) -> Result<PathBuf, String> {
    let absolute = if folder.is_absolute() {
        folder.to_path_buf()
    } else {
        std::env::current_dir().map_err(|error| error.to_string())?.join(folder)
    };
    absolute.parent().map(Path::to_path_buf).ok_or_else(|| format!("{} has no parent folder", folder.display()))
}

/// The migrations of a folder, in the order of their versions : the files named `<version>_<name>.sql`, as the CLI takes
/// them. Any other file is none : a note, or what a Mac puts beside a file when a folder is copied (`._<name>.sql`).
fn migrations_in(folder: &Path) -> Vec<PathBuf> {
    sorted_entries(folder).into_iter().filter(|path| path.is_file() && is_migration(path)).collect()
}

/// Whether a file is what a Mac puts beside another one when it packs or copies a folder (`._seed.sql` : its attributes,
/// no SQL).
fn is_beside_a_file(name: &str) -> bool {
    name.starts_with("._")
}

/// Whether a file is named as a migration : `<version>_<name>.sql`, its version in digits.
fn is_migration(path: &Path) -> bool {
    let name = path.file_name().map(|name| name.to_string_lossy()).unwrap_or_default();
    let version = name.strip_suffix(".sql").and_then(|stem| stem.split_once('_')).map(|(version, _)| version);
    version.is_some_and(|version| !version.is_empty() && version.bytes().all(|digit| digit.is_ascii_digit()))
}

fn sorted_entries(folder: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(folder)
        .map(|entries| entries.filter_map(Result::ok).map(|entry| entry.path()).collect())
        .unwrap_or_default();
    entries.sort();
    entries
}

/// The settings of npm of a function : where its private packages are.
const NPMRC: &str = ".npmrc";

/// The files of a folder and of its folders, in order ; `node_modules` and dot files aside.
fn files_of(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for path in sorted_entries(folder) {
        let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        if (name.starts_with('.') && name != NPMRC) || name == "node_modules" {
            continue;
        }
        if path.is_dir() {
            found.extend(files_of(&path));
        } else {
            found.push(path);
        }
    }
    found
}

/// Each item of `src/` the importer writes carries its guid from the start : the engine saves the item with it, and
/// has nothing to write back into the file at its first start (the file stays as written, its comments too). A guid
/// the file on disk has already is kept : an import again changes nothing of an item which did not change.
fn with_guids(folder: &Path, made: &mut [Made]) {
    for file in made.iter_mut().filter(|file| file.path.starts_with("src/") && file.path.ends_with(".yaml")) {
        let kept = std::fs::read_to_string(folder.join(&file.path)).ok().and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("guid:"))
                .map(|guid| guid.trim().trim_matches(['"', '\'']).to_owned())
                .filter(|guid| !guid.is_empty())
        });
        let guid = kept.unwrap_or_else(crate::sites::new_guid);
        let text = String::from_utf8_lossy(&file.content).into_owned();
        let mut out = String::with_capacity(text.len() + 34);
        let mut placed = false;
        // Beside the name, as API Maker writes the files of its items.
        for line in text.split_inclusive('\n') {
            out.push_str(line);
            if !placed && line.starts_with("name:") {
                out.push_str(&format!("guid: {guid}\n"));
                placed = true;
            }
        }
        if !placed {
            out.push_str(&format!("guid: {guid}\n"));
        }
        file.content = out.into_bytes();
    }
}

fn write(path: &Path, content: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("{} : {error}", parent.display()))?;
    }
    std::fs::write(path, content).map_err(|error| format!("{} : {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A copy of the sample project's `supabase/` folder, and its api_maker folder (not there yet).
    /// The sample works as on Supabase, but for the limits of the mails and SMS of an hour : the report names them, and is not
    /// at 100 % for it.
    fn works_whole(report: &Report) {
        let missed: Vec<&str> =
            report.settings.iter().flat_map(|missed| &missed.settings).map(String::as_str).collect();
        assert_eq!(missed, ["auth.rate_limit.email_sent", "auth.rate_limit.sms_sent"], "{}", report.markdown());
        let (works, total) = report.score();
        assert_eq!((total - works, report.percent()), (2, 99), "{}", report.markdown());
    }

    fn sample() -> (tempfile::TempDir, PathBuf) {
        let app = tempfile::tempdir().unwrap();
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/supabase_to_api_maker_project/supabase");
        copy(&from, &app.path().join("supabase"));
        (app, PathBuf::new())
    }

    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap().filter_map(Result::ok) {
            let path = entry.path();
            let name = entry.file_name();
            // The CLI's own state is not the project's.
            if name == ".temp" || name == ".branches" {
                continue;
            }
            if path.is_dir() {
                copy(&path, &to.join(&name));
            } else {
                std::fs::copy(&path, to.join(&name)).unwrap();
            }
        }
    }

    #[test]
    fn a_pattern_of_the_seed_matches_names_as_the_supabase_cli_does() {
        for (pattern, name, expected) in [
            ("*.sql", "01_users.sql", true),
            ("*.sql", "notes.txt", false),
            ("*", "anything", true),
            ("seed?.sql", "seed1.sql", true),
            ("seed?.sql", "seed10.sql", false),
            ("[0-9]*.sql", "2_more.sql", true),
            ("[0-9]*.sql", "more.sql", false),
            ("[!0-9]*.sql", "more.sql", true),
            ("[^0-9]*.sql", "2_more.sql", false),
            ("[ab]_*.sql", "b_rows.sql", true),
            ("[ab]_*.sql", "c_rows.sql", false),
            ("a\\*.sql", "a*.sql", true),
            ("a\\*.sql", "ab.sql", false),
            ("[unclosed", "[unclosed", true),
            ("seed.sql", "seed.sql", true),
            ("seed.sql", "seed_sql", false),
        ] {
            assert_eq!(glob_matches(pattern, name), expected, "{pattern} {name}");
        }
    }

    #[test]
    fn a_migration_is_a_file_with_a_version_and_a_name() {
        let app = tempfile::tempdir().unwrap();
        let folder = app.path().join("supabase").join("migrations");
        std::fs::create_dir_all(folder.join("20260104000000_folder.sql")).unwrap();
        for name in [
            "20260102000000_rows.sql",
            "20260101000000_tables.sql",
            "0003_short.sql",
            "20260103000000_.sql",
            "._20260101000000_tables.sql",
            "notes.sql",
            "20260105000000.sql",
            "2026x_name.sql",
            "_name.sql",
            "20260106000000_text.md",
            ".DS_Store",
        ] {
            std::fs::write(folder.join(name), "select 1;").unwrap();
        }
        let names: Vec<String> = migration_files(&app.path().join("api_maker"))
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            ["0003_short.sql", "20260101000000_tables.sql", "20260102000000_rows.sql", "20260103000000_.sql"]
        );
    }

    #[test]
    fn the_files_of_the_seed_are_found_as_the_supabase_cli_finds_them() {
        let app = tempfile::tempdir().unwrap();
        for (path, text) in [
            ("supabase/seed.sql", "select 1;"),
            ("supabase/seeds/02_posts.sql", "select 2;"),
            ("supabase/seeds/01_users.sql", "select 1;"),
            ("supabase/seeds/notes.txt", "no SQL"),
            ("supabase/data/b/2.sql", "select 4;"),
            ("supabase/data/a.sql", "select 3;"),
            ("supabase/data/readme.md", "not a seed"),
            // What a Mac adds when the folder is packed there
            ("supabase/seeds/._01_users.sql", "\u{0}\u{5}\u{16}\u{7}"),
            ("supabase/data/b/._2.sql", "\u{0}\u{5}\u{16}\u{7}"),
        ] {
            let path = app.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let paths = |list: &[&str]| list.iter().map(|path| (*path).to_owned()).collect::<Vec<_>>();
        // The default.
        assert_eq!(seed_files(app.path(), &paths(&["./seed.sql"])), (paths(&["supabase/seed.sql"]), Vec::new()));
        // A pattern in the order of the names, a folder with its folders, each file once, what matched nothing said.
        let (files, warnings) = seed_files(
            app.path(),
            &paths(&["./seeds/*.sql", "./seed.sql", "./data", "./seeds/01_users.sql", "./missing.sql", "./none/*.sql"]),
        );
        assert_eq!(
            files,
            paths(&[
                "supabase/seeds/01_users.sql",
                "supabase/seeds/02_posts.sql",
                "supabase/seed.sql",
                "supabase/data/a.sql",
                "supabase/data/b/2.sql",
            ])
        );
        assert_eq!(
            warnings,
            paths(&["no files matched pattern: supabase/missing.sql", "no files matched pattern: supabase/none/*.sql"])
        );
        // `.` and `..` are taken away, a pattern of a folder takes the files of each folder it matches.
        let (files, _) = seed_files(app.path(), &paths(&["seeds/../seed.sql", "./*/[a-z].sql"]));
        assert_eq!(files, paths(&["supabase/seed.sql", "supabase/data/a.sql"]));
        // An empty list names no file.
        assert_eq!(seed_files(app.path(), &[]), (Vec::new(), Vec::new()));
    }

    /// The settings of a person : a database which is not there (127.0.0.1:1 refuses at once), the webhooks kept.
    const SETTINGS: &str =
        "[db]\nurl = \"postgresql://postgres:postgres@127.0.0.1:1/postgres\"\n\n[webhooks]\nmode = \"database\"\n";

    /// What Deno needs for a function comes with it : its settings, its lock file, the registry of its private packages. Its
    /// secrets stay where they are.
    #[tokio::test]
    async fn what_a_function_needs_of_deno_comes_with_it() {
        let app = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let path = app.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("supabase/config.toml", "project_id = \"shop\"\n\n[edge_runtime]\ndeno_version = 1\n");
        for file in
            [".npmrc", ".env", "import_map.json", "_shared/db.ts", "pay/deno.json", "pay/deno.lock", "pay/.npmrc"]
        {
            write(&format!("supabase/functions/{file}"), "{}");
        }
        for file in ["pay/.env", "pay/.DS_Store", "pay/node_modules/x/index.js"] {
            write(&format!("supabase/functions/{file}"), "{}");
        }
        write(
            "supabase/functions/pay/index.ts",
            "await new Deno.Command('ffmpeg').output()\nnew Supabase.ai.Session('gte-small')\n",
        );
        write("api_maker/config.toml", SETTINGS);
        let folder = app.path().join("api_maker");
        let report = import(&folder, Options::default()).await.unwrap();
        let functions = folder.join("edge_functions");
        for there in [
            ".npmrc",
            "import_map.json",
            "_shared/db.ts",
            "pay/index.ts",
            "pay/deno.json",
            "pay/deno.lock",
            "pay/.npmrc",
        ] {
            assert!(functions.join(there).is_file(), "{there}");
        }
        for not_there in [".env", "pay/.env", "pay/.DS_Store", "pay/node_modules"] {
            assert!(!functions.join(not_there).exists(), "{not_there}");
        }
        let [pay] = &report.functions[..] else { panic!("one function : {:?}", report.functions) };
        assert!(pay.unsupported.len() == 1 && pay.unsupported[0].starts_with("Deno.Command"), "{:?}", pay.unsupported);
        assert!(report.notes.iter().any(|note| note.starts_with("The functions ran on Deno 1")), "{:?}", report.notes);
        assert!(report.markdown().contains("in a sandbox of the project"));
    }

    /// `supabase/deno.json` : the settings of every function, unless `functions/` has some for all of them.
    #[test]
    fn the_settings_beside_supabase_s_are_the_ones_of_every_function() {
        let app = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let path = app.path().join("supabase").join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("functions/pay/index.ts", "Deno.serve(() => new Response())");
        let supabase = app.path().join("supabase");
        assert_eq!(settings_of_all_functions(&supabase), None);
        write("deno.json", r#"{ "imports": { "@/": "./functions/_shared/" } }"#);
        assert_eq!(settings_of_all_functions(&supabase), Some("deno.json"));
        assert!(not_read_of(&supabase).is_empty());
        write("functions/deno.json", "{}");
        assert_eq!(settings_of_all_functions(&supabase), None);
        assert_eq!(not_read_of(&supabase), ["`supabase/deno.json`"]);
    }

    /// What a setting names is read when it is needed : the report does not tell it as left out.
    #[test]
    fn what_a_setting_names_is_not_told_as_left_out() {
        let app = tempfile::tempdir().unwrap();
        let supabase = app.path().join("supabase");
        for (path, text) in [
            (
                "config.toml",
                "[storage.buckets.brand]\nobjects_path = \"./brand\"\nobjects_metadata_path = \"brand.json\"\n\n\
                 [auth.email.template.invite]\ncontent_path = \"./supabase/mails/invite.html\"\n",
            ),
            ("brand/logo.png", "PNG"),
            ("brand.json", "{}"),
            ("mails/invite.html", "<p>Come in</p>"),
            ("plans/next.md", "later"),
        ] {
            let path = supabase.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        assert_eq!(not_read_of(&supabase), ["`supabase/plans`"]);
    }

    #[tokio::test]
    async fn the_sample_imports_whole() {
        let (app, _) = sample();
        let folder = app.path().join("api_maker");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("config.toml"), SETTINGS).unwrap();
        let report = import(&folder, Options::default()).await.unwrap();
        assert_eq!(report.project, "teamboard");
        // 11 : the ninth turns GraphQL (pg_graphql) and Queues (pgmq) on, the tenth aggregates and the hook of SMS, the
        // eleventh what the settings serve (the plans of the seed, the feedback of the people of another sign-in service).
        assert_eq!(report.migrations.len(), 11);
        let functions: Vec<&str> = report.functions.iter().map(|function| function.name.as_str()).collect();
        assert_eq!(functions, ["admin-report", "hello", "live", "on-comment", "signed-webhook", "task-digest"]);
        assert!(report.functions.iter().all(|function| function.unsupported.is_empty()));
        let hello = report.functions.iter().find(|function| function.name == "hello").unwrap();
        assert!(!hello.verify_jwt);
        // Every object of the sample works as on Supabase, and its settings but two.
        works_whole(&report);
        let count = |kind: &str| {
            report.objects.iter().filter(|object| serde_json::to_value(&object.object).unwrap()["kind"] == kind).count()
        };
        assert!(count("policy") >= 20, "{}", count("policy"));
        assert_eq!(count("cron"), 2);
        assert!(report.objects.iter().any(
            |object| object.object == Object::Bucket { ids: vec!["avatars".to_owned(), "attachments".to_owned()] }
        ));
        assert!(report.objects.iter().any(|object| matches!(&object.object, Object::Trigger { webhook: true, name, .. } if name == "comments_notify_webhook")));
        // The files.
        for file in [
            "config.toml",
            ".gitignore",
            "AGENTS.md",
            "import.lock.json",
            "reports/import.md",
            "reports/import.json",
            "migrations/20260101000200_policies.sql",
            "src/instances/supabase/supabase.yaml",
            "edge_functions/hello/index.ts",
            "edge_functions/_shared/cors.ts",
        ] {
            assert!(folder.join(file).is_file(), "{file}");
        }
        // The secrets of the functions stay where they are ; the settings of the person are theirs.
        assert!(!folder.join("edge_functions/.env").exists());
        assert_eq!(std::fs::read_to_string(folder.join("config.toml")).unwrap(), SETTINGS);
        // The migration is the SQL of Supabase, as it is ; no API Maker migration script is made of it.
        assert_eq!(
            std::fs::read(folder.join("migrations/20260101000200_policies.sql")).unwrap(),
            std::fs::read(app.path().join("supabase/migrations/20260101000200_policies.sql")).unwrap()
        );
        assert!(!folder.join("src/database_migrations").exists());
        // The tables of the publication of Realtime are WebSocket events of the account.
        for table in ["tasks", "comments"] {
            let folder_name = format!("supabaserealtimepublic{table}");
            let yaml =
                std::fs::read_to_string(folder.join(format!("src/web_socket_events/{folder_name}/{folder_name}.yaml")))
                    .unwrap();
            assert!(yaml.contains(&format!("name: supabase/realtime/public/{table}\n")), "{yaml}");
            // A name the validation of the items takes : the project's account saves it.
            let name = format!("supabase/realtime/public/{table}");
            assert!(name.chars().all(|letter| letter.is_ascii_alphanumeric() || "_ -/".contains(letter)), "{name}");
            assert!(yaml.contains("apiCategory: WEB_SOCKET_EVENT"), "{yaml}");
            let code =
                std::fs::read_to_string(folder.join(format!("src/web_socket_events/{folder_name}/{folder_name}.ts")))
                    .unwrap();
            assert!(code.contains("caller.role === 'service_role'"), "{code}");
        }
        // The instance names a secret of the environment, never the connection string ; its requests run as the role
        // of their caller.
        let instance = std::fs::read_to_string(folder.join("src/instances/supabase/supabase.yaml")).unwrap();
        assert!(instance.contains("connectionString: SUPABASE_DB_URL"), "{instance}");
        assert!(!instance.contains("postgresql://"), "{instance}");
        assert!(instance.contains("rowLevelSecurity:\n  enabled: true\n  claimsFrom: authSupabase"), "{instance}");
        // The provider of the users, and a group for each role.
        assert!(
            std::fs::read_to_string(folder.join("src/auth_providers/supabase/supabase.yaml"))
                .unwrap()
                .contains("generatorType: SUPABASE")
        );
        assert!(folder.join("src/auth_providers/supabase/supabase.ts").is_file());
        for role in ROLES {
            let group = std::fs::read_to_string(folder.join(format!("src/groups/{role}/{role}.yaml"))).unwrap();
            assert!(group.contains(&format!("name: {role}\n")), "{group}");
            assert!(group.contains("instanceNames:\n    - supabase"), "{group}");
        }
        // The files of the migrations are read from api_maker/migrations, then from supabase/migrations.
        let files = migration_files(&folder);
        assert_eq!(files.len(), 11);
        assert!(files.iter().all(|file| file.starts_with(folder.join(MIGRATIONS))), "{files:?}");
        std::fs::write(app.path().join("supabase/migrations/20990101000000_later.sql"), "select 1;").unwrap();
        let files = migration_files(&folder);
        assert_eq!(files.len(), 12);
        assert!(files.last().unwrap().ends_with("supabase/migrations/20990101000000_later.sql"));
        assert!(report.notes.iter().any(|note| note.contains("types/database.types.ts was not written")));
        let markdown = std::fs::read_to_string(folder.join("reports/import.md")).unwrap();
        assert!(markdown.contains("Compatibility : **99 %**"));
        assert!(markdown.contains("The hook `custom_access_token` is called as on Supabase"), "{markdown}");
        assert!(markdown.contains("SMS : your hook `send_sms` sends them, as on Supabase"), "{markdown}");
        // The value of a Vault secret is never repeated.
        assert!(!markdown.contains("sample-webhook-secret-not-real"));
        assert!(
            !std::fs::read_to_string(folder.join("reports/import.json"))
                .unwrap()
                .contains("sample-webhook-secret-not-real")
        );
    }

    #[tokio::test]
    async fn a_new_folder_gets_its_settings() {
        let (app, _) = sample();
        let folder = app.path().join("api_maker");
        let report = import(&folder, Options::default()).await.unwrap();
        let config = std::fs::read_to_string(folder.join("config.toml")).unwrap();
        // The ports of the Supabase project, the webhooks as events (the hand-written one of the sample stays a
        // trigger all the same).
        assert!(config.contains("name = \"teamboard\"") && config.contains("port = 54321"), "{config}");
        assert!(config.contains("[webhooks]\n") && config.contains("mode = \"events\""), "{config}");
        works_whole(&report);
    }

    /// A project of today's Supabase CLI has its settings in `config.jsonc`, one of an older version in `config.toml` :
    /// the same files are written, and each one says the file it came from.
    #[tokio::test]
    async fn both_settings_files_of_supabase_are_imported_the_same() {
        let (today, _) = sample();
        let (older, _) = sample();
        let supabase = older.path().join("supabase");
        std::fs::remove_file(supabase.join("config.jsonc")).unwrap();
        std::fs::write(
            supabase.join("config.toml"),
            include_str!("../../../am-supabase/tests/data/teamboard_config.toml"),
        )
        .unwrap();
        let mut written = Vec::new();
        for (app, name) in [(&today, "supabase/config.jsonc"), (&older, "supabase/config.toml")] {
            let folder = app.path().join("api_maker");
            let report = import(&folder, Options::default()).await.unwrap();
            works_whole(&report);
            let hello = report.functions.iter().find(|function| function.name == "hello").unwrap();
            assert!(!hello.verify_jwt, "a setting of a function");
            let of_the_settings: Vec<&str> =
                report.written.iter().filter(|file| file.source == name).map(|file| file.path.as_str()).collect();
            assert_eq!(
                of_the_settings,
                [
                    "src/instances/supabase/supabase.yaml",
                    "src/auth_providers/supabase/supabase.yaml",
                    "src/auth_providers/supabase/supabase.ts",
                    "config.toml",
                ]
            );
            let lock: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(folder.join(LOCK)).unwrap()).unwrap();
            assert_eq!(lock["files"]["config.toml"]["source"], name, "{lock}");
            // The reports and the lock name the file, data/ holds a key made for the folder, the items have a guid of
            // their own : the rest is the same.
            let files: Vec<(String, String)> = files_of(&folder)
                .into_iter()
                .filter(|path| !["reports", "data", LOCK].iter().any(|own| path.starts_with(folder.join(own))))
                .map(|path| {
                    let text = std::fs::read_to_string(&path).unwrap();
                    let text = text.lines().filter(|line| !line.starts_with("guid: ")).collect::<Vec<_>>().join("\n");
                    (path.strip_prefix(&folder).unwrap().display().to_string(), text)
                })
                .collect();
            assert!(files.len() > 30, "{}", files.len());
            written.push((files, report.auth, report.notes));
        }
        assert_eq!(written[0], written[1]);
    }

    /// A folder which still has the `config.toml` of before beside its `config.jsonc` : the Supabase CLI reads the second
    /// one, so does the importer.
    #[tokio::test]
    async fn an_older_settings_file_beside_is_not_read() {
        let (app, _) = sample();
        let supabase = app.path().join("supabase");
        std::fs::write(supabase.join("config.toml"), "project_id = \"old\"\n[api]\nport = 1\n").unwrap();
        let folder = app.path().join("api_maker");
        let report = import(&folder, Options::default()).await.unwrap();
        assert_eq!(report.project, "teamboard");
        assert!(std::fs::read_to_string(folder.join("config.toml")).unwrap().contains("port = 54321"));
        // Two JSON files : the CLI refuses them, the importer too, and writes nothing.
        let (app, _) = sample();
        let supabase = app.path().join("supabase");
        std::fs::copy(supabase.join("config.jsonc"), supabase.join("config.json")).unwrap();
        let folder = app.path().join("api_maker");
        let error = import(&folder, Options::default()).await.unwrap_err();
        assert!(error.contains("has a config.json and a config.jsonc : keep the one you use"), "{error}");
        assert!(!folder.exists());
    }

    #[tokio::test]
    async fn a_second_import_keeps_what_a_person_changed() {
        let (app, _) = sample();
        let folder = app.path().join("api_maker");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("config.toml"), SETTINGS).unwrap();
        import(&folder, Options::default()).await.unwrap();
        let hello = folder.join("edge_functions/hello/index.ts");
        std::fs::write(&hello, "// mine\n").unwrap();
        let again = import(&folder, Options::default()).await.unwrap();
        let done =
            |path: &str| again.written.iter().find(|written| written.path == path).map(|written| written.done.clone());
        assert_eq!(done("edge_functions/hello/index.ts").as_deref(), Some("theirs"));
        assert_eq!(done("edge_functions/_shared/cors.ts").as_deref(), Some("same"));
        assert_eq!(std::fs::read_to_string(&hello).unwrap(), "// mine\n");
        assert!(folder.join("edge_functions/hello/index.ts.import").is_file());
        // A file of the importer it changed since is written again.
        let shared = app.path().join("supabase/functions/_shared/cors.ts");
        std::fs::write(&shared, format!("{}\n// changed in supabase/\n", std::fs::read_to_string(&shared).unwrap()))
            .unwrap();
        let third = import(&folder, Options::default()).await.unwrap();
        assert_eq!(
            third
                .written
                .iter()
                .find(|written| written.path == "edge_functions/_shared/cors.ts")
                .map(|written| written.done.as_str()),
            Some("written")
        );
        assert!(
            std::fs::read_to_string(folder.join("edge_functions/_shared/cors.ts"))
                .unwrap()
                .ends_with("// changed in supabase/\n")
        );
    }

    #[tokio::test]
    async fn a_webhook_of_the_dashboard_becomes_an_event_the_engine_delivers() {
        let (app, _) = sample();
        std::fs::write(
            app.path().join("supabase/migrations/20990101000000_hook.sql"),
            "create trigger \"task_hook\" after insert or update on \"public\".\"tasks\" for each row execute function \"supabase_functions\".\"http_request\"('http://host.docker.internal:54321/functions/v1/on-task', 'POST', '{\"Content-Type\":\"application/json\"}', '{}', '3000');\n",
        )
        .unwrap();
        let folder = app.path().join("api_maker");
        let report = import(&folder, Options::default()).await.unwrap();
        let written: classify::DashboardWebhook =
            serde_json::from_str(&std::fs::read_to_string(folder.join("webhooks/task_hook.json")).unwrap()).unwrap();
        assert_eq!(written.events, ["INSERT", "UPDATE"]);
        assert_eq!(written.timeout_ms, 3000);
        let yaml = std::fs::read_to_string(
            folder.join("src/web_socket_events/supabasewebhookstask_hook/supabasewebhookstask_hook.yaml"),
        )
        .unwrap();
        assert!(yaml.contains("name: supabase/webhooks/task_hook\n"), "{yaml}");
        // The new folder's settings say the mode ; the hand-written webhook of the sample stays a trigger.
        let config = std::fs::read_to_string(folder.join("config.toml")).unwrap();
        assert!(config.contains("mode = \"events\""), "{config}");
        assert!(
            report.notes.iter().any(|note| note.contains("1 database webhook(s) of the Dashboard")),
            "{:?}",
            report.notes
        );
        works_whole(&report);
        let webhooks = super::super::webhooks::Webhooks::read(&folder);
        assert_eq!(webhooks.tables(), ["public.tasks"]);
    }

    /// Every item the importer writes into `src/` is one the project's account saves : the instance, the groups, the
    /// provider of Supabase's users, the WebSocket events of Realtime and of a webhook. Needs `AM_TEST_REDIS`.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn every_item_the_importer_writes_is_saved_by_the_account() {
        let Some((app, _root)) = crate::testing::installation("importer_items").await else { return };
        let (folder_of_app, _) = sample();
        std::fs::write(
            folder_of_app.path().join("supabase/migrations/20990101000000_hook.sql"),
            "create trigger \"task.hook\" after insert on \"public\".\"tasks\" for each row execute function \"supabase_functions\".\"http_request\"('http://127.0.0.1:54321/functions/v1/on-task', 'POST', '{}', '{}', '1000');\n",
        )
        .unwrap();
        let folder = folder_of_app.path().join("api_maker");
        import(&folder, Options::default()).await.unwrap();
        let written: Vec<(PathBuf, Vec<u8>)> = files_of(&folder.join("src"))
            .into_iter()
            .map(|path| (path.clone(), std::fs::read(&path).unwrap()))
            .collect();
        let tag = uuid::Uuid::new_v4().simple().to_string()[..8].to_owned();
        let person = crate::testing::person(&app, "ADMIN", &format!("import{tag}@example.com"), "the password").await;
        let id = bson::oid::ObjectId::parse_str(person.get_str("_id").unwrap()).unwrap();
        let users = app.meta.database().collection::<bson::Document>(crate::app::collection::USERS);
        let user = std::sync::Arc::new(users.find_one(bson::doc! { "_id": id }).await.unwrap().unwrap());
        let context = Context::of_folder(&folder, &|_| None).unwrap();
        let report = context.files.load(&app, &user, &user).await;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        // Each kind is in the account.
        for (collection, name) in [
            (crate::app::collection::INSTANCES, "supabase"),
            (crate::app::collection::GROUPS, "anon"),
            (crate::app::collection::GROUPS, "service_role"),
            (crate::app::collection::WEB_SOCKET_EVENTS, "supabase/realtime/public/tasks"),
            (crate::app::collection::WEB_SOCKET_EVENTS, "supabase/webhooks/task_hook"),
        ] {
            let found = app.find(collection, bson::doc! { "name": name, "user": id }).await.unwrap();
            assert_eq!(found.len(), 1, "{collection} {name}");
        }
        let providers = app.find(crate::app::collection::AUTH_PROVIDERS, bson::doc! { "user": id }).await.unwrap();
        assert!(providers.iter().any(|found| found.get_str("generatorType").ok() == Some("SUPABASE")), "{providers:?}");
        // Each item has the guid of its file, and the reading wrote nothing back : the files are as the importer wrote
        // them, their words too.
        let groups = app.find(crate::app::collection::GROUPS, bson::doc! { "name": "anon", "user": id }).await.unwrap();
        let anon = std::fs::read_to_string(folder.join("src/groups/anon/anon.yaml")).unwrap();
        let guid = anon.lines().find_map(|line| line.strip_prefix("guid: ")).unwrap();
        assert_eq!(groups[0].get_str("guid").ok(), Some(guid));
        let now: Vec<(PathBuf, Vec<u8>)> = files_of(&folder.join("src"))
            .into_iter()
            .map(|path| (path.clone(), std::fs::read(&path).unwrap()))
            .collect();
        assert_eq!(now, written, "the engine wrote nothing back into src/");
    }

    #[test]
    fn the_report_says_who_sends_the_mails_and_sms() {
        let notes = |text: &str| {
            let env = |name: &str| {
                (name == "SECRET").then(|| "v1,whsec_c2FtcGxlLWhvb2stc2VjcmV0LW5vdC1yZWFsLTAxMjM=".to_owned())
            };
            let text = format!("project_id = \"p\"\n[api]\nport = 54321\n{text}");
            let file = am_supabase::config::SupabaseFile { name: "config.toml", text };
            auth_notes(&Project::read(None, Some(&file), &env).unwrap())
        };
        // Supabase's own service : what to set before people use it, nothing on a developer's machine.
        let plain = notes("");
        assert_eq!(plain.len(), 2, "{plain:?}");
        assert!(plain[0].contains("npx api-maker hook new send-email --provider=resend"), "{plain:?}");
        assert!(plain[1].contains("http://127.0.0.1:54324") && plain[1].contains("nothing has to be set"), "{plain:?}");
        // A provider of SMS of the settings, an SMTP server.
        let sent = notes("[auth.sms.twilio]\nenabled = true\n\n[auth.email.smtp]\nenabled = true\nhost = \"h\"\n");
        assert!(
            sent[0].contains("`npx api-maker hook new send-email` writes a function")
                && sent[1].contains("hook new send-sms --provider=twilio"),
            "{sent:?}"
        );
        // Hooks : as they are, one of the Supabase project, one whose secret is missing.
        let hooked = notes(
            "[auth.hook.custom_access_token]\nenabled = true\nuri = \"pg-functions://postgres/public/claims\"\n\n\
             [auth.hook.send_sms]\nenabled = true\nuri = \"https://abc.supabase.co/functions/v1/send-sms\"\nsecrets = \"env(SECRET)\"\n\n\
             [auth.hook.before_user_created]\nenabled = true\nuri = \"https://example.com/who\"\nsecrets = \"env(MISSING)\"\n",
        );
        let has = |text: &str| hooked.iter().any(|note| note.contains(text));
        assert!(
            has("The hook `custom_access_token` is called as on Supabase (`pg-functions://postgres/public/claims`)."),
            "{hooked:?}"
        );
        assert!(has("`uri = \"http://127.0.0.1:54321/functions/v1/send-sms\"`"), "{hooked:?}");
        assert!(has("The hook `before_user_created` can not be called yet"), "{hooked:?}");
    }

    #[tokio::test]
    async fn a_dry_run_writes_nothing() {
        let (app, _) = sample();
        let folder = app.path().join("api_maker");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("config.toml"), SETTINGS).unwrap();
        let report = import(&folder, Options { dry_run: true }).await.unwrap();
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1, "only the settings");
        assert!(report.written.iter().all(|written| written.done == "written"));
        assert!(report.markdown().contains("## Edge Functions"));
    }

    /// The items of `src/` carry their guid as the importer writes them, and an import again keeps it : the engine has
    /// nothing to write back at its start, and nothing of an item which did not change moves.
    #[tokio::test]
    async fn the_items_carry_their_guid_and_an_import_again_keeps_it() {
        let (app, _) = sample();
        let folder = app.path().join("api_maker");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("config.toml"), SETTINGS).unwrap();
        import(&folder, Options::default()).await.unwrap();
        let items = |folder: &Path| -> Vec<(String, String)> {
            let mut found: Vec<(String, String)> = files_of(&folder.join("src"))
                .into_iter()
                .filter(|path| path.extension().is_some_and(|extension| extension == "yaml"))
                .map(|path| (path.display().to_string(), std::fs::read_to_string(&path).unwrap()))
                .collect();
            found.sort();
            found
        };
        let first = items(&folder);
        assert_eq!(first.len(), 7, "the instance, the provider, three groups, two events : {first:?}");
        for (path, text) in &first {
            let guids: Vec<&str> = text.lines().filter_map(|line| line.strip_prefix("guid: ")).collect();
            assert_eq!(guids.len(), 1, "{path} : {text}");
            assert_eq!(guids[0].len(), 26, "a ULID : {path}");
            let name = text.lines().position(|line| line.starts_with("name:")).unwrap();
            assert!(
                text.lines().nth(name + 1).is_some_and(|line| line.starts_with("guid: ")),
                "beside the name : {path}"
            );
            assert!(text.starts_with("# Written by `api-maker supabase import`"), "its words kept : {path}");
        }
        let all: std::collections::BTreeSet<&str> =
            first.iter().filter_map(|(_, text)| text.lines().find_map(|line| line.strip_prefix("guid: "))).collect();
        assert_eq!(all.len(), first.len(), "a guid of its own for each item");
        // An import again : every item as it was, its guid kept.
        let report = import(&folder, Options::default()).await.unwrap();
        assert_eq!(items(&folder), first);
        let src: Vec<&Written> = report.written.iter().filter(|written| written.path.starts_with("src/")).collect();
        assert!(!src.is_empty() && src.iter().all(|written| written.done == "same"), "{src:?}");
    }

    #[tokio::test]
    async fn a_folder_without_supabase_is_refused() {
        let app = tempfile::tempdir().unwrap();
        let error = import(&app.path().join("api_maker"), Options::default()).await.unwrap_err();
        assert!(error.contains("has no config.jsonc and no config.toml"), "{error}");
    }
}
