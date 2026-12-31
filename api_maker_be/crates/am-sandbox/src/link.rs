//! The pipe to a runner : frames go both ways over any stream of bytes.
//!
//! The backend does not care where a runner is. A runner on this machine is reached over the standard input and
//! output of its process, one in a container over a socket : both are a [`Link`].
//!
//! What is written to a runner waits in a line and is written by one task, in the order it was said : frames which
//! wait together go out in one write. What a runner says is handed to who waits for it as the bytes it came in : the
//! one task which reads the pipe finds only for whom a frame is, and whoever waits for it reads it.
//!
//! Who waits is answered also when what came can not be read (bytes which are no UTF-8, no JSON for the reader of
//! this server) : a run whose answer it is ends with an error, and a call is answered with one.

use std::collections::HashMap;
use std::hash::BuildHasher as _;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use am_value::json::write_string;
use bson::{Bson, Document};
use parking_lot::Mutex;
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use tokio::sync::{mpsc, oneshot};

use crate::{AgentOf, Called, Calls, Code, Error, Job, KeptList, Ran, Text, There, VERSION, Wrong, value};

/// The buffer frames are read through.
const READ_BUFFER: usize = 64 * 1024;
/// The longest message a frame holds : its length is said in four bytes. (The tests of this module hold frames to
/// less, to send a run which is longer without 4 GiB of memory.)
const MOST_OF_A_FRAME: usize = if cfg!(test) { 8 << 20 } else { u32::MAX as usize };
/// Frames which wait to be written go out together, up to about this many bytes a write.
const WRITE_TOGETHER: usize = 256 * 1024;
/// The most pieces of code a link names by a number : past it the link starts over, and every piece goes once more.
const MOST_NAMED: usize = 10_000;
/// How often a link which waits until nothing waits for its runner looks ([`Link::hang_up_when_idle`]).
const IDLE_LOOK: Duration = Duration::from_millis(25);
/// How long a runner which takes no more runs is waited for, once the runs on it are over, when all that still waits
/// for it is what the calls of those runs asked of it ([`Link::hang_up_when_idle`]) : the rows of a stream handed to a
/// function of the code which never gives back held the runner, the statement of a database and the rows on their
/// way, for ever.
const CALLS_PATIENCE: Duration = if cfg!(test) { Duration::from_millis(300) } else { Duration::from_secs(30) };

/// What a runner reads its frames from.
pub type Reader = Box<dyn AsyncRead + Send + Unpin>;
/// What a runner is written to.
pub type Writer = Box<dyn AsyncWrite + Send + Unpin>;

/// What a runner says about itself when the link opens.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Hello {
    /// The runtime of the runner and its version (`node v22.17.0`).
    pub runtime: String,
    /// The runner keeps the code it is sent under the number it comes with : a piece of code goes once.
    pub refs: bool,
    /// The runner has the core of API Maker in its process (the agent) : the name of the build it was made from.
    pub agent: Option<String>,
    /// The runner takes a run in parts ([`run_in_parts`]) : each part of `g.req` is a text of its own, which the
    /// runner reads when its code does, and holds against what the code left of it. Every run of its link is then
    /// written so.
    ///
    /// What it promises : the code finds what a request which is one object gives it ; only the parts it changed
    /// come back, a part it only read never does ; and what an API made (`output` of `g.res`) comes back only when
    /// the code touched it. A runner says it only when it reads its own input : the agent of a runner does not know
    /// such a frame.
    ///
    /// A list a run answers with is handed on as text ([`Job::keeps_output`]) whether the runner says `parts` or not
    /// (the runner with an agent does not) : the runner of JavaScript writes it with `JSON.stringify`, which writes
    /// what `am_value::json` writes.
    ///
    /// Two switches send every run as one object whatever a runner said, to hold the two ways against each other and
    /// as a way back : `AM_SANDBOX_PARTS=0` in the environment of this process, for all of its links (it is read
    /// once, when the first link is made), and [`Link::without_parts`] for one link. Neither changes how an answer is
    /// read.
    pub parts: bool,
    /// The process of the runner, as its own system numbers it (in its container for a sandbox). `None` for a runner
    /// which does not say it.
    pub pid: Option<u32>,
}

/// What a runner said for a run : the frame as it came, read by who waits for it, or read already.
enum Arrived {
    Frame(Vec<u8>),
    Read(Document),
}

struct Pending {
    done: oneshot::Sender<Arrived>,
    calls: Arc<dyn Calls>,
}

type Runs = Arc<Mutex<HashMap<u64, Pending>>>;

/// Where what is said to a runner goes.
#[derive(Clone)]
enum Outbox {
    /// The line of the frames which wait to be written to its pipe.
    Line(mpsc::UnboundedSender<Vec<u8>>),
    /// A runner in this very process : a function which is handed each message, as it is said.
    Here(Arc<dyn Fn(Vec<u8>) + Send + Sync>),
}

impl Outbox {
    /// Whether a message this long can be said : a frame says its length in four bytes. A runner in this process is
    /// handed any message.
    fn takes(&self, length: usize) -> bool {
        matches!(self, Self::Here(_)) || length <= MOST_OF_A_FRAME
    }

    /// Says a message to the runner. An error when the runner is gone, and for a message longer than a frame holds :
    /// a length which is not the one of the frame would make every frame after it unreadable.
    fn say(&self, message: Vec<u8>) -> Result<(), ()> {
        if !self.takes(message.len()) {
            tracing::warn!(bytes = message.len(), "a message longer than a frame holds is not sent to a runner");
            return Err(());
        }
        match self {
            Self::Line(line) => line.send(framed(&message)).map_err(|_| ()),
            Self::Here(deliver) => {
                deliver(message);
                Ok(())
            }
        }
    }
}
/// What the runner was asked to do and did not answer yet.
type Asked = Arc<Mutex<HashMap<u64, Asking>>>;

/// Something the runner was asked to do : who waits for its answer, and who asked.
struct Asking {
    told: oneshot::Sender<Result<Bson, Wrong>>,
    /// A call of the code of a run asked it ([`answer_call`]) : it is of that run. What the backend asks itself
    /// ([`Link::there`] : a request of HTTP which leaves from the machine of the runner) is of no run.
    by_a_call: bool,
}
/// Who waits for the agent of the runner to say that it started.
type Starting = Arc<Mutex<Option<oneshot::Sender<Result<(), String>>>>>;
/// Who waits for the agent of the runner to finish what its requests left behind.
type Settling = Arc<Mutex<HashMap<u64, oneshot::Sender<()>>>>;
/// What answers what the agent of the runner asks of the backend.
type Upstream = Arc<OnceLock<Arc<dyn Calls>>>;

/// The runner of a link, for what the backend asks of it while it answers a call ([`There`]).
#[derive(Clone)]
struct Asker {
    outbox: Outbox,
    asked: Asked,
    next: Arc<AtomicU64>,
    /// The runtime of the runner.
    runtime: Arc<str>,
    /// What this asks, a call of the code of a run asks ([`Asking::by_a_call`]).
    by_a_call: bool,
    /// What the backend started the agent of the runner for ([`Link::start_agent`]) : nothing until it started one.
    agent: Arc<OnceLock<AgentOf>>,
}

impl std::fmt::Debug for Asker {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Asker").field("waiting", &self.asked.lock().len()).finish_non_exhaustive()
    }
}

impl There for Asker {
    fn runtime(&self) -> &str {
        &self.runtime
    }

    fn ask<'a>(&'a self, what: &'a str, of: Bson) -> futures_util::future::BoxFuture<'a, Result<Bson, Wrong>> {
        let mut written = Vec::new();
        value::write(&mut written, &of);
        self.ask_written(what, written)
    }

    fn takes_written(&self) -> bool {
        true
    }

    fn agent(&self) -> Option<&AgentOf> {
        self.agent.get()
    }

    fn is_over(&self, run: u64) {
        let _ = post(&self.outbox, format!(r#"{{"t":"over","id":{run}}}"#).into_bytes());
    }

    fn ask_written<'a>(
        &'a self,
        what: &'a str,
        of: Vec<u8>,
    ) -> futures_util::future::BoxFuture<'a, Result<Bson, Wrong>> {
        Box::pin(async move {
            let gone = || Wrong::said("The runner of the code is gone.");
            let id = self.next.fetch_add(1, Ordering::Relaxed);
            let (told, answer) = oneshot::channel();
            self.asked.lock().insert(id, Asking { told, by_a_call: self.by_a_call });
            // Who asked may go away before the answer is there : nothing waits for it then.
            let forget = Unasked { asked: &self.asked, id };
            let mut message = format!(r#"{{"t":"ask","id":{id},"what":"#).into_bytes();
            write_string(&mut message, what);
            message.extend_from_slice(br#","of":"#);
            message.extend_from_slice(&of);
            message.push(b'}');
            if post(&self.outbox, message).is_err() {
                return Err(gone());
            }
            let answer = answer.await.unwrap_or_else(|_| Err(gone()));
            drop(forget);
            answer
        })
    }
}

/// Takes what was asked out of the list when it is dropped.
struct Unasked<'a> {
    asked: &'a Asked,
    id: u64,
}

impl Drop for Unasked<'_> {
    fn drop(&mut self) {
        self.asked.lock().remove(&self.id);
    }
}

/// The pieces of code a link sent to a runner which keeps them : each went once, with a number, and is that number
/// from then on.
#[derive(Default)]
struct Sent {
    /// The pieces by what they are (their account, their text, their source map), under a hash of it.
    known: HashMap<u64, Vec<Named>>,
    count: usize,
    next: u32,
}

/// A piece of code which went, and the number it went with. (Its text and its source map are the ones of the code, not
/// copies of them.)
struct Named {
    admin: Box<str>,
    code: Text,
    map: Option<Text>,
    number: u32,
}

impl Sent {
    /// What a piece of code of an account is known by : a hash of its account, its text and its source map. Neither the
    /// text nor its map is read for it ([`Text`]).
    fn hash(admin: &str, code: &Code) -> u64 {
        foldhash::fast::FixedState::default().hash_one((admin, &code.code, &code.source_map))
    }

    /// The number of a piece of code of an account, and whether it goes with it for the first time.
    fn number(&mut self, admin: &str, code: &Code) -> (u32, bool) {
        let named = self.known.entry(Self::hash(admin, code)).or_default();
        let same = |named: &&Named| named.code == code.code && named.map == code.source_map && &*named.admin == admin;
        if let Some(found) = named.iter().find(same) {
            return (found.number, false);
        }
        self.next += 1;
        named.push(Named {
            admin: admin.into(),
            code: code.code.clone(),
            map: code.source_map.clone(),
            number: self.next,
        });
        self.count += 1;
        (self.next, true)
    }

    /// Nothing went : the runner does not have a piece it was named, or the link names too many.
    fn forget(&mut self) {
        self.known.clear();
        self.count = 0;
    }
}

/// An open pipe to a runner.
pub struct Link {
    outbox: Outbox,
    runs: Runs,
    next: AtomicU64,
    gone: Arc<AtomicBool>,
    /// This side hung up on the runner ([`Link::hang_up`]).
    hung_up: AtomicBool,
    /// The runner holds code which did not end in time : it takes no more runs ([`Link::is_held`]).
    held: Arc<AtomicBool>,
    hello: Hello,
    /// No run goes in parts, whatever the runner said : this process, or this link, was told so ([`Hello::parts`]).
    whole: AtomicBool,
    /// What the backend asks of the runner itself.
    asker: Asker,
    /// The code the runner keeps.
    sent: Mutex<Sent>,
    /// The agent of the runner started : it answers what the code asks itself.
    native: AtomicBool,
    starting: Starting,
    settling: Settling,
    upstream: Upstream,
    /// What takes what the runner says.
    ears: Arc<Ears>,
    /// What reads the frames of the runner, and what writes the frames which wait : none for a runner of this
    /// process. They end with the link : both ends of the pipe are let go then.
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

impl Drop for Link {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

impl std::fmt::Debug for Link {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Link")
            .field("runtime", &self.hello.runtime)
            .field("runs", &self.runs.lock().len())
            .field("gone", &self.is_gone())
            .field("agent", &self.is_native())
            .finish_non_exhaustive()
    }
}

impl Link {
    /// Opens the pipe to the runner of a runtime : asks who is there, and waits `patience` for the answer.
    ///
    /// # Errors
    ///
    /// [`Error::Start`] when nothing answers in time, or what answers speaks another version of the frames.
    pub async fn open(
        reader: Reader,
        mut writer: Writer,
        runtime: &str,
        patience: Duration,
        printed: Option<Printed>,
    ) -> Result<Self, Error> {
        // A frame is its length and then the message : read through a buffer, both are one read of the stream.
        let mut reader: Reader = Box::new(tokio::io::BufReader::with_capacity(READ_BUFFER, reader));
        // The first frames : who is there.
        let hello = async {
            // The greeting may not be taken : what stands in between (the agent of a sandbox) refused the connection
            // and closed it, and a write to a Unix socket which was closed fails at once. Why it was refused is what
            // was written before it was closed : that is read all the same.
            let greeting = framed(format!(r#"{{"t":"hello","v":{VERSION}}}"#).as_bytes());
            if writer.write_all(&greeting).await.is_ok() {
                let _ = writer.flush().await;
            }
            // What the runner printed before it answered is not its answer : a warning of the runtime as it started.
            loop {
                let frame = read_frame(&mut reader).await?;
                if frame.get_str("t").ok() != Some("out") {
                    return Some(frame);
                }
                tracing::debug!(
                    runtime,
                    text = frame.get_str("text").unwrap_or_default(),
                    "a runner printed before it said what it is"
                );
            }
        };
        let answer = match tokio::time::timeout(patience, hello).await {
            Ok(Some(answer)) => answer,
            Ok(None) => return Err(Error::Start(ENDED.to_owned())),
            Err(_) => return Err(Error::Start("the runner did not say what it is in time".to_owned())),
        };
        // What stands between the backend and a runner (the agent of a sandbox) can refuse the connection.
        if answer.get_str("t").ok() == Some("refused") {
            return Err(Error::Start(answer.get_str("message").unwrap_or("the connection was refused").to_owned()));
        }
        #[expect(clippy::cast_precision_loss, reason = "a version is a small whole number")]
        let version = VERSION as f64;
        if answer.get_str("t").ok() != Some("hello")
            || am_value::js::value::as_number(answer.get("v").unwrap_or(&Bson::Null)) != Some(version)
        {
            return Err(Error::Start(format!("the runner speaks another version of the frames : {answer}")));
        }
        let hello = Hello {
            runtime: answer.get_str("runtime").unwrap_or_default().to_owned(),
            refs: answer.get_bool("refs").unwrap_or(false),
            agent: answer.get_str("agent").ok().filter(|build| !build.is_empty()).map(str::to_owned),
            parts: answer.get_bool("parts").unwrap_or(false),
            pid: answer
                .get("pid")
                .and_then(am_value::js::value::as_number)
                .filter(|pid| *pid >= 1.0 && pid.fract() == 0.0 && *pid <= f64::from(u32::MAX))
                .map(|pid| {
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "a whole number of the range of u32"
                    )]
                    let pid = pid as u32;
                    pid
                }),
        };

        let (line, waiting) = mpsc::unbounded_channel();
        let mut link = Self::made(Outbox::Line(line), runtime, hello, printed);
        link.tasks.push(tokio::spawn(listen(reader, Arc::clone(&link.ears))));
        let (gone, runs, asked) = (Arc::clone(&link.gone), Arc::clone(&link.runs), Arc::clone(&link.asker.asked));
        link.tasks.push(tokio::spawn(write_out(writer, waiting, gone, runs, asked)));
        Ok(link)
    }

    /// The link to a runner in this very process : what is said to it is handed to `deliver` at once, as the message
    /// it is (no frame, no pipe), and what it says is handed to [`Link::hear`]. `hello` is what the runner is. Made
    /// inside the runtime the calls of its code are answered on.
    #[must_use]
    pub fn here(
        deliver: Arc<dyn Fn(Vec<u8>) + Send + Sync>,
        runtime: &str,
        hello: Hello,
        printed: Option<Printed>,
    ) -> Self {
        Self::made(Outbox::Here(deliver), runtime, hello, printed)
    }

    /// What the runner of this process said ([`Link::here`]) : a message, as a frame carries it.
    pub fn hear(&self, message: Vec<u8>) {
        self.ears.heard(message);
    }

    fn made(outbox: Outbox, runtime: &str, hello: Hello, printed: Option<Printed>) -> Self {
        let runs: Runs = Arc::default();
        let gone = Arc::new(AtomicBool::new(false));
        let held = Arc::new(AtomicBool::new(false));
        let asker = Asker {
            outbox: outbox.clone(),
            asked: Arc::default(),
            next: Arc::new(AtomicU64::new(1)),
            runtime: Arc::from(runtime),
            by_a_call: false,
            agent: Arc::default(),
        };
        let (starting, settling, upstream) = (Starting::default(), Settling::default(), Upstream::default());
        let ears = Arc::new(Ears {
            runs: Arc::clone(&runs),
            asker: asker.clone(),
            gone: Arc::clone(&gone),
            held: Arc::clone(&held),
            printed,
            starting: Arc::clone(&starting),
            settling: Arc::clone(&settling),
            upstream: Arc::clone(&upstream),
            runtime: tokio::runtime::Handle::current(),
        });
        Self {
            outbox,
            runs,
            next: AtomicU64::new(1),
            gone,
            hung_up: AtomicBool::new(false),
            held,
            hello,
            whole: AtomicBool::new(parts_are_off()),
            asker,
            sent: Mutex::default(),
            native: AtomicBool::new(false),
            starting,
            settling,
            upstream,
            ears,
            tasks: Vec::new(),
        }
    }

    /// The place the runner runs in, for what the backend wants done there without code asking for it (a
    /// request of HTTP which has to leave from that machine).
    #[must_use]
    pub fn there(&self) -> Arc<dyn There> {
        Arc::new(self.asker.clone())
    }

    /// What the runner said about itself.
    #[must_use]
    pub fn hello(&self) -> &Hello {
        &self.hello
    }

    /// Whether a run goes to the runner in parts : the runner said that it takes one ([`Hello::parts`]), and neither
    /// this process (`AM_SANDBOX_PARTS=0`) nor this link ([`Link::without_parts`]) was told to send none.
    #[must_use]
    pub fn in_parts(&self) -> bool {
        self.hello.parts && !self.whole.load(Ordering::Relaxed)
    }

    /// From now on no run of this link goes in parts : each is one object, as for a runner which never said that it
    /// takes a run in parts. The runs which went already are not touched, and their answers are read as before.
    pub fn without_parts(&self) {
        self.whole.store(true, Ordering::Relaxed);
    }

    /// Whether the runner is gone : nothing can be run by it any more.
    #[must_use]
    pub fn is_gone(&self) -> bool {
        self.gone.load(Ordering::Acquire)
    }

    /// Hangs up on the runner : both ends of the pipe are let go, and the runs which are not over end with
    /// [`Error::Gone`] at once. The agent of a sandbox ends a runner whose backend hung up, even one whose code is stuck
    /// and reads nothing any more.
    pub fn hang_up(&self) {
        self.hung_up.store(true, Ordering::Release);
        self.ears.is_gone();
        for task in &self.tasks {
            task.abort();
        }
    }

    /// Whether this side hung up on the runner ([`Link::hang_up`]) : the runner did not end by itself.
    #[must_use]
    pub fn is_hung_up(&self) -> bool {
        self.hung_up.load(Ordering::Acquire)
    }

    /// The runner holds code which did not end in time : it is sent no more runs ([`Error::Aside`]). What it runs
    /// already goes on, each run in its own time.
    pub fn hold(&self) {
        self.held.store(true, Ordering::Release);
    }

    /// Whether the runner holds code which did not end in time ([`Link::hold`], or its agent said so : [`HELD`]).
    #[must_use]
    pub fn is_held(&self) -> bool {
        self.held.load(Ordering::Acquire)
    }

    /// Whether nothing waits for the runner : no run which is not over, nothing the backend asked of it.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.runs.lock().is_empty() && self.asker.asked.lock().is_empty()
    }

