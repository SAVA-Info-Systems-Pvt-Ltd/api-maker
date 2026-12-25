//! What the Edge Functions of a Supabase project run in, as the account of the project says it in its Sandbox Settings
//! (`settings.sandbox.edgeFunctions`).
//!
//! ```json
//! "edgeFunctions": {
//!   "runIn": "automatic", "memoryMb": 256, "idleMinutes": 5,
//!   "sandboxMemoryMb": 2048, "sandboxProcessors": 2,
//!   "permissions": { "net": ["api.stripe.com"], "run": ["ffmpeg"] }
//! }
//! ```
//!
//! - `runIn` : `sandbox`, each function a process of Deno in one sandbox of the project ; `process`, processes of the
//!   machine of the server ; `automatic` (when nothing is said), a sandbox where Docker answers, else processes.
//!   `run_in` below `[edge_runtime]` of the `config.toml` of the project wins over it.
//! - `memoryMb` : the most memory the code of one function takes (the heap of V8). Nothing : what Deno takes by itself.
//! - `idleMinutes` : how long a function with nothing to do runs on, 5 when nothing is said. 0 : for ever.
//! - `sandboxMemoryMb`, `sandboxProcessors` : the most the sandbox of the functions takes of its machine, all functions
//!   together. Nothing : no limit.
//! - `permissions` : what a function may do ([`crate::sandbox_permissions`]) over what it may on Supabase
//!   ([`Permissions::of_functions`]).
//!
//! The version of Deno and its Dockerfile are the ones the account keeps for its code on Deno
//! (`environments.javascript.runtimes.deno`) : a program a function may run is installed there. The packages of the
//! account are not the ones of the functions : each function names its own.

use std::sync::Arc;
use std::time::Duration;

use am_sandbox::house::{Limits, Plan};
use am_sandbox::permissions::Permissions;
use am_sandbox::{Account, Environment, Family};
use am_value::js::value::{as_number, to_text};
use bson::{Bson, Document, doc};

use crate::app::{App, collection};
use crate::error::Thrown;
use crate::supabase::{Context, functions};
use crate::{sandbox_env, sandbox_permissions};

/// The key of these settings below `settings.sandbox`.
pub const KEY: &str = "edgeFunctions";
/// The key of the environment of the functions among the ones of their account : their sandboxes are their own.
pub const ENVIRONMENT: &str = "edge_functions";
/// Where Deno keeps the packages of the functions in their sandbox : a volume, which outlives the sandbox.
pub const DENO_FOLDER: &str = "/opt/am/deno";
/// How long a function may have nothing to do before it ends, when nothing is said.
pub const IDLE: Duration = Duration::from_secs(5 * 60);

/// The least and the most memory of a function, in MB.
const MEMORY: std::ops::RangeInclusive<f64> = 32.0..=65_536.0;
/// The least and the most memory of the sandbox of the functions, in MB.
const MEMORY_OF_SANDBOX: std::ops::RangeInclusive<f64> = 128.0..=1_048_576.0;
/// The least and the most processors of the sandbox of the functions.
const PROCESSORS: std::ops::RangeInclusive<f64> = 0.1..=1024.0;
/// The most minutes a function with nothing to do runs on : a year.
const MOST_IDLE_MINUTES: f64 = 525_600.0;

/// What the functions run in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum RunIn {
    /// A sandbox where there can be one, else processes of the machine of the server.
    #[default]
    Automatic,
    /// A sandbox : a function which can not have one does not start.
    Sandbox,
    /// Processes of the machine of the server.
    Process,
}

impl RunIn {
    /// Every one of them, in the order the admin panel lists them.
    pub const ALL: [Self; 3] = [Self::Automatic, Self::Sandbox, Self::Process];

    /// Its name in the settings.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Sandbox => "sandbox",
            Self::Process => "process",
        }
    }

    /// The one of a name.
    #[must_use]
    pub fn of_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.name() == name.trim().to_ascii_lowercase())
    }
}

