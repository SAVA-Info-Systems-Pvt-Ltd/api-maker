//! The program `am_tools`, as the server asks it.
//!
//! What the server needs only when code is saved or a page of the admin panel asks for it is no part of the server :
//! all of swc (the compiler of TypeScript, and its parser : what code is, read when it is saved), the declarations of
//! TypeScript (the compiler of TypeScript run by QuickJS), quicktype, postman-code-generators and the encoders of
//! images (MozJPEG, libwebp, PNG). They are the program `am_tools`, next to the server (crate
//! `am-tools`). [`Tools`] starts it the first time something is asked, hands it every ask of the process (many at
//! once), and ends it when nothing was asked for a while : the memory it took goes back to the system with its
//! process. A while is short when starting it again costs nothing ([`Options::idle`] : compiling, images), longer once
//! it loaded what takes seconds to load ([`Options::idle_loaded`] : the compiler of TypeScript for declarations, the
//! libraries of JavaScript). No request of an API waits for it : what a request runs was compiled when it was saved,
//! with whether it is lean sealed into it. Only code compiled before saves sealed it is asked of the program, once
//! ([`Tools::lean`]), the first time a request runs it.
//!
//! - A program which stops while it works (a crash, a kill) takes no ask with it : each ask it had is asked again of a
//!   new program, alone, so that an ask which stops the program again fails by itself and the others are answered.
//! - A program which does not answer in time ([`Options::patience`]) is stopped.
//! - The agent of a sandbox has no program : it asks its server ([`Reach::Elsewhere`]).
//! - The tests run the program on a thread of their own process ([`Reach::Here`]), through the same frames.
//!
//! What crosses is in [`wire`].

pub mod wire;

use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt as _, AsyncRead, AsyncWrite, AsyncWriteExt as _};
use tokio::sync::{RwLock, Semaphore, mpsc, oneshot};

pub use wire::{Answer, Ask, Compiled, FromProgram, Library, PROTOCOL, Page, ToProgram};

/// The file of the program, next to the server.
pub const PROGRAM: &str = if cfg!(windows) { "am_tools.exe" } else { "am_tools" };

/// A future of the client, for the traits of who answers it.
pub type Pending<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The function which serves the frames of a program ([`Reach::Here`]) : `am_tools::serve`.
pub type Serve = fn(Box<dyn std::io::Read + Send>, Box<dyn std::io::Write + Send>);

/// Another process which answers the asks ([`Reach::Elsewhere`]) : the server of the agent of a sandbox.
pub trait Elsewhere: Send + Sync {
    /// Asks it : its answer and the body of the answer, or why there is none.
    fn ask(&self, ask: Ask, body: Vec<u8>) -> Pending<'_, Result<(Answer, Vec<u8>), String>>;
}

/// Where the asks go.
#[derive(Clone)]
pub enum Reach {
    /// The program, the first of these files which is there.
    Program(Vec<PathBuf>),
    /// The program's own frames served on a thread of this process : the tests.
    Here(Serve),
    /// Another process answers : the agent of a sandbox asks its server.
    Elsewhere(Arc<dyn Elsewhere>),
}

impl std::fmt::Debug for Reach {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Program(places) => formatter.debug_tuple("Program").field(places).finish(),
            Self::Here(_) => formatter.write_str("Here"),
            Self::Elsewhere(_) => formatter.write_str("Elsewhere"),
        }
    }
}

/// How the program is kept.
#[derive(Debug, Clone)]
pub struct Options {
    /// The program ends when nothing was asked of it for this long : a new one starts in milliseconds.
    pub idle: Duration,
    /// The program ends when nothing was asked of it for this long once it loaded what takes seconds to load (the
    /// compiler of TypeScript of the declarations, a library of JavaScript) : the next save of a utility class or the
    /// next page of snippets, a minute later, does not load it again.
    pub idle_loaded: Duration,
    /// How many asks it is given at once : the others wait for one of them to be answered.
    pub at_once: usize,
    /// How long a new program may take to say hello.
    pub hello_patience: Duration,
    /// How long an ask may take before the program is taken to be stuck, and stopped : a factor of
    /// [`patience_of`] (1.0 : as it says).
    pub patience: f64,
    /// Variables the program is given besides the ones of this process (the tests).
    pub environment: Vec<(String, String)>,
}

