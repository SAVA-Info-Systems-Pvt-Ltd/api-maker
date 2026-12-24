//! Lean code : code of an account which needs nothing but what it is handed, run in the server itself.
//!
//! The code of an account runs in a sandbox of its account : a second process, which the code of a request is sent
//! to and comes back from. Most hooks need nothing of a sandbox : they read their request and change it. Such code
//! is **lean**, and runs where its request already is : in this process, by QuickJS ([`am_jslib::lean`]), on the thread
//! which answers the request. A request whose code is all lean never leaves the server.
//!
//! Whether code is lean is found when it is saved : the program `am_tools` reads the JavaScript it compiles
//! (`am_parse::lean`) and seals what it found into it ([`am_code::lean::seal`]). A request reads the seal, the first
//! time it runs the code ([`known`]) : no request reads code. Code without a seal (compiled before saves sealed code,
//! by an older server) is asked of the program once, the first time a run needs it
//! ([`Known::learn`]) : it runs in its sandbox while the program can not answer.
//!
//! What a lean run leaves is what the runner of a sandbox leaves for the same code on the same request. Whenever
//! that is not sure, the run is given up and the code runs in its sandbox : lean code is only ever a faster way to
//! the same answer.
//!
//! - [`known`] : what is known of a piece of code, read once per process.
//! - [`run`] : runs the pieces of one run, when they are lean.
//!
//! Lean code may ask `g.sys` for what only reads ([`am_code::lean::READS`]). The engine does not wait : a run which
//! asks ends with what it asked, the calls are made here (the same [`crate::sys::Sys`] a sandbox is answered by),
//! and the run is made again with the answers ([`asked`]). Rows the code hands back without looking at them never
//! pass through JavaScript at all ([`am_sandbox::value::handed`]). A run which is given up after it was answered
//! leaves its answers to the sandbox ([`Answered`]) : no call is made twice.
//!
//! Most of what a lean run costs beside its code is the JSON of the parts of the request it reads. So the parts none
//! of its pieces is taken to write ([`am_code::lean::Lean::writes`], a guess) are frozen in the engine and kept there
//! from run to run ([`am_jslib::lean::Shown::only_read`]). Code which writes such a part all the same has that pass
//! given up, and made again at once with nothing frozen ([`pass`]) : it leaves what it always left, and nothing is
//! frozen for it again ([`Known::freezes`]).
//!
//! `sandbox.codeInServer: false` in the settings turns all of it off : every piece of code then runs in its
//! sandbox.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, OnceLock};
use std::time::Duration;

use am_code::lean::{Lean, Verdict};

use am_jslib::lean::{Ask, GivenUp, Head, Left, Logged, Outcome, Parts, Piece, Said, Shown};
use am_sandbox::{Account, Called, Calls, Kept, There, Wrong};
use am_value::js::value::{is_truthy, to_text};
use am_value::json::{write_bson, write_string};
use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;
use parking_lot::RwLock;

use crate::app::App;
use crate::code::CodeToRun;
use crate::consts::header;

/// How long a run waits at most for the program `am_tools` to say whether code without a seal is lean (half the time
/// the code may take, when that is less) : it starts in milliseconds and reads code in less. A run which waited for
/// nothing runs in its sandbox, and the next one asks again.
const LEARN: Duration = Duration::from_secs(1);
/// How long code without a seal is not asked of the program again, in milliseconds, once the program could not
/// answer for it (it is not there, it stopped) : the code runs in its sandbox until then.
const ASK_AGAIN_AFTER: i64 = 60_000;
/// How long a lean run may take : a hook takes a few millionths of a second. Code which takes longer is stopped,
/// runs in its sandbox, and stays there.
const BUDGET: Duration = Duration::from_millis(5);
/// The most pieces of code which are remembered : beyond it everything is found out anew.
const MOST_KNOWN: usize = 8192;
/// A piece of code whose runs are given up this often, and at least every second time, stays in its sandbox for a
/// while : each run which is given up was run for nothing.
const GIVEN_UP_OFTEN: u32 = 8;
const AWAY_FOR: Duration = Duration::from_secs(300);
/// The largest `g.res` a lean run is handed : what is larger (the rows of a hook which runs after an API) is read
/// and written faster by the engine of a sandbox.
const LARGEST_RES: usize = 64 * 1024;
/// The largest answer of a call the code of a lean run looks at, for the same reason. (An answer it hands back
/// unseen is as large as it is, and so is one it only logs on the way.) How large an answer is depends on the rows,
/// not on the code : a larger one gives the run up, never the code.
const LARGEST_ANSWER: usize = 64 * 1024;
/// How often a run is made again for answers, and how many calls it makes, at most : code which asks more (a call
/// in a loop) is made again from its start too often here, and runs in its sandbox, where it waits.
const MOST_ROUNDS: usize = 4;
const MOST_CALLS: usize = 16;
/// A lean run which takes this long is no gain : the engine of a sandbox compiles what it runs, the one here does
/// not. Code whose runs are often that long goes back to its sandbox for a while, as code whose runs are given up.
#[cfg(not(test))]
const SLOW: Duration = Duration::from_micros(150);
/// The tests run a build which is not optimised, many at once : their runs take longer than that, and the code of a
/// test went to its sandbox in the middle of it. The tests of what a slow run does call [`Known::was_slow`].
#[cfg(test)]
const SLOW: Duration = Duration::from_secs(1);

/// What is known of a piece of code.
#[derive(Debug)]
pub(crate) struct Known {
    /// Its number in this process : the engines know it by this.
    id: u64,
    code: Box<str>,
    /// Whether it is lean : what its seal says, else what the program `am_tools` answered the first time a run
    /// needed it ([`Known::learn`]). Set once.
    verdict: OnceLock<Facts>,
    /// The program is being asked for it : the runs which need it meanwhile wait for that answer.
    learning: AtomicBool,
    learned: tokio::sync::Notify,
    /// When the program could not answer for it last, in milliseconds since 1970 ([`ASK_AGAIN_AFTER`]).
    failed_at: AtomicI64,
    /// What the code adds to the hash of a text it ends ([`crate::code::hash_code`]) : the hash of the code alone,
    /// and what the hash of what stands before it is multiplied by (31 to the power of its length in UTF-16).
    hashed: (i32, i32),
    /// It is not lean after all : it did not load in the engine, or did not end in its time.
    never: AtomicBool,
    ran: AtomicU32,
    given_up: AtomicU32,
    /// Until when it stays in its sandbox, in milliseconds since 1970 : its runs were given up often.
    away_until: AtomicI64,
    /// It writes a part of its request it was taken to only read ([`am_code::lean::Lean::writes`] is a guess) : a run
    /// of it was given up with that part frozen, and was not with nothing frozen. No part is frozen for it again.
    writes_more: AtomicBool,
}

/// What is known of lean code, and nothing of code which is not.
#[derive(Debug)]
struct Facts {
    lean: Option<Lean>,
    /// The code with the function it gives no longer `async`, for code which makes no promise : what a run
    /// without promises loads ([`am_code::lean::Lean::without_async`]).
    without_async: Option<Box<str>>,
}

impl Facts {
    fn of(verdict: Verdict, code: &str) -> Self {
        match verdict {
            Verdict::Lean(lean) => {
                let without_async = lean.without_async(code).map(String::into_boxed_str);
                Self { lean: Some(lean), without_async }
            }
            Verdict::Not(why) => {
                tracing::trace!(why, "code which is not lean");
                Self { lean: None, without_async: None }
            }
        }
    }
}

impl Known {
    /// What is known of the code, when it is lean.
    fn lean(&self) -> Option<&Lean> {
        self.verdict.get().and_then(|facts| facts.lean.as_ref())
    }

    /// What a run without promises loads, for code which makes no promise.
    fn without_async(&self) -> Option<&str> {
        self.verdict.get().and_then(|facts| facts.without_async.as_deref())
    }

    /// Whether the code is lean, and runs here right now.
    pub(crate) fn is_lean(&self) -> bool {
        self.lean().is_some() && !self.never.load(Ordering::Relaxed) && {
            let until = self.away_until.load(Ordering::Relaxed);
            until == 0 || crate::instance::now_millis() >= until
        }
    }

