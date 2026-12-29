//! The functions which run : a Deno for each, started at its first call with `boot.ts` and the function, its environment
//! the secrets of the functions alone. A function which is broken, busy or out of memory takes no other one with it.
//!
//! - They run in a sandbox of the account of the project, or as processes of this machine ([`super::home`]).
//! - A call starts the function when it does not run (a few hundredths of a second once its packages are there), and
//!   starts it again when one of its files, its settings or a secret changed : what the old one was doing comes to its
//!   end first.
//! - It ends by itself after a while without anything to do (`idleMinutes`, 5 when nothing is said), and when the engine
//!   goes (its standard input ends).
//! - It may use the network, read its own files and write temporary ones. It starts no program, and does not see the
//!   rest of the machine. The account may allow more, or less ([`crate::sandbox_functions`]).
//! - What it writes is in the log of the engine, and the last lines of every function are kept for the panel.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use am_sandbox::Launch;
use am_sandbox::house::{House, NotStarted, Program};
use am_sandbox::permissions::{Allowed, Kind, Needs};
use bytes::Bytes;
use http_body_util::Full;
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;
use parking_lot::Mutex;
use serde_json::{Value, json};
use tokio::process::Command;

use super::home::{Home, Homes, Said};
use super::process::{Connection, Lines, Process, Reach};
use super::{deno, files, settings};
use crate::sandbox_functions::DENO_FOLDER;
use crate::supabase::Context;

/// What is started before a function.
const BOOT: &str = include_str!("boot.ts");
/// The embeddings of `Supabase.ai`, in a worker of the function which asks for them.
const AI: &str = include_str!("ai.ts");
/// How long a function may take to start : the first time fetches its packages.
const START_PATIENCE: Duration = Duration::from_secs(180);
/// How long what a function which is replaced was doing may go on.
const DRAIN: Duration = Duration::from_secs(400);
/// How long the functions are given when the engine stops.
const GOODBYE: Duration = Duration::from_secs(2);
/// How often the files of a function are looked at on a server : on a developer's machine, at every call.
const LOOKED_AT: Duration = Duration::from_secs(5);
/// The lines the panel shows, of all functions together.
const MOST_LINES: usize = 1000;
/// What Deno needs of the environment of the engine on its machine, when it is there : none of it is seen by the function
/// but the way through a proxy.
const OF_MACHINE: [&str; 6] = ["HOME", "USERPROFILE", "SystemRoot", "TMPDIR", "TEMP", "TMP"];
/// Where the programs of the machine are : for a function which may start one, and seen by it, as in a sandbox.
const OF_PROGRAMS: [&str; 2] = ["PATH", "PATHEXT"];
/// The way to the Internet, which Deno needs wherever a function runs.
const OF_NETWORK: [&str; 14] = [
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
    "https_proxy",
    "http_proxy",
    "all_proxy",
    "no_proxy",
    "DENO_TLS_CA_STORE",
    "DENO_AUTH_TOKENS",
    "NPM_CONFIG_REGISTRY",
    "npm_config_registry",
    "JSR_URL",
    "DENO_V8_FLAGS",
];
/// The files of the authorities Deno trusts besides its own.
const AUTHORITIES: [&str; 2] = ["DENO_CERT", "NODE_EXTRA_CA_CERTS"];
/// The memory V8 takes for the code of a process, among the options of its engine.
const HEAP: &str = "--max-old-space-size=";

/// The variables of the engine which say the way to the Internet, by name and value.
pub(super) fn of_network() -> Vec<(&'static str, String)> {
    OF_NETWORK.into_iter().filter_map(|name| std::env::var(name).ok().map(|value| (name, value))).collect()
}

/// The client a function is asked with : its connections are kept for a while.
pub type Asker = Client<Reach, Full<Bytes>>;

/// The running functions of a project.
#[derive(Default)]
pub struct Functions {
    slots: Mutex<HashMap<String, Arc<Slot>>>,
    lines: Mutex<VecDeque<Value>>,
    /// Where they run.
    pub homes: Arc<Homes>,
}

impl std::fmt::Debug for Functions {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Functions").finish_non_exhaustive()
    }
}