    /// Hangs up on the runner once nothing waits for it any more ([`Link::is_idle`]) : a runner which holds code which
    /// did not end in time ([`Link::hold`]) ends once the runs on it are over, each of them in its own time.
    ///
    /// What the calls of those runs still ask of it once they are over is waited for [`CALLS_PATIENCE`] more, no
    /// longer : the code which would read the answer is the code which did not end (a function which takes the rows
    /// of a stream and never gives back). Hung up, the runner is gone for what asked : a stream stops, and gives its
    /// statement and its connection back. What the backend asks itself ([`Link::there`]) is waited for.
    pub async fn hang_up_when_idle(&self) {
        // Since when all that waits for the runner is what calls of runs which are over asked of it.
        let mut only_calls_since: Option<std::time::Instant> = None;
        while !self.is_gone() && !self.is_idle() {
            if self.only_calls_wait() {
                let since = *only_calls_since.get_or_insert_with(std::time::Instant::now);
                if since.elapsed() >= CALLS_PATIENCE {
                    tracing::warn!(
                        runtime = %self.hello.runtime,
                        asked = self.asker.asked.lock().len(),
                        "a runner which takes no more runs is let go : what the calls of its runs which are over asked of it is not waited for any more"
                    );
                    break;
                }
            } else {
                only_calls_since = None;
            }
            tokio::time::sleep(IDLE_LOOK).await;
        }
        self.hang_up();
    }

    /// Whether all that waits for the runner is what calls of runs asked of it ([`Asking::by_a_call`]) : no run is on
    /// it, and the backend itself waits for nothing of it.
    fn only_calls_wait(&self) -> bool {
        self.runs.lock().is_empty() && self.asker.asked.lock().values().all(|asking| asking.by_a_call)
    }

    /// The runs which are not over.
    #[must_use]
    pub fn running(&self) -> usize {
        self.runs.lock().len()
    }

    /// Whether the runner has runs which are not over : one more runner is opened beside a busy one.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.running() > 0
    }

    /// Whether the agent of the runner started ([`Link::start_agent`]) : it answers what the code of a run asks of
    /// `g.sys` itself, in the process of the runner.
    #[must_use]
    pub fn is_native(&self) -> bool {
        self.native.load(Ordering::Acquire)
    }

    /// What answers the calls of a run which is not over : the agent of a runner of this process answers what the
    /// code asks with it, without a frame.
    #[must_use]
    pub fn calls_of(&self, run: u64) -> Option<Arc<dyn Calls>> {
        calls_of(&self.runs, run)
    }

    /// Starts the agent of the runner : hands it what the backend is started with (`brief`, JSON) and what its
    /// sandbox is (`sandbox`, JSON : the account, the environment, the port ; `native` for a runner of the machine of
    /// the backend, which runs the code of every account), and waits `patience` until it says that it reads the
    /// databases. `asks` answers what the agent asks of the backend.
    ///
    /// # Errors
    ///
    /// What the agent says when it can not start, or that it did not answer : the runner goes on without it then.
    pub async fn start_agent(
        &self,
        brief: &[u8],
        sandbox: &[u8],
        asks: Option<Arc<dyn Calls>>,
        patience: Duration,
    ) -> Result<(), String> {
        if self.hello.agent.is_none() {
            return Err("the runner has no agent".to_owned());
        }
        // What the agent asks is answered for what it is told here, whatever it says later.
        let _ = self.asker.agent.set(AgentOf::of_told(sandbox));
        if let Some(asks) = asks {
            let _ = self.upstream.set(asks);
        }
        let (started, start) = oneshot::channel();
        *self.starting.lock() = Some(started);
        let mut message = br#"{"t":"agent","brief":"#.to_vec();
        message.extend_from_slice(brief);
        message.extend_from_slice(br#","sandbox":"#);
        message.extend_from_slice(sandbox);
        message.push(b'}');
        // The brief holds what nobody else reads : it is not written to the log of the frames.
        if self.outbox.say(message).is_err() {
            return Err("the runner is gone".to_owned());
        }
        match tokio::time::timeout(patience, start).await {
            Ok(Ok(Ok(()))) => {
                self.native.store(true, Ordering::Release);
                Ok(())
            }
            Ok(Ok(Err(said))) => Err(said),
            Ok(Err(_)) => Err("the runner ended before its agent started".to_owned()),
            Err(_) => {
                self.starting.lock().take();
                Err("the agent did not start in time".to_owned())
            }
        }
    }

    /// Runs code, and answers what it asks of `g.sys` with `calls`. Without `patience` the run takes as long as
    /// its code does.
    ///
    /// # Errors
    ///
    /// [`Error::Gone`] when the runner ends before the code does, [`Error::TimedOut`] when the code takes
    /// longer than `patience`. What the code throws is no error here : it is in `res.errors` of the result. So is
    /// an answer this server can not read (bytes which are no UTF-8, no JSON for its reader) : the run is over, it
    /// left one error which says so, and nothing of its request changed.
    pub async fn run(&self, job: &Job, calls: Arc<dyn Calls>, patience: Option<Duration>) -> Result<Ran, Error> {
        // The runner may not have a piece of code this link named by its number : the code goes whole then, once.
        let mut whole = !self.hello.refs;
        loop {
            if self.is_gone() {
                return Err(Error::Gone);
            }
            // A runner which holds code which did not end in time is sent nothing more : the run goes elsewhere.
            if self.is_held() {
                return Err(Error::Aside);
            }
            let id = self.next.fetch_add(1, Ordering::Relaxed);
            let (done, over) = oneshot::channel();
            let pending = Pending { done, calls: Arc::clone(&calls) };
            self.runs.lock().insert(id, pending);
            // The run is forgotten when this call ends without its answer (the caller went away, or gave up).
            let forget = Forget { runs: &self.runs, id };

            // The agent of the runner answers the calls of the code itself, when it may.
            let category = if self.is_native() { calls.category() } else { None };
            let for_answers = category.and_then(|_| calls.for_answers());
            let made_of = category.and_then(|_| calls.made_of());
            let said = Said { category, for_answers, made_of: made_of.as_ref(), quiet: !calls.keeps_logs() };
            let form = Form { in_parts: self.in_parts() };
            self.post_run(id, job, form, said, whole)?;
            let arrived = match patience {
                Some(patience) => match tokio::time::timeout(patience, over).await {
                    Ok(arrived) => arrived,
                    Err(_) => return Err(Error::TimedOut(u64::try_from(patience.as_millis()).unwrap_or(u64::MAX))),
                },
                None => over.await,
            };
            // What answered the run took it out of the list, and so did a runner which is gone : nothing is left to
            // forget, and the lock of the runs is not taken once more.
            std::mem::forget(forget);
            // A list is handed on as text : the runner of JavaScript writes JSON as this server does, with
            // `JSON.stringify`, whether it reads its own input or its agent does. The runner with an agent (which takes
            // no run in parts) hands its rows on as text too, and they are not read here to be written again. The rows
            // of a run which is not plain (a run on the machine of the server) say what each value is : they are written
            // from their text as this server writes those values.
            let as_text = job.keeps_output;
            let (ran, missing_code) = match read_done(arrived.map_err(|_| Error::Gone)?, as_text) {
                Ok(read) => read,
                // The run is over, and what it left is lost : its request fails, and is not answered as if its code
                // had done nothing.
                Err(unread) => {
                    tracing::warn!(runtime = %self.hello.runtime, why = %unread.why, at = unread.at, frame = %unread.start, "the answer of a run could not be read : the run ends with an error");
                    return Ok(unread.ran());
                }
            };
            if missing_code && !whole {
                self.sent.lock().forget();
                whole = true;
                continue;
            }
            return Ok(ran);
        }
    }

    /// Says the frame of a run to the runner. `whole` : every piece of code goes with its text, without a number.
    ///
    /// The numbers of the pieces of code are found under the lock of what was sent, and the frame is written once it
    /// is let go : every request to this runner takes that lock. A piece which goes with its number for the first time
    /// holds it until its frame is in the line : a run which names the piece by its number only is said after it.
    ///
    /// # Errors
    ///
    /// [`Error::TooLarge`] for a run longer than a frame holds (nothing is sent, and the numbers given meanwhile are
    /// forgotten : no piece of code is named by a number the runner was never told), [`Error::Gone`] when the runner
    /// is gone.
    fn post_run(&self, id: u64, job: &Job, form: Form, said: Said<'_>, whole: bool) -> Result<(), Error> {
        let mut numbers = Vec::new();
        let mut first = None;
        if !whole {
            let mut sent = self.sent.lock();
            if sent.count >= MOST_NAMED {
                sent.forget();
            }
            numbers = job.codes.iter().map(|code| sent.number(&job.admin, code)).collect();
            if numbers.iter().any(|&(_, goes)| goes) {
                first = Some(sent);
            }
        }
        let mut numbers = numbers.into_iter();
        let message = run_message_with(id, job, form, said, &mut |_| numbers.next());
        if !self.outbox.takes(message.len()) {
            if let Some(mut sent) = first {
                sent.forget();
            }
            return Err(Error::TooLarge(message.len() as u64));
        }
        let posted = post(&self.outbox, message);
        drop(first);
        posted.map_err(|()| Error::Gone)
    }

    /// Tells the agent of the runner that API Maker's own data changed (one collection, or all of it) : it reads it
    /// again. Said in the line of the frames : a run which is sent after this meets what is there now.
    pub fn changed(&self, collection: Option<&str>) {
        if !self.is_native() {
            return;
        }
        let mut message = br#"{"t":"changed""#.to_vec();
        if let Some(collection) = collection {
            message.extend_from_slice(br#","collection":"#);
            write_string(&mut message, collection);
        }
        message.push(b'}');
        let _ = post(&self.outbox, message);
    }

    /// Waits until the agent of the runner finished what its requests left behind their answers (the entries of the
    /// logs, the events, what the code printed), at most `patience`.
    pub async fn settle(&self, patience: Duration) {
        if !self.is_native() || self.is_gone() {
            return;
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (settled, settle) = oneshot::channel();
        self.settling.lock().insert(id, settled);
        if post(&self.outbox, format!(r#"{{"t":"settle","id":{id}}}"#).into_bytes()).is_ok() {
            let _ = tokio::time::timeout(patience, settle).await;
        }
        self.settling.lock().remove(&id);
    }

    /// Forgets the utility classes of an account, and what was compiled with them : they changed.
    pub async fn evict(&self, admin: &str) {
        let mut message = br#"{"t":"evict","admin":"#.to_vec();
        write_string(&mut message, admin);
        message.push(b'}');
        let _ = post(&self.outbox, message);
    }
}

/// Takes a run out of the list when it is dropped.
struct Forget<'a> {
    runs: &'a Runs,
    id: u64,
}

impl Drop for Forget<'_> {
    fn drop(&mut self) {
        self.runs.lock().remove(&self.id);
    }
}

/// Takes what the code a runner runs printed (`console.log`).
pub type Printed = Arc<dyn Fn(&str) + Send + Sync>;

/// What takes what a runner says.
struct Ears {
    runs: Runs,
    asker: Asker,
    gone: Arc<AtomicBool>,
    /// The agent of the runner said that it holds code which did not end in time ([`HELD`]).
    held: Arc<AtomicBool>,
    printed: Option<Printed>,
    starting: Starting,
    settling: Settling,
    upstream: Upstream,
    /// Where the calls of the code are answered.
    runtime: tokio::runtime::Handle,
}

/// Reads what the runner says, for as long as it is there.
async fn listen(mut reader: Reader, ears: Arc<Ears>) {
    // However the listening ends (the runner is gone, the task is dropped, a frame nothing foresaw made what
    // reads it panic), nobody hears the runner after it : who waits for it is told.
    let _gone = Deaf(&ears);
    while let Some(frame) = read_bytes(&mut reader).await {
        ears.heard(frame);
    }
}

/// Says the runner is gone once nothing listens to it any more.
struct Deaf<'a>(&'a Ears);

impl Drop for Deaf<'_> {
    fn drop(&mut self) {
        self.0.is_gone();
    }
}

impl Ears {
    /// The runner is gone : nothing answers the runs which are left, and nothing does what was asked. Their callers
    /// are told at once.
    fn is_gone(&self) {
        self.gone.store(true, Ordering::Release);
        self.runs.lock().clear();
        self.asker.asked.lock().clear();
        self.starting.lock().take();
        self.settling.lock().clear();
    }

    /// What the runner said goes to who waits for it.
    fn heard(&self, frame: Vec<u8>) {
        let Self { runs, asker, held, printed, starting, settling, upstream, .. } = self;
        trace_in(&frame);
        // Whom a frame is for stands at its start, as the runners of JavaScript write every frame : who waits for it
        // reads the rest, beside the frames of the other runs.
        match head(&frame) {
            Some(("done", id)) => {
                // The run is woken once the lock of the runs is let go : every request to this runner takes it.
                let pending = runs.lock().remove(&id);
                if let Some(pending) = pending {
                    let _ = pending.done.send(Arrived::Frame(frame));
                }
                return;
            }
            Some(("call", id)) => {
                // Whose call it is is looked up now, in the order of the frames : the next one can be the answer of its run,
                // when the code did not wait for the call, and the run is forgotten then.
                let calls = run_of_call(&frame).and_then(|run| calls_of(runs, run));
                let (asker, upstream, held) = (asker.clone(), Arc::clone(upstream), Arc::clone(held));
                // Calls of one run can wait for each other (`Promise.all`) : each is answered on its own.
                self.runtime.spawn(async move {
                    match object_of(&frame) {
                        Ok(message) => answer_call(id, message, calls, asker, &upstream, &held).await,
                        Err(unread) => refuse_call(id, &unread, &asker),
                    }
                });
                return;
            }
            _ => {}
        }
        let mut message = match object_of(&frame) {
            Ok(message) => message,
            // The reader of this server does not take the frame ([`Unread`]). Whom it is for may still be found in it,
            // whatever the order of its members : the run whose answer it is is handed it, and ends with an error ;
            // a call is answered with one. Nobody can be told of any other frame.
            Err(unread) => {
                match kind_and_id(&frame) {
                    Some(("done", id)) => {
                        let pending = runs.lock().remove(&id);
                        if let Some(pending) = pending {
                            let _ = pending.done.send(Arrived::Frame(frame));
                        }
                    }
                    Some(("call", id)) => refuse_call(id, &unread, asker),
                    _ => {
                        tracing::warn!(runtime = %asker.runtime, why = %unread.why, at = unread.at, frame = %unread.start, "a frame from a runner which could not be read");
                    }
                }
                return;
            }
        };
        let id = number(message.get("id"));
        match message.get_str("t").unwrap_or_default() {
            "done" => {
                let Some(pending) = runs.lock().remove(&id) else { return };
                let _ = pending.done.send(Arrived::Read(message));
            }
            "call" => {
                let calls = calls_of(runs, number(message.get("run")));
                let (asker, upstream, held) = (asker.clone(), Arc::clone(upstream), Arc::clone(held));
                self.runtime.spawn(async move { answer_call(id, message, calls, asker, &upstream, &held).await });
            }
            // What the runner did for the backend.
            "told" => {
                let Some(Asking { told, .. }) = asker.asked.lock().remove(&id) else { return };
                let read = value::read;
                let answer = if message.get_bool("ok").unwrap_or(false) {
                    Ok(message.remove("value").map_or(Bson::Undefined, read))
                } else {
                    let errors = message.remove("errors").map(read);
                    let exception = message.remove("exception").map(read);
                    Err(match (errors, exception) {
                        (Some(Bson::Array(errors)), _) => Wrong::Errors(errors),
                        (_, Some(Bson::Document(exception))) => Wrong::Exception {
                            message: exception.get("message").map(am_value::js::value::to_text).unwrap_or_default(),
                            stack: exception.get_str("stack").ok().map(str::to_owned),
                        },
                        _ => Wrong::said("The runner of the code did not say what went wrong."),
                    })
                };
                let _ = told.send(answer);
            }
            // What the agent of the runner read for the answers a run is for : it comes before the answer of the run.
            "noted" => {
                let calls = runs.lock().get(&id).map(|pending| Arc::clone(&pending.calls));
                if let Some(calls) = calls {
                    calls.read_there(message.get("madeOf").unwrap_or(&Bson::Null));
                }
            }
            // The code of a run left a transaction open, in the agent of the runner : said before the answer of the run.
            "open" => {
                let calls = runs.lock().get(&id).map(|pending| Arc::clone(&pending.calls));
                if let Some(calls) = calls {
                    calls.left_open_there(id, Arc::new(asker.clone()));
                }
            }
            // What the code printed : it comes in the order it was printed, before the answer of its run.
            "out" => {
                let text = message.get_str("text").unwrap_or_default();
                match printed {
                    Some(printed) => printed(text),
                    None => tracing::debug!(target: "am_sandbox::code", "{}", text.trim_end()),
                }
            }
            // The agent of the runner started, or says why it can not.
            "agent" => {
                let Some(started) = starting.lock().take() else { return };
                let said = match message.get_bool("ok") {
                    Ok(true) => Ok(()),
                    _ => Err(message.get_str("message").unwrap_or("the agent did not start").to_owned()),
                };
                let _ = started.send(said);
            }
            "settled" => {
                if let Some(settled) = settling.lock().remove(&id) {
                    let _ = settled.send(());
                }
            }
            other => tracing::warn!(kind = other, "a frame of an unknown kind from a runner"),
        }
    }
}

/// What answers the calls of a run which is not over.
fn calls_of(runs: &Runs, run: u64) -> Option<Arc<dyn Calls>> {
    runs.lock().get(&run).map(|pending| Arc::clone(&pending.calls))
}

/// Answers a call of the code of a run, or what the agent of the runner asks of the backend. `of_run` : what answers the
/// calls of its run, which was there when the call came.
async fn answer_call(
    id: u64,
    mut message: Document,
    of_run: Option<Arc<dyn Calls>>,
    asker: Asker,
    upstream: &Upstream,
    held: &AtomicBool,
) {
    let api = message.get_str("api").unwrap_or_default().to_owned();
    // The agent says that its runner holds code which did not end in time : the link takes no more runs from now on,
    // and who handed it runs lets it go once the runs on it are over. The link answers that itself.
    if api == HELD {
        held.store(true, Ordering::Release);
        let told = Called { outcome: Ok(Bson::Null), logs: Vec::new(), written: None };
        let _ = post(&asker.outbox, result_message(id, &told));
        return;
    }
    // What an agent asks of the backend belongs to no run of the backend, or to one which is over already (what a
    // request leaves behind its answer).
    let by_agent = api.starts_with(ASKED_BY_AGENT);
    let calls = if by_agent { upstream.get().cloned().or(of_run) } else { of_run };
    let args = match message.remove("args").map(value::read) {
        Some(Bson::Array(args)) => args,
        _ => Vec::new(),
    };
    let outbox = asker.outbox.clone();
    // What the call asks the runner is of its run : a runner which takes no more runs does not wait for it for ever once
    // the run is over ([`Link::hang_up_when_idle`]).
    let there: Arc<dyn There> = Arc::new(Asker { by_a_call: true, ..asker });
    let called = match calls {
        Some(calls) => crate::call(calls.as_ref(), &api, args, there).await,
        None => Called::refused("The request this call belongs to is over."),
    };
    let _ = post(&outbox, result_message(id, &called));
}

/// Answers a call this server can not read ([`Unread`]) with an error. The code which made the call waits for its
/// answer : without one it waits until the time of its request is over, and its runner takes no more runs then.
fn refuse_call(id: u64, unread: &Unread, asker: &Asker) {
    tracing::warn!(runtime = %asker.runtime, why = %unread.why, at = unread.at, frame = %unread.start, "a call of a runner could not be read : it is answered with an error");
    let called = Called::refused(&format!("What g.sys was called with could not be read : {}.", unread.why));
    let _ = post(&asker.outbox, result_message(id, &called));
}

/// What the names of the calls an agent makes to its backend start with.
pub const ASKED_BY_AGENT: &str = "agent.";

/// What the agent of a runner asks of its backend when code it ran in its runner did not end in time : the runner holds
/// that code, and every run on it waits behind it when the code does not let go. The backend gives the runner no more
/// runs, and lets it go once the runs on it are over, each in its own time ([`Link::is_held`]).
pub const HELD: &str = "agent.held";