/// What the Edge Functions of an account run in.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// A sandbox, or processes.
    pub run_in: RunIn,
    /// The most memory the code of one function takes, in MB.
    pub memory_mb: Option<u32>,
    /// How long a function with nothing to do runs on. `None` : for ever.
    pub idle: Option<Duration>,
    /// The most the sandbox takes of its machine.
    pub limits: Limits,
    /// What a function may do.
    pub permissions: Permissions,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            run_in: RunIn::Automatic,
            memory_mb: None,
            idle: Some(IDLE),
            limits: Limits::default(),
            permissions: Permissions::of_functions(),
        }
    }
}

/// The number of a setting, when it is one in a range.
fn number(stored: &Document, name: &str, range: &std::ops::RangeInclusive<f64>) -> Option<f64> {
    stored.get(name).and_then(as_number).filter(|number| range.contains(number))
}

impl Settings {
    /// The settings an account keeps for its functions. What can not be one says nothing : it is refused when it is saved
    /// ([`refusal`]).
    #[must_use]
    pub fn of(user: &Document) -> Self {
        let sandbox = user.get_document("settings").ok().and_then(|settings| settings.get_document("sandbox").ok());
        match sandbox.and_then(|sandbox| sandbox.get_document(KEY).ok()) {
            Some(stored) => Self::read(stored),
            None => Self::default(),
        }
    }

    /// The settings of the functions of a project : the ones of its account, and what its `config.toml` says over them.
    #[must_use]
    pub fn of_project(user: Option<&Document>, context: &Context) -> Self {
        let mut settings = user.map(Self::of).unwrap_or_default();
        if let Some(run_in) = said_by_project(context) {
            settings.run_in = run_in;
        }
        settings
    }

    fn read(stored: &Document) -> Self {
        let memory = number(stored, "memoryMb", &MEMORY);
        let idle = number(stored, "idleMinutes", &(0.0..=MOST_IDLE_MINUTES));
        let of_sandbox = number(stored, "sandboxMemoryMb", &MEMORY_OF_SANDBOX);
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "small positive numbers")]
        Self {
            run_in: stored.get_str("runIn").ok().and_then(RunIn::of_name).unwrap_or_default(),
            memory_mb: memory.map(|mb| mb as u32),
            idle: match idle {
                Some(minutes) if minutes <= 0.0 => None,
                Some(minutes) => Some(Duration::from_secs_f64((minutes * 60.0).max(5.0))),
                None => Some(IDLE),
            },
            limits: Limits {
                memory: of_sandbox.map(|mb| (mb as u64) << 20),
                processors: number(stored, "sandboxProcessors", &PROCESSORS),
                ..Limits::default()
            },
            permissions: sandbox_permissions::read(stored).or(&Permissions::of_functions()),
        }
    }

    /// Something which tells the settings a process was started with from others.
    #[must_use]
    pub fn key(&self) -> String {
        format!("{:?}|{:?}|{:?}|{}", self.run_in, self.memory_mb, self.idle, self.permissions.key())
    }
}

/// What the `config.toml` of a project says its functions run in (`[edge_runtime] run_in`).
#[must_use]
pub fn said_by_project(context: &Context) -> Option<RunIn> {
    context.project.text("edge_runtime.run_in").and_then(RunIn::of_name)
}