/// The place of a function : held while it starts, so that it starts once.
#[derive(Default)]
struct Slot {
    running: tokio::sync::Mutex<Option<Running>>,
    /// Why it did not start, the last time.
    problem: Mutex<Option<String>>,
}

/// A function which runs.
struct Running {
    process: Process,
    at: Place,
    version: Version,
    /// The files it imports from elsewhere than its folders.
    elsewhere: Vec<PathBuf>,
    looked: Instant,
}

/// Where a function listens, and what its requests carry.
#[derive(Debug, Clone)]
pub struct Place {
    /// Its port on 127.0.0.1, of this machine or of its sandbox.
    pub port: u16,
    /// `x-am-function-token`.
    pub token: String,
    /// How it is reached.
    reach: Reach,
    client: Asker,
}

impl Place {
    fn new(port: u16, token: String, house: Option<House>) -> Self {
        let reach = Reach { port, house };
        let client =
            Client::builder(TokioExecutor::new()).pool_idle_timeout(Duration::from_secs(30)).build(reach.clone());
        Self { port, token, reach, client }
    }

    /// What the function is asked with.
    #[must_use]
    pub const fn client(&self) -> &Asker {
        &self.client
    }

    /// A connection to the function.
    ///
    /// # Errors
    ///
    /// When it does not listen (any more).
    pub async fn connect(&self) -> std::io::Result<Connection> {
        self.reach.connect().await
    }
}

/// What a function was started with : its newest file, its secrets, and what its account said of the functions.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Version {
    files: u128,
    secrets: u64,
    said: String,
}

/// Where a function is : its first file, and the settings of Deno beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Code {
    /// The file it starts from.
    pub entry: PathBuf,
    /// The folder of the functions : what the function may read.
    pub folder: PathBuf,
    /// `deno.json` or an import map, when it has one.
    pub settings: Option<PathBuf>,
    /// Other files it may read (`static_files`).
    pub files: Vec<PathBuf>,
}

impl Functions {
    /// Where a function listens : started when it does not run, or when it changed.
    ///
    /// # Errors
    ///
    /// Why it does not start, in the words of Deno.
    pub async fn place(&self, context: &Context, name: &str, code: &Code) -> Result<Place, NotUp> {
        let slot = Arc::clone(self.slots.lock().entry(name.to_owned()).or_default());
        let mut running = slot.running.lock().await;
        let mut said = None;
        if let Some(found) = running.as_mut() {
            let alive = found.process.is_running();
            if alive {
                let look = context.project.is_local() || found.looked.elapsed() > LOOKED_AT;
                if !look {
                    return Ok(found.at.clone());
                }
                let now = self.homes.said(context).await;
                let house = found.process.house();
                let is_same = found.version == Version::of(context, code, &found.elsewhere, &now);
                if is_same && !self.homes.is_elsewhere(context, &now, house) {
                    found.looked = Instant::now();
                    return Ok(found.at.clone());
                }
                said = Some(now);
            }
            if let Some(old) = running.take().filter(|_| alive) {
                tokio::spawn(retire(old));
            }
        }
        let said = match said {
            Some(said) => said,
            None => self.homes.said(context).await,
        };
        match crate::boxed(self.start(context, name, code, &said)).await {
            Ok(started) => {
                *slot.problem.lock() = None;
                let at = started.at.clone();
                *running = Some(started);
                Ok(at)
            }
            Err(why) => {
                *slot.problem.lock() = Some(why.to_string());
                Err(why)
            }
        }
    }

    /// Ends a function which does not answer any more ; the next call starts it.
    pub async fn kill(&self, name: &str, at: &Place) {
        let Some(slot) = self.slots.lock().get(name).map(Arc::clone) else { return };
        let mut running = slot.running.lock().await;
        if running.as_ref().is_some_and(|found| found.at.token == at.token)
            && let Some(mut found) = running.take()
        {
            found.process.kill().await;
        }
    }

