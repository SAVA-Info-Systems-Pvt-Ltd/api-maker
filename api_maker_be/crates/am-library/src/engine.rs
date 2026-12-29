//! The engine of a project folder in the app's process : started once per folder, answering the app's requests and
//! calls of `g.sys` without the network, stopped when the app closes it.

use std::cell::Cell;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use am_core::supabase::{Answer as Endpoint, Asked, g_sys, realtime};
use am_server::AppState;
use am_server::boot::Serving;
use am_server::routes::{Came, Inbound};
use am_settings::{LoadOptions, RunMode, Settings};
use bytes::Bytes;
use futures_util::FutureExt as _;
use parking_lot::Mutex;
use tokio::sync::{oneshot, watch};

use crate::pieces::{self, Source};
use crate::wire::{self, Request};

/// How long a call of `g.sys` made as the engine starts waits for the project's account and its items.
const ACCOUNT_PATIENCE: Duration = Duration::from_secs(60);

/// How long the engines still open when the process exits have to finish, all of them (Unix : see `stop_at_exit`).
#[cfg(unix)]
const EXIT_PATIENCE: Duration = Duration::from_secs(5);

thread_local! {
    /// Whether this thread is one of the engines' : it never waits for an engine to stop (the engine may need it).
    static OF_THE_ENGINE: Cell<bool> = const { Cell::new(false) };
}

/// The address the requests of the app come from : the machine itself.
pub const APP: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);

/// Where an engine writes what it says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Log {
    /// `api_maker/.run/app.log` : the output of the app stays the app's.
    File,
    /// The error output of the process.
    Stderr,
    /// Nowhere.
    Off,
}

/// How an app opens the engine of its project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// The project folder (`api_maker/`, the one which holds `config.toml`).
    pub project: PathBuf,
    /// The ports of the project are opened too : its APIs for browsers and other programs, the admin panel, the mail
    /// catcher. One process of the machine may : the others keep `false` (the default), and the engine answers its
    /// app alone, on a port of 127.0.0.1 nobody else is told of (what the Edge Functions call).
    pub listen: bool,
    /// Where the engine writes what it says.
    pub log: Log,
    /// Settings of the engine, as variables of its environment would give them (`am__…`) : the environment of the
    /// process wins over them.
    pub env: Vec<(String, String)>,
}

impl Options {
    /// Reads the options an app gives as JSON : `{"project": "/app/api_maker", "listen": false, "log": "file",
    /// "env": {"NAME": "value"}}`.
    ///
    /// # Errors
    ///
    /// When it is no such object.
    pub fn from_json(text: &[u8]) -> Result<Self, String> {
        let value: serde_json::Value =
            serde_json::from_slice(text).map_err(|error| format!("the options are no JSON : {error}"))?;
        let project = value
            .get("project")
            .and_then(serde_json::Value::as_str)
            .filter(|project| !project.is_empty())
            .ok_or("the options name no project folder (\"project\")")?;
        let listen = match value.get("listen") {
            None | Some(serde_json::Value::Null) => false,
            Some(serde_json::Value::Bool(listen)) => *listen,
            Some(other) => return Err(format!("\"listen\" is true or false, not {other}")),
        };
        let log = match value.get("log").and_then(serde_json::Value::as_str) {
            None | Some("file") => Log::File,
            Some("stderr") => Log::Stderr,
            Some("off") => Log::Off,
            Some(other) => return Err(format!("\"log\" is file, stderr or off, not {other}")),
        };
        let env = match value.get("env") {
            None | Some(serde_json::Value::Null) => Vec::new(),
            Some(serde_json::Value::Object(env)) => env
                .iter()
                .map(|(name, value)| match value {
                    serde_json::Value::String(value) => Ok((name.clone(), value.clone())),
                    other => Ok((name.clone(), other.to_string())),
                })
                .collect::<Result<Vec<_>, String>>()?,
            Some(other) => return Err(format!("\"env\" is an object of texts, not {other}")),
        };
        Ok(Self { project: PathBuf::from(project), listen, log, env })
    }
}