/// Why the settings of the functions can not be saved, in the words of a person. `None` for settings which can be.
#[must_use]
pub fn refusal(stored: &Bson) -> Option<String> {
    let stored = match stored {
        Bson::Null | Bson::Undefined => return None,
        Bson::Document(stored) => stored,
        _ => return Some("The settings of the Edge Functions are no object.".to_owned()),
    };
    let is_silent = |value: &Bson| matches!(value, Bson::Null | Bson::Undefined);
    for (name, value) in stored.iter().filter(|(_, value)| !is_silent(value)) {
        let refused = match name.as_str() {
            "runIn" => value.as_str().and_then(RunIn::of_name).is_none().then(|| {
                format!(
                    "Edge Functions run in '{}', '{}' or '{}', not in '{}'.",
                    RunIn::Automatic.name(),
                    RunIn::Sandbox.name(),
                    RunIn::Process.name(),
                    to_text(value)
                )
            }),
            "memoryMb" => out_of(value, &MEMORY).then(|| {
                "The memory of an Edge Function is a number of MB from 32 to 65536 : leave it empty for no limit.".to_owned()
            }),
            "idleMinutes" => out_of(value, &(0.0..=MOST_IDLE_MINUTES)).then(|| {
                "An Edge Function with nothing to do ends after a number of minutes : 0 keeps it, up to 525600 (a year)."
                    .to_owned()
            }),
            "sandboxMemoryMb" => out_of(value, &MEMORY_OF_SANDBOX).then(|| {
                "The memory of the sandbox of the Edge Functions is a number of MB from 128 : leave it empty for no limit."
                    .to_owned()
            }),
            "sandboxProcessors" => out_of(value, &PROCESSORS).then(|| {
                "The processors of the sandbox of the Edge Functions are a number from 0.1 (1.5 is one and a half) : leave it empty for no limit."
                    .to_owned()
            }),
            sandbox_permissions::KEY => sandbox_permissions::refusal(&am_sandbox::Deno, stored),
            other => Some(format!(
                "'{other}' is no setting of the Edge Functions : runIn, memoryMb, idleMinutes, sandboxMemoryMb, sandboxProcessors, permissions."
            )),
        };
        if refused.is_some() {
            return refused;
        }
    }
    None
}

fn out_of(value: &Bson, range: &std::ops::RangeInclusive<f64>) -> bool {
    as_number(value).is_none_or(|number| !range.contains(&number))
}

/// The environment of the sandbox of the functions of an account : Deno as the account keeps it for its code, without the
/// packages of that code.
#[must_use]
pub fn environment(app: &App, user: &Document) -> Option<Environment> {
    let mut environment = sandbox_env::environment_of_runtime(app, user, Family::JavaScript, Some("deno"))
        .filter(|environment| environment.runtime.name() == "deno")?;
    environment.packages.clear();
    // What each function may do is said as it starts : its image is the same whatever that is.
    environment.permissions = Permissions::default();
    ENVIRONMENT.clone_into(&mut environment.key);
    let account = user.get_object_id("_id").map(|id| id.to_hex()).unwrap_or_default();
    environment.house =
        Some(Plan { volume: Some((volume(&account), DENO_FOLDER.to_owned())), limits: Settings::of(user).limits });
    Some(environment)
}

/// The account whose sandbox the functions run in : one sandbox on each server.
#[must_use]
pub fn account(app: &App, user: &Document) -> Option<Account> {
    Some(Account {
        id: user.get_object_id("_id").ok()?.to_hex(),
        max: 1,
        environment: environment(app, user)?,
        among_oldest: None,
        restart: None,
    })
}

/// The project this server runs, when it is the one of an account.
fn project_of(app: &App, user: &Document) -> Option<Arc<Context>> {
    let context = app.supabase.get()?;
    let is_theirs = context.account().is_some_and(|id| user.get_object_id("_id").is_ok_and(|theirs| theirs == id));
    is_theirs.then_some(context)
}

/// The environment the functions of an account run in on this server : when it runs a project of the account which has
/// some, and they do not run as processes. Its image is made ready with the ones the code of the account runs in.
#[must_use]
pub fn needed(app: &App, user: &Document) -> Option<Environment> {
    let context = project_of(app, user)?;
    let runs = Settings::of_project(Some(user), &context).run_in != RunIn::Process;
    if !runs || functions::names(&context).is_empty() { None } else { environment(app, user) }
}

