//! The agent of a sandbox, as the runner embeds it.
//!
//! The code of an account runs in a runner : a process of Node.js, Bun or Deno. An **agent** is the core of API Maker
//! ([`am_core`]) loaded into that very process, through a native package :
//!
//! | Runtime | Package | Crate |
//! |---|---|---|
//! | Node.js, Bun, Deno | Node-API (NAPI-RS) | `am-napi` |
//!
//! This crate is in one library, `am-ffi` : its functions of C (crate `am-agent-c`) hand the functions of this one to
//! the addon of Node-API, a thin door to it (crate `am-door`). What
//! an agent does is here.
//!
//! # The life of an agent
//!
//! 1. A runner which has the library hands the pipe to its backend over when it starts ([`Agent::attach`]), before
//!    the first frame arrives : from then on Rust reads and writes it, on threads of its own, and the runtime of
//!    the language never does. Until the backend starts the core, the agent only passes the frames on : the runner
//!    works as one without an agent, and says in its `hello` that it has one ([`build`]).
//! 2. The backend starts the core with one frame (`{t:'agent', brief, sandbox}`) : the agent reaches API Maker's data
//!    through its backend, and Redis from inside the sandbox ([`am_core::agent::start`]), and answers
//!    `{t:'agent', ok:true}`. The pipe is read all the while : what the core asks of its backend as it starts is
//!    answered, and the other frames wait for it ([`Agent::heard`]).
//! 3. From then on the code of a run the backend sends (`{t:'run', …}`) is handed to the runner as before, and what
//!    it asks of `g.sys` is a call of a function of this agent ([`Agent::call`]) : the core
//!    answers it here, from the databases it reads itself, and no frame goes to the backend for it. Code such a call
//!    has to run (the hooks of the table it reads) runs in the runner of this process ([`Runner::from_agent`], no
//!    frame and no pipe between them).
//!
//! A runner on the machine of the backend (code marked `runOnNativeProcess`) has an agent the same way, built for that
//! machine : the backend hands it the library and tells its core that it is one (`native` of `sandbox`). It runs the
//! code of every account, and answers the calls of each run with `g.sys` of that run, whoever its account is. What its
//! code prints goes to the backend as it always did, for its log : such a runner has no console of an account
//! ([`am_core::agent::Agent::console`]).
//!
//! # How a language gets its messages
//!
//! A [`Runner`] is handed every message for the code : a frame of the backend the runner is to read itself (a run
//! the backend started, a question), a message of the core in the process, the answer of a call. The addon of Node.js
//! and Bun implements it with functions of JavaScript, which can be called from any thread.

#[cfg(unix)]
mod wire;
#[cfg(windows)]
#[path = "wire_windows.rs"]
mod wire;

use std::collections::HashMap;
#[cfg(unix)]
use std::os::fd::RawFd;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use am_core::app::App;
use am_core::sys::Sys;
use am_sandbox::{
    Called, Calls, Hello, Link, Reader, There, Writer, framed, head, kind_and_id, read_bytes, write_called,
};
use am_value::json::write_string;
use bson::{Bson, Document};
use futures_util::FutureExt as _;
use futures_util::future::BoxFuture;
use parking_lot::Mutex;
use tokio::io::AsyncWriteExt as _;
use tokio::sync::{mpsc, oneshot};

/// What a message for a runner is : the number the functions of C give it with (`include/am_agent.h` of `am-ffi`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum Kind {
    /// No message : the backend is gone, nothing arrives any more.
    Gone = 0,
    /// A frame of the backend the runner is to read itself.
    Backend = 1,
    /// A message of the agent in the process of the runner.
    Agent = 2,
    /// The answer of a call of `g.sys`, under the number the call was made with.
    Answer = 3,
}

/// The number a runner of Windows names an end of its pipe by, as a runner of Unix names it by its descriptor : `0`,
/// `1` and `2` are the standard handles of the process, any other number the value of a handle of it.
#[cfg(windows)]
pub type RawFd = i32;

/// The line of the frames which wait to be written.
type Outbox = mpsc::UnboundedSender<Vec<u8>>;