/// Writes the frames which wait, in their order : the ones which wait together go out in one write.
///
/// A write is a call of the system on each side, and the runner answers what it read together in one write as well :
/// a server which is busy makes one call for many runs. While a write is on its way, the frames the other requests
/// say wait, and the next write takes them all.
///
/// When the runner has other runs to answer ([`busy_with_others`]), the other tasks of this thread run first and the
/// frames they say go out in the same write : on one busy vCPU, a frame for each write and each read made the
/// server and the runner of a sandbox wake each other for every run (Linode, 1 shared vCPU, 2026-10-20 : 7,238 runs
/// a second, 9,228 when they wait together, the latency lower too). A runner with nothing else to answer gets its
/// frame at once : a server which is not busy holds no run back (waiting for the other tasks every time held every
/// run back until the thread had nothing else to do, 2026-10-15).
async fn write_out(
    mut writer: Writer,
    mut waiting: mpsc::UnboundedReceiver<Vec<u8>>,
    gone: Arc<AtomicBool>,
    runs: Runs,
    asked: Asked,
) {
    while let Some(mut frames) = waiting.recv().await {
        if busy_with_others(&runs) {
            tokio::task::yield_now().await;
        }
        while frames.len() < WRITE_TOGETHER {
            match waiting.try_recv() {
                Ok(more) => frames.extend_from_slice(&more),
                Err(_) => break,
            }
        }
        if writer.write_all(&frames).await.is_err() || writer.flush().await.is_err() {
            break;
        }
    }
    // Nothing reaches the runner any more : who waits for it is told at once.
    gone.store(true, Ordering::Release);
    runs.lock().clear();
    asked.lock().clear();
}

/// Whether the runner of a link has more than one run to answer : the one of the frame which is about to go out
/// (a run is in the list before its frame is said, [`Link::run`]) and at least one more.
fn busy_with_others(runs: &Runs) -> bool {
    runs.lock().len() > 1
}

fn number(value: Option<&Bson>) -> u64 {
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "ids are small whole numbers")]
    value.and_then(am_value::js::value::as_number).map_or(0, |number| number as u64)
}

/// Says a message to the runner : in the line of the frames which wait to be written, or to the runner of this
/// process at once. An error when the runner is gone.
fn post(outbox: &Outbox, message: Vec<u8>) -> Result<(), ()> {
    if tracing::enabled!(target: "am_sandbox::frames", tracing::Level::TRACE) {
        tracing::trace!(target: "am_sandbox::frames", "→ {}", String::from_utf8_lossy(&message));
    }
    outbox.say(message)
}

fn trace_in(frame: &[u8]) {
    if tracing::enabled!(target: "am_sandbox::frames", tracing::Level::TRACE) {
        tracing::trace!(target: "am_sandbox::frames", "← {}", String::from_utf8_lossy(frame));
    }
}

/// What opening the pipe to a runner says when the runner ended before it answered the greeting.
pub(crate) const ENDED: &str = "the runner ended before it said what it is";
/// The most lines of what a runner which ended at once printed that its error carries, the last ones : the end of a
/// trace is where it says why.
const LAST_WORDS: usize = 10;
/// The most bytes of one of those lines, and of all of them.
const LONGEST_LINE: usize = 300;
const MOST_WORDS: usize = 2000;

/// Whether an error is the one of a runner which ended before it said what it is ([`ENDED`]).
pub(crate) fn ended_at_once(error: &Error) -> bool {
    matches!(error, Error::Start(message) if message == ENDED)
}

/// The error of a runner which ended before it said what it is, with what is known of its end : how its process ended
/// (`exit code 1`), and the last lines it printed on its error output. Those say why : a file of the runner which is not
/// where it was looked for, a library which does not load, a version of the runtime which does not read its code. A
/// person sees them where the code was run, instead of a reason which tells nothing.
pub(crate) fn ended_with(how: Option<&str>, said: &[String]) -> Error {
    let mut message = ENDED.to_owned();
    if let Some(how) = how {
        message.push_str(&format!(" ({how})"));
    }
    if !said.is_empty() {
        message.push_str(" : ");
        message.push_str(&said.join("\n"));
    }
    Error::Start(message)
}

/// The last lines of what a runner printed which are kept for its error ([`ended_with`]) : the last [`LAST_WORDS`]
/// lines which say something, each and all of them cut to a length a message can have.
pub(crate) fn last_words<'a>(lines: impl DoubleEndedIterator<Item = &'a str>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    let mut total = 0;
    for line in lines.rev().map(str::trim_end).filter(|line| !line.trim().is_empty()) {
        let line = cut(line, LONGEST_LINE);
        if kept.len() == LAST_WORDS || total + line.len() > MOST_WORDS {
            break;
        }
        total += line.len();
        kept.push(line.to_owned());
    }
    kept.reverse();
    kept
}

/// What the runner of `runtime` printed on its error output, read from the log of its container : the agent of a
/// sandbox writes each of those lines there after the name of the runtime (`[node] Error: Cannot find module …`).
pub(crate) fn runner_lines(log: &str, runtime: &str) -> Vec<String> {
    let prefix = format!("[{runtime}] ");
    last_words(log.lines().filter_map(|line| line.strip_prefix(prefix.as_str())))
}