impl Default for Options {
    fn default() -> Self {
        let cores = std::thread::available_parallelism().map_or(4, std::num::NonZeroUsize::get);
        Self {
            idle: Duration::from_secs(30),
            idle_loaded: Duration::from_secs(300),
            at_once: (cores * 2).clamp(4, 64),
            hello_patience: Duration::from_secs(30),
            patience: 1.0,
            environment: Vec::new(),
        }
    }
}

/// How long an ask of a kind may take : compiling takes milliseconds, the declarations and the libraries load
/// first (a second for the compiler of TypeScript).
#[must_use]
pub fn patience_of(ask: &Ask) -> Duration {
    match ask {
        Ask::Compile { .. }
        | Ask::CompileToRun { .. }
        | Ask::CompileMarked { .. }
        | Ask::CompilePage { .. }
        | Ask::NonText { .. } => Duration::from_secs(120),
        Ask::Declarations { .. } | Ask::Compress { .. } => Duration::from_secs(300),
        Ask::Library { .. } => Duration::from_secs(300),
        // Reading code takes milliseconds : whatever waits for these waits for a program which answers.
        Ask::Lean { .. } | Ask::IsVariableName { .. } => Duration::from_secs(30),
        Ask::AnalyzeHook { .. } | Ask::PatchSchema { .. } => Duration::from_secs(120),
    }
}

/// The program could not answer : it is not there, it would not start, it stopped while it worked, it took too long.
/// What was asked may be right : asked again later, it may be answered.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct Unavailable(pub String);

/// The program, as the processes of API Maker ask it (see the crate).
#[derive(Clone)]
pub struct Tools {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Tools {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Tools").field("reach", &self.inner.reach).finish_non_exhaustive()
    }
}

struct Inner {
    reach: Reach,
    options: Options,
    /// The program which runs, when one does.
    running: tokio::sync::Mutex<Option<Arc<Running>>>,
    /// Asks hold it shared while the program works on them ; an ask asked again after the program stopped holds it
    /// alone.
    gate: RwLock<()>,
    permits: Semaphore,
    next: AtomicU64,
    /// How many programs were started : the tests count them.
    started: AtomicU64,
    /// The runtime the program is started on and talked to by : a thread of its own, so that the program does not
    /// end with the runtime of whoever asked first (each test has one), and its frames are read whatever the asks do.
    /// `None` when the system gave no thread for it.
    runtime: Option<tokio::runtime::Handle>,
    /// Ends that runtime, and the program with it, when the tools go.
    _ends: Option<oneshot::Sender<()>>,
}

/// A runtime on a thread of its own, which ends when what it gives back is dropped.
fn own_runtime() -> Option<(tokio::runtime::Handle, oneshot::Sender<()>)> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
    let handle = runtime.handle().clone();
    let (ends, ended) = oneshot::channel::<()>();
    std::thread::Builder::new()
        .name("am-tools-client".to_owned())
        .spawn(move || {
            runtime.block_on(async move {
                let _ = ended.await;
            });
        })
        .ok()?;
    Some((handle, ends))
}

impl Tools {
    /// The program reached so, kept so.
    #[must_use]
    pub fn new(reach: Reach, options: Options) -> Self {
        let permits = Semaphore::new(options.at_once.max(1));
        // The agent of a sandbox starts no program : it needs no runtime for one.
        let own = if matches!(reach, Reach::Elsewhere(_)) { None } else { own_runtime() };
        let (runtime, ends) = own.map_or((None, None), |(runtime, ends)| (Some(runtime), Some(ends)));
        Self {
            inner: Arc::new(Inner {
                reach,
                options,
                running: tokio::sync::Mutex::new(None),
                gate: RwLock::new(()),
                permits,
                next: AtomicU64::new(1),
                started: AtomicU64::new(0),
                runtime,
                _ends: ends,
            }),
        }
    }

    /// Where the asks go.
    #[must_use]
    pub fn reach(&self) -> &Reach {
        &self.inner.reach
    }

    /// TypeScript to JavaScript, as a save compiles it : the JavaScript, or the words the compiler refused it with.
    ///
    /// # Errors
    ///
    /// The program could not answer.
    pub async fn compile(&self, code: &str) -> Result<Result<Compiled, String>, Unavailable> {
        match self.answer(Ask::Compile { code: code.to_owned() }, Vec::new()).await? {
            (Answer::Compiled { made }, _) => Ok(made),
            (other, _) => Err(unexpected(&other)),
        }
    }