/// The functions of the project of an account on this server, as the page of the Sandbox Settings shows them : their
/// names, and where they run now. `null` when this server runs no project of the account.
pub async fn shown(app: &App, user: &Document) -> Bson {
    let Some(context) = project_of(app, user) else { return Bson::Null };
    let mut shown = match am_value::json5::from_json(context.functions.homes.describe(&context).await) {
        Bson::Document(shown) => shown,
        _ => Document::new(),
    };
    shown.insert("project", &context.project.name);
    shown.insert("functions", functions::names(&context));
    Bson::Document(shown)
}

/// The volume the packages of the functions of an account are kept in. The account alone names it : the port, which tells
/// the servers of a machine apart, is another one at each start of an engine in the process of an app, and the same one
/// for every project which keeps the default.
pub(crate) fn volume(account: &str) -> String {
    format!("AM____deno____{account}")
}

/// Removes the volume of the functions of the project this server runs once they need no sandbox : there are none any
/// more, or they run as processes. One a sandbox uses stays, and so do the ones of other projects : their servers know.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn tidy(app: &App) -> Result<(), Thrown> {
    let Some(id) = app.supabase.get().and_then(|context| context.account()) else { return Ok(()) };
    let Some(user) = app.find_one(collection::USERS, doc! { "_id": id }).await? else { return Ok(()) };
    if needed(app, &user).is_none() {
        let volume = volume(&id.to_hex());
        if app.sandboxes.host().remove_volume(&volume).await {
            tracing::info!(%volume, "the packages of the Edge Functions were removed : no sandbox needs them");
        }
    }
    Ok(())
}

/// What the admin panel offers for the functions : the ways to run them, the limits of Supabase to compare with.
#[must_use]
pub fn offered() -> Document {
    doc! {
        "runIn": RunIn::ALL.map(RunIn::name).to_vec(),
        "idleMinutes": IDLE.as_secs_f64() / 60.0,
        // The memory a function has on Supabase.
        "memoryMbOfSupabase": 256,
    }
}

#[cfg(test)]
mod tests {
    use am_sandbox::permissions::{Allowed, Kind};

    use super::*;

    fn user(functions: Document) -> Document {
        doc! { "_id": bson::oid::ObjectId::new(), "settings": { "sandbox": { "edgeFunctions": functions } } }
    }

    #[test]
    fn functions_run_as_on_supabase_when_nothing_is_said() {
        let quiet = Settings::of(&doc! {});
        assert_eq!(quiet, Settings::default());
        assert_eq!((quiet.run_in, quiet.idle, quiet.memory_mb), (RunIn::Automatic, Some(IDLE), None));
        assert_eq!(quiet.permissions.get(Kind::Run), Some(&Allowed::Nothing));
        assert_eq!(Settings::of(&user(doc! {})), quiet);
        // What can not be a setting says nothing.
        let broken =
            doc! { "runIn": "cloud", "memoryMb": -5, "idleMinutes": "soon", "sandboxProcessors": 0, "permissions": [] };
        assert_eq!(Settings::of(&user(broken)), quiet);
    }

    #[test]
    fn functions_run_as_their_account_says() {
        let said = Settings::of(&user(doc! {
            "runIn": "Sandbox", "memoryMb": 256, "idleMinutes": 0, "sandboxMemoryMb": 1024.0, "sandboxProcessors": 1.5,
            "permissions": { "run": ["ffmpeg"] },
        }));
        assert_eq!((said.run_in, said.memory_mb, said.idle), (RunIn::Sandbox, Some(256), None));
        assert_eq!(said.limits, Limits { memory: Some(1 << 30), processors: Some(1.5), ..Limits::default() });
        assert_eq!(said.permissions.get(Kind::Run), Some(&Allowed::Only(vec!["ffmpeg".to_owned()])));
        assert_eq!(said.permissions.get(Kind::Net), Some(&Allowed::Everything), "as on Supabase");
        assert_eq!(said.permissions.get(Kind::Read), Some(&Allowed::Nothing));
        assert_ne!(said.key(), Settings::default().key());
        // Half a minute is one ; less than a few seconds is none.
        let soon = |minutes: f64| Settings::of(&user(doc! { "idleMinutes": minutes })).idle;
        assert_eq!((soon(0.5), soon(0.01)), (Some(Duration::from_secs(30)), Some(Duration::from_secs(5))));
    }