    /// A function which listens no more is ending : waits, a little, until it did, so that the next one who asks for its
    /// place starts it again.
    pub async fn ends(&self, name: &str, at: &Place) {
        let Some(slot) = self.slots.lock().get(name).map(Arc::clone) else { return };
        let until = Instant::now() + GOODBYE;
        while Instant::now() < until {
            let mut running = slot.running.lock().await;
            if !running.as_mut().is_some_and(|found| found.at.token == at.token && found.process.is_running()) {
                return;
            }
            drop(running);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Ends every function (the engine stops).
    pub async fn stop(&self) {
        let slots: Vec<Arc<Slot>> = self.slots.lock().drain().map(|(_, slot)| slot).collect();
        let mut ending = tokio::task::JoinSet::new();
        for slot in slots {
            let Some(Running { mut process, .. }) = slot.running.lock().await.take() else { continue };
            // The end of its input : it hears `beforeunload`, and ends.
            process.end_input();
            ending.spawn(async move {
                if tokio::time::timeout(GOODBYE, process.ended()).await.is_err() {
                    process.kill().await;
                }
            });
        }
        while ending.join_next().await.is_some() {}
    }

    /// Whether a function runs now, and why it did not start the last time.
    #[must_use]
    pub fn state(&self, name: &str) -> (bool, Option<String>) {
        let Some(slot) = self.slots.lock().get(name).map(Arc::clone) else { return (false, None) };
        let runs = match slot.running.try_lock() {
            Ok(mut running) => running.as_mut().is_some_and(|found| found.process.is_running()),
            // It starts right now.
            Err(_) => true,
        };
        let problem = slot.problem.lock().clone();
        (runs, problem)
    }

    /// The last lines the functions wrote, the oldest first ; of one function when it is named.
    #[must_use]
    pub fn lines(&self, name: Option<&str>) -> Vec<Value> {
        let lines = self.lines.lock();
        lines.iter().filter(|line| name.is_none_or(|name| line["function"] == name)).cloned().collect()
    }

    /// Keeps a line for the panel.
    fn keep(&self, name: &str, error: bool, text: &str) {
        let mut lines = self.lines.lock();
        if lines.len() >= MOST_LINES {
            lines.pop_front();
        }
        let at = chrono::Utc::now().timestamp_millis();
        lines.push_back(json!({ "at": at, "function": name, "error": error, "text": text }));
    }

    /// Has what the functions run in ready : their sandbox, or the Deno of this machine. In words, for the log.
    ///
    /// # Errors
    ///
    /// Why they can not run.
    pub async fn prepare(&self, context: &Context) -> Result<String, String> {
        let said = self.homes.said(context).await;
        match self.homes.now(context, &said).await? {
            Home::Sandbox(house) => Ok(format!("in the sandbox {}", house.name())),
            Home::Machine => {
                let program = deno::program(&context.folder).await?;
                Ok(format!("as processes of this machine ({})", program.display()))
            }
        }
    }

    /// Fetches the packages of a function, so that its first call does not wait for them.
    ///
    /// # Errors
    ///
    /// What Deno says of a function which can not be loaded.
    pub async fn fetch(&self, context: &Context, name: &str, code: &Code) -> Result<(), String> {
        let said = self.homes.said(context).await;
        let starts = Starts { context, name, code, said: &said };
        let errors = Arc::new(Mutex::new(Vec::<String>::new()));
        let kept = Arc::clone(&errors);
        let lines: Lines = Arc::new(move |error, line| {
            if error {
                kept.lock().push(line.to_owned());
            }
        });
        let late = |_| "its packages could not be fetched in time".to_owned();
        let how = match self.homes.now(context, &said).await? {
            Home::Machine => {
                let program = deno::program(&context.folder).await?;
                let (mut command, _) = starts.here(&program, "cache")?;
                // (The token of a registry of its own may be one of its secrets : `${NPM_TOKEN}` in its `.npmrc`.)
                command.envs(super::environment_for(context, name)).stdin(Stdio::null()).kill_on_drop(true);
                let output = tokio::time::timeout(START_PATIENCE, command.output()).await.map_err(late)?;
                let output = output.map_err(|error| error.to_string())?;
                errors.lock().push(String::from_utf8_lossy(&output.stderr).into_owned());
                if output.status.success() { None } else { Some(output.status.to_string()) }
            }
            Home::Sandbox(house) => {
                let (mut program, _) = starts.sent(&house, "cache").await?;
                program.variables = super::environment_for(context, name);
                let mut process = match Process::sent(&house, &program, lines).await {
                    Ok(process) => process,
                    Err(why) => return Err(why.to_string()),
                };
                let how = tokio::time::timeout(START_PATIENCE, process.ended()).await.map_err(late)?;
                if how == FINE { None } else { Some(how) }
            }
        };
        match how {
            None => Ok(()),
            Some(how) => {
                let said = plain(&errors.lock().join("\n"));
                Err(if said.is_empty() { how } else { said })
            }
        }
    }

    async fn start(&self, context: &Context, name: &str, code: &Code, said: &Said) -> Result<Running, NotUp> {
        // Twice : a sandbox may be gone (somebody removed its container) before anybody noticed.
        for last in [false, true] {
            let home = self.homes.now(context, said).await?;
            let house = match &home {
                Home::Sandbox(house) => Some(house.clone()),
                Home::Machine => None,
            };
            match started(context, name, code, said, house.as_ref()).await {
                Ok(running) => return Ok(running),
                Err(Broken::NoHouse(why)) => {
                    if let Some(house) = &house {
                        self.homes.leave(said, house).await;
                    }
                    if last {
                        return Err(NotUp::Broken(why));
                    }
                }
                Err(Broken::Function(why)) => return Err(why),
            }
        }
        Err(NotUp::Broken("its sandbox does not answer".to_owned()))
    }
}

/// How a process which did what it should ended, in the words of [`Process::ended`].
const FINE: &str = "exit status: 0";
/// How a function ends whose own code threw before it served anything (`THREW` of `boot.ts`).
const THREW: &str = "exit status: 70";

/// Why nobody answers for a function.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NotUp {
    /// It can not be read, or there is no place for it, in words.
    #[error("{0}")]
    Broken(String),
    /// Its own code threw before it served anything.
    #[error("{0}")]
    Threw(String),
}

impl From<String> for NotUp {
    fn from(why: String) -> Self {
        Self::Broken(why)
    }
}

/// Why a function did not start.
enum Broken {
    /// Its sandbox does not answer : another one may.
    NoHouse(String),
    /// The function itself, or its Deno.
    Function(NotUp),
}

impl From<String> for Broken {
    fn from(why: String) -> Self {
        Self::Function(NotUp::Broken(why))
    }
}

/// Starts a function, in a sandbox (`house`) or on this machine, and waits until it listens.
async fn started(
    context: &Context,
    name: &str,
    code: &Code,
    said: &Said,
    house: Option<&House>,
) -> Result<Running, Broken> {
    let starts = Starts { context, name, code, said };
    let mut secrets = super::environment_for(context, name);
    // As Supabase's runtime names each of its workers.
    secrets.push(("SB_EXECUTION_ID".to_owned(), uuid::Uuid::new_v4().to_string()));
    let token = uuid::Uuid::new_v4().simple().to_string();
    let mut names: Vec<&str> = secrets.iter().map(|(name, _)| name.as_str()).collect();
    if starts.may_run_programs() {
        names.extend(OF_PROGRAMS);
    }
    let idle = said.settings.idle.map_or(0, |idle| u64::try_from(idle.as_millis()).unwrap_or(u64::MAX));
    let who = json!({ "token": token, "name": name, "idle": idle, "env": names, "sandbox": house.is_some() });
    let input = format!("{who}\n").into_bytes();
    // What it says on its way : its port, after the token nobody else knows.
    let (says, mut port) = tokio::sync::mpsc::channel::<u16>(1);
    let mark = format!("{token} ");
    let errors = Arc::new(Mutex::new(Vec::<String>::new()));
    let (kept, written) = (Arc::clone(&errors), context.functions_log(name));
    let lines: Lines = Arc::new(move |error, line| {
        if error {
            let mut kept = kept.lock();
            if kept.len() < 40 {
                kept.push(line.to_owned());
            }
        } else if let Some(port) = line.strip_prefix(&mark).and_then(|port| port.parse().ok()) {
            let _ = says.try_send(port);
            return;
        }
        written(error, line);
    });
    let (mut process, version, elsewhere) = match house {
        Some(house) => {
            let (mut program, elsewhere) = starts.sent(house, "run").await?;
            let version = Version::of(context, code, &elsewhere, said);
            program.variables.extend(secrets);
            program.input = input;
            let process = match Process::sent(house, &program, lines).await {
                Ok(process) => process,
                Err(NotStarted::NoHouse(why)) => return Err(Broken::NoHouse(why)),
                Err(NotStarted::Refused(why)) => return Err(why.into()),
            };
            (process, version, elsewhere)
        }
        None => {
            let program = deno::program(&context.folder).await?;
            let (mut command, elsewhere) = starts.here(&program, "run")?;
            let version = Version::of(context, code, &elsewhere, said);
            command.envs(secrets.iter().map(|(name, value)| (name, value)));
            (Process::here(command, &input, lines).await?, version, elsewhere)
        }
    };
    match tokio::time::timeout(START_PATIENCE, port.recv()).await {
        Ok(Some(port)) => {
            tracing::debug!(function = name, port, sandbox = house.map(House::name), "functions : started");
            let at = Place::new(port, token, house.cloned());
            Ok(Running { process, at, version, elsewhere, looked: Instant::now() })
        }
        // What it wrote was read to its end.
        Ok(None) => {
            let how = tokio::time::timeout(GOODBYE, process.ended()).await.unwrap_or_default();
            process.kill().await;
            let said = plain(&errors.lock().join("\n"));
            let said = if said.is_empty() { format!("it ended before it served anything : {how}") } else { said };
            Err(Broken::Function(if how == THREW { NotUp::Threw(said) } else { NotUp::Broken(said) }))
        }
        Err(_) => {
            process.kill().await;
            Err(format!("it did not start within {} s", START_PATIENCE.as_secs()).into())
        }
    }
}

impl Context {
    /// Where the lines a function writes go : the log of the engine, and the last ones for the panel.
    fn functions_log(&self, name: &str) -> impl Fn(bool, &str) + Clone + Send + Sync + use<> {
        // Not held : what reads the lines of a function does not keep the function from ending.
        let (functions, name) = (Arc::downgrade(&self.functions), name.to_owned());
        move |error, line| {
            if error {
                tracing::warn!(target: "functions", function = name, "{line}");
            } else {
                tracing::info!(target: "functions", function = name, "{line}");
            }
            if let Some(functions) = functions.upgrade() {
                functions.keep(&name, error, &plain(line));
            }
        }
    }
}

/// What an old one was doing comes to its end ; then it ends.
async fn retire(mut old: Running) {
    old.process.tell("stop").await;
    if tokio::time::timeout(DRAIN, old.process.ended()).await.is_err() {
        old.process.kill().await;
    }
}

/// A text of Deno without its colours.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        if letter == '\u{1b}' {
            letters.by_ref().find(char::is_ascii_alphabetic);
        } else {
            out.push(letter);
        }
    }
    out.trim().to_owned()
}