    /// TypeScript to JavaScript as a save of the code of an account compiles it : with whether it is lean sealed
    /// into it, which a request reads in the code. The words the compiler refused it with, else.
    ///
    /// # Errors
    ///
    /// The program could not answer.
    pub async fn compile_to_run(&self, code: &str) -> Result<Result<Compiled, String>, Unavailable> {
        match self.answer(Ask::CompileToRun { code: code.to_owned() }, Vec::new()).await? {
            (Answer::Compiled { made }, _) => Ok(made),
            (other, _) => Err(unexpected(&other)),
        }
    }

    /// TypeScript to JavaScript which says where it is (the marks of an error of settings).
    ///
    /// # Errors
    ///
    /// The program could not answer.
    pub async fn compile_marked(&self, code: &str) -> Result<Result<Compiled, String>, Unavailable> {
        match self.answer(Ask::CompileMarked { code: code.to_owned() }, Vec::new()).await? {
            (Answer::Compiled { made }, _) => Ok(made),
            (other, _) => Err(unexpected(&other)),
        }
    }

    /// A file of an SSR website compiled : its JavaScript, its source map and what it says of itself.
    ///
    /// # Errors
    ///
    /// The program could not answer.
    pub async fn compile_page(&self, path: &str, code: &str) -> Result<Result<Page, String>, Unavailable> {
        match self.answer(Ask::CompilePage { path: path.to_owned(), code: code.to_owned() }, Vec::new()).await? {
            (Answer::Page { made }, _) => Ok(made),
            (other, _) => Err(unexpected(&other)),
        }
    }

    /// The declarations of TypeScript of a piece of code (`.d.ts`).
    ///
    /// # Errors
    ///
    /// The program could not answer.
    pub async fn declarations(&self, code: &str) -> Result<Result<String, String>, Unavailable> {
        match self.answer(Ask::Declarations { code: code.to_owned() }, Vec::new()).await? {
            (Answer::Text { made }, _) => Ok(made),
            (other, _) => Err(unexpected(&other)),
        }
    }

    /// What `@swc/core` answers for code which is no text, `json` the JSON of what was sent as code.
    ///
    /// # Errors
    ///
    /// The program could not answer.
    pub async fn non_text(&self, json: &str) -> Result<String, Unavailable> {
        match self.answer(Ask::NonText { json: json.to_owned() }, Vec::new()).await? {
            (Answer::Text { made }, _) => Ok(made.unwrap_or_else(|error| error)),
            (other, _) => Err(unexpected(&other)),
        }
    }

    /// A function of a library of JavaScript called with its arguments (a JSON list) : its value, or what it threw.
    ///
    /// # Errors
    ///
    /// The program could not answer.
    pub async fn library(
        &self,
        library: Library,
        function: &str,
        arguments: Value,
    ) -> Result<Result<Value, String>, Unavailable> {
        let ask = Ask::Library { library, function: function.to_owned(), arguments };
        match self.answer(ask, Vec::new()).await? {
            (Answer::Value { made }, _) => Ok(made),
            (other, _) => Err(unexpected(&other)),
        }
    }

    /// An image made smaller : what was made of it, or why it was not.
    ///
    /// # Errors
    ///
    /// The program could not answer.
    pub async fn compress(
        &self,
        image: Vec<u8>,
        options: &am_images::Options,
    ) -> Result<Result<am_images::Compressed, am_images::Error>, Unavailable> {
        match self.answer(Ask::Compress { options: options.clone() }, image).await? {
            (Answer::Compressed { made }, body) => Ok(made.map(|mut made| {
                made.bytes = body;
                made
            })),
            (other, _) => Err(unexpected(&other)),
        }
    }

    /// Whether compiled code is lean : what a save seals into the code it compiles, for code which has no seal.
    ///
    /// # Errors
    ///
    /// The program could not answer.
    pub async fn lean(&self, code: &str) -> Result<am_code::lean::Verdict, Unavailable> {
        match self.answer(Ask::Lean { code: code.to_owned() }, Vec::new()).await? {
            (Answer::Lean { verdict }, _) => Ok(verdict),
            (other, _) => Err(unexpected(&other)),
        }
    }

