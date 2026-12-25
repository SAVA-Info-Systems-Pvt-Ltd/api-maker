//! Lean code of an account, run in this process by QuickJS.
//!
//! The code of an account (a hook, a custom API) runs in a sandbox of its account : another process, reached over a
//! pipe, which a request crosses to and back. Most hooks only read their request and change it. Code which needs
//! nothing but what it is handed is **lean** (`am_code::lean` : found when the code is saved, sealed into it), and is
//! run here, where its request is : no pipe, no other process, no other thread. [`run`] runs it on the thread which
//! calls it, in the time a few lines of JavaScript take.
//!
//! A run leaves what the runner of a sandbox of JavaScript leaves for the same code on the same request
//! (`assets/lean.js` follows `runner.js` of `am-sandbox`) : the parts of `g.req` the code changed and `g.res`, as
//! JSON. Whenever that can not be said for sure the run is **given up** ([`Outcome::GivenUp`]) : nothing of it is
//! used, and its caller runs the code in its sandbox, as it always did. So lean code is only ever a faster way to
//! the same answer.
//!
//! What keeps one account from another, and code from the server :
//! - Each account has an engine of its own on each thread ([`Engine`]) : its own memory, with a limit, and its own
//!   JavaScript, which holds nothing of the machine (no file, no network, no variable of the process, no clock).
//! - A run has a time to end by ([`Run::budget`]) : code which takes longer is stopped, and its caller keeps such
//!   code in its sandbox from then on. The time is the clock's until the clock says it is over ; from there on it is
//!   the time the thread of the run ran : a run whose thread waited for a processor (a busy machine) is not taken
//!   for code which does not end.
//! - Nothing outlives a run : what code could keep is frozen (see `assets/lean.js`).
//!
//! What a run costs beside its code is mostly JSON : the parts of the request are read from their texts, and written
//! again when the run ends, to see which of them the code changed. Three things keep that to the part the code does
//! change. A part which is taken for only read ([`Shown::only_read`]) is frozen when it is read and kept by its text :
//! the next run which is handed the same text is handed that value, and a part which is still that value is not
//! written. The parts which are no object are handed over as the values they are ([`Said`]), and the form of a request
//! and the pieces of a run are known to the engine by a number after the first time ([`Parts::shown`]). And a text
//! which was once found to be what JSON writes is not read and written again to find that out.
//!
//! Lean code may ask `g.sys` for what only reads ([`Host::reads`]). A run does not wait for an answer here : it ends
//! with what it asked ([`Outcome::Asks`]), its caller answers, and the run is made again from its start with the
//! answers ([`Run::answers`]) : each is handed over as its own turn, in the order of the calls. Code is a function
//! of what it is called with and answered, so it asks the same again, and goes on from there. The engine is free
//! meanwhile : it is one per thread, and whoever answers may wait.
//!
//! For the same reason a run is not made at all when the engine remembers one of the same code, whose request was the
//! same in every part that run looked at ([`Remembered`]) : a custom API which reads nothing of its request, a hook
//! which looks at who calls, leave the same each time.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rquickjs::{Array, Context, Ctx, Function, Object, Persistent, Runtime, Value};

use crate::host::thrown;
use remembered::{Kind, ReadParts, Remembered, hash_of_form, hash_of_list};

mod remembered;

/// How lean code is run (see the file).
static LEAN: &str = include_str!("../assets/lean.js");
/// What JavaScript itself is made of, by name (see the file).
static INTRINSICS: &str = include_str!("../assets/lean_intrinsics.js");
/// What each of those things holds in the oldest Node.js a sandbox runs : written by running the list of
/// `lean_intrinsics.js` in that Node.js (`Reflect.ownKeys` of each thing, a symbol as `@@name`), on 2026-10-11 with
/// Node.js 18.20.8, which has nothing the Node.js 20 and the Bun 1.0 of the oldest sandboxes have not.
pub static BUILTINS: &str = include_str!("../assets/lean_builtins.json");
/// The most memory the engine of an account takes on a thread.
const MEMORY: usize = 32 << 20;
/// How much more an engine holds before it looks for what holds itself.
const GC_EVERY: usize = 4 << 20;
/// How deep lean code may call : the stack of QuickJS, inside the stack of the thread which runs it.
const STACK: usize = 256 << 10;
/// The most engines a thread keeps : the one used longest ago goes for a new one.
const MOST_ENGINES: usize = 32;
/// The most pieces of code an engine keeps : it is made anew beyond that.
const MOST_CODES: usize = 256;
/// An engine nothing used for this long goes when another one is made.
const IDLE: Duration = Duration::from_secs(600);
/// An engine which was used less than this long ago is not taken away for another account : making an engine costs
/// a hundred times a run, and a thread which serves more accounts than it keeps engines would make one per request.
/// The account which finds no room runs its code in its sandbox.
#[cfg(not(test))]
const BUSY: Duration = Duration::from_secs(30);
#[cfg(test)]
const BUSY: Duration = Duration::from_millis(300);

/// What lean code finds here.
#[derive(Debug, Clone, Copy)]
pub struct Host {
    /// The module `types` (the declarations of API Maker compiled, its enums), as CommonJS.
    pub types: &'static str,
    /// What lean code may name without declaring it : what stays of the engine (`am_code::lean::GLOBALS_OF_LEAN`).
    pub globals: &'static [&'static str],
    /// The calls of `g.sys` lean code may make, by the names a runner of a sandbox knows them by (`db.getAll`,
    /// `db.gen.getAllGen`) : the ones which only read. Any other call gives a run up.
    pub reads: &'static [&'static str],
}

/// The request of a run, as the engine asks for it : part by part, when the code reads it.
pub trait Parts {
    /// What `g.req` is made of.
    fn head(&self) -> Head;
    /// A part of `g.req`, as JSON. `None` for a name which is none.
    fn part(&self, key: &str) -> Option<String>;
    /// The parts of `g.req` in their order, each with how it comes ([`Shown`]) : what [`Parts::head`] says, without
    /// a text made of it. The engine then knows the form of the request by a number it gave it the first time, is
    /// handed the parts which are said at once as the values they are, and is told which parts are taken for only
    /// read. `false` for a request which is not told this way : the engine asks [`Parts::head`], and takes no part
    /// for only read.
    fn shown<'a>(&'a self, _into: &mut Vec<Shown<'a>>) -> bool {
        false
    }
}

/// A part of `g.req`, as [`Parts::shown`] tells it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shown<'a> {
    /// Its name in `g.req`.
    pub name: &'a str,
    /// How it comes to the engine.
    pub said: Said<'a>,
    /// No piece of the run is taken to write the part : the engine freezes what it reads of it, and keeps that by
    /// the text it was read from (see `assets/lean.js`, `closedOf`). It is a guess : code which writes the part all
    /// the same has its run given up ([`GivenUp::Frozen`]), and whoever made the run makes it again with no part
    /// taken for only read. Said of an object or a list, which is read when the code reads it.
    pub only_read: bool,
}

/// How a part of `g.req` comes to the engine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Said<'a> {
    /// Read when the code reads it ([`Parts::part`]) : an object, a list.
    Later,
    /// Said at once, as the value it is : what `JSON.parse` makes of the JSON [`Parts::head`] says of it. A text.
    Text(&'a str),
    /// A number JSON has a text for, which reads as this very number.
    Number(f64),
    /// Yes, or no.
    Flag(bool),
    /// `null`.
    Nothing,
    /// Said at once, and none of those (a date, an id, a number which is none of JSON) : the engine reads the JSON
    /// [`Parts::head`] says of the parts which are said at once.
    Other,
}

/// What `g.req` of a run is made of : its parts by name, and the ones which are said at once.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Head {
    /// The form of the request : for each part, whether it is read when the code reads it (`1` : an object, a
    /// list) or said at once (`0`), then the names of the parts in their order, as JSON :
    /// `110["body","params","requestId"]`. Requests of one form are made the same way : the engine finds out how
    /// once.
    pub form: String,
    /// The parts which are said at once, as JSON : `{"requestId":"01A"}`. Empty when there is none.
    pub plain: String,
}

/// A piece of lean code.
#[derive(Debug, Clone, Copy)]
pub struct Piece<'a> {
    /// What tells the piece from every other one : the same code is loaded once per engine.
    pub key: u64,
    /// Its JavaScript.
    pub code: &'a str,
    /// The names it declares at its top (`am_code::lean::Lean::top`).
    pub top: &'a [String],
    /// It has a source map.
    pub has_map: bool,
    /// The pieces after it run also when it returns something (`doNotReturnOnOutput`).
    pub keeps_on: bool,
    /// The code makes no promise (`am_code::lean::Lean::makes_no_promise`) : a run whose pieces all are so goes
    /// without the turns promises take, and is over when its last piece returns.
    pub makes_no_promise: bool,
    /// The same code with the function it gives no longer `async` (`am_code::lean::Lean::without_async`) : what
    /// such a run loads. `None` for code whose function is not `async` : it is loaded as it is.
    pub without_async: Option<&'a str>,
}

/// A run of lean code.
#[derive(Debug, Clone, Copy)]
pub struct Run<'a> {
    /// The account of the code : it has an engine of its own.
    pub account: &'a str,
    /// The pieces, in their order : they share `g.req` and `g.res`.
    pub pieces: &'a [Piece<'a>],
    /// Nobody keeps what the code logs.
    pub quiet: bool,
    /// `g.res`, as JSON.
    pub res: &'a str,
    /// How long the run may take.
    pub budget: Duration,
    /// A piece of the run asks `g.sys` for something (`am_code::lean::Lean::asks`) : code which does not has no
    /// `g.sys` here.
    pub asks: bool,
    /// An id of MongoDB the run is answered is made the id of the runner (`ObjectId` of `runner.js`) : its account
    /// has no class of ids of its own. Else such an answer gives the run up, unless it is handed back unseen.
    pub ids: bool,
    /// The answers of the calls the run made when it was run before, in the order of the calls : each as the text
    /// a runner of a sandbox is answered (`{"ok":true,"value":…,"logs":[…]}`, the value in the form which says
    /// what it is), or `{"ok":true,"handed":true,"logs":[…]}` for an answer the code hands back without looking at
    /// it ([`Outcome::Done::handed`]).
    pub answers: &'a [&'a str],
    /// The code hands back what it is answered without looking at it (`am_code::lean::Lean::hands_back`, one
    /// piece) : a run which has no answer yet and waits for one call is answered at once with what stands for
    /// the answer, and ends ([`Outcome::Done::handed`]) : its caller makes the call afterwards. When the answer is
    /// none which can be handed back (the call threw, it gave no object and no list), the caller runs the code again
    /// with the answer itself.
    pub hands_back: bool,
}

/// A call of `g.sys` a run made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    /// The call, as a runner of a sandbox names it : `db.getAll`.
    pub api: String,
    /// What it was called with : a list, as JSON in the form which says what a value is.
    pub args: String,
}

/// What a run left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// What the runner of a sandbox would leave : the parts of `g.req` the code changed and `g.res`.
    Done {
        /// The changed parts of `g.req`, as JSON : `None` when the code changed none.
        changed: Option<String>,
        /// `g.res`.
        res: Left,
        /// The calls of `g.sys` the run made, in their order : every one of them was answered.
        calls: Vec<Ask>,
        /// The call whose answer the code handed back without looking at it : that answer is the `output` of
        /// `g.res`, which says `null` in its place.
        handed: Option<usize>,
        /// Where the code logged that answer : those logs are the caller's to write.
        logged: Option<Logged>,
    },
    /// The run waits for the answers of calls it made : all of its calls, the answered ones first. Its caller
    /// answers the others, and runs it again with every answer.
    Asks(Vec<Ask>),
    /// Nothing : the code runs in its sandbox.
    GivenUp(GivenUp),
}

/// The logs of a run which hold the answer the code handed back without looking at it ([`Outcome::Done::handed`]) :
/// the code gave it to its logger on the way (`g.logger.log('rows ', rows); return rows;`). The logger writes an
/// object as `JSON.stringify(value, null, 4)` writes it : the JSON of the answer, with four spaces a level, which
/// the caller has and writes in each of those logs. Each says `''` meanwhile.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Logged {
    /// How many logs `g.res.logs` held when that answer was handed to the code : what its call logs comes there,
    /// before what the code logged afterwards.
    pub at: usize,
    /// Each log which holds the answer : its place in `g.res.logs`, and the texts around the answer, in their order
    /// (one more than the times the answer is in the log).
    pub logs: Vec<(usize, Vec<String>)>,
}

/// `g.res` as a run left it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Left {
    /// As JSON.
    Json(String),
    /// What the runner makes of an answer nothing was left in : [`UNTOUCHED`] for a run which started with
    /// `{"errors":[]}`.
    Untouched,
    /// The same for a run which started with `{}` : [`UNTOUCHED_EMPTY`].
    UntouchedEmpty,
    /// What the runner makes of `{"errors":[]}`, with what a piece of code returned and nothing else : its
    /// `output`, as JSON (`None` for an output JSON has no text for, a function), and `isReturnByUser`.
    Returned(Option<String>),
    /// The same for a run which started with `{}`.
    ReturnedEmpty(Option<String>),
}

/// `g.res` of a run which started with `{"errors":[]}` and whose code left nothing in it, as the runner writes it.
pub const UNTOUCHED: &str = r#"{"errors":[],"shared":{},"headers":{},"warnings":[],"logs":[]}"#;
/// The same for a run which started with `{}`.
pub const UNTOUCHED_EMPTY: &str = r#"{"shared":{},"headers":{},"errors":[],"warnings":[],"logs":[]}"#;

impl Left {
    /// `g.res` as JSON : the text the runner of a sandbox writes of it.
    #[must_use]
    pub fn json(&self) -> std::borrow::Cow<'_, str> {
        let returned = |output: &Option<String>| {
            output.as_ref().map(|output| format!(r#""output":{output},"#)).unwrap_or_default()
        };
        match self {
            Self::Json(json) => json.as_str().into(),
            Self::Untouched => UNTOUCHED.into(),
            Self::UntouchedEmpty => UNTOUCHED_EMPTY.into(),
            Self::Returned(output) => format!(
                r#"{{"errors":[],{}"shared":{{}},"headers":{{}},"warnings":[],"logs":[],"isReturnByUser":true}}"#,
                returned(output)
            )
            .into(),
            Self::ReturnedEmpty(output) => format!(
                r#"{{{}"shared":{{}},"headers":{{}},"errors":[],"warnings":[],"logs":[],"isReturnByUser":true}}"#,
                returned(output)
            )
            .into(),
        }
    }
}

/// Why a run was given up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GivenUp {
    /// This run met what is not sure (see `assets/lean.js`) : another run of the same code may not.
    Unsure(String),
    /// The same, after a part of the request was frozen for the run ([`Shown::only_read`]) : whatever it was given
    /// up for, the same run with no part taken for only read may not be. Nothing of this run is used either.
    Frozen(String),
    /// The code can not be loaded here : it is not lean after all.
    NotLean(String),
    /// The run did not end in its time.
    TooLong,
    /// The code waits for what never comes.
    Waits,
    /// The engine itself failed.
    Engine(String),
}

/// What makes the functions of `assets/lean.js` in a context. The file is strict code, as `runner.js` is : the
/// functions it takes from there behave as they do there (a write into what is no object throws, and is caught).
fn maker<'js>(context: &Ctx<'js>) -> rquickjs::Result<Function<'js>> {
    context.eval(LEAN)
}

/// The moment a process counts its time from.
fn started() -> Instant {
    static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *STARTED.get_or_init(Instant::now)
}

fn micros_since_start(moment: Instant) -> u64 {
    u64::try_from(moment.saturating_duration_since(started()).as_micros()).unwrap_or(u64::MAX).max(1)
}

/// The request of the run which goes on : the engine reads its parts from it.
type Slot = Rc<RefCell<Option<Rc<dyn Parts>>>>;

/// A form of requests the engine knows by a number : its parts in their order (the name of each, and whether it is
/// read when the code reads it), and the number.
type NumberedForm = (Box<[(Box<str>, bool)]>, i32);
/// The pieces of a run the engine knows by a number : each piece (its key, whether the pieces after it run when it
/// returned something, whether it has a source map), whether they run without promises, and the number.
type NumberedList = (Box<[(u64, bool, bool)]>, bool, i32);

/// QuickJS for the lean code of one account, on one thread.
struct Engine {
    // What is kept of the context goes before the context, which holds its runtime.
    loads: Persistent<Function<'static>>,
    runs: Persistent<Function<'static>>,
    takes: Persistent<Function<'static>>,
    delivers: Persistent<Function<'static>>,
    waits: Persistent<Function<'static>>,
    numbers_forms: Persistent<Function<'static>>,
    numbers_runs: Persistent<Function<'static>>,
    context: Context,
    /// The pieces of code which are loaded : each as it is, and without its `async` for the runs without promises.
    known: HashSet<(u64, bool)>,
    /// The forms of requests and the lists of pieces the engine knows by a number (`shapeId`, `runId` of
    /// `assets/lean.js`) : by a hash of what they are, and each as what it is (two things under one hash are two).
    /// -1 for the number : the engine numbers no more, and is told the thing itself every time.
    forms: RefCell<HashMap<u64, Vec<NumberedForm>>>,
    lists: RefCell<HashMap<u64, Vec<NumberedList>>>,
    remembered: Remembered,
    slot: Slot,
    /// When what runs has to stop, in microseconds since the process started : 0 for never.
    stop_at: Arc<AtomicU64>,
    /// QuickJS was told to stop what ran.
    stopped: Arc<AtomicBool>,
    /// How what runs is held to its time once the clock says that time is over ([`Watch`]).
    watch: Arc<Watch>,
    used: Instant,
}

