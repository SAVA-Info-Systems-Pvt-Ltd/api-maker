//! The functions which run : a Deno for each, started at its first call with `boot.ts` and the function, its environment
//! the secrets of the functions alone. A function which is broken, busy or out of memory takes no other one with it.
//!
//! - A call starts the function when it does not run (a few hundredths of a second once its packages are there), and
//!   starts it again when one of its files, its settings or a secret changed : what the old one was doing comes to its
//!   end first.
//! - It ends by itself after [`IDLE`] without anything to do, and when the engine goes (its standard input ends).
//! - It may use the network, read its own files and write temporary ones. It starts no program, and does not see the
//!   rest of the machine.
//! - What it writes is in the log of the engine, and the last lines of every function are kept for the panel.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use bytes::Bytes;
use http_body_util::Full;
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use parking_lot::Mutex;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::process::{Child, ChildStdin, Command};

use super::{deno, settings};
use crate::supabase::Context;

/// What is started before a function.
const BOOT: &str = include_str!("boot.ts");
/// How long a function may take to start : the first time fetches its packages.
const START_PATIENCE: Duration = Duration::from_secs(180);
/// How long a function may have nothing to do before it ends.
const IDLE: Duration = Duration::from_secs(5 * 60);
/// How long what a function which is replaced was doing may go on.
const DRAIN: Duration = Duration::from_secs(400);
/// How long the functions are given when the engine stops.
const GOODBYE: Duration = Duration::from_secs(2);
/// How often the files of a function are looked at on a server : on a developer's machine, at every call.
const LOOKED_AT: Duration = Duration::from_secs(5);
/// The lines the panel shows, of all functions together.
const MOST_LINES: usize = 1000;
/// What Deno needs of the environment of the engine, when it is there : none of it is seen by the function but the
/// way through a proxy.
const SYSTEM_ENV: [&str; 22] = [
    "HOME",
    "USERPROFILE",
    "SystemRoot",
    "TMPDIR",
    "TEMP",
    "TMP",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
    "https_proxy",
    "http_proxy",
    "all_proxy",
    "no_proxy",
    "DENO_CERT",
    "DENO_TLS_CA_STORE",
    "DENO_AUTH_TOKENS",
    "NODE_EXTRA_CA_CERTS",
    "NPM_CONFIG_REGISTRY",
    "npm_config_registry",
    "JSR_URL",
    "DENO_V8_FLAGS",
];

/// The client the functions are asked with : their connections are kept for a while.
pub type Asker = Client<HttpConnector, Full<Bytes>>;

/// The running functions of a project.
pub struct Functions {
    slots: Mutex<HashMap<String, Arc<Slot>>>,
    lines: Mutex<VecDeque<Value>>,
    client: Asker,
}

impl Default for Functions {
    fn default() -> Self {
        let client = Client::builder(TokioExecutor::new()).pool_idle_timeout(Duration::from_secs(30)).build_http();
        Self { slots: Mutex::default(), lines: Mutex::default(), client }
    }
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
    child: Child,
    /// Its end tells the function that the engine went.
    stdin: ChildStdin,
    at: Place,
    version: Version,
    looked: Instant,
}

/// Where a function listens, and what its requests carry.
#[derive(Debug, Clone)]
pub struct Place {
    /// Its port on 127.0.0.1.
    pub port: u16,
    /// `x-am-function-token`.
    pub token: String,
}