    #[test]
    fn what_can_be_no_setting_is_refused_in_words() {
        let refused = |functions: Document| refusal(&Bson::Document(functions));
        assert_eq!(refusal(&Bson::Null), None);
        assert_eq!(refused(doc! {}), None);
        assert_eq!(
            refused(
                doc! { "runIn": "process", "memoryMb": 512, "idleMinutes": 2.5, "sandboxMemoryMb": Bson::Null, "sandboxProcessors": 0.5, "permissions": { "net": true } }
            ),
            None
        );
        for (functions, said) in [
            (doc! { "runIn": "lambda" }, "not in 'lambda'"),
            (doc! { "memoryMb": 8 }, "from 32"),
            (doc! { "idleMinutes": -1 }, "0 keeps it"),
            (doc! { "sandboxMemoryMb": 64 }, "from 128"),
            (doc! { "sandboxProcessors": "all" }, "from 0.1"),
            (doc! { "permissions": { "network": true } }, "is no permission of Deno"),
            (doc! { "regions": ["eu"] }, "'regions' is no setting"),
        ] {
            let why = refused(functions).unwrap_or_default();
            assert!(why.contains(said), "{said} : {why}");
        }
        assert!(refusal(&Bson::Boolean(true)).is_some());
    }

    #[tokio::test]
    async fn the_functions_have_a_sandbox_of_their_own_with_the_deno_of_their_account() {
        let (app, _root) = crate::testing::app().await;
        let user = doc! { "_id": bson::oid::ObjectId::new(), "settings": { "sandbox": {
            "environments": { "javascript": {
                "runtime": "node", "version": "22", "packages": [{ "name": "lodash", "version": "4.17.21" }],
                "runtimes": { "deno": { "version": "2.8.3", "dockerfile": "FROM {{AM_BASE_IMAGE}}\nRUN true\n{{AM_RUNNER}}", "permissions": { "net": false } } },
            } },
            "edgeFunctions": { "sandboxProcessors": 2 },
        } } };
        let found = account(&app, &user).expect("an account");
        let environment = &found.environment;
        assert_eq!((found.max, found.restart, environment.key.as_str()), (1, None, ENVIRONMENT));
        assert_eq!((environment.runtime.name(), environment.version()), ("deno", "2.8.3"));
        assert!(environment.dockerfile.is_some() && environment.packages.is_empty());
        assert!(environment.permissions.is_empty(), "what a function may do is no part of its image");
        let plan = environment.house.as_ref().expect("a house");
        assert_eq!(plan.limits.processors, Some(2.0));
        let (volume, at) = plan.volume.as_ref().expect("a volume");
        assert_eq!(volume, &format!("AM____deno____{}", found.id), "the same one at each start, whatever the port");
        assert_eq!(at, DENO_FOLDER);
        // An account which says nothing : the default Deno.
        let quiet = super::environment(&app, &doc! { "_id": bson::oid::ObjectId::new() }).expect("an environment");
        assert_eq!(quiet.version(), quiet.runtime.default_version());
        assert!(super::account(&app, &doc! {}).is_none(), "nobody's");
    }

    /// The page of the sandboxes shows the functions of the project of an account with a sandbox of their own, and their
    /// image is one the account needs.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_page_of_the_sandboxes_shows_the_functions_of_the_project_of_an_account() {
        use crate::supabase::functions::tests::{Functioning, Way};