/// Where an engine is in its life.
#[derive(Clone)]
enum Phase {
    /// It starts : requests wait.
    Starting,
    /// It answers.
    Ready(Arc<AppState>),
    /// It could not start : why.
    Failed(Arc<str>),
    /// It stopped.
    Stopped,
}

/// The engine of a project folder, in this process.
pub struct Engine {
    id: u64,
    folder: PathBuf,
    listen: bool,
    phase: watch::Sender<Phase>,
    /// What stops the server which runs.
    stop: Mutex<Option<oneshot::Sender<()>>>,
    /// The app closed it : it does not start again.
    stopping: AtomicBool,
    /// The clients of the app which opened it and did not close it.
    users: AtomicUsize,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Engine")
            .field("id", &self.id)
            .field("folder", &self.folder)
            .field("listen", &self.listen)
            .finish_non_exhaustive()
    }
}

/// The engines of this process, by their number and by their folder.
#[derive(Default)]
struct Engines {
    by_id: HashMap<u64, Arc<Engine>>,
    by_folder: HashMap<PathBuf, u64>,
}

static ENGINES: OnceLock<Mutex<Engines>> = OnceLock::new();

fn engines() -> &'static Mutex<Engines> {
    ENGINES.get_or_init(Mutex::default)
}

/// The numbers of the engines, queues, streams and sockets of this process : never one twice.
static NEXT: AtomicU64 = AtomicU64::new(1);

/// A number nothing of this process has.
pub fn next_number() -> u64 {
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The threads of the engines of this process, and the process which made them.
static RUNTIME: OnceLock<Result<(u32, tokio::runtime::Runtime), String>> = OnceLock::new();

/// The threads of the engines : as many as the machine has processors, as the server has. Refused in a process made by
/// `fork` from one which had them : they are not in it.
///
/// # Errors
///
/// When the system gives no threads, or the process is a copy of the one which had them.
pub fn runtime() -> Result<&'static tokio::runtime::Runtime, String> {
    let made = RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(am_settings::machine_cores())
            .thread_stack_size(am_core::WORKER_STACK)
            .thread_name("am-engine")
            .on_thread_start(|| OF_THE_ENGINE.with(|of| of.set(true)))
            // A thread with nothing to do lets go of what nothing used for a while, as in the server.
            .on_thread_park(am_core::thread_parked)
            .enable_all()
            .build()
            .map(|runtime| (std::process::id(), runtime))
            .map_err(|error| format!("the threads of the engine : {error}"))
    });
    match made {
        Ok((pid, runtime)) if *pid == std::process::id() => Ok(runtime),
        Ok((pid, _)) => Err(format!(
            "this process is a copy (fork) of process {pid}, which started the engine : the engine's threads are not in \
             it. Open the engine after the fork (a server of workers : open it in each worker, not before)."
        )),
        Err(why) => Err(why.clone()),
    }
}