/// The folders of temporary files : the one of the process, and `/tmp`, the one functions are told of.
fn temporary() -> Vec<PathBuf> {
    let mut folders = vec![std::env::temp_dir()];
    if cfg!(unix) {
        folders.push(PathBuf::from("/tmp"));
    }
    // Where they really are (`/tmp` of macOS is a link).
    folders.extend(folders.clone().iter().filter_map(|folder| std::fs::canonicalize(folder).ok()));
    folders
}

/// The names of the files which start a function, beside each other.
const BOOT_FILE: &str = "boot.ts";
const AI_FILE: &str = "ai.ts";
/// What `ai.ts` needs of Deno : a model is imported as what it holds.
const AI_OPTION: &str = "--unstable-raw-imports";

/// The file Deno runs : what Supabase's runtime has, then the function at `entry`.
fn main_text(entry: &str) -> String {
    format!("import {{ loaded }} from './{BOOT_FILE}'\nimport * as entry from {}\n\nloaded(entry)\n", json!(entry))
}

/// A function as it is started.
struct Starts<'a> {
    context: &'a Context,
    name: &'a str,
    code: &'a Code,
    said: &'a Said,
}

impl Starts<'_> {
    /// The folder of the app.
    fn app(&self) -> &Path {
        self.context.folder.parent().unwrap_or(&self.context.folder)
    }

    /// Whether the account allows its functions other programs.
    fn may_run_programs(&self) -> bool {
        !matches!(self.said.settings.permissions.get(Kind::Run), None | Some(Allowed::Nothing))
    }

    /// The settings of npm the function has. Deno is given them as the ones of the person who runs it.
    fn npmrc(&self) -> Option<PathBuf> {
        let own = self.code.entry.parent().unwrap_or(&self.code.folder);
        settings::npmrc_of(&[own, &self.code.folder])
    }

    /// What Deno is told whatever the settings of the function : where its packages are, what it may do. `needs` : what
    /// it needs for itself. `has_models` : it asks for a model of Supabase's runtime.
    fn options(&self, verb: &str, mut needs: Needs, has_models: bool) -> Vec<String> {
        let mut options: Vec<String> = [verb, "--quiet", "--node-modules-dir=none"].map(str::to_owned).to_vec();
        if has_models {
            options.push(AI_OPTION.to_owned());
        }
        // What a function was given is there for it, whatever else it may read ; its own project answers at 127.0.0.1.
        needs.env = super::environment_for(self.context, self.name).into_iter().map(|(name, _)| name).collect();
        needs.env.push("SB_EXECUTION_ID".to_owned());
        needs.env.extend(OF_NETWORK.map(str::to_owned));
        needs.net.push("127.0.0.1".to_owned());
        // The packages a function names (`jsr:`, `npm:`) are no addresses : their registry is there whatever is allowed.
        let registry = std::env::var("JSR_URL").ok().and_then(|url| url::Url::parse(&url).ok());
        needs.import.push(match registry.as_ref().and_then(url::Url::host_str) {
            Some(host) => host.to_owned(),
            None => "jsr.io:443".to_owned(),
        });
        let allowed = self.said.settings.permissions.options(&needs);
        if verb == "run" {
            options.extend(allowed);
            options.push("--unstable-no-legacy-abort".to_owned());
        } else {
            // Its packages are fetched : it does nothing yet.
            options.extend(allowed.into_iter().filter(|option| option.contains("-import")));
        }
        options
    }

    /// What Deno needs of the environment, wherever a function runs.
    fn environment(&self) -> Vec<(String, String)> {
        let mut environment: Vec<(String, String)> =
            of_network().into_iter().map(|(name, value)| (name.to_owned(), value)).collect();
        environment.extend(
            [("DENO_NO_PACKAGE_JSON", "1"), ("DENO_NO_UPDATE_CHECK", "1"), ("NO_COLOR", "1")]
                .map(|(name, value)| (name.to_owned(), value.to_owned())),
        );
        if let Some(memory) = self.said.settings.memory_mb {
            environment.retain(|(name, _)| name != "DENO_V8_FLAGS");
            environment.push(("DENO_V8_FLAGS".to_owned(), format!("{HEAP}{memory}")));
        }
        environment
    }

    /// The function as a process of this machine, and what it imports from elsewhere. The files it is started with are
    /// in `.run/functions/` of the project, its packages beside them.
    fn here(&self, program: &Path, verb: &str) -> Result<(Command, Vec<PathBuf>), String> {
        let Self { context, name, code, .. } = *self;
        let folder = context.folder.join(".run").join("functions");
        std::fs::create_dir_all(&folder).map_err(|error| format!("{} : {error}", folder.display()))?;
        let entry =
            url::Url::from_file_path(&code.entry).map_err(|()| format!("{} is no file", code.entry.display()))?;
        let main = folder.join(format!("{name}.main.ts"));
        let looked = files::looked_at(self.app(), code);
        write_changed(&folder.join(BOOT_FILE), BOOT.as_bytes())?;
        write_changed(&folder.join(AI_FILE), AI.as_bytes())?;
        write_changed(&main, main_text(entry.as_str()).as_bytes())?;
        let told = settings::told(&code.entry, code.settings.as_deref(), settings::Seen::Here)?;
        // What it may read : the folder of the functions, its static files, its packages, temporary files.
        let mut readable = vec![code.folder.clone(), folder.clone()];
        readable.extend(code.files.iter().cloned());
        readable.extend(temporary());
        let named = |paths: &[PathBuf]| paths.iter().map(|path| path.display().to_string()).collect::<Vec<_>>();
        let needs = Needs { read: named(&readable), write: named(&temporary()), ..Needs::default() };
        let mut command = Command::new(program);
        command.args(self.options(verb, needs, looked.has_models)).args(&told.options);
        if let Some(map) = &told.map {
            let file = folder.join(format!("{name}.imports.json"));
            write_changed(&file, map.as_bytes())?;
            command.arg("--import-map").arg(file);
        }
        match settings::lock_of(code.settings.as_deref()) {
            // A copy : Deno may write in it.
            Some(lock) => {
                let copy = folder.join(format!("{name}.lock"));
                std::fs::copy(&lock, &copy).map_err(|error| format!("{} : {error}", copy.display()))?;
                command.arg("--lock").arg(copy);
            }
            None => {
                command.arg("--no-lock");
            }
        }
        // Nothing of the environment of the engine but what Deno needs, and what finds a program the function may start.
        let of_programs = if self.may_run_programs() { OF_PROGRAMS.as_slice() } else { &[] };
        let of_machine = OF_MACHINE.iter().chain(&AUTHORITIES).chain(of_programs);
        command.arg(&main);
        if verb == "cache" && looked.has_models {
            command.arg(folder.join(AI_FILE));
        }
        command
            .current_dir(&folder)
            .env_clear()
            .envs(of_machine.filter_map(|name| std::env::var_os(name).map(|value| (name, value))))
            .envs(self.environment())
            .env("DENO_DIR", folder.join("deno"));
        if let Some(npmrc) = self.npmrc() {
            let home = folder.join(format!("{name}.home"));
            std::fs::create_dir_all(&home).map_err(|error| format!("{} : {error}", home.display()))?;
            write_changed(&home.join(".npmrc"), &read(&npmrc)?)?;
            command.env("HOME", &home).env("USERPROFILE", &home);
        }
        Ok((command, looked.elsewhere))
    }

    /// The function as a program of the sandbox of the functions, and what it imports from elsewhere. Its files are in
    /// `edge/<name>/` there : `app/`, the ones of the function, their places to each other as here ; `run/`, the ones it
    /// is started with.
    async fn sent(&self, house: &House, verb: &str) -> Result<(Program, Vec<PathBuf>), String> {
        let Self { context, name, code, .. } = *self;
        let shipment = files::of(self.app(), code)?;
        let own = format!("edge/{name}");
        let (app, run) = (format!("{own}/{}", settings::SENT), format!("{own}/run"));
        let there = |path: &str| format!("{{work}}/{path}");
        let folder = there(&app);
        let seen = settings::Seen::Sent { shipment: &shipment, folder: &folder };
        let told = settings::told(&code.entry, code.settings.as_deref(), seen)?;
        let entry = shipment.below(&code.entry).ok_or("its first file is not among its files")?;
        let main = main_text(&format!("../{}/{}", settings::SENT, settings::encoded(&entry)));
        let mut sent: Vec<(String, Arc<[u8]>)> = vec![
            (format!("{run}/{BOOT_FILE}"), Arc::from(BOOT.as_bytes())),
            (format!("{run}/main.ts"), Arc::from(main.as_bytes())),
        ];
        if shipment.has_models {
            sent.push((format!("{run}/{AI_FILE}"), Arc::from(AI.as_bytes())));
        }
        let mut environment = self.environment();
        // A sandbox of this machine has the Deno of this machine, and the packages it fetched ; another one the Deno of
        // its image, and a volume for the packages.
        let (program, packages, temporary) = if house.is_here() {
            let folder = context.folder.join(".run").join("functions");
            let temporary = temporary().iter().map(|path| path.display().to_string()).collect();
            let program = deno::program(&context.folder).await?.display().to_string();
            (program, folder.join("deno").display().to_string(), temporary)
        } else {
            ("deno".to_owned(), DENO_FOLDER.to_owned(), vec!["/tmp".to_owned()])
        };
        environment.push(("DENO_DIR".to_owned(), packages.clone()));
        let mut readable = vec![there(&own), packages];
        readable.extend(temporary.iter().cloned());
        let needs = Needs { read: readable, write: temporary, ..Needs::default() };
        let mut args = self.options(verb, needs, shipment.has_models);
        args.extend(told.options);
        if let Some(map) = told.map {
            sent.push((format!("{run}/imports.json"), Arc::from(map.into_bytes())));
            args.extend(["--import-map".to_owned(), there(&format!("{run}/imports.json"))]);
        }
        if let Some(npmrc) = self.npmrc() {
            sent.push((format!("{run}/home/.npmrc"), Arc::from(read(&npmrc)?)));
            environment.push(("HOME".to_owned(), there(&format!("{run}/home"))));
        }
        match settings::lock_of(code.settings.as_deref()) {
            Some(lock) => {
                sent.push((format!("{run}/deno.lock"), Arc::from(read(&lock)?)));
                args.extend(["--lock".to_owned(), there(&format!("{run}/deno.lock"))]);
            }
            None => args.push("--no-lock".to_owned()),
        }
        for variable in AUTHORITIES {
            let Some(file) = std::env::var_os(variable).map(PathBuf::from).filter(|file| file.is_file()) else {
                continue;
            };
            let path = format!("{run}/{variable}.pem");
            sent.push((path.clone(), Arc::from(read(&file)?)));
            environment.push((variable.to_owned(), there(&path)));
        }
        args.push(there(&format!("{run}/main.ts")));
        if verb == "cache" && shipment.has_models {
            args.push(there(&format!("{run}/{AI_FILE}")));
        }
        sent.extend(shipment.files.into_iter().map(|(path, holds)| (format!("{app}/{path}"), holds)));
        let program = Program {
            files: sent,
            whole: Some(own),
            variables: Vec::new(),
            folder: run,
            launch: Launch { program, args, env: environment },
            input: Vec::new(),
        };
        Ok((program, shipment.elsewhere))
    }
}