    /// Whether it is known if the code is lean : for code without a seal, the program `am_tools` is asked, once
    /// (`Ask::Lean`), and the runs which need it meanwhile wait for that answer, `wait` at most. `false` : it is not
    /// known now, and the code runs in its sandbox this time.
    async fn learn(&self, wait: Duration) -> bool {
        if self.verdict.get().is_some() {
            return true;
        }
        // Waiting is said before it is looked whether someone asks : an answer which comes between the two is not
        // missed.
        let learned = self.learned.notified();
        tokio::pin!(learned);
        learned.as_mut().enable();
        if self.verdict.get().is_some() {
            return true;
        }
        if self.learning.swap(true, Ordering::AcqRel) {
            let _ = tokio::time::timeout(wait, learned).await;
            return self.verdict.get().is_some();
        }
        let _asking = Asking(self);
        let failed_at = self.failed_at.load(Ordering::Relaxed);
        if failed_at != 0 && crate::instance::now_millis().saturating_sub(failed_at) < ASK_AGAIN_AFTER {
            return false;
        }
        match tokio::time::timeout(wait, crate::tools::tools().lean(&self.code)).await {
            Ok(Ok(verdict)) => {
                let _ = self.verdict.set(Facts::of(verdict, &self.code));
            }
            // (A server without the program says so once, when it starts : not again for each piece of code.)
            Ok(Err(unavailable)) => {
                self.failed_at.store(crate::instance::now_millis(), Ordering::Relaxed);
                tracing::debug!(
                    %unavailable,
                    code = self.id,
                    "whether code is lean could not be asked of the program am_tools : it runs in its sandbox for now"
                );
            }
            // The program did not answer in the time this run may wait : a later run asks again.
            Err(_) => {}
        }
        self.verdict.get().is_some()
    }

    /// Whether the parts of a request this code is taken to only read are frozen for its runs : what it writes is
    /// known, and held so far.
    fn freezes(&self) -> bool {
        self.lean().is_some_and(|lean| lean.writes.is_some()) && !self.writes_more.load(Ordering::Relaxed)
    }

    /// Whether the code is taken to write a part of its request.
    fn writes(&self, part: &str) -> bool {
        self.lean()
            .and_then(|lean| lean.writes.as_ref())
            .is_none_or(|writes| writes.iter().any(|written| written == part))
    }

    /// Whether how long the thread of a run of the code ran is noted, beside the clock ([`pass_took`]) : for its
    /// first runs (a load which starts at once runs them side by side, on engines just made), and for code a run of
    /// which was slow or given up since. Other code is not asked it : it costs a call to the system.
    fn is_watched(&self) -> bool {
        self.ran.load(Ordering::Relaxed) <= 2 * GIVEN_UP_OFTEN || self.given_up.load(Ordering::Relaxed) > 0
    }

    /// A run of the code took long ([`SLOW`]) : often, and the code goes back to its sandbox for a while.
    fn was_slow(&self, took: Duration) {
        self.gave_up(&GivenUp::Unsure(format!("a run of {took:?}")));
    }

    /// A run of the code was given up.
    fn gave_up(&self, why: &GivenUp) {
        match why {
            GivenUp::NotLean(_) | GivenUp::TooLong => {
                if !self.never.swap(true, Ordering::Relaxed) {
                    tracing::info!(
                        ?why,
                        code = self.id,
                        "code which was taken for lean is not : it runs in its sandbox from now on"
                    );
                }
            }
            // (A run which was given up with a part frozen is made again at once, and is this only when that one
            // is given up as well : `pass`.)
            GivenUp::Unsure(_) | GivenUp::Frozen(_) | GivenUp::Waits | GivenUp::Engine(_) => {
                let given_up = self.given_up.fetch_add(1, Ordering::Relaxed) + 1;
                let ran = self.ran.load(Ordering::Relaxed);
                if given_up >= GIVEN_UP_OFTEN && given_up.saturating_mul(2) >= ran {
                    let away = i64::try_from(AWAY_FOR.as_millis()).unwrap_or(i64::MAX);
                    self.away_until.store(crate::instance::now_millis().saturating_add(away), Ordering::Relaxed);
                    self.ran.store(0, Ordering::Relaxed);
                    self.given_up.store(0, Ordering::Relaxed);
                    tracing::debug!(
                        ?why,
                        code = self.id,
                        "lean code whose runs are given up often runs in its sandbox for a while"
                    );
                }
            }
        }
    }
}

/// The program is asked for a piece of code ([`Known::learn`]) : when the ask ends, whatever ends it, the runs which
/// wait for it are told.
struct Asking<'a>(&'a Known);

impl Drop for Asking<'_> {
    fn drop(&mut self) {
        self.0.learning.store(false, Ordering::Release);
        self.0.learned.notify_waiters();
    }
}

static KNOWN: LazyLock<RwLock<HashMap<u64, Arc<Known>>>> = LazyLock::new(RwLock::default);
/// How many lean runs this process made to their end, and how many it gave up : said in the log with every run which
/// is given up (`AM_LOG=info,am_core::lean=debug`).
static DONE: AtomicU64 = AtomicU64::new(0);
static GIVEN_UP: AtomicU64 = AtomicU64::new(0);
static NEXT: AtomicU64 = AtomicU64::new(1);

/// How many lean runs this process made to their end.
pub(crate) fn done() -> u64 {
    DONE.load(Ordering::Relaxed)
}

/// What is known of a piece of compiled code : whether it is lean is read in its seal the first time it is seen
/// ([`am_code::lean::unseal`]). For code without a seal it is not known yet ([`Known::learn`]).
pub(crate) fn known(code: &str) -> Arc<Known> {
    use std::hash::BuildHasher as _;

    let hash = foldhash::fast::FixedState::default().hash_one(code);
    if let Some(found) = KNOWN.read().get(&hash) {
        // The very code, not only its hash : what is known of one piece is never taken for another.
        if *found.code == *code {
            return Arc::clone(found);
        }
    }
    let verdict = OnceLock::new();
    if let Some(sealed) = sealed(code) {
        let _ = verdict.set(Facts::of(sealed, code));
    }
    let found = Arc::new(Known {
        id: NEXT.fetch_add(1, Ordering::Relaxed),
        code: code.into(),
        verdict,
        learning: AtomicBool::new(false),
        learned: tokio::sync::Notify::new(),
        failed_at: AtomicI64::new(0),
        hashed: code.encode_utf16().fold((0_i32, 1_i32), |(hash, power), unit| {
            (hash.wrapping_mul(31).wrapping_add(i32::from(unit)), power.wrapping_mul(31))
        }),
        never: AtomicBool::new(false),
        ran: AtomicU32::new(0),
        given_up: AtomicU32::new(0),
        away_until: AtomicI64::new(0),
        writes_more: AtomicBool::new(false),
    });
    let mut known = KNOWN.write();
    if let Some(first) = known.get(&hash) {
        // Found out by another thread meanwhile : one piece of code is known once. Two pieces under one hash : the
        // second one is found out every time it is asked for.
        return if *first.code == *code { Arc::clone(first) } else { found };
    }
    if known.len() >= MOST_KNOWN {
        known.clear();
    }
    known.insert(hash, Arc::clone(&found));
    found
}

/// What the seal of a piece of code says.
#[cfg(not(test))]
fn sealed(code: &str) -> Option<Verdict> {
    am_code::lean::unseal(code)
}

/// What the seal of a piece of code says, and for code without one what the program would answer, found here : the
/// tests run code they did not save, and many run code without a runtime. A test of what code without a seal does
/// asks the program ([`asks_the_program`]).
#[cfg(test)]
fn sealed(code: &str) -> Option<Verdict> {
    am_code::lean::unseal(code).or_else(|| (!ASKS_THE_PROGRAM.get()).then(|| Verdict::of(am_parse::lean::lean(code))))
}