/// Opens the engine of a project folder : the running one when the process has it already, else one which starts now,
/// beside the app (its requests wait until it answers). Each open is closed once ([`close`]).
///
/// # Errors
///
/// When the options name no folder of a project, or the process can not run an engine.
pub fn open(options: Options) -> Result<u64, String> {
    runtime()?;
    let folder = am_core::supabase::machine::absolute(&options.project)?;
    if !folder.join("config.toml").is_file() {
        return Err(format!(
            "{} has no config.toml : no project there (`npx api-maker init` writes one)",
            folder.display()
        ));
    }
    crate::place::settle_once(&folder, options.log);
    let mut engines = engines().lock();
    if let Some(engine) = engines.by_folder.get(&folder).and_then(|id| engines.by_id.get(id)) {
        // One which could not start is started again : what kept it from starting may be fixed now.
        if !matches!(&*engine.phase.borrow(), Phase::Failed(_) | Phase::Stopped) {
            if engine.listen != options.listen {
                return Err(format!(
                    "the engine of {} runs in this process already, {} : open it the same way",
                    folder.display(),
                    if engine.listen { "with its ports open (listen)" } else { "without its ports (no listen)" }
                ));
            }
            engine.users.fetch_add(1, Ordering::SeqCst);
            return Ok(engine.id);
        }
    }
    let id = next_number();
    let (phase, _) = watch::channel(Phase::Starting);
    let engine = Arc::new(Engine {
        id,
        folder: folder.clone(),
        listen: options.listen,
        phase,
        stop: Mutex::new(None),
        stopping: AtomicBool::new(false),
        users: AtomicUsize::new(1),
    });
    if let Some(earlier) = engines.by_folder.insert(folder, id) {
        engines.by_id.remove(&earlier);
    }
    engines.by_id.insert(id, Arc::clone(&engine));
    drop(engines);
    stop_at_exit();
    start(&engine, options);
    Ok(id)
}

/// Stops the engines the app left open when the process exits (a worker of a server of PHP which ends, an app which
/// did not close its engine) : what they hold (the feed of Realtime, the locks of the schedulers, their sandboxes) is
/// let go at once, not when it expires. Not on Windows : the threads of the engine are gone before a library hears of
/// the exit. Nothing waits when the exit comes from a thread of an engine, or from a copy (fork) of the process.
fn stop_at_exit() {
    #[cfg(unix)]
    {
        static REGISTERED: std::sync::Once = std::sync::Once::new();
        extern "C" fn stop_all() {
            if OF_THE_ENGINE.with(Cell::get) {
                return;
            }
            if !matches!(RUNTIME.get(), Some(Ok((pid, _))) if *pid == std::process::id()) {
                return;
            }
            close_all(EXIT_PATIENCE);
        }
        REGISTERED.call_once(|| {
            // SAFETY: a function of this library, which is never unloaded (`place::settle_once` pins it), called by
            // `exit` with no arguments.
            unsafe {
                libc::atexit(stop_all);
            }
        });
    }
}

/// Stops every engine of this process at once, waiting at most `patience` while they finish, all of them.
pub fn close_all(patience: Duration) {
    let all: Vec<Arc<Engine>> = {
        let mut engines = engines().lock();
        engines.by_folder.clear();
        engines.by_id.drain().map(|(_, engine)| engine).collect()
    };
    if all.is_empty() {
        return;
    }
    let until = Instant::now() + patience;
    for engine in &all {
        engine.tell_to_stop();
    }
    for engine in &all {
        engine.wait_until_stopped(until.saturating_duration_since(Instant::now()));
    }
}

/// The engine of a number this process gave.
#[must_use]
pub fn find(id: u64) -> Option<Arc<Engine>> {
    engines().lock().by_id.get(&id).cloned()
}

/// Closes an open of an engine : the last close stops it, waiting at most `patience` while it finishes what its
/// requests left behind (the logs, the locks of its schedulers, its sandboxes).
pub fn close(id: u64, patience: Duration) {
    let engine = {
        let mut engines = engines().lock();
        let Some(engine) = engines.by_id.get(&id).cloned() else { return };
        if engine.users.fetch_sub(1, Ordering::SeqCst) > 1 {
            return;
        }
        engines.by_id.remove(&id);
        if engines.by_folder.get(&engine.folder) == Some(&id) {
            engines.by_folder.remove(&engine.folder);
        }
        engine
    };
    engine.stop(patience);
}