/// What a function was started with : its newest file, its secrets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Version {
    files: u128,
    secrets: u64,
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
    /// What the functions are asked with.
    #[must_use]
    pub const fn client(&self) -> &Asker {
        &self.client
    }

    /// Where a function listens : started when it does not run, or when it changed.
    ///
    /// # Errors
    ///
    /// Why it does not start, in the words of Deno.
    pub async fn place(&self, context: &Context, name: &str, code: &Code) -> Result<Place, String> {
        let slot = Arc::clone(self.slots.lock().entry(name.to_owned()).or_default());
        let mut running = slot.running.lock().await;
        if let Some(found) = running.as_mut() {
            let alive = matches!(found.child.try_wait(), Ok(None));
            let look = context.project.is_local() || found.looked.elapsed() > LOOKED_AT;
            if alive && (!look || found.version == Version::of(context, code)) {
                if look {
                    found.looked = Instant::now();
                }
                return Ok(found.at.clone());
            }
            if let Some(old) = running.take().filter(|_| alive) {
                tokio::spawn(retire(old));
            }
        }
        match crate::boxed(self.start(context, name, code)).await {
            Ok(started) => {
                *slot.problem.lock() = None;
                let at = started.at.clone();
                *running = Some(started);
                Ok(at)
            }
            Err(why) => {
                *slot.problem.lock() = Some(why.clone());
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
            let _ = found.child.kill().await;
        }
    }

    /// Ends every function (the engine stops).
    pub async fn stop(&self) {
        let slots: Vec<Arc<Slot>> = self.slots.lock().drain().map(|(_, slot)| slot).collect();
        let mut ending = tokio::task::JoinSet::new();
        for slot in slots {
            let Some(Running { mut child, stdin, .. }) = slot.running.lock().await.take() else { continue };
            // The end of its input : it hears `beforeunload`, and ends.
            drop(stdin);
            ending.spawn(async move {
                if tokio::time::timeout(GOODBYE, child.wait()).await.is_err() {
                    let _ = child.kill().await;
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
            Ok(mut running) => running.as_mut().is_some_and(|found| matches!(found.child.try_wait(), Ok(None))),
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

    /// Fetches the packages of a function, so that its first call does not wait for them.
    ///
    /// # Errors
    ///
    /// What Deno says of a function which can not be loaded.
    pub async fn fetch(&self, context: &Context, name: &str, code: &Code) -> Result<(), String> {
        let program = deno::program(&context.folder).await?;
        let files = Files::written(context, name, code)?;
        let mut command = files.command(&program, "cache");
        command.arg(&files.main).stdin(Stdio::null()).kill_on_drop(true);
        let output = tokio::time::timeout(START_PATIENCE, command.output())
            .await
            .map_err(|_| "its packages could not be fetched in time".to_owned())?
            .map_err(|error| error.to_string())?;
        if output.status.success() { Ok(()) } else { Err(plain(&String::from_utf8_lossy(&output.stderr))) }
    }

    async fn start(&self, context: &Context, name: &str, code: &Code) -> Result<Running, String> {
        let program = deno::program(&context.folder).await?;
        let version = Version::of(context, code);
        let files = Files::written(context, name, code)?;
        let mut secrets = super::environment_for(context, name);
        // As Supabase's runtime names each of its workers.
        secrets.push(("SB_EXECUTION_ID".to_owned(), uuid::Uuid::new_v4().to_string()));
        let mut command = files.command(&program, "run");
        command
            .args(["--no-prompt", "--allow-net", "--allow-env", "--allow-sys", "--unstable-no-legacy-abort"])
            .arg(allowed("--allow-read", &files.readable(code)))
            .arg(allowed("--allow-write", &temporary()))
            .arg(&files.main)
            .envs(secrets.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = command.spawn().map_err(|error| format!("{} does not start : {error}", program.display()))?;
        let mut stdin = child.stdin.take().ok_or("it has no input")?;
        let stdout = child.stdout.take().ok_or("it has no output")?;
        let stderr = child.stderr.take().ok_or("it has no output")?;
        let token = uuid::Uuid::new_v4().simple().to_string();
        let names: Vec<&str> = secrets.iter().map(|(name, _)| name.as_str()).collect();
        let who = json!({ "token": token, "name": name, "idle": IDLE.as_millis() as u64, "env": names });
        stdin.write_all(format!("{who}\n").as_bytes()).await.map_err(|error| error.to_string())?;
        // What it says on its way : its port, after the token nobody else knows.
        let (said, mut port) = tokio::sync::mpsc::channel::<u16>(1);
        let mark = format!("{token} ");
        let written = context.functions_log(name);
        tokio::spawn(read_lines(BufReader::new(stdout).lines(), move |line| {
            match line.strip_prefix(&mark).and_then(|port| port.parse().ok()) {
                Some(port) => drop(said.try_send(port)),
                None => written(false, line),
            }
        }));
        let errors = Arc::new(Mutex::new(Vec::<String>::new()));
        let (kept, written) = (Arc::clone(&errors), context.functions_log(name));
        let reading = tokio::spawn(read_lines(BufReader::new(stderr).lines(), move |line| {
            let mut kept = kept.lock();
            if kept.len() < 40 {
                kept.push(line.to_owned());
            }
            drop(kept);
            written(true, line);
        }));
        match tokio::time::timeout(START_PATIENCE, port.recv()).await {
            Ok(Some(port)) => {
                tracing::debug!(function = name, port, "functions : started");
                Ok(Running { child, stdin, at: Place { port, token }, version, looked: Instant::now() })
            }
            Ok(None) => {
                let _ = tokio::time::timeout(GOODBYE, reading).await;
                let _ = child.kill().await;
                Err(plain(&errors.lock().join("\n")))
            }
            Err(_) => {
                let _ = child.kill().await;
                Err(format!("it did not start within {} s", START_PATIENCE.as_secs()))
            }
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

async fn read_lines<R, F>(mut lines: tokio::io::Lines<R>, each: F)
where
    R: tokio::io::AsyncBufRead + Unpin,
    F: Fn(&str),
{
    while let Ok(Some(line)) = lines.next_line().await {
        each(&line);
    }
}

/// What an old one was doing comes to its end ; then it ends.
async fn retire(mut old: Running) {
    let _ = old.stdin.write_all(b"stop\n").await;
    let _ = old.stdin.flush().await;
    if tokio::time::timeout(DRAIN, old.child.wait()).await.is_err() {
        let _ = old.child.kill().await;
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

/// A permission of Deno for some paths (`--allow-read=/a,/b`). A path with a comma in it can not be named so : it is left
/// out.
fn allowed(flag: &str, paths: &[PathBuf]) -> std::ffi::OsString {
    let mut found: Vec<String> =
        paths.iter().map(|path| path.display().to_string()).filter(|path| !path.contains(',')).collect();
    found.sort();
    found.dedup();
    format!("{flag}={}", found.join(",")).into()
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

/// The files a function is started with, in `.run/functions/` of the project.
struct Files {
    /// The folder.
    folder: PathBuf,
    /// The file Deno runs : `boot.ts`, then the function.
    main: PathBuf,
    /// What Deno is told of the settings of the function.
    told: Vec<std::ffi::OsString>,
    /// The lock file of the function, copied : Deno may write in it.
    lock: Option<PathBuf>,
}

impl Files {
    fn written(context: &Context, name: &str, code: &Code) -> Result<Self, String> {
        let folder = context.folder.join(".run").join("functions");
        std::fs::create_dir_all(&folder).map_err(|error| format!("{} : {error}", folder.display()))?;
        let entry =
            url::Url::from_file_path(&code.entry).map_err(|()| format!("{} is no file", code.entry.display()))?;
        let main = folder.join(format!("{name}.main.ts"));
        let text = format!(
            "import {{ loaded }} from './boot.ts'\nimport * as entry from {}\n\nloaded(entry)\n",
            json!(entry.as_str())
        );
        write_changed(&folder.join("boot.ts"), BOOT.as_bytes())?;
        write_changed(&main, text.as_bytes())?;
        let told = settings::told(&code.entry, code.settings.as_deref(), &folder.join(format!("{name}.imports.json")))?;
        let lock = match settings::lock_of(code.settings.as_deref()) {
            Some(lock) => {
                let copy = folder.join(format!("{name}.lock"));
                std::fs::copy(&lock, &copy).map_err(|error| format!("{} : {error}", copy.display()))?;
                Some(copy)
            }
            None => None,
        };
        Ok(Self { folder, main, told, lock })
    }

    /// Deno for a function : its settings, its packages beside the project, nothing of the environment but what Deno
    /// needs.
    fn command(&self, program: &Path, verb: &str) -> Command {
        let mut command = Command::new(program);
        command.args([verb, "--quiet", "--allow-import", "--node-modules-dir=none"]).args(&self.told);
        match &self.lock {
            Some(lock) => command.arg("--lock").arg(lock),
            None => command.arg("--no-lock"),
        };
        command
            .current_dir(&self.folder)
            .env_clear()
            .envs(SYSTEM_ENV.iter().filter_map(|name| std::env::var_os(name).map(|value| (name, value))))
            .env("DENO_DIR", self.folder.join("deno"))
            .env("DENO_NO_PACKAGE_JSON", "1")
            .env("DENO_NO_UPDATE_CHECK", "1")
            .env("NO_COLOR", "1");
        command
    }

    /// What a function may read : the folder of the functions, its static files, its packages, temporary files.
    fn readable(&self, code: &Code) -> Vec<PathBuf> {
        let mut readable = vec![code.folder.clone(), self.folder.clone()];
        readable.extend(code.files.iter().cloned());
        readable.extend(temporary());
        readable
    }
}

fn write_changed(path: &Path, text: &[u8]) -> Result<(), String> {
    if std::fs::read(path).is_ok_and(|found| found == text) {
        return Ok(());
    }
    std::fs::write(path, text).map_err(|error| format!("{} : {error}", path.display()))
}

impl Version {
    fn of(context: &Context, code: &Code) -> Self {
        use std::hash::{Hash as _, Hasher as _};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for secret in context.secrets().iter() {
            (&secret.name, &secret.value).hash(&mut hasher);
        }
        let shared = code.folder.join("_shared");
        let own = code.entry.parent().map_or(0, |folder| newest(folder, 0));
        let settings = code.settings.as_deref().map_or(0, modified);
        Self { files: own.max(newest(&shared, 0)).max(settings), secrets: hasher.finish() }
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
    fn paths_become_a_permission() {
        let paths = ["/b", "/a", "/b", "/with,comma"].map(PathBuf::from);
        assert_eq!(allowed("--allow-read", &paths), "--allow-read=/a,/b");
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