    /// Whether a name is one JavaScript takes for a variable.
    ///
    /// # Errors
    ///
    /// The program could not answer.
    pub async fn is_variable_name(&self, name: &str) -> Result<bool, Unavailable> {
        match self.answer(Ask::IsVariableName { name: name.to_owned() }, Vec::new()).await? {
            (Answer::Yes { yes }, _) => Ok(yes),
            (other, _) => Err(unexpected(&other)),
        }
    }

    /// What a pre-hook written in TypeScript does with the request.
    ///
    /// # Errors
    ///
    /// The program could not answer.
    pub async fn analyze_hook(&self, code: &str) -> Result<am_code::hooks::Analysis, Unavailable> {
        match self.answer(Ask::AnalyzeHook { code: code.to_owned() }, Vec::new()).await? {
            (Answer::Hook { analysis }, _) => Ok(analysis),
            (other, _) => Err(unexpected(&other)),
        }
    }

    /// The code of a schema changed to follow its table : what was made, or why the code was not changed.
    ///
    /// # Errors
    ///
    /// The program could not answer.
    pub async fn patch_schema(
        &self,
        code: &str,
        columns: Vec<am_code::schema::Column>,
        differences: Vec<am_code::schema::Settle>,
        renames: Vec<(String, String)>,
    ) -> Result<Result<am_code::schema::Patched, String>, Unavailable> {
        let ask = Ask::PatchSchema { code: code.to_owned(), columns, differences, renames };
        match self.answer(ask, Vec::new()).await? {
            (Answer::Schema { made }, _) => Ok(made),
            (other, _) => Err(unexpected(&other)),
        }
    }

    /// Asks the program : its answer and the body of the answer. What every ask above is made of, and what a server
    /// answers the agent of a sandbox with ([`Reach::Elsewhere`]).
    ///
    /// # Errors
    ///
    /// The program could not answer.
    pub async fn answer(&self, ask: Ask, body: Vec<u8>) -> Result<(Answer, Vec<u8>), Unavailable> {
        if let Reach::Elsewhere(elsewhere) = &self.inner.reach {
            return elsewhere.ask(ask, body).await.map_err(Unavailable);
        }
        let _permit = self.inner.permits.acquire().await.map_err(|_| Unavailable("the tools are closed".to_owned()))?;
        let patience = patience_of(&ask).mul_f64(self.inner.options.patience.max(0.001));
        let first = {
            let _shared = self.inner.gate.read().await;
            self.once(&ask, &body, patience).await
        };
        match first {
            Ok(answered) => Ok(answered),
            Err(Failed::Stopped(why)) => {
                // The program stopped while it worked on this : asked again of a new one, alone, so that what stopped
                // it stops it again with nothing else on it.
                tracing::debug!(
                    what = ask.what(),
                    why,
                    "the program of the tools stopped : the ask is made again, alone"
                );
                let _alone = self.inner.gate.write().await;
                self.once(&ask, &body, patience).await.map_err(|failed| match failed {
                    Failed::Stopped(again) => Unavailable(format!(
                        "the program {PROGRAM} stopped while it worked on this ({why}), and again when it was asked \
                         it alone ({again})"
                    )),
                    Failed::Other(why) => Unavailable(why),
                })
            }
            Err(Failed::Other(why)) => Err(Unavailable(why)),
        }
    }

    /// One ask of the program which runs, started for it when none does. The time of the ask is kept on the runtime
    /// of the tools : the asker's may have no timers.
    async fn once(&self, ask: &Ask, body: &[u8], patience: Duration) -> Result<(Answer, Vec<u8>), Failed> {
        let running = self.taken().await?;
        let id = self.inner.next.fetch_add(1, Ordering::Relaxed);
        let (events, mut said) = mpsc::unbounded_channel();
        let (deadline, until) = tokio::sync::watch::channel(Instant::now() + patience);
        if let Some(runtime) = &self.inner.runtime {
            runtime.spawn(late_after(until, events.clone()));
        }
        running.pending.lock().insert(id, Waiting { events });
        let outcome = async {
            let frame = wire::frame(&ToProgram::Ask { id, ask: ask.clone() }, body)
                .map_err(|error| Failed::Other(format!("the ask could not be written : {error}")))?;
            running.send(frame).map_err(Failed::Stopped)?;
            let Some(event) = said.recv().await else { return Err(Failed::Stopped(running.why())) };
            match event {
                Event::Answered(answer, body) => {
                    if loads(ask) {
                        running.loaded.store(true, Ordering::Relaxed);
                    }
                    Ok((answer, body))
                }
                Event::Stopped(why) => Err(Failed::Stopped(why)),
                Event::Late => {
                    tracing::warn!(
                        what = ask.what(),
                        ?patience,
                        "the program of the tools did not answer : it is stopped"
                    );
                    running.kill();
                    Err(Failed::Other(format!(
                        "the program {PROGRAM} did not answer within {} s : it was stopped",
                        patience.as_secs()
                    )))
                }
            }
        }
        .await;
        // The timer ends with its deadline.
        drop(deadline);
        running.pending.lock().remove(&id);
        running.done();
        outcome
    }