        let Functioning { app: _folder, context, .. } =
            Functioning::made("", &[("hello/index.ts", "Deno.serve(() => new Response('hello'))\n")]);
        let context = Arc::new(context);
        let server = Way::Sandbox.give(&context, Document::new()).await.expect("a server");
        let app = &server.app;
        let account = async || {
            let found = app.find_one(crate::app::collection::USERS, doc! { "_id": server.id }).await;
            found.expect("asked").expect("the account").as_ref().clone()
        };
        let keys = async || {
            let needed = sandbox_env::environments_needed_by(app, &account().await).await.expect("the environments");
            needed.into_iter().map(|environment| environment.key).collect::<Vec<_>>()
        };
        assert!(
            keys().await.is_empty() && shown(app, &account().await).await == Bson::Null,
            "a server without a project"
        );
        app.supabase.set(Arc::clone(&context));
        assert_eq!(keys().await, [ENVIRONMENT]);

        let overview = sandbox_env::overview(app, &account().await).await.expect("the overview");
        let functions = overview.get_document("edgeFunctions").expect("the functions");
        assert_eq!(functions.get_str("project").ok(), Some("fns"));
        assert_eq!(functions.get_array("functions").ok(), Some(&vec![Bson::from("hello")]));
        assert_eq!((functions.get_str("runIn").ok(), functions.get_str("in").ok()), (Some("sandbox"), Some("sandbox")));
        let environments = overview.get_array("environments").expect("the environments");
        let theirs = environments
            .iter()
            .filter_map(Bson::as_document)
            .find(|environment| environment.get_str("key").ok() == Some(ENVIRONMENT));
        let theirs = theirs.expect("the environment of the functions");
        assert_eq!((theirs.get_str("runtime").ok(), theirs.get_bool("needed").ok()), (Some("deno"), Some(true)));
        let rebuilt =
            sandbox_env::rebuild(app, &account().await, "javascript", Some("deno"), true).await.expect("asked");
        let environment = environment(app, &account().await).expect("an environment");
        assert_eq!(rebuilt.get_str("image").ok(), app.sandboxes.host().image_name(&environment).await.ok().as_deref());

        // As processes they need no image, and another account has no functions here.
        server.says(doc! { "runIn": "process" }).await;
        assert!(keys().await.is_empty());
        let functions = shown(app, &account().await).await;
        assert_eq!(functions.as_document().and_then(|functions| functions.get_str("in").ok()), Some("process"));
        assert_eq!(shown(app, &doc! { "_id": bson::oid::ObjectId::new() }).await, Bson::Null);
    }

    /// The packages of the functions stay for the next sandbox, and for the next start of the server. They go once the
    /// functions need no sandbox ; the ones of other projects are left alone.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_packages_of_the_functions_stay_until_no_sandbox_needs_them() {
        use crate::supabase::functions::tests::{Functioning, Way};

        if !Way::Docker.is_there().await {
            return;
        }
        let Functioning { app: _folder, context, .. } =
            Functioning::made("", &[("hello/index.ts", "Deno.serve(() => new Response('hello'))\n")]);
        let context = Arc::new(context);
        let Some(server) = Way::Docker.give(&context, Document::new()).await else { return };
        let app = &server.app;
        let docker = |args: &[&str]| {
            let ran = std::process::Command::new("docker").args(args).output().expect("docker");
            ran.status.success()
        };
        let (theirs, others) = (volume(&server.id.to_hex()), volume(&bson::oid::ObjectId::new().to_hex()));
        assert!(docker(&["volume", "create", &theirs]) && docker(&["volume", "create", &others]));
        let is_there = |volume: &str| docker(&["volume", "inspect", volume]);

        tidy(app).await.expect("asked");
        let without_a_project = is_there(&theirs);
        app.supabase.set(Arc::clone(&context));
        tidy(app).await.expect("asked");
        let needed = is_there(&theirs);
        server.says(doc! { "runIn": "process" }).await;
        tidy(app).await.expect("asked");
        let as_processes = is_there(&theirs);
        let left_alone = is_there(&others) && docker(&["volume", "rm", &others]);
        assert_eq!((without_a_project, needed, as_processes, left_alone), (true, true, false, true));
    }
}