/// Starts an engine beside the app, on a thread of its own : what the folder needs on its machine first (containers of
/// Docker, a fresh database), then the server, which that thread runs as the main thread of the program runs it (its
/// requests and its work on the threads of the engines), until the app closes it.
fn start(engine: &Arc<Engine>, options: Options) {
    let started = std::thread::Builder::new().name("am-engine-main".to_owned()).spawn({
        let engine = Arc::clone(engine);
        move || {
            OF_THE_ENGINE.with(|of| of.set(true));
            let prepared = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| prepare(&options, None)))
                .unwrap_or_else(|_| Err("the start of the engine panicked : its log says where".to_owned()));
            match (prepared, runtime()) {
                _ if engine.stopping.load(Ordering::SeqCst) => engine.set(Phase::Stopped),
                (Ok(prepared), Ok(runtime)) => runtime.block_on(serve(engine, options, prepared)),
                (Err(why), _) | (_, Err(why)) => {
                    tracing::error!(project = %engine.folder.display(), "the engine could not start : {why}");
                    engine.set(Phase::Failed(Arc::from(why)));
                }
            }
        }
    });
    if let Err(error) = started {
        engine.set(Phase::Failed(Arc::from(format!("the engine could not start a thread : {error}"))));
    }
}

/// What a server of the engine is started with.
struct Prepared {
    settings: Arc<Settings>,
    /// The private port, unless the engine opens the ports of the project.
    private: Option<std::net::TcpListener>,
}

/// The settings of the engine of a folder, as `api_maker_be project dev` makes them, and the private port it listens on
/// unless it opens the ports of the project. `private` : the one a restart kept.
fn prepare(options: &Options, private: Option<std::net::TcpListener>) -> Result<Prepared, String> {
    let folder = am_core::supabase::machine::absolute(&options.project)?;
    let defaults = am_core::supabase::machine::engine_defaults(
        &folder,
        &mut |line| tracing::info!(project = %folder.display(), "{line}"),
    )?;
    let root = folder.join("data");
    std::fs::create_dir_all(&root).map_err(|error| format!("{} : {error}", root.display()))?;
    let mut process_env: am_settings::EnvMap = std::env::vars().collect();
    // What the environment sets itself wins over the defaults given, as for `project dev`.
    for (name, value) in options.env.iter().cloned().chain(defaults) {
        process_env.entry(name).or_insert(value);
    }
    let private = match (options.listen, private) {
        (true, _) => None,
        (false, Some(kept)) => Some(kept),
        (false, None) => Some(
            std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                .map_err(|error| format!("a port of 127.0.0.1 for the engine : {error}"))?,
        ),
    };
    if let Some(private) = &private {
        let port = private.local_addr().map_err(|error| error.to_string())?.port();
        // The engine is this port : its sandboxes, its folders and its name among the servers are told apart by it,
        // whatever the environment of the app says.
        process_env.insert("am__port".to_owned(), port.to_string());
    }
    let args = vec![format!("--appRoot={}", root.display())];
    let settings =
        am_server::boot::load_settings(LoadOptions { app_root: root, args, process_env, run_mode: RunMode::ApiMaker })
            .map_err(|error| error.to_string())?;
    Ok(Prepared { settings: Arc::new(settings), private })
}