    /// The program which runs, counted busy, started when none does (or the one which ran stopped).
    async fn taken(&self) -> Result<Arc<Running>, Failed> {
        let mut slot = self.inner.running.lock().await;
        if let Some(running) = slot.as_ref().filter(|running| !running.has_stopped()) {
            running.busy.fetch_add(1, Ordering::Relaxed);
            return Ok(Arc::clone(running));
        }
        let Some(runtime) = self.inner.runtime.clone() else {
            return Err(Failed::Other(format!("the program {PROGRAM} has no thread to be started from")));
        };
        let start = start(self.inner.reach.clone(), self.inner.options.clone(), Arc::downgrade(&self.inner));
        let running = runtime
            .spawn(start)
            .await
            .map_err(|error| Failed::Other(format!("the program {PROGRAM} could not be started : {error}")))?
            .map_err(Failed::Other)?;
        self.inner.started.fetch_add(1, Ordering::Relaxed);
        running.busy.fetch_add(1, Ordering::Relaxed);
        *slot = Some(Arc::clone(&running));
        Ok(running)
    }

    /// The process of the program which runs, when one does : the tests watch it.
    pub async fn pid(&self) -> Option<u32> {
        self.inner.running.lock().await.as_ref().filter(|running| !running.has_stopped()).map(|running| running.pid)
    }

    /// How many programs were started so far.
    #[must_use]
    pub fn started(&self) -> u64 {
        self.inner.started.load(Ordering::Relaxed)
    }

    /// Ends the program which runs, now (what it works on is asked again of a new one).
    pub async fn stop(&self) {
        if let Some(running) = self.inner.running.lock().await.take() {
            running.close();
        }
    }
}

/// Whether an ask loads what takes seconds to load, and stays loaded in the program : the compiler of TypeScript of
/// the declarations, a library of JavaScript.
fn loads(ask: &Ask) -> bool {
    matches!(ask, Ask::Declarations { .. } | Ask::Library { .. })
}

/// What the program said for an ask is not what that ask is answered with : a program of another build.
fn unexpected(answer: &Answer) -> Unavailable {
    match answer {
        Answer::Refused { why } => Unavailable(format!("the program {PROGRAM} refused the ask : {why}")),
        _ => Unavailable(format!("the program {PROGRAM} answered with something else than what was asked")),
    }
}

/// Why no program was found.
fn not_found(places: &[PathBuf]) -> String {
    let looked: Vec<String> = places.iter().map(|place| place.display().to_string()).collect();
    format!(
        "the program {PROGRAM} is not there (looked for {}) : it is delivered next to api_maker_be ; a server run from \
         its sources (`target/<profile>/api_maker_be` of its workspace) builds it next to itself when it starts, and its \
         log says how that went ; else `cargo build -p am-tools --bin am_tools` builds it, or AM_TOOLS_PROGRAM names it",
        looked.join(", ")
    )
}

/// Why one try of an ask failed.
enum Failed {
    /// The program stopped while it had the ask : it may be asked again.
    Stopped(String),
    /// Anything else : the program is not there, did not answer in time.
    Other(String),
}

type BoxedRead = Box<dyn AsyncRead + Send + Unpin>;
type BoxedWrite = Box<dyn AsyncWrite + Send + Unpin>;

/// What runs the program.
enum Process {
    Child(tokio::process::Child),
    Thread,
}

/// What the program said of an ask.
#[allow(clippy::large_enum_variant, reason = "an event is sent once and read once, never kept")]
enum Event {
    /// Its answer, and the body of the answer.
    Answered(Answer, Vec<u8>),
    /// The program stopped before it answered.
    Stopped(String),
    /// Its time is over.
    Late,
}