/// Frames which wait to be written to the backend go out together, up to about this many bytes a write.
const WRITE_TOGETHER: usize = 256 * 1024;
/// The first id of what the core asks of the backend : the calls the code of the runner makes itself count from 1,
/// on the same pipe.
const FIRST_ASK: u64 = 1 << 40;
/// The most threads the core of an agent works with : the code runs on the threads of its language beside them.
/// Measured with the benchmark of a custom API which reads ten rows (ten connections, a sandbox of Docker) : two,
/// three, four, six and eight threads answer the same number of requests, within what two runs differ by.
const MOST_THREADS: usize = 4;
/// How long an agent whose backend is gone takes to finish what its requests left behind.
const LAST_WORDS: Duration = Duration::from_secs(2);
/// How long a run is known which left a transaction open : the core ended that long before.
const OPEN_FOR: Duration = Duration::from_secs(600);

/// What a runner says of itself when it hands its pipe over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// What runs the runner and its version (`node v24.9.0`, `bun 1.3.0`).
    pub runtime: String,
    /// The runner keeps the code it is sent under the number it comes with : a piece of code goes once.
    pub refs: bool,
}

/// The code of a runner, as its agent reaches it : each function is called from a thread of the agent, and gives
/// the message to the language without waiting for what the language does with it.
pub trait Runner: Send + Sync + 'static {
    /// A frame of the backend the runner is to read itself : a run the backend started, a question, the answer of
    /// a call the runner sent to the backend.
    #[expect(
        clippy::wrong_self_convention,
        reason = "the name says where the frame comes from : nothing is made from it"
    )]
    fn from_backend(&self, frame: Vec<u8>);

    /// A message of the core in this process : the code of a request it answers, a question. What the runner
    /// answers goes back with [`Agent::say`].
    #[expect(
        clippy::wrong_self_convention,
        reason = "the name says where the message comes from : nothing is made from it"
    )]
    fn from_agent(&self, message: Vec<u8>);

    /// The answer of a call of `g.sys` ([`Agent::call`]), under the number the call was made with, as a frame of
    /// the backend carries it : `{"t":"result","ok":true,"value":…,"logs":[…]}`.
    fn answered(&self, id: u64, answer: Vec<u8>);

    /// The backend is gone : nothing arrives any more, and nothing which is said is heard.
    fn gone(&self);
}

/// The name of the sources this library was built from : a backend starts only an agent built from its own. Read
/// from the text the file of the library carries, which a backend finds there without loading it.
#[must_use]
pub fn build() -> &'static str {
    am_build::of_program(am_build::MARKED.as_bytes()).unwrap_or(am_build::BUILD)
}

/// The threads of the agents of this process : as many as the sandbox has processors, up to the most, or as many as
/// who starts the server says (`AM_AGENT_THREADS`).
///
/// # Errors
///
/// When the system gives no threads.
pub fn new_runtime() -> std::io::Result<tokio::runtime::Runtime> {
    let asked = std::env::var("AM_AGENT_THREADS")
        .ok()
        .and_then(|threads| threads.parse::<usize>().ok())
        .filter(|threads| (1..=64).contains(threads));
    let threads = asked.unwrap_or_else(|| {
        std::thread::available_parallelism().map_or(2, std::num::NonZero::get).clamp(2, MOST_THREADS)
    });
    // A call the agent answers runs the handler of an API : its threads have the stack the workers of a server have.
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(threads)
        .thread_stack_size(am_core::WORKER_STACK)
        .thread_name("am-agent")
        // A thread with nothing to do gives back what its allocator holds free, after a quiet minute (`am_core::quiet`).
        .on_thread_park(am_core::thread_parked)
        .enable_all()
        .build()
}

/// The threads of the agent of this process, made the first time they are asked for.
///
/// # Errors
///
/// When the system gives no threads : said every time it is asked.
pub fn runtime() -> Result<&'static tokio::runtime::Runtime, String> {
    static RUNTIME: OnceLock<Result<tokio::runtime::Runtime, String>> = OnceLock::new();
    RUNTIME
        .get_or_init(|| new_runtime().map_err(|error| format!("the threads of the agent : {error}")))
        .as_ref()
        .map_err(Clone::clone)
}