/// Serves the engine until the app closes it : a restart asked of it (the deployment settings changed) starts it again
/// in the process.
async fn serve(engine: Arc<Engine>, options: Options, mut prepared: Prepared) {
    loop {
        let (stop, stopped) = oneshot::channel::<()>();
        *engine.stop.lock() = Some(stop);
        if engine.stopping.load(Ordering::SeqCst) {
            engine.set(Phase::Stopped);
            return;
        }
        let ready = Arc::clone(&engine);
        let serving = Serving {
            private: prepared.private.take(),
            in_app: true,
            started: Some(Box::new(move |state| ready.set(Phase::Ready(state)))),
        };
        let port = prepared.settings.am.port;
        let served = std::panic::AssertUnwindSafe(am_server::boot::serve_with(
            Arc::clone(&prepared.settings),
            async move {
                let _ = stopped.await;
            },
            serving,
        ))
        .catch_unwind()
        .await;
        let kept = match served {
            Ok(Ok(stopped)) if stopped.restart && !engine.stopping.load(Ordering::SeqCst) => {
                stopped.listeners.into_iter().find(|(kept, _)| *kept == port).map(|(_, listener)| listener)
            }
            Ok(Ok(_)) => {
                engine.set(Phase::Stopped);
                return;
            }
            Ok(Err(error)) => {
                tracing::error!(project = %engine.folder.display(), "the engine stopped : {error}");
                engine.set(Phase::Failed(Arc::from(error.to_string())));
                return;
            }
            Err(_) => {
                engine.set(Phase::Failed(Arc::from("the engine panicked : its log says where")));
                return;
            }
        };
        tracing::info!(project = %engine.folder.display(), "the engine starts again, in the process of the app");
        engine.set(Phase::Starting);
        let options = options.clone();
        let again = tokio::task::spawn_blocking(move || prepare(&options, kept)).await;
        prepared = match again {
            Ok(Ok(prepared)) => prepared,
            Ok(Err(why)) => {
                engine.set(Phase::Failed(Arc::from(why)));
                return;
            }
            Err(_) => {
                engine.set(Phase::Failed(Arc::from("the engine could not start again")));
                return;
            }
        };
    }
}

impl Engine {
    fn set(&self, phase: Phase) {
        self.phase.send_replace(phase);
    }

    /// The folder of the project.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Whether the engine opened the ports of the project.
    #[must_use]
    pub fn listens(&self) -> bool {
        self.listen
    }

    /// The state of the server once it answers : at once when it does, else when it started, or why it did not.
    ///
    /// # Errors
    ///
    /// Why it did not start, or that it stopped.
    pub async fn ready(&self) -> Result<Arc<AppState>, String> {
        if let Phase::Ready(state) = &*self.phase.borrow() {
            return Ok(Arc::clone(state));
        }
        let mut phase = self.phase.subscribe();
        let seen = phase
            .wait_for(|phase| !matches!(phase, Phase::Starting))
            .await
            .map(|phase| phase.clone())
            .map_err(|_| "the engine is gone".to_owned())?;
        match seen {
            Phase::Ready(state) => Ok(state),
            Phase::Failed(why) => Err(format!("the engine of {} could not start : {why}", self.folder.display())),
            Phase::Stopped | Phase::Starting => Err(format!("the engine of {} is stopped", self.folder.display())),
        }
    }

    /// Waits at most `patience` until the engine answers : `Ok(true)` once it does, `Ok(false)` while it still starts.
    ///
    /// # Errors
    ///
    /// Why it did not start.
    pub async fn wait(&self, patience: Duration) -> Result<bool, String> {
        match tokio::time::timeout(patience, self.ready()).await {
            Ok(Ok(_)) => Ok(true),
            Ok(Err(why)) => Err(why),
            Err(_) => Ok(false),
        }
    }

    /// Stops the engine, waiting at most `patience` while it finishes.
    fn stop(&self, patience: Duration) {
        self.tell_to_stop();
        self.wait_until_stopped(patience);
    }

    /// Tells the engine to stop : it stops as its requests end.
    fn tell_to_stop(&self) {
        self.stopping.store(true, Ordering::SeqCst);
        if let Some(stop) = self.stop.lock().take() {
            let _ = stop.send(());
        }
    }

    /// Waits at most `patience` until the engine stopped. A thread of the engines waits for nothing : the engine may
    /// need it to stop.
    fn wait_until_stopped(&self, patience: Duration) {
        if patience.is_zero() || OF_THE_ENGINE.with(Cell::get) {
            return;
        }
        let mut phase = self.phase.subscribe();
        let Ok(runtime) = runtime() else { return };
        let (told, gone) = std::sync::mpsc::sync_channel::<()>(1);
        runtime.spawn(async move {
            let _ = tokio::time::timeout(
                patience,
                phase.wait_for(|phase| matches!(phase, Phase::Stopped | Phase::Failed(_))),
            )
            .await;
            let _ = told.send(());
        });
        let _ = gone.recv();
    }