#[cfg(test)]
thread_local! {
    static ASKS_THE_PROGRAM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Code without a seal first seen on this thread from now on is asked of the program, as in a server.
#[cfg(test)]
fn asks_the_program() {
    ASKS_THE_PROGRAM.set(true);
}

/// [`crate::code::hash_code`] of the id of an account followed by a piece of its code : the name what a runner
/// compiled of the code is kept under. The code is not read again for it, and the two are not written as one text :
/// what the code adds to a hash is kept with what is known of it ([`known`]).
pub(crate) fn hash_of(admin: &str, code: &str) -> String {
    let (of_code, power) = known(code).hashed;
    let of_admin = admin.encode_utf16().fold(0_i32, |hash, unit| hash.wrapping_mul(31).wrapping_add(i32::from(unit)));
    of_admin.wrapping_mul(power).wrapping_add(of_code).to_string()
}

/// Whether the settings let lean code run in this process : unless they turn it off, in a server (the agent of a
/// sandbox runs code in the runner it is in).
fn is_on(app: &App) -> bool {
    app.agent.is_none() && app.settings.am.sandbox.code_in_server != Some(false)
}

/// Whether a request is one whose lean code runs here : not one which asks for what only a sandbox gives (who ran
/// it, one of the oldest sandboxes), and not one of the admin panel which tries code out.
fn request_allows(headers: &Document) -> bool {
    let said =
        |name: &str| headers.get(name).is_some_and(|value| !matches!(value, Bson::String(text) if text.is_empty()));
    let with_meta = headers.get(header::META).is_some_and(|value| to_text(value).eq_ignore_ascii_case("true"));
    !with_meta
        && ![
            header::TEST_HOOK,
            header::TEST_EVENT,
            header::CODE_HASH,
            header::CODE_EXEC_ID,
            header::INTER_COMM,
            header::RUN_IN_SANDBOX,
        ]
        .iter()
        .any(|name| said(name))
}

/// `g.req` of a run, as the engine asks for it : `req`, with the parts which are kept ([`Kept`]) where `req` holds
/// their place.
struct Request {
    req: Document,
    kept: Vec<Kept>,
    /// The pieces of the run, when the parts none of them is taken to write are frozen for it ([`Known::freezes`]) :
    /// `None` for a run nothing is frozen for.
    only_reads: Option<Vec<Arc<Known>>>,
}

/// The largest whole number which is written as a number of JSON : a 64 bit number beyond it is written as its two
/// halves (`am_value::json::write_i64`, which has the same bound).
const JS_INT_MAX: i64 = 1 << 53;

impl Parts for Request {
    fn head(&self) -> Head {
        let mut names = Vec::with_capacity(256);
        let mut plain = Vec::with_capacity(128);
        let mut form = String::with_capacity(288);
        names.push(b'[');
        // A part which is `undefined` is no part of what a sandbox is sent.
        for (name, value) in self.req.iter().filter(|(_, value)| !matches!(value, Bson::Undefined)) {
            // A part which is kept is what was kept of it, not what holds its place.
            let value = Kept::of(&self.kept, name).map_or(value, |kept| &*kept.value);
            if names.len() > 1 {
                names.push(b',');
            }
            write_string(&mut names, name);
            // What is no object and no list is said at once : it is read whatever the code does.
            let later = matches!(value, Bson::Document(_) | Bson::Array(_));
            form.push(if later { '1' } else { '0' });
            if !later {
                plain.push(if plain.is_empty() { b'{' } else { b',' });
                write_string(&mut plain, name);
                plain.push(b':');
                write_bson(&mut plain, value);
            }
        }
        names.push(b']');
        if !plain.is_empty() {
            plain.push(b'}');
        }
        form.push_str(&String::from_utf8_lossy(&names));
        Head { form, plain: String::from_utf8(plain).unwrap_or_default() }
    }

    /// The same as [`Parts::head`], part by part : a part which is said at once is told as the value `JSON.parse`
    /// makes of what `write_bson` writes of it, where that is a text, a number, yes or no, or nothing.
    fn shown<'a>(&'a self, into: &mut Vec<Shown<'a>>) -> bool {
        for (name, value) in self.req.iter().filter(|(_, value)| !matches!(value, Bson::Undefined)) {
            let value = Kept::of(&self.kept, name).map_or(value, |kept| &*kept.value);
            #[expect(clippy::cast_precision_loss, reason = "a whole number JavaScript holds exactly")]
            let said = match value {
                Bson::Document(_) | Bson::Array(_) => Said::Later,
                Bson::String(text) | Bson::Symbol(text) => Said::Text(text),
                Bson::Boolean(flag) => Said::Flag(*flag),
                Bson::Null => Said::Nothing,
                Bson::Int32(number) => Said::Number(f64::from(*number)),
                Bson::Int64(number) if (-JS_INT_MAX..=JS_INT_MAX).contains(number) => Said::Number(*number as f64),
                // (A number which is none is written `null` ; and no sign is written of a zero.)
                Bson::Double(number) if !number.is_finite() => Said::Nothing,
                Bson::Double(number) => Said::Number(if *number == 0.0 { 0.0 } else { *number }),
                _ => Said::Other,
            };
            let only_read = matches!(said, Said::Later)
                && self.only_reads.as_ref().is_some_and(|pieces| !pieces.iter().any(|piece| piece.writes(name)));
            into.push(Shown { name, said, only_read });
        }
        true
    }

    fn part(&self, key: &str) -> Option<String> {
        let value = self.req.get(key).filter(|value| !matches!(value, Bson::Undefined))?;
        // The text which is kept of the part is the one written of its value.
        if let Some(kept) = Kept::of(&self.kept, key) {
            return Some(kept.plain.as_ref().to_owned());
        }
        let mut out = Vec::with_capacity(256);
        write_bson(&mut out, value);
        String::from_utf8(out).ok()
    }
}

/// What a lean run was answered by `g.sys`, when the run was given up afterwards : its code runs in its sandbox,
/// and is answered there with the same answers ([`crate::sys::Sys::answered`]). No call is made twice.
#[derive(Debug, Clone)]
pub(crate) struct Answered {
    /// The call, as a runner names it : `db.getAll`.
    pub(crate) api: String,
    /// What it was called with.
    pub(crate) args: Vec<Bson>,
    /// What it was answered.
    pub(crate) called: Called,
}

/// What a run in the server itself was answered before it was given up, for the `g.sys` of the sandbox its code
/// runs in then : the same calls, in their order, are answered the same there, and are not made twice.
#[derive(Debug, Default)]
pub(crate) struct AnsweredBefore(parking_lot::Mutex<std::collections::VecDeque<Answered>>);

impl AnsweredBefore {
    pub(crate) fn of(answered: Vec<Answered>) -> Self {
        Self(parking_lot::Mutex::new(answered.into()))
    }

    /// What a call was answered before, when it is the next one of the calls which were. A call which is another
    /// one ends that : nothing of what was answered is used from there on.
    pub(crate) fn next(&self, api: &str, args: &[Bson]) -> Option<Called> {
        let mut answered = self.0.lock();
        match answered.front() {
            Some(first) if first.api == api && first.args == args => answered.pop_front().map(|first| first.called),
            Some(_) => {
                answered.clear();
                None
            }
            None => None,
        }
    }
}

/// What a lean run left, as a runner of a sandbox says it.
#[derive(Debug, Default)]
pub(crate) struct Ran {
    /// The parts of `g.req` the code changed.
    pub(crate) changed: Document,
    /// `g.res`.
    pub(crate) res: Document,
    /// The rows the code handed back without looking at them, written as JSON already, for a caller who keeps
    /// them so ([`run`]) : they are the `output` of `res`, which says `null` in their place.
    pub(crate) rows: Option<crate::response::Rendered>,
}

/// What comes back of an answer the code hands back unseen.
enum HandedBack {
    /// A list of rows, as the text it is written as ([`am_sandbox::value::handed_text`]).
    Rows(crate::response::Rendered),
    /// Anything else, and rows which are not written as text : the value.
    Value(Bson),
}

impl HandedBack {
    /// What the logger of a runner writes of what comes back (`JSON.stringify(value, null, 4)`) : the JSON this
    /// server writes of it is what `JSON.stringify(value)` writes, so it is that JSON, with four spaces a level.
    fn logged(&self) -> Option<String> {
        match self {
            Self::Rows(rows) => indented(&rows.json),
            Self::Value(value) => {
                let mut json = Vec::new();
                write_bson(&mut json, value);
                indented(&json)
            }
        }
    }

    /// Puts what comes back where it goes : the `output` of `g.res`, or, for rows whose caller keeps them as they
    /// are written (`keeps_rows`), next to it. `Err` for rows which can not be read after all.
    fn put(self, left: &mut Document, keeps_rows: bool) -> Result<Option<crate::response::Rendered>, GivenUp> {
        match self {
            Self::Value(output) => {
                left.insert("output", output);
                Ok(None)
            }
            Self::Rows(rows) if keeps_rows => Ok(Some(rows)),
            Self::Rows(rows) => {
                let read = std::str::from_utf8(&rows.json).ok().and_then(|text| am_value::json::parse(text).ok());
                let output =
                    read.ok_or_else(|| GivenUp::Engine("the rows which were handed back can not be read".to_owned()))?;
                left.insert("output", output);
                Ok(None)
            }
        }
    }
}