/// What the agent says of itself : the log of its sandbox.
fn log() {
    use tracing_subscriber::EnvFilter;
    // As the server's (`init_logging` of api-maker-be) : what says nothing new is left out.
    let filter = EnvFilter::try_from_env("AM_LOG").unwrap_or_else(|_| EnvFilter::new("info,swc=warn"));
    // A line which can not be written is lost, and that is all : the error output of a runner of the machine of the
    // server is a pipe of that server, which is gone when the server is. Told of it, the log wrote the error with
    // `eprintln!` to that same error output, which panics : the task which logged ended there.
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(std::io::stderr)
        .with_target(false)
        .log_internal_errors(false)
        .try_init();
}

/// The core of API Maker, once the backend started it.
struct Core {
    app: Arc<App>,
    /// The code of the runner, as the core reaches it.
    link: Arc<Link>,
    there: Arc<dyn There>,
    /// The runs the backend started in this runner itself, whose calls the core may answer, by run.
    runs: Mutex<HashMap<u64, Arc<Noted>>>,
    /// The ones which ended and left a transaction open, each with the moment it ended : the backend says when their requests
    /// are over.
    open: Mutex<HashMap<u64, (Instant, Arc<Sys>)>>,
}

/// A run the backend started in this runner, whose calls the core may answer : the frame it came in, and what
/// answers its calls, made of that frame the first time the code of the run asks for something. Most code asks
/// nothing : its frame is never read here.
struct Noted {
    frame: Vec<u8>,
    calls: OnceLock<Option<Arc<Sys>>>,
}

/// The agent of a runner : it owns the pipe to the backend, and is the core of API Maker once the backend started it.
pub struct Agent {
    options: Options,
    runner: Arc<dyn Runner>,
    /// The frames for the backend.
    out: Outbox,
    core: OnceLock<Core>,
    /// What the core asks of the backend, answered under its number : from the start of the core on, which reads
    /// API Maker's data through its backend before it is there.
    backend: Arc<Backend>,
    /// The frames of the backend which came while the core started, in their order : handed on once it started, or
    /// did not. `None` while no core starts.
    held: tokio::sync::Mutex<Option<Vec<Vec<u8>>>>,
    /// Where the calls of the code are answered.
    threads: tokio::runtime::Handle,
}

impl std::fmt::Debug for Agent {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Agent")
            .field("options", &self.options)
            .field("started", &self.is_started())
            .finish_non_exhaustive()
    }
}

impl Agent {
    /// Hands the pipe of a runner over to an agent : `input` and `output` are the descriptors the runner would
    /// read its frames from and write them to. From now on the agent reads and writes them on `threads`, and
    /// `runner` is handed what is for the code. The runtime of the language reads and writes them no more.
    ///
    /// On Windows they are numbers of handles (`RawFd` of this crate) : `0` and `1` for the standard input and output
    /// of the runner.
    ///
    /// # Errors
    ///
    /// When the descriptors are neither a socket nor pipes : nothing was taken, the runner reads them itself.
    pub fn attach(
        threads: &tokio::runtime::Handle,
        input: RawFd,
        output: RawFd,
        options: Options,
        runner: Arc<dyn Runner>,
    ) -> std::io::Result<Arc<Self>> {
        let _inside = threads.enter();
        let (reader, writer) = wire::take_over(input, output)?;
        Ok(Self::over(threads, reader, writer, options, runner))
    }

    /// The agent of a runner over a pipe which is open already.
    #[must_use]
    pub fn over(
        threads: &tokio::runtime::Handle,
        reader: Reader,
        writer: Writer,
        options: Options,
        runner: Arc<dyn Runner>,
    ) -> Arc<Self> {
        let (out, waiting) = mpsc::unbounded_channel();
        let backend = Arc::new(Backend::default());
        backend.reaches(out.clone());
        let agent = Arc::new(Self {
            options,
            runner,
            out,
            core: OnceLock::new(),
            backend,
            held: tokio::sync::Mutex::new(None),
            threads: threads.clone(),
        });
        threads.spawn(write_out(writer, waiting, Arc::clone(&agent.runner)));
        threads.spawn(read(reader, Arc::clone(&agent)));
        agent
    }