/// A text cut to at most `most` bytes, on the border of a character.
fn cut(text: &str, most: usize) -> &str {
    if text.len() <= most {
        return text;
    }
    let mut end = most;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// A message as a frame : its length, then the message.
#[must_use]
pub fn framed(message: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(message.len() + 4);
    frame.extend_from_slice(&u32::try_from(message.len()).unwrap_or(u32::MAX).to_be_bytes());
    frame.extend_from_slice(message);
    frame
}

/// The kind and the id of a frame, read from its first bytes : `{"t":"done","id":17` is how the runners of JavaScript
/// start every frame which has an id. `None` for a frame which starts another way : it is read whole to find out.
#[must_use]
pub fn head(frame: &[u8]) -> Option<(&str, u64)> {
    let rest = frame.strip_prefix(br#"{"t":""#)?;
    let end = rest.iter().position(|byte| *byte == b'"')?;
    let kind = std::str::from_utf8(&rest[..end]).ok()?;
    let rest = rest[end..].strip_prefix(br#"","id":"#)?;
    let digits = rest.iter().take_while(|byte| byte.is_ascii_digit()).count();
    if digits == 0 || digits > 15 {
        return None;
    }
    // What follows the id ends it : a number with a fraction or an exponent is none.
    if !matches!(rest.get(digits), Some(b',' | b'}')) {
        return None;
    }
    let id = rest[..digits].iter().fold(0_u64, |id, digit| id * 10 + u64::from(digit - b'0'));
    Some((kind, id))
}

/// The kind and the id of a frame whatever the order of its members is : the runners of JavaScript start every frame
/// with them ([`head`], which is tried first), the runner of a language which writes the members of an object in an
/// order of its own (sorted, as Go does) need not. The members of the object are looked at one by one, and nothing
/// is read deeper : the rows of an answer are passed over, not read. `None` for a frame which is no object, or has
/// no kind or no id which is a number.
#[must_use]
pub fn kind_and_id(frame: &[u8]) -> Option<(&str, u64)> {
    if let Some(found) = head(frame) {
        return Some(found);
    }
    let (mut kind, mut id) = (None, None);
    for (name, text) in members(frame)? {
        match name {
            b"t" => {
                kind = text
                    .strip_prefix(b"\"")
                    .and_then(|text| text.strip_suffix(b"\""))
                    .and_then(|text| std::str::from_utf8(text).ok());
            }
            b"id" => id = whole_number(text).or(id),
            _ => {}
        }
    }
    Some((kind?, id?))
}

/// The run a call of a runner is of. The runner of JavaScript writes it right after the id (`{"t":"call","id":5,"run":17`) ;
/// it is found whatever the order of the members is, as [`kind_and_id`] finds the id.
fn run_of_call(frame: &[u8]) -> Option<u64> {
    let digits = |text: &[u8]| text.iter().take_while(|byte| byte.is_ascii_digit()).count();
    let after_the_id = frame.strip_prefix(br#"{"t":"call","id":"#).map(|rest| &rest[digits(rest)..]);
    if let Some(rest) = after_the_id.and_then(|rest| rest.strip_prefix(br#","run":"#))
        && matches!(rest.get(digits(rest)), Some(b',' | b'}'))
    {
        return whole_number(&rest[..digits(rest)]);
    }
    members(frame)?.into_iter().find(|(name, _)| *name == b"run").and_then(|(_, text)| whole_number(text))
}

/// A number of a frame, as the ids of runs and calls are written.
fn whole_number(text: &[u8]) -> Option<u64> {
    let digits = std::str::from_utf8(text).ok()?;
    if digits.len() > 15 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The members of the object a frame holds, each with its value as the text it was written as : nothing is read
/// deeper. A name is given as it was written, between its quotes. `None` for a frame which is no object, or which
/// ends before its object does.
#[must_use]
pub fn members(frame: &[u8]) -> Option<Vec<(&[u8], &[u8])>> {
    let spaces = |mut at: usize| {
        while frame.get(at).is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r')) {
            at += 1;
        }
        at
    };
    let mut at = spaces(0);
    if frame.get(at) != Some(&b'{') {
        return None;
    }
    at = spaces(at + 1);
    let mut found = Vec::new();
    if frame.get(at) == Some(&b'}') {
        return Some(found);
    }
    loop {
        if frame.get(at) != Some(&b'"') {
            return None;
        }
        let end = string_end(frame, at)?;
        let name = frame.get(at + 1..end - 1)?;
        at = spaces(end);
        if frame.get(at) != Some(&b':') {
            return None;
        }
        at = spaces(at + 1);
        let end = value_end(frame, at)?;
        found.push((name, frame.get(at..end)?));
        at = spaces(end);
        match frame.get(at) {
            Some(b',') => at = spaces(at + 1),
            Some(b'}') => return Some(found),
            _ => return None,
        }
    }
}

/// Where the text ends which starts with a quote at `at`.
fn string_end(text: &[u8], mut at: usize) -> Option<usize> {
    at += 1;
    loop {
        match *text.get(at)? {
            b'"' => return Some(at + 1),
            b'\\' => at += 2,
            _ => at += 1,
        }
    }
}

/// Where the value ends which starts at `at` : what is in it is not read.
fn value_end(text: &[u8], mut at: usize) -> Option<usize> {
    match *text.get(at)? {
        b'"' => string_end(text, at),
        b'{' | b'[' => {
            let mut depth = 0_usize;
            loop {
                match *text.get(at)? {
                    b'"' => {
                        at = string_end(text, at)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(at + 1);
                        }
                    }
                    _ => {}
                }
                at += 1;
            }
        }
        _ => {
            let start = at;
            while text.get(at).is_some_and(|byte| !matches!(byte, b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r')) {
                at += 1;
            }
            (at > start).then_some(at)
        }
    }
}

/// The room taken at once for a frame. A frame says its length in four bytes, and the code of an account can
/// write those to its backend : the room for a longer frame is taken as its bytes come, so that a length which
/// is only said (4 GiB, in four bytes) costs nothing.
const ROOM_AT_ONCE: usize = 1024 * 1024;

/// The next frame, as its bytes. `None` when the other side is gone.
pub async fn read_bytes<R: AsyncRead + Unpin + ?Sized>(reader: &mut R) -> Option<Vec<u8>> {
    let mut length = [0_u8; 4];
    reader.read_exact(&mut length).await.ok()?;
    let length = u32::from_be_bytes(length) as usize;
    let mut message = vec![0_u8; length.min(ROOM_AT_ONCE)];
    reader.read_exact(&mut message).await.ok()?;
    // What is left of a long frame : as much room again as there are bytes already, each time.
    while message.len() < length {
        let read = message.len();
        message.resize(read + (length - read).min(read), 0);
        reader.read_exact(&mut message[read..]).await.ok()?;
    }
    Some(message)
}

/// The object a frame holds, when it holds one.
fn parsed(frame: &[u8]) -> Option<Document> {
    object_of(frame).ok()
}

/// The object a frame holds.
///
/// # Errors
///
/// [`Unread`] when the reader of this server does not take the frame : its bytes are no UTF-8, or its text is no
/// JSON for `am_value::json::parse` (a text which is cut short, an escaped half of a surrogate pair, anything nested
/// deeper than `am_value::json::MAX_DEPTH`).
fn object_of(frame: &[u8]) -> Result<Document, Unread> {
    let unread = |why: &str, at: usize| Unread { why: why.to_owned(), at, start: start_of(frame) };
    let text = std::str::from_utf8(frame).map_err(|error| unread("Bytes which are no UTF-8", error.valid_up_to()))?;
    match am_value::json::parse(text) {
        Ok(Bson::Document(message)) => Ok(message),
        Ok(_) => Err(unread("No object", 0)),
        Err(am_value::json::ParseError::Syntax { message, position }) => Err(unread(message, position)),
        Err(other) => Err(unread(&other.to_string(), 0)),
    }
}

/// A frame of a runner this server can not read ([`object_of`]). The code of an account gets there by itself : a text
/// with half of a surrogate pair in what it returns, a list it nested 600 deep. What is in such a frame is lost ;
/// that it came is not : the run it answers ends with an error, and the call it makes is answered with one.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Unread {
    /// Why the frame was not read, in the words of the reader (`Lone surrogate in string`) : what the code is told.
    /// The same words for the same fault, wherever it stands in a frame.
    why: String,
    /// The byte of the frame the reader stopped at : for the log.
    at: usize,
    /// How the frame starts ([`start_of`]) : for the log.
    start: String,
}

impl Unread {
    /// What the run is answered with : one error, and no part of its request changed.
    fn ran(&self) -> Ran {
        let error =
            bson::doc! { "code": 500, "message": format!("The answer of the code could not be read : {}.", self.why) };
        Ran { req: Document::new(), res: bson::doc! { "errors": [error] }, missing_classes: false, output: None }
    }
}

/// The most bytes of a frame a log shows : what a frame holds belongs to its account, not to the log of the server.
const SHOWN: usize = 160;

/// How a frame starts, for a log : its first bytes as text, and how long it is when that is not all of it.
fn start_of(frame: &[u8]) -> String {
    match frame.get(..SHOWN) {
        Some(start) if frame.len() > SHOWN => format!("{}… ({} bytes)", String::from_utf8_lossy(start), frame.len()),
        _ => String::from_utf8_lossy(frame).into_owned(),
    }
}

/// The next frame, as the object it holds. `None` when the runner is gone.
async fn read_frame(reader: &mut Reader) -> Option<Document> {
    loop {
        let frame = read_bytes(reader).await?;
        trace_in(&frame);
        match parsed(&frame) {
            Some(message) => return Some(message),
            None => tracing::warn!("a frame from a runner which is no object"),
        }
    }
}

/// `g.res` as a runner writes it when its code left nothing in it : of a run which started with `{"errors":[]}`
/// (the hooks of an API), and of one which started with `{}`.
///
/// The names stand in the order the runner of JavaScript writes them. These two texts are all the server knows by
/// heart, for every language : a runner whose writer gives the names another order (sorted, say) never writes
/// them, and its answer is read name by name — the same answer, only slower. Such a runner may write one of the
/// two texts itself when its code left nothing in the answer.
const RES_UNTOUCHED: &[u8] = br#"{"errors":[],"shared":{},"headers":{},"warnings":[],"logs":[]}"#;
const RES_UNTOUCHED_EMPTY: &[u8] = br#"{"shared":{},"headers":{},"errors":[],"warnings":[],"logs":[]}"#;

/// What a runner answered a run with, read member by member : `{"t":"done","id":…,"req":…,"res":…,"plain":…}`, as
/// the runners write it. `None` for any other frame : it is read whole.
///
/// What a plain run answered ([`read_plain_done`]), and what a run which is not plain answered with a list which is
/// kept ([`read_tagged_done`]) : the answer of any other run which is not plain is read whole, as every value of it
/// says what it is.
fn read_by_members(frame: &[u8], keeps_output: bool) -> Option<Ran> {
    let members = members(frame)?;
    let [(b"t", _), (b"id", _), (b"req", req), (b"res", res), (b"plain", plain)] = members.as_slice() else {
        return None;
    };
    match *plain {
        b"true" => read_plain_done(req, res, keeps_output),
        b"false" if keeps_output => read_tagged_done(req, res),
        _ => None,
    }
}

/// What a runner answered a plain run with, from the texts of `req` and `res` ([`read_by_members`]). What most runs
/// answer is known by its text (nothing changed of the request, nothing left in the answer), and is not read letter
/// by letter.
///
/// `keeps_output` : a list which is the `output` of the answer is not read either ([`list_of_output`]) : it comes
/// back as the text it is.
fn read_plain_done(req: &[u8], res: &[u8], keeps_output: bool) -> Option<Ran> {
    // (What is no object is no part of a run : as it is when the frame is read whole.)
    let object = |text: &[u8]| match am_value::json::parse(std::str::from_utf8(text).ok()?) {
        Ok(Bson::Document(read)) => Some(read),
        Ok(_) => Some(Document::new()),
        Err(_) => None,
    };
    let nothing = || Bson::Array(Vec::new());
    let mut output = None;
    let res = match res {
        RES_UNTOUCHED => {
            bson::doc! { "errors": nothing(), "shared": {}, "headers": {}, "warnings": nothing(), "logs": nothing() }
        }
        RES_UNTOUCHED_EMPTY => {
            bson::doc! { "shared": {}, "headers": {}, "errors": nothing(), "warnings": nothing(), "logs": nothing() }
        }
        other => match keeps_output.then(|| list_of_output(other)).flatten() {
            Some((without, list, items)) => {
                output = Some(KeptList { json: list.to_vec(), items, tagged: None });
                object(&without)?
            }
            None => {
                let mut res = object(other)?;
                value::plain_output_bytes(&mut res);
                res
            }
        },
    };
    let req = if req == b"{}" { Document::new() } else { object(req)? };
    Some(Ran { req, res, missing_classes: false, output })
}

/// What a runner answered a run which is not plain with, when the list it answers with is kept
/// ([`Job::keeps_output`]), from the texts of `req` and `res` ([`read_by_members`]) : the list is written from its
/// text as this server writes the values it stands for ([`value::read_text`]), and is not read into them. The rest
/// is read as always. `None` for an answer without such a list, or one which is not sure to be written so : the
/// frame is read whole then.
fn read_tagged_done(req: &[u8], res: &[u8]) -> Option<Ran> {
    let (without, list) = output_of(res, true)?;
    let (json, items) = value::read_text(list)?;
    // (What is no object is no part of a run : as it is when the frame is read whole.)
    let object = |text: &[u8]| match am_value::json::parse(std::str::from_utf8(text).ok()?) {
        Ok(read) => match value::read(read) {
            Bson::Document(read) => Some(read),
            _ => Some(Document::new()),
        },
        Err(_) => None,
    };
    let res = object(&without)?;
    let req = if req == b"{}" { Document::new() } else { object(req)? };
    let output = KeptList { json, items, tagged: Some(list.to_vec()) };
    Some(Ran { req, res, missing_classes: false, output: Some(output) })
}

/// The `output` of an answer (`g.res` as a runner wrote it) when it is a list : the answer with `null` in its place,
/// the JSON of the list, and how many items it holds. The list is read through once, to be sure it is JSON and to
/// count its items : nothing is made of it. `None` for an answer whose output is no list, or no JSON.
fn list_of_output(res: &[u8]) -> Option<(Vec<u8>, &[u8], usize)> {
    let (without, list) = output_of(res, false)?;
    let Items(items) = serde_json::from_slice(list).ok()?;
    Some((without, list, items))
}

/// The `output` of an answer (`g.res` as a runner wrote it) when it is a list : the answer with `null` in its place,
/// and the JSON of the list, as it stands in the answer. `None` for an answer whose output is no list, and for one
/// whose names may be read otherwise than they stand : `output` twice (the reader keeps the last), a name written with
/// `\` (it may be `output` once it is read), and `$am` in the answer of a run which is not plain (`tagged` : the
/// answer would say what it is, and be no answer).
fn output_of(res: &[u8], tagged: bool) -> Option<(Vec<u8>, &[u8])> {
    let members = members(res)?;
    if members.iter().any(|(name, _)| name.contains(&b'\\') || (tagged && *name == b"$am")) {
        return None;
    }
    let mut outputs = members.iter().filter(|(name, _)| *name == b"output").map(|(_, list)| *list);
    let list = outputs.next()?;
    if outputs.next().is_some() || list.first() != Some(&b'[') {
        return None;
    }
    // Where the list stands in the answer : it is a part of it.
    let from = list.as_ptr().addr().checked_sub(res.as_ptr().addr())?;
    let mut without = Vec::with_capacity(res.len() - list.len() + 4);
    without.extend_from_slice(res.get(..from)?);
    without.extend_from_slice(b"null");
    without.extend_from_slice(res.get(from + list.len()..)?);
    Some((without, list))
}

/// How many items a list of JSON holds : the list is read, and nothing is kept of it.
struct Items(usize);

impl<'de> serde::Deserialize<'de> for Items {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Counts;

        impl<'de> serde::de::Visitor<'de> for Counts {
            type Value = Items;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a list")
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut list: A) -> Result<Items, A::Error> {
                let mut items = 0;
                while list.next_element::<serde::de::IgnoredAny>()?.is_some() {
                    items += 1;
                }
                Ok(Items(items))
            }
        }

        deserializer.deserialize_seq(Counts)
    }
}

/// What a runner answered a run with, and whether it ran nothing for want of a piece of code it was named.
///
/// # Errors
///
/// [`Unread`] for a frame the reader of this server does not take : it is no answer at all, and never one which says
/// that the code did nothing.
fn read_done(arrived: Arrived, keeps_output: bool) -> Result<(Ran, bool), Unread> {
    let mut message = match arrived {
        Arrived::Read(message) => message,
        Arrived::Frame(frame) => match read_by_members(&frame, keeps_output) {
            Some(ran) => return Ok((ran, false)),
            None => object_of(&frame)?,
        },
    };
    // What a plain run answers is JSON as it is : nothing in it stands for a value of another kind.
    let plain = message.get_bool("plain").unwrap_or(false);
    let part = |message: &mut Document, name: &str| {
        let part = message.remove(name).map(|part| if plain { part } else { value::read(part) });
        match part {
            Some(Bson::Document(part)) => part,
            _ => Document::new(),
        }
    };
    let missing = message.get_str("missing").ok().map(str::to_owned);
    let mut ran = Ran {
        missing_classes: missing.as_deref() == Some("classes"),
        req: part(&mut message, "req"),
        res: part(&mut message, "res"),
        output: None,
    };
    if plain {
        value::plain_output_bytes(&mut ran.res);
    }
    Ok((ran, missing.as_deref() == Some("code")))
}

fn field(out: &mut Vec<u8>, name: &str, text: &str) {
    out.push(b',');
    write_string(out, name);
    out.push(b':');
    write_string(out, text);
}

/// The frame of a run.
#[cfg(test)]
fn run_message(id: u64, job: &Job) -> Vec<u8> {
    run_message_with(id, job, Form { in_parts: false }, Said::default(), &mut |_| None)
}

/// How the frame of a run is written for its runner.
#[derive(Debug, Clone, Copy, Default)]
struct Form {
    /// The run goes in parts ([`run_in_parts`]) : its runner takes one, and nothing said to send none
    /// ([`Link::in_parts`]).
    in_parts: bool,
}

/// Whether this process was told to send no run in parts (`AM_SANDBOX_PARTS=0`, see [`Hello::parts`]). The
/// environment is read once, when the first link is made : every link of a process sends its runs the same way.
fn parts_are_off() -> bool {
    static OFF: OnceLock<bool> = OnceLock::new();
    *OFF.get_or_init(|| says_off(std::env::var("AM_SANDBOX_PARTS").ok().as_deref()))
}

/// Only `0` turns the runs in parts off : any other value, and none, leaves them to what each runner says.
fn says_off(said: Option<&str>) -> bool {
    said == Some("0")
}

/// What starts the frame of a run in parts, where a frame of JSON starts with `{`.
pub const IN_PARTS: u8 = b'=';
/// What stands before the head of a run in parts : [`IN_PARTS`], and the length of the head as eight hex digits.
const PARTS_HEAD: usize = 9;

/// The members of an object in the order JavaScript lists them : the names which are indexes of a list first, in
/// their order (`am_value::json::write_document` writes a plain object so). What is `undefined` is no member of a
/// plain object.
fn members_of(object: &Document, plain: bool) -> Vec<(&String, &Bson)> {
    let listed = |(_, value): &(&String, &Bson)| !(plain && matches!(value, Bson::Undefined));
    if !plain || !object.keys().any(|key| am_value::json::array_index(key).is_some()) {
        return object.iter().filter(listed).collect();
    }
    let mut indexed: Vec<(u32, &String, &Bson)> =
        object.iter().filter_map(|(key, value)| Some((am_value::json::array_index(key)?, key, value))).collect();
    indexed.sort_unstable_by_key(|(index, _, _)| *index);
    let named = object.iter().filter(|(key, _)| am_value::json::array_index(key).is_none());
    indexed.into_iter().map(|(_, key, value)| (key, value)).chain(named).filter(listed).collect()
}

/// The frame of a run in parts, for a runner which reads one ([`Hello::parts`]) :
///
/// ```text
/// =0000012e{"t":"run","id":7,…,"res":{…},"plain":true,"parts":["body",2,"params",118,…],"output":2418}{}{"apiPath":…}…[…]
/// ```
///
/// [`IN_PARTS`], the length of the head as eight hex digits, the head (what the frame of a run says, without `req`),
/// then the JSON of each part of `g.req`, one after the other : `parts` names them in their order, each with the
/// length of its text in bytes. A runner reads a part when its code does, and holds what the code left of it against
/// the text it came as : a part the code never read is neither read nor written back. `output` of `g.res` goes the
/// same way when it is an object or a list (what an API made, for the hooks which follow it) : `res` says `0` in its
/// place, and `output` is the length of its text, which stands after the parts.
fn run_in_parts(mut head: Vec<u8>, job: &Job, plain: bool, classes: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    let write = |out: &mut Vec<u8>, value: &Bson| {
        if plain { am_value::json::write_bson(out, value) } else { value::write(out, value) }
    };
    let kept_in_all: usize = job.kept.iter().map(|kept| kept.plain.len()).sum();
    let mut texts = Vec::with_capacity(2048 + kept_in_all);
    // `g.res`, without what the API made.
    let output = job.res.get("output").filter(|output| matches!(output, Bson::Document(_) | Bson::Array(_)));
    head.extend_from_slice(br#","res":{"#);
    for (index, (name, value)) in members_of(&job.res, plain).into_iter().enumerate() {
        if index > 0 {
            head.push(b',');
        }
        write_string(&mut head, name);
        head.push(b':');
        if output.is_some() && name == "output" { head.push(b'0') } else { write(&mut head, value) }
    }
    head.push(b'}');
    if plain {
        head.extend_from_slice(br#","plain":true"#);
    }
    classes(&mut head);
    head.extend_from_slice(br#","parts":["#);
    for (index, (name, value)) in members_of(&job.req, plain).into_iter().enumerate() {
        if index > 0 {
            head.push(b',');
        }
        let from = texts.len();
        write_part(&mut texts, job, name, value, plain);
        write_string(&mut head, name);
        head.push(b',');
        head.extend_from_slice((texts.len() - from).to_string().as_bytes());
    }
    head.push(b']');
    if let Some(output) = output {
        let from = texts.len();
        write(&mut texts, output);
        head.extend_from_slice(br#","output":"#);
        head.extend_from_slice((texts.len() - from).to_string().as_bytes());
    }
    head.push(b'}');
    let mut out = Vec::with_capacity(PARTS_HEAD + head.len() + texts.len());
    out.push(IN_PARTS);
    out.extend_from_slice(format!("{:08x}", head.len()).as_bytes());
    out.extend_from_slice(&head);
    out.extend_from_slice(&texts);
    out
}

/// A part of `g.req` of a job : the text which is kept of it ([`crate::Kept`]), or what is written of its value.
fn write_part(out: &mut Vec<u8>, job: &Job, name: &str, value: &Bson, plain: bool) {
    match crate::Kept::of(&job.kept, name) {
        Some(kept) if plain => out.extend_from_slice(kept.plain.as_bytes()),
        Some(kept) => value::write(out, &kept.value),
        None if plain => am_value::json::write_bson(out, value),
        None => value::write(out, value),
    }
}

/// `g.req` of a job as one object : what [`am_value::json::write_document`] (plain) and [`value::write_document`]
/// write of it, with the parts which are kept where they stand.
fn write_req(out: &mut Vec<u8>, job: &Job, plain: bool) {
    if job.kept.is_empty() {
        return if plain {
            am_value::json::write_document(out, &job.req);
        } else {
            value::write_document(out, &job.req);
        };
    }
    let wrapped = !plain && job.req.contains_key("$am");
    if wrapped {
        out.extend_from_slice(br#"{"$am":"w","v":"#);
    }
    out.push(b'{');
    for (index, (name, value)) in members_of(&job.req, plain).into_iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        write_string(out, name);
        out.push(b':');
        write_part(out, job, name, value, plain);
    }
    out.push(b'}');
    if wrapped {
        out.push(b'}');
    }
}

/// What the frame of a run says besides its job.
#[derive(Debug, Clone, Copy, Default)]
struct Said<'a> {
    /// The agent of the runner answers the calls of the code itself, for code of this category.
    category: Option<&'a str>,
    /// The answers the code runs for ([`Calls::for_answers`]), for that agent : no runner reads it.
    for_answers: Option<&'a str>,
    /// What is known of the tables these answers are made of ([`Calls::made_of`]), for that agent too.
    made_of: Option<&'a Bson>,
    /// Nobody keeps what the code logs : the runner keeps none of it.
    quiet: bool,
}

/// The frame of a run. `named` gives the number a piece of code goes by, and whether it goes with it for the first
/// time : nothing for a runner which keeps no code.
fn run_message_with(
    id: u64,
    job: &Job,
    form: Form,
    said: Said<'_>,
    named: &mut dyn FnMut(&Code) -> Option<(u32, bool)>,
) -> Vec<u8> {
    let mut out = format!(r#"{{"t":"run","id":{id}"#).into_bytes();
    field(&mut out, "admin", &job.admin);
    field(&mut out, "adminPath", &job.admin_path);
    if let Some(category) = said.category {
        field(&mut out, "category", category);
    }
    if let Some(ids) = said.for_answers {
        field(&mut out, "forAnswers", ids);
    }
    if let Some(made_of) = said.made_of {
        out.extend_from_slice(br#","madeOf":"#);
        am_value::json::write_bson(&mut out, made_of);
    }
    if said.quiet {
        out.extend_from_slice(br#","quiet":true"#);
    }
    out.extend_from_slice(br#","codes":["#);
    for (index, code) in job.codes.iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        write_code(&mut out, code, named(code));
    }
    out.push(b']');
    // The utility classes of the account, and the name of the state they are in.
    let classes = |out: &mut Vec<u8>| {
        if let Some(classes) = &job.classes {
            out.extend_from_slice(br#","classes":["#);
            for (index, class) in classes.iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                value::write_document(out, class);
            }
            out.push(b']');
        }
        if let Some(version) = &job.classes_version {
            field(out, "classesVersion", version);
        }
    };
    if form.in_parts {
        return run_in_parts(out, job, job.plain, classes);
    }
    out.extend_from_slice(br#","req":"#);
    if job.plain {
        write_req(&mut out, job, true);
        out.extend_from_slice(br#","res":"#);
        am_value::json::write_document(&mut out, &job.res);
        out.extend_from_slice(br#","plain":true"#);
    } else {
        write_req(&mut out, job, false);
        out.extend_from_slice(br#","res":"#);
        value::write_document(&mut out, &job.res);
    }
    classes(&mut out);
    out.push(b'}');
    out
}

/// A piece of code of a run. `named` : the number the runner keeps it under, and whether the code goes with it.
fn write_code(out: &mut Vec<u8>, code: &Code, named: Option<(u32, bool)>) {
    let whole = match named {
        Some((number, first)) => {
            out.extend_from_slice(format!(r#"{{"ref":{number}"#).as_bytes());
            first
        }
        None => {
            out.push(b'{');
            true
        }
    };
    if whole {
        if named.is_some() {
            out.push(b',');
        }
        out.extend_from_slice(br#""code":"#);
        write_string(out, &code.code);
    }
    field(out, "apiCategory", &code.api_category);
    for (name, text) in [
        ("codeHash", code.hash.as_deref()),
        ("codeSourceMap", code.source_map.as_deref()),
        ("codeType", code.kind.as_deref()),
        ("codeName", code.name.as_deref()),
        ("sourceFile", code.source_file.as_deref()),
    ] {
        // The source map goes with the code, and stays with it : the runners keep the text and the map of the code they
        // are sent with its number, nothing else.
        if name == "codeSourceMap" && !whole {
            continue;
        }
        if let Some(text) = text {
            field(out, name, text);
        }
    }
    if code.do_not_return_on_output {
        out.extend_from_slice(br#","doNotReturnOnOutput":true"#);
    }
    out.push(b'}');
}

/// The frame of the answer of a call.
fn result_message(id: u64, called: &Called) -> Vec<u8> {
    let mut out = format!(r#"{{"t":"result","id":{id}"#).into_bytes();
    write_called(&mut out, called);
    out.push(b'}');
    out
}

/// The answer of a call as the runners read it, without the braces around it : `,"ok":true,"value":…,"logs":[…]`.
pub fn write_called(out: &mut Vec<u8>, called: &Called) {
    match &called.outcome {
        Ok(given) => {
            out.extend_from_slice(br#","ok":true,"value":"#);
            match &called.written {
                // Written already : it goes as it is. So does plain JSON : what it holds is what it holds in the form
                // which keeps the kinds of the values too.
                Some(written) => out.extend_from_slice(&written.json),
                None => value::write(out, given),
            }
        }
        Err(errors) => {
            out.extend_from_slice(br#","ok":false,"errors":"#);
            value::write(out, &Bson::Array(errors.clone()));
        }
    }
    out.extend_from_slice(br#","logs":["#);
    for (index, log) in called.logs.iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        write_string(out, log);
    }
    out.push(b']');
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    #[test]
    fn a_runner_which_ended_at_once_is_said_with_how_it_ended_and_its_last_words() {
        // The log of a container whose runner of Node.js did not find its file : the agent writes what the runner
        // printed after the name of its runtime, beside what it says itself.
        let log = "Sandbox listening on 0.0.0.0:4632\n\
                   [bun] not this one\n\
                   [node] node:internal/modules/cjs/loader:1228\n\
                   [node]   throw err;\n\
                   [node] \n\
                   [node] Error: Cannot find module '/opt/am/runners/node\\runner.js'\n";
        let said = runner_lines(log, "node");
        assert_eq!(
            said,
            [
                "node:internal/modules/cjs/loader:1228",
                "  throw err;",
                r"Error: Cannot find module '/opt/am/runners/node\runner.js'"
            ]
        );
        let error = ended_with(Some("exit code 1"), &said);
        assert!(!ended_at_once(&error), "a said end is no bare one any more");
        let Error::Start(message) = error else { panic!("a start which failed : {error:?}") };
        assert!(
            message.starts_with("the runner ended before it said what it is (exit code 1) : node:internal"),
            "{message}"
        );
        assert!(message.ends_with("Cannot find module '/opt/am/runners/node\\runner.js'"), "{message}");
        // Nothing known of its end : the words of before, as they were.
        assert!(ended_at_once(&ended_with(None, &[])));
        assert!(runner_lines("Sandbox listening on 0.0.0.0:4632\n", "node").is_empty());
    }

    #[test]
    fn the_last_words_of_a_runner_are_its_last_lines_cut_to_a_message() {
        let many: Vec<String> = (1..=40).map(|line| format!("line {line}")).collect();
        let kept = last_words(many.iter().map(String::as_str));
        assert_eq!(kept.len(), LAST_WORDS);
        assert_eq!(kept.first().map(String::as_str), Some("line 31"), "the end of a trace says why");
        assert_eq!(kept.last().map(String::as_str), Some("line 40"));
        // A long line is cut on the border of a character ; all of them stay below the most a message carries.
        let long = "é".repeat(LONGEST_LINE);
        let kept = last_words(std::iter::repeat_n(long.as_str(), 30));
        assert!(kept.iter().all(|line| line.len() <= LONGEST_LINE && line.chars().all(|letter| letter == 'é')));
        assert!(kept.iter().map(String::len).sum::<usize>() <= MOST_WORDS);
    }

    #[test]
    fn a_run_is_written_as_the_runner_reads_it() {
        let job = Job {
            admin: "608ea15e890e0c4d20101a4d".to_owned(),
            admin_path: "test".to_owned(),
            codes: vec![
                Code { api_category: "INSTANCES".to_owned(), code: "a \"b\"".into(), ..Code::default() },
                Code {
                    api_category: "CUSTOM_APIS".to_owned(),
                    code: "c".into(),
                    hash: Some("-12".to_owned()),
                    kind: Some("post_hook".to_owned()),
                    name: Some("after".to_owned()),
                    do_not_return_on_output: true,
                    ..Code::default()
                },
            ],
            req: doc! { "body": { "at": bson::DateTime::from_millis(5) } },
            res: doc! { "logs": [] },
            classes: Some(vec![doc! { "name": "Tax", "folderPath": "utils/" }]),
            classes_version: Some("1:7".to_owned()),
            plain: false,
            kept: Vec::new(),
            keeps_output: false,
        };
        assert_eq!(
            String::from_utf8(run_message(7, &job)).unwrap_or_default(),
            concat!(
                r#"{"t":"run","id":7,"admin":"608ea15e890e0c4d20101a4d","adminPath":"test","codes":["#,
                r#"{"code":"a \"b\"","apiCategory":"INSTANCES"},"#,
                r#"{"code":"c","apiCategory":"CUSTOM_APIS","codeHash":"-12","codeType":"post_hook","codeName":"after","doNotReturnOnOutput":true}],"#,
                r#""req":{"body":{"at":{"$am":"d","v":5}}},"res":{"logs":[]},"#,
                r#""classes":[{"name":"Tax","folderPath":"utils/"}],"classesVersion":"1:7"}"#
            )
        );
    }

    /// The agent of a runner is told which answers the code runs for, beside the category it answers the calls of the code
    /// for : near the start of the frame, where it looks ([`Calls::for_answers`]).
    #[test]
    fn a_run_says_which_answers_it_is_for() {
        let job = Job { admin: "a".to_owned(), admin_path: "p".to_owned(), plain: true, ..Job::default() };
        let written = |form: Form, for_answers: Option<&str>| {
            let said = Said { category: Some("CUSTOM_APIS"), for_answers, made_of: None, quiet: true };
            String::from_utf8(run_message_with(1, &job, form, said, &mut |_| None)).expect("text")
        };
        for in_parts in [false, true] {
            let form = Form { in_parts };
            let told = written(form, Some("0a1b 2c3d"));
            assert!(told.contains(r#","category":"CUSTOM_APIS","forAnswers":"0a1b 2c3d","quiet":true"#), "{told}");
            assert!(told.find("forAnswers").is_some_and(|at| at < 256), "{told}");
            // Without answers a frame is what it was before.
            let untold = written(form, None);
            assert!(untold.contains(r#","category":"CUSTOM_APIS","quiet":true"#), "{untold}");
        }
    }

    /// Calls of code which runs for an answer that is to be kept.
    #[derive(Default)]
    struct ForAnAnswer {
        known: Option<Bson>,
        read: Mutex<Vec<Bson>>,
    }

    impl Calls for ForAnAnswer {
        fn call<'a>(
            &'a self,
            _api: &'a str,
            _args: Vec<Bson>,
            _there: Arc<dyn There>,
        ) -> futures_util::future::BoxFuture<'a, Called> {
            Box::pin(async { Called::refused("nothing is asked") })
        }

        fn category(&self) -> Option<&str> {
            Some("CUSTOM_APIS")
        }

        fn made_of(&self) -> Option<Bson> {
            self.known.clone()
        }

        fn read_there(&self, noted: &Bson) {
            self.read.lock().push(noted.clone());
        }
    }

    /// The agent of a runner is told what is known of the tables an answer is made of, and says which ones it read for it
    /// before the run is over : who started the run hears it before the run ends for it.
    #[tokio::test]
    async fn what_the_agent_of_a_runner_reads_for_an_answer_is_heard_before_its_run_ends() {
        let read = bson::bson!([["hash", "db:notes", "10.a 1", "db:orders", "9.b 0"]]);
        let job = Job { admin: "a".to_owned(), res: doc! { "errors": [] }, plain: true, ..Job::default() };
        for known in [None, Some(bson::bson!([])), Some(bson::bson!([["hash", "db:orders", "9.b 0"]]))] {
            let (link, (mut reads, mut writes)) = link_to(WITH_PARTS).await;
            link.native.store(true, Ordering::Release);
            let calls = Arc::new(ForAnAnswer { known: known.clone(), ..ForAnAnswer::default() });
            let given = Arc::clone(&calls) as Arc<dyn Calls>;
            let answers = async {
                let frame = said(&mut reads).await;
                let run = run_of(&frame);
                let noted = format!(r#"{{"t":"noted","id":{run},"madeOf":{}}}"#, am_value::json::to_string(&read));
                // (What a runner says of a run nobody waits for goes nowhere.)
                let of_none = noted.replacen(&format!(r#""id":{run}"#), r#""id":999"#, 1);
                for said in [of_none, noted, done(run)] {
                    writes.write_all(&framed(said.as_bytes())).await.expect("written");
                }
                String::from_utf8(frame).expect("text")
            };
            let (ran, frame) = tokio::join!(link.run(&job, given, Some(Duration::from_secs(5))), answers);
            assert!(ran.is_ok(), "{ran:?}");
            assert_eq!(*calls.read.lock(), std::slice::from_ref(&read), "heard once, before the run ended");
            match &known {
                Some(known) => {
                    let told = format!(r#","category":"CUSTOM_APIS","madeOf":{}"#, am_value::json::to_string(known));
                    assert!(frame.contains(&told), "{frame}");
                }
                None => assert!(!frame.contains("madeOf"), "{frame}"),
            }
        }
    }

    /// The last frame of a run whose code did nothing.
    fn done(run: u64) -> String {
        format!(r#"{{"t":"done","id":{run},"req":{{}},"res":{{"errors":[]}},"plain":true}}"#)
    }

    /// Calls of code which can leave a transaction open in the agent of its runner.
    #[derive(Default)]
    struct LeavesOpen(Mutex<Vec<(u64, Arc<dyn There>)>>);

    impl Calls for LeavesOpen {
        fn call<'a>(
            &'a self,
            _api: &'a str,
            _args: Vec<Bson>,
            _there: Arc<dyn There>,
        ) -> futures_util::future::BoxFuture<'a, Called> {
            Box::pin(async { Called::refused("nothing is asked") })
        }

        fn left_open_there(&self, run: u64, there: Arc<dyn There>) {
            self.0.lock().push((run, there));
        }
    }

    /// The agent of a runner says that code left a transaction open there before the run is over, and is told once the request
    /// is over the code ran for : long after its run, when others ran there meanwhile.
    #[tokio::test]
    async fn what_code_left_open_in_the_agent_of_a_runner_is_told_to_be_over_once_its_request_is() {
        let job = Job { admin: "a".to_owned(), res: doc! { "errors": [] }, plain: true, ..Job::default() };
        let (link, (mut reads, mut writes)) = link_to(WITH_PARTS).await;
        link.native.store(true, Ordering::Release);
        let mut left = Vec::new();
        for leaves_open in [true, false, true] {
            let calls = Arc::new(LeavesOpen::default());
            let given = Arc::clone(&calls) as Arc<dyn Calls>;
            let answers = async {
                let run = run_of(&said(&mut reads).await);
                let open = |run: u64| format!(r#"{{"t":"open","id":{run}}}"#);
                // (What a runner says of a run nobody waits for goes nowhere.)
                let frames = [Some(open(999)), leaves_open.then(|| open(run)), Some(done(run))];
                for said in frames.into_iter().flatten() {
                    writes.write_all(&framed(said.as_bytes())).await.expect("written");
                }
                run
            };
            let (ran, run) = tokio::join!(link.run(&job, given, Some(Duration::from_secs(5))), answers);
            assert!(ran.is_ok(), "{ran:?}");
            let heard = std::mem::take(&mut *calls.0.lock());
            let of: Vec<u64> = heard.iter().map(|(run, _)| *run).collect();
            assert_eq!(of, if leaves_open { vec![run] } else { Vec::new() }, "heard once, before the run ended");
            left.extend(heard);
        }
        for (run, there) in left {
            there.is_over(run);
            let told = String::from_utf8(said(&mut reads).await).expect("text");
            assert_eq!(told, format!(r#"{{"t":"over","id":{run}}}"#));
        }
    }

    #[test]
    fn a_piece_of_code_goes_once_and_is_its_number_from_then_on() {
        let code = |text: &str, map: Option<&str>| Code {
            api_category: "CUSTOM_APIS".to_owned(),
            code: text.into(),
            hash: Some("7".to_owned()),
            source_map: map.map(Into::into),
            ..Code::default()
        };
        let job = |codes: Vec<Code>| Job { admin: "a".to_owned(), codes, ..Job::default() };
        let mut sent = Sent::default();
        let mut frame = |job: &Job, category: Option<&str>| {
            let admin = job.admin.clone();
            let said = Said { category, for_answers: None, made_of: None, quiet: category.is_some() };
            String::from_utf8(run_message_with(1, job, Form::default(), said, &mut |code| {
                Some(sent.number(&admin, code))
            }))
            .unwrap_or_default()
        };
        // The first time with its text and its source map, then by its number alone : what tells a piece from the
        // others (its hash, its category) goes every time.
        let first = frame(&job(vec![code("x", Some("{}")), code("y", None)]), None);
        assert!(first.contains(r#""codes":[{"ref":1,"code":"x","apiCategory":"CUSTOM_APIS","codeHash":"7","codeSourceMap":"{}"},{"ref":2,"code":"y","apiCategory":"CUSTOM_APIS","codeHash":"7"}]"#), "{first}");
        let again = frame(&job(vec![code("x", Some("{}"))]), Some("CUSTOM_APIS"));
        assert!(again.contains(r#""category":"CUSTOM_APIS","quiet":true,"codes":[{"ref":1,"apiCategory":"CUSTOM_APIS","codeHash":"7"}]"#), "{again}");
        // The same text with another source map, or of another account, is another piece.
        assert!(frame(&job(vec![code("x", None)]), None).contains(r#"{"ref":3,"code":"x""#));
        let other = Job { admin: "b".to_owned(), ..job(vec![code("x", Some("{}"))]) };
        assert!(frame(&other, None).contains(r#"{"ref":4,"code":"x""#));
        // A link which starts over names every piece anew.
        sent.forget();
        let y = code("y", None);
        assert_eq!(sent.number("a", &y), (5, true));
        assert_eq!(sent.number("a", &y), (5, false));
    }

    /// Code can be long, and goes with every call of its API : a link keeps no copy of it, and knows it again by the text
    /// it is.
    #[test]
    fn a_link_keeps_the_very_text_of_a_piece_of_code() {
        let long = |last: &str| Text::from(format!("{}{last}", "// a line of a long API\n".repeat(5000)));
        let code = Code { code: long("one"), source_map: Some(long("its map")), ..Code::default() };
        let mut sent = Sent::default();
        assert_eq!(sent.number("a", &code), (1, true));
        {
            let kept = sent.known.values().flatten().next().expect("kept");
            assert!(kept.code.is(&code.code), "no copy of the code");
            assert!(kept.map.as_ref().zip(code.source_map.as_ref()).is_some_and(|(kept, map)| kept.is(map)));
        }
        // The same API read anew : its code is the text which is there already.
        let read_anew = Code { code: long("one"), source_map: Some(long("its map")), ..Code::default() };
        assert!(read_anew.code.is(&code.code));
        assert_eq!(sent.number("a", &read_anew), (1, false));
        // One letter which changed is another piece, in the code as in its map.
        assert_eq!(sent.number("a", &Code { code: long("two"), ..code.clone() }), (2, true));
        assert_eq!(sent.number("a", &Code { source_map: Some(long("another map")), ..code.clone() }), (3, true));
        assert_eq!(sent.number("a", &code), (1, false));
    }

    #[test]
    fn the_answer_of_a_call_is_written_as_the_runner_reads_it() {
        let given =
            Called { outcome: Ok(Bson::Undefined), logs: vec!["a".to_owned(), "b\n".to_owned()], written: None };
        assert_eq!(
            String::from_utf8(result_message(3, &given)).unwrap_or_default(),
            r#"{"t":"result","id":3,"ok":true,"value":{"$am":"u"},"logs":["a","b\n"]}"#
        );
        let thrown =
            Called { outcome: Err(vec![Bson::Document(doc! { "code": 400 })]), logs: Vec::new(), written: None };
        assert_eq!(
            String::from_utf8(result_message(4, &thrown)).unwrap_or_default(),
            r#"{"t":"result","id":4,"ok":false,"errors":[{"code":400}],"logs":[]}"#
        );
        // Rows written already go as they are.
        let rows = Called {
            outcome: Ok(Bson::Null),
            logs: Vec::new(),
            written: Some(crate::Written::tagged(br#"[{"a":{"$am":"u"}}]"#.to_vec())),
        };
        assert_eq!(
            String::from_utf8(result_message(5, &rows)).unwrap_or_default(),
            r#"{"t":"result","id":5,"ok":true,"value":[{"a":{"$am":"u"}}],"logs":[]}"#
        );
        // So do rows written as plain JSON : what they hold is what they hold in the other form too.
        let plain = Called {
            outcome: Ok(Bson::Null),
            logs: Vec::new(),
            written: Some(crate::Written { json: br#"[{"a":"1970-01-01T00:00:00.005Z"}]"#.to_vec(), plain: true }),
        };
        assert_eq!(
            String::from_utf8(result_message(2, &plain)).unwrap_or_default(),
            r#"{"t":"result","id":2,"ok":true,"value":[{"a":"1970-01-01T00:00:00.005Z"}],"logs":[]}"#
        );
        assert_eq!(
            String::from_utf8(result_message(4, &thrown)).unwrap_or_default(),
            r#"{"t":"result","id":4,"ok":false,"errors":[{"code":400}],"logs":[]}"#
        );
    }

    /// What a frame the server reads answered a run with.
    fn read(arrived: Arrived, keeps_output: bool) -> (Ran, bool) {
        read_done(arrived, keeps_output).unwrap_or_else(|unread| panic!("{unread:?}"))
    }

    /// The head and the texts of a run in parts.
    fn in_parts(job: &Job) -> (Document, String) {
        let frame =
            run_message_with(7, job, Form { in_parts: true }, Said { quiet: true, ..Said::default() }, &mut |_| None);
        let text = String::from_utf8(frame).expect("text");
        assert_eq!(text.as_bytes()[0], IN_PARTS);
        let head_length = usize::from_str_radix(&text[1..PARTS_HEAD], 16).expect("the length of the head");
        let (head, texts) = text[PARTS_HEAD..].split_at(head_length);
        let Ok(Bson::Document(head)) = am_value::json::parse(head) else { panic!("{head}") };
        (head, texts.to_owned())
    }

    #[test]
    fn a_run_in_parts_is_its_head_and_the_texts_of_the_parts_of_its_request() {
        let job = Job {
            admin: "a".to_owned(),
            admin_path: "p".to_owned(),
            codes: vec![Code { api_category: "INSTANCES".to_owned(), code: "c".into(), ..Code::default() }],
            req: doc! { "body": {}, "query": { "find": { "a": 1 } }, "none": Bson::Undefined, "requestId": "r", "at": bson::DateTime::from_millis(5), "7": "seven" },
            res: doc! { "errors": [], "output": [{ "n": 1 }] },
            plain: true,
            classes_version: Some("1:2".to_owned()),
            ..Job::default()
        };
        let (head, texts) = in_parts(&job);
        // What a run says, without its request : the parts are named with the length of the text of each, in the order
        // JavaScript lists the names of an object (what is `undefined` is no part of a plain request).
        let said = |name: &str| head.get(name).cloned();
        assert_eq!(
            (said("t"), said("id"), said("admin"), said("adminPath")),
            (Some("run".into()), Some(Bson::Int32(7)), Some("a".into()), Some("p".into()))
        );
        assert_eq!(
            (said("quiet"), said("plain"), said("classesVersion")),
            (Some(true.into()), Some(true.into()), Some("1:2".into()))
        );
        assert!(!head.contains_key("req"));
        assert_eq!(
            head.get_array("parts").ok(),
            Some(&vec![
                "7".into(),
                7.into(),
                "body".into(),
                2.into(),
                "query".into(),
                16.into(),
                "requestId".into(),
                3.into(),
                "at".into(),
                26.into()
            ])
        );
        // What the API made stands after the parts, and `res` says `0` in its place.
        assert_eq!(head.get_document("res").ok(), Some(&doc! { "errors": [], "output": 0 }));
        assert_eq!(head.get("output"), Some(&Bson::Int32(9)));
        assert_eq!(texts, r#""seven"{}{"find":{"a":1}}"r""1970-01-01T00:00:00.005Z"[{"n":1}]"#);

        // An output which is no object and no list stays where it is.
        let small = Job { res: doc! { "errors": [], "output": 5 }, ..job.clone() };
        let (head, texts) = in_parts(&small);
        assert_eq!(head.get_document("res").ok(), Some(&doc! { "errors": [], "output": 5 }));
        assert!(!head.contains_key("output"));
        assert_eq!(texts, r#""seven"{}{"find":{"a":1}}"r""1970-01-01T00:00:00.005Z""#);

        // A run which is not plain : every value says what it is, and nothing is left out.
        let as_is = Job {
            plain: false,
            req: doc! { "at": bson::DateTime::from_millis(5), "none": Bson::Undefined },
            res: Document::new(),
            ..job
        };
        let (head, texts) = in_parts(&as_is);
        assert!(!head.contains_key("plain"));
        assert_eq!(head.get_array("parts").ok(), Some(&vec!["at".into(), 17.into(), "none".into(), 11.into()]));
        assert_eq!(texts, r#"{"$am":"d","v":5}{"$am":"u"}"#);
    }

    #[test]
    fn a_kept_part_of_a_request_is_written_as_the_part_itself() {
        let caller = bson::bson!({ "_id": bson::oid::ObjectId::from_bytes([1; 12]), "at": bson::DateTime::from_millis(5), "groupsDB": [{ "name": "all" }] });
        let whole = Job {
            admin: "a".to_owned(),
            req: doc! { "body": {}, "apiUser": caller.clone(), "stopExecutionOnReturn": true },
            ..Job::default()
        };
        let kept = Job {
            req: doc! { "body": {}, "apiUser": Bson::Null, "stopExecutionOnReturn": true },
            kept: vec![crate::Kept::new("apiUser", caller.clone())],
            ..whole.clone()
        };
        assert_eq!(
            &*kept.kept[0].plain,
            r#"{"_id":"010101010101010101010101","at":"1970-01-01T00:00:00.005Z","groupsDB":[{"name":"all"}]}"#
        );
        // However a run is written, it says what the request with the part in it says.
        for in_parts in [false, true] {
            for plain in [false, true] {
                let form = Form { in_parts };
                let (whole, kept) = (Job { plain, ..whole.clone() }, Job { plain, ..kept.clone() });
                let written = |job: &Job| {
                    String::from_utf8(run_message_with(1, job, form, Said::default(), &mut |_| None))
                        .unwrap_or_default()
                };
                assert_eq!(written(&kept), written(&whole), "{form:?} {plain}");
                assert!(written(&kept).contains("groupsDB"));
            }
        }
        // A request which is an object with `$am` among its names is wrapped, with its kept parts as well.
        let wrapped = |req: Document, kept: Vec<crate::Kept>| {
            String::from_utf8(run_message(1, &Job { req, kept, ..Job::default() })).unwrap_or_default()
        };
        assert_eq!(
            wrapped(doc! { "$am": 1, "apiUser": Bson::Null }, vec![crate::Kept::new("apiUser", caller.clone())]),
            wrapped(doc! { "$am": 1, "apiUser": caller }, Vec::new())
        );
        // Who needs the request whole puts the parts where they stand.
        let mut filled = kept;
        crate::Kept::fill(&mut filled.kept, &mut filled.req);
        assert_eq!((filled.req, filled.kept.len()), (whole.req, 0));
    }

    #[test]
    fn what_a_plain_run_answered_is_read_the_same_member_by_member() {
        let untouched = r#"{"errors":[],"shared":{},"headers":{},"warnings":[],"logs":[]}"#;
        let untouched_empty = r#"{"shared":{},"headers":{},"errors":[],"warnings":[],"logs":[]}"#;
        let frames = [
            format!(r#"{{"t":"done","id":7,"req":{{}},"res":{untouched},"plain":true}}"#),
            format!(r#"{{"t":"done","id":7,"req":{{}},"res":{untouched_empty},"plain":true}}"#),
            format!(r#"{{"t":"done","id":123456,"req":{{"query":{{"find":{{"$and":[{{}},{{"a":"b \" }}"}}]}},"limit":100000000000000}}}},"res":{untouched},"plain":true}}"#),
            r#"{"t":"done","id":7,"req":{"body":null,"n":1.5},"res":{"errors":[{"message":"no","code":400}],"output":[{"a":1}],"shared":{},"headers":{"x":"y"},"warnings":[],"logs":["l"],"isReturnByUser":true},"plain":true}"#.to_owned(),
            // What is no object is no part of a run.
            r#"{"t":"done","id":7,"req":null,"res":5,"plain":true}"#.to_owned(),
        ];
        for frame in &frames {
            let whole = read(Arrived::Read(parsed(frame.as_bytes()).expect("a frame")), false);
            let by_member = read_by_members(frame.as_bytes(), false).unwrap_or_else(|| panic!("{frame}"));
            assert_eq!((by_member.clone(), false), whole, "{frame}");
            // The names stand in the order they were written in.
            assert_eq!(by_member.res.keys().collect::<Vec<_>>(), whole.0.res.keys().collect::<Vec<_>>(), "{frame}");
            assert_eq!(read(Arrived::Frame(frame.clone().into_bytes()), false), whole, "{frame}");
        }
        // Any other frame is read whole : a run which is not plain, one which ran nothing, members in another order.
        for frame in [
            r#"{"t":"done","id":7,"req":{},"res":{"at":{"$am":"d","v":5}},"plain":false}"#,
            r#"{"t":"done","id":7,"req":{},"res":{}}"#,
            r#"{"t":"done","id":7,"missing":"classes"}"#,
            r#"{"t":"done","id":7,"missing":"code"}"#,
            r#"{"id":7,"t":"done","req":{},"res":{},"plain":true}"#,
            r#"{"t":"done","id":7,"req":{,"res":{},"plain":true}"#,
        ] {
            assert_eq!(read_by_members(frame.as_bytes(), false), None, "{frame}");
            assert_eq!(read_by_members(frame.as_bytes(), true), None, "{frame}");
        }
        let (ran, missing_code) = read(Arrived::Frame(br#"{"t":"done","id":7,"missing":"classes"}"#.to_vec()), true);
        assert!(ran.missing_classes && !missing_code);
        assert!(read(Arrived::Frame(br#"{"t":"done","id":7,"missing":"code"}"#.to_vec()), true).1);
        let (ran, _) = read(
            Arrived::Frame(br#"{"t":"done","id":7,"req":{},"res":{"at":{"$am":"d","v":5}},"plain":false}"#.to_vec()),
            true,
        );
        assert_eq!(ran.res, doc! { "at": bson::DateTime::from_millis(5) });
    }

    #[test]
    fn bytes_a_plain_run_answers_with_are_bytes() {
        // `g.res.output` of bytes, as every runner of plain JSON writes it : in the form of a run which is not plain.
        let frame = r#"{"t":"done","id":7,"req":{},"res":{"output":{"$am":"b","v":"iVAA/w=="},"contentType":"image/png","isReturnByUser":true},"plain":true}"#;
        let bytes = Bson::Binary(bson::Binary {
            subtype: bson::spec::BinarySubtype::Generic,
            bytes: vec![0x89, 0x50, 0, 0xff],
        });
        let whole = read(Arrived::Read(parsed(frame.as_bytes()).expect("a frame")), false);
        assert_eq!(whole.0.res, doc! { "output": bytes.clone(), "contentType": "image/png", "isReturnByUser": true });
        assert_eq!(read_by_members(frame.as_bytes(), false), Some(whole.0.clone()));
        assert_eq!(read(Arrived::Frame(frame.as_bytes().to_vec()), true), whole);
        // Only there, and only in that form : anything else is what it says.
        for res in [
            r#"{"output":{"file":{"$am":"b","v":"iVAA/w=="}}}"#,
            r#"{"output":[{"$am":"b","v":"iVAA/w=="}]}"#,
            r#"{"output":{"$am":"b","v":"iVAA/w==","more":1}}"#,
            r#"{"output":{"$am":"b","v":5}}"#,
            r#"{"output":{"$am":"b","v":"not base64 !"}}"#,
            r#"{"output":{"$am":"d","v":5}}"#,
            r#"{"output":"iVAA/w=="}"#,
            r#"{"shared":{"$am":"b","v":"iVAA/w=="}}"#,
        ] {
            let frame = format!(r#"{{"t":"done","id":7,"req":{{}},"res":{res},"plain":true}}"#);
            let Ok(Bson::Document(said)) = am_value::json::parse(res) else { panic!("{res}") };
            assert_eq!(read(Arrived::Frame(frame.into_bytes()), false).0.res, said, "{res}");
        }
        // A run which is not plain : its runner tags every value, deeper down too.
        let tagged =
            r#"{"t":"done","id":7,"req":{},"res":{"output":{"file":{"$am":"b","v":"iVAA/w=="}}},"plain":false}"#;
        let (ran, _) = read(Arrived::Frame(tagged.as_bytes().to_vec()), false);
        assert_eq!(ran.res.get_document("output").ok().and_then(|output| output.get("file")), Some(&bytes));
    }

    #[test]
    fn a_list_a_run_answered_with_comes_back_as_the_text_it_is_when_it_is_kept_so() {
        let done = |res: &str| format!(r#"{{"t":"done","id":7,"req":{{}},"res":{res},"plain":true}}"#).into_bytes();
        let rows = r#"[{"_id":"60ae24c8c37cd955cc144162","name":"a ] \" b","n":[1,[2,3]],"at":"2020-01-02T03:04:05.678Z"},{"x":1e21},null,"text"]"#;
        let res = format!(
            r#"{{"output":{rows},"shared":{{}},"headers":{{}},"errors":[],"warnings":[],"logs":["l"],"isReturnByUser":true}}"#
        );
        // Read as always, the list is values.
        let (whole, _) = read(Arrived::Frame(done(&res)), false);
        assert_eq!(whole.output, None);
        assert_eq!(whole.res.get_array("output").map(Vec::len).ok(), Some(4));
        // Kept as it is : the text the runner wrote, with the number of its items, and `null` in its place.
        let (kept, missing_code) = read(Arrived::Frame(done(&res)), true);
        assert_eq!(kept.output, Some(KeptList { json: rows.as_bytes().to_vec(), items: 4, tagged: None }));
        assert!(!missing_code && !kept.missing_classes);
        let mut expected = whole.res.clone();
        expected.insert("output", Bson::Null);
        assert_eq!(kept.res, expected);
        assert_eq!(kept.res.keys().collect::<Vec<_>>(), whole.res.keys().collect::<Vec<_>>());
        // A list without items is one as well.
        let (empty, _) = read(Arrived::Frame(done(r#"{"output":[],"errors":[]}"#)), true);
        let nothing = KeptList { json: b"[]".to_vec(), items: 0, tagged: None };
        assert_eq!((empty.output, empty.res), (Some(nothing), doc! { "output": Bson::Null, "errors": [] }));
        // What is no list comes back as always : an object, a text, nothing ; and an answer nothing was left in.
        for res in [
            r#"{"output":{"rows":[1]},"errors":[]}"#,
            r#"{"output":"[1]","errors":[]}"#,
            r#"{"output":5}"#,
            r#"{"errors":[]}"#,
            r#"{"errors":[],"shared":{},"headers":{},"warnings":[],"logs":[]}"#,
        ] {
            let kept = read(Arrived::Frame(done(res)), true);
            assert_eq!(kept.0.output, None, "{res}");
            assert_eq!(kept, read(Arrived::Frame(done(res)), false), "{res}");
        }
        // A list which is no JSON is not handed on as one : its frame is none either, and is no answer.
        let broken = read_done(Arrived::Frame(done(r#"{"output":[1,,2],"errors":[]}"#)), true);
        assert_eq!(broken.map_err(|unread| (unread.why, unread.at)), Err(("Unexpected token".to_owned(), 47)));
        assert_eq!(list_of_output(br#"{"output":[1,NaN]}"#), None);
        assert_eq!(
            list_of_output(br#"{"output":[1,2]}"#).map(|(without, list, items)| (without, list.to_vec(), items)),
            Some((br#"{"output":null}"#.to_vec(), b"[1,2]".to_vec(), 2))
        );
    }

    #[test]
    fn a_list_a_run_which_is_not_plain_answered_with_is_written_from_its_text_when_it_is_kept_so() {
        let done = |req: &str, res: &str| {
            format!(r#"{{"t":"done","id":7,"req":{req},"res":{res},"plain":false}}"#).into_bytes()
        };
        // Rows as the runner of JavaScript writes the ones of a run on the machine of the server.
        let rows = concat!(
            r#"[{"_id":{"$am":"o","v":"60ae24c8c37cd955cc144162"},"name":"a ] \" b","dob":{"$am":"d","v":1577934245678},"#,
            r#""none":{"$am":"u"},"n":[1,{"$am":"u"}]},{"x":1e+21},null,"text"]"#
        );
        let res = format!(
            r#"{{"errors":[],"shared":{{}},"headers":{{}},"warnings":[],"logs":["l"],"output":{rows},"isReturnByUser":true}}"#
        );
        let changed = r#"{"query":{"at":{"$am":"d","v":5}}}"#;
        for req in ["{}", changed] {
            // Read whole, the list is values.
            let (whole, _) = read(Arrived::Frame(done(req, &res)), false);
            assert_eq!(whole.output, None);
            // Kept : the JSON the server writes of those values, and `null` in their place. Who needs them as values
            // after all reads them from the list as the runner wrote it.
            let (kept, missing_code) = read(Arrived::Frame(done(req, &res)), true);
            let values = whole.res.get("output").expect("the list");
            let list = kept.output.clone().expect("a list which is kept");
            assert_eq!(String::from_utf8(list.json.clone()).ok(), Some(am_value::json::to_string(values)));
            assert_eq!(
                String::from_utf8_lossy(&list.json),
                r#"[{"_id":"60ae24c8c37cd955cc144162","name":"a ] \" b","dob":"2020-01-02T03:04:05.678Z","n":[1,null]},{"x":1e+21},null,"text"]"#
            );
            assert_eq!((list.items, list.tagged.as_deref()), (4, Some(rows.as_bytes())));
            let mut expected = whole.res.clone();
            expected.insert("output", Bson::Null);
            assert_eq!(kept.res, expected);
            assert_eq!(kept.res.keys().collect::<Vec<_>>(), whole.res.keys().collect::<Vec<_>>());
            assert_eq!(kept.req, whole.req);
            assert!(!missing_code && !kept.missing_classes);
        }
        let (kept, _) = read(Arrived::Frame(done(changed, &res)), true);
        assert_eq!(kept.req, doc! { "query": { "at": bson::DateTime::from_millis(5) } });

        // What is no list, a list which is not sure to be written so, and an answer which may be read otherwise than it
        // stands come back as always.
        for res in [
            r#"{"output":{"rows":[{"$am":"d","v":5}]},"errors":[]}"#,
            r#"{"output":5,"errors":[]}"#,
            r#"{"errors":[{"message":"no","code":400}]}"#,
            r#"{"output":[{"$am":"r","v":["a","g"]}],"errors":[]}"#,
            r#"{"output":[{"a":1,"a":2}],"errors":[]}"#,
            r#"{"output":[1, 2],"errors":[]}"#,
            r#"{"output":[1],"$am":"d","v":5}"#,
            r#"{"output":[1],"output":[2]}"#,
            r#"{"output":[1],"outp\u0075t":[2]}"#,
        ] {
            let kept = read(Arrived::Frame(done("{}", res)), true);
            assert_eq!(kept.0.output, None, "{res}");
            assert_eq!(kept, read(Arrived::Frame(done("{}", res)), false), "{res}");
        }
        // A plain run's list comes back as the text it is, and is no list of values which say what they are.
        let plain = format!(r#"{{"t":"done","id":7,"req":{{}},"res":{{"output":{rows}}},"plain":true}}"#).into_bytes();
        let (kept, _) = read(Arrived::Frame(plain), true);
        assert_eq!(kept.output.map(|kept| (kept.json, kept.tagged)), Some((rows.as_bytes().to_vec(), None)));
        // A list which can not be read is no answer, kept or not.
        let broken = done("{}", r#"{"output":["a\ud800b"],"errors":[]}"#);
        for keeps_output in [false, true] {
            let unread = read_done(Arrived::Frame(broken.clone()), keeps_output).expect_err("no answer");
            assert_eq!(unread.why, "Lone surrogate in string");
        }
        // Nor is one whose request can not be read.
        let unread = read_done(Arrived::Frame(done(r#"{"q":"\ud800"}"#, &res)), true).expect_err("no answer");
        assert_eq!(unread.why, "Lone surrogate in string");
    }

    #[test]
    fn a_frame_the_server_can_not_read_is_no_answer() {
        let done = |res: &str| format!(r#"{{"t":"done","id":7,"req":{{}},"res":{res},"plain":true}}"#).into_bytes();
        let nested =
            |deep: usize| done(&format!(r#"{{"errors":[],"output":{}1{}}}"#, "[".repeat(deep), "]".repeat(deep)));
        let frames: Vec<(&str, Vec<u8>, &str)> = vec![
            (
                "a text which is cut short",
                br#"{"t":"done","id":7,"req":{,"res":{},"plain":true}"#.to_vec(),
                "Expected property name or '}'",
            ),
            // What `JSON.stringify` writes of a text with half of a pair of UTF-16 : in the answer, and in a part.
            (
                "half of a surrogate pair in the answer",
                done(r#"{"errors":[],"output":{"bad":"a\ud800b","ok":1}}"#),
                "Lone surrogate in string",
            ),
            (
                "half of a surrogate pair in a part",
                br#"{"t":"done","id":7,"req":{"query":{"name":"a\ud800b"}},"res":{"errors":[]},"plain":true}"#.to_vec(),
                "Lone surrogate in string",
            ),
            (
                "bytes which are no UTF-8",
                [
                    &br#"{"t":"done","id":7,"req":{},"res":{"output":{"x":"a"#[..],
                    &[0xff, 0xfe],
                    br#"b"},"errors":[]},"plain":true}"#,
                ]
                .concat(),
                "Bytes which are no UTF-8",
            ),
            (
                "a run which is not plain",
                br#"{"t":"done","id":7,"req":{},"res":{"output":"a\ud800b"},"plain":false}"#.to_vec(),
                "Lone surrogate in string",
            ),
            (
                "members in another order",
                br#"{"id":7,"t":"done","req":{},"res":{"output":"a\ud800b"},"plain":true}"#.to_vec(),
                "Lone surrogate in string",
            ),
        ];
        for (name, frame, why) in frames {
            for keeps_output in [false, true] {
                let unread = read_done(Arrived::Frame(frame.clone()), keeps_output).expect_err(name);
                // Why is said in the words of the reader, without where : where is for the log.
                assert_eq!(unread.why, why, "{name}");
                assert!(unread.at > 20 && unread.at < frame.len(), "{name} : {}", unread.at);
                // The run is answered with one error which says so, and nothing of its request changed.
                let says = format!("The answer of the code could not be read : {why}.");
                assert_eq!(
                    unread.ran(),
                    Ran {
                        req: Document::new(),
                        res: doc! { "errors": [{ "code": 500, "message": says }] },
                        missing_classes: false,
                        output: None
                    },
                    "{name}"
                );
            }
        }
        // A list nested deeper than the reader goes (`am_value::json::MAX_DEPTH`) is no answer either. As deep as the
        // reader goes it is read, as it was. And a list which is handed on as the text it is is not read at all.
        let unread = read_done(Arrived::Frame(nested(600)), false).expect_err("too deep");
        assert_eq!(unread.why, "Too many nested arrays and objects");
        let (deep, _) = read(Arrived::Frame(nested(500)), false);
        assert!(matches!(deep.res.get("output"), Some(Bson::Array(_))));
        let (kept, _) = read(Arrived::Frame(nested(600)), true);
        assert_eq!(kept.output.map(|kept| (kept.json.len(), kept.items)), Some((1201, 1)));
        // A frame which was read already where the pipe is listened to is an answer as before.
        let (ran, _) = read(Arrived::Read(doc! { "t": "done", "id": 7, "req": Bson::Null, "res": 5 }), true);
        assert_eq!((ran.req, ran.res), (Document::new(), Document::new()));

        // What a log shows of such a frame : how it starts, and never a long one whole.
        assert_eq!(start_of(br#"{"t":"done","id":7,"req":{,"res":{}}"#), r#"{"t":"done","id":7,"req":{,"res":{}}"#);
        assert_eq!(start_of(&b"y".repeat(SHOWN)), "y".repeat(SHOWN));
        let starts = br#"{"t":"done","id":7,"req":{},"res":{"output":""#;
        let long = [&starts[..], &b"x".repeat(5000), br#""}}"#].concat();
        let shown = start_of(&long);
        assert!(shown.starts_with(r#"{"t":"done","id":7,"req":{},"res":{"output":"xxxx"#), "{shown}");
        assert!(shown.ends_with(&format!("x… ({} bytes)", long.len())), "{shown}");
        assert_eq!(shown.chars().filter(|letter| *letter == 'x').count(), SHOWN - starts.len());
        // Bytes which are no text are shown as what stands for them.
        assert_eq!(start_of(&[b'a', 0xff, b'b']), "a\u{fffd}b");
        let unread = read_done(
            Arrived::Frame(
                [&br#"{"t":"done","id":7,"req":{},"res":{"output":"\ud800"#[..], &b"x".repeat(5000), br#""}}"#]
                    .concat(),
            ),
            false,
        )
        .expect_err("no answer");
        assert!(unread.start.len() < SHOWN + 32, "{}", unread.start);
    }

    #[test]
    fn only_a_zero_turns_the_runs_in_parts_off() {
        assert!(says_off(Some("0")));
        for said in [None, Some(""), Some("1"), Some("false"), Some("00"), Some(" 0")] {
            assert!(!says_off(said), "{said:?}");
        }
        // Read once : whatever the environment of the tests says, it is the same every time.
        assert_eq!(parts_are_off(), parts_are_off());
    }

    #[test]
    fn a_frame_is_its_length_and_the_message() {
        assert_eq!(framed(b"{}"), [0, 0, 0, 2, b'{', b'}']);
    }

    #[test]
    fn whom_a_frame_is_for_stands_at_its_start() {
        assert_eq!(head(br#"{"t":"done","id":17,"req":{}}"#), Some(("done", 17)));
        assert_eq!(head(br#"{"t":"call","id":2,"run":5,"api":"db.getAll","args":[]}"#), Some(("call", 2)));
        assert_eq!(head(br#"{"t":"settled","id":9}"#), Some(("settled", 9)));
        // Written another way, it is read whole : a frame without an id, another order, an id which is no whole number.
        for frame in [
            &br#"{"t":"out","text":"x"}"#[..],
            br#"{"id":1,"t":"done"}"#,
            br#"{ "t":"done","id":1}"#,
            br#"{"t":"done","id":1.5}"#,
            br#"{"t":"done","id":"1"}"#,
            b"",
            b"{",
        ] {
            assert_eq!(head(frame), None, "{}", String::from_utf8_lossy(frame));
        }
    }

    #[test]
    fn whom_a_frame_is_for_is_found_whatever_the_order_of_its_members() {
        // As the runners of JavaScript write it, and as a runner writes it which sorts the members (Go).
        assert_eq!(kind_and_id(br#"{"t":"done","id":17,"req":{}}"#), Some(("done", 17)));
        assert_eq!(
            kind_and_id(br#"{"id":17,"plain":true,"req":{},"res":{"output":[{"t":"call","id":3}]},"t":"done"}"#),
            Some(("done", 17))
        );
        assert_eq!(kind_and_id(br#"{ "id" : 4 , "t" : "call" }"#), Some(("call", 4)));
        assert_eq!(kind_and_id(b"\n{\t\"args\":[],\r\n\"id\":2,\"t\":\"call\"}"), Some(("call", 2)));
        // What an answer holds is passed over : a member of the same name deeper in it is not the frame's, nor is
        // what stands in a text.
        let deep = br#"{"res":{"t":"call","id":1,"output":"{\"t\":\"done\",\"id\":2}"},"id":3,"t":"done"}"#;
        assert_eq!(kind_and_id(deep), Some(("done", 3)));
        let quoted = br#"{"text":"a } b ] \" \\","id":8,"t":"out"}"#;
        assert_eq!(kind_and_id(quoted), Some(("out", 8)));
        // Neither a kind nor an id which is a whole number : nothing is found.
        for frame in [
            &br#"{"t":"out","text":"x"}"#[..],
            br#"{"id":1}"#,
            br#"{"id":1.5,"t":"done"}"#,
            br#"{"id":"1","t":"done"}"#,
            br#"{"id":-1,"t":"done"}"#,
            br#"{"id":1234567890123456,"t":"done"}"#,
            br#"{"id":1,"t":7}"#,
            br#"[{"id":1,"t":"done"}]"#,
            br#"{"id":1,"t":"done""#,
            br#"{"id":1,"t":"done"#,
            br#"{"id":1 "t":"done"}"#,
            br#"{"id":,"t":"done"}"#,
            br#"{id:1,"t":"done"}"#,
            b"",
            b"{",
            b"7",
        ] {
            assert_eq!(kind_and_id(frame), None, "{}", String::from_utf8_lossy(frame));
        }
    }

    #[test]
    fn the_members_of_a_frame_are_its_texts_as_they_were_written() {
        let text = |found: Option<Vec<(&[u8], &[u8])>>| {
            found.map(|found| {
                found
                    .into_iter()
                    .map(|(name, value)| {
                        (String::from_utf8_lossy(name).into_owned(), String::from_utf8_lossy(value).into_owned())
                    })
                    .collect::<Vec<_>>()
            })
        };
        let pairs = |pairs: &[(&str, &str)]| {
            Some(pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect::<Vec<_>>())
        };
        assert_eq!(text(members(b"{}")), pairs(&[]));
        assert_eq!(text(members(b" { } ")), pairs(&[]));
        assert_eq!(
            text(members(br#"{"a":1,"b":"x","c":[1,[2,{"d":"]"}]],"e":{"f":{"g":"}"}},"h":null,"i":true,"j":-1.5e3}"#)),
            pairs(&[
                ("a", "1"),
                ("b", r#""x""#),
                ("c", r#"[1,[2,{"d":"]"}]]"#),
                ("e", r#"{"f":{"g":"}"}}"#),
                ("h", "null"),
                ("i", "true"),
                ("j", "-1.5e3")
            ])
        );
        // A name is given as it was written.
        assert_eq!(
            text(members(br#"{"a\"b":"c\\","d":"\\\""}"#)),
            pairs(&[(r#"a\"b"#, r#""c\\""#), ("d", r#""\\\"""#)])
        );
        // Every member is there, in the order it was written in, a name which comes twice as well.
        assert_eq!(text(members(br#"{"a":1,"a":2}"#)), pairs(&[("a", "1"), ("a", "2")]));
        // What is no object, or does not end.
        for frame in [
            &b""[..],
            b"[]",
            b"1",
            b"{",
            br#"{"a""#,
            br#"{"a":"#,
            br#"{"a":1"#,
            br#"{"a":1,"#,
            br#"{"a":[1,2}"#.split_at(9).0,
            br#"{"a":"x}"#,
            br#"{"a":1,}"#,
            br#"{,}"#,
            br#"{"a":{"b":1}"#,
        ] {
            assert_eq!(text(members(frame)), None, "{}", String::from_utf8_lossy(frame));
        }
        // Whatever the bytes are, the answer is an answer : the frames of a runner are read as they come.
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let alphabet = br#"{}[]",:\ ab1"#;
        for _ in 0..20_000 {
            let mut frame = Vec::new();
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            for position in 0..(state >> 59) + 1 {
                state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                let _ = position;
                frame.push(alphabet[(state >> 33) as usize % alphabet.len()]);
            }
            if let Some(found) = members(&frame) {
                // What is found is in the frame, in its order, and never more than the frame.
                let mut at = 0;
                for (name, value) in found {
                    assert!(name.len() + value.len() <= frame.len());
                    let from =
                        frame[at..].windows(value.len().max(1)).position(|window| value.is_empty() || window == value);
                    assert!(from.is_some(), "{}", String::from_utf8_lossy(&frame));
                    at += from.unwrap_or(0);
                }
            }
            let _ = kind_and_id(&frame);
        }
    }

    #[tokio::test]
    async fn a_frame_which_only_says_it_is_long_takes_no_room_and_a_long_one_is_read_whole() {
        // Four bytes which say 4 GiB, and three bytes after them : before, the room was taken as said, and a
        // process which asks for more than its computer has is ended by the system.
        let mut said: &[u8] = &[0xff, 0xff, 0xff, 0xff, 1, 2, 3];
        assert_eq!(read_bytes(&mut said).await, None);
        // Frames longer than the room taken at once, as long as it, and short ones : each is read whole.
        let frames: Vec<Vec<u8>> = [3 * ROOM_AT_ONCE + 5, ROOM_AT_ONCE, ROOM_AT_ONCE + 1, 2 * ROOM_AT_ONCE, 0, 2]
            .into_iter()
            .map(|length| (0..length).map(|at| u8::try_from(at % 251).unwrap_or(0)).collect())
            .collect();
        let written: Vec<u8> = frames.iter().flat_map(|frame| framed(frame)).collect();
        let mut reader: &[u8] = &written;
        for frame in &frames {
            let read = read_bytes(&mut reader).await;
            assert!(read.as_ref() == Some(frame), "a frame of {} bytes", frame.len());
        }
        assert_eq!(read_bytes(&mut reader).await, None);
        // One which ends before its length.
        let mut short: &[u8] = &written[..2 * ROOM_AT_ONCE];
        assert_eq!(read_bytes(&mut short).await, None);
    }

    #[tokio::test]
    async fn the_runs_are_told_when_what_reads_a_frame_panics() {
        // The runner : the other ends of two pipes.
        let (to_runner, mut runner_reads) = tokio::io::duplex(1 << 16);
        let (mut runner_writes, from_runner) = tokio::io::duplex(1 << 16);
        // What takes the lines the code printed panics for one of them : what nobody foresaw, in what reads a frame.
        let printed: Printed = Arc::new(|text: &str| assert!(text != "boom", "on purpose"));
        let runner = tokio::spawn(async move {
            let _hello = read_bytes(&mut runner_reads).await;
            let hello = format!(r#"{{"t":"hello","v":{VERSION},"runtime":"test"}}"#);
            let _ = runner_writes.write_all(&framed(hello.as_bytes())).await;
            let _run = read_bytes(&mut runner_reads).await;
            let _ = runner_writes.write_all(&framed(br#"{"t":"out","text":"fine"}"#)).await;
            let _ = runner_writes.write_all(&framed(br#"{"t":"out","text":"boom"}"#)).await;
            // The runner stays : it is not its end which tells the run.
            (runner_reads, runner_writes)
        });
        let link =
            Link::open(Box::new(from_runner), Box::new(to_runner), "test", Duration::from_secs(5), Some(printed)).await;
        let Ok(link) = link else { panic!("a link") };
        // Without an end of its own : before, a run waited for a runner nobody listened to any more.
        let ran =
            tokio::time::timeout(Duration::from_secs(10), link.run(&Job::default(), Arc::new(crate::NoCalls), None))
                .await;
        assert!(matches!(ran, Ok(Err(Error::Gone))), "{ran:?}");
        assert!(link.is_gone());
        // And the next run is refused at once.
        assert!(matches!(link.run(&Job::default(), Arc::new(crate::NoCalls), None).await, Err(Error::Gone)));
        assert!(runner.await.is_ok());
    }

    #[tokio::test]
    async fn what_a_runner_prints_before_it_says_what_it_is_is_not_its_answer() {
        let (to_runner, mut runner_reads) = tokio::io::duplex(1 << 16);
        let (mut runner_writes, from_runner) = tokio::io::duplex(1 << 16);
        let runner = tokio::spawn(async move {
            let _hello = read_bytes(&mut runner_reads).await;
            // Node.js warns as its inspector opens on every address of the sandbox.
            let warning = br#"{"t":"out","text":"(node:21) SecurityWarning: Binding the inspector to a public IP\n"}"#;
            let _ = runner_writes.write_all(&framed(warning)).await;
            let hello = format!(r#"{{"t":"hello","v":{VERSION},"runtime":"node","pid":21}}"#);
            let _ = runner_writes.write_all(&framed(hello.as_bytes())).await;
            (runner_reads, runner_writes)
        });
        let link = Link::open(Box::new(from_runner), Box::new(to_runner), "node", Duration::from_secs(5), None).await;
        let link = link.unwrap_or_else(|error| panic!("{error}"));
        assert_eq!((link.hello().runtime.as_str(), link.hello().pid), ("node", Some(21)));
        assert!(runner.await.is_ok());

        // Any other first answer is still another version of the frames.
        let (to_runner, mut runner_reads) = tokio::io::duplex(1 << 16);
        let (mut runner_writes, from_runner) = tokio::io::duplex(1 << 16);
        let runner = tokio::spawn(async move {
            let _hello = read_bytes(&mut runner_reads).await;
            let _ = runner_writes.write_all(&framed(br#"{"t":"out","text":"starting"}"#)).await;
            let other = format!(r#"{{"t":"hello","v":{}}}"#, VERSION + 1);
            let _ = runner_writes.write_all(&framed(other.as_bytes())).await;
            (runner_reads, runner_writes)
        });
        let link = Link::open(Box::new(from_runner), Box::new(to_runner), "node", Duration::from_secs(5), None).await;
        assert!(matches!(&link, Err(Error::Start(why)) if why.contains("another version")), "{:?}", link.err());
        assert!(runner.await.is_ok());
    }

    /// The two ends a runner holds of its pipe : what it reads, and what it writes.
    type Ends = (tokio::io::DuplexStream, tokio::io::DuplexStream);

    /// A link to a runner which is the test itself : it said `hello` already, and the test reads what the link
    /// writes and answers it.
    async fn link_to(hello: &str) -> (Link, Ends) {
        let (to_runner, mut reads) = tokio::io::duplex(1 << 16);
        let (mut writes, from_runner) = tokio::io::duplex(1 << 16);
        let greets = async {
            let _hello = read_bytes(&mut reads).await;
            let _ = writes.write_all(&framed(hello.as_bytes())).await;
        };
        let (link, ()) = tokio::join!(
            Link::open(Box::new(from_runner), Box::new(to_runner), "test", Duration::from_secs(5), None),
            greets
        );
        (link.unwrap_or_else(|error| panic!("{error}")), (reads, writes))
    }

    /// The next frame the link wrote : a test waits for none longer than this.
    async fn said(reads: &mut tokio::io::DuplexStream) -> Vec<u8> {
        tokio::time::timeout(Duration::from_secs(5), read_bytes(reads))
            .await
            .ok()
            .flatten()
            .expect("a frame of the link")
    }

    /// The id of the run a frame of the link asks for, in parts or as one object.
    fn run_of(frame: &[u8]) -> u64 {
        let message = if frame.first() == Some(&IN_PARTS) { &frame[PARTS_HEAD..] } else { frame };
        match head(message) {
            Some(("run", id)) => id,
            _ => panic!("no run : {}", String::from_utf8_lossy(frame)),
        }
    }

    /// Runs a job on a link whose runner answers with `answer` : `#` in it stands for the id of the run. Gives what
    /// the run left, and the frame the runner was sent.
    async fn answered(link: &Link, (reads, writes): &mut Ends, job: &Job, answer: &[u8]) -> (Ran, Vec<u8>) {
        let answers = async {
            let frame = said(reads).await;
            let id = run_of(&frame).to_string();
            let answer: Vec<u8> = answer
                .iter()
                .flat_map(|byte| if *byte == b'#' { id.as_bytes().to_vec() } else { vec![*byte] })
                .collect();
            writes.write_all(&framed(&answer)).await.expect("an answer which is written");
            frame
        };
        let (ran, frame) = tokio::join!(link.run(job, Arc::new(crate::NoCalls), Some(Duration::from_secs(5))), answers);
        (ran.unwrap_or_else(|error| panic!("{error}")), frame)
    }

    const WITH_PARTS: &str = r#"{"t":"hello","v":1,"runtime":"fake 1","refs":false,"parts":true}"#;

    #[tokio::test]
    async fn a_run_longer_than_a_frame_holds_is_not_sent_and_the_runner_goes_on() {
        let done = br#"{"t":"done","id":#,"req":{},"res":{"errors":[],"output":"ran"},"plain":true}"#;
        for hello in [WITH_PARTS, r#"{"t":"hello","v":1,"runtime":"fake 1","refs":true}"#] {
            let (link, mut ends) = link_to(hello).await;
            let code = Code { api_category: "CUSTOM_APIS".to_owned(), code: "c".into(), ..Code::default() };
            let job_of = |body: String| Job {
                admin: "a".to_owned(),
                codes: vec![code.clone()],
                req: doc! { "body": { "text": body } },
                plain: true,
                ..Job::default()
            };
            // A run longer than a frame holds is not sent : a frame whose length is not its own would make every frame
            // after it unreadable. The run says why.
            let ran = link
                .run(&job_of("x".repeat(MOST_OF_A_FRAME)), Arc::new(crate::NoCalls), Some(Duration::from_secs(5)))
                .await;
            assert!(
                matches!(ran, Err(Error::TooLarge(bytes)) if bytes > MOST_OF_A_FRAME as u64),
                "{hello} : {:?}",
                ran.map(|ran| ran.res)
            );
            assert!(!link.is_gone(), "{hello}");
            // The runner reads the next run as the next frame, its code with it : nothing of the one refused was
            // written, and its code is not named by a number the runner was never told.
            let (ran, frame) = answered(&link, &mut ends, &job_of("short".to_owned()), done).await;
            assert_eq!(ran.res.get_str("output").ok(), Some("ran"), "{hello}");
            let frame = String::from_utf8_lossy(&frame);
            assert!(frame.contains("short") && frame.contains(r#""code":"c""#), "{hello} : {frame}");
            // A body about as long as a frame holds goes whole.
            let long = "l".repeat(MOST_OF_A_FRAME - 64 * 1024);
            let (ran, frame) = answered(&link, &mut ends, &job_of(long.clone()), done).await;
            assert_eq!(ran.res.get_str("output").ok(), Some("ran"), "{hello}");
            assert!(frame.len() > long.len() && frame.len() <= MOST_OF_A_FRAME, "{hello} : {}", frame.len());
            assert!(String::from_utf8_lossy(&frame).contains(&format!("\"{long}\"")), "{hello} : the body whole");
        }
    }

    /// What is logged on the thread of a test, from a warning up : each entry as its message and its fields.
    #[derive(Clone, Default)]
    struct Logged(Arc<Mutex<Vec<String>>>);

    impl Logged {
        /// The entries which hold a text.
        fn with(&self, text: &str) -> Vec<String> {
            self.0.lock().iter().filter(|entry| entry.contains(text)).cloned().collect()
        }
    }

    /// An entry of the log, as it is read by a test : `name=value`, one after the other.
    struct Entry(String);

    impl tracing::field::Visit for Entry {
        fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
            self.0.push_str(&format!("{}={value:?} ", field.name()));
        }
    }

    impl tracing::Subscriber for Logged {
        fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
            *metadata.level() <= tracing::Level::WARN
        }

        fn new_span(&self, _span: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }

        fn record(&self, _span: &tracing::span::Id, _values: &tracing::span::Record<'_>) {}

        fn record_follows_from(&self, _span: &tracing::span::Id, _follows: &tracing::span::Id) {}

        fn event(&self, event: &tracing::Event<'_>) {
            let mut entry = Entry(String::new());
            event.record(&mut entry);
            self.0.lock().push(entry.0);
        }

        fn enter(&self, _span: &tracing::span::Id) {}

        fn exit(&self, _span: &tracing::span::Id) {}
    }

    #[tokio::test]
    async fn a_run_whose_answer_can_not_be_read_ends_with_an_error() {
        let logged = Logged::default();
        let _logging = tracing::subscriber::set_default(logged.clone());
        let (link, mut ends) = link_to(WITH_PARTS).await;
        let job = Job {
            admin: "a".to_owned(),
            req: doc! { "query": { "find": {} } },
            res: doc! { "errors": [] },
            plain: true,
            ..Job::default()
        };
        // An answer which is long : what the code of an account returned, with half of a pair of UTF-16 in it.
        let long = [
            &br#"{"t":"done","id":#,"req":{},"res":{"errors":[],"output":"\ud800"#[..],
            &b"secret ".repeat(1000),
            br#""},"plain":true}"#,
        ]
        .concat();
        let unread: [&[u8]; 6] = [
            // What a runner of JavaScript writes of a text which holds half of a pair, in a part and in the answer.
            br#"{"t":"done","id":#,"req":{"query":{"name":"a\ud800b"}},"res":{"errors":[]},"plain":true}"#,
            br#"{"t":"done","id":#,"req":{},"res":{"errors":[],"output":"a\ud800b"},"plain":false}"#,
            // Bytes which are no text, and a frame which is cut short.
            b"{\"t\":\"done\",\"id\":#,\"req\":{},\"res\":{\"errors\":[],\"output\":\"a\xff\xfeb\"},\"plain\":true}",
            br#"{"t":"done","id":#,"req":{,"res":{},"plain":true}"#,
            // A frame which does not start with whom it is for : its run is found all the same.
            br#"{"id":#,"plain":true,"req":{"query":{"name":"a\ud800b"}},"res":{"errors":[]},"t":"done"}"#,
            &long,
        ];
        for answer in unread {
            let (ran, _) = answered(&link, &mut ends, &job, answer).await;
            let shown = String::from_utf8_lossy(answer);
            assert_eq!(
                (ran.req.len(), ran.missing_classes, ran.output.is_none(), ran.res.len()),
                (0, false, true, 1),
                "{shown}"
            );
            let errors = ran.res.get_array("errors").expect("the errors of the run");
            assert_eq!(errors.len(), 1, "{shown}");
            let error = errors[0].as_document().expect("an error");
            assert_eq!(error.get("code"), Some(&Bson::Int32(500)), "{shown}");
            assert!(
                error.get_str("message").is_ok_and(|says| says
                    .starts_with("The answer of the code could not be read : ")
                    && says.ends_with('.')),
                "{error}"
            );
        }
        // The link goes on : nothing waits, and the next run is answered as always.
        assert!(!link.is_gone());
        assert_eq!(link.running(), 0);
        let (ran, _) = answered(
            &link,
            &mut ends,
            &job,
            br#"{"t":"done","id":#,"req":{"query":{"find":{"a":1}}},"res":{"errors":[],"output":1},"plain":true}"#,
        )
        .await;
        assert_eq!((ran.req, ran.res), (doc! { "query": { "find": { "a": 1 } } }, doc! { "errors": [], "output": 1 }));
        // Each of them was logged once : with the runtime of its runner, why it was not read, and how it starts.
        // What a long one holds is not in the log.
        let entries = logged.with("the answer of a run could not be read");
        assert_eq!(entries.len(), unread.len(), "{entries:#?}");
        for entry in &entries {
            assert!(
                entry.contains("runtime=fake 1 ") && entry.contains("why=") && entry.contains(r#"frame={"#),
                "{entry}"
            );
            assert!(entry.len() < SHOWN + 400, "{entry}");
        }
        assert_eq!(
            entries.iter().filter(|entry| entry.contains("why=Bytes which are no UTF-8 at=")).count(),
            1,
            "{entries:#?}"
        );
        assert_eq!(
            entries.iter().filter(|entry| entry.contains("why=Lone surrogate in string at=")).count(),
            4,
            "{entries:#?}"
        );
        let of_the_long_one = entries.last().map(String::as_str).unwrap_or_default();
        assert!(
            of_the_long_one.contains(&format!("… ({} bytes)", long.len()))
                && of_the_long_one.matches("secret").count() < SHOWN / 7,
            "{of_the_long_one}"
        );
        assert_eq!(logged.0.lock().len(), unread.len(), "nothing else was logged");
    }

    /// The calls which came, each done as it is asked.
    #[derive(Default)]
    struct Came(Mutex<Vec<String>>);

    impl Calls for Came {
        fn call<'a>(
            &'a self,
            api: &'a str,
            args: Vec<Bson>,
            _there: Arc<dyn There>,
        ) -> futures_util::future::BoxFuture<'a, Called> {
            self.0.lock().push(format!("{api} {}", args.len()));
            Box::pin(async { Called { outcome: Ok(Bson::Boolean(true)), logs: Vec::new(), written: None } })
        }
    }

    /// Code need not wait for a call (`g.sys.system.emitEvent(…)` without `await`) : its run ends right after it, and the runner
    /// writes the call and the answer of the run at once. The call is of a run which was there when it came, and is done,
    /// whatever the order is the runner writes the members of a frame in.
    #[tokio::test]
    async fn a_call_which_code_did_not_wait_for_is_done() {
        let (link, mut ends) = link_to(WITH_PARTS).await;
        let job = Job { admin: "a".to_owned(), res: doc! { "errors": [] }, plain: true, ..Job::default() };
        for (round, call) in [
            r##"{"t":"call","id":5,"run":#,"api":"system.emitEvent","args":["sold"]}"##,
            r##"{"t":"call","id":5,"api":"system.emitEvent","args":["\"run\":1"],"run":#}"##,
            r##"{"t": "call", "id": 5, "run": #, "api": "system.emitEvent", "args": ["sold"]}"##,
            r##"{"api":"system.emitEvent","args":["sold"],"id":5,"run":#,"t":"call"}"##,
        ]
        .into_iter()
        .enumerate()
        {
            let came = Arc::new(Came::default());
            let runner = async {
                let run = run_of(&said(&mut ends.0).await).to_string();
                let done = r##"{"t":"done","id":#,"req":{},"res":{"errors":[],"output":"over"},"plain":true}"##;
                let late = r##"{"t":"call","id":6,"run":#,"api":"system.emitEvent","args":[]}"##;
                let frames = [call, done, late].map(|frame| framed(frame.replace('#', &run).as_bytes()));
                ends.1.write_all(&frames.concat()).await.expect("frames which are written");
                [said(&mut ends.0).await, said(&mut ends.0).await]
                    .map(|frame| String::from_utf8(frame).expect("a text"))
            };
            let (ran, mut answers) = tokio::join!(link.run(&job, came.clone(), Some(Duration::from_secs(5))), runner);
            assert_eq!(ran.expect("a run").res.get_str("output").ok(), Some("over"), "{round}");
            answers.sort();
            assert_eq!(*came.0.lock(), ["system.emitEvent 1"], "{round} : {answers:?}");
            assert_eq!(answers[0], r#"{"t":"result","id":5,"ok":true,"value":true,"logs":[]}"#, "{round}");
            // One which code makes once its run is over (in a timer, say) belongs to nothing any more.
            assert!(answers[1].contains("The request this call belongs to is over."), "{round} : {}", answers[1]);
        }
    }

    #[tokio::test]
    async fn a_call_which_can_not_be_read_is_answered_with_an_error() {
        /// What the link answers a call of the runner with.
        async fn calls((reads, writes): &mut Ends, call: &[u8]) -> String {
            writes.write_all(&framed(call)).await.expect("a call which is written");
            String::from_utf8(said(reads).await).expect("the answer of a call")
        }
        let logged = Logged::default();
        let _logging = tracing::subscriber::set_default(logged.clone());
        let (link, mut ends) = link_to(WITH_PARTS).await;
        let job = Job { admin: "a".to_owned(), res: doc! { "errors": [] }, plain: true, ..Job::default() };
        // What a call which is not read is answered with : why is said in the words of the reader.
        let refused = |id: u64, why: &str| {
            format!(
                r#"{{"t":"result","id":{id},"ok":false,"errors":[{{"code":500,"message":"What g.sys was called with could not be read : {why}."}}],"logs":[]}}"#
            )
        };
        let runner = async {
            let run = run_of(&said(&mut ends.0).await);
            // A text with half of a pair of UTF-16 in what a call is given, as a runner of JavaScript writes it : the
            // code is told at once, where it waited until the time of its request was over.
            let call = format!(r#"{{"t":"call","id":5,"run":{run},"api":"db.getAll","args":[{{"name":"a\ud800b"}}]}}"#);
            assert_eq!(calls(&mut ends, call.as_bytes()).await, refused(5, "Lone surrogate in string"));
            // Bytes which are no text.
            let call = [
                format!(r#"{{"t":"call","id":6,"run":{run},"api":"db.getAll","args":[""#).as_bytes(),
                &[0xff],
                br#""]}"#,
            ]
            .concat();
            assert_eq!(calls(&mut ends, &call).await, refused(6, "Bytes which are no UTF-8"));
            // A call which does not start with its id : it is found among its members.
            let call = format!(r#"{{"api":"db.getAll","args":["\udfff"],"id":7,"run":{run},"t":"call"}}"#);
            assert_eq!(calls(&mut ends, call.as_bytes()).await, refused(7, "Lone surrogate in string"));
            // One whose id can not be read is answered by nobody : the answer which comes next is the one of the
            // call after it, which is read and answered as always.
            ends.1
                .write_all(&framed(br#"{"t":"call","id":"8","args":["\ud800"]}"#))
                .await
                .expect("a frame which is written");
            let call = format!(r#"{{"t":"call","id":9,"run":{run},"api":"db.getAll","args":[]}}"#);
            assert_eq!(
                calls(&mut ends, call.as_bytes()).await,
                r#"{"t":"result","id":9,"ok":false,"errors":[{"code":500,"message":"g.sys.db.getAll is not available here."}],"logs":[]}"#
            );
            let done =
                format!(r#"{{"t":"done","id":{run},"req":{{}},"res":{{"errors":[],"output":"over"}},"plain":true}}"#);
            ends.1.write_all(&framed(done.as_bytes())).await.expect("an answer which is written");
        };
        let (ran, ()) = tokio::join!(link.run(&job, Arc::new(crate::NoCalls), Some(Duration::from_secs(5))), runner);
        assert_eq!(ran.expect("a run").res.get_str("output").ok(), Some("over"));
        assert!(!link.is_gone());
        // The three calls which were answered with an error were logged, and so was the frame nobody could be told of.
        assert_eq!(logged.with("a call of a runner could not be read").len(), 3, "{:#?}", logged.0.lock());
        let lost = logged.with("a frame from a runner which could not be read");
        assert_eq!(lost.len(), 1, "{lost:#?}");
        assert!(lost[0].contains("runtime=test ") && lost[0].contains(r#"frame={"t":"call","id":"8""#), "{}", lost[0]);
        assert_eq!(logged.0.lock().len(), 4, "nothing else was logged");
    }

    #[tokio::test]
    async fn a_list_is_handed_on_as_its_text() {
        // A list as another writer than `JSON.stringify` writes it : spaces, `1.0`, an escaped letter, `1E2`.
        let list = r#"[ {"b": 2, "a": 1.0}, "\u00e9\/", 1E2 ]"#;
        let answer = format!(r#"{{"t":"done","id":#,"req":{{}},"res":{{"output":{list},"errors":[]}},"plain":true}}"#);
        let job =
            Job { admin: "a".to_owned(), res: Document::new(), plain: true, keeps_output: true, ..Job::default() };
        let hellos = [
            // The runner of JavaScript which reads its own input : what it writes is what this server writes.
            r#"{"t":"hello","v":1,"runtime":"node v22.17.0","refs":true,"parts":true}"#,
            // A runner which said nothing of parts (its agent reads its input) writes its answer with `JSON.stringify`
            // all the same.
            r#"{"t":"hello","v":1,"runtime":"node v22.17.0","refs":true}"#,
        ];
        for hello in hellos {
            let (link, mut ends) = link_to(hello).await;
            // However the run went to its runner.
            for whole in [false, true] {
                if whole {
                    link.without_parts();
                }
                let (ran, frame) = answered(&link, &mut ends, &job, answer.as_bytes()).await;
                assert_eq!(frame.first() == Some(&IN_PARTS), link.in_parts(), "{hello}");
                let kept = KeptList { json: list.as_bytes().to_vec(), items: 3, tagged: None };
                assert_eq!(ran.output, Some(kept), "{hello}");
                assert_eq!(ran.res, doc! { "output": Bson::Null, "errors": [] }, "{hello}");
                // A job which does not keep its output gets values.
                let (ran, _) =
                    answered(&link, &mut ends, &Job { keeps_output: false, ..job.clone() }, answer.as_bytes()).await;
                assert_eq!((ran.output, ran.res.get_array("output").map(Vec::len).ok()), (None, Some(3)), "{hello}");
                // The list of a run which is not plain, whose values say what they are : written from its text as this
                // server writes those values.
                let tagged = r#"[{"at":{"$am":"d","v":5}}]"#;
                let answer = format!(r#"{{"t":"done","id":#,"req":{{}},"res":{{"output":{tagged}}},"plain":false}}"#);
                let (ran, _) = answered(&link, &mut ends, &job, answer.as_bytes()).await;
                let written = br#"[{"at":"1970-01-01T00:00:00.005Z"}]"#.to_vec();
                let kept = KeptList { json: written, items: 1, tagged: Some(tagged.as_bytes().to_vec()) };
                assert_eq!((ran.output, ran.res), (Some(kept), doc! { "output": Bson::Null }), "{hello}");
            }
        }
    }

    #[tokio::test]
    async fn a_runner_whose_agent_says_it_holds_code_takes_no_more_runs_and_is_let_go_once_its_runs_are_over() {
        let (link, (mut reads, mut writes)) = link_to(WITH_PARTS).await;
        let link = Arc::new(link);
        let job = Job { admin: "a".to_owned(), res: doc! { "errors": [] }, plain: true, ..Job::default() };
        // A run is on the runner when its agent says that the runner holds code which did not end in time.
        let running = {
            let (link, job) = (Arc::clone(&link), job.clone());
            tokio::spawn(async move { link.run(&job, Arc::new(crate::NoCalls), Some(Duration::from_secs(5))).await })
        };
        let run = run_of(&said(&mut reads).await);
        assert!(!link.is_held() && !link.is_idle());
        let held = format!(r#"{{"t":"call","id":1000000001,"run":0,"api":"{HELD}","args":[]}}"#);
        writes.write_all(&framed(held.as_bytes())).await.expect("a call which is written");
        // The link answers it itself, as a call of the agent is answered : it says nothing of what the call left.
        let answer = String::from_utf8(said(&mut reads).await).expect("an answer");
        assert!(answer.starts_with(r#"{"t":"result","id":1000000001,"ok":true,"#), "{answer}");
        assert!(link.is_held());
        // No run goes to it any more : nothing is sent, so the run can go to another runner.
        let refused = link.run(&job, Arc::new(crate::NoCalls), Some(Duration::from_secs(5))).await;
        assert!(matches!(refused, Err(Error::Aside)), "{refused:?}");
        assert!(
            tokio::time::timeout(Duration::from_millis(200), read_bytes(&mut reads)).await.is_err(),
            "sent nothing"
        );
        // The run which was on it goes on, in its own time : the runner is let go once it is over.
        let letting_go = {
            let link = Arc::clone(&link);
            tokio::spawn(async move { link.hang_up_when_idle().await })
        };
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!link.is_hung_up(), "a run is on it");
        let done =
            format!(r#"{{"t":"done","id":{run},"req":{{}},"res":{{"errors":[],"output":"over"}},"plain":true}}"#);
        writes.write_all(&framed(done.as_bytes())).await.expect("an answer which is written");
        let ran = running.await.expect("the run").expect("a run which ended in its time");
        assert_eq!(ran.res.get_str("output").ok(), Some("over"));
        tokio::time::timeout(Duration::from_secs(5), letting_go).await.expect("let go in time").expect("the task");
        assert!(link.is_hung_up() && link.is_gone() && link.is_idle());
        // A link the backend sets aside itself is held the same way.
        let (other, _ends) = link_to(WITH_PARTS).await;
        other.hold();
        let refused = other.run(&job, Arc::new(crate::NoCalls), Some(Duration::from_secs(5))).await;
        assert!(matches!(refused, Err(Error::Aside)), "{refused:?}");
    }

    /// Calls each of which asks the runner of its run to take rows, as a stream of `g.sys.db` does, and waits for its
    /// answer : what each ask ended with goes to the sender.
    struct StreamsRows(mpsc::UnboundedSender<Result<Bson, Wrong>>);

    impl Calls for StreamsRows {
        fn call<'a>(
            &'a self,
            _api: &'a str,
            _args: Vec<Bson>,
            there: Arc<dyn There>,
        ) -> futures_util::future::BoxFuture<'a, Called> {
            Box::pin(async move {
                let taken = there.ask("rows", bson::bson!({ "to": 1, "rows": [{ "n": 1 }] })).await;
                let _ = self.0.send(taken);
                Called { outcome: Ok(Bson::Null), logs: Vec::new(), written: None }
            })
        }
    }

    #[tokio::test]
    async fn a_runner_which_takes_no_more_runs_is_let_go_when_only_what_calls_of_runs_which_are_over_asked_waits() {
        let (link, (mut reads, mut writes)) = link_to(WITH_PARTS).await;
        let link = Arc::new(link);
        let (ended, mut asks_ended) = mpsc::unbounded_channel();
        let job = Job { admin: "a".to_owned(), res: doc! { "errors": [] }, plain: true, ..Job::default() };
        // The code of a run streams rows to a function which never gives back : the call of the stream asks the runner
        // to take the rows, and the runner never says that it took them.
        let running = {
            let (link, job, calls) = (Arc::clone(&link), job.clone(), Arc::new(StreamsRows(ended)));
            tokio::spawn(async move { link.run(&job, calls, Some(Duration::from_millis(600))).await })
        };
        let run = run_of(&said(&mut reads).await);
        let call = format!(r#"{{"t":"call","id":1,"run":{run},"api":"db.getAllByStream","args":[]}}"#);
        writes.write_all(&framed(call.as_bytes())).await.expect("a call which is written");
        let asked = String::from_utf8(said(&mut reads).await).expect("an ask");
        assert!(asked.starts_with(r#"{"t":"ask","id":"#) && asked.contains(r#""what":"rows""#), "{asked}");
        // The runner takes no more runs : it is let go once the run on it is over, not while it is on it.
        link.hold();
        let letting_go = {
            let link = Arc::clone(&link);
            tokio::spawn(async move { link.hang_up_when_idle().await })
        };
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!link.is_hung_up(), "a run is on it");
        let ran = running.await.expect("the run");
        assert!(matches!(ran, Err(Error::TimedOut(_))), "{ran:?}");
        // The code which would read the answer of the ask is the code which did not end : the ask has a moment more, and
        // no longer.
        assert!(!link.is_idle(), "the ask of the call waits");
        assert!(!link.is_hung_up(), "the calls of the run have a moment");
        tokio::time::timeout(Duration::from_secs(5), letting_go).await.expect("let go in time").expect("the task");
        assert!(link.is_hung_up() && link.is_gone() && link.is_idle());
        // What the call asked ends : a stream stops there, and gives its rows, its statement and its connection back.
        let ended = tokio::time::timeout(Duration::from_secs(5), asks_ended.recv()).await.expect("ended in time");
        assert_eq!(ended, Some(Err(Wrong::said("The runner of the code is gone."))));
    }

    #[tokio::test]
    async fn a_runner_which_takes_no_more_runs_still_does_what_the_backend_itself_asks_of_it() {
        let (link, (mut reads, mut writes)) = link_to(WITH_PARTS).await;
        let link = Arc::new(link);
        link.hold();
        // The backend asks the runner itself, for no run : a request of HTTP which leaves from the machine of the runner.
        let asking = {
            let there = link.there();
            tokio::spawn(async move { there.ask("http", bson::bson!({ "url": "http://example.test/a" })).await })
        };
        let asked = said(&mut reads).await;
        let Some(("ask", id)) = head(&asked) else { panic!("an ask : {}", String::from_utf8_lossy(&asked)) };
        let letting_go = {
            let link = Arc::clone(&link);
            tokio::spawn(async move { link.hang_up_when_idle().await })
        };
        // Longer than what calls of runs ask is waited for : what the backend asks is waited for, however long it takes.
        tokio::time::sleep(CALLS_PATIENCE * 3).await;
        assert!(!link.is_hung_up(), "what the backend asked is waited for");
        let told = format!(r#"{{"t":"told","id":{id},"ok":true,"value":"fetched"}}"#);
        writes.write_all(&framed(told.as_bytes())).await.expect("an answer which is written");
        assert_eq!(asking.await.expect("the task"), Ok(Bson::String("fetched".to_owned())));
        // Answered, nothing waits for the runner any more : it is let go.
        tokio::time::timeout(Duration::from_secs(5), letting_go).await.expect("let go in time").expect("the task");
        assert!(link.is_hung_up() && link.is_gone());
    }

    #[tokio::test]
    async fn a_link_which_is_told_so_sends_no_run_in_parts() {
        let (link, mut ends) = link_to(WITH_PARTS).await;
        let job = Job {
            admin: "a".to_owned(),
            admin_path: "p".to_owned(),
            codes: vec![Code { api_category: "INSTANCES".to_owned(), code: "c".into(), ..Code::default() }],
            req: doc! { "body": { "a": 1 }, "query": { "find": {} } },
            res: doc! { "errors": [], "output": [{ "n": 1 }] },
            plain: true,
            ..Job::default()
        };
        let done = br#"{"t":"done","id":#,"req":{},"res":{"errors":[],"shared":{},"headers":{},"warnings":[],"logs":[]},"plain":true}"#;
        // The runner said that it takes a run in parts : it is sent one, unless this process was told to send none.
        assert!(link.hello().parts);
        assert_eq!(link.in_parts(), !parts_are_off());
        if link.in_parts() {
            let (_, frame) = answered(&link, &mut ends, &job, done).await;
            let frame = String::from_utf8(frame).expect("text");
            assert!(
                frame.starts_with('=')
                    && frame[PARTS_HEAD..].starts_with(r#"{"t":"run","id":1,"admin":"a","adminPath":"p","#),
                "{frame}"
            );
            assert!(frame.ends_with(r#""res":{"errors":[],"output":0},"plain":true,"parts":["body",7,"query",11],"output":9}{"a":1}{"find":{}}[{"n":1}]"#), "{frame}");
        }
        // Told so, the link sends the run after it as one object : what a runner is sent which never said `parts`.
        link.without_parts();
        assert!(link.hello().parts && !link.in_parts());
        let (ran, frame) = answered(&link, &mut ends, &job, done).await;
        let id = run_of(&frame);
        assert_eq!(frame, run_message_with(id, &job, Form { in_parts: false }, Said::default(), &mut |_| None));
        let frame = String::from_utf8(frame).expect("text");
        assert!(
            frame.ends_with(
                r#""req":{"body":{"a":1},"query":{"find":{}}},"res":{"errors":[],"output":[{"n":1}]},"plain":true}"#
            ),
            "{frame}"
        );
        // Its answer is read as the answer of any run.
        assert_eq!(
            (ran.req, ran.res),
            (Document::new(), doc! { "errors": [], "shared": {}, "headers": {}, "warnings": [], "logs": [] })
        );
        // And it stays so.
        let (_, frame) = answered(&link, &mut ends, &job, done).await;
        assert_eq!(frame.first(), Some(&b'{'));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_piece_of_code_goes_whole_before_a_run_names_it_by_its_number() {
        const RUNS: usize = 32;
        let (link, (mut reads, mut writes)) = link_to(r#"{"t":"hello","v":1,"runtime":"test","refs":true}"#).await;
        let link = Arc::new(link);
        // A long text : the frame which carries it takes longer to write than the frames which name it.
        let job = Job {
            admin: "a".to_owned(),
            codes: vec![Code {
                api_category: "CUSTOM_APIS".to_owned(),
                code: "x".repeat(1 << 20).into(),
                ..Code::default()
            }],
            res: doc! { "errors": [] },
            plain: true,
            ..Job::default()
        };
        // Many runs at once on a link which named no piece yet.
        let runs: Vec<_> = (0..RUNS)
            .map(|_| {
                let (link, job) = (Arc::clone(&link), job.clone());
                tokio::spawn(
                    async move { link.run(&job, Arc::new(crate::NoCalls), Some(Duration::from_secs(10))).await },
                )
            })
            .collect();
        // The first frame the runner reads carries the piece, and every frame after it names the piece by its number.
        for at in 0..RUNS {
            let frame = said(&mut reads).await;
            let text = String::from_utf8_lossy(&frame);
            let expected =
                if at == 0 { r#""codes":[{"ref":1,"code":"x"# } else { r#""codes":[{"ref":1,"apiCategory""# };
            assert!(text.contains(expected), "frame {at} : {}", text.chars().take(200).collect::<String>());
            let done =
                format!(r#"{{"t":"done","id":{},"req":{{}},"res":{{"errors":[]}},"plain":true}}"#, run_of(&frame));
            writes.write_all(&framed(done.as_bytes())).await.expect("an answer which is written");
        }
        for run in runs {
            let ran = run.await.expect("the task");
            assert!(ran.is_ok(), "{ran:?}");
        }
    }

    /// A writer which keeps what each of its writes was handed.
    struct Writes(Arc<Mutex<Vec<Vec<u8>>>>);

    impl AsyncWrite for Writes {
        fn poll_write(
            self: std::pin::Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
            bytes: &[u8],
        ) -> std::task::Poll<std::io::Result<usize>> {
            self.0.lock().push(bytes.to_vec());
            std::task::Poll::Ready(Ok(bytes.len()))
        }

        fn poll_flush(
            self: std::pin::Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            std::task::Poll::Ready(Ok(()))
        }

        fn poll_shutdown(
            self: std::pin::Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            std::task::Poll::Ready(Ok(()))
        }
    }

    /// The writes of three frames to a runner which has `answering` runs to answer : the first frame is in the line,
    /// the two others are said by tasks of the same thread which run when the writer lets them.
    async fn writes_of_three_frames(answering: u64) -> Vec<Vec<u8>> {
        let writes = Arc::new(Mutex::new(Vec::new()));
        let runs: Runs = Arc::new(Mutex::new(HashMap::new()));
        for id in 0..answering {
            let (done, _) = oneshot::channel();
            runs.lock().insert(id, Pending { done, calls: Arc::new(crate::NoCalls) });
        }
        let (line, waiting) = mpsc::unbounded_channel();
        let writer: Writer = Box::new(Writes(Arc::clone(&writes)));
        let task = tokio::spawn(write_out(
            writer,
            waiting,
            Arc::new(AtomicBool::new(false)),
            runs,
            Arc::new(Mutex::new(HashMap::new())),
        ));
        line.send(b"one".to_vec()).expect("the line");
        for frame in [&b"two"[..], &b"six"[..]] {
            let line = line.clone();
            tokio::spawn(async move { line.send(frame.to_vec()).expect("the line") });
        }
        drop(line);
        task.await.expect("the writer");
        writes.lock().clone()
    }

    #[tokio::test(flavor = "current_thread")]
    async fn frames_said_while_the_runner_has_other_runs_to_answer_go_out_in_one_write() {
        assert_eq!(writes_of_three_frames(2).await, vec![b"onetwosix".to_vec()]);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_runner_with_nothing_else_to_answer_gets_its_frame_at_once() {
        assert_eq!(writes_of_three_frames(1).await, vec![b"one".to_vec(), b"twosix".to_vec()]);
    }
}