/// Says [`Event::Late`] once the deadline the ask keeps moving is passed : until the ask ends (it drops its deadline).
async fn late_after(mut until: tokio::sync::watch::Receiver<Instant>, events: mpsc::UnboundedSender<Event>) {
    loop {
        let deadline = *until.borrow_and_update();
        tokio::select! {
            () = tokio::time::sleep_until(tokio::time::Instant::from_std(deadline)) => {
                if Instant::now() >= *until.borrow() {
                    let _ = events.send(Event::Late);
                    return;
                }
            }
            changed = until.changed() => {
                if changed.is_err() {
                    return;
                }
            }
        }
    }
}

/// An ask the program works on : where what it says of the ask goes.
struct Waiting {
    events: mpsc::UnboundedSender<Event>,
}

/// A program which runs.
struct Running {
    pid: u32,
    /// Where the frames to it go : `None` once it is closed (its input then ends, and it ends).
    to_program: Mutex<Option<mpsc::UnboundedSender<Vec<u8>>>>,
    pending: Mutex<HashMap<u64, Waiting>>,
    /// Why it stopped, once it did.
    stopped: Mutex<Option<String>>,
    /// The asks it works on.
    busy: AtomicUsize,
    /// When it last ended an ask.
    last: Mutex<Instant>,
    /// It holds what takes seconds to load : it is kept longer ([`Options::idle_loaded`]).
    loaded: std::sync::atomic::AtomicBool,
    kill: Mutex<Option<oneshot::Sender<()>>>,
}

impl Running {
    fn send(&self, frame: Vec<u8>) -> Result<(), String> {
        match self.to_program.lock().as_ref() {
            Some(to_program) => to_program.send(frame).map_err(|_| self.why()),
            None => Err(self.why()),
        }
    }

    /// Whether it stopped, or was closed, or the task which writes to it is gone.
    fn has_stopped(&self) -> bool {
        self.stopped.lock().is_some() || self.to_program.lock().as_ref().is_none_or(mpsc::UnboundedSender::is_closed)
    }

    fn why(&self) -> String {
        self.stopped.lock().clone().unwrap_or_else(|| format!("the program {PROGRAM} stopped"))
    }

    fn done(&self) {
        *self.last.lock() = Instant::now();
        self.busy.fetch_sub(1, Ordering::Relaxed);
    }

    /// Its input closed : it ends once it read the end.
    fn close(&self) {
        self.to_program.lock().take();
    }

    fn kill(&self) {
        self.close();
        if let Some(kill) = self.kill.lock().take() {
            let _ = kill.send(());
        }
    }

    /// It stopped : every ask it had is told.
    fn stop(&self, why: &str) {
        self.stopped.lock().get_or_insert_with(|| why.to_owned());
        self.close();
        let pending: Vec<Waiting> = self.pending.lock().drain().map(|(_, waiting)| waiting).collect();
        for waiting in pending {
            let _ = waiting.events.send(Event::Stopped(why.to_owned()));
        }
    }
}