fn read(file: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(file).map_err(|error| format!("{} : {error}", file.display()))
}

fn write_changed(path: &Path, text: &[u8]) -> Result<(), String> {
    if std::fs::read(path).is_ok_and(|found| found == text) {
        return Ok(());
    }
    std::fs::write(path, text).map_err(|error| format!("{} : {error}", path.display()))
}

impl Version {
    /// `elsewhere` : what the function imports from outside of its places.
    fn of(context: &Context, code: &Code, elsewhere: &[PathBuf], said: &Said) -> Self {
        use std::hash::{Hash as _, Hasher as _};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for secret in context.secrets().iter() {
            (&secret.name, &secret.value).hash(&mut hasher);
        }
        let places = files::places(code);
        let files = places.iter().chain(&code.files).chain(&code.settings).chain(elsewhere);
        let files = files.map(|place| if place.is_dir() { newest(place, 0) } else { modified(place) }).max();
        Self { files: files.unwrap_or(0), secrets: hasher.finish(), said: said.settings.key() }
    }
}

/// When a file last changed, in milliseconds.
fn modified(path: &Path) -> u128 {
    std::fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_millis())
}

/// When a folder last changed : its newest file, or the folder itself (a file which went).
fn newest(folder: &Path, depth: usize) -> u128 {
    let Ok(entries) = std::fs::read_dir(folder) else { return 0 };
    entries
        .filter_map(Result::ok)
        .map(|entry| {
            let path = entry.path();
            if !path.is_dir() {
                modified(&path)
            } else if depth < 4 && entry.file_name() != "node_modules" {
                newest(&path, depth + 1)
            } else {
                0
            }
        })
        .chain(std::iter::once(modified(folder)))
        .max()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_deno_says_is_kept_without_its_colours() {
        assert_eq!(plain("\u{1b}[0m\u{1b}[1m\u{1b}[31merror\u{1b}[0m: Uncaught\n"), "error: Uncaught");
        assert_eq!(plain("a [b] c"), "a [b] c");
    }

    #[test]
    fn a_change_of_a_folder_is_seen() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(folder.path().join("lib/deep")).unwrap();
        std::fs::write(folder.path().join("index.ts"), "1").unwrap();
        let before = newest(folder.path(), 0);
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(folder.path().join("lib/deep/part.ts"), "2").unwrap();
        let after = newest(folder.path(), 0);
        assert!(after > before);
        std::thread::sleep(Duration::from_millis(20));
        std::fs::remove_file(folder.path().join("lib/deep/part.ts")).unwrap();
        assert!(newest(folder.path(), 0) > after, "a file which went");
        assert_eq!(newest(&folder.path().join("missing"), 0), 0);
    }
}