/// What holds a run to its time once the clock says that time is over.
///
/// The clock also counts the time a thread waits for a processor : on a busy machine a run of a few microseconds can
/// be away for longer than a run may take, and code which is stopped for that never runs here again. So the first
/// time the clock says a run is over, how long its thread ran so far is noted, and the run is given its time once
/// more ; from then on it is stopped when its thread ran that long since, and not before. Where the system does not
/// say how long a thread ran, the clock decides alone, as it does (whatever the thread says) after many times the
/// time of a run.
#[derive(Default)]
struct Watch {
    /// How long the run may take, in microseconds.
    budget: AtomicU64,
    /// How long the thread of the run had run when the clock first said the run was over : 0 before that.
    ran_at_first: AtomicU64,
    /// When the run is stopped whatever its thread ran, in microseconds since the process started.
    last_at: AtomicU64,
}

/// How many times the time of a run the clock gives a run whose thread says it did not run that long.
const MOST_TIMES_ITS_TIME: u32 = 64;

/// How long this thread ran so far (not how long it has been there), in microseconds. `None` where the system does
/// not say. (The server also asks it of a run which the clock says was slow : `am_core::lean`.)
#[cfg(unix)]
pub fn thread_ran_micros() -> Option<u64> {
    let ran = rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime);
    let (seconds, nanos) = (u64::try_from(ran.tv_sec).ok()?, u64::try_from(ran.tv_nsec).ok()?);
    Some(seconds.saturating_mul(1_000_000).saturating_add(nanos / 1_000))
}

/// How long this thread ran so far : `None`, the system does not say it here.
#[cfg(not(unix))]
pub fn thread_ran_micros() -> Option<u64> {
    None
}