/// Starts a program, waits for its hello, and starts what talks to it : on the runtime of the tools.
async fn start(reach: Reach, options: Options, tools: std::sync::Weak<Inner>) -> Result<Arc<Running>, String> {
    let started = Instant::now();
    let (input, mut output, process): (BoxedWrite, BoxedRead, Process) = match &reach {
        Reach::Program(places) => {
            let Some(program) = places.iter().find(|place| place.is_file()) else {
                return Err(not_found(places));
            };
            executable(program);
            let mut child = tokio::process::Command::new(program)
                .envs(options.environment.iter().map(|(name, value)| (name, value)))
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .kill_on_drop(true)
                .spawn()
                .map_err(|error| format!("the program {} could not start : {error}", program.display()))?;
            let (Some(input), Some(output), Some(errors)) =
                (child.stdin.take(), child.stdout.take(), child.stderr.take())
            else {
                return Err(format!("the program {} was started without its pipes", program.display()));
            };
            tokio::spawn(log_lines(errors));
            (Box::new(input), Box::new(output), Process::Child(child))
        }
        Reach::Here(serve) => {
            // Two ends of a pipe in memory : what one writes, the other reads.
            let (ours, theirs) = tokio::io::duplex(1 << 20);
            let (their_input, their_output) = tokio::io::split(theirs);
            let serve = *serve;
            let reads = tokio_util::io::SyncIoBridge::new(their_input);
            let writes = tokio_util::io::SyncIoBridge::new(their_output);
            std::thread::Builder::new()
                .name("am-tools-here".to_owned())
                .spawn(move || serve(Box::new(reads), Box::new(writes)))
                .map_err(|error| format!("the tools could not start on a thread : {error}"))?;
            let (output, input) = tokio::io::split(ours);
            (Box::new(input), Box::new(output), Process::Thread)
        }
        Reach::Elsewhere(_) => return Err("the tools are asked of another process".to_owned()),
    };
    let hello = tokio::time::timeout(options.hello_patience, wire::read_frame_async(&mut output)).await;
    let (pid, version) = match hello {
        Ok(Ok(Some((head, _)))) => match serde_json::from_slice::<FromProgram>(&head) {
            Ok(FromProgram::Hello { protocol, version, pid }) if protocol == PROTOCOL => (pid, version),
            Ok(FromProgram::Hello { protocol, version, .. }) => {
                return Err(format!(
                    "the program {PROGRAM} {version} speaks the protocol {protocol}, this server {PROTOCOL} : they are \
                     not of the same build"
                ));
            }
            _ => return Err(format!("the program {PROGRAM} did not say hello")),
        },
        Ok(Ok(None)) => return Err(format!("the program {PROGRAM} ended before it said hello")),
        Ok(Err(error)) => return Err(format!("the program {PROGRAM} could not be read : {error}")),
        Err(_) => {
            return Err(format!(
                "the program {PROGRAM} did not say hello within {} s",
                options.hello_patience.as_secs()
            ));
        }
    };
    let (frames, to_write) = mpsc::unbounded_channel::<Vec<u8>>();
    let (kill, killed) = oneshot::channel();
    let running = Arc::new(Running {
        pid,
        to_program: Mutex::new(Some(frames)),
        pending: Mutex::new(HashMap::new()),
        stopped: Mutex::new(None),
        busy: AtomicUsize::new(0),
        last: Mutex::new(Instant::now()),
        loaded: std::sync::atomic::AtomicBool::new(false),
        kill: Mutex::new(Some(kill)),
    });
    tracing::debug!(pid, version, took = ?started.elapsed(), "the program of the tools started");
    tokio::spawn(write_frames(input, to_write));
    tokio::spawn(read_frames(output, Arc::clone(&running)));
    tokio::spawn(watch(process, killed, Arc::clone(&running)));
    tokio::spawn(end_when_idle(tools, Arc::clone(&running)));
    Ok(running)
}

/// Makes the program executable when an archive or a copy left it without the right (`chmod 755`) : it is the
/// server's own file, next to it.
fn executable(program: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if let Ok(meta) = std::fs::metadata(program)
            && meta.permissions().mode() & 0o111 == 0
        {
            let made = std::fs::set_permissions(program, std::fs::Permissions::from_mode(0o755));
            tracing::warn!(program = %program.display(), ?made, "the program of the tools was not executable");
        }
    }
    #[cfg(not(unix))]
    let _ = program;
}

/// Writes the frames to the program, until it is closed.
async fn write_frames(mut input: BoxedWrite, mut frames: mpsc::UnboundedReceiver<Vec<u8>>) {
    while let Some(frame) = frames.recv().await {
        if input.write_all(&frame).await.is_err() || input.flush().await.is_err() {
            break;
        }
    }
    let _ = input.shutdown().await;
}

/// Reads what the program says : each answer goes to its ask.
async fn read_frames(mut output: BoxedRead, running: Arc<Running>) {
    let why = loop {
        let (head, body) = match wire::read_frame_async(&mut output).await {
            Ok(Some(frame)) => frame,
            Ok(None) => break format!("the program {PROGRAM} ended"),
            Err(error) => break format!("the program {PROGRAM} could not be read : {error}"),
        };
        match serde_json::from_slice::<FromProgram>(&head) {
            Ok(FromProgram::Answer { id, answer }) => {
                if let Some(waiting) = running.pending.lock().remove(&id) {
                    let _ = waiting.events.send(Event::Answered(answer, body));
                }
            }
            Ok(FromProgram::Hello { .. }) => {}
            Err(error) => break format!("the program {PROGRAM} said what is no message : {error}"),
        }
    };
    running.stop(&why);
}