    /// What the engine says of itself, as `.run/engine.json` says it : the project, its keys, the address the engine
    /// answers on (`api` : the private port unless it opened the ports of the project).
    pub async fn describe(&self) -> Result<serde_json::Value, String> {
        let state = self.ready().await?;
        let context = state.core.supabase.get().ok_or("the engine runs no project")?;
        let mut described =
            am_core::supabase::cli::engine_json(&context, std::process::id(), am_version::version(), "", None);
        if let Some(described) = described.as_object_mut() {
            described.remove("token");
            described.remove("socket");
            described.insert("api".to_owned(), format!("http://127.0.0.1:{}", state.settings.am.port).into());
            described.insert("listen".to_owned(), self.listen.into());
            if !self.listen {
                described.remove("panel");
                described.remove("mail");
            }
        }
        Ok(described)
    }

    /// Answers a request of the app : the Supabase-compatible endpoints and `g.sys` over HTTP (`/am/v1/sys`) as their
    /// gateway answers them, any other path as the server's router does. The answer is written as [`wire::answer`] says.
    pub async fn fetch(&self, request: Request) -> Vec<u8> {
        let state = match self.ready().await {
            Ok(state) => state,
            Err(why) => return wire::refused(503, &why),
        };
        let answered = std::panic::AssertUnwindSafe(fetch_on(state, request)).catch_unwind().await;
        answered.unwrap_or_else(|_| wire::refused(500, "Internal server error."))
    }

    /// A call of `g.sys`, as the code of the project makes it : what [`g_sys::call_here`] answers, written as
    /// [`wire::answer`] says (a call which hands its rows over : a stream of lines).
    pub async fn sys(&self, call: &str, args: &[u8], tagged: bool) -> Vec<u8> {
        let state = match self.ready().await {
            Ok(state) => state,
            Err(why) => return wire::sys_refused(503, &why),
        };
        let Some(context) = state.core.supabase.get() else {
            return wire::sys_refused(503, "the engine runs no project");
        };
        // The project's account and its items are read beside the start of the engine : a call made as it starts
        // waits for them, as a request waits for the start. Ones which never come are answered as the endpoint does.
        if !context.has_read_its_items() {
            context.wait_for_its_items(ACCOUNT_PATIENCE).await;
        }
        let called = std::panic::AssertUnwindSafe(g_sys::call_here(&state.core, &context, call, args, tagged))
            .catch_unwind()
            .await;
        match called {
            Ok(g_sys::Here::Whole(status, body)) => wire::json_answer(status, &body),
            Ok(g_sys::Here::Lines(first, lines)) => {
                let stream = pieces::keep(Source::lines(first, lines), None);
                wire::answer(200, &[("content-type".to_owned(), "application/x-ndjson".to_owned())], Some(stream), b"")
            }
            Err(_) => wire::sys_refused(500, "the call panicked : the log of the engine says where"),
        }
    }

    /// Opens a socket of Realtime's channels (`/realtime/v1/websocket?apikey=…&vsn=…`) : `101` and the stream of its
    /// messages, or why it was refused.
    pub async fn socket(&self, request: Request) -> Vec<u8> {
        let state = match self.ready().await {
            Ok(state) => state,
            Err(why) => return wire::refused(503, &why),
        };
        let Some(context) = state.core.supabase.get() else {
            return wire::refused(404, "the engine runs no project : it has no Realtime");
        };
        let path = request.path().trim_end_matches('/');
        if path != "/realtime/v1/websocket" {
            return wire::refused(404, "a socket of the engine is the one of Realtime : /realtime/v1/websocket");
        }
        let now = chrono_now();
        match realtime::Socket::open(&context, request.query(), &request.headers, now) {
            Ok((socket, outbox)) => {
                let (commands, stream) = pieces::socket(socket, outbox);
                let id = pieces::keep(stream, Some(commands));
                wire::answer(101, &[], Some(id), b"")
            }
            Err(reply) => wire::answer(reply.status, &reply.headers, None, &reply.body),
        }
    }
}