#[cfg(test)]
thread_local! {
    /// How long ago the clock is taken to have started for the next runs of this thread : a test makes a run one
    /// whose thread waited for a processor.
    static WAITED: std::cell::Cell<Duration> = const { std::cell::Cell::new(Duration::ZERO) };
    /// Every run of this thread is made, and nothing is remembered of it ([`Remembered`]) : what a test holds the runs
    /// which are not made against.
    static FORGETS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl Engine {
    fn new(host: &Host) -> Result<Self, String> {
        let said = |error: rquickjs::Error| error.to_string();
        let runtime = Runtime::new().map_err(said)?;
        runtime.set_memory_limit(MEMORY);
        runtime.set_max_stack_size(STACK);
        // What a run leaves behind is let go as it ends ; what holds itself waits for a walk through everything the
        // engine holds, which is made when this much more is held.
        runtime.set_gc_threshold(GC_EVERY);
        let stop_at: Arc<AtomicU64> = Arc::default();
        let stopped: Arc<AtomicBool> = Arc::default();
        let watch: Arc<Watch> = Arc::default();
        let (watched, told, held) = (Arc::clone(&stop_at), Arc::clone(&stopped), Arc::clone(&watch));
        runtime.set_interrupt_handler(Some(Box::new(move || {
            let at = watched.load(Ordering::Acquire);
            if at == 0 {
                return false;
            }
            let now = micros_since_start(Instant::now());
            if now <= at {
                return false;
            }
            // By the clock the time of the run is over : from here on it is held to the time its thread ran ([`Watch`]).
            let budget = held.budget.load(Ordering::Acquire);
            let over = match thread_ran_micros() {
                Some(ran) if budget != 0 && now <= held.last_at.load(Ordering::Acquire) => {
                    let first = held.ran_at_first.load(Ordering::Acquire);
                    if first == 0 {
                        held.ran_at_first.store(ran.max(1), Ordering::Release);
                        watched.store(now.saturating_add(budget), Ordering::Release);
                        false
                    } else {
                        let ran_since = ran.saturating_sub(first);
                        if ran_since < budget {
                            watched.store(now.saturating_add(budget - ran_since), Ordering::Release);
                        }
                        ran_since >= budget
                    }
                }
                _ => true,
            };
            if over {
                told.store(true, Ordering::Release);
            }
            over
        })));
        let context = Context::full(&runtime).map_err(said)?;
        let slot: Slot = Rc::default();
        let kept = context.with(|context| -> Result<_, String> {
            let asked = Rc::clone(&slot);
            let part = Function::new(context.clone(), move |key: String| -> Option<String> {
                asked.borrow().as_ref().and_then(|parts| parts.part(&key))
            })
            .map_err(said)?;
            let intrinsics: Function<'_> = context.eval(INTRINSICS).map_err(|error| thrown(&context, error))?;
            let config = Object::new(context.clone()).map_err(said)?;
            config.set("types", host.types).map_err(said)?;
            config.set("globals", host.globals.to_vec()).map_err(said)?;
            config.set("reads", host.reads.to_vec()).map_err(said)?;
            config.set("builtins", BUILTINS).map_err(said)?;
            config.set("intrinsics", intrinsics).map_err(said)?;
            let make = maker(&context).map_err(|error| thrown(&context, error))?;
            let made: Object<'_> = make.call((config, part)).map_err(|error| thrown(&context, error))?;
            // What of the engine could not be taken away would be there for the code : there is none (a test holds it).
            let left: Vec<String> = made.get("left").map_err(said)?;
            if !left.is_empty() {
                return Err(format!("the engine keeps what lean code must not find : {}", left.join(", ")));
            }
            let kept = |name: &str| -> Result<Persistent<Function<'static>>, String> {
                let function: Function<'_> = made.get(name).map_err(said)?;
                Ok(Persistent::save(&context, function))
            };
            Ok((
                kept("load")?,
                kept("run")?,
                kept("take")?,
                kept("deliver")?,
                kept("waiting")?,
                kept("shapeId")?,
                kept("runId")?,
            ))
        })?;
        let (loads, runs, takes, delivers, waits, numbers_forms, numbers_runs) = kept;
        Ok(Self {
            loads,
            runs,
            takes,
            delivers,
            waits,
            numbers_forms,
            numbers_runs,
            context,
            known: HashSet::new(),
            forms: RefCell::default(),
            lists: RefCell::default(),
            remembered: Remembered::default(),
            slot,
            stop_at,
            stopped,
            watch,
            used: Instant::now(),
        })
    }

    /// Loads the pieces of a run which are not loaded yet : `at_once` for a run without promises, whose pieces are
    /// loaded without their `async`.
    fn load(&mut self, pieces: &[Piece<'_>], at_once: bool) -> Result<(), String> {
        for piece in pieces {
            if self.known.contains(&(piece.key, at_once)) {
                continue;
            }
            let code = if at_once { piece.without_async.unwrap_or(piece.code) } else { piece.code };
            self.context.with(|context| -> Result<(), String> {
                let load = self.loads.clone().restore(&context).map_err(|error| error.to_string())?;
                load.call::<_, ()>((name_of(piece.key, at_once), code, piece.top.join(",")))
                    .map_err(|error| thrown(&context, error))
            })?;
            self.known.insert((piece.key, at_once));
        }
        Ok(())
    }

    /// Runs the pieces of a run, which are loaded, and gives what they left. `Err` for an engine which is not to be
    /// used again : what it ran was stopped, or it failed itself.
    fn run(&mut self, run: &Run<'_>, parts: &Rc<dyn Parts>, at_once: bool) -> Result<Outcome, GivenUp> {
        let flags = i32::from(run.quiet)
            | if run.asks { ASKS } else { 0 }
            | if at_once { AT_ONCE } else { 0 }
            | if run.ids { IDS } else { 0 };
        let mut shown = Vec::new();
        let shown = parts.shown(&mut shown).then_some(shown.as_slice());
        // What a run of the same code left for a request which was the same, in what that run looked at of it.
        let kind = shown.and_then(|shown| self.kind_of(run, shown, flags, at_once));
        let read = Rc::new(ReadParts::of(parts));
        if let (Some(kind), Some(shown)) = (&kind, shown)
            && let Some(left) = self.remembered.look(kind, shown, &read)
        {
            return Ok(left);
        }
        *self.slot.borrow_mut() = Some(Rc::clone(&read) as Rc<dyn Parts>);
        self.stopped.store(false, Ordering::Release);
        let now = Instant::now();
        self.watch.budget.store(u64::try_from(run.budget.as_micros()).unwrap_or(u64::MAX), Ordering::Release);
        self.watch.ran_at_first.store(0, Ordering::Release);
        self.watch
            .last_at
            .store(micros_since_start(now + run.budget.saturating_mul(MOST_TIMES_ITS_TIME)), Ordering::Release);
        #[cfg(not(test))]
        let by_the_clock = micros_since_start(now + run.budget);
        // (In a test the clock may be taken to have started earlier : `WAITED`.)
        #[cfg(test)]
        let by_the_clock = micros_since_start(now + run.budget)
            .saturating_sub(u64::try_from(WAITED.get().as_micros()).unwrap_or(u64::MAX))
            .max(1);
        self.stop_at.store(by_the_clock, Ordering::Release);
        let left = match self.ran(run, parts.as_ref(), shown, flags, at_once) {
            // Nothing waits to be run after a run without promises : such code can make no promise, and what did make
            // one is not what it was taken for. (Asked here : the runtime is held while its context is used.)
            Ok(_) if at_once && self.context.runtime().is_job_pending() => {
                Err(GivenUp::Engine("code which makes no promise left something to run".to_owned()))
            }
            left => left,
        };
        self.stop_at.store(0, Ordering::Release);
        *self.slot.borrow_mut() = None;
        if self.stopped.load(Ordering::Acquire) {
            return Err(GivenUp::TooLong);
        }
        let (left, touched) = left?;
        // (The first run of a kind has no numbers yet : the engine gave them on the way.)
        if let Some(shown) = shown
            && let Some(kind) = kind.or_else(|| self.kind_of(run, shown, flags, at_once))
        {
            self.remembered.keep(&kind, shown, &read, touched, &left);
        }
        Ok(left)
    }

    /// What a run is but for what its request says ([`Kind`]). `None` for a run nothing is remembered of : one which is
    /// made again with answers, and one whose pieces or whose request the engine knows by no number (yet).
    fn kind_of<'a>(&self, run: &Run<'a>, shown: &[Shown<'_>], flags: i32, at_once: bool) -> Option<Kind<'a>> {
        if !run.answers.is_empty() {
            return None;
        }
        #[cfg(test)]
        if FORGETS.get() {
            return None;
        }
        let list = self.known_list(hash_of_list(run.pieces, at_once), run.pieces, at_once)?;
        let form = self.known_form(hash_of_form(shown), shown)?;
        (list >= 0 && form >= 0).then_some(Kind { list, form, flags, hands_back: run.hands_back, res: run.res })
    }

    /// The number the engine knows the pieces of a run by, in their order : it is told them once, as the text
    /// which names them. `None` when it numbers no more, or does not take them : the run names them itself.
    fn list_of(&self, context: &Ctx<'_>, pieces: &[Piece<'_>], at_once: bool) -> Option<i32> {
        let hash = hash_of_list(pieces, at_once);
        if let Some(found) = self.known_list(hash, pieces, at_once) {
            return (found >= 0).then_some(found);
        }
        let number = self
            .numbers_runs
            .clone()
            .restore(context)
            .and_then(|numbers| numbers.call::<_, i32>((ids_of(pieces, at_once),)));
        let number = match number {
            Ok(number) => number,
            Err(error) => {
                // (What was thrown is taken out of the context : the run says the same itself.)
                let _ = thrown(context, error);
                return None;
            }
        };
        let mut lists = self.lists.borrow_mut();
        // (What the engine numbers no more is remembered too, so that it is not asked again : up to a bound.)
        if lists.len() < MOST_REMEMBERED {
            let of: Box<[(u64, bool, bool)]> =
                pieces.iter().map(|piece| (piece.key, piece.keeps_on, piece.has_map)).collect();
            lists.entry(hash).or_default().push((of, at_once, number));
        }
        (number >= 0).then_some(number)
    }

    /// The number the pieces of a run were given, when they were ([`Self::list_of`]) : -1 when they get none.
    fn known_list(&self, hash: u64, pieces: &[Piece<'_>], at_once: bool) -> Option<i32> {
        let is = |of: &[(u64, bool, bool)]| {
            of.len() == pieces.len()
                && of.iter().zip(pieces).all(|(of, piece)| *of == (piece.key, piece.keeps_on, piece.has_map))
        };
        let lists = self.lists.borrow();
        lists.get(&hash)?.iter().find(|(of, once, _)| *once == at_once && is(of)).map(|found| found.2)
    }

    /// The number the form of a request was given, when it was ([`Self::form_number`]) : -1 when it gets none.
    fn known_form(&self, hash: u64, shown: &[Shown<'_>]) -> Option<i32> {
        let is = |of: &[(Box<str>, bool)]| {
            of.len() == shown.len()
                && of
                    .iter()
                    .zip(shown)
                    .all(|((name, later), part)| **name == *part.name && *later == matches!(part.said, Said::Later))
        };
        self.forms.borrow().get(&hash)?.iter().find(|(of, _)| is(of)).map(|found| found.1)
    }

    /// The number the engine knows the form of a request by : it is told the form once ([`form_of`]). `None` when
    /// it numbers no more : the run is told the form itself.
    fn form_number(&self, context: &Ctx<'_>, shown: &[Shown<'_>]) -> Option<i32> {
        let hash = hash_of_form(shown);
        if let Some(found) = self.known_form(hash, shown) {
            return (found >= 0).then_some(found);
        }
        let number =
            self.numbers_forms.clone().restore(context).and_then(|numbers| numbers.call::<_, i32>((form_of(shown),)));
        let number = match number {
            Ok(number) => number,
            Err(error) => {
                let _ = thrown(context, error);
                return None;
            }
        };
        let mut forms = self.forms.borrow_mut();
        if forms.len() < MOST_REMEMBERED {
            let of: Box<[(Box<str>, bool)]> =
                shown.iter().map(|part| (Box::from(part.name), matches!(part.said, Said::Later))).collect();
            forms.entry(hash).or_default().push((of, number));
        }
        (number >= 0).then_some(number)
    }

    /// Makes a run : what it left, and which parts of its request it touched (`run.touched` of `assets/lean.js`).
    fn ran(
        &self,
        run: &Run<'_>,
        parts: &dyn Parts,
        shown: Option<&[Shown<'_>]>,
        flags: i32,
        at_once: bool,
    ) -> Result<(Outcome, i32), GivenUp> {
        let failed = |error: String| GivenUp::Engine(error);
        let (res, answers, hands_back) = (run.res, run.answers, run.hands_back);
        let pieces = run.pieces;
        self.context.with(|context| -> Result<(Outcome, i32), GivenUp> {
            let said_so = |error: rquickjs::Error| failed(error.to_string());
            let text = |text: &str| {
                rquickjs::String::from_str(context.clone(), text).map(rquickjs::String::into_value).map_err(said_so)
            };
            let number = |number: i32| Value::new_int(context.clone(), number);
            // The pieces : by the number the engine knows them by, or as the text which names them.
            let ids = match self.list_of(&context, pieces, at_once) {
                Some(known) => number(known),
                None => text(&ids_of(pieces, at_once))?,
            };
            // The request : told part by part, or as the texts which say what it is made of.
            let (form, said, closed) = if let Some(shown) = shown {
                let form = match self.form_number(&context, shown) {
                    Some(known) => number(known),
                    None => text(&form_of(shown))?,
                };
                // The parts which are said at once, as the values they are, in their order. One which is none of the
                // values JavaScript is handed here : all of them as the JSON the request says of them.
                let said = if shown.iter().any(|part| matches!(part.said, Said::Other)) {
                    text(&parts.head().plain)?
                } else {
                    let said = Array::new(context.clone()).map_err(said_so)?;
                    let mut at = 0;
                    for part in shown {
                        match part.said {
                            Said::Later | Said::Other => continue,
                            Said::Text(value) => said.set(at, value),
                            Said::Number(value) => said.set(at, value),
                            Said::Flag(value) => said.set(at, value),
                            Said::Nothing => said.set(at, rquickjs::Null),
                        }
                        .map_err(said_so)?;
                        at += 1;
                    }
                    said.into_value()
                };
                // The parts which are taken for only read : a bit for the place of each (`MOST_CLOSED` places).
                let closed = shown
                    .iter()
                    .enumerate()
                    .take(MOST_CLOSED)
                    .filter(|(_, part)| part.only_read && matches!(part.said, Said::Later))
                    .fold(0_i32, |closed, (at, _)| closed | (1 << at));
                (form, said, closed)
            } else {
                let head = parts.head();
                (text(&head.form)?, text(&head.plain)?, 0)
            };
            let run = self.runs.clone().restore(&context).map_err(|error| failed(error.to_string()))?;
            let over: Value<'_> =
                run.call((ids, flags, form, said, res, closed)).map_err(|error| failed(thrown(&context, error)))?;
            // A run without promises is over, and says what it left (`run` looks whether it left something to run).
            if let Some(left) = over.as_array() {
                return read(left).map_err(|error| failed(error.to_string()));
            }
            // The jobs of the promises of the code, until nothing is left to run. A job which fails was stopped : its
            // time is over.
            let turn = || -> Result<(), GivenUp> {
                loop {
                    let ran = context.drain_jobs();
                    if self.stopped.load(Ordering::Acquire) {
                        return Err(GivenUp::TooLong);
                    }
                    let Err(error) = ran else { return Ok(()) };
                    // (The engine stopped the job itself, its memory is used up : it is not to be used again.)
                    if error.into_value(&context).is_ok_and(|error| crate::host::of_the_engine(&error)) {
                        return Err(GivenUp::Engine("a job was stopped by the engine".to_owned()));
                    }
                }
            };
            turn()?;
            // What the run asked when it was run before : each answer is a turn of its own, as it is where the
            // answers arrive one by one, in the order of the calls.
            if !answers.is_empty() {
                let deliver = self.delivers.clone().restore(&context).map_err(|error| failed(error.to_string()))?;
                for (number, answer) in answers.iter().enumerate() {
                    let number = i32::try_from(number).map_err(|_| failed("a run with too many calls".to_owned()))?;
                    deliver.call::<_, ()>((number, *answer)).map_err(|error| failed(thrown(&context, error)))?;
                    turn()?;
                }
            } else if hands_back {
                // Code which hands back what its call is answered does nothing with the answer : the run ends with
                // what stands for it, before there is one.
                let waits = self.waits.clone().restore(&context).map_err(|error| failed(error.to_string()))?;
                let waiting: i32 = waits.call(()).map_err(|error| failed(thrown(&context, error)))?;
                if waiting == 1 {
                    let deliver = self.delivers.clone().restore(&context).map_err(|error| failed(error.to_string()))?;
                    deliver.call::<_, ()>((0, HANDED)).map_err(|error| failed(thrown(&context, error)))?;
                    turn()?;
                }
            }
            let take = self.takes.clone().restore(&context).map_err(|error| failed(error.to_string()))?;
            let left: Value<'_> = take.call(()).map_err(|error| failed(thrown(&context, error)))?;
            let Some(left) = left.into_array() else { return Ok((Outcome::GivenUp(GivenUp::Waits), UNKNOWN)) };
            read(&left).map_err(|error| failed(error.to_string()))
        })
    }
}

/// How a run is told that none of its pieces makes a promise (`flags` of `start` in `assets/lean.js`).
const AT_ONCE: i32 = 4;
/// How it is told that it asks `g.sys`, and that the ids of MongoDB it is answered are the ones of the runner.
const ASKS: i32 = 2;
const IDS: i32 = 8;
/// What a run is answered in the place of an answer it hands back unseen, before the answer is there.
const HANDED: &str = r#"{"ok":true,"handed":true,"logs":[]}"#;

/// How many parts of a request the engine can be told are taken for only read : a bit each (`MOST_CLOSED` of
/// `assets/lean.js`).
const MOST_CLOSED: usize = 30;
/// What a run touched which has no bit of its own (`UNKNOWN` of `assets/lean.js`) : a part beyond them, chance.
const UNKNOWN: i32 = 1 << MOST_CLOSED;
/// How many forms of requests, and how many lists of pieces, an engine remembers the number of (the engine itself
/// numbers fewer : `MOST_NUMBERED_SHAPES`, `MOST_NUMBERED_RUNS` of `assets/lean.js`).
const MOST_REMEMBERED: usize = 2048;

/// The name a piece of code is loaded under : another one without its `async`.
fn name_of(key: u64, at_once: bool) -> String {
    if at_once { format!("{key}s") } else { key.to_string() }
}

/// The pieces of a run as the engine is told them (`ids` of `start` in `assets/lean.js`) : each by its name, whether
/// the pieces after it run when it returned something, and whether it has a source map.
fn ids_of(pieces: &[Piece<'_>], at_once: bool) -> String {
    use std::fmt::Write as _;

    let mut ids = String::with_capacity(pieces.len() * 24);
    for (index, piece) in pieces.iter().enumerate() {
        if index > 0 {
            ids.push(',');
        }
        // Writing into a String never fails.
        let _ = write!(ids, "{}:{}:{}", name_of(piece.key, at_once), u8::from(piece.keeps_on), u8::from(piece.has_map));
    }
    ids
}

/// The form of a request as the engine is told it ([`Head::form`]), of its parts.
fn form_of(shown: &[Shown<'_>]) -> String {
    let mut form: String = shown.iter().map(|part| if matches!(part.said, Said::Later) { '1' } else { '0' }).collect();
    let names: Vec<&str> = shown.iter().map(|part| part.name).collect();
    form.push_str(&serde_json::to_string(&names).unwrap_or_default());
    form
}

/// What a run left, as `assets/lean.js` says it : `[0, changed, res, untouched]`, or `[1, why it was given up]`
/// (`[3, why]` after a part of the request was frozen for it). And which parts of its request it touched, which a run
/// that was not given up says last.
fn read(left: &Array<'_>) -> rquickjs::Result<(Outcome, i32)> {
    // The calls a run made : `[[api, what it was given], …]`, as JSON.
    let calls = |at: usize| -> rquickjs::Result<Vec<Ask>> {
        let written: String = left.get(at)?;
        let read: Vec<(String, String)> =
            serde_json::from_str(&written).map_err(|_| rquickjs::Error::new_from_js("string", "calls"))?;
        Ok(read.into_iter().map(|(api, args)| Ask { api, args }).collect())
    };
    let kind: i32 = left.get(0)?;
    if kind == 2 {
        return Ok((Outcome::Asks(calls(1)?), left.get(2)?));
    }
    // Given up after a part of the request was frozen for the run.
    if kind == 3 {
        return Ok((Outcome::GivenUp(GivenUp::Frozen(left.get(1)?)), UNKNOWN));
    }
    if kind != 0 {
        return Ok((Outcome::GivenUp(GivenUp::Unsure(left.get(1)?)), UNKNOWN));
    }
    let touched: i32 = left.get(left.len() - 1)?;
    let changed: String = left.get(1)?;
    let untouched: i32 = left.get(3)?;
    let returned = || -> rquickjs::Result<Option<String>> {
        let output: String = left.get(2)?;
        Ok((!output.is_empty()).then_some(output))
    };
    let res = match untouched {
        1 => Left::Untouched,
        2 => Left::UntouchedEmpty,
        3 => Left::Returned(returned()?),
        4 => Left::ReturnedEmpty(returned()?),
        _ => Left::Json(left.get(2)?),
    };
    // A run which asked `g.sys` says what it asked, which answer it handed back, and where it logged that answer.
    let (calls, handed, logged) = if left.len() > 5 {
        let handed: i32 = left.get(5)?;
        let logged: String = left.get(6)?;
        let logged = if logged.is_empty() {
            None
        } else {
            let (at, logs): (i64, Vec<(usize, Vec<String>)>) =
                serde_json::from_str(&logged).map_err(|_| rquickjs::Error::new_from_js("string", "logged"))?;
            // (-1 : the logs were no list when the answer was handed. The run then never logged it.)
            let at = usize::try_from(at).map_err(|_| rquickjs::Error::new_from_js("number", "logged"))?;
            Some(Logged { at, logs })
        };
        (calls(4)?, usize::try_from(handed).ok(), logged)
    } else {
        (Vec::new(), None, None)
    };
    let changed = (!changed.is_empty()).then(|| format!("{{{changed}}}"));
    Ok((Outcome::Done { changed, res, calls, handed, logged }, touched))
}

/// The engines of a thread, by account.
#[derive(Default)]
struct Engines {
    of: HashMap<String, Engine>,
}

impl Engines {
    /// The engine of an account, made when it is not there.
    fn engine(&mut self, host: &Host, account: &str) -> Result<&mut Engine, String> {
        if !self.of.contains_key(account) {
            // Room for it : what nothing used for long goes, and the one used longest ago when there are many.
            let now = Instant::now();
            self.of.retain(|_, engine| now.saturating_duration_since(engine.used) < IDLE);
            if self.of.len() >= MOST_ENGINES {
                let oldest = self
                    .of
                    .iter()
                    .min_by_key(|(_, engine)| engine.used)
                    .map(|(account, engine)| (account.clone(), engine.used));
                match oldest {
                    Some((oldest, used)) if now.saturating_duration_since(used) >= BUSY => {
                        self.of.remove(&oldest);
                    }
                    _ => return Err("every engine of this thread is in use by another account".to_owned()),
                }
            }
            self.of.insert(account.to_owned(), Engine::new(host)?);
        }
        self.of.get_mut(account).ok_or_else(|| "the engine of the account is not there".to_owned())
    }
}

thread_local! {
    static ENGINES: RefCell<Engines> = RefCell::new(Engines::default());
    /// The last run of this thread made its engine, or loaded code : it took the time of that as well.
    static COLD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The look ([`time_to_look`]) this thread made last.
    static LOOKED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many times the threads were asked to look at their engines ([`time_to_look`]).
static LOOKS: AtomicU64 = AtomicU64::new(0);

/// Asks every thread to let go of its engines nothing used for [`IDLE`], the next time it has nothing to do
/// ([`let_idle_engines_go`]) : called once a minute.
pub fn time_to_look() {
    LOOKS.fetch_add(1, Ordering::Relaxed);
}

/// Lets go of the engines of this thread nothing used for [`IDLE`], once after each [`time_to_look`] : for the runtime
/// of the server to call each time it parks a thread, which has nothing to do then (a look costs one read of a number
/// when there is none to make). Without it an engine goes only when its thread makes another one : a thread which runs
/// no lean code any more, or a server which is idle, keeps the engines of every account they ran (each some hundreds
/// of kilobytes) for as long as the process lives.
pub fn let_idle_engines_go() {
    let_engines_go(IDLE);
}

/// [`let_idle_engines_go`], for the engines nothing used for `idle`.
fn let_engines_go(idle: Duration) {
    let looks = LOOKS.load(Ordering::Relaxed);
    if LOOKED.get() == looks {
        return;
    }
    LOOKED.set(looks);
    let let_go = ENGINES.try_with(|engines| {
        // A run on this thread (none runs while it is parked) has them : the next look.
        let Ok(mut engines) = engines.try_borrow_mut() else { return false };
        let (before, now) = (engines.of.len(), Instant::now());
        engines.of.retain(|_, engine| now.saturating_duration_since(engine.used) < idle);
        engines.of.len() < before
    });
    // What they held goes back to the system, not only to the allocator of C (QuickJS takes its memory there).
    if matches!(let_go, Ok(true)) {
        crate::memory::give_back();
    }
}

/// Whether the last [`run`] of this thread made its engine or loaded code : how long it took says nothing about
/// how long a run of that code takes.
#[must_use]
pub fn last_run_was_cold() -> bool {
    COLD.get()
}

/// Runs lean code on this thread, on the request `parts` gives : what it left, or that the run was given up (see the
/// module). The pieces must be lean (`am_code::lean`) : what is run here finds nothing of the machine either way, but
/// only lean code leaves here what it leaves in its sandbox.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the request is the engine's for as long as the run goes on : who runs hands it over"
)]
pub fn run(host: &Host, run: &Run<'_>, parts: Rc<dyn Parts>) -> Outcome {
    ENGINES.with(|engines| {
        // A run inside a run of the same thread has no engine : it is given up.
        let Ok(mut engines) = engines.try_borrow_mut() else {
            return Outcome::GivenUp(GivenUp::Engine("the engine of this thread is in use".to_owned()));
        };
        // Too much code was loaded since the engine was made : a new one.
        if engines.of.get(run.account).is_some_and(|engine| engine.known.len() + run.pieces.len() > MOST_CODES) {
            engines.of.remove(run.account);
        }
        COLD.set(!engines.of.contains_key(run.account));
        let left = match engines.engine(host, run.account) {
            Ok(engine) => loaded_and_ran(engine, run, &parts),
            Err(error) => return Outcome::GivenUp(GivenUp::Engine(error)),
        };
        left.unwrap_or_else(|given_up| {
            // What the engine ran may be left half way : the next run has a new one.
            engines.of.remove(run.account);
            Outcome::GivenUp(given_up)
        })
    })
}

/// Loads and runs on an engine. `Err` : the engine is not to be used again.
fn loaded_and_ran(engine: &mut Engine, run: &Run<'_>, parts: &Rc<dyn Parts>) -> Result<Outcome, GivenUp> {
    engine.used = Instant::now();
    // Without promises when no piece makes one. (A call of `g.sys` is a promise.)
    let at_once = !run.asks && run.pieces.iter().all(|piece| piece.makes_no_promise);
    if run.pieces.iter().any(|piece| !engine.known.contains(&(piece.key, at_once))) {
        COLD.set(true);
    }
    // Code which does not load is an answer about the code, not about the engine : the engine stays.
    if let Err(why) = engine.load(run.pieces, at_once) {
        return Ok(Outcome::GivenUp(GivenUp::NotLean(why)));
    }
    engine.run(run, parts, at_once)
}

/// What making an engine costs, step by step, and what it holds : a measurement, for who changes `assets/lean.js`.
#[doc(hidden)]
#[must_use]
pub fn measured(host: &Host) -> String {
    let started = Instant::now();
    let Ok(runtime) = Runtime::new() else { return "no runtime".to_owned() };
    let Ok(context) = Context::full(&runtime) else { return "no context".to_owned() };
    let bare = started.elapsed();
    let held_bare = runtime.memory_usage().memory_used_size;
    drop(context);
    drop(runtime);
    let started = Instant::now();
    let Ok(engine) = Engine::new(host) else { return "no engine".to_owned() };
    let whole = started.elapsed();
    let held = engine.context.runtime().memory_usage().memory_used_size;
    format!("QuickJS alone {bare:?} and {held_bare} bytes ; an engine of lean code {whole:?} and {held} bytes")
}

/// How many engines this thread keeps : for tests.
#[must_use]
pub fn engines_of_this_thread() -> usize {
    ENGINES.with(|engines| engines.try_borrow().map_or(0, |engines| engines.of.len()))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use super::*;

    const TYPES: &str = "\"use strict\";\nfunction _export(target, all) { for (var name in all) Object.defineProperty(target, name, { enumerable: true, get: Object.getOwnPropertyDescriptor(all, name).get }); }\n_export(exports, { get EStatusCode() { return EStatusCode; } });\nvar EStatusCode = (function (E) { E[E[\"UNAUTHORIZED\"] = 401] = \"UNAUTHORIZED\"; E[E[\"BAD_REQUEST\"] = 400] = \"BAD_REQUEST\"; return E; })({});\n";
    const GLOBALS: [&str; 26] = [
        "undefined",
        "NaN",
        "Infinity",
        "Object",
        "Array",
        "String",
        "Number",
        "Boolean",
        "JSON",
        "Math",
        "isNaN",
        "isFinite",
        "parseInt",
        "parseFloat",
        "Symbol",
        "Map",
        "Set",
        "WeakMap",
        "WeakSet",
        "RegExp",
        "Promise",
        "BigInt",
        "encodeURIComponent",
        "decodeURIComponent",
        "encodeURI",
        "decodeURI",
    ];
    const READS: [&str; 6] =
        ["db.getAll", "db.getById", "db.count", "db.gen.getAllGen", "system.getSecret", "cache.getKey"];
    const HOST: Host = Host { types: TYPES, globals: &GLOBALS, reads: &READS };
    const BUDGET: Duration = Duration::from_secs(5);

    /// A request of a test : `g.req` as JSON, and which of its parts were asked for.
    struct Request {
        req: Json,
        asked: RefCell<Vec<String>>,
    }

    impl Parts for Request {
        fn head(&self) -> Head {
            let object = self.req.as_object().expect("an object");
            let keys: Vec<&String> = object.keys().collect();
            let is_lazy = |value: &Json| value.is_object() || value.is_array();
            let plain: serde_json::Map<String, Json> = object
                .iter()
                .filter(|(_, value)| !is_lazy(value))
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect();
            let lazy: String = object.values().map(|value| if is_lazy(value) { '1' } else { '0' }).collect();
            Head {
                form: format!("{lazy}{}", json!(keys)),
                plain: if plain.is_empty() { String::new() } else { Json::Object(plain).to_string() },
            }
        }

        fn part(&self, key: &str) -> Option<String> {
            self.asked.borrow_mut().push(key.to_owned());
            self.req.get(key).map(Json::to_string)
        }
    }

    fn hash(text: &str) -> u64 {
        text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
    }

    /// Runs pieces of code (each with the names of its top) for an account on a request : what they left, and the
    /// parts of the request which were read.
    fn ran_for(account: &str, codes: &[(&str, &[&str])], req: Json, res: &str, quiet: bool) -> (Outcome, Vec<String>) {
        let tops: Vec<Vec<String>> =
            codes.iter().map(|(_, top)| top.iter().map(|name| (*name).to_owned()).collect()).collect();
        let pieces: Vec<Piece<'_>> = codes
            .iter()
            .zip(&tops)
            .map(|((code, _), top)| Piece {
                key: hash(code),
                code,
                top,
                has_map: true,
                keeps_on: false,
                makes_no_promise: false,
                without_async: None,
            })
            .collect();
        let request = Rc::new(Request { req, asked: RefCell::default() });
        let outcome = run(
            &HOST,
            &Run {
                account,
                pieces: &pieces,
                quiet,
                res,
                budget: BUDGET,
                asks: false,
                ids: false,
                answers: &[],
                hands_back: false,
            },
            Rc::clone(&request) as Rc<dyn Parts>,
        );
        let asked = request.asked.borrow().clone();
        (outcome, asked)
    }

    fn ran(code: &str, req: Json) -> Outcome {
        ran_for("account", &[(code, &["main"])], req, r#"{"errors":[]}"#, false).0
    }

    fn done(outcome: Outcome) -> (Json, Json) {
        match outcome {
            Outcome::Done { changed, res, .. } => (
                serde_json::from_str(changed.as_deref().unwrap_or("{}")).expect("JSON"),
                serde_json::from_str(&res.json()).expect("JSON"),
            ),
            other => panic!("not done : {other:?}"),
        }
    }

    fn unsure(outcome: Outcome) -> String {
        match outcome {
            Outcome::GivenUp(GivenUp::Unsure(why)) => why,
            other => panic!("not given up as unsure : {other:?}"),
        }
    }

    fn request() -> Json {
        json!({
            "body": {},
            "params": { "apiPath": "shop", "collection": "customers" },
            "query": {},
            "headers": { "x-am-user-authorization": "token", "accept": "*/*" },
            "auth": { "authAMDB": { "customer_id": 2, "country": "India" } },
            "isApiRequestFromUser": true,
            "requestId": "01ABC",
            "reqInfo": { "apiCategory": "INSTANCES" },
            "apiUser": { "username": "u", "groupsDB": [{ "name": "all" }] },
            "postHooks": [],
            "stopExecutionOnReturn": true,
        })
    }

    /// A request which is told part by part ([`Parts::shown`]) : the parts named in `only_read` are taken for only
    /// read, and the ones named in `other` are said at once as what is none of the values the engine is handed.
    struct Told {
        of: Request,
        only_read: Vec<&'static str>,
        other: Vec<&'static str>,
    }

    impl Parts for Told {
        fn head(&self) -> Head {
            self.of.head()
        }

        fn part(&self, key: &str) -> Option<String> {
            self.of.part(key)
        }

        fn shown<'a>(&'a self, into: &mut Vec<Shown<'a>>) -> bool {
            for (name, value) in self.of.req.as_object().expect("an object") {
                let said = match value {
                    Json::Object(_) | Json::Array(_) => Said::Later,
                    _ if self.other.contains(&name.as_str()) => Said::Other,
                    Json::String(text) => Said::Text(text),
                    Json::Bool(flag) => Said::Flag(*flag),
                    Json::Null => Said::Nothing,
                    Json::Number(number) => number.as_f64().map_or(Said::Other, Said::Number),
                };
                into.push(Shown { name, said, only_read: self.only_read.contains(&name.as_str()) });
            }
            true
        }
    }

    /// Runs one piece of code for an account on a request which is told part by part : what it left, and the parts
    /// which were read. The run is made, whatever the engine remembers ([`told_remembering`]).
    fn told_for(
        account: &str,
        code: &str,
        req: Json,
        only_read: &[&'static str],
        other: &[&'static str],
    ) -> (Outcome, Vec<String>) {
        FORGETS.set(true);
        let told = told_remembering(account, code, req, only_read, other);
        FORGETS.set(false);
        told
    }

    /// [`told_for`], as a server runs code : not made when the engine remembers what it leaves.
    fn told_remembering(
        account: &str,
        code: &str,
        req: Json,
        only_read: &[&'static str],
        other: &[&'static str],
    ) -> (Outcome, Vec<String>) {
        let top = ["main".to_owned()];
        let pieces = [Piece {
            key: hash(code),
            code,
            top: &top,
            has_map: true,
            keeps_on: false,
            makes_no_promise: false,
            without_async: None,
        }];
        let request = Rc::new(Told {
            of: Request { req, asked: RefCell::default() },
            only_read: only_read.to_vec(),
            other: other.to_vec(),
        });
        let run = Run {
            account,
            pieces: &pieces,
            quiet: false,
            res: r#"{"errors":[]}"#,
            budget: BUDGET,
            asks: false,
            ids: false,
            answers: &[],
            hands_back: false,
        };
        let outcome = super::run(&HOST, &run, Rc::clone(&request) as Rc<dyn Parts>);
        let asked = request.of.asked.borrow().clone();
        (outcome, asked)
    }

    /// The parts of [`request`] which are objects and lists : each can be taken for only read.
    const OBJECTS: [&str; 8] = ["body", "params", "query", "headers", "auth", "reqInfo", "apiUser", "postHooks"];

    fn wrapped(body: &str) -> String {
        format!("\"use strict\";\nasync function main(g) {{\n{body}\n}}\nmodule.exports = main;")
    }

    const SCOPING: &str = "\"use strict\";
const _types = require(\"types\");
async function main(g) {
    if (!g.req.isApiRequestFromUser) return;
    const person = g.req.auth.authAMDB;
    if (!person) throw [{ code: _types.EStatusCode.UNAUTHORIZED, message: 'Sign in first.' }];
    const find = g.req.query.find ? typeof g.req.query.find === 'string' ? JSON.parse(g.req.query.find) : g.req.query.find : {};
    g.req.query.find = { $and: [find, { country: person.country }] };
}
module.exports = main;";

    #[test]
    fn a_hook_changes_its_request_and_only_what_it_reads_is_read() {
        let (outcome, asked) =
            ran_for("account", &[(SCOPING, &["_types", "main"])], request(), r#"{"errors":[]}"#, false);
        let (changed, res) = done(outcome);
        assert_eq!(changed, json!({ "query": { "find": { "$and": [{}, { "country": "India" }] } } }));
        assert_eq!(res, json!({ "errors": [], "shared": {}, "headers": {}, "warnings": [], "logs": [] }));
        // The headers, the parameters and the API user were never read : neither written nor compared.
        assert_eq!(asked, ["auth", "query"]);
        // A query which came as a text is read as the hook reads it.
        let mut with_find = request();
        with_find["query"] = json!({ "find": "{\"first_name\":\"NICK\"}" });
        let (changed, _) =
            done(ran_for("account", &[(SCOPING, &["_types", "main"])], with_find, r#"{"errors":[]}"#, false).0);
        assert_eq!(
            changed,
            json!({ "query": { "find": { "$and": [{ "first_name": "NICK" }, { "country": "India" }] } } })
        );
    }

    #[test]
    fn what_code_throws_is_the_errors_of_the_answer_as_the_runner_leaves_them() {
        let mut nobody = request();
        nobody["auth"] = json!({});
        let (changed, res) =
            done(ran_for("account", &[(SCOPING, &["_types", "main"])], nobody, r#"{"errors":[]}"#, false).0);
        assert_eq!(changed, json!({}));
        assert_eq!(res["errors"], json!([{ "code": 401, "message": "Sign in first." }]));
        // An object which is thrown is one error with the code of code which failed, as the runner makes it.
        let (_, res) = done(ran(
            "\"use strict\";\nasync function main(g) { throw { code: 403, message: 'No.', field: 'name' }; }\nmodule.exports = main;",
            request(),
        ));
        assert_eq!(res["errors"], json!([{ "code": 500, "message": "No." }]));
        // A number, and nothing at all.
        let (_, res) =
            done(ran("\"use strict\";\nasync function main(g) { throw 5; }\nmodule.exports = main;", request()));
        assert_eq!(res["errors"], json!([{ "code": 500, "message": 5 }]));
        let (_, res) =
            done(ran("\"use strict\";\nasync function main(g) { throw null; }\nmodule.exports = main;", request()));
        assert_eq!(res["errors"], json!([{ "code": 500, "message": null }]));
        // Errors the code leaves in `g.res.errors` are thrown for it.
        let (_, res) = done(ran(
            "\"use strict\";\nasync function main(g) { g.res.errors = [{ code: 422, message: 'Short.' }]; }\nmodule.exports = main;",
            request(),
        ));
        assert_eq!(res["errors"], json!([{ "code": 422, "message": "Short." }]));
        // A text which is thrown becomes an error of the engine in the runner : the run is given up.
        assert_eq!(
            unsure(ran("\"use strict\";\nasync function main(g) { throw 'no'; }\nmodule.exports = main;", request())),
            "a text was thrown"
        );
    }

    #[test]
    fn what_code_returns_and_leaves_in_res_is_what_the_runner_leaves() {
        let code = "\"use strict\";
async function main(g) {
    g.res.warnings = [{ code: 299, message: 'seen' }];
    g.res.headers = { 'X-Seen': 'yes' };
    g.res.statusCode = 201;
    g.logger.log('body ', g.req.body, 5, true);
    g.logger.warn('plain');
    return { ok: true, list: [1, undefined, () => 1], nothing: undefined };
}
module.exports = main;";
        let mut with_body = request();
        with_body["body"] = json!({ "name": "a" });
        let (changed, res) = done(ran(code, with_body.clone()));
        assert_eq!(changed, json!({}));
        assert_eq!(
            res,
            json!({
                "errors": [], "shared": {}, "headers": { "X-Seen": "yes" }, "warnings": [{ "code": 299, "message": "seen" }],
                "logs": ["body {\n    \"name\": \"a\"\n}5true", "plain"], "statusCode": 201,
                "output": { "ok": true, "list": [1, null, null] }, "isReturnByUser": true, "returnEvenIfOutputIsGenerated": true,
            })
        );
        // Nobody keeps the logs : none is written.
        let (_, res) = done(ran_for("account", &[(code, &["main"])], with_body, r#"{"errors":[]}"#, true).0);
        assert_eq!(res["logs"], json!([]));
        // The pieces of one run share the request and the answer, and stop at the first one which returns.
        let first = "\"use strict\";\nasync function main(g) { g.req.body.seen = 1; g.res.headers = { 'X-One': '1' }; }\nmodule.exports = main;";
        let second = "\"use strict\";\nasync function main(g) { g.req.body.seen += 1; return g.res.headers; }\nmodule.exports = main;";
        let third = "\"use strict\";\nasync function main(g) { g.req.body.seen = 100; }\nmodule.exports = main;";
        let (changed, res) = done(
            ran_for(
                "account",
                &[(first, &["main"]), (second, &["main"]), (third, &["main"])],
                request(),
                r#"{"errors":[]}"#,
                false,
            )
            .0,
        );
        assert_eq!(changed, json!({ "body": { "seen": 2 } }));
        // The headers of the answer are lower case once a piece ended.
        assert_eq!(res["output"], json!({ "x-one": "1" }));
    }

    #[test]
    fn a_part_which_is_set_or_added_goes_back_as_the_runner_sends_it() {
        // Set without being read, set to what it was, a new part, and one which is no object.
        let code = "\"use strict\";
async function main(g) {
    g.req.query = { limit: 5 };
    g.req.params = { apiPath: 'shop', collection: 'customers' };
    g.req.extra = [1, 2];
    g.req.requestId = 'other';
    g.req.auth.authAMDB.country = 'India';
}
module.exports = main;";
        let (outcome, asked) = ran_for("account", &[(code, &["main"])], request(), r#"{"errors":[]}"#, false);
        let (changed, _) = done(outcome);
        assert_eq!(changed, json!({ "query": { "limit": 5 }, "requestId": "other", "extra": [1, 2] }));
        // What was set before it was read is read once, to know whether it changed ; a new part is asked for, and
        // is none.
        assert_eq!(asked, ["auth", "params", "query", "extra"]);
        // A part which is no object is filled as the runner fills it.
        let code = "\"use strict\";\nasync function main(g) { g.req.body.added = true; }\nmodule.exports = main;";
        let mut empty = request();
        empty["body"] = Json::Null;
        let (changed, _) = done(ran(code, empty));
        assert_eq!(changed, json!({ "body": { "added": true } }));
        // The parts the runner makes when a request has none of them : they go back, after what was there.
        let code = "\"use strict\";\nasync function main(g) { g.req.query.seen = Object.keys(g.req); }\nmodule.exports = main;";
        let (changed, _) = done(ran(code, json!({ "requestId": "01A", "params": { "id": "5" } })));
        assert_eq!(
            changed,
            json!({ "body": {}, "query": { "seen": ["requestId", "params", "body", "query", "headers"] }, "headers": {} })
        );
        // A part which is set to nothing is no part of what goes back.
        let code = "\"use strict\";\nasync function main(g) { g.req.query = undefined; g.req.body = () => 1; return [g.req.query, typeof g.req.body, 'query' in g.req]; }\nmodule.exports = main;";
        let (changed, res) = done(ran(code, request()));
        assert_eq!((changed, &res["output"]), (json!({}), &json!([null, "function", true])));
        // An object made after the request reads its parts, and what is set on it is its own.
        let code = "\"use strict\";\nasync function main(g) { const after = Object.create(g.req); after.requestId = 'mine'; after.body = { own: true }; return [after.requestId, g.req.requestId, after.query === g.req.query, Object.keys(after), g.req.body]; }\nmodule.exports = main;";
        let (changed, res) = done(ran(code, request()));
        assert_eq!((changed, &res["output"]), (json!({}), &json!(["mine", "01ABC", true, ["requestId", "body"], {}])));
    }

    #[test]
    fn the_parts_of_a_request_are_there_for_good() {
        let wrapped =
            |body: &str| format!("\"use strict\";\nasync function main(g) {{\n{body}\n}}\nmodule.exports = main;");
        // A part can not be taken away, nor made a property of another kind : the engine refuses, the run is given
        // up, and the code runs in its sandbox, where it can.
        for body in [
            "delete g.req.apiUser;",
            "delete g.req.params; g.req.params = { again: 1 };",
            "delete g.req.requestId;",
            "Object.defineProperty(g.req, 'query', { value: { replaced: true }, enumerable: true, writable: true, configurable: true });",
            "Object.defineProperty(g.req, 'requestId', { value: 'x' });",
            "Object.defineProperties(g.req, { auth: { value: 1 } });",
        ] {
            assert_eq!(unsure(ran(&wrapped(body), request())), "the engine threw", "{body}");
        }
        // A request the code closed takes no value in a sandbox : the run is given up when one is set.
        assert_eq!(
            unsure(ran(&wrapped("Object.freeze(g.req); g.req.body = 1;"), request())),
            "a part of a request which was closed is set"
        );
        assert_eq!(
            unsure(ran(&wrapped("Object.preventExtensions(g.req); g.req.requestId = 'x';"), request())),
            "a part of a request which was closed is set"
        );
        assert_eq!(unsure(ran(&wrapped("Object.seal(g.req); g.req.extra = 1;"), request())), "the engine threw");
        // Read, it is what it is ; and what is inside a part is not closed with the request.
        let (changed, res) = done(ran(
            &wrapped(
                "Object.freeze(g.req); g.req.query.limit = 3; return [g.req.requestId, Object.keys(g.req).length];",
            ),
            request(),
        ));
        assert_eq!((changed, &res["output"]), (json!({ "query": { "limit": 3 } }), &json!(["01ABC", 11])));
        // What reads and sets the parts is not found by code.
        assert_eq!(
            unsure(ran(&wrapped("return Object['getOwnProperty' + 'Descriptor'](g.req, 'body');"), request())),
            "Object.getOwnPropertyDescriptor"
        );
        assert_eq!(
            unsure(ran(&wrapped("return g.req['__lookup' + 'Getter__']('body');"), request())),
            "Object.prototype.__lookupGetter__"
        );
    }

    #[test]
    fn nothing_of_a_run_is_on_the_request_of_the_next_one() {
        // The requests of one form share one object in an engine : each run finds it as a request is, whatever the
        // run before left on it or did to it.
        let wrapped =
            |body: &str| format!("\"use strict\";\nasync function main(g) {{\n{body}\n}}\nmodule.exports = main;");
        let looks = wrapped(
            "return [Object.keys(g.req), g.req.body, g.req.query, g.req.requestId, g.req.extra, g.req.inherited, g.req.stuck, typeof g.req.auth];",
        );
        let found = |account: &str| {
            done(ran_for(account, &[(&looks, &["main"])], request(), "{}", false).0).1["output"].clone()
        };
        let fresh = found("fresh");
        assert_eq!(fresh[0].as_array().map(Vec::len), Some(11));
        assert_eq!(fresh, json!([fresh[0].clone(), {}, {}, "01ABC", null, null, null, "object"]));
        for (account, body) in [
            (
                "adds",
                "g.req.extra = { secret: 1 }; g.req[Symbol.for('hidden')] = 2; g.req.body.leak = 1; g.req.query = { leak: 2 }; g.req.requestId = 'leak';",
            ),
            (
                "stuck",
                "Object.defineProperty(g.req, 'stuck', { value: 'leak', enumerable: true }); g.req.body.leak = 1;",
            ),
            ("closed", "g.req.body.leak = 1; Object.freeze(g.req);"),
            ("sealed", "g.req.extra = 1; Object.seal(g.req);"),
            ("kind", "Object.setPrototypeOf(g.req, { inherited: 'leak' }); g.req.query.leak = g.req.inherited;"),
            ("thrown", "g.req.extra = 1; g.req.body.leak = 1; throw [{ code: 400, message: 'no' }];"),
            ("given-up", "g.req.extra = 1; g.req.body.leak = 1; return g.req.body.missing.name;"),
        ] {
            // Twice : the object which is handed on after the first run is the one the second one changes.
            for _ in 0..2 {
                let _ = ran_for(account, &[(&wrapped(body), &["main"])], request(), "{}", false);
                assert_eq!(found(account), fresh, "{account}");
            }
        }
        // What a run added goes back as what it changed, a name it can not be taken off the object by included.
        let (changed, _) = done(ran(
            &wrapped("Object.defineProperty(g.req, 'stuck', { value: 'kept', enumerable: true }); g.req.more = 1;"),
            request(),
        ));
        assert_eq!(changed, json!({ "stuck": "kept", "more": 1 }));
        // Requests of another form have an object of their own.
        let other = json!({ "body": { "b": 1 }, "requestId": "02" });
        let (_, res) = done(ran_for("fresh", &[(&looks, &["main"])], other, "{}", false).0);
        assert_eq!(
            res["output"],
            json!([["body", "requestId", "query", "params", "headers"], { "b": 1 }, {}, "02", null, null, null, "undefined"])
        );
        assert_eq!(found("fresh"), fresh);
    }

    #[test]
    fn what_is_not_sure_gives_the_run_up() {
        let wrapped =
            |body: &str| format!("\"use strict\";\nasync function main(g) {{\n{body}\n}}\nmodule.exports = main;");
        for (body, why) in [
            // What the engine throws itself.
            ("return g.req.body.missing.name;", "the engine threw"),
            ("return JSON.parse('{');", "the engine threw"),
            ("g.req.body.self = g.req.body; ", "what the code left can not be written"),
            ("return 5n;", "what the code left can not be written"),
            // What the engines answer differently, however it is reached.
            ("return ['b', 'a'].sort((a, b) => a['locale' + 'Compare'](b));", "String.prototype.localeCompare"),
            ("return (5)['toLocale' + 'String']();", "Number.prototype.toLocaleString"),
            ("return Math['po' + 'w'](2, 0.5);", "Math.pow"),
            ("return [3, 1, 2].sort((a, b) => a > b);", "a comparison of sort which is no number"),
            ("return '' + main;", "Function.prototype.toString"),
            ("return Object['isFro' + 'zen'](main);", "Object.isFrozen"),
            ("return Object['getOwnProperty' + 'Names'](g.req).length;", "Object.getOwnPropertyNames"),
            // What the engine threw, handed to a function of the code by a promise.
            (
                "const broken = async () => g.req.body.missing.name; return await broken()['th' + 'en'](null, e => 'caught');",
                "the engine threw",
            ),
            (
                "const broken = async () => g.req.body.missing.name; return await broken()['cat' + 'ch'](e => 'caught');",
                "the engine threw",
            ),
            (
                "const broken = async () => g.req.body.missing.name; return (await Promise['allSet' + 'tled']([broken()]))[0].status;",
                "the engine threw",
            ),
            // What only a sandbox has.
            ("return g['sh' + 'ared'];", "g.shared"),
            ("return g['s' + 'ys'].db;", "g.sys"),
            // Nothing which outlives the run can be changed.
            ("Object['proto' + 'type'].seen = 1;", "the engine threw"),
            ("[]['con' + 'structor'].prototype.seen = 1;", "the engine threw"),
            ("JSON.parse = () => 1;", "the engine threw"),
            ("main.count = 1;", "the engine threw"),
        ] {
            assert_eq!(unsure(ran(&wrapped(body), request())), why, "{body}");
        }
        // No code is made of text, and nothing of the engine or of the machine is there by a name.
        for body in [
            "return (() => 1)['con' + 'structor']('return 1')();",
            "return (async () => 1)['con' + 'structor']('return 1')();",
        ] {
            assert_eq!(unsure(ran(&wrapped(body), request())), "the engine threw", "{body}");
        }
        // Code which waits for what never comes.
        assert_eq!(ran(&wrapped("await new Promise(() => {});"), request()), Outcome::GivenUp(GivenUp::Waits));
        // The engine is there for the next run of the account.
        assert_eq!(done(ran(&wrapped("return 1;"), request())).1["output"], json!(1));
    }

    #[test]
    fn code_which_does_not_load_is_not_lean() {
        let loaded = |code: &str, top: &[&str]| ran_for("account", &[(code, top)], request(), "{}", false).0;
        let Outcome::GivenUp(GivenUp::NotLean(why)) = loaded("\"use strict\";\nmodule.exports = 5;", &[]) else {
            panic!("loaded")
        };
        assert_eq!(why, "what the code gives is no function");
        assert!(matches!(loaded("\"use strict\";\nlet a = ;", &[]), Outcome::GivenUp(GivenUp::NotLean(_))));
        // A name of its top the code does not declare.
        assert!(matches!(
            loaded("\"use strict\";\nasync function main(g) {}\nmodule.exports = main;", &["main", "other"]),
            Outcome::GivenUp(GivenUp::NotLean(_))
        ));
        // What the top of the code names and the engine does not have : the code was not checked, it does not load.
        assert!(matches!(
            ran(
                "\"use strict\";\nconst at = Date.now();\nasync function main(g) {}\nmodule.exports = main;",
                request()
            ),
            Outcome::GivenUp(GivenUp::NotLean(_))
        ));
        assert!(matches!(
            ran(
                "\"use strict\";\nconst fs = require('fs');\nasync function main(g) {}\nmodule.exports = main;",
                request()
            ),
            Outcome::GivenUp(GivenUp::NotLean(_))
        ));
    }

    #[test]
    fn code_which_does_not_end_is_stopped_and_the_next_run_has_a_new_engine() {
        let looping = "\"use strict\";\nasync function main(g) { for (;;) {} }\nmodule.exports = main;";
        let pieces = [Piece {
            key: hash(looping),
            code: looping,
            top: &[],
            has_map: false,
            keeps_on: false,
            makes_no_promise: false,
            without_async: None,
        }];
        let request_of = || Rc::new(Request { req: request(), asked: RefCell::default() }) as Rc<dyn Parts>;
        let started = Instant::now();
        let stopped = run(
            &HOST,
            &Run {
                account: "slow",
                pieces: &pieces,
                quiet: false,
                res: "{}",
                budget: Duration::from_millis(30),
                asks: false,
                ids: false,
                answers: &[],
                hands_back: false,
            },
            request_of(),
        );
        assert_eq!(stopped, Outcome::GivenUp(GivenUp::TooLong));
        assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
        // So is code which never ends inside the jobs of its promises.
        let spinning = "\"use strict\";\nasync function main(g) { for (;;) await null; }\nmodule.exports = main;";
        let pieces = [Piece {
            key: hash(spinning),
            code: spinning,
            top: &[],
            has_map: false,
            keeps_on: false,
            makes_no_promise: false,
            without_async: None,
        }];
        let stopped = run(
            &HOST,
            &Run {
                account: "slow",
                pieces: &pieces,
                quiet: false,
                res: "{}",
                budget: Duration::from_millis(30),
                asks: false,
                ids: false,
                answers: &[],
                hands_back: false,
            },
            request_of(),
        );
        assert_eq!(stopped, Outcome::GivenUp(GivenUp::TooLong));
        // The account runs code again afterwards.
        let (outcome, _) = ran_for(
            "slow",
            &[("\"use strict\";\nasync function main(g) { return 2; }\nmodule.exports = main;", &["main"])],
            request(),
            "{}",
            false,
        );
        assert_eq!(done(outcome).1["output"], json!(2));
        // Memory has a limit too : what takes more is given up.
        let hungry = "\"use strict\";\nasync function main(g) { const all = []; for (;;) all.push(new Array(100000).fill('x')); }\nmodule.exports = main;";
        let pieces = [Piece {
            key: hash(hungry),
            code: hungry,
            top: &[],
            has_map: false,
            keeps_on: false,
            makes_no_promise: false,
            without_async: None,
        }];
        let outcome = run(
            &HOST,
            &Run {
                account: "hungry",
                pieces: &pieces,
                quiet: false,
                res: "{}",
                budget: BUDGET,
                asks: false,
                ids: false,
                answers: &[],
                hands_back: false,
            },
            request_of(),
        );
        assert!(matches!(outcome, Outcome::GivenUp(_)), "{outcome:?}");
    }

    #[test]
    fn a_run_whose_thread_waited_for_a_processor_is_not_taken_for_code_which_does_not_end() {
        let request_of = || Rc::new(Request { req: request(), asked: RefCell::default() }) as Rc<dyn Parts>;
        let run_of = |pieces: &[Piece<'_>], budget: Duration| {
            run(
                &HOST,
                &Run {
                    account: "waited",
                    pieces,
                    quiet: false,
                    res: "{}",
                    budget,
                    asks: false,
                    ids: false,
                    answers: &[],
                    hands_back: false,
                },
                request_of(),
            )
        };
        // Code which takes a while, and far less than a run may take.
        let counts = "\"use strict\";\nasync function main(g) { let sum = 0; for (let i = 0; i < 300000; i++) sum += i; return sum; }\nmodule.exports = main;";
        let counting = [Piece {
            key: hash(counts),
            code: counts,
            top: &[],
            has_map: false,
            keeps_on: false,
            makes_no_promise: false,
            without_async: None,
        }];
        // As if the clock had started long before the run : whenever the engine looks, the clock says the time of
        // the run is over. Its thread ran for a moment only : the run goes on, and ends.
        WAITED.set(BUDGET + Duration::from_secs(60));
        let outcome = run_of(&counting, BUDGET);
        if thread_ran_micros().is_some() {
            assert_eq!(done(outcome).1["output"], json!(44_999_850_000_i64));
        } else {
            // (A system which does not say how long a thread ran : the clock decides alone, as before.)
            assert_eq!(outcome, Outcome::GivenUp(GivenUp::TooLong));
        }
        // Code which does not end is stopped all the same : by the time its thread ran, soon after the time of a run.
        let looping = "\"use strict\";\nasync function main(g) { for (;;) {} }\nmodule.exports = main;";
        let pieces = [Piece {
            key: hash(looping),
            code: looping,
            top: &[],
            has_map: false,
            keeps_on: false,
            makes_no_promise: false,
            without_async: None,
        }];
        let started = Instant::now();
        assert_eq!(run_of(&pieces, Duration::from_millis(30)), Outcome::GivenUp(GivenUp::TooLong));
        assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
        WAITED.set(Duration::ZERO);
        // And without any wait : within twice the time of a run.
        let started = Instant::now();
        assert_eq!(run_of(&pieces, Duration::from_millis(30)), Outcome::GivenUp(GivenUp::TooLong));
        assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
    }

    #[test]
    fn nothing_outlives_a_run_and_accounts_do_not_meet() {
        // What code declares at its top is frozen once it is loaded.
        let keeps = "\"use strict\";\nconst seen = { count: 0, list: [] };\nfunction helper() {}\nasync function main(g) { seen.count += 1; return seen.count; }\nmodule.exports = main;";
        assert_eq!(
            unsure(ran_for("one", &[(keeps, &["seen", "helper", "main"])], request(), "{}", false).0),
            "the engine threw"
        );
        let pushes = "\"use strict\";\nconst seen = { list: [] };\nasync function main(g) { seen.list.push(1); return seen.list.length; }\nmodule.exports = main;";
        assert_eq!(
            unsure(ran_for("one", &[(pushes, &["seen", "main"])], request(), "{}", false).0),
            "the engine threw"
        );
        let marks = "\"use strict\";\nfunction helper() {}\nasync function main(g) { helper.count = 1; }\nmodule.exports = main;";
        assert_eq!(
            unsure(ran_for("one", &[(marks, &["helper", "main"])], request(), "{}", false).0),
            "the engine threw"
        );
        // The module `types` is the same for every piece of an account, and nothing writes into it.
        let writes = "\"use strict\";\nconst _types = require(\"types\");\nasync function main(g) { _types.EStatusCode.UNAUTHORIZED = 200; }\nmodule.exports = main;";
        assert_eq!(
            unsure(ran_for("one", &[(writes, &["_types", "main"])], request(), "{}", false).0),
            "the engine threw"
        );
        let reads = "\"use strict\";\nconst _types = require(\"types\");\nasync function main(g) { return [_types.EStatusCode.UNAUTHORIZED, _types.EStatusCode[400], require('store-types') === _types]; }\nmodule.exports = main;";
        assert_eq!(
            done(ran_for("one", &[(reads, &["_types", "main"])], request(), "{}", false).0).1["output"],
            json!([401, "BAD_REQUEST", true])
        );
        // Two accounts have two engines on a thread.
        let before = engines_of_this_thread();
        let _ = ran_for("account-a", &[(reads, &["_types", "main"])], request(), "{}", false);
        let _ = ran_for("account-b", &[(reads, &["_types", "main"])], request(), "{}", false);
        assert_eq!(engines_of_this_thread(), before + 2);
    }

    /// How many runs of an account were not made on this thread, for what another one left.
    fn given_to(account: &str) -> u64 {
        ENGINES.with(|engines| engines.borrow().of.get(account).map_or(0, |engine| engine.remembered.given))
    }

    /// Runs code on requests one after the other, twice, on an engine which remembers : each run left what the same run
    /// leaves when it is made. How many were not made is given back.
    fn remembered_as_made(account: &str, body: &str, requests: &[Json]) -> u64 {
        let code = wrapped(body);
        let before = given_to(account);
        for round in 0..2 {
            for req in requests {
                let (left, _) = told_remembering(account, &code, req.clone(), &["auth", "headers"], &[]);
                let (made, _) = told_for(account, &code, req.clone(), &["auth", "headers"], &[]);
                assert_eq!(left, made, "round {round} : {body}\n{req}");
            }
        }
        given_to(account) - before
    }

    /// Requests of one form and of others, which differ in one part each.
    fn requests_of_many_kinds() -> Vec<Json> {
        let with = |name: &str, value: Json| {
            let mut req = request();
            req[name] = value;
            req
        };
        let without = |name: &str| {
            let mut req = request();
            req.as_object_mut().expect("an object").remove(name);
            req
        };
        vec![
            request(),
            with("requestId", json!("02XYZ")),
            with("requestId", json!("")),
            with("query", json!({ "a": 1 })),
            with("query", json!({ "a": 1, "b": "2" })),
            with("body", json!({ "name": "x", "tags": ["a", "b"] })),
            with("body", json!([1, 2])),
            // A body which is said at once : one which says nothing is made anew by the runner.
            with("body", json!(null)),
            with("body", json!("")),
            with("body", json!(0)),
            with("body", json!("a text")),
            without("body"),
            without("query"),
            with("isApiRequestFromUser", json!(false)),
            with("auth", json!({ "authAMDB": { "customer_id": 3, "country": "Nepal" } })),
            with("auth", json!({})),
            with("headers", json!({ "accept": "*/*", "x-am-request-id": "7" })),
            with("stopExecutionOnReturn", json!(false)),
            with("query", json!({ "long": "x".repeat(9000) })),
        ]
    }

    #[test]
    fn a_run_which_is_not_made_left_what_it_leaves_when_it_is() {
        let requests = requests_of_many_kinds();
        for (number, (body, some_given)) in [
            ("", true),
            ("return { message: 'Hello', list: [1, undefined], nothing: undefined };", true),
            ("throw [{ code: 401, message: 'No.' }];", true),
            ("g.logger.log('a', { b: 1 }); g.res.headers = { 'X-One': '1' }; return 5;", true),
            // What is read, of objects and of values which are said at once.
            ("return g.req.requestId;", true),
            ("return [g.req.query.a, g.req.isApiRequestFromUser];", true),
            ("if (g.req.auth.authAMDB) { return g.req.auth.authAMDB.country; }", true),
            // More is read of some requests than of others.
            ("if (g.req.isApiRequestFromUser) { return g.req.query; } return g.req.requestId;", true),
            ("return g.req.query.a ? g.req.body : g.req.query.b ? g.req.headers : 1;", true),
            // What is set : whether it changed is a matter of what it was.
            ("g.req.requestId = '02XYZ';", true),
            ("g.req.isApiRequestFromUser = false;", true),
            ("g.req.query = { a: 1 };", true),
            ("g.req.query.a = 1;", true),
            ("g.req.body = null;", true),
            ("g.req.extra = [1]; g.req.auth = {};", true),
            // Through an object made after the request, and of all of it.
            ("const other = Object.create(g.req); other.requestId = 'x'; return [other.requestId, other.query];", true),
            ("return Object.keys(g.req).length;", true),
            ("return 'body' in g.req;", true),
            ("return JSON.stringify(g.req);", true),
            // What goes on after the code returned.
            ("Promise.resolve().then(() => 1).then(() => { g.req.query.late = g.req.requestId; }); return 1;", true),
            ("await null; g.req.query.b = 3; return g.req.query;", true),
            // Given up : nothing is remembered of it.
            ("return ''.localeCompare('a');", false),
        ]
        .into_iter()
        .enumerate()
        {
            let given = remembered_as_made(&format!("remembers {}", number % 8), body, &requests);
            assert_eq!(given > 0, some_given, "{given} runs were not made : {body}");
        }
    }

    #[test]
    fn code_which_asks_for_chance_is_run_each_time() {
        let code = wrapped("return Math.random();");
        let left: Vec<Json> = (0..6)
            .map(|_| done(told_remembering("chance", &code, request(), &[], &[]).0).1["output"].clone())
            .collect();
        assert!(left.iter().enumerate().all(|(at, one)| !left[..at].contains(one)), "{left:?}");
        assert_eq!(given_to("chance"), 0);
        // Only in the way which asks for it : the other one says nothing of chance.
        let code = wrapped("return g.req.query.a ? Math.random() : 1;");
        for _ in 0..3 {
            assert_eq!(done(told_remembering("chance too", &code, request(), &[], &[]).0).1["output"], json!(1));
        }
        assert_eq!(given_to("chance too"), 2);
        let mut asks = request();
        asks["query"] = json!({ "a": 1 });
        let one = done(told_remembering("chance too", &code, asks.clone(), &[], &[]).0).1["output"].clone();
        let other = done(told_remembering("chance too", &code, asks, &[], &[]).0).1["output"].clone();
        assert_ne!(one, other);
    }

    #[test]
    fn nothing_is_looked_up_for_long_when_no_two_requests_are_the_same() {
        let code = wrapped("return g.req.requestId;");
        for number in 0..400 {
            let mut req = request();
            req["requestId"] = json!(format!("id {number}"));
            let (_, res) = done(told_remembering("never twice", &code, req, &[], &[]).0);
            assert_eq!(res["output"], json!(format!("id {number}")));
        }
        let (rests, bytes) = ENGINES.with(|engines| {
            let engines = engines.borrow();
            let engine = engines.of.get("never twice").expect("an engine");
            (engine.remembered.rests(), engine.remembered.bytes())
        });
        assert!(rests > 3000, "{rests}");
        assert_eq!(bytes, 0, "what was kept went");
        assert_eq!(given_to("never twice"), 0);
    }

    #[test]
    fn what_an_engine_remembers_has_a_size() {
        let code = wrapped("return g.req.query;");
        let of = |number: usize| {
            let mut req = request();
            req["query"] = json!({ "text": format!("{number} {}", "x".repeat(1500)) });
            req
        };
        for number in 0..200 {
            // Each twice : they are worth remembering.
            for _ in 0..2 {
                let (_, res) = done(told_remembering("much", &code, of(number), &[], &[]).0);
                assert_eq!(res["output"], of(number)["query"]);
            }
            let bytes =
                ENGINES.with(|engines| engines.borrow().of.get("much").map_or(0, |engine| engine.remembered.bytes()));
            assert!(bytes <= 64 * 1024, "{bytes}");
        }
        assert!(given_to("much") >= 190, "{}", given_to("much"));
    }

    /// Runs pieces of code which make no promise twice, on the same request : as they are, with the turns of their
    /// promises, and without their `async`, at once. Both runs left the same, to the letter : that is given back.
    fn ran_both_ways(bodies: &[&str], req: &Json, res: &str, quiet: bool) -> Outcome {
        let codes: Vec<String> = bodies
            .iter()
            .map(|body| format!("\"use strict\";\nasync function main(g) {{\n{body}\n}}\nmodule.exports = main;"))
            .collect();
        let without: Vec<String> =
            codes.iter().map(|code| code.replacen("async function main", "      function main", 1)).collect();
        let top = ["main".to_owned()];
        let pieces = |at_once: bool| -> Vec<Piece<'_>> {
            let mut pieces = Vec::new();
            for (code, without) in codes.iter().zip(&without) {
                pieces.push(Piece {
                    key: hash(code),
                    code: code.as_str(),
                    top: &top,
                    has_map: true,
                    keeps_on: false,
                    makes_no_promise: at_once,
                    without_async: Some(without.as_str()),
                });
            }
            pieces
        };
        let ran = |at_once: bool| {
            let request = Rc::new(Request { req: req.clone(), asked: RefCell::default() });
            let outcome = run(
                &HOST,
                &Run {
                    account: "both",
                    pieces: &pieces(at_once),
                    quiet,
                    res,
                    budget: BUDGET,
                    asks: false,
                    ids: false,
                    answers: &[],
                    hands_back: false,
                },
                Rc::clone(&request) as Rc<dyn Parts>,
            );
            let asked = request.asked.borrow().clone();
            (outcome, asked)
        };
        let (with_turns, at_once) = (ran(false), ran(true));
        let said = |outcome: &Outcome| match outcome {
            Outcome::Done { changed, res, .. } => format!("{changed:?} {}", res.json()),
            other => format!("{other:?}"),
        };
        assert_eq!(said(&with_turns.0), said(&at_once.0), "{bodies:?}");
        assert_eq!(with_turns.1, at_once.1, "the parts which were read : {bodies:?}");
        at_once.0
    }

    #[test]
    fn code_which_makes_no_promise_leaves_at_once_what_it_leaves_with_its_turns() {
        let mut with_body = request();
        with_body["body"] = json!({ "name": "a", "tags": ["x", "y"], "n": 5 });
        with_body["query"] = json!({ "find": "{\"first_name\":\"NICK\"}", "limit": "7" });
        let mut nobody = with_body.clone();
        nobody["auth"] = json!({});
        for bodies in [
            // Nothing, a change, a value, a value which is none.
            &[""][..],
            &["g.req.query.limit = Number(g.req.query.limit) * 2; g.req.body.tags.push('z');"],
            &["return { message: 'Hello', time: 1, list: [1, undefined, () => 1], nothing: undefined };"],
            &["return 0;"],
            &["return null;"],
            &["return '';"],
            &["return undefined;"],
            &["return () => 1;"],
            &["return [g.req.body, g.req.query];"],
            &["return { toJSON(key) { return 'as ' + key; } };"],
            // What is thrown, and the errors a piece leaves.
            &[
                "const person = g.req.auth.authAMDB; if (!person) throw [{ code: 401, message: 'Sign in first.' }]; g.req.query.find = { country: person.country };",
            ],
            &["throw { code: 403, message: 'No.', field: 'name' };"],
            &["throw 5;"],
            &["throw null;"],
            &["throw 'a text';"],
            &["g.res.errors = [{ code: 422, message: 'Short.' }];"],
            &["return g.req.body.missing.name;"],
            // The answer : what a piece leaves there besides what it returns.
            &[
                "g.res.warnings = [{ code: 299, message: 'seen' }]; g.res.headers = { 'X-Seen': 'yes' }; g.res.statusCode = 201; g.logger.log('body ', g.req.body, 5); return { ok: true };",
            ],
            &["g.res.output = 5;"],
            &["g.res.isReturnByUser = true; g.res.output = 5;"],
            &["g.res.isReturnByUser = 1; return 5;"],
            &["g.res.shared.seen = true; return 5;"],
            &["g.res.logs.push('a line'); return 5;"],
            // A name of the answer which is taken away and put back is at another place.
            &["delete g.res.shared; g.res.shared = {};"],
            &["delete g.res.shared; g.res.shared = {}; return 5;"],
            &["delete g.res.output; return 5;"],
            &["g.res.more = 1; delete g.res.more; return 5;"],
            // Pieces which follow each other : they share the request and the answer, and stop at the first which returns.
            &[
                "g.req.body.seen = 1; g.res.headers = { 'X-One': '1' };",
                "g.req.body.seen += 1;",
                "g.req.body.seen += 10;",
            ],
            &[
                "g.req.body.seen = 1; g.res.headers = { 'X-One': '1' };",
                "g.req.body.seen += 1; return g.res.headers;",
                "g.req.body.seen = 100;",
            ],
            &["g.req.body.seen = 1;", "throw [{ code: 400, message: 'second' }];", "g.req.body.seen = 100;"],
            &[
                "g.req.extra = [1, 2]; g.req.apiUser = undefined; g.req.requestId = 'other';",
                "return Object.keys(g.req);",
            ],
            &["delete g.req.apiUser;", "return Object.keys(g.req);"],
        ] {
            for req in [&with_body, &nobody] {
                for res in [r#"{"errors":[]}"#, "{}", r#"{"errors":[],"output":{"rows":[1]},"totalCount":3}"#] {
                    for quiet in [false, true] {
                        let _ = ran_both_ways(bodies, req, res, quiet);
                    }
                }
            }
        }
        // What a piece returned and nothing else is said without the rest of the answer, and is the same answer. (The
        // code of a custom API : what it returns does not end its run, so the answer does not say that it did.)
        let hook = with_body.clone();
        let mut with_body = with_body;
        with_body["stopExecutionOnReturn"] = json!(false);
        let Outcome::Done { res, .. } = ran_both_ways(&["return 5;"], &hook, r#"{"errors":[]}"#, true) else {
            panic!("given up")
        };
        assert_eq!(res, Left::Json(r#"{"errors":[],"output":5,"shared":{},"headers":{},"warnings":[],"logs":[],"isReturnByUser":true,"returnEvenIfOutputIsGenerated":true}"#.to_owned()));
        let Outcome::Done { changed, res, .. } =
            ran_both_ways(&["return { message: 'Hello', time: 1 };"], &with_body, r#"{"errors":[]}"#, true)
        else {
            panic!("given up")
        };
        assert_eq!((changed, &res), (None, &Left::Returned(Some(r#"{"message":"Hello","time":1}"#.to_owned()))));
        assert_eq!(
            res.json(),
            r#"{"errors":[],"output":{"message":"Hello","time":1},"shared":{},"headers":{},"warnings":[],"logs":[],"isReturnByUser":true}"#
        );
        let Outcome::Done { res, .. } = ran_both_ways(&["return 5;"], &with_body, "{}", true) else {
            panic!("given up")
        };
        assert_eq!(res, Left::ReturnedEmpty(Some("5".to_owned())));
        assert_eq!(
            res.json(),
            r#"{"output":5,"shared":{},"headers":{},"errors":[],"warnings":[],"logs":[],"isReturnByUser":true}"#
        );
        // An output JSON has no text for is no part of the answer.
        let Outcome::Done { res, .. } = ran_both_ways(&["return () => 1;"], &with_body, r#"{"errors":[]}"#, true)
        else {
            panic!("given up")
        };
        assert_eq!(res, Left::Returned(None));
        assert_eq!(
            res.json(),
            r#"{"errors":[],"shared":{},"headers":{},"warnings":[],"logs":[],"isReturnByUser":true}"#
        );
        // Nothing left at all.
        let Outcome::Done { res, .. } = ran_both_ways(&[""], &with_body, r#"{"errors":[]}"#, true) else {
            panic!("given up")
        };
        assert_eq!(res, Left::Untouched);
        // A name out of its place : the answer is written whole, in the order it has.
        let Outcome::Done { res, .. } =
            ran_both_ways(&["delete g.res.shared; g.res.shared = {};"], &with_body, r#"{"errors":[]}"#, true)
        else {
            panic!("given up")
        };
        assert_eq!(res, Left::Json(r#"{"errors":[],"headers":{},"warnings":[],"logs":[],"shared":{}}"#.to_owned()));
    }

    #[test]
    fn what_waits_is_not_given_by_code_which_makes_no_promise() {
        // A thing which says how to wait for it would be waited for by the runner : a run without promises is given
        // up for it, and so is one whose code reaches for `g.sys` after all.
        let run_at_once = |body: &str| {
            let code = format!("\"use strict\";\nfunction main(g) {{\n{body}\n}}\nmodule.exports = main;");
            let pieces = [Piece {
                key: hash(&code),
                code: &code,
                top: &[],
                has_map: false,
                keeps_on: false,
                makes_no_promise: true,
                without_async: None,
            }];
            let request = Rc::new(Request { req: request(), asked: RefCell::default() }) as Rc<dyn Parts>;
            run(
                &HOST,
                &Run {
                    account: "at-once",
                    pieces: &pieces,
                    quiet: false,
                    res: "{}",
                    budget: BUDGET,
                    asks: false,
                    ids: false,
                    answers: &[],
                    hands_back: false,
                },
                request,
            )
        };
        assert_eq!(
            unsure(run_at_once("return { then(done) { done(5); } };")),
            "code which makes no promise gave a thing to wait for"
        );
        assert_eq!(
            unsure(run_at_once("const waits = () => 1; waits.then = done => done(5); return waits;")),
            "code which makes no promise gave a thing to wait for"
        );
        assert_eq!(unsure(run_at_once("return g['s' + 'ys'].db;")), "g.sys");
        // A `then` which is no function is a name like any other.
        assert_eq!(done(run_at_once("return { then: 5 };")).1["output"], json!({ "then": 5 }));
        // What such code was not taken for : a promise it made after all leaves something to run, and the run is
        // given up with its engine.
        let made =
            run_at_once("const later = (async () => 1)(); later.then(() => { g.req.body.late = true; }); return 1;");
        assert!(matches!(made, Outcome::GivenUp(GivenUp::Engine(_))), "{made:?}");
        // The engine is there for the next run of the account.
        assert_eq!(done(run_at_once("return 1;")).1["output"], json!(1));
    }

    #[test]
    fn an_account_which_finds_no_engine_runs_in_its_sandbox_and_takes_none_from_another() {
        // A thread keeps a number of engines. An account more than that finds no room while the others use theirs :
        // its run is given up (its code runs in its sandbox), and no engine is thrown away to make one, which would
        // cost every account an engine per request.
        const CODE: (&str, &[&str]) =
            ("\"use strict\";\nfunction main(g) { return 1; }\nmodule.exports = main;", &["main"]);
        let run_for = |account: &str| ran_for(account, &[CODE], request(), "{}", true).0;
        // On a thread of its own : the engines of a thread are its own, and the other tests of this one keep theirs.
        std::thread::spawn(move || {
            for at in 0..MOST_ENGINES {
                assert!(matches!(run_for(&format!("tenant-{at}")), Outcome::Done { .. }), "tenant-{at}");
            }
            assert_eq!(engines_of_this_thread(), MOST_ENGINES);
            // Making them all can take longer than `BUSY` (a debug build, a busy machine) : the first ones would be
            // free again. A warm run of each makes nothing and leaves every engine just used.
            for at in 0..MOST_ENGINES {
                assert!(matches!(run_for(&format!("tenant-{at}")), Outcome::Done { .. }), "tenant-{at} again");
                assert!(!last_run_was_cold(), "tenant-{at} again");
            }
            let refused = run_for("one-more");
            assert!(
                matches!(&refused, Outcome::GivenUp(GivenUp::Engine(why)) if why.contains("in use by another account")),
                "{refused:?}"
            );
            assert_eq!(engines_of_this_thread(), MOST_ENGINES);
            // The others still have theirs : a run of one of them makes nothing anew.
            assert!(matches!(run_for("tenant-0"), Outcome::Done { .. }));
            assert!(!last_run_was_cold());
            // Once an engine was left alone for a while, it goes for the account which asks.
            std::thread::sleep(BUSY + Duration::from_millis(100));
            assert!(matches!(run_for("one-more"), Outcome::Done { .. }));
            assert!(last_run_was_cold());
            assert_eq!(engines_of_this_thread(), MOST_ENGINES);
        })
        .join()
        .expect("the thread of the test");
    }

    #[test]
    fn a_thread_lets_go_of_the_engines_nothing_used_for_a_while_once_it_is_asked_to_look() {
        const CODE: (&str, &[&str]) =
            ("\"use strict\";\nfunction main(g) { return 1; }\nmodule.exports = main;", &["main"]);
        let run_for = |account: &str| ran_for(account, &[CODE], request(), "{}", true).0;
        // On a thread of its own : the engines of a thread are its own.
        std::thread::spawn(move || {
            for account in ["idle-a", "idle-b"] {
                assert!(matches!(run_for(account), Outcome::Done { .. }), "{account}");
            }
            assert_eq!(engines_of_this_thread(), 2);
            // Nothing was asked since the thread looked last : a park lets nothing go.
            LOOKED.set(LOOKS.load(Ordering::Relaxed));
            let_engines_go(Duration::ZERO);
            assert_eq!(engines_of_this_thread(), 2);
            // Asked : the engines used within the time stay, and the thread looks once for each ask.
            time_to_look();
            let_engines_go(IDLE);
            assert_eq!(engines_of_this_thread(), 2);
            let_engines_go(Duration::ZERO);
            assert_eq!(engines_of_this_thread(), 2);
            // Asked again : the ones nothing used for the time go, and the next run of an account makes its engine anew.
            time_to_look();
            let_engines_go(Duration::ZERO);
            assert_eq!(engines_of_this_thread(), 0);
            assert!(matches!(run_for("idle-a"), Outcome::Done { .. }));
            assert!(last_run_was_cold());
            assert_eq!(engines_of_this_thread(), 1);
        })
        .join()
        .expect("the thread of the test");
    }

    /// Runs code which asks `g.sys`, with the answers of what it asked before.
    fn asked(body: &str, req: Json, answers: &[&str], ids: bool) -> Outcome {
        let code = format!("\"use strict\";\nasync function main(g) {{\n{body}\n}}\nmodule.exports = main;");
        let pieces = [Piece {
            key: hash(&code),
            code: &code,
            top: &[],
            has_map: true,
            keeps_on: true,
            makes_no_promise: false,
            without_async: None,
        }];
        let request = Rc::new(Request { req, asked: RefCell::default() }) as Rc<dyn Parts>;
        run(
            &HOST,
            &Run {
                account: "asks",
                pieces: &pieces,
                quiet: false,
                res: "{}",
                budget: BUDGET,
                asks: true,
                ids,
                answers,
                hands_back: false,
            },
            request,
        )
    }

    fn ask(api: &str, args: &str) -> Ask {
        Ask { api: api.to_owned(), args: args.to_owned() }
    }

    const ROWS: &str = r#"{"ok":true,"value":[{"_id":{"$am":"o","v":"608ea15e890e0c4d20101a4d"},"at":{"$am":"d","v":1577934245678},"n":{"$am":"n","v":"NaN"},"gone":{"$am":"u"},"none":{"$am":"d","v":null}}],"logs":["a line of the call"]}"#;

    #[test]
    fn a_run_which_asks_ends_with_what_it_asked_and_goes_on_when_it_is_answered() {
        let looks = "const rows = await g.sys.db.getAll({ instance: 'i', collection: g.req.params.collection, find: { at: g.req.body.at } }, true);
g.logger.log('rows ', rows.length);
return rows.map(row => ({ id: row._id.toString(), hex: row._id.toHexString(), same: row._id.equals(String(row._id)), kind: row._id._bsontype, year: row.at.getUTCFullYear(), iso: row.at.toISOString(), time: row.at.getTime() + (row.at > 5 ? 1 : 0), at: row.at, id_as_json: row._id, n: row.n, gone: 'gone' in row, none: [row.none.toJSON(), isNaN(row.none)] }));";
        // Without an answer the run ends with what it asked : the call as a runner names it, and what it was given
        // in the form which says what a value is.
        let asks =
            vec![ask("db.getAll", r#"[{"instance":"i","collection":"customers","find":{"at":{"$am":"u"}}},true]"#)];
        assert_eq!(asked(looks, request(), &[], true), Outcome::Asks(asks.clone()));
        // With its answer it goes on : the values are what the runner of a sandbox makes of them, and what the call
        // logged is in the logs of the run, before what the code logged afterwards.
        let Outcome::Done { changed, res, calls, handed, .. } = asked(looks, request(), &[ROWS], true) else {
            panic!("not done")
        };
        assert_eq!((changed, &calls, handed), (None, &asks, None));
        let res: Json = serde_json::from_str(&res.json()).expect("JSON");
        assert_eq!(
            res["output"],
            json!([{ "id": "608ea15e890e0c4d20101a4d", "hex": "608ea15e890e0c4d20101a4d", "same": true, "kind": "ObjectId", "year": 2020, "iso": "2020-01-02T03:04:05.678Z",
                "time": 1_577_934_245_679_i64, "at": "2020-01-02T03:04:05.678Z", "id_as_json": "608ea15e890e0c4d20101a4d", "n": null, "gone": true, "none": [null, true] }])
        );
        assert_eq!(res["logs"], json!(["a line of the call", "rows 1"]));
        // What a call throws is the errors of the answer.
        let failed = r#"{"ok":false,"errors":[{"code":404,"message":"No such table."}],"logs":[]}"#;
        let (_, res) = done(asked(looks, request(), &[failed], true));
        assert_eq!(res["errors"], json!([{ "code": 404, "message": "No such table." }]));
        // Calls which follow each other are asked one after the other ; calls made together are asked together.
        let follows = "const one = await g.sys.db.getById({ id: g.req.params.apiPath });\nconst count = await g.sys.db.count({ find: { owner: one._id, since: one.at } });\nreturn [one.n, count];";
        let first = ask("db.getById", r#"[{"id":"shop"}]"#);
        let second = ask(
            "db.count",
            r#"[{"find":{"owner":{"$am":"o","v":"608ea15e890e0c4d20101a4d"},"since":{"$am":"d","v":1577934245678}}}]"#,
        );
        let one = r#"{"ok":true,"value":{"_id":{"$am":"o","v":"608ea15e890e0c4d20101a4d"},"at":{"$am":"d","v":1577934245678},"n":7},"logs":[]}"#;
        assert_eq!(asked(follows, request(), &[], true), Outcome::Asks(vec![first.clone()]));
        assert_eq!(asked(follows, request(), &[one], true), Outcome::Asks(vec![first.clone(), second.clone()]));
        let Outcome::Done { res, calls, .. } =
            asked(follows, request(), &[one, r#"{"ok":true,"value":3,"logs":[]}"#], true)
        else {
            panic!("not done")
        };
        assert_eq!(calls, [first, second]);
        assert_eq!(serde_json::from_str::<Json>(&res.json()).expect("JSON")["output"], json!([7, 3]));
        let together = "const [a, b] = await Promise.all([g.sys.db.count({ find: { a: 1 } }), g.sys.cache.getKey('k')]);\nreturn { a, b };";
        let both = vec![ask("db.count", r#"[{"find":{"a":1}}]"#), ask("cache.getKey", r#"["k"]"#)];
        assert_eq!(asked(together, request(), &[], true), Outcome::Asks(both.clone()));
        let Outcome::Done { res, calls, .. } = asked(
            together,
            request(),
            &[r#"{"ok":true,"value":2,"logs":[]}"#, r#"{"ok":true,"value":{"$am":"u"},"logs":[]}"#],
            true,
        ) else {
            panic!("not done")
        };
        assert_eq!(calls, both);
        assert_eq!(serde_json::from_str::<Json>(&res.json()).expect("JSON")["output"], json!({ "a": 2 }));
    }

    #[test]
    fn an_answer_which_is_handed_back_is_never_looked_at() {
        let hands = "return await g.sys.db.getAll({ instance: 'i' });";
        let handed_over = r#"{"ok":true,"handed":true,"logs":["a line of the call"]}"#;
        let Outcome::Done { changed, res, calls, handed, logged } = asked(hands, request(), &[handed_over], false)
        else {
            panic!("not done")
        };
        assert_eq!((changed, handed, logged), (None, Some(0), None));
        assert_eq!(calls, [ask("db.getAll", r#"[{"instance":"i"}]"#)]);
        // `null` stands where the answer goes, at the place `output` has among the names of the answer.
        assert_eq!(res, Left::Json(r#"{"output":null,"shared":{},"headers":{},"errors":[],"warnings":[],"logs":["a line of the call"],"isReturnByUser":true}"#.to_owned()));
        // Such code does nothing with the answer : told so, the engine ends the run before there is an answer, with
        // the call the run made. Its caller makes the call, and puts the answer where `null` stands.
        let ends_at_once = |body: &str| {
            let code = format!("\"use strict\";\nasync function main(g) {{\n{body}\n}}\nmodule.exports = main;");
            let pieces = [Piece {
                key: hash(&code),
                code: &code,
                top: &[],
                has_map: true,
                keeps_on: true,
                makes_no_promise: false,
                without_async: None,
            }];
            let request = Rc::new(Request { req: request(), asked: RefCell::default() }) as Rc<dyn Parts>;
            run(
                &HOST,
                &Run {
                    account: "asks",
                    pieces: &pieces,
                    quiet: false,
                    res: "{}",
                    budget: BUDGET,
                    asks: true,
                    ids: false,
                    answers: &[],
                    hands_back: true,
                },
                request,
            )
        };
        let Outcome::Done { res, calls, handed, .. } = ends_at_once(
            "g.logger.log('before'); g.req.query.seen = 1;\nreturn await g.sys.db.getAll({ instance: 'i' });",
        ) else {
            panic!("not done")
        };
        assert_eq!((handed, calls), (Some(0), vec![ask("db.getAll", r#"[{"instance":"i"}]"#)]));
        assert_eq!(res, Left::Json(r#"{"output":null,"shared":{},"headers":{},"errors":[],"warnings":[],"logs":["before"],"isReturnByUser":true}"#.to_owned()));
        // The answer given to the logger on the way : the log is the caller's to write, with the texts around the
        // answer. What the call logs comes where the answer was handed to the code : after 'before'.
        let Outcome::Done { res, handed, logged, .. } = ends_at_once(
            "g.logger.log('before');\nlet rows = await g.sys.db.getAll({ instance: 'i' });\ng.logger.log(rows);\ng.logger.info('rows ', rows, ' : ', 2, true, null, undefined, rows);\nreturn rows;",
        ) else {
            panic!("not done")
        };
        assert_eq!(handed, Some(0));
        let texts = |texts: &[&str]| texts.iter().map(|text| (*text).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            logged,
            Some(Logged { at: 1, logs: vec![(1, texts(&["", ""])), (2, texts(&["rows ", " : 2truenull", ""]))] })
        );
        assert_eq!(res, Left::Json(r#"{"output":null,"shared":{},"headers":{},"errors":[],"warnings":[],"logs":["before","",""],"isReturnByUser":true}"#.to_owned()));
        // So in a run made again with the answer : the logs of the call are there already.
        let Outcome::Done { res, handed, logged, .. } = asked(
            "let rows = await g.sys.db.getAll({ instance: 'i' });\ng.logger.log('rows ', rows);\nreturn rows;",
            request(),
            &[handed_over],
            false,
        ) else {
            panic!("not done")
        };
        assert_eq!((handed, logged), (Some(0), Some(Logged { at: 1, logs: vec![(1, texts(&["rows ", ""]))] })));
        assert_eq!(res, Left::Json(r#"{"output":null,"shared":{},"headers":{},"errors":[],"warnings":[],"logs":["a line of the call",""],"isReturnByUser":true}"#.to_owned()));
        // Logged beside what is written otherwise (an object, which JSON writes) : the run is given up.
        assert_eq!(
            unsure(asked(
                "let rows = await g.sys.db.getAll({});\ng.logger.log(rows, {});\nreturn rows;",
                request(),
                &[handed_over],
                false
            )),
            "what was handed back is logged beside what is not written as it is"
        );
        // Code which asks nothing, or more than once at a time, is run as it always is.
        assert_eq!(done(ends_at_once("return 5;")).1["output"], json!(5));
        let two = ends_at_once("return await Promise.all([g.sys.db.count({}), g.sys.db.count({})]);");
        assert_eq!(two, Outcome::Asks(vec![ask("db.count", "[{}]"), ask("db.count", "[{}]")]));
        // What was to be handed back and went somewhere else, or was written by the code : the run is given up.
        assert_eq!(
            unsure(asked(
                "const rows = await g.sys.db.getAll({});\nreturn { rows };",
                request(),
                &[handed_over],
                false
            )),
            "what was to be handed back is not what the code returned"
        );
        assert_eq!(
            unsure(asked(
                "const rows = await g.sys.db.getAll({});\ng.res.shared.kept = 1; return 5;",
                request(),
                &[handed_over],
                false
            )),
            "what was to be handed back is not what the code returned"
        );
        assert_eq!(
            unsure(asked(
                "const rows = await g.sys.db.getAll({});\nreturn JSON.stringify(rows);",
                request(),
                &[handed_over],
                false
            )),
            "what was handed back is written by the code"
        );
        assert_eq!(
            unsure(asked(
                "const rows = await g.sys.db.getAll({});\nreturn rows.length;",
                request(),
                &[handed_over],
                false
            )),
            "what was to be handed back is not what the code returned"
        );
        assert_eq!(
            unsure(asked(
                "const rows = await g.sys.db.getAll({});\nreturn rows.map(row => row.n);",
                request(),
                &[handed_over],
                false
            )),
            "the engine threw"
        );
    }

    #[test]
    fn what_is_not_sure_of_a_call_gives_the_run_up() {
        let none: [&str; 0] = [];
        // Calls which do more than read, hand rows over as they arrive, or belong to a test case.
        for (body, why) in [
            ("return await g.sys.db.updateById({ id: 1 });", "g.sys.db.updateById"),
            ("return await g.sys.db['save' + 'SingleOrMultiple']({});", "g.sys.db.saveSingleOrMultiple"),
            ("return await g.sys.db.gen.removeByIdGen({});", "g.sys.db.gen.removeByIdGen"),
            ("return await g.sys.db.getAllByStream({}, row => row);", "g.sys.db.getAllByStream"),
            ("return await g.sys.system.callExternalApi({});", "g.sys.system.callExternalApi"),
            ("return await g.sys.cache.setKey('k', 1);", "g.sys.cache.setKey"),
            ("return g.sys.test;", "g.sys.test"),
            // A call which is not waited for is still made in a sandbox when the run is over.
            ("g.sys.db.count({});\nreturn 1;", "the run ended before what it asked was answered"),
            // Chance does not come out the same when the run is made again.
            ("const pick = Math.random();\nreturn await g.sys.db.count({ find: { pick } });", "Math.random"),
        ] {
            assert_eq!(unsure(asked(body, request(), &none, true)), why, "{body}");
        }
        // What a call is given must be what the host reads : what holds itself is not. (It is found by its depth,
        // or the engine runs out of room first : how deep that is depends on how the engine was built.)
        let holds_itself = unsure(asked(
            "const self = {}; self.self = self;\nreturn await g.sys.db.count(self);",
            request(),
            &none,
            true,
        ));
        assert!(
            ["what a call is given holds itself", "the engine threw"].contains(&holds_itself.as_str()),
            "{holds_itself}"
        );
        let mut of_test = request();
        of_test["testCase"] = json!({ "name": "t" });
        assert_eq!(unsure(asked("return await g.sys.db.count({});", of_test, &none, true)), "a call of a test case");
        // The calls which only read are there under the names for tables without a schema too.
        assert_eq!(
            asked("return await g.sys.db.gen.getAllGen({ table: 't' });", request(), &none, true),
            Outcome::Asks(vec![ask("db.gen.getAllGen", r#"[{"table":"t"}]"#)])
        );
        // An id where the account may have its own class of ids, a regular expression, bytes.
        let look = "const rows = await g.sys.db.getAll({});\nreturn rows.length;";
        assert_eq!(
            unsure(asked(look, request(), &[ROWS], false)),
            "an id is answered to an account which may have its own class of ids"
        );
        assert_eq!(
            unsure(asked(
                look,
                request(),
                &[r#"{"ok":true,"value":[{"re":{"$am":"r","v":["a","g"]}}],"logs":[]}"#],
                true
            )),
            "a regular expression is answered"
        );
        assert_eq!(
            unsure(asked(
                look,
                request(),
                &[r#"{"ok":true,"value":[{"bytes":{"$am":"b","v":"AQL/"}}],"logs":[]}"#],
                true
            )),
            "bytes are answered"
        );
        // What a date says in the time of a place, and what makes dates and ids.
        for (read, why) in [
            ("rows[0].at.getFullYear()", "Date.prototype.getFullYear"),
            ("rows[0].at.getTimezoneOffset()", "Date.prototype.getTimezoneOffset"),
            ("String(rows[0].at)", "Date.prototype.toString"),
            ("`${rows[0].at}`", "Date.prototype.toString"),
            ("rows[0].at + 1", "Date.prototype.toString"),
            ("rows[0].at['toLocale' + 'DateString']()", "Date.prototype.toLocaleDateString"),
            ("new (rows[0].at['con' + 'structor'])()", "Date.prototype.constructor"),
            ("rows[0]._id['con' + 'structor']", "ObjectId.prototype.constructor"),
        ] {
            assert_eq!(
                unsure(asked(
                    &format!("const rows = await g.sys.db.getAll({{}});\nreturn {read};"),
                    request(),
                    &[ROWS],
                    true
                )),
                why,
                "{read}"
            );
        }
        // Nothing of what dates and ids are made of can be changed : the next run finds them as they are.
        for read in [
            "Object.getPrototypeOf(rows[0].at).getTime = () => 5",
            "Object.getPrototypeOf(rows[0]._id).toString = () => 'x'",
            "rows[0].at.getTime.changed = 1",
        ] {
            assert_eq!(
                unsure(asked(
                    &format!("const rows = await g.sys.db.getAll({{}});\nreturn {read};"),
                    request(),
                    &[ROWS],
                    true
                )),
                "the engine threw",
                "{read}"
            );
        }
        // An id and a date are the code's to change themselves, as in a sandbox.
        let (_, res) = done(asked(
            "const rows = await g.sys.db.getAll({});\nrows[0]._id.hex = 'other'; rows[0].at.setUTCFullYear(2021); rows[0].at.extra = 1;\nreturn [rows[0]._id, rows[0].at, Object.keys(rows[0]._id)];",
            request(),
            &[ROWS],
            true,
        ));
        assert_eq!(res["output"], json!(["other", "2021-01-02T03:04:05.678Z", ["hex"]]));
        // An answer nobody asked for, and a run which is not said to ask.
        assert_eq!(unsure(asked("return 1;", request(), &[ROWS], true)), "an answer to a call which was not made");
        let code =
            "\"use strict\";\nasync function main(g) { return await g.sys.db.count({}); }\nmodule.exports = main;";
        assert_eq!(unsure(ran(code, request())), "g.sys");
    }

    #[test]
    fn a_request_which_is_told_part_by_part_leaves_what_it_leaves_as_texts() {
        // Every way a request reaches the engine : as the texts which say what it is made of ; part by part ; part by
        // part with a part which is said as JSON all the same ; and with every part the code does not write taken
        // for only read.
        let mut every_kind = request();
        every_kind["text"] = json!("é \"q\" \u{1F600} \n");
        every_kind["count"] = json!(5);
        every_kind["half"] = json!(-1.5);
        every_kind["large"] = json!(9_007_199_254_740_992_i64);
        every_kind["none"] = Json::Null;
        every_kind["no"] = json!(false);
        for (body, writes) in [
            (
                "return [typeof g.req.text, g.req.text, g.req.count + 1, g.req.half, g.req.large, g.req.none, g.req.no, g.req.isApiRequestFromUser, Object.keys(g.req).join(',')];",
                &[][..],
            ),
            (
                "const person = g.req.auth.authAMDB;\ng.req.query.find = { $and: [g.req.query.find || {}, { country: person.country }] };",
                &["query"][..],
            ),
            (
                "g.req.count = 5;\ng.req.text = g.req.text;\ng.req.none = null;\ng.req.no = 0;\ng.req.added = [g.req.requestId];",
                &[][..],
            ),
            (
                "g.req.count = '5';\ng.req.requestId = undefined;\ng.req.text += '!';\ng.req.half = -g.req.half;",
                &[][..],
            ),
            (
                "g.req.headers = { accept: g.req.headers.accept };\ng.req.body.name = g.req.apiUser.username;\nreturn g.req.params.apiPath;",
                &["headers", "body"][..],
            ),
            ("return JSON.stringify(g.req).length + JSON.stringify(g.res).length;", &[][..]),
            ("throw [{ code: 403, message: g.req.auth.authAMDB.country }];", &[][..]),
        ] {
            let code = wrapped(body);
            let as_texts = ran_for("told", &[(&code, &["main"])], every_kind.clone(), r#"{"errors":[]}"#, false);
            assert!(matches!(as_texts.0, Outcome::Done { .. }), "{body} : {:?}", as_texts.0);
            let only_read: Vec<&'static str> = OBJECTS.into_iter().filter(|part| !writes.contains(part)).collect();
            for (how, told) in [
                ("part by part", told_for("told", &code, every_kind.clone(), &[], &[])),
                ("with a part said as JSON", told_for("told", &code, every_kind.clone(), &[], &["count"])),
                (
                    "with what it does not write taken for only read",
                    told_for("told", &code, every_kind.clone(), &only_read, &[]),
                ),
            ] {
                assert_eq!(told, as_texts, "{body}, {how}");
            }
            // And again : what the engine keeps of a run (the form of the request by its number, the parts which
            // were frozen) leaves the next one the same.
            assert_eq!(told_for("told", &code, every_kind.clone(), &only_read, &[]), as_texts, "{body}, once more");
        }
    }

    #[test]
    fn a_part_which_is_taken_for_only_read_and_is_written_gives_the_run_up_as_frozen() {
        let frozen = |outcome: Outcome| match outcome {
            Outcome::GivenUp(GivenUp::Frozen(why)) => why,
            other => panic!("not given up as frozen : {other:?}"),
        };
        let mut with_list = request();
        with_list["body"] = json!({ "rows": [{ "id": 2 }, { "id": 1 }], "deep": { "er": { "n": 1 } } });
        // Every way to write into a part : each throws on what is frozen, and none is lost.
        for body in [
            "g.req.auth.authAMDB.country = 'Italy';",
            "g.req.auth.added = true;",
            "delete g.req.auth.authAMDB.country;",
            "const person = g.req.auth.authAMDB;\nperson.customer_id += 1;",
            "Object.assign(g.req.auth, { added: true });",
            "Object.defineProperty(g.req.auth, 'added', { value: 1, enumerable: true });",
            "g.req.body.rows.push({ id: 3 });",
            "g.req.body.rows.sort((a, b) => a.id - b.id);",
            "g.req.body.rows[0].id = 5;",
            "g.req.body.rows.length = 0;",
            "g.req.body.deep.er.n = 2;",
            // (What sets a value to what it is throws as well on what is frozen : the run is made again.)
            "g.req.auth.authAMDB.country = 'India';",
            // Through what the part was put into : the request itself, the answer, a thing of the code.
            "g.req.query.who = g.req.auth;\ng.req.query.who.authAMDB.country = 'Italy';",
            "g.res.shared.who = g.req.auth;\ng.res.shared.who.seen = true;",
            "const kept = { who: g.req.auth };\nkept.who.seen = true;",
        ] {
            let code = wrapped(body);
            assert_eq!(
                frozen(told_for("frozen", &code, with_list.clone(), &["auth", "body"], &[]).0),
                "the engine threw",
                "{body}"
            );
            // The same run with nothing taken for only read is the run it always was.
            let free = told_for("frozen", &code, with_list.clone(), &[], &[]);
            assert_eq!(
                free,
                ran_for("frozen", &[(&code, &["main"])], with_list.clone(), r#"{"errors":[]}"#, false),
                "{body}"
            );
            assert!(matches!(free.0, Outcome::Done { .. }), "{body} : {:?}", free.0);
        }
        // Whatever a run is given up for after a part was frozen for it, it says that one was : `Object.isFrozen` is
        // not answered here, with or without a part which is frozen.
        let asks = wrapped("const who = g.req.auth;\nreturn Object.isFrozen(who);");
        assert_eq!(frozen(told_for("frozen", &asks, request(), &["auth"], &[]).0), "Object.isFrozen");
        assert_eq!(unsure(told_for("frozen", &asks, request(), &[], &[]).0), "Object.isFrozen");
        // A part which was not read was not frozen : the run is given up as any other.
        let unread = wrapped("return Object.isFrozen(g.req.query);");
        assert_eq!(unsure(told_for("frozen", &unread, request(), &["auth"], &[]).0), "Object.isFrozen");
        // A part the code sets anew is the code's : nothing of it is frozen, read before or not.
        for body in [
            "g.req.auth = { authAMDB: { country: 'Italy' } };\ng.req.auth.authAMDB.seen = true;",
            "const was = g.req.auth.authAMDB.country;\ng.req.auth = { was };\ng.req.auth.seen = true;",
        ] {
            let code = wrapped(body);
            let told = told_for("frozen", &code, request(), &["auth"], &[]);
            assert_eq!(told, ran_for("frozen", &[(&code, &["main"])], request(), r#"{"errors":[]}"#, false), "{body}");
            assert!(matches!(told.0, Outcome::Done { .. }), "{body} : {:?}", told.0);
        }
    }

    #[test]
    fn a_part_which_is_only_read_is_what_its_text_says_in_every_run() {
        let code = wrapped(
            "return [g.req.auth.authAMDB.country, g.req.auth === g.req.auth, g.req.auth === g.req.who, g.req.auth.authAMDB === g.req.who.authAMDB, typeof g.req.count];",
        );
        let of = |country: &str, count: Json| {
            let mut req = request();
            req["auth"]["authAMDB"]["country"] = json!(country);
            // A second part which says the same as the first : two things, as in a sandbox.
            req["who"] = req["auth"].clone();
            req["count"] = count;
            let (changed, res) = done(told_for("kept", &code, req, &["auth", "who", "query"], &[]).0);
            assert_eq!(changed, json!({}));
            res["output"].clone()
        };
        // One caller after the other, and the first one again : each run finds what its own request says.
        for round in 0..3 {
            for country in ["India", "Italy", "India", "Japan"] {
                assert_eq!(
                    of(country, json!(round)),
                    json!([country, true, false, false, "number"]),
                    "{country}, round {round}"
                );
            }
        }
        // More callers than are kept : the ones which went are read again, the same.
        for caller in 0..400 {
            let country = format!("country {caller}");
            assert_eq!(of(&country, json!(caller)), json!([country, true, false, false, "number"]));
        }
        assert_eq!(of("India", json!("a text")), json!(["India", true, false, false, "string"]));
        // The host is asked for the text of the part in every run : what is kept is found by it.
        let (_, asked) = told_for(
            "kept",
            &code,
            {
                let mut req = request();
                req["who"] = req["auth"].clone();
                req
            },
            &["auth", "who"],
            &[],
        );
        assert_eq!(asked, ["auth", "who"]);
    }

    #[test]
    fn what_is_too_long_or_too_far_is_not_frozen() {
        // A part of more letters than are kept is read as always : it is not frozen, and writing it is no fault.
        let writes = wrapped("g.req.auth.seen = true;\nreturn g.req.auth.long.length;");
        let mut long = request();
        long["auth"]["long"] = json!("x".repeat(5000));
        let (changed, res) = done(told_for("far", &writes, long, &["auth"], &[]).0);
        assert_eq!((changed["auth"]["seen"].clone(), res["output"].clone()), (json!(true), json!(5000)));
        // So is a part beyond the places the engine is told of.
        let mut wide = serde_json::Map::new();
        for at in 0..40 {
            wide.insert(format!("part{at}"), json!({ "n": at }));
        }
        let last =
            wrapped("g.req.part39.n += 1;\ng.req.part2.seen = g.req.part1.n;\nreturn Object.keys(g.req).length;");
        let all: Vec<&'static str> = (0..40)
            .map(|at| &*Box::leak(format!("part{at}").into_boxed_str()))
            .filter(|name| *name != "part2")
            .collect();
        let (changed, res) = done(told_for("far", &last, Json::Object(wide.clone()), &all, &[]).0);
        // (The four parts every request has are made, and go back : `body`, `query`, `params`, `headers`.)
        assert_eq!(
            changed,
            json!({ "part2": { "n": 2, "seen": 1 }, "part39": { "n": 40 }, "body": {}, "query": {}, "params": {}, "headers": {} })
        );
        assert_eq!(res["output"], json!(44));
        // A part within those places which is written is given up for, as any.
        let near = wrapped("g.req.part29.n += 1;");
        assert!(matches!(
            told_for("far", &near, Json::Object(wide), &all, &[]).0,
            Outcome::GivenUp(GivenUp::Frozen(_))
        ));
    }

    #[test]
    fn more_forms_and_more_runs_than_the_engine_numbers_are_told_as_texts() {
        // The engine knows a few hundred forms of requests and lists of pieces by a number. Beyond them it is told
        // each as the text it is, every run : the answers are the same.
        let names = wrapped("return Object.keys(g.req).join(',');");
        for round in 0..2 {
            for at in 0..300 {
                let mut req = request();
                req[format!("extra{at}")] = json!(at);
                let (_, res) = done(told_for("numbered", &names, req, &["auth"], &[]).0);
                assert!(
                    res["output"]
                        .as_str()
                        .is_some_and(|listed| listed.ends_with(&format!(",stopExecutionOnReturn,extra{at}"))),
                    "{at}, round {round} : {res}"
                );
            }
        }
        for round in 0..2 {
            for at in 0..1100 {
                let code = wrapped(&format!("return {at} + g.req.auth.authAMDB.customer_id;"));
                // (A new engine when it holds many pieces of code : the numbers start again with it.)
                let (_, res) = done(told_for("numbered", &code, request(), &["auth"], &[]).0);
                assert_eq!(res["output"], json!(at + 2), "{at}, round {round}");
            }
        }
    }

    /// What each step of a run costs : a measurement, for who changes `assets/lean.js`. The best of five rounds :
    /// the machine does other things.
    /// `cargo test --profile fast -p am-jslib --lib lean::tests::measured_steps -- --ignored --nocapture`
    #[test]
    #[ignore = "a measurement"]
    fn measured_steps() {
        let nothing = "\"use strict\";\nasync function main(g) {}\nmodule.exports = main;";
        let plain = "\"use strict\";\n      function main(g) {}\nmodule.exports = main;";
        let returns = "\"use strict\";\n      function main(g) { return { message: 'Hello from API Maker', time: 1 }; }\nmodule.exports = main;";
        let small = json!({ "body": {}, "query": {}, "params": {}, "headers": {}, "requestId": "01A" });
        for (name, code, req, at_once) in [
            ("with turns, five parts", nothing, small.clone(), false),
            ("at once, five parts", plain, small, true),
            ("with turns, a whole request", nothing, request(), false),
            ("at once, a whole request", plain, request(), true),
            ("at once, a whole request, returns a value", returns, request(), true),
        ] {
            let pieces = [Piece {
                key: hash(code),
                code,
                top: &[],
                has_map: false,
                keeps_on: true,
                makes_no_promise: at_once,
                without_async: None,
            }];
            let mut engine = Engine::new(&HOST).expect("an engine");
            engine.load(&pieces, at_once).expect("loaded");
            let parts = Rc::new(Request { req, asked: RefCell::default() }) as Rc<dyn Parts>;
            let head = parts.head();
            let ids = format!("{}:1:0", name_of(pieces[0].key, at_once));
            let flags = 1 | if at_once { AT_ONCE } else { 0 };
            let rounds = 100_000_u32;
            let mut best = [Duration::MAX; 5];
            for _ in 0..5 {
                let (mut starts, mut jobs, mut takes, mut reads) =
                    (Duration::ZERO, Duration::ZERO, Duration::ZERO, Duration::ZERO);
                let whole = Instant::now();
                for _ in 0..rounds {
                    *engine.slot.borrow_mut() = Some(Rc::clone(&parts));
                    engine.context.with(|context| {
                        let at = Instant::now();
                        let run = engine.runs.clone().restore(&context).expect("run");
                        let over: Value<'_> = run
                            .call((ids.as_str(), flags, head.form.as_str(), head.plain.as_str(), r#"{"errors":[]}"#))
                            .expect("started");
                        starts += at.elapsed();
                        let left = match over.into_array() {
                            Some(left) => left,
                            None => {
                                let at = Instant::now();
                                while context.drain_jobs().is_err() {}
                                jobs += at.elapsed();
                                let at = Instant::now();
                                let take = engine.takes.clone().restore(&context).expect("take");
                                let left: Value<'_> = take.call(()).expect("taken");
                                takes += at.elapsed();
                                left.into_array().expect("a list")
                            }
                        };
                        let at = Instant::now();
                        assert!(matches!(read(&left), Ok((Outcome::Done { changed: None, .. }, _))));
                        reads += at.elapsed();
                    });
                }
                for (best, took) in best.iter_mut().zip([whole.elapsed(), starts, jobs, takes, reads]) {
                    *best = (*best).min(took / rounds);
                }
            }
            println!(
                "{name} : {:?} a run = start {:?} + jobs {:?} + take {:?} + read {:?} (and the clock)",
                best[0], best[1], best[2], best[3], best[4]
            );
        }
    }

    #[test]
    fn the_engine_holds_only_what_the_oldest_node_holds() {
        // A context of lean code, made as an engine makes it : of every thing JavaScript is made of, it holds nothing
        // but what the oldest Node.js holds, and of the names of the engine only what lean code may name.
        let said = |error: rquickjs::Error| error.to_string();
        let runtime = Runtime::new().expect("a runtime");
        let context = Context::full(&runtime).expect("a context");
        let (things, names) = context
            .with(|context| -> Result<(String, Vec<String>), String> {
                // The things are reached while the engine has all its names : here, before the context is cut down.
                // What lists what a thing holds is taken now too : lean code is not handed it.
                let reach = "(function (list, globals) { const things = list(globals).map(([name, reach]) => [name, reach()]); const names = Object.getOwnPropertyNames; const symbols = Object.getOwnPropertySymbols; const all = this; return () => { const nameOf = key => (typeof key === 'symbol' ? '@@' + String(key.description).replace(/^Symbol\\./, '') : key); const held = {}; for (const [name, thing] of things) { if (thing === undefined || thing === null) continue; held[name] = names(thing).concat(symbols(thing)).map(nameOf).sort(); } return JSON.stringify([held, names(all)]); }; })";
                let intrinsics: Function<'_> = context.eval(INTRINSICS).map_err(said)?;
                let reach: Function<'_> = context.eval(reach).map_err(said)?;
                let held: Function<'_> = reach.call((rquickjs::function::This(context.globals()), intrinsics.clone(), GLOBALS.to_vec())).map_err(|error| thrown(&context, error))?;
                let part = Function::new(context.clone(), |_: String| -> Option<String> { None }).map_err(said)?;
                let config = Object::new(context.clone()).map_err(said)?;
                config.set("types", TYPES).map_err(said)?;
                config.set("globals", GLOBALS.to_vec()).map_err(said)?;
                config.set("reads", READS.to_vec()).map_err(said)?;
                config.set("builtins", BUILTINS).map_err(said)?;
                config.set("intrinsics", intrinsics).map_err(said)?;
                let make = maker(&context).map_err(said)?;
                let made: Object<'_> = make.call((config, part)).map_err(|error| thrown(&context, error))?;
                let left: Vec<String> = made.get("left").map_err(said)?;
                assert_eq!(left, Vec::<String>::new(), "what could not be taken away");
                let found: String = held.call(()).map_err(|error| thrown(&context, error))?;
                let found: Json = serde_json::from_str(&found).map_err(|error| error.to_string())?;
                let names: Vec<String> = found[1].as_array().map(|names| names.iter().filter_map(Json::as_str).map(str::to_owned).collect()).unwrap_or_default();
                Ok((found[0].to_string(), names))
            })
            .expect("the things of the engine");
        let things: Json = serde_json::from_str(&things).expect("JSON");
        let of_node: Json = serde_json::from_str(BUILTINS).expect("JSON");
        let things = things.as_object().expect("an object");
        assert!(things.len() > 40, "{} things", things.len());
        for (name, held) in things {
            let known: Vec<&str> = of_node["things"][name]
                .as_array()
                .map(|known| known.iter().filter_map(Json::as_str).collect())
                .unwrap_or_default();
            for key in held.as_array().expect("a list").iter().filter_map(Json::as_str) {
                // The runner of a sandbox writes errors with what they hold : here that gives the run up.
                if (name.as_str(), key) == ("Error.prototype", "toJSON") {
                    continue;
                }
                assert!(known.contains(&key), "{name}.{key} is in the engine and not in Node.js {}", of_node["node"]);
            }
        }
        for name in &names {
            assert!(GLOBALS.contains(&name.as_str()), "the engine still names '{name}'");
        }
        // What the code of the tests above relies on is there.
        for (name, key) in [
            ("Array.prototype", "includes"),
            ("Object", "keys"),
            ("JSON", "parse"),
            ("String.prototype", "toUpperCase"),
            ("Promise", "all"),
            ("Math", "floor"),
        ] {
            assert!(things[name].as_array().is_some_and(|held| held.iter().any(|held| held == key)), "{name}.{key}");
        }
    }
}