/// Waits for the process of the program to end, or kills it ; says how it ended.
async fn watch(process: Process, killed: oneshot::Receiver<()>, running: Arc<Running>) {
    let Process::Child(mut child) = process else { return };
    let status = tokio::select! {
        status = child.wait() => status,
        _ = killed => {
            let _ = child.start_kill();
            child.wait().await
        }
    };
    let why = match status {
        Ok(status) if status.success() => format!("the program {PROGRAM} ended"),
        Ok(status) => format!("the program {PROGRAM} stopped ({status})"),
        Err(error) => format!("the program {PROGRAM} could not be waited for : {error}"),
    };
    tracing::debug!(pid = running.pid, why, "the program of the tools ended");
    running.stop(&why);
}

/// Ends the program once nothing was asked of it for the idle time of its tools ([`Options::idle`], or
/// [`Options::idle_loaded`] once it loaded what takes seconds to load).
async fn end_when_idle(tools: std::sync::Weak<Inner>, running: Arc<Running>) {
    loop {
        let Some(inner) = tools.upgrade() else {
            running.close();
            return;
        };
        let shortest = inner.options.idle.min(inner.options.idle_loaded);
        drop(inner);
        tokio::time::sleep((shortest / 4).max(Duration::from_millis(50))).await;
        if running.has_stopped() {
            return;
        }
        let Some(inner) = tools.upgrade() else {
            running.close();
            return;
        };
        let idle = if running.loaded.load(Ordering::Relaxed) { inner.options.idle_loaded } else { inner.options.idle };
        let mut slot = inner.running.lock().await;
        let idle_for = running.last.lock().elapsed();
        if running.busy.load(Ordering::Relaxed) == 0 && idle_for >= idle {
            if slot.as_ref().is_some_and(|current| Arc::ptr_eq(current, &running)) {
                *slot = None;
            }
            drop(slot);
            tracing::debug!(pid = running.pid, ?idle_for, "the program of the tools is idle : it ends");
            running.close();
            // A program which does not end once its input did is stopped.
            tokio::time::sleep(Duration::from_secs(10)).await;
            if running.stopped.lock().is_none() {
                running.kill();
            }
            return;
        }
    }
}

/// Writes what the program logs (its error output, a line each : `LEVEL target: message`) into the log of this
/// process, at its level ; anything else (what a panic prints) as a warning.
async fn log_lines(errors: tokio::process::ChildStderr) {
    let mut lines = tokio::io::BufReader::new(errors).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        // The level is written in five columns (` WARN`).
        let line = line.trim_start();
        let (level, said) = line.split_once(' ').unwrap_or(("", line));
        match level {
            "ERROR" => tracing::error!(target: "am_tools", "{said}"),
            "WARN" => tracing::warn!(target: "am_tools", "{said}"),
            "INFO" => tracing::info!(target: "am_tools", "{said}"),
            "DEBUG" => tracing::debug!(target: "am_tools", "{said}"),
            "TRACE" => tracing::trace!(target: "am_tools", "{said}"),
            _ => tracing::warn!(target: "am_tools", "{line}"),
        }
    }
}

/// The places the program is looked for, the first first : the one who starts the process names, then next to the
/// program of the process. A program built in the folder of its sources (`target/<profile>/api_maker_be`, a test
/// in `target/<profile>/deps/`) also looks in the other folders cargo builds into : a server started by an editor
/// finds the program `scripts/dev/rust.sh` built.
#[must_use]
pub fn places(named: Option<PathBuf>, program: Option<&std::path::Path>) -> Vec<PathBuf> {
    let mut places: Vec<PathBuf> = named.into_iter().collect();
    let Some(mut folder) = program.and_then(std::path::Path::parent).map(std::path::Path::to_path_buf) else {
        return places;
    };
    if folder.file_name().is_some_and(|name| name == "deps") {
        folder.pop();
    }
    places.push(folder.join(PROGRAM));
    let profile = folder.file_name().map(|name| name.to_string_lossy().into_owned());
    if let (Some(profile), Some(target)) = (profile, folder.parent())
        && ["debug", "fast", "release", "profiling"].contains(&profile.as_str())
    {
        for other in ["fast", "release", "debug"].into_iter().filter(|other| *other != profile) {
            places.push(target.join(other).join(PROGRAM));
        }
    }
    places
}

#[cfg(test)]
mod tests;