    /// Whether the backend started the core : the agent answers the calls of the code.
    #[must_use]
    pub fn is_started(&self) -> bool {
        self.core.get().is_some()
    }

    /// A frame of the backend arrived. The answer of what the core asked goes to it at once, also while the core
    /// starts : it reads API Maker's data then, which its backend answers. The frame which starts the core starts it
    /// beside the reading of the pipe ([`Agent::start_beside`]), and the frames which come meanwhile wait for it, in
    /// their order : the backend starts the core of a runner which has one before it hands it anything else.
    async fn heard(self: &Arc<Self>, frame: Vec<u8>) {
        if let Some(("result", id)) = head(&frame)
            && id >= FIRST_ASK
        {
            self.backend.answered(id, frame);
            return;
        }
        let mut held = self.held.lock().await;
        if let Some(held) = held.as_mut() {
            held.push(frame);
            return;
        }
        if self.core.get().is_none() && frame.starts_with(br#"{"t":"agent""#) {
            *held = Some(Vec::new());
            tokio::spawn(Arc::clone(self).start_beside(frame));
            return;
        }
        drop(held);
        self.arrived(frame);
    }

    /// Starts the core, then hands on the frames which came meanwhile ([`Agent::heard`]), in their order. One of them
    /// which starts the core again (after a start which failed) starts it the same way, and the frames behind it wait
    /// again.
    async fn start_beside(self: Arc<Self>, mut frame: Vec<u8>) {
        loop {
            // A core which fails as it starts (a panic) did not start : the runner works without it, and the frames
            // which waited are handed on all the same.
            if std::panic::AssertUnwindSafe(self.start(frame)).catch_unwind().await.is_err() {
                let said = br#"{"t":"agent","ok":false,"message":"the core of the agent failed as it started"}"#;
                let _ = self.out.send(framed(said));
            }
            let mut held = self.held.lock().await;
            let mut came = held.take().unwrap_or_default().into_iter();
            let mut again = None;
            for next in came.by_ref() {
                if self.core.get().is_none() && next.starts_with(br#"{"t":"agent""#) {
                    again = Some(next);
                    break;
                }
                self.arrived(next);
            }
            let Some(next) = again else { return };
            *held = Some(came.collect());
            frame = next;
        }
    }