/// The header the words beside a status come in, where they are not the usual ones ([`am_core::supabase::REASON`]).
const WORDS: &str = "x-am-status-text";

/// The time of now, in seconds : what the keys are checked against.
fn chrono_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| i64::try_from(since.as_secs()).unwrap_or(i64::MAX))
}

/// Answers a request with the server's state.
async fn fetch_on(state: Arc<AppState>, request: Request) -> Vec<u8> {
    let path = request.path().to_owned();
    if am_core::supabase::is_endpoint(&path) && state.core.supabase.get().is_some() {
        let query = request.query().to_owned();
        let asked = Asked {
            method: request.method,
            query,
            path,
            headers: request.headers,
            body: request.body,
            remote: APP.ip(),
        };
        return match am_core::supabase::handle(&state.core, asked).await {
            Some(Endpoint::Whole(mut reply)) => {
                // (A client reads headers alone : the words beside the status come as one it knows.)
                for (name, _) in reply.headers.iter_mut().filter(|(name, _)| name == am_core::supabase::REASON) {
                    WORDS.clone_into(name);
                }
                wire::answer(reply.status, &reply.headers, None, &reply.body)
            }
            Some(Endpoint::Streamed { status, headers, body }) => {
                let stream = pieces::keep(Source::endpoint(body), None);
                wire::answer(status, &headers, Some(stream), b"")
            }
            None => wire::refused(404, "Not found."),
        };
    }
    routed(state, request).await
}

/// A request of another path : what the server's router answers it, as on the port.
async fn routed(state: Arc<AppState>, request: Request) -> Vec<u8> {
    let Ok(method) = http::Method::from_bytes(request.method.as_bytes()) else {
        return wire::refused(400, "no method of HTTP");
    };
    let Ok(uri) = request.target.parse::<http::Uri>() else {
        return wire::refused(400, "the target of the request is no URI");
    };
    if let Some(refused) = am_server::routes::unknown_method(&method).or_else(|| am_server::routes::bad_url(&uri)) {
        return answer_of(refused).await;
    }
    let mut built = http::Request::new(Inbound::Read(request.body));
    *built.method_mut() = method;
    *built.uri_mut() = uri;
    for (name, value) in &request.headers {
        if let (Ok(name), Ok(value)) =
            (http::HeaderName::from_bytes(name.as_bytes()), http::HeaderValue::from_str(value))
        {
            built.headers_mut().append(name, value);
        }
    }
    let mut response = am_server::routes::route(state, built, APP, Came::default()).await;
    if response.extensions().get::<am_server::routes::WebsiteAnswer>().is_none() {
        am_server::cors::apply(response.headers_mut());
    }
    answer_of(response).await
}

/// The answer of a response of the router : whole, or the stream of its body.
async fn answer_of(response: http::Response<am_server::body::Body>) -> Vec<u8> {
    let (parts, body) = response.into_parts();
    let headers: Vec<(String, String)> = parts
        .headers
        .iter()
        .filter_map(|(name, value)| value.to_str().ok().map(|value| (name.as_str().to_owned(), value.to_owned())))
        .collect();
    let status = parts.status.as_u16();
    match body {
        am_server::body::Body::Empty => wire::answer(status, &headers, None, b""),
        am_server::body::Body::Full(bytes) => {
            wire::answer(status, &headers, None, bytes.as_deref().unwrap_or_default())
        }
        streamed => {
            let stream = pieces::keep(Source::routed(streamed), None);
            wire::answer(status, &headers, Some(stream), b"")
        }
    }
}

/// A request of the app, its body taken as it is.
pub fn request_of(head: &[u8], body: &[u8]) -> Result<Request, String> {
    wire::read_request(head, Bytes::copy_from_slice(body))
}