/// What `JSON.stringify(value, null, 4)` writes of a value `JSON.stringify(value)` writes as `json` : the same tokens,
/// with a line and four more spaces a level inside every object and list which is not empty, and a space after the
/// colon of a name. `None` for JSON which has anything between its tokens : it is not what was looked for.
fn indented(json: &[u8]) -> Option<String> {
    fn line(out: &mut Vec<u8>, depth: usize) {
        out.push(b'\n');
        out.resize(out.len() + depth * 4, b' ');
    }
    let mut out = Vec::with_capacity(json.len() + json.len() / 2);
    let mut depth = 0_usize;
    let mut at = 0;
    while let Some(&byte) = json.get(at) {
        match byte {
            b'"' => {
                let start = at;
                at += 1;
                loop {
                    match json.get(at)? {
                        b'\\' => at += 2,
                        b'"' => break,
                        _ => at += 1,
                    }
                }
                out.extend_from_slice(json.get(start..=at)?);
            }
            b'{' | b'[' => {
                let close = if byte == b'{' { b'}' } else { b']' };
                out.push(byte);
                if json.get(at + 1) == Some(&close) {
                    out.push(close);
                    at += 1;
                } else {
                    depth += 1;
                    line(&mut out, depth);
                }
            }
            b'}' | b']' => {
                depth = depth.checked_sub(1)?;
                line(&mut out, depth);
                out.push(byte);
            }
            b',' => {
                out.push(byte);
                line(&mut out, depth);
            }
            b':' => out.extend_from_slice(b": "),
            b' ' | b'\t' | b'\n' | b'\r' => return None,
            _ => out.push(byte),
        }
        at += 1;
    }
    if depth != 0 {
        return None;
    }
    String::from_utf8(out).ok()
}

/// Writes the logs of a run which hold the answer its code handed back unseen ([`Logged`]) : what the logger of a
/// runner writes of that answer, between the texts around it. `moved` : how many logs were put before them since
/// the run ended (what the call logged, for a run which ended before its call was made).
fn write_logged(left: &mut Document, logged: &Logged, moved: usize, output: &HandedBack) -> Result<(), GivenUp> {
    let written =
        output.logged().ok_or_else(|| GivenUp::Engine("what was handed back can not be logged".to_owned()))?;
    let Some(Bson::Array(logs)) = left.get_mut("logs") else {
        return Err(GivenUp::Engine("a run which logged has no logs".to_owned()));
    };
    for (at, texts) in &logged.logs {
        match logs.get_mut(at.saturating_add(moved)) {
            Some(Bson::String(log)) if log.is_empty() => *log = texts.join(&written),
            _ => return Err(GivenUp::Engine("a log which holds what was handed back is not where it was".to_owned())),
        }
    }
    Ok(())
}

/// Runs pieces of code which follow each other, in this process, when all of them are lean and the request is one
/// whose lean code runs here : what they changed of `g.req` and what they left as `g.res`, as a runner of a
/// sandbox says them. `Err` when they run in their sandbox : they are not lean, or the run was given up ; with what
/// the run was answered by `g.sys` until then, for the sandbox. `req` and `res` are what they were either way.
///
/// `keeps_rows` : rows the code hands back without looking at them stay the JSON they are written as
/// ([`Ran::rows`]) : who asks writes them into its answer as they are. `made_of` : where the tables are noted whose rows
/// the code reads. `for_request` : the number of the request the code runs for ([`crate::sys::Sys::for_request`]). `patience` :
/// how long the code may take, here and in its sandbox.
#[expect(clippy::too_many_arguments, reason = "what a run of code is made of")]
pub(crate) async fn run(
    app: &Arc<App>,
    account: &Account,
    user_id: &str,
    category: &str,
    admin_path: &str,
    group: &[CodeToRun],
    (req, kept): (&mut Document, &[Kept]),
    res: &Document,
    (quiet, keeps_rows): (bool, bool),
    made_of: Option<&Arc<crate::cache::MadeOf>>,
    for_request: Option<u64>,
    patience: Duration,
) -> Result<Ran, Vec<Answered>> {
    if !is_on(app) || account.among_oldest.is_some() {
        return Err(Vec::new());
    }
    if !req.get_document("headers").is_ok_and(request_allows) || app.coverage.is_on(user_id) {
        return Err(Vec::new());
    }
    // An id of MongoDB the code looks at is the one of the runner of its account : the runner's own where the
    // account installs nothing (no package, no image of its own), else maybe the one of the package `bson`.
    let environment = &account.environment;
    let ids =
        environment.runtime.name() == "node" && environment.packages.is_empty() && environment.dockerfile.is_none();
    // `g.sys` of the run, made when the code asks for the first time.
    let sys = |req: &Document| -> Arc<dyn Calls> {
        let sys = crate::sys::Sys::new(Arc::clone(app), category, admin_path, req);
        Arc::new(sys.quiet(quiet).made_of(made_of.cloned()).for_request(for_request))
    };
    // Code without a seal waits for the program which says whether it is lean, half the time the code may take at
    // most : what is left is the sandbox's.
    let learn = LEARN.min(patience / 2);
    let given = (BUDGET, learn);
    match asked_with(&account.id, group, (req, kept), res, quiet, given, ids, keeps_rows, &sys).await {
        Some(Ok(left)) => {
            DONE.fetch_add(1, Ordering::Relaxed);
            Ok(left)
        }
        Some(Err((why, answered))) => {
            let given_up = GIVEN_UP.fetch_add(1, Ordering::Relaxed) + 1;
            tracing::debug!(?why, account = %account.id, calls = answered.len(), done = DONE.load(Ordering::Relaxed), given_up, "a lean run was given up : its code runs in its sandbox");
            Err(answered)
        }
        None => Err(Vec::new()),
    }
}

/// How a pass of a run ended ([`pass`]).
enum Pass {
    /// It ended : what it left, the calls it made (each one answered), the call whose answer it handed back, and
    /// where it logged that answer.
    Done { changed: Document, left: Document, calls: Vec<Ask>, handed: Option<usize>, logged: Option<Box<Logged>> },
    /// It waits for the answers of calls : all the calls it made.
    Asks(Vec<Ask>),
}

/// Where lean code runs, for what answers its calls : nothing has to happen there, a read asks nothing of it.
#[derive(Debug)]
struct Here;

impl There for Here {
    fn runtime(&self) -> &str {
        "node"
    }

    fn ask<'a>(&'a self, what: &'a str, _: Bson) -> BoxFuture<'a, Result<Bson, Wrong>> {
        Box::pin(async move {
            Err(Wrong::Exception { message: format!("'{what}' is not done where lean code runs."), stack: None })
        })
    }
}

/// What a call was answered, as the run which made it is handed it.
struct Answer {
    asked: Ask,
    answered: Answered,
    /// What the engine is handed : the text a runner of a sandbox is answered, or the word that the answer is
    /// handed back unseen.
    text: String,
    /// The answer as it comes back from code which hands it back unseen ([`am_sandbox::value::handed`]).
    handed: Option<HandedBack>,
}

/// Whether a call only reads, as it is made : one of the calls which read, and not one which asks for the hooks of
/// the API it calls (they are code, which may do anything).
fn only_reads(api: &str, args: &[Bson]) -> bool {
    if !am_code::lean::READS.contains(&api) {
        return false;
    }
    let runs_hooks = || {
        let asked = args.first().and_then(Bson::as_document).and_then(|query| query.get("skipHookRunning"));
        asked.is_some_and(|skip| !am_value::js::value::is_nullish(skip) && !is_truthy(skip))
    };
    !(api.starts_with("db.") && runs_hooks())
}