    /// A frame of the backend for the runner, or for the core once it started ([`Agent::heard`] starts it).
    fn arrived(self: &Arc<Self>, frame: Vec<u8>) {
        let Some(core) = self.core.get() else {
            self.runner.from_backend(frame);
            return;
        };
        match head(&frame) {
            Some(("settle", id)) => {
                let agent = Arc::clone(self);
                tokio::spawn(async move {
                    if let Some(core) = agent.core.get() {
                        am_core::agent::settle(&core.app).await;
                    }
                    let _ = agent.out.send(framed(format!(r#"{{"t":"settled","id":{id}}}"#).as_bytes()));
                });
            }
            // The request is over whose code left a transaction open here.
            Some(("over", id)) => {
                let over = core.open.lock().remove(&id);
                if let Some((_, calls)) = over {
                    calls.request_is_over();
                }
            }
            // A run the backend starts itself : the core answers the calls of its code when the backend says it may.
            Some(("run", id)) => {
                core.note_run(id, &frame);
                self.runner.from_backend(frame);
            }
            Some(_) => self.runner.from_backend(frame),
            None if frame.starts_with(br#"{"t":"changed""#) => core.changed(&frame),
            None => self.runner.from_backend(frame),
        }
    }

    /// Starts the core with the frame of the backend, and says whether it started : a core which does not start
    /// leaves the runner as it was.
    async fn start(self: &Arc<Self>, frame: Vec<u8>) {
        let said = match self.start_core(frame).await {
            Ok(()) => br#"{"t":"agent","ok":true}"#.to_vec(),
            Err(why) => {
                let mut said = br#"{"t":"agent","ok":false,"message":"#.to_vec();
                write_string(&mut said, &why);
                said.push(b'}');
                said
            }
        };
        let _ = self.out.send(framed(&said));
    }

    async fn start_core(self: &Arc<Self>, frame: Vec<u8>) -> Result<(), String> {
        let frame = String::from_utf8(frame).map_err(|_| "the brief of the agent is no text".to_owned())?;
        log();
        let backend = Arc::clone(&self.backend) as Arc<dyn am_core::agent::Backend>;
        let app = am_core::agent::start(&frame, backend).await?;
        let agent = app.agent.clone().ok_or("the core did not start as an agent")?;
        // The code of this runner, reached in the process : what the core says is handed to the language as the
        // message it is, and what the language says ([`Agent::say`]) is heard by the core at once. What the code
        // prints reaches the console of its account from the runner itself ([`Agent::print`]).
        let runner = Arc::clone(&self.runner);
        let deliver = move |message: Vec<u8>| runner.from_agent(message);
        // (A run of the core reaches its runner as one text : a run in parts is for a runner which reads its own input.)
        let hello = Hello {
            runtime: self.options.runtime.clone(),
            refs: self.options.refs,
            agent: None,
            parts: false,
            pid: None,
        };
        let link = Arc::new(Link::here(Arc::new(deliver), &agent.runtime, hello, None));
        let core =
            Core { app, there: link.there(), link: Arc::clone(&link), runs: Mutex::default(), open: Mutex::default() };
        if self.core.set(core).is_err() {
            return Err("the agent of this runner started already".to_owned());
        }
        // The core runs code from here on : what its runner says is heard.
        agent.runs_in(link);
        Ok(())
    }

    /// What answers the calls of a run : one the core started itself (`local`), or one of the backend.
    fn calls_of(core: &Core, local: bool, run: u64) -> Option<Arc<dyn Calls>> {
        if local {
            return core.link.calls_of(run);
        }
        let noted = core.runs.lock().get(&run).cloned()?;
        let calls = noted.calls.get_or_init(|| core.calls_of_frame(&noted.frame)).clone()?;
        Some(calls)
    }

    /// What the code asked of `g.sys`, answered by the core in this process, as a frame of the backend carries the
    /// answer of a call : `{"t":"result","ok":true,"value":…,"logs":[…]}`.
    async fn answer(&self, calls: Option<Arc<dyn Calls>>, api: &str, args: &str) -> Vec<u8> {
        let called = match (calls, self.core.get()) {
            (Some(calls), Some(core)) => {
                // The values of the arguments, and the text they came as : a call the core hands its server goes there
                // as that text, and no copy of the values is kept for it.
                let (read, written) = match am_value::json::parse(args).map(am_sandbox::value::read) {
                    Ok(Bson::Array(read)) => (read, Some(args)),
                    _ => (Vec::new(), None),
                };
                am_sandbox::call_written(calls.as_ref(), api, read, written, Arc::clone(&core.there)).await
            }
            (_, None) => refused("The agent of this runner did not start."),
            (None, _) => refused("The request this call belongs to is over."),
        };
        let mut answer = Vec::with_capacity(called.written.as_ref().map_or(256, |written| written.json.len() + 128));
        answer.extend_from_slice(br#"{"t":"result""#);
        write_called(&mut answer, &called);
        answer.push(b'}');
        answer
    }

    /// A call of `g.sys` which is answered later : `api` is the call (`db.getAll`), `args` what it was called with
    /// (JSON, as a frame carries it), `run` the run of the code, started by the core itself (`local`) or by the
    /// backend, `id` the number the runner made the call under. The answer is handed to the runner with that number
    /// ([`Runner::answered`]). `false` when the core did not start : nothing answers.
    ///
    /// For a language which goes on while a call waits : an event loop, tasks, fibers.
    pub fn call(self: &Arc<Self>, local: bool, run: u64, api: String, args: String, id: u64) -> bool {
        let Some(core) = self.core.get() else { return false };
        let calls = Self::calls_of(core, local, run);
        let agent = Arc::clone(self);
        self.threads.spawn(async move {
            let answer = agent.answer(calls, &api, &args).await;
            agent.runner.answered(id, answer);
        });
        true
    }

    /// A message the code of the runner says : to the core in this process (`local`), or to the backend.
    pub fn say(self: &Arc<Self>, local: bool, frame: Vec<u8>) {
        let Some(core) = self.core.get() else {
            // Without a core there is only the backend.
            if !local {
                let _ = self.out.send(framed(&frame));
            }
            return;
        };
        if local {
            core.link.hear(frame);
            return;
        }
        // A run the backend started is over : what answered its calls goes, and what its code printed is in the
        // console of its account before the backend answers its request (a runner of the machine of the backend has
        // no such console). Only while such runs go on is a frame looked at ; whatever the order its runner wrote its
        // members in, it is found.
        let ended = if core.runs.lock().is_empty() { None } else { run_ended(&frame) };
        let ended = ended.and_then(|run| Some((run, core.runs.lock().remove(&run)?)));
        // The tables its calls read for an answer which is to be kept : said before the run is over.
        if let Some((run, noted)) = &ended
            && let Some(read) = noted.calls.get().and_then(|calls| calls.as_ref()?.noted())
        {
            let mut said = format!(r#"{{"t":"noted","id":{run},"madeOf":"#).into_bytes();
            am_value::json::write_bson(&mut said, &read);
            said.push(b'}');
            let _ = self.out.send(framed(&said));
        }
        // A transaction the code left open waits for the rest of its request.
        if let Some((run, noted)) = &ended
            && let Some(Some(calls)) = noted.calls.get()
            && calls.leaves_open()
        {
            let mut open = core.open.lock();
            // (The backend does not hear it of a run another server handed to it.)
            open.retain(|_, (since, _)| since.elapsed() < OPEN_FOR);
            open.insert(*run, (Instant::now(), Arc::clone(calls)));
            drop(open);
            let _ = self.out.send(framed(format!(r#"{{"t":"open","id":{run}}}"#).as_bytes()));
        }
        if ended.is_some()
            && let Some(account) = core.app.agent.as_ref().and_then(|agent| agent.console()).map(str::to_owned)
            && core.app.console.has_waiting(&account)
        {
            let agent = Arc::clone(self);
            self.threads.spawn(async move {
                if let Some(core) = agent.core.get() {
                    core.app.console.flush(&core.app, &account).await;
                }
                let _ = agent.out.send(framed(&frame));
            });
            return;
        }
        let _ = self.out.send(framed(&frame));
    }

    /// What the code printed : it goes to the console of the account of the sandbox. Before the core started the
    /// backend takes it, as it does for a runner without an agent ; and so does it always for a runner of the machine
    /// of the backend, which writes it to its log as it did before that runner had an agent
    /// ([`am_core::agent::Agent::console`]).
    pub fn print(&self, text: &str) {
        if text.is_empty() {
            return;
        }
        match self.core.get().and_then(|core| Some((core, core.app.agent.as_ref()?.console()?))) {
            Some((core, account)) => am_sandbox::Output::printed(&*core.app.console, account, text),
            None => {
                let mut frame = br#"{"t":"out","text":"#.to_vec();
                write_string(&mut frame, text);
                frame.push(b'}');
                let _ = self.out.send(framed(&frame));
            }
        }
    }
}

impl Core {
    /// API Maker's own data changed : it is read again from now on. Done in the line of the frames, so the next
    /// request which arrives meets what is there now.
    fn changed(&self, frame: &[u8]) {
        let collection = match std::str::from_utf8(frame).ok().map(am_value::json::parse) {
            Some(Ok(Bson::Document(message))) => message.get_str("collection").ok().map(str::to_owned),
            _ => None,
        };
        match collection {
            Some(collection) => self.app.meta.cache().invalidate(&collection),
            None => self.app.meta.cache().invalidate_all(),
        }
    }

    /// Notes a run the backend started, when the backend says the agent may answer its calls (`category` of the
    /// frame). What answers them is made when the code asks for the first time ([`Core::calls_of_frame`]).
    fn note_run(&self, id: u64, frame: &[u8]) {
        // The category stands near the start of the frame, before the code : most frames are not read whole.
        let start = &frame[..frame.len().min(512)];
        if !start.windows(11).any(|window| window == br#""category":"#) {
            return;
        }
        self.runs.lock().insert(id, Arc::new(Noted { frame: frame.to_vec(), calls: OnceLock::new() }));
    }

    /// What answers the calls of a run the backend started, made of the frame of the run : `g.sys` of the request
    /// the code runs on, as the backend itself makes it. `None` for a frame which names no category after all.
    fn calls_of_frame(&self, frame: &[u8]) -> Option<Arc<Sys>> {
        let Some(Ok(Bson::Document(mut message))) = std::str::from_utf8(frame).ok().map(am_value::json::parse) else {
            return None;
        };
        let category = message.get_str("category").map(str::to_owned).ok()?;
        let admin_path = message.get_str("adminPath").unwrap_or_default().to_owned();
        let plain = message.get_bool("plain").unwrap_or(false);
        let req = match message.remove("req").map(|req| if plain { req } else { am_sandbox::value::read(req) }) {
            Some(Bson::Document(req)) => req,
            _ => Document::new(),
        };
        // Nobody keeps what the code of the run logs when the backend says so : the calls carry no logs then.
        let quiet = message.get_bool("quiet").unwrap_or(false);
        let for_answers = message.get_str("forAnswers").ok().map(Arc::from);
        let made_of = am_core::cache::MadeOf::for_another(message.get("madeOf"));
        let sys = Sys::new(Arc::clone(&self.app), &category, &admin_path, &req)
            .quiet(quiet)
            .for_answers(for_answers)
            .made_of(made_of);
        Some(Arc::new(sys))
    }
}

/// The run a frame of the runner ends (`done`), whatever the order its runner wrote the members of the frame in : the
/// runner of JavaScript starts a frame with its kind and its id.
fn run_ended(frame: &[u8]) -> Option<u64> {
    match kind_and_id(frame) {
        Some(("done", run)) => Some(run),
        _ => None,
    }
}

/// The answer of a call nothing answers.
fn refused(message: &str) -> Called {
    Called::refused(message)
}

/// Reads the frames of the backend, for as long as it is there.
async fn read(reader: Reader, agent: Arc<Agent>) {
    // However the reading ends, the runner is told that nothing arrives any more, and ends : also when what read a frame
    // panicked. Untold, a runner of the machine of the server lived on after its server, for days, its pipe closed.
    let _told = TellsGone(Arc::clone(&agent.runner));
    let mut reader = tokio::io::BufReader::with_capacity(WRITE_TOGETHER, reader);
    while let Some(frame) = read_bytes(&mut reader).await {
        agent.heard(frame).await;
    }
    // What the core asked is answered by nobody any more : it hears that its server is gone.
    agent.backend.waiting.lock().clear();
    // The backend is gone : nothing is left to do but what the requests left behind.
    if let Some(core) = agent.core.get() {
        tracing::info!("the backend is gone : the runner ends");
        let _ = tokio::time::timeout(LAST_WORDS, am_core::agent::settle(&core.app)).await;
    }
}

/// Tells the runner that its backend is gone ([`Runner::gone`]) when it is dropped.
struct TellsGone(Arc<dyn Runner>);

impl Drop for TellsGone {
    fn drop(&mut self) {
        self.0.gone();
    }
}

/// Writes the frames which wait for the backend, in their order : the ones which wait together go out in one write.
async fn write_out(mut writer: Writer, mut waiting: mpsc::UnboundedReceiver<Vec<u8>>, runner: Arc<dyn Runner>) {
    while let Some(mut frames) = waiting.recv().await {
        while frames.len() < WRITE_TOGETHER {
            match waiting.try_recv() {
                Ok(more) => frames.extend_from_slice(&more),
                Err(_) => break,
            }
        }
        if writer.write_all(&frames).await.is_err() || writer.flush().await.is_err() {
            // Nothing reaches the backend any more.
            runner.gone();
            return;
        }
    }
}

/// The backend, as the core asks it for what does not run in this sandbox ([`am_core::agent::Backend`]) : a call
/// on the pipe, answered like a call of code.
#[derive(Default)]
struct Backend {
    out: OnceLock<Outbox>,
    waiting: Mutex<HashMap<u64, oneshot::Sender<Vec<u8>>>>,
    next: AtomicU64,
}

impl std::fmt::Debug for Backend {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Backend").field("waiting", &self.waiting.lock().len()).finish_non_exhaustive()
    }
}

impl Backend {
    fn reaches(&self, out: Outbox) {
        let _ = self.out.set(out);
    }

    /// The backend answered what was asked under `id`.
    fn answered(&self, id: u64, frame: Vec<u8>) {
        if let Some(waiting) = self.waiting.lock().remove(&id) {
            let _ = waiting.send(frame);
        }
    }

    /// Asks the backend with the frame `frame` makes for the number of the ask, and waits for its answer.
    async fn asked(&self, frame: impl FnOnce(u64) -> Vec<u8>) -> Called {
        let Some(out) = self.out.get() else { return refused("The agent does not reach its server yet.") };
        let id = FIRST_ASK + self.next.fetch_add(1, Ordering::Relaxed);
        let (answered, answer) = oneshot::channel();
        self.waiting.lock().insert(id, answered);
        if out.send(framed(&frame(id))).is_err() {
            self.waiting.lock().remove(&id);
            return refused("The server of the sandbox is gone.");
        }
        let Ok(frame) = answer.await else { return refused("The server of the sandbox is gone.") };
        read_answer(&frame)
    }
}

impl am_core::agent::Backend for Backend {
    fn ask<'a>(&'a self, api: &'a str, args: Vec<Bson>) -> BoxFuture<'a, Called> {
        Box::pin(self.asked(move |id| asked_frame(id, api, args, None)))
    }

    /// The text goes into the frame as it is : it is neither read nor written again here.
    fn ask_written<'a>(&'a self, api: &'a str, args: Vec<Bson>, written: &'a str) -> BoxFuture<'a, Called> {
        Box::pin(self.asked(move |id| asked_frame(id, api, args, Some(written))))
    }
}

/// What the core asks of its backend, as the frame of a call : the backend answers it like a call of code. `written` is
/// one argument more after `args`, a list of values as the text a runner wrote it in : it goes into the frame as it is.
fn asked_frame(id: u64, api: &str, args: Vec<Bson>, written: Option<&str>) -> Vec<u8> {
    let mut frame = Vec::with_capacity(64 + api.len() + written.map_or(0, str::len));
    frame.extend_from_slice(format!(r#"{{"t":"call","id":{id},"run":0,"api":"#).as_bytes());
    write_string(&mut frame, api);
    frame.extend_from_slice(br#","args":"#);
    let some = !args.is_empty();
    am_sandbox::value::write(&mut frame, &Bson::Array(args));
    if let Some(written) = written {
        // The list is opened again for the text : `[a,b]` becomes `[a,b,<text>]`.
        frame.pop();
        if some {
            frame.push(b',');
        }
        frame.extend_from_slice(written.as_bytes());
        frame.push(b']');
    }
    frame.push(b'}');
    frame
}

/// What the backend answered the core, read from the frame of its answer.
fn read_answer(frame: &[u8]) -> Called {
    let Some(Ok(Bson::Document(mut message))) = std::str::from_utf8(frame).ok().map(am_value::json::parse) else {
        return refused("The server of the sandbox answered what can not be read.");
    };
    let logs = match message.remove("logs") {
        Some(Bson::Array(logs)) => logs.iter().filter_map(Bson::as_str).map(str::to_owned).collect(),
        _ => Vec::new(),
    };
    let outcome = if message.get_bool("ok").unwrap_or(false) {
        Ok(message.remove("value").map_or(Bson::Undefined, am_sandbox::value::read))
    } else {
        match message.remove("errors").map(am_sandbox::value::read) {
            Some(Bson::Array(errors)) => Err(errors),
            _ => Err(Vec::new()),
        }
    };
    Called { outcome, logs, written: None }
}

#[cfg(test)]
mod tests;