/// Makes a call a lean run asked for, and says what the run is handed of the answer. `hands_back` : the code hands
/// what it is answered back without looking at it.
async fn answer(calls: &dyn Calls, asked: Ask, hands_back: bool) -> Result<Answer, GivenUp> {
    let Ok(Bson::Array(args)) = am_value::json::parse(&asked.args).map(am_sandbox::value::read) else {
        return Err(GivenUp::Engine("what a call was given can not be read".to_owned()));
    };
    if !only_reads(&asked.api, &args) {
        return Err(GivenUp::Unsure(format!("g.sys.{} does more than read", asked.api)));
    }
    let called = am_sandbox::call(calls, &asked.api, args.clone(), Arc::new(Here)).await;
    // The answer of a call which gave something, in the form which says what a value is : read once, to see what
    // comes back of it when the code hands it back unseen.
    let mut handed = None;
    if hands_back && called.outcome.is_ok() {
        let mut value = Vec::new();
        match (&called.written, &called.outcome) {
            (Some(written), _) if !written.plain => value.extend_from_slice(&written.json),
            (None, Ok(given)) => am_sandbox::value::write(&mut value, given),
            _ => {}
        }
        // A list of rows goes from text to text : nothing is made of the rows.
        handed = am_sandbox::value::handed_text(&value)
            .map(|(json, rows)| HandedBack::Rows(crate::response::Rendered { json, rows, tagged: None }));
        if handed.is_none() {
            let read = std::str::from_utf8(&value).ok().and_then(|text| am_value::json::parse(text).ok());
            // What is no object and no list is handed to the code itself : it is small, and what the code does
            // with a value which is nothing (`undefined`) is the code's.
            let read = read
                .filter(|read| matches!(read, Bson::Array(_) | Bson::Document(_)))
                .and_then(am_sandbox::value::handed);
            handed = read.filter(|handed| matches!(handed, Bson::Array(_) | Bson::Document(_))).map(HandedBack::Value);
        }
    }
    let mut text = Vec::with_capacity(if handed.is_some() {
        64
    } else {
        called.written.as_ref().map_or(256, |written| written.json.len() + 64)
    });
    if handed.is_some() {
        text.extend_from_slice(br#"{"ok":true,"handed":true,"logs":["#);
        for (index, log) in called.logs.iter().enumerate() {
            if index > 0 {
                text.push(b',');
            }
            write_string(&mut text, log);
        }
        text.extend_from_slice(b"]}");
    } else {
        // As a frame of the backend carries the answer of a call to the runner of JavaScript.
        text.extend_from_slice(br#"{"t":"result""#);
        am_sandbox::write_called(&mut text, &called);
        text.push(b'}');
        if text.len() > LARGEST_ANSWER {
            return Err(GivenUp::Unsure(format!("g.sys.{} answers {} bytes the code looks at", asked.api, text.len())));
        }
    }
    let text = String::from_utf8(text).map_err(|_| GivenUp::Engine("the answer of a call is no text".to_owned()))?;
    Ok(Answer { answered: Answered { api: asked.api.clone(), args, called }, asked, text, handed })
}

/// How long a pass of lean code took, which [`SLOW`] is held to (`slow`). The clock also counts the time its thread
/// waited for a processor : on a busy machine (a load of many connections, the databases on the same processors, a
/// processor of another kind emulated) quick code had passes of more than that, went to its sandbox for minutes, and
/// a server without sandboxes answered its requests with errors all that time. So a pass the clock says was slow took
/// how long its thread ran, when that was noted before it (`ran_before`, [`Known::is_watched`]) : never more than the
/// clock says. Where the system does not say how long a thread ran, the clock decides alone.
fn pass_took(started: std::time::Instant, ran_before: Option<u64>, slow: Duration) -> Duration {
    let by_clock = started.elapsed();
    if by_clock <= slow {
        return by_clock;
    }
    match (ran_before, am_jslib::lean::thread_ran_micros()) {
        (Some(before), Some(now)) => Duration::from_micros(now.saturating_sub(before)).min(by_clock),
        _ => by_clock,
    }
}

/// Runs pieces of code in the engine of an account, when all of them are lean, and answers what they ask of
/// `g.sys` : the run is made again with the answers until it ends ([`pass`]). What it left, or why it was given up
/// and what it had been answered by then. `None` for pieces which are not all lean : nothing was run.
///
/// `ids` : an id of MongoDB the code looks at is the one of the runner of its account. `calls` gives what answers
/// the calls, for the request as it is : it is asked once, when the code asks for the first time.
#[cfg(test)]
#[expect(clippy::too_many_arguments, reason = "what a run of code is made of")]
async fn asked(
    account: &str,
    group: &[CodeToRun],
    req: &mut Document,
    res: &Document,
    quiet: bool,
    budget: Duration,
    ids: bool,
    keeps_rows: bool,
    calls: &(dyn Fn(&Document) -> Arc<dyn Calls> + Sync),
) -> Option<Result<Ran, (GivenUp, Vec<Answered>)>> {
    asked_with(account, group, (req, &[]), res, quiet, (budget, LEARN), ids, keeps_rows, calls).await
}

/// [`asked`], for a request some parts of which are kept ([`Kept`]) : `req` holds their place. `budget` is the time
/// the run may take, `learn` how long it waits for the program which says whether code without a seal is lean.
#[expect(clippy::too_many_arguments, reason = "what a run of code is made of")]
async fn asked_with(
    account: &str,
    group: &[CodeToRun],
    (req, kept): (&mut Document, &[Kept]),
    res: &Document,
    quiet: bool,
    (budget, learn): (Duration, Duration),
    ids: bool,
    keeps_rows: bool,
    calls: &(dyn Fn(&Document) -> Arc<dyn Calls> + Sync),
) -> Option<Result<Ran, (GivenUp, Vec<Answered>)>> {
    let pieces: Vec<Arc<Known>> = group.iter().map(|piece| known(&piece.code.code)).collect();
    // A piece known not to run here is enough : nothing is asked for the others.
    if pieces.iter().any(|piece| piece.verdict.get().is_some() && !piece.is_lean()) {
        return None;
    }
    for piece in &pieces {
        if !piece.learn(learn).await {
            return None;
        }
    }
    if !pieces.iter().all(|piece| piece.is_lean()) {
        return None;
    }
    let mut written = Vec::with_capacity(256);
    am_value::json::write_document(&mut written, res);
    if written.len() > LARGEST_RES {
        return None;
    }
    let res = String::from_utf8(written).ok()?;
    for piece in &pieces {
        piece.ran.fetch_add(1, Ordering::Relaxed);
    }
    // One piece which hands back what it is answered : nothing else of the run could look at it.
    let hands_back = matches!(pieces.as_slice(), [one] if one.lean().is_some_and(|lean| lean.hands_back));
    let mut answers: Vec<Answer> = Vec::new();
    let mut answering: Option<Arc<dyn Calls>> = None;
    let mut took = Duration::ZERO;
    let given_up = |why: GivenUp, answers: Vec<Answer>| {
        for piece in &pieces {
            piece.gave_up(&why);
        }
        Some(Err((why, answers.into_iter().map(|answer| answer.answered).collect())))
    };
    // What a pass asked is what the passes before it asked, and more : code is a function of what it is called
    // with and answered.
    let same = |made: &[Ask], answers: &[Answer]| {
        made.len() >= answers.len() && made.iter().zip(answers).all(|(made, answer)| *made == answer.asked)
    };
    let watched = pieces.iter().any(|piece| piece.is_watched());
    for round in 0..=MOST_ROUNDS {
        let started = std::time::Instant::now();
        let ran_before = if watched { am_jslib::lean::thread_ran_micros() } else { None };
        let passed = {
            let texts: Vec<&str> = answers.iter().map(|answer| answer.text.as_str()).collect();
            pass(account, group, &pieces, (req, kept), &res, quiet, budget, ids, &texts, hands_back)
        };
        // A pass which made its engine or loaded its code says nothing about how long the code takes.
        took = if am_jslib::lean::last_run_was_cold() {
            Duration::MAX
        } else {
            took.saturating_add(pass_took(started, ran_before, SLOW))
        };
        match passed {
            Err(why) => return given_up(why, answers),
            Ok(Pass::Done { changed, mut left, calls: mut made, handed, logged }) => {
                // Code which hands back what its one call is answered ended with what stands for the answer,
                // before the call was made : it is made now. An answer which can be handed back is the `output` of
                // the run ; any other one (the call threw, it gave no object and no list) is handed to the code
                // itself : the run is made again with it.
                if hands_back && answers.is_empty() && made.len() == 1 && handed == Some(0) {
                    let Some(asked) = made.pop() else { continue };
                    let answering = answering.get_or_insert_with(|| calls(req));
                    let mut answered = match answer(answering.as_ref(), asked, true).await {
                        Ok(answered) => answered,
                        Err(why) => return given_up(why, answers),
                    };
                    let Some(output) = answered.handed.take() else {
                        answers.push(answered);
                        continue;
                    };
                    // What the call logged is in the logs of the run, after what the code logged before it, and before
                    // what it logged once it was answered.
                    let moved = answered.answered.called.logs.len();
                    if let Some(Bson::Array(logs)) = left.get_mut("logs") {
                        let at = logged.as_ref().map_or(logs.len(), |logged| logged.at.min(logs.len()));
                        logs.splice(at..at, answered.answered.called.logs.iter().cloned().map(Bson::String));
                    }
                    if let Some(logged) = &logged
                        && let Err(why) = write_logged(&mut left, logged, moved, &output)
                    {
                        return given_up(why, vec![answered]);
                    }
                    let rows = match output.put(&mut left, keeps_rows) {
                        Ok(rows) => rows,
                        Err(why) => return given_up(why, vec![answered]),
                    };
                    if took > SLOW && took != Duration::MAX {
                        for piece in &pieces {
                            piece.was_slow(took);
                        }
                    }
                    return Some(Ok(Ran { changed, res: left, rows }));
                }
                if made.len() != answers.len() || !same(&made, &answers) {
                    return given_up(GivenUp::Unsure("the run did not ask what it asked before".to_owned()), answers);
                }
                // The answer the code handed back unseen is its `output`.
                let mut rows = None;
                if let Some(handed) = handed {
                    let put = match answers.get_mut(handed).and_then(|answer| answer.handed.take()) {
                        Some(output) => logged
                            .as_ref()
                            .map_or(Ok(()), |logged| write_logged(&mut left, logged, 0, &output))
                            .and_then(|()| output.put(&mut left, keeps_rows)),
                        None => Err(GivenUp::Engine("what the run handed back is not what it was handed".to_owned())),
                    };
                    match put {
                        Ok(kept) => rows = kept,
                        Err(why) => return given_up(why, answers),
                    }
                } else if answers.iter().any(|answer| answer.handed.is_some()) || logged.is_some() {
                    return given_up(GivenUp::Unsure("what was to be handed back was not".to_owned()), answers);
                }
                if took > SLOW && took != Duration::MAX {
                    for piece in &pieces {
                        piece.was_slow(took);
                    }
                }
                return Some(Ok(Ran { changed, res: left, rows }));
            }
            Ok(Pass::Asks(made)) => {
                if made.len() <= answers.len() || !same(&made, &answers) {
                    return given_up(GivenUp::Unsure("the run did not ask what it asked before".to_owned()), answers);
                }
                // Code which asks again and again is made again from its start as often : it waits better in
                // its sandbox. Nothing more is asked for it here.
                if round == MOST_ROUNDS {
                    return given_up(
                        GivenUp::NotLean(format!("the code asks more than {MOST_ROUNDS} times one after the other")),
                        answers,
                    );
                }
                if made.len() > MOST_CALLS {
                    return given_up(GivenUp::NotLean(format!("the code makes more than {MOST_CALLS} calls")), answers);
                }
                let answering = answering.get_or_insert_with(|| calls(req));
                for asked in made.into_iter().skip(answers.len()) {
                    match answer(answering.as_ref(), asked, hands_back).await {
                        Ok(answer) => answers.push(answer),
                        Err(why) => return given_up(why, answers),
                    }
                }
            }
        }
    }
    // (Every pass ends the run, gives it up, or is followed by another one : the last one asks nothing more.)
    given_up(GivenUp::Engine("a run went on after its last pass".to_owned()), answers)
}

/// Runs pieces of code in the engine of an account, when all of them are lean and none asks `g.sys` : what they
/// left ([`run`]), or why the run was given up. `None` for pieces which are not all lean : nothing was run.
#[cfg(test)]
fn ran(
    account: &str,
    group: &[CodeToRun],
    req: &mut Document,
    res: &Document,
    quiet: bool,
    budget: Duration,
) -> Option<Result<(Document, Document), GivenUp>> {
    let pieces: Vec<Arc<Known>> = group.iter().map(|piece| known(&piece.code.code)).collect();
    if !pieces.iter().all(|piece| piece.is_lean()) {
        return None;
    }
    let mut written = Vec::with_capacity(256);
    am_value::json::write_document(&mut written, res);
    let res = String::from_utf8(written).ok()?;
    Some(match pass(account, group, &pieces, (req, &[]), &res, quiet, budget, false, &[], false) {
        Ok(Pass::Done { changed, left, .. }) => Ok((changed, left)),
        Ok(Pass::Asks(_)) => Err(GivenUp::Waits),
        Err(why) => Err(why),
    })
}

/// One pass of a run in the engine of an account : the pieces (all lean, `pieces` is what is known of each) run
/// from their start, on `req` and `res` (`g.res` as JSON), with the answers of the calls the passes before asked.
#[expect(clippy::too_many_arguments, reason = "what a run of code is made of")]
fn pass(
    account: &str,
    group: &[CodeToRun],
    pieces: &[Arc<Known>],
    (req, kept): (&mut Document, &[Kept]),
    res: &str,
    quiet: bool,
    budget: Duration,
    ids: bool,
    answers: &[&str],
    hands_back: bool,
) -> Result<Pass, GivenUp> {
    let of_engine: Vec<Piece<'_>> = pieces
        .iter()
        .zip(group)
        .filter_map(|(known, piece)| {
            let lean = known.lean()?;
            let has_map = piece.code.source_map.as_deref().is_some_and(|map| !map.is_empty());
            Some(Piece {
                key: known.id,
                code: &known.code,
                top: &lean.top,
                has_map,
                keeps_on: piece.code.do_not_return_on_output,
                makes_no_promise: lean.makes_no_promise && !with_turns(),
                without_async: known.without_async(),
            })
        })
        .collect();
    let asks = pieces.iter().any(|known| known.lean().is_some_and(|lean| lean.asks));
    let host = am_jslib::lean::Host {
        types: am_sandbox::TYPES_JS,
        globals: &am_code::lean::GLOBALS_OF_LEAN,
        reads: &am_code::lean::READS,
    };
    let run = am_jslib::lean::Run { account, pieces: &of_engine, quiet, res, budget, asks, ids, answers, hands_back };
    // The request goes to the engine for the pass, and comes back as it was. What none of the pieces is taken to
    // write is frozen for the pass, while that guess held for each of them.
    let mut ran = |only_reads: Option<Vec<Arc<Known>>>| {
        let parts = Rc::new(Request { req: std::mem::take(req), kept: kept.to_vec(), only_reads });
        let outcome = am_jslib::lean::run(&host, &run, Rc::clone(&parts) as Rc<dyn Parts>);
        *req = Rc::try_unwrap(parts).map_or_else(|parts| parts.req.clone(), |parts| parts.req);
        outcome
    };
    let outcome = match ran(pieces.iter().all(|known| known.freezes()).then(|| pieces.to_vec())) {
        // Given up with a part frozen : a pass which is given up used nothing and changed nothing, so the same pass
        // is made at once the way it always was, with nothing frozen. When that one ends, a piece writes what it was
        // taken to only read : nothing is frozen for these pieces again. When it is given up as well, the code is
        // given up for what it is.
        Outcome::GivenUp(GivenUp::Frozen(why)) => {
            let again = ran(None);
            if !matches!(again, Outcome::GivenUp(_)) {
                for known in pieces {
                    if !known.writes_more.swap(true, Ordering::Relaxed) {
                        tracing::debug!(
                            why,
                            code = known.id,
                            "lean code writes a part of its request it was taken to only read : nothing is frozen for it from now on"
                        );
                    }
                }
            }
            again
        }
        other => other,
    };
    let (changed, left, calls, handed, logged) = match outcome {
        Outcome::Done { changed, res, calls, handed, logged } => (changed, res, calls, handed, logged),
        Outcome::Asks(calls) => return Ok(Pass::Asks(calls)),
        Outcome::GivenUp(why) => return Err(why),
    };
    // Read as what a runner answers a plain run with is read (`am_sandbox::link::read_done`). What nothing was left
    // in is what that reading gives of it.
    let read = |json: &str| match am_value::json::parse(json) {
        Ok(Bson::Document(read)) => Ok(read),
        Ok(_) => Err("no object".to_owned()),
        Err(error) => Err(error.to_string()),
    };
    let changed = changed.as_deref().map_or_else(|| Ok(Document::new()), read);
    let left = match left {
        Left::Json(json) => read(&json),
        Left::Untouched => Ok(doc! { "errors": [], "shared": {}, "headers": {}, "warnings": [], "logs": [] }),
        Left::UntouchedEmpty => Ok(doc! { "shared": {}, "headers": {}, "errors": [], "warnings": [], "logs": [] }),
        Left::Returned(output) => returned(output.as_deref(), true),
        Left::ReturnedEmpty(output) => returned(output.as_deref(), false),
    };
    match (changed, left) {
        (Ok(changed), Ok(left)) => Ok(Pass::Done { changed, left, calls, handed, logged: logged.map(Box::new) }),
        (changed, left) => Err(GivenUp::Engine(format!(
            "what the run left can not be read : {}",
            changed.err().or(left.err()).unwrap_or_default()
        ))),
    }
}

/// Whether code which makes no promise is run with the turns of promises all the same : never, but in a test which
/// holds both ways of running it against the runner of a sandbox.
#[cfg(not(test))]
const fn with_turns() -> bool {
    false
}

#[cfg(test)]
thread_local! {
    static WITH_TURNS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
fn with_turns() -> bool {
    WITH_TURNS.get()
}

/// `g.res` of a run which left nothing in it but what a piece of code returned ([`Left::Returned`],
/// [`Left::ReturnedEmpty`]), as the text the runner writes of it is read : `output` is the JSON of what was
/// returned (`None` for what JSON has no text for), `errors_first` says which of the two answers the run started
/// with (`{"errors":[]}`, or `{}`).
fn returned(output: Option<&str>, errors_first: bool) -> Result<Document, String> {
    let output = output.map(am_value::json::parse).transpose().map_err(|error| error.to_string())?;
    let nothing = || Bson::Array(Vec::new());
    let mut left = Document::new();
    if errors_first {
        left.insert("errors", nothing());
    }
    if let Some(output) = output {
        left.insert("output", output);
    }
    left.insert("shared", Document::new());
    left.insert("headers", Document::new());
    if !errors_first {
        left.insert("errors", nothing());
    }
    left.insert("warnings", nothing());
    left.insert("logs", nothing());
    left.insert("isReturnByUser", true);
    Ok(left)
}

#[cfg(test)]
#[path = "lean_parity.rs"]
mod parity;

#[cfg(test)]
mod tests {
    use super::*;

    const HOOK: &str = "\"use strict\";\nasync function main(g) { g.req.query.seen = true; }\nmodule.exports = main;";

    #[test]
    fn what_was_handed_back_is_logged_as_json_stringify_with_four_spaces_writes_it() {
        let indented = |json: &str| indented(json.as_bytes());
        assert_eq!(indented("[]").as_deref(), Some("[]"));
        assert_eq!(indented("{}").as_deref(), Some("{}"));
        assert_eq!(indented("5").as_deref(), Some("5"));
        assert_eq!(
            indented(r#"[{"a":1,"b":[],"c":{},"d":"x,{:}\"]\\","e":[null,true,{"f":-0.5e-7}]},2]"#).as_deref(),
            Some(
                "[\n    {\n        \"a\": 1,\n        \"b\": [],\n        \"c\": {},\n        \"d\": \"x,{:}\\\"]\\\\\",\n        \"e\": [\n            null,\n            true,\n            {\n                \"f\": -0.5e-7\n            }\n        ]\n    },\n    2\n]"
            )
        );
        // Not what JSON.stringify writes : nothing is made of it.
        assert_eq!(indented("[1, 2]"), None);
        assert_eq!(indented("[1"), None);
        assert_eq!(indented(r#"["open"#), None);
    }

    #[test]
    fn what_is_known_of_code_is_found_out_once() {
        let first = known(HOOK);
        assert!(first.is_lean());
        // It makes no promise : what a run without promises loads is the same code without its `async`.
        assert_eq!(
            first.without_async(),
            Some("\"use strict\";\n      function main(g) { g.req.query.seen = true; }\nmodule.exports = main;")
        );
        assert!(Arc::ptr_eq(&first, &known(HOOK)), "the same code is known once");
        let other = known("\"use strict\";\nasync function main(g) { return new Date(); }\nmodule.exports = main;");
        assert!(!other.is_lean());
        assert_ne!(first.id, other.id);
        // The hash of an account's id followed by its code is the one of the two written as one text.
        for (admin, code) in [
            ("608ea15e890e0c4d20101a4d", HOOK),
            ("608ea15e890e0c4d20101a4d", "module.exports = 1;"),
            ("", "module.exports = 1;"),
            ("608ea15e890e0c4d20101a4d", ""),
            ("ä€😀", "// 😀 € ü\nmodule.exports = () => '\u{10348}';"),
            ("x", &"long code ".repeat(5000)),
        ] {
            assert_eq!(
                hash_of(admin, code),
                crate::code::hash_code(&format!("{admin}{code}")),
                "{admin} {}",
                code.len()
            );
        }
        assert_eq!(hash_of("608ea15e890e0c4d20101a4d", "module.exports = 1;"), "1100090675");
    }

    /// What a save compiles carries whether it is lean : a run reads it in the code, and asks the program nothing.
    #[tokio::test]
    async fn a_save_seals_whether_code_is_lean_and_a_run_reads_it_there() {
        asks_the_program();
        let typescript = "import * as T from 'types';\nasync function main(g: T.IAMGlobal) {\n    g.req.query.sealed = true;\n}\nmodule.exports = main;\n";
        let saved = crate::sites::hooks::common::compiled(typescript).await.expect("compiled");
        let Some(Verdict::Lean(lean)) = am_code::lean::unseal(&saved.code) else {
            panic!("sealed lean : {}", saved.code)
        };
        assert_eq!(lean.writes.as_deref(), Some(&["query".to_owned()][..]));
        let piece = known(&saved.code);
        assert!(piece.verdict.get().is_some(), "known from its seal, before any run");
        assert!(piece.is_lean() && !piece.learning.load(Ordering::Relaxed));
        let group = [CodeToRun {
            code: am_sandbox::Code {
                code: saved.code.clone(),
                source_map: Some(saved.map.clone()),
                ..am_sandbox::Code::default()
            },
            native: Bson::Boolean(false),
            ..CodeToRun::default()
        }];
        let mut req = doc! { "query": {} };
        let nothing = |_: &Document| -> Arc<dyn Calls> { panic!("the code asks nothing") };
        let res = Document::new();
        let ran = asked("sealed", &group, &mut req, &res, true, Duration::from_secs(5), true, false, &nothing).await;
        if let Some(Err((why, _))) = &ran {
            panic!("given up : {why:?}");
        }
        assert!(matches!(ran, Some(Ok(_))), "the code ran here");
        // Code of another language is refused : nothing is kept of it.
        let python = "def main(g):\n    return 1\n";
        assert!(crate::sites::hooks::common::compiled_in(python, Some("python")).await.is_err());
    }

    /// Code without a seal (compiled before saves sealed code) is asked of the program `am_tools` the first time a
    /// run needs it ; sealed code never is.
    #[tokio::test]
    async fn code_without_a_seal_is_asked_of_the_program_once() {
        asks_the_program();
        let code = "\"use strict\";\nasync function main(g) { g.req.query.unsealed = 1; }\nmodule.exports = main;";
        let unsealed = known(code);
        assert!(unsealed.verdict.get().is_none() && !unsealed.is_lean(), "not known before a run needs it");
        // Runs which need it at once all wait for the one answer.
        let learned = futures_util::future::join_all((0..8).map(|_| unsealed.learn(LEARN))).await;
        assert_eq!(learned, [true; 8]);
        assert!(unsealed.is_lean() && !unsealed.learning.load(Ordering::Relaxed));
        assert_eq!(
            unsealed.without_async(),
            Some("\"use strict\";\n      function main(g) { g.req.query.unsealed = 1; }\nmodule.exports = main;")
        );
        // A run of code without a seal : the program says it is lean, and it runs here.
        let other = "\"use strict\";\nasync function main(g) { g.req.query.asked = 2; }\nmodule.exports = main;";
        let group = [CodeToRun {
            code: am_sandbox::Code { code: other.to_owned(), ..am_sandbox::Code::default() },
            native: Bson::Boolean(false),
            ..CodeToRun::default()
        }];
        let mut req = doc! { "query": {} };
        let nothing = |_: &Document| -> Arc<dyn Calls> { panic!("the code asks nothing") };
        let res = Document::new();
        let ran = asked("unsealed", &group, &mut req, &res, true, Duration::from_secs(5), true, false, &nothing).await;
        if let Some(Err((why, _))) = &ran {
            panic!("given up : {why:?}");
        }
        assert!(matches!(ran, Some(Ok(_))), "the code ran here");
        // Sealed code is known by its seal : nothing is asked for it.
        let sealed = am_code::lean::seal(
            "\"use strict\";\nfunction main(g) { return 1; }\nmodule.exports = main;",
            &Verdict::Not("sealed so".to_owned()),
        );
        let sealed = known(&sealed);
        assert!(sealed.verdict.get().is_some() && !sealed.is_lean());
        // Once the program could not answer for a piece of code, it is not asked again for a while : the code runs
        // in its sandbox, at once.
        let failed =
            known("\"use strict\";\nasync function main(g) { g.req.query.failed = 1; }\nmodule.exports = main;");
        failed.failed_at.store(crate::instance::now_millis(), Ordering::Relaxed);
        let started = std::time::Instant::now();
        assert!(!failed.learn(LEARN).await);
        assert!(started.elapsed() < Duration::from_millis(500), "not waited for : {:?}", started.elapsed());
        failed.failed_at.store(crate::instance::now_millis() - ASK_AGAIN_AFTER - 1, Ordering::Relaxed);
        assert!(failed.learn(LEARN).await, "asked again after a while");
        assert!(failed.is_lean());
    }

    #[test]
    fn code_whose_runs_are_given_up_goes_back_to_its_sandbox() {
        let code = known("\"use strict\";\nasync function main(g) { return g.req.body.a.b; }\nmodule.exports = main;");
        assert!(code.is_lean());
        // Runs which are given up now and then change nothing.
        for _ in 0..100 {
            code.ran.fetch_add(1, Ordering::Relaxed);
        }
        for _ in 0..GIVEN_UP_OFTEN {
            code.gave_up(&GivenUp::Unsure("the engine threw".to_owned()));
        }
        assert!(code.is_lean());
        // Given up every second time, and often : it stays away for a while.
        for _ in 0..50 {
            code.gave_up(&GivenUp::Unsure("the engine threw".to_owned()));
        }
        assert!(!code.is_lean());
        code.away_until.store(crate::instance::now_millis() - 1, Ordering::Relaxed);
        assert!(code.is_lean(), "after a while it is tried again");
        // Code which does not end in its time, or does not load, never comes back.
        code.gave_up(&GivenUp::TooLong);
        assert!(!code.is_lean());
        let other = known("\"use strict\";\nasync function main(g) { return 1; }\nmodule.exports = main;");
        other.gave_up(&GivenUp::NotLean("no".to_owned()));
        assert!(!other.is_lean());
    }

    #[test]
    fn a_thread_which_waits_for_a_processor_makes_no_code_slow() {
        let slow = Duration::from_millis(2);
        // The thread is away (as one which waits for a processor is) : the clock says long, the thread did not run.
        let started = std::time::Instant::now();
        let ran_before = am_jslib::lean::thread_ran_micros();
        std::thread::sleep(Duration::from_millis(30));
        let took = pass_took(started, ran_before, slow);
        if ran_before.is_some() {
            assert!(took < slow, "the time the thread ran : {took:?}");
        } else {
            assert!(took >= Duration::from_millis(30), "the clock alone, where the system does not say : {took:?}");
        }
        // Nothing noted before the pass : the clock alone.
        let started = std::time::Instant::now();
        std::thread::sleep(Duration::from_millis(30));
        assert!(pass_took(started, None, slow) >= Duration::from_millis(30));
        // A thread which runs all that time is slow code all the same.
        let started = std::time::Instant::now();
        let ran_before = am_jslib::lean::thread_ran_micros();
        let mut spun = 0_u64;
        while started.elapsed() < Duration::from_millis(30) {
            spun = std::hint::black_box(spun.wrapping_add(1));
        }
        assert!(pass_took(started, ran_before, slow) > slow, "{spun} turns");
        // A quick pass is what the clock says, and nothing more is asked of the system.
        let started = std::time::Instant::now();
        assert!(pass_took(started, ran_before, slow) <= slow);
    }

    #[test]
    fn the_thread_is_watched_for_the_first_runs_and_for_code_which_was_slow() {
        let code =
            known("\"use strict\";\nasync function main(g) { return g.req.body.watched; }\nmodule.exports = main;");
        assert!(code.is_watched(), "its first runs");
        code.ran.store(100, Ordering::Relaxed);
        assert!(!code.is_watched(), "quick code which ran often is not");
        code.was_slow(Duration::from_millis(1));
        assert!(code.is_watched(), "a run of it was slow");
    }

    #[test]
    fn a_request_which_asks_for_a_sandbox_is_no_request_for_lean_code() {
        assert!(request_allows(&doc! { "accept": "*/*", "x-am-authorization": "token", "x-am-meta": "false" }));
        for header in [
            doc! { "x-am-meta": "true" },
            doc! { "x-am-meta": "TRUE" },
            doc! { "x-am-test-hook": "true" },
            doc! { "x-am-test-event": "true" },
            doc! { "x-am-code-hash": "{}" },
            doc! { "x-am-code-exec-id": "run" },
            doc! { "x-am-run-in-sandbox": "1" },
            doc! { "x-am-inter-comm": "x" },
        ] {
            assert!(!request_allows(&header), "{header}");
        }
        // A header which is there and says nothing asks for nothing.
        assert!(request_allows(&doc! { "x-am-run-in-sandbox": "" }));
    }

    #[test]
    fn the_head_of_a_request_names_its_parts_and_says_the_ones_which_are_no_object() {
        let request = Request {
            req: doc! {
                "body": {}, "params": { "id": "5" }, "auth": Bson::Undefined, "isApiRequestFromUser": true, "requestId": "01A",
                "at": bson::DateTime::from_millis(0), "list": [1, 2], "none": Bson::Null,
            },
            kept: Vec::new(),
            only_reads: None,
        };
        assert_eq!(
            request.head(),
            Head {
                form: r#"1100010["body","params","isApiRequestFromUser","requestId","at","list","none"]"#.to_owned(),
                plain: r#"{"isApiRequestFromUser":true,"requestId":"01A","at":"1970-01-01T00:00:00.000Z","none":null}"#
                    .to_owned(),
            }
        );
        assert_eq!(
            Request { req: doc! { "body": {} }, kept: Vec::new(), only_reads: None }.head(),
            Head { form: r#"1["body"]"#.to_owned(), plain: String::new() }
        );
        // What the runner makes of an answer nothing was left in, as it is read back.
        for (json, read) in [
            (am_jslib::lean::UNTOUCHED, doc! { "errors": [], "shared": {}, "headers": {}, "warnings": [], "logs": [] }),
            (
                am_jslib::lean::UNTOUCHED_EMPTY,
                doc! { "shared": {}, "headers": {}, "errors": [], "warnings": [], "logs": [] },
            ),
        ] {
            assert_eq!(am_value::json::parse(json), Ok(Bson::Document(read)));
        }
        // And the one with what a piece of code returned and nothing else : the same names in the same order.
        for (left, errors_first, output) in [
            (
                Left::Returned(Some(r#"{"rows":[1,"a"],"n":null}"#.to_owned())),
                true,
                Some(r#"{"rows":[1,"a"],"n":null}"#),
            ),
            (Left::ReturnedEmpty(Some("5".to_owned())), false, Some("5")),
            (Left::Returned(None), true, None),
            (Left::ReturnedEmpty(None), false, None),
        ] {
            let read = returned(output, errors_first).expect("read");
            let Ok(Bson::Document(written)) = am_value::json::parse(&left.json()) else { panic!("{}", left.json()) };
            assert_eq!(read, written);
            assert_eq!(read.keys().collect::<Vec<_>>(), written.keys().collect::<Vec<_>>(), "{}", left.json());
        }
        assert!(returned(Some("{"), true).is_err());
        assert_eq!(request.part("params").as_deref(), Some(r#"{"id":"5"}"#));
        assert_eq!(request.part("requestId").as_deref(), Some(r#""01A""#));
        assert_eq!(request.part("list").as_deref(), Some("[1,2]"));
        assert_eq!(request.part("auth"), None);
        assert_eq!(request.part("missing"), None);
    }

    #[test]
    fn a_kept_part_of_a_request_is_told_as_the_part_itself() {
        let caller = bson::bson!({ "_id": bson::oid::ObjectId::from_bytes([1; 12]), "groupsDB": [{ "name": "all" }] });
        let whole = Request {
            req: doc! { "body": {}, "apiUser": caller.clone(), "count": 3, "stopExecutionOnReturn": true },
            kept: Vec::new(),
            only_reads: None,
        };
        let kept = Request {
            req: doc! { "body": {}, "apiUser": Bson::Null, "count": Bson::Null, "stopExecutionOnReturn": true },
            kept: vec![Kept::new("apiUser", caller), Kept::new("count", Bson::Int32(3))],
            only_reads: None,
        };
        // An object is read when the code reads it, from the text which is kept ; what is none is said at once.
        assert_eq!(kept.head(), whole.head());
        assert_eq!(kept.head().form, r#"1100["body","apiUser","count","stopExecutionOnReturn"]"#);
        assert_eq!(kept.head().plain, r#"{"count":3,"stopExecutionOnReturn":true}"#);
        for name in ["body", "apiUser", "count", "stopExecutionOnReturn", "missing"] {
            assert_eq!(kept.part(name), whole.part(name), "{name}");
        }
        assert_eq!(
            kept.part("apiUser").as_deref(),
            Some(r#"{"_id":"010101010101010101010101","groupsDB":[{"name":"all"}]}"#)
        );
    }
}
