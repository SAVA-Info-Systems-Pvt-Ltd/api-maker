//! Answers kept for a while (`enableCaching` of the settings of an API).
//!
//! The answer of an API which only reads is kept in the Redis for cached answers under a key made of who asks
//! and what is asked, and is given again until it expires or something writes the table. The keys are laid out
//! as the Node.js backend lays them out, so that a write through either backend drops what the other one kept :
//! `AM:temp:user:<account>:instance-api:<instance>:<database>:<table>:<hash>`.
//!
//! An answer takes time to make, and something can write meanwhile : the rows it was made of are then the ones from
//! before the write. So every change is counted ([`counters`]). Who finds no answer is told how the counters are which its own
//! falls under ([`Answers::look_up`], [`Making`]), before it reads anything ; its answer is kept only when none of them counted
//! since ([`Answers::put`]), and it is an answer only as long as none does. What is given is never older than the last change
//! which was counted, whichever server read and whichever wrote.
//!
//! An answer can hold rows of other tables : the ones `deep` brings, the ones a search by a column of another table went
//! by, the ones the stages of an aggregation read, and the ones the code of the API asked for. Who writes one of these tables
//! does not know which answers they are in. So the answer knows : how each of their counters is, is noted before the table is
//! read ([`MadeOf`]), and is kept with the answer.
//!
//! Which counters a write counts for is said by who writes ([`crate::instance::after`]) : the ones of its table, of the views
//! which show it, and of the tables the database changes with it by itself.
//!
//! The same Redis keeps the keys the code of the accounts sets (`g.sys.redis…`). It is the Redis the root user names
//! on the page Deployment settings (`externalRedisSettingsJsonString` of the settings of the root user), else the one
//! of the settings of the server (`redisExternal`) : [`follow_root_settings`] reads which, when a server starts and
//! whenever the settings of the root user change.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use am_settings::Redis as RedisSettings;
use bson::{Bson, Document};
use redis::aio::ConnectionManager;
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::consts::header;
use crate::request::{AmData, ApiRequest, Common, Internals};

#[cfg(test)]
mod away_tests;
pub(crate) mod counters;
#[cfg(test)]
pub(crate) mod gate;
#[cfg(test)]
mod keep_tests;
mod question;
mod scripts;
mod told;
mod watches;

pub use counters::MadeOf;
use counters::{Asked, BEGIN, BEGUN, CHANGES, Count, Counters, DROP, KEEP, ToKeep, by_hash, counters_of};
pub(crate) use counters::{Counter, Place, Stale, one_name};
use question::Place as Stands;
use scripts::Script;

/// How long an answer is kept when the settings do not say, in seconds.
const EXPIRE_SECONDS: u64 = 7200;
/// The longest answer which is kept when the settings do not say, in characters.
const MAX_CHARS: usize = 1_000_000;
/// What the key of the facts about a kept answer ends with.
const META: &str = "_meta";
/// A call to Redis never takes longer : an answer is not held up by its cache.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long the changes are known at least after the last answer which looked at them was kept, in seconds : as long as an
/// answer is kept, when that is longer. An answer which takes longer to make can miss them : it is not kept then.
const CHANGES_SECONDS: u64 = 86_400;
/// After how many seconds a counter goes with the next change it would count ([`counters`]).
const FORGET_AFTER: u64 = 86_400;
/// The most counters of an instance. (They are begun for the names of requests.)
const MOST_COUNTERS: u32 = 20_000;
/// How long after a Redis did not answer it is asked again ([`Reached::look_out`]).
const LOOK_AGAIN_AFTER: Duration = Duration::from_millis(500);
/// How much of the name of a run of Redis is in a counter ([`Reached::run_of`]).
const RUN_CHARS: usize = 8;
/// How many counters and groups of changes which could not be told are remembered one by one. When there are more, every
/// answer goes.
const MOST_UNTOLD: usize = 10_000;
/// What the key of the mark ends with which a request leaves when it wants its answer made anew (`reset_cache`) : an
/// answer to the same question which began before is not kept in the place of the new one.
const RESET: &str = ":__reset";
/// How much longer than an answer that mark is there, in seconds : longer than an answer takes to make.
const RESET_SECONDS: u64 = 3600;
/// How many keys one call of `SCAN` looks at, when kept answers are dropped by a pattern. Every key Redis holds is
/// looked at, whatever the pattern : a million keys take 500 calls of 2,000 (each holds Redis about a millisecond),
/// where 2,000 calls of 500 took half as long again on a Redis one millisecond away.
const SCAN_COUNT: u32 = 2000;
/// How long after a try to connect which failed the next one is made : who asks meanwhile is told at once that
/// there is no connection, and nothing is kept.
const AGAIN_AFTER: Duration = Duration::from_secs(1);
/// How long after a change was told it is told once more : the other servers hear of it a moment later than this one, and can
/// have kept an answer meanwhile which is made as before.
pub(crate) const ONCE_MORE_AFTER: Duration = Duration::from_secs(5);
/// (A process which can not hear the others remembers nothing for longer than that : it knows the change when it is told of it once
/// more.)
const _: () = assert!(2 * am_meta::events::RETRY_AFTER.as_millis() < ONCE_MORE_AFTER.as_millis());

/// The headers which change what an answer looks like.
const HEADERS_OF_AN_ANSWER: [&str; 5] = [
    "content-type",
    header::CONTENT_TYPE_RESPONSE,
    header::RESPONSE_CASE,
    header::RESPONSE_OBJECT_TYPE,
    header::GET_ENCRYPTED_DATA,
];
/// The headers which say which person of an API user asks. The users of a project moved from Supabase share the API user
/// of their role : their own token tells them apart, or the key of the project when it is a token.
const HEADERS_OF_A_PERSON: [&str; 7] = [
    header::AUTHORIZATION_AM_USER,
    header::AUTHORIZATION_AWS,
    header::AUTHORIZATION_GOOGLE,
    header::AUTHORIZATION_AZURE,
    header::AUTHORIZATION_CUSTOM,
    header::AUTHORIZATION_SUPABASE,
    header::SUPABASE_API_KEY,
];

/// An answer which was kept.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kept {
    /// The body, as it was sent.
    pub body: String,
    /// The HTTP status it was sent with.
    pub status: Option<u16>,
    /// The kind of content it is (`application/json`, `text/xml`).
    pub content_type: Option<String>,
    /// The headers the code of the account gave it (`g.res.headers`), the ones which are for everybody ([`for_everybody`]).
    pub more: Vec<(String, String)>,
}

/// The headers code gave an answer (`g.res.headers`) which are kept with it : not a cookie, which is for the one who asked,
/// and not the kind of content, which is kept by itself.
pub(crate) fn for_everybody(headers: &[(String, String)]) -> Vec<(String, String)> {
    let is_not = |name: &str| ["set-cookie", "content-type"].iter().any(|other| name.eq_ignore_ascii_case(other));
    headers.iter().filter(|(name, _)| !is_not(name)).cloned().collect()
}

/// Whether an answer says how things were at one moment, and not what was asked : the server or what it asks was not there or
/// too slow, or the caller asked too often. It is answered, and not kept : the next one who asks can get another one.
fn is_of_the_moment(status: u16) -> bool {
    status >= 500 || matches!(status, 408 | 425 | 429)
}

/// What a look for an answer found ([`Answers::look_up`]).
#[derive(Debug)]
pub enum Looked {
    /// The answer which is kept.
    Kept(Kept),
    /// None is kept : the one which is made now is kept with this.
    Nothing(Box<Making>),
}

/// The key an answer is kept under, and the counters it falls under.
#[derive(Debug, Clone)]
pub struct Key {
    text: String,
    /// `None` for a key which is no answer's : nothing is kept under it.
    counters: Option<Arc<[Counter]>>,
}

impl Key {
    /// The key of an answer of a table, whose counters are the ones of the database it is in : a request can call that one by
    /// another name ([`crate::links::Links::database`]).
    pub(crate) fn of_table(text: String, counters: Arc<[Counter]>) -> Self {
        Self { text, counters: Some(counters) }
    }
}

impl From<String> for Key {
    fn from(text: String) -> Self {
        let counters = counters_of(&text).map(Arc::from);
        Self { text, counters }
    }
}

/// An answer which is being made : the key it goes under, and how the counters were which it falls under when nothing was
/// read for it yet. It is kept when nothing changed since ([`Answers::put`]).
#[derive(Debug, Clone)]
pub struct Making {
    key: String,
    /// `None` when Redis did not say : nobody knows what changes from now on, and the answer is not kept.
    seen: Option<Seen>,
    /// The other tables the answer is made of.
    made_of: Arc<MadeOf>,
    /// How many changes this process had told of when nothing was read for it yet ([`told::Told`]).
    told: u64,
}

/// How things were when an answer began.
#[derive(Debug, Clone, Default)]
struct Seen {
    /// The counters the answer falls under.
    counts: Vec<Count>,
    /// The mark of the last request which wanted the answer anew ([`RESET`]) : empty when there is none.
    reset: String,
}

/// What a call is told which reads rows of another table for the answer of a request (`internals` : the rest of it). It
/// notes that table with the answer when that one is to be kept, else with the one the request itself is made for. And what
/// the code of that table writes, code of these answers wrote ([`for_answers`]).
#[must_use]
pub fn rows_for(am: &Common, internals: Internals) -> Internals {
    Internals { made_of: noted_with(am).cloned(), for_answers: ids_of_answers(am), ..internals }
}

/// Where the tables are noted whose rows are read for the answer of a request ([`rows_for`]). `None` when no answer is to be
/// kept.
#[must_use]
pub fn noted_with(am: &Common) -> Option<&Arc<MadeOf>> {
    match am.making.as_deref().filter(|making| making.seen.is_some()) {
        Some(making) => Some(&making.made_of),
        None => am.internals.made_of.as_ref(),
    }
}

/// Where the tables are noted whose rows the code of a request reads ([`crate::code::Exchange::made_of`]). The answers of a
/// custom API go by the tables its settings name, and by nothing else : what its code reads is noted for the answer the
/// request itself is made for only.
#[must_use]
pub fn noted_by_code(am: &Common) -> Option<Arc<MadeOf>> {
    match am.api_category {
        crate::consts::ApiCategory::CustomApis => am.internals.made_of.clone(),
        _ => noted_with(am).cloned(),
    }
}

impl Making {
    /// What the answer goes by while it is made, for the changes its own code makes ([`Change::Written`]) : half of the
    /// hash of who asks and what is asked. The same question asked twice at once is one answer : what the code of one of
    /// them writes, the code of the other one writes too.
    #[must_use]
    pub fn id(&self) -> &str {
        let hash = self.key.rsplit(':').next().unwrap_or_default();
        hash.get(..32).unwrap_or(hash)
    }

    /// Code runs for the answer, as who runs it notes with [`for_answers`].
    #[cfg(test)]
    pub(crate) fn has_code(&self) {
        self.made_of.note_help();
    }

    /// An answer nothing is known of.
    #[cfg(test)]
    pub(crate) fn of(key: &str) -> Self {
        Self { key: key.to_owned(), seen: None, made_of: MadeOf::under(None), told: 0 }
    }
}

/// The answers a request is part of the making of, itself the first of them : the calls its code makes are made for them
/// ([`crate::request::Internals::for_answers`]). `None` when none of them is kept.
///
/// To be asked by whoever runs code for them, or changes something for them : each of them knows from then on that such a change
/// can be its own ([`Change::Written`]).
#[must_use]
pub fn for_answers(am: &Common) -> Option<Arc<str>> {
    if let Some(made_of) = noted_with(am) {
        made_of.note_help();
    }
    ids_of_answers(am)
}

/// The answers a request is part of the making of ([`for_answers`]).
fn ids_of_answers(am: &Common) -> Option<Arc<str>> {
    let above = am.internals.for_answers.as_ref();
    match (am.making.as_deref().map(Making::id), above) {
        (None, above) => above.cloned(),
        (Some(own), None) => Some(Arc::from(own)),
        (Some(own), Some(above)) => Some(Arc::from(format!("{own} {above}"))),
    }
}

/// What makes kept answers stale ([`Answers::drop_kept`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change<'a> {
    /// Rows were written, or what an answer is made with changed. An answer which is being made can be older than that : it
    /// is not kept. The ids ([`for_answers`]) are the ones of the answers whose own code made the change : they are kept as
    /// before, else an API which writes what its own answer depends on (it reads rates somewhere, writes them to a table
    /// and answers with them) would never have a kept answer.
    Written(Option<&'a str>),
    /// A custom API was called which others name (`CA:name`). An answer which is being made is kept as before : its own code
    /// may have made that call, over HTTP, where nothing tells whose call it is.
    Called,
}

/// The Redis of the cached answers.
#[derive(Default)]
pub struct Answers {
    /// The Redis of the settings of the server (`redisExternal`).
    of_settings: Option<RedisSettings>,
    /// Held by who reads which Redis the root user names, and whether somebody read that before : the Redis they name first is
    /// the one the others use already.
    following: tokio::sync::Mutex<bool>,
    /// The Redis in use.
    reached: Arc<Reached>,
    /// Which tables somebody asks for.
    watches: watches::Watches,
    /// Which other tables the last answers were made of.
    hints: watches::Hints,
}

/// The Redis in use.
#[derive(Default)]
struct Reached {
    current: parking_lot::RwLock<Arc<Current>>,
    /// What it was told of lately.
    told: told::Told,
    /// What it is told once more in a while.
    once_more: parking_lot::Mutex<Option<OnceMore>>,
}

/// Changes which are told once more ([`Answers::tell_twice`]).
struct OnceMore {
    stale: Stale,
    /// When the first and the last of them were told.
    first: Instant,
    last: Instant,
}

/// A Redis of the cached answers, its connection once it is made, and what it was not told of yet. The Redis which takes its
/// place starts afresh : the tries which failed on this one do not count for it.
#[derive(Default)]
struct Current {
    settings: Option<RedisSettings>,
    /// The connection, once it is made : it makes itself again whenever it breaks.
    connection: OnceLock<ConnectionManager>,
    /// Held by who tries to make the connection : one try at a time.
    making: tokio::sync::Mutex<()>,
    /// When the last try failed, while the connection is not made.
    failed: parking_lot::Mutex<Option<Instant>>,
    /// Which run of Redis answers ([`Reached::run_of`]) : not known until that was asked, and again once a connection broke.
    run: parking_lot::RwLock<Option<Arc<str>>>,
    /// Held by who asks that first.
    asking: tokio::sync::Mutex<()>,
    /// It does not answer, or was not told of everything yet : it is looked for in the background ([`Reached::look_out`]), and
    /// nobody waits for it.
    is_away: AtomicBool,
    /// What could not be told to it. This process gives no kept answer until it is.
    untold: parking_lot::Mutex<Stale>,
    /// There is something in `untold`.
    is_behind: AtomicBool,
    /// It takes scripts only with their texts ([`scripts::wants_texts`]).
    wants_texts: AtomicBool,
}

/// The way to a Redis of the cached answers.
struct Line {
    reached: Arc<Reached>,
    current: Arc<Current>,
    connection: ConnectionManager,
    /// The run of Redis what is kept of answers is asked of.
    run: Option<Arc<str>>,
}

impl Line {
    /// What Redis says to commands, within [`PATIENCE`]. Whoever finds the connection broken has Redis looked for : it can be
    /// another run from now on.
    async fn say<T: redis::FromRedisValue>(&mut self, commands: &redis::Pipeline) -> redis::RedisResult<T> {
        let said = patiently_all(&mut self.connection, commands).await;
        self.believed(said)
    }

    /// [`Self::say`] of one command.
    async fn say_one<T: redis::FromRedisValue>(&mut self, command: &redis::Cmd) -> redis::RedisResult<T> {
        let said = patiently(&mut self.connection, command).await;
        self.believed(said)
    }

    /// [`Self::say_one`] of a command which runs a script ([`Script::command`]).
    async fn runs<T: redis::FromRedisValue>(&mut self, script: &Script, command: &redis::Cmd) -> redis::RedisResult<T> {
        let said = self.current.runs(&mut self.connection, script, command).await;
        self.believed(said)
    }

    fn run(&self) -> &str {
        self.run.as_deref().unwrap_or_default()
    }

    /// What Redis said, unless the connection broke before that for somebody else : another run can have said it.
    fn believed<T>(&self, said: redis::RedisResult<T>) -> redis::RedisResult<T> {
        if said.as_ref().err().is_some_and(is_of_the_connection) {
            self.reached.doubt(&self.current);
        }
        if let Some(run) = &self.run
            && !self.current.run.read().as_ref().is_some_and(|now| Arc::ptr_eq(now, run))
        {
            return said.and(Err((redis::ErrorKind::Io, "The connection to Redis broke meanwhile").into()));
        }
        said
    }
}

impl std::fmt::Debug for Answers {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Answers").field("configured", &self.is_configured()).finish_non_exhaustive()
    }
}

impl Reached {
    /// The Redis in use.
    fn current(&self) -> Arc<Current> {
        Arc::clone(&self.current.read())
    }

    /// The connection, made on first use. Without a Redis nothing is kept, and nothing fails. `None` while it can not
    /// be reached.
    ///
    /// A try which failed is made again, a second later at the soonest. A process whose first try failed kept nothing
    /// until the root user named another Redis, without a word after the first warning : every answer was read from
    /// its database again, and the keys the code of the accounts sets (`g.sys.redis…`) were not set. The connection of
    /// the cache events was lost that way by the process which started in the place of one which held more than a
    /// million clients (see `events.rs`) : Redis was taking back the channels that one had listened on, and answered
    /// nobody for seconds. An installation made by `install.sh` keeps the cached answers on that same Redis.
    async fn connection(self: &Arc<Self>) -> Option<Line> {
        let current = self.current();
        let connection = Self::connection_of(&current).await?;
        Some(Line { reached: Arc::clone(self), current, connection, run: None })
    }

    /// [`Self::connection`] of one Redis.
    async fn connection_of(current: &Current) -> Option<ConnectionManager> {
        if let Some(connection) = current.connection.get() {
            return Some(connection.clone());
        }
        let node = current.settings.as_ref()?.nodes.first()?;
        // Until a try failed, who asks waits for the one which is being made, as at the start of the process. Once
        // one failed, who asks while the next one is made is told at once that there is no connection.
        let _making = match current.making.try_lock() {
            Ok(making) => making,
            Err(_) if current.failed.lock().is_none() => current.making.lock().await,
            Err(_) => return None,
        };
        if let Some(connection) = current.connection.get() {
            return Some(connection.clone());
        }
        let failed = *current.failed.lock();
        if failed.is_some_and(|at| at.elapsed() < AGAIN_AFTER) {
            return None;
        }
        let client = am_meta::events::client(&node.host, node.port, &node.pass).ok()?;
        let connection = match tokio::time::timeout(PATIENCE, ConnectionManager::new(client)).await {
            Ok(Ok(connection)) => connection,
            // Said once, not at every try.
            Ok(Err(error)) => {
                if failed.is_none() {
                    tracing::warn!(
                        %error,
                        "the Redis of the cached answers can not be reached : nothing is kept while it is tried again"
                    );
                }
                *current.failed.lock() = Some(Instant::now());
                return None;
            }
            Err(_) => {
                if failed.is_none() {
                    tracing::warn!(
                        "the Redis of the cached answers does not answer : nothing is kept while it is asked again"
                    );
                }
                *current.failed.lock() = Some(Instant::now());
                return None;
            }
        };
        if failed.is_some() {
            tracing::info!("the Redis of the cached answers is reached again : answers are kept again");
        }
        // Who makes it holds `making` : nobody made it meanwhile.
        let _ = current.connection.set(connection.clone());
        *current.failed.lock() = None;
        Some(connection)
    }

    /// The connection for what is kept of answers : once Redis is known to be the one the changes were counted in, and was
    /// told of every change it missed. `None` while it is not there : nobody waits for it then.
    async fn of_answers(self: &Arc<Self>) -> Option<Line> {
        let current = self.current();
        let is_missing = || current.is_away.load(Ordering::Acquire) || current.is_behind.load(Ordering::Acquire);
        if !current.is_named() || is_missing() {
            return None;
        }
        let Some(connection) = Self::connection_of(&current).await else {
            self.look_out(&current);
            return None;
        };
        let mut run = current.run.read().clone();
        if run.is_none() {
            // The first ones who ask wait for what one of them finds out.
            let _asking = current.asking.lock().await;
            if is_missing() {
                return None;
            }
            run = current.run.read().clone();
            if run.is_none() {
                run = Self::run_of(&current, &connection).await;
            }
            if run.is_none() {
                self.look_out(&current);
                return None;
            }
        }
        Some(Line { reached: Arc::clone(self), current, connection, run })
    }

    /// Somebody found that a Redis does not answer, or that the connection broke : it is looked for, and it can be another run.
    fn doubt(self: &Arc<Self>, current: &Arc<Current>) {
        *current.run.write() = None;
        self.look_out(current);
    }

    /// Looks for a Redis in the background, until it answers and was told of everything it missed. Nobody waits for it
    /// meanwhile : an answer is made anew, and a change is told later.
    fn look_out(self: &Arc<Self>, current: &Arc<Current>) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
        if current.is_away.swap(true, Ordering::AcqRel) {
            return;
        }
        let (reached, current) = (Arc::downgrade(self), Arc::clone(current));
        runtime.spawn(async move {
            let mut is_said = false;
            // (Until another one takes its place, or nobody needs it any more.)
            while reached.upgrade().is_some_and(|reached| Arc::ptr_eq(&reached.current(), &current)) {
                if Self::is_back(&current).await {
                    current.is_away.store(false, Ordering::Release);
                    if is_said {
                        tracing::info!("the Redis of the cached answers is there again : answers are kept again");
                    }
                    // Something may have come meanwhile, whose teller found this one at work.
                    let is_all_well = current.run.read().is_some() && !current.is_behind.load(Ordering::Acquire);
                    if is_all_well || current.is_away.swap(true, Ordering::AcqRel) {
                        return;
                    }
                    continue;
                }
                if !std::mem::replace(&mut is_said, true) {
                    tracing::warn!(
                        "the Redis of the cached answers does not answer : nothing is kept while it is tried again"
                    );
                }
                tokio::time::sleep(LOOK_AGAIN_AFTER).await;
            }
        });
    }

    /// Whether a Redis answers, and was told of everything.
    async fn is_back(current: &Current) -> bool {
        let Some(mut connection) = Self::connection_of(current).await else { return false };
        Self::run_of(current, &connection).await.is_some() && Self::tell_untold(current, &mut connection).await
    }

    /// Finds out which run of Redis answers. One which was started again, or a copy which took its place, can be as it was some
    /// time ago : what it counted since is lost, and an answer it holds can be older than that. So the counters say in which run
    /// they were begun, and the ones of another run are none ([`counters::Asked::said`]). `None` when Redis does not say.
    async fn run_of(current: &Current, connection: &ConnectionManager) -> Option<Arc<str>> {
        let mut ask = redis::cmd("INFO");
        ask.arg("server");
        let run: Arc<str> = match patiently::<String>(&mut connection.clone(), &ask).await {
            Ok(said) => {
                let run = said.lines().find_map(|line| line.strip_prefix("run_id:"));
                run.map(|run| run.trim().chars().take(RUN_CHARS).collect::<String>()).unwrap_or_default().into()
            }
            Err(error) if is_of_the_connection(&error) => return None,
            // It is not to be asked this : it is taken as it is.
            Err(_) => "".into(),
        };
        *current.run.write() = Some(Arc::clone(&run));
        Some(run)
    }

    /// Forgets every counter : no answer which is kept, or is being made, is one any more.
    async fn forget_counters(connection: &mut ConnectionManager) -> redis::RedisResult<()> {
        let mut cursor: u64 = 0;
        loop {
            let mut scan = redis::cmd("SCAN");
            scan.arg(cursor).arg("MATCH").arg(format!("AM:temp:user:*{CHANGES}")).arg("COUNT").arg(SCAN_COUNT);
            let (next, hashes): (u64, Vec<String>) = patiently(connection, &scan).await?;
            if !hashes.is_empty() {
                patiently::<()>(connection, redis::cmd("DEL").arg(&hashes)).await?;
            }
            if next == 0 {
                return Ok(());
            }
            cursor = next;
        }
    }

    /// Counts a change, and drops the kept answers it makes old ([`Answers::tell`]). Redis is told later when it is not
    /// there.
    async fn tell(self: &Arc<Self>, stale: &Stale, change: Change<'_>) -> u64 {
        let current = self.current();
        if !current.is_named() {
            return 0;
        }
        self.told.note(stale);
        // (Whatever is kept goes as what was not told goes : its counters are looked for in the background.)
        if !stale.is_everything()
            && let Some(mut line) = self.of_answers().await
        {
            match line.runs::<u64>(&DROP, &stale.command(change, FORGET_AFTER)).await {
                Ok(found) => return found,
                Err(error) => tracing::warn!(%error, "kept answers could not be dropped : it is tried again"),
            }
        }
        self.tell_later(&current, stale.clone());
        0
    }

    /// Tells a change once more in a while. The changes which come one after the other are told together, and not later than
    /// three times that while after the first of them.
    fn tell_once_more(self: &Arc<Self>, stale: Stale) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
        let now = Instant::now();
        {
            let mut once_more = self.once_more.lock();
            if let Some(waiting) = &mut *once_more {
                waiting.stale.extend(stale);
                waiting.last = now;
                return;
            }
            *once_more = Some(OnceMore { stale, first: now, last: now });
        }
        let reached = Arc::clone(self);
        runtime.spawn(async move {
            let mut due = now + ONCE_MORE_AFTER;
            while let Some(left) = due.checked_duration_since(Instant::now()) {
                tokio::time::sleep(left).await;
                let once_more = reached.once_more.lock();
                due = once_more
                    .as_ref()
                    .map_or(due, |waiting| (waiting.last + ONCE_MORE_AFTER).min(waiting.first + 3 * ONCE_MORE_AFTER));
            }
            let waiting = reached.once_more.lock().take();
            if let Some(waiting) = waiting {
                reached.tell(&waiting.stale, Change::Written(None)).await;
            }
        });
    }

    /// Remembers a change a Redis could not be told of, and tells it as soon as it answers.
    fn tell_later(self: &Arc<Self>, current: &Arc<Current>, stale: Stale) {
        {
            let mut untold = current.untold.lock();
            untold.extend(stale);
            current.is_behind.store(true, Ordering::Release);
        }
        self.look_out(current);
    }

    /// Tells a Redis of the changes it was not told of. Whether it knows them all.
    async fn tell_untold(current: &Current, connection: &mut ConnectionManager) -> bool {
        let untold = std::mem::take(&mut *current.untold.lock());
        let told = if untold.is_empty() {
            Ok(())
        } else if untold.is_everything() || untold.len() > MOST_UNTOLD {
            Self::forget_counters(connection).await
        } else {
            let command = untold.command(Change::Written(None), FORGET_AFTER);
            current.runs::<u64>(connection, &DROP, &command).await.map(drop)
        };
        let mut left = current.untold.lock();
        if let Err(error) = told {
            tracing::debug!(%error, "the Redis of the cached answers can not be told of changes yet");
            left.extend(untold);
            return false;
        }
        let is_behind = !left.is_empty();
        current.is_behind.store(is_behind, Ordering::Release);
        !is_behind
    }
}

impl Current {
    /// The settings name a Redis.
    fn is_named(&self) -> bool {
        self.settings.as_ref().is_some_and(|settings| !settings.nodes.is_empty())
    }

    /// What this Redis says to a command which runs a script ([`Script::command`]). One which does not know the script by its
    /// number is sent it whole : it was started again since the script ran there, or never ran it.
    async fn runs<T: redis::FromRedisValue>(
        &self,
        connection: &mut ConnectionManager,
        script: &Script,
        command: &redis::Cmd,
    ) -> redis::RedisResult<T> {
        if !self.wants_texts.load(Ordering::Relaxed) {
            match patiently(connection, command).await {
                Err(error) if scripts::is_unknown(&error) => {}
                Err(error) if scripts::wants_texts(&error) => self.wants_texts.store(true, Ordering::Relaxed),
                said => return said,
            }
        }
        patiently(connection, &script.in_full(command)).await
    }
}

/// Whether a command failed because of the connection : nobody knows whether Redis ran it.
fn is_of_the_connection(error: &redis::RedisError) -> bool {
    error.is_io_error() || error.is_timeout() || error.is_connection_dropped() || error.is_unrecoverable_error()
}

/// What the look for an answer found.
struct Look {
    found: Option<Found>,
    seen: Seen,
    /// How the counters are of the tables the answer is likely made of.
    known: crate::FastMap<Counter, String>,
}

impl Answers {
    /// The cache of an installation, with the Redis its settings name (`redisExternal`), until the settings of the
    /// root user are read ([`follow_root_settings`]).
    #[must_use]
    pub fn new(settings: Option<RedisSettings>) -> Self {
        let current = Current { settings: settings.clone(), ..Current::default() };
        let reached = Reached { current: parking_lot::RwLock::new(Arc::new(current)), ..Reached::default() };
        Self { of_settings: settings, reached: Arc::new(reached), ..Self::default() }
    }

    /// Every write tells Redis of its table from now on, whether somebody asked for its rows or not : an answer is kept
    /// from the first time on.
    #[cfg(test)]
    pub(crate) fn every_write_tells(&self) {
        self.watches.set_lease(Duration::ZERO);
    }

    /// Somebody asks for these tables since a minute : every process keeps what it makes of their rows from now on, the agents
    /// of the runners too.
    #[cfg(test)]
    pub(crate) async fn are_asked_for_since_a_minute(&self, place: &Place, database: &str, tables: &[&str]) {
        let mut line = self.reached.of_answers().await.expect("Redis");
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("a time").as_secs();
        let mut begin = redis::pipe();
        for (hash, field) in tables.iter().flat_map(|table| place.counters(database, table)) {
            let counter = format!("{}.{}.{} 0", now - 60, line.run(), uuid::Uuid::new_v4().simple());
            begin.cmd("HSET").arg(&*hash).arg(&*field).arg(counter);
            begin.arg(BEGUN).arg(uuid::Uuid::new_v4().to_string()).ignore();
        }
        line.say::<()>(&begin).await.expect("begun");
    }

    /// Redis answers this process no more, or does again. (The other tests notice nothing : they use the same one.)
    #[cfg(test)]
    pub(crate) fn redis_is_away(&self, is_away: bool) {
        self.reached.current().is_away.store(is_away, Ordering::Release);
    }

    /// How long this process goes by what it knows of who asks for which tables.
    #[cfg(test)]
    pub(crate) fn go_by_what_is_known_for(&self, lease: Duration) {
        self.watches.set_lease(lease);
    }

    /// The Redis in use : the one of the root user, else the one of the settings of the server.
    #[must_use]
    pub fn settings(&self) -> Option<RedisSettings> {
        self.reached.current().settings.clone()
    }

    /// Uses the Redis of the root user (`of_root`), or the one of the settings of the server when the root user names
    /// none. A Redis which changed is connected to anew on its next use, and the old connection goes once nothing
    /// uses it. Whether the Redis changed.
    ///
    /// Nothing it holds is an answer : when it was in use before, nobody told it of what was changed since.
    pub fn use_root(&self, of_root: Option<RedisSettings>) -> bool {
        self.uses(of_root, true)
    }

    /// [`Self::use_root`] as the process starts. The others use that Redis already : what it holds stays.
    pub(crate) fn begin_with_root(&self, of_root: Option<RedisSettings>) -> bool {
        self.uses(of_root, false)
    }

    fn uses(&self, of_root: Option<RedisSettings>, is_another: bool) -> bool {
        let wanted = of_root.filter(|settings| !settings.nodes.is_empty()).or_else(|| self.of_settings.clone());
        let runtime = tokio::runtime::Handle::try_current().ok();
        let mut current = self.reached.current.write();
        if current.settings == wanted {
            return false;
        }
        let next = Arc::new(Current { settings: wanted, ..Current::default() });
        let is_emptied = is_another && next.is_named() && runtime.is_some();
        if is_emptied {
            // (Before anybody is given an answer of it.)
            next.untold.lock().everything();
            next.is_behind.store(true, Ordering::Release);
        }
        let left = std::mem::replace(&mut *current, Arc::clone(&next));
        drop(current);
        let Some(runtime) = runtime else { return true };
        // The one which is left is told of no change from now on : an answer it holds is none, when it is used again.
        if let Some(connection) = left.connection.get() {
            let mut connection = connection.clone();
            runtime.spawn(async move {
                let _ = Reached::forget_counters(&mut connection).await;
            });
        }
        if is_emptied {
            self.reached.look_out(&next);
            // The other servers hear of the new one a moment later : what they told the old one meanwhile is not known there.
            let reached = Arc::downgrade(&self.reached);
            runtime.spawn(async move {
                tokio::time::sleep(ONCE_MORE_AFTER).await;
                let Some(line) = reached.upgrade() else { return };
                if Arc::ptr_eq(&line.current(), &next)
                    && let Some(mut line) = line.of_answers().await
                {
                    let _ = Reached::forget_counters(&mut line.connection).await;
                }
            });
        }
        true
    }

    /// Why answers can not be kept by this backend yet, when they can not.
    #[must_use]
    pub fn unavailable(&self) -> Option<&'static str> {
        match &self.reached.current.read().settings {
            None => Some("cache settings of the root user"),
            Some(settings) if settings.nodes.len() > 1 => Some("cached answers on a Redis cluster"),
            Some(settings) if settings.nodes.is_empty() => Some("cache settings of the root user"),
            Some(_) => None,
        }
    }

    /// The connection ([`Reached::connection`]).
    ///
    /// Who asks Redis something itself, and gets no answer, says so ([`Self::doubt`]).
    pub(crate) async fn connection(&self) -> Option<ConnectionManager> {
        self.reached.connection().await.map(|line| line.connection)
    }

    /// The Redis did not answer somebody else : it can be another run once it does.
    pub(crate) fn doubt(&self) {
        let current = self.reached.current();
        if current.connection.get().is_some() {
            self.reached.doubt(&current);
        }
    }

    /// Looks for the answer kept under a key. It is one only while the counters it falls under are as they were when it was
    /// kept : what another server kept there, or this one before it counted, is no answer.
    ///
    /// To be asked before anything is read for the answer : what changes from then on keeps an answer which is made now
    /// from being kept. `anew` : the caller wants it made anew, what is kept goes.
    pub async fn look_up(&self, key: impl Into<Key>, anew: bool) -> Looked {
        self.look_up_for(key, anew, false, None).await
    }

    /// [`Answers::look_up`] for a call which reads rows for another answer : what this one can not be older than is noted
    /// there (`above`), whether it is kept or made now. `wide` : it is a question whose answer may hold rows of other tables.
    pub async fn look_up_for(
        &self,
        key: impl Into<Key>,
        anew: bool,
        wide: bool,
        above: Option<&Arc<MadeOf>>,
    ) -> Looked {
        let key = key.into();
        // (One to the same question which is being made here is older than that.)
        if anew {
            self.reached.told.note_wanted(&key.text);
        }
        let told = self.reached.told.until_now();
        let Some(Look { found, seen, known }) = self.look(&key, anew, wide, above.is_some()).await else {
            if let Some(above) = above {
                above.note_unknown();
            }
            let making = Making { key: key.text, seen: None, made_of: MadeOf::under(above), told };
            return Looked::Nothing(Box::new(making));
        };
        if let Some(above) = above {
            above.note(&seen.counts);
            above.note(found.as_ref().map_or(&[], |found| &found.made_of));
        }
        match found {
            Some(found) => Looked::Kept(found.answer),
            None => {
                let making = Making { key: key.text, seen: Some(seen), made_of: MadeOf::knowing(above, known), told };
                Looked::Nothing(Box::new(making))
            }
        }
    }

    /// [`Self::note`] of the tables whose answers have keys which start so.
    #[cfg(test)]
    async fn note_tables(&self, tables: &[String], made_of: &MadeOf) {
        let counters: Option<Vec<Vec<Counter>>> =
            tables.iter().map(|table| counters_of(&format!("{table}:-"))).collect();
        match counters {
            Some(counters) => self.note(&counters.concat(), made_of).await,
            None => made_of.note_unknown(),
        }
    }

    /// Notes how often tables were changed until now whose rows are read next for an answer, by a call whose own answer is
    /// not kept : how the counters are which count these changes ([`Place::counters`]). One which not every process knows of
    /// yet says nothing : the answer is not kept.
    pub(crate) async fn note(&self, counters: &[Counter], made_of: &MadeOf) {
        if made_of.is_settled(counters) {
            return;
        }
        if let Some(counts) = made_of.known(counters) {
            return made_of.note(&counts);
        }
        let counts = async {
            let mut line = self.reached.of_answers().await?;
            let asked = Asked::of(counters);
            let mut read = redis::pipe();
            asked.read(&mut read);
            read.cmd("TIME");
            let mut said: Vec<redis::Value> = line.say(&read).await.ok()?;
            let now = seconds_of(said.pop()?)?;
            let counts = match asked.said(values_of(said)?, line.run()).all(counters) {
                Some(counts) => counts,
                None => self.begin(&mut line, counters).await?,
            };
            let is_known = |count: &Count| self.watches.is_old_enough(counters::begun_at(&count.was), now);
            counts.iter().all(is_known).then_some(counts)
        };
        match counts.await {
            Some(counts) => made_of.note(&counts),
            None => made_of.note_unknown(),
        }
    }

    /// The answer kept under a key, and how its counters are : with an answer they are said only when `is_noted`, else nobody
    /// asks. `None` when Redis does not say.
    async fn look(&self, key: &Key, anew: bool, wide: bool, is_noted: bool) -> Option<Look> {
        let own = key.counters.as_deref()?;
        let key = key.text.as_str();
        let mut line = self.reached.of_answers().await?;
        let hint = self.hints.of(key, wide);
        let others = hint.iter().flat_map(|others| others.iter());
        let asked = Asked::of(own.iter().chain(others.clone()));
        let mut read = redis::pipe();
        if anew {
            let mark = uuid::Uuid::new_v4().simple().to_string();
            let seconds = self.seconds() + RESET_SECONDS;
            read.cmd("SET").arg([key, RESET].concat()).arg(mark).arg("EX").arg(seconds).ignore();
            read.cmd("DEL").arg(key).ignore();
        }
        // The counters first : an answer which is made of a kept one is not newer than what was noted for it, whatever
        // changes between the two.
        asked.read(&mut read);
        let mut keys = redis::Cmd::with_capacity(4, 3 * key.len() + 32);
        keys.arg("MGET").arg(key).arg([key, META].concat()).arg([key, RESET].concat());
        read.add_command(keys);
        if hint.is_some() {
            read.cmd("TIME");
        }
        let mut said: Vec<redis::Value> = line.say(&read).await.ok()?;
        let now = if hint.is_some() { seconds_of(said.pop()?) } else { None };
        let kept: Vec<Option<String>> = redis::from_redis_value(said.pop()?).ok()?;
        let [body, facts, reset] = <[Option<String>; 3]>::try_from(kept).ok()?;
        let counters = asked.said(values_of(said)?, line.run());

        let is_one = |facts: &Facts<'_>| {
            // (One which began before somebody wanted it anew is none. Once the mark went, no such answer is left.)
            let known = facts.reset.as_ref().map(|mark| &*mark.0);
            let is_of_now = |(counter, was): (&Counter, &Text<'_>)| counters.get(counter) == Some(&was.0);
            (reset.is_none() || reset.as_deref() == known)
                && facts.own.len() == own.len()
                && own.iter().zip(&facts.own).all(is_of_now)
        };
        let mut found = found_of(body, facts, is_one);
        if let Some(kept) = &found
            && !Self::are_unchanged(&mut line, &kept.made_of, &counters).await?
        {
            found = None;
        }
        // (Most hold rows of no other table, and nobody asked for the counters of one.)
        if let Some(kept) = &found
            && (hint.is_some() || !kept.made_of.is_empty())
        {
            self.hints.note(key, &kept.made_of, hint.is_some());
        }
        if found.is_some() && !is_noted {
            return Some(Look { found, seen: Seen::default(), known: crate::FastMap::default() });
        }
        let counts = match counters.all(own) {
            Some(counts) => counts,
            None => self.begin(&mut line, own).await?,
        };
        let known = match now.filter(|_| found.is_none()) {
            Some(now) => {
                let is_known = |was: &&str| self.watches.is_old_enough(counters::begun_at(was), now);
                let known = |counter: &Counter| {
                    let was = counters.get(counter).filter(is_known)?;
                    Some((counter.clone(), was.to_owned()))
                };
                // (Its own ones too : they are the ones of the whole instance and of the database, for every table there.)
                own.iter().chain(others).filter_map(known).collect()
            }
            None => crate::FastMap::default(),
        };
        Some(Look { found, seen: Seen { counts, reset: reset.unwrap_or_default() }, known })
    }

    /// Whether no counter changed since it was noted : the ones which were not read with the answer (`counters`) are asked
    /// for. `None` when Redis does not say.
    async fn are_unchanged(line: &mut Line, counts: &[Count], counters: &Counters<'_>) -> Option<bool> {
        let is_as_it_was = |count: &Count, counters: &Counters<'_>| counters.get(&count.counter) == Some(&count.was);
        let (read, left): (Vec<&Count>, Vec<&Count>) = counts.iter().partition(|count| counters.holds(&count.counter));
        if !read.iter().all(|count| is_as_it_was(count, counters)) {
            return Some(false);
        }
        if left.is_empty() {
            return Some(true);
        }
        let asked = Asked::of(left.iter().map(|count| &count.counter));
        let mut read = redis::pipe();
        asked.read(&mut read);
        let said = line.say(&read).await.ok()?;
        let counters = asked.said(said, line.run());
        Some(left.iter().all(|count| is_as_it_was(count, &counters)))
    }

    /// How counters are, some of which nobody asked for in a while : these are counted from now on.
    async fn begin(&self, line: &mut Line, counters: &[Counter]) -> Option<Vec<Count>> {
        let asked = Asked::of(counters);
        let mut begin = BEGIN.command();
        begin.arg(asked.hashes.len());
        for (hash, _) in &asked.hashes {
            begin.arg(hash);
        }
        let own = format!("{}.{}", line.run(), uuid::Uuid::new_v4().simple());
        begin.arg(self.known_seconds()).arg(own).arg(MOST_COUNTERS);
        for (at, (_, fields)) in asked.hashes.iter().enumerate() {
            for field in fields {
                begin.arg(at + 1).arg(field);
            }
        }
        let said: Vec<Option<String>> = line.runs(&BEGIN, &begin).await.ok()?;
        asked.said(vec![said], line.run()).all(counters)
    }

    /// How long an answer is kept, in seconds.
    fn seconds(&self) -> u64 {
        let current = self.reached.current();
        let named = current.settings.as_ref().and_then(|settings| settings.redis_value_expire_in_seconds);
        named.filter(|seconds| *seconds > 0).unwrap_or(EXPIRE_SECONDS)
    }

    /// How long the changes are known ([`CHANGES_SECONDS`]) : never shorter than an answer which looks at them.
    fn known_seconds(&self) -> u64 {
        self.seconds().max(CHANGES_SECONDS)
    }

    /// Keeps an answer, unless it is too long, or a failure of the moment ([`is_of_the_moment`]), or something it can be older
    /// than changed since it was looked for ([`Making`]).
    ///
    /// It says itself how the counters were it goes by. So one which was overtaken by a change nobody here knows of is kept for
    /// nothing, and is no answer ([`Self::look_up`]).
    #[am_boxed::boxed]
    pub async fn put(&self, making: &Making, kept: &Kept) {
        let Making { key, seen, made_of, told } = making;
        if kept.status.is_some_and(is_of_the_moment) {
            return;
        }
        let (Some(seen), Some(group)) = (seen, group_of(key)) else { return };
        let Some(others) = made_of.besides(&seen.counts) else {
            tracing::debug!(key, "an answer is not kept : nobody knows whether what it is made of changed meanwhile");
            return;
        };
        // (What code read in a sandbox is said by its agent, and a sandbox is the account's own.)
        if !others.iter().all(|count| is_of_its_account(key, &count.counter.0)) {
            tracing::warn!(key, "an answer is not kept : it is said to be made of what is of another account");
            return;
        }
        self.hints.note(key, &others, false);
        // A change its own code made does not count : only Redis knows whose it was.
        let is_helped = made_of.is_helped();
        let goes_by = seen.counts.iter().chain(&others).map(|count| &count.counter);
        if !is_helped && self.reached.told.is_old(*told, key, goes_by) {
            tracing::debug!(key, "an answer is not kept : what it is made of changed meanwhile");
            return;
        }
        let current = self.reached.current();
        let most = current.settings.as_ref().and_then(|settings| settings.max_chars_res_to_cache);
        let most = most.filter(|most| *most > 0);
        let most = most.map_or(MAX_CHARS, |most| usize::try_from(most).unwrap_or(usize::MAX));
        if !fits(&kept.body, most) {
            return;
        }
        let Some(mut line) = self.reached.of_answers().await else { return };
        let Ok(facts) = serde_json::to_string(&Facts::of(kept, seen, &others)) else { return };
        let to_keep = ToKeep {
            key,
            body: &kept.body,
            facts: &facts,
            index: &index_of(group),
            own: &seen.counts,
            others: &others,
            seconds: self.seconds(),
            known: self.known_seconds(),
        };
        let is_kept = if is_helped || self.reached.told.is_of_any(*told) {
            line.runs::<bool>(&KEEP, &to_keep.command(making.id(), &seen.reset)).await
        } else {
            line.say::<()>(&to_keep.commands()).await.map(|()| true)
        };
        match is_kept {
            Ok(true) => {}
            Ok(false) => tracing::debug!(key, "an answer is not kept : what it is made of changed meanwhile"),
            Err(error) if error.is_timeout() => {}
            Err(error) => tracing::warn!(%error, "an answer could not be kept"),
        }
    }

    /// Whether nobody asks for any of the tables a change is of : there is nothing to tell Redis then. `false` too when this
    /// process does not know.
    pub(crate) fn nobody_asks(&self, stale: &Stale) -> bool {
        self.watches.nobody_asks(stale)
    }

    /// [`Self::nobody_asks`], when this process has to ask Redis for that because what it knows is too old : one question, as
    /// telling it would be, and the next writes have none.
    pub(crate) async fn nobody_asks_by_now(&self, stale: &Stale) -> bool {
        if self.nobody_asks(stale) {
            return true;
        }
        let old = self.watches.outdated(stale.hashes().into_iter());
        if old.is_empty() {
            return false;
        }
        self.read_names(old).await;
        self.nobody_asks(stale)
    }

    /// Whether this process has to read again who asks for the tables of a place ([`Self::read_names_of`]) : not most of the
    /// time.
    pub(crate) fn is_due(&self, place: &Place) -> bool {
        self.watches.is_due(place.hash())
    }

    /// Reads who asks for the tables of these places.
    pub(crate) async fn read_names_of(&self, places: &[Place]) {
        self.read_names(places.iter().map(|place| place.hash().to_string()).collect()).await;
    }

    /// The databases whose tables somebody asks for in these places, but the ones of `besides`. `None` when this process does not
    /// know, or knew too long ago to go by it.
    pub(crate) fn databases_asked_for<'a>(
        &self,
        places: impl Iterator<Item = &'a Place>,
        besides: &BTreeSet<String>,
    ) -> Option<BTreeSet<String>> {
        self.watches.databases(self.watches.too_old(), places, besides)
    }

    /// [`Self::databases_asked_for`], when Redis has to be asked for that : one question, and the next writes have none. `None`
    /// when it does not answer.
    pub(crate) async fn databases_asked_for_by_now(
        &self,
        places: &[&Place],
        besides: &BTreeSet<String>,
    ) -> Option<BTreeSet<String>> {
        let then = self.watches.too_old();
        self.read_names(self.watches.not_read_since(then, places.iter().map(|place| &**place.hash()))).await;
        self.watches.databases(then, places.iter().copied(), besides)
    }

    /// Reads which counters there are, of these hashes : all of them with one question, and with another one the ones in which
    /// one was begun since.
    async fn read_names(&self, hashes: Vec<String>) {
        let Some(mut line) = self.reached.of_answers().await else { return };
        let (known, mut changed): (Vec<_>, Vec<_>) =
            hashes.into_iter().partition(|hash| self.watches.begun(hash).is_some());
        if !known.is_empty() {
            let at = Instant::now();
            let mut ask = redis::pipe();
            for hash in &known {
                ask.cmd("HGET").arg(hash).arg(BEGUN);
            }
            let Ok(begun) = line.say::<Vec<Option<String>>>(&ask).await else { return };
            for (hash, begun) in known.into_iter().zip(begun) {
                if self.watches.begun(&hash) == Some(begun) {
                    self.watches.unchanged(&hash, at);
                } else {
                    changed.push(hash);
                }
            }
        }
        if changed.is_empty() {
            return;
        }
        let at = Instant::now();
        let mut read = redis::pipe();
        for hash in &changed {
            read.cmd("HGET").arg(hash).arg(BEGUN);
            read.cmd("HKEYS").arg(hash);
        }
        let Ok(said) = line.say::<Vec<redis::Value>>(&read).await else { return };
        let mut said = said.into_iter();
        for hash in changed {
            let (Some(begun), Some(names)) = (said.next(), said.next()) else { return };
            let (Ok(begun), Ok(names)) = (redis::from_redis_value(begun), redis::from_redis_value(names)) else {
                return;
            };
            self.watches.put(hash, names, begun, at);
        }
    }

    /// Whether the settings name a Redis for the answers (`!!DH.redisExternal`).
    #[must_use]
    pub fn is_configured(&self) -> bool {
        self.reached.current().is_named()
    }

    /// Every key which matches a pattern, in the order Redis lists them (`KEYS`), but the ones the cache keeps for itself
    /// (the indexes of the groups of answers, their changes), which are no keys of anybody. Nothing without a cache.
    pub async fn listed(&self, pattern: &str) -> Option<Vec<String>> {
        let mut line = self.reached.connection().await?;
        let mut list = redis::cmd("KEYS");
        list.arg(pattern);
        let keys: Vec<String> = line.say_one(&list).await.ok()?;
        let is_own = |key: &String| [INDEX, CHANGES, RESET].iter().any(|own| key.ends_with(own));
        Some(keys.into_iter().filter(|key| !is_own(key)).collect())
    }

    /// Sets the text of a key (`RedisUtils.setValue`), for the seconds given, as a text Redis reads. Nothing
    /// without a cache.
    ///
    /// # Errors
    ///
    /// What Redis said, when it refused the value, or that it did not answer.
    pub async fn set(&self, key: &str, value: &str, seconds: Option<&str>) -> Result<(), redis::RedisError> {
        let Some(mut line) = self.reached.connection().await else { return Ok(()) };
        let mut write = redis::cmd("SET");
        write.arg(key).arg(value);
        if let Some(seconds) = seconds {
            write.arg("EX").arg(seconds);
        }
        line.say_one(&write).await
    }

    /// The text of a key and the seconds it is kept for (`GET`, `TTL`) : no text when the key is not there or
    /// holds no text. Nothing without a cache.
    pub async fn text_and_ttl(&self, key: &str) -> Option<(Option<String>, Option<i64>)> {
        let mut line = self.reached.connection().await?;
        let mut read = redis::cmd("GET");
        read.arg(key);
        let text = line.say_one::<Option<String>>(&read).await.unwrap_or_default();
        let mut ttl = redis::cmd("TTL");
        ttl.arg(key);
        Some((text, line.say_one::<i64>(&ttl).await.ok()))
    }

    /// The values of keys, in their order : `None` for a key which is not there. Nothing without a cache.
    pub async fn values(&self, keys: &[String]) -> Option<Vec<Option<String>>> {
        if keys.is_empty() {
            return Some(Vec::new());
        }
        let mut line = self.reached.connection().await?;
        let mut read = redis::cmd("MGET");
        read.arg(keys);
        line.say_one(&read).await.ok()
    }

    /// Runs commands one after the other, and gives what the cache said to each : a text, a number, or `null`.
    /// Nothing without a cache, or when a command failed.
    pub async fn steps(&self, commands: Vec<redis::Cmd>) -> Option<Vec<Bson>> {
        let mut line = self.reached.connection().await?;
        let mut pipe = redis::pipe();
        for command in commands {
            pipe.add_command(command);
        }
        let said: Vec<redis::Value> = line.say(&pipe).await.ok()?;
        let as_value = |said: redis::Value| match said {
            redis::Value::Okay => Bson::String("OK".to_owned()),
            redis::Value::SimpleString(text) => Bson::String(text),
            redis::Value::BulkString(bytes) => Bson::String(String::from_utf8_lossy(&bytes).into_owned()),
            redis::Value::Int(number) => i32::try_from(number).map_or(Bson::Int64(number), Bson::Int32),
            _ => Bson::Null,
        };
        Some(said.into_iter().map(as_value).collect())
    }

    /// Forgets keys.
    pub async fn forget(&self, keys: &[String]) {
        if keys.is_empty() {
            return;
        }
        let Some(mut line) = self.reached.connection().await else { return };
        let mut forget = redis::cmd("DEL");
        forget.arg(keys);
        if let Err(error) = line.say_one::<i64>(&forget).await {
            tracing::warn!(%error, "keys of the cache could not be removed");
        }
    }

    /// Drops the answers whose keys match a pattern (`...:customers:*`) : [`Answers::drop_kept`] of one, for a change which
    /// no answer made.
    pub async fn remove(&self, pattern: &str) -> u64 {
        self.drop_kept(&[pattern], Change::Written(None)).await
    }

    /// Counts a change, and drops the kept answers it makes old, in one step. An answer which is being made from one of these
    /// is not kept either ([`Change`]). Gives the number of keys which were found (`removeKeysAsync`) : two for an answer, its
    /// text and what is known about it.
    ///
    /// A Redis which can not be reached is told once it can be ([`Reached::tell_later`]).
    pub(crate) async fn tell(&self, stale: &Stale, change: Change<'_>) -> u64 {
        if stale.is_empty() || !self.is_configured() {
            return 0;
        }
        self.reached.tell(stale, change).await
    }

    /// [`Self::tell`] of a change of something every server reads for itself, now and once more in a while
    /// ([`ONCE_MORE_AFTER`]).
    pub(crate) async fn tell_twice(&self, stale: Stale) {
        if stale.is_empty() || !self.is_configured() {
            return;
        }
        self.reached.tell(&stale, Change::Written(None)).await;
        self.reached.tell_once_more(stale);
    }

    /// [`Self::tell`] of the answers whose keys match one of the patterns.
    ///
    /// The ones of groups go in one step, all patterns together : an answer which is made from a kept one of another group (the
    /// one of a custom API, from the ones of a table) never finds the old one after its own group was dropped.
    ///
    /// A pattern of more than a group is looked for among every key Redis holds, [`SCAN_COUNT`] at a time. What counts the
    /// changes of the answers it names goes in that one step too, once all keys were gone through : an answer which was made
    /// meanwhile, from a kept one which was still there, goes with them. Every call to Redis has [`PATIENCE`] : a Redis which
    /// does not answer ends the search there, a Redis of many keys is gone through to its end.
    pub async fn drop_kept<S: AsRef<str>>(&self, patterns: &[S], change: Change<'_>) -> u64 {
        let mut stale = Stale::default();
        let mut found = 0;
        for pattern in patterns.iter().map(AsRef::as_ref) {
            if let Some(start) = start_of(pattern)
                && stale.group(start)
            {
                continue;
            }
            self.drop_wide(pattern, pattern, &mut stale, &mut found).await;
        }
        found + self.tell(&stale, change).await
    }

    /// Drops every key which starts so, whatever it is of.
    pub async fn remove_starting(&self, start: &str) {
        let mut stale = Stale::default();
        let pattern = format!("{start}*");
        if stale.group(start) {
            // (The keys which are no answers go too.)
            if let Err(error) = self.drop_everywhere(&pattern, &mut stale, &mut 0).await {
                tracing::warn!(%error, pattern, "keys of the cache could not be dropped");
            }
        } else {
            self.drop_wide(&pattern, &format!("{start}:*"), &mut stale, &mut 0).await;
        }
        self.tell(&stale, Change::Written(None)).await;
    }

    /// Drops what matches a pattern of more than a group : by the counters the answers of `of_answers` fall under, and by going
    /// through every key. When there are no such counters and not all keys could be gone through, nobody knows which answers
    /// are left : whatever is kept goes then.
    async fn drop_wide(&self, pattern: &str, of_answers: &str, stale: &mut Stale, found: &mut u64) {
        let is_counted = stale.wide(of_answers);
        let is_done = self.drop_everywhere(pattern, stale, found).await.unwrap_or_else(|error| {
            tracing::warn!(%error, pattern, "kept answers could not be dropped : it is tried again");
            false
        });
        if !is_done && !is_counted {
            stale.everything();
        }
    }

    /// Drops every key which matches a pattern, and adds how many there were to `found`. The hashes of counters which were met
    /// are added to `stale` : they go together, once all keys were gone through. Whether they were.
    async fn drop_everywhere(&self, pattern: &str, stale: &mut Stale, found: &mut u64) -> redis::RedisResult<bool> {
        // (While Redis is not there nobody waits for it : no answer of it is given until it was told of the change.)
        let Some(mut line) = self.reached.of_answers().await else { return Ok(false) };
        let mut cursor: u64 = 0;
        loop {
            let mut scan = redis::cmd("SCAN");
            scan.arg(cursor).arg("MATCH").arg(pattern).arg("COUNT").arg(SCAN_COUNT);
            let (next, keys): (u64, Vec<String>) = line.say_one(&scan).await?;
            let mut drops = redis::pipe();
            let mut names = Vec::with_capacity(keys.len());
            let mut marks = Vec::new();
            for key in keys {
                if key.ends_with(CHANGES) {
                    stale.hash(key);
                } else if key.ends_with(RESET) {
                    marks.push(key);
                } else {
                    names.push(key);
                }
            }
            // (A mark is no key of anybody : it is not counted.)
            if !marks.is_empty() {
                drops.cmd("DEL").arg(&marks).ignore();
            }
            if !names.is_empty() {
                drops.cmd("DEL").arg(&names);
            }
            if !drops.is_empty() {
                *found += line.say::<Vec<u64>>(&drops).await?.iter().sum::<u64>();
            }
            if next == 0 {
                return Ok(true);
            }
            cursor = next;
        }
    }
}

/// What the key of the index of a group of answers ends with ([`group_of`]).
const INDEX: &str = ":__kept";

/// The seconds of the clock of Redis (`TIME`).
fn seconds_of(said: redis::Value) -> Option<u64> {
    redis::from_redis_value::<Vec<String>>(said).ok()?.first()?.parse().ok()
}

/// What Redis said to commands which read fields of hashes.
fn values_of(said: Vec<redis::Value>) -> Option<Vec<Vec<Option<String>>>> {
    said.into_iter().map(|said| redis::from_redis_value(said).ok()).collect()
}

/// What is known of a kept answer, as it is kept beside it ([`META`]).
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Facts<'a> {
    #[serde(default)]
    status_code: Option<u16>,
    #[serde(default)]
    headers: Headers,
    /// Which counters of other tables it is made of : a hash and its fields each.
    #[serde(borrow, default, skip_serializing_if = "Vec::is_empty")]
    made_of: Vec<Vec<Text<'a>>>,
    /// The mark of the last request which wanted it anew when it began ([`RESET`]).
    #[serde(borrow, default, skip_serializing_if = "Option::is_none")]
    reset: Option<Text<'a>>,
    /// How the counters were which it falls under when it began. (This one and the next one are the last ones : [`KEEP`] writes
    /// them anew when its own code changed what they count.)
    #[serde(borrow, skip_serializing_if = "Vec::is_empty")]
    own: Vec<Text<'a>>,
    /// How the ones of the other tables were, in the order they are named.
    #[serde(borrow, default, skip_serializing_if = "Vec::is_empty")]
    counts: Vec<Text<'a>>,
}

/// A text which is not copied when it is read.
#[derive(Debug, Serialize, Deserialize)]
struct Text<'a>(#[serde(borrow)] Cow<'a, str>);

/// The headers of an answer, in their order.
#[derive(Debug, Default)]
struct Headers(Vec<(String, String)>);

impl Serialize for Headers {
    fn serialize<S: serde::Serializer>(&self, into: S) -> Result<S::Ok, S::Error> {
        into.collect_map(self.0.iter().map(|(name, value)| (name, value)))
    }
}

impl<'de> Deserialize<'de> for Headers {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        struct Pairs;
        impl<'de> serde::de::Visitor<'de> for Pairs {
            type Value = Headers;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("headers")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut pairs: A) -> Result<Headers, A::Error> {
                let mut headers = Vec::new();
                while let Some(header) = pairs.next_entry()? {
                    headers.push(header);
                }
                Ok(Headers(headers))
            }
        }
        from.deserialize_map(Pairs)
    }
}

impl<'a> Facts<'a> {
    /// What is known of an answer which began when things were so (`seen`), and is made of these besides its own table.
    fn of(kept: &Kept, seen: &'a Seen, others: &'a [Count]) -> Self {
        let text = |text: &'a str| Text(Cow::Borrowed(text));
        let was = |counts: &'a [Count]| counts.iter().map(|count| text(&count.was)).collect();
        let named = |counts: &'a [Count]| {
            let fields = counts.iter().map(|count| &*count.counter.1);
            std::iter::once(&*counts[0].counter.0).chain(fields).map(text).collect()
        };
        let of_content = (header::CONTENT_TYPE_RESPONSE.to_owned(), kept.content_type.clone().unwrap_or_default());
        Self {
            status_code: Some(kept.status.unwrap_or(200)),
            headers: Headers(std::iter::once(of_content).chain(kept.more.iter().cloned()).collect()),
            made_of: by_hash(others).map(named).collect(),
            reset: (!seen.reset.is_empty()).then(|| text(&seen.reset)),
            own: was(&seen.counts),
            counts: was(others),
        }
    }

    /// The counters of the other tables : none for most. `None` when it is not said how each of them was.
    fn others(&self) -> Option<Vec<Count>> {
        let mut counts = self.counts.iter();
        let mut others = Vec::with_capacity(self.counts.len());
        for named in &self.made_of {
            let (hash, fields) = named.split_first()?;
            let hash: Arc<str> = Arc::from(&*hash.0);
            for field in fields {
                let counter = (Arc::clone(&hash), Arc::from(&*field.0));
                others.push(Count { counter, was: counts.next()?.0.to_string() });
            }
        }
        counts.next().is_none().then_some(others)
    }
}

/// An answer which was found in the cache.
#[derive(Debug)]
struct Found {
    answer: Kept,
    /// How the counters of the other tables it is made of were when it was kept.
    made_of: Vec<Count>,
}

/// An answer, from its text and what is known of it, when it is one : `is_one` is told what is known. `None` without one of the two : a Redis whose memory is full gives up the one and holds the other, and nobody knows
/// what it is made of.
fn found_of(body: Option<String>, facts: Option<String>, is_one: impl FnOnce(&Facts<'_>) -> bool) -> Option<Found> {
    let body = body.filter(|body| !body.is_empty())?;
    let facts = facts?;
    let facts: Facts<'_> = serde_json::from_str(&facts).ok().filter(is_one)?;
    let made_of = facts.others()?;
    let status = facts.status_code.filter(|code| (100..600).contains(code));
    let mut more = facts.headers.0;
    let of_content = more.iter().position(|(name, _)| name == header::CONTENT_TYPE_RESPONSE);
    let content_type = of_content.map(|at| more.remove(at).1);
    Some(Found { answer: Kept { body, status, content_type, more }, made_of })
}

/// The group the answer of a key belongs to, which keeps an index of the keys of its answers : the table of an API of
/// a table (`AM:temp:user:<account>:instance-api:<instance>:<database>:<table>`), a custom API or a system API
/// (`AM:temp:user:<account>:custom-api:<id>`). `None` for any other key.
fn group_of(key: &str) -> Option<&str> {
    let parts = match key.split(':').nth(4)? {
        "instance-api" => 8,
        "custom-api" | "system-api" => 6,
        _ => return None,
    };
    if !key.starts_with("AM:temp:user:") {
        return None;
    }
    // The group, and at least the hash after it.
    let end = key.match_indices(':').nth(parts - 1)?.0;
    Some(&key[..end])
}

/// Whether a hash holds counters of the account whose answer a key is of.
fn is_of_its_account(key: &str, hash: &str) -> bool {
    let end = key.match_indices(':').nth(3).map_or(key.len(), |(at, _)| at + 1);
    hash.ends_with(CHANGES) && hash.starts_with(&key[..end])
}

/// The key of the index of a group.
fn index_of(group: &str) -> String {
    [group, INDEX].concat()
}

/// What the keys start with which a pattern names, when it names nothing but that (`<start>:*`).
fn start_of(pattern: &str) -> Option<&str> {
    pattern.strip_suffix(":*").filter(|start| !start.contains(['*', '?', '[', ']', '\\']))
}

/// Whether a start of keys names answers which are dropped by their group : a table or an API.
#[must_use]
pub fn is_of_a_group(start: &str) -> bool {
    start_of(&format!("{start}:*")).is_some_and(|start| Stale::default().group(start))
}

/// What Redis answers a command, within [`PATIENCE`].
async fn patiently<T: redis::FromRedisValue>(
    connection: &mut ConnectionManager,
    command: &redis::Cmd,
) -> redis::RedisResult<T> {
    match tokio::time::timeout(PATIENCE, command.query_async(connection)).await {
        Ok(answered) => answered,
        Err(_) => Err(redis::RedisError::from((redis::ErrorKind::Io, "Command timed out"))),
    }
}

/// What Redis answers a list of commands, within [`PATIENCE`].
async fn patiently_all<T: redis::FromRedisValue>(
    connection: &mut ConnectionManager,
    commands: &redis::Pipeline,
) -> redis::RedisResult<T> {
    match tokio::time::timeout(PATIENCE, commands.query_async(connection)).await {
        Ok(answered) => answered,
        Err(_) => Err(redis::RedisError::from((redis::ErrorKind::Io, "Command timed out"))),
    }
}

/// Whether an answer is short enough to be kept : `most` counts characters as JavaScript does (`length`, the units of
/// UTF-16). A text never has more of them than it has bytes : most answers are measured by their length alone.
fn fits(body: &str, most: usize) -> bool {
    body.len() <= most || body.encode_utf16().count() <= most
}

/// The Redis of the deployment settings of the root user (`externalRedisSettingsJsonString` : JSON5 of `{ nodes,
/// redisValueExpireInSeconds, maxCharsResToCache }`, encrypted with `passDBEncryptDecrypt`), `None` when they name
/// none. What can not be read is said in the log, and is none.
#[must_use]
pub fn of_root_settings(root: &Document, db_secret: &str) -> Option<RedisSettings> {
    let stored = root.get_str("externalRedisSettingsJsonString").ok().filter(|stored| !stored.is_empty())?;
    let plain = match am_crypto::fixed_iv::decrypt(stored, db_secret) {
        Ok(plain) => plain,
        Err(error) => {
            tracing::warn!(%error, "the Redis of the deployment settings can not be decrypted : the one of the settings of the server is used");
            return None;
        }
    };
    let parsed = am_value::json5::parse(&plain).map(|details| am_value::json::to_string(&details));
    match parsed
        .map_err(|error| error.to_string())
        .and_then(|json| serde_json::from_str::<RedisSettings>(&json).map_err(|error| error.to_string()))
    {
        Ok(settings) => Some(settings).filter(|settings| !settings.nodes.is_empty()),
        Err(error) => {
            tracing::warn!(%error, "the Redis of the deployment settings can not be read : the one of the settings of the server is used");
            None
        }
    }
}

/// Reads which Redis keeps the answers and the keys of the code : the one of the deployment settings of the root user,
/// else the one of the settings of the server (`initRedisExternalConnection`). Called when a server starts and when
/// the settings of the root user change. Inside a sandbox the hosts of the machine of the server are the ones the
/// agent reaches it at. A database which does not answer changes nothing.
pub async fn follow_root_settings(app: &crate::app::App) {
    // (One after the other : who reads them last has the new ones.)
    let mut was_read = app.answers.following.lock().await;
    let is_start = !std::mem::replace(&mut *was_read, true);
    let root = match app.find_one(crate::app::collection::ROOT_USER_SETTINGS, bson::doc! { "active": true }).await {
        Ok(root) => root,
        Err(error) => {
            tracing::warn!(
                ?error,
                "the settings of the root user could not be read : the Redis of the cached answers stays as it is"
            );
            return;
        }
    };
    let mut of_root = root.as_deref().and_then(|root| of_root_settings(root, &app.settings.am.pass_db_encrypt_decrypt));
    if let (Some(settings), Some(reach)) = (of_root.as_mut(), app.agent.as_ref().and_then(|agent| agent.reach())) {
        for node in &mut settings.nodes {
            node.host = reach.text(&node.host, node.port).await;
        }
    }
    let from_root = of_root.is_some();
    let changed = if is_start { app.answers.begin_with_root(of_root) } else { app.answers.use_root(of_root) };
    if changed {
        let node = app
            .answers
            .settings()
            .and_then(|settings| settings.nodes.first().map(|node| format!("{}:{}", node.host, node.port)));
        match node {
            Some(node) if from_root => {
                tracing::info!(node, "the Redis of the cached answers is the one of the deployment settings");
            }
            Some(node) => {
                tracing::info!(node, "the Redis of the cached answers is the one of the settings of the server");
            }
            None => tracing::info!("no Redis keeps the cached answers"),
        }
    }
}

/// The counters of the changes of the table of a request.
pub(crate) fn counters_of_table(app: &App, am: &AmData) -> Arc<[Counter]> {
    Arc::clone(&app.links.own_table(app, am).counters)
}

/// What the answer of a request for a table is kept under (`getRedisKey`), with what it goes by : what the keys of all answers
/// of its table start with (`getRedisKeyCollection`), and the hash of who asks and what is asked. `for_the_panel` : what is
/// answered is for the admin panel only.
pub(crate) fn key_of_table(app: &App, am: &AmData, request: &ApiRequest, for_the_panel: bool) -> Key {
    let table = app.links.own_table(app, am);
    let text = [&table.key, ":", &hash_of_asked(&am.common, request, Some((am, for_the_panel)))].concat();
    Key::of_table(text, Arc::clone(&table.counters))
}

/// Where the tables are which a request reads and writes, as [`crate::links::Links::place`] has to know it.
#[cfg(test)]
pub(crate) fn place_of(am: &AmData) -> Place {
    let user = am.common.user_id().map(|id| id.to_hex()).unwrap_or_default();
    let instance = am.instance.get_str("name").unwrap_or_default();
    Place::new(&user, instance)
}

/// The hash of who asks, what is asked, and what the answer is made with (`getRedisKey`) : everything API Maker makes it of,
/// but the rows. An API of a table is asked by its parameters and its query, any other API by its URL. (`table` : with whether it
/// is for the admin panel only, see [`key_of_table`].)
///
/// The order of the headers, of the parameters and of most of the properties of a body does not change it ([`question`]).
fn hash_of_asked(am: &Common, request: &ApiRequest, table: Option<(&AmData, bool)>) -> String {
    let (table, for_the_panel) = table.map_or((None, false), |(table, for_the_panel)| (Some(table), for_the_panel));
    let mut asked = String::with_capacity(512);
    let picked = |asked: &mut String, names: &[&str]| {
        for name in names {
            if let Some(value) = request.headers.get(*name) {
                question::text(asked, name);
                question::write(asked, value, Stands::Value);
            }
        }
        asked.push('.');
    };
    match am.api_user.as_ref().and_then(|user| user.document.get("_id")) {
        Some(id) => question::write(&mut asked, id, Stands::Value),
        None => asked.push('-'),
    }
    picked(&mut asked, &HEADERS_OF_AN_ANSWER);
    picked(&mut asked, &HEADERS_OF_A_PERSON);
    // An API which checks tokens of its own has them in the header the token of the admin panel comes in for any other one.
    if table.is_none() && crate::custom::reads_own_authorization(am) {
        picked(&mut asked, &[header::AUTHORIZATION]);
    }
    // The meta data of an answer come with it when they were asked for. A call API Maker makes itself reads the rows as the
    // database has them, and its hooks can be left out : its answer is not the one a caller gets.
    let internals = &am.internals;
    for (mark, is_set) in [
        ('m', am.is_having_meta_header),
        ('i', internals.is_internal_api_call),
        ('h', internals.skip_hook_execution),
        ('f', for_the_panel),
    ] {
        if is_set {
            asked.push(mark);
        }
    }
    asked.push('.');
    made_with(&mut asked, am, table);
    match table {
        Some(_) => {
            question::write(&mut asked, &request.query, Stands::Named);
            // The parameters of the path as the request is understood : the database by both its names, the table
            // with its schema, the method.
            question::write_named(&mut asked, &am.base_params);
        }
        None => question::text(&mut asked, &request.url),
    }
    // A count is asked with the body of a query of rows, by the same parameters : its key names it, else the one who counts is
    // answered with the rows kept for a query, and the one who queries with a number.
    let counts = table.is_some_and(|table| table.kind.kind == crate::consts::InstanceApiKind::Count);
    question::text(&mut asked, if counts { "count" } else { "" });
    question::write(&mut asked, &request.body, Stands::Named);
    // A call API Maker makes itself can name its row by more than the id ([`crate::request::Internals::beside`]).
    if let Some(beside) = &internals.beside {
        asked.push('b');
        question::write(&mut asked, &Bson::Document(Document::clone(beside)), Stands::Named);
    }
    // The code of a custom API which asked for its body as it came (`keepRawBody`) can read more there.
    if let Some(raw) = &internals.raw_body {
        asked.push_str(&am_crypto::hash::sha256_hex(raw));
    }
    am_crypto::hash::sha256_hex(asked.as_bytes())
}

/// Writes which definitions an answer is made with, as far as the request knows them : who changes one of them is answered anew
/// from the moment on a server knows it, whoever wrote it. (What a request does not know before it is answered, the code its
/// hooks share or the hooks of a table its rows refer to, is told when it changes : [`crate::sites::definitions`].)
fn made_with(asked: &mut String, am: &Common, table: Option<&AmData>) {
    if let Some(id) = table.and_then(|table| table.instance.get("_id")) {
        // (An instance which was removed and made again is another one, of the same name.)
        asked.push('t');
        question::write(asked, id, Stands::Value);
    }
    // A definition is named by its id and by when it was saved last. Most requests have none of these.
    let mut version = |mark: char, document: &Document| {
        asked.push(mark);
        for field in ["_id", "updatedAt"] {
            question::write(asked, document.get(field).unwrap_or(&Bson::Undefined), Stands::Value);
        }
    };
    if let Some(schema) = table.and_then(|table| table.schema.as_deref()) {
        version('s', schema);
    }
    let is_custom = am.api_category == crate::consts::ApiCategory::CustomApis;
    if is_custom {
        version('c', &am.api_settings);
    }
    for hooks in am.hooks.levels().into_iter().flatten() {
        version('k', hooks);
    }
    // Which columns of a table the groups of an API user let it read.
    for group in crate::instance::columns::groups_with_columns(am.api_user.as_ref()) {
        version('g', group);
    }
    // Whose the rows are, by the settings of the table : who changes them is answered anew.
    if let Some(owner) = &am.hooks.row_owner {
        asked.push('o');
        question::text(asked, &format!("{owner:?}"));
    }
    // Code can answer by anything it is told of who asks : the row of a user, the names of its groups. So can the settings of
    // a table, which name the field of the token its rows go by.
    if (is_custom || am.hooks.any() || am.hooks.row_owner.is_some()) && !am.auth.is_empty() {
        asked.push('a');
        question::write_named(asked, &am.auth);
    }
    asked.push('.');
}

/// The key the answers of a system API are kept under (`getRedisKeySystemApis`) : every answer of the API has a
/// key which starts with it.
#[must_use]
pub fn system_api_key(am: &Common, api_id: &str) -> String {
    let user = am.user_id().map(|id| id.to_hex()).unwrap_or_default();
    let parts = ["AM:temp:user", &user, "system-api", api_id];
    parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(":")
}

/// The key the answer of a request for a system API is kept under (`getRedisKey`).
#[must_use]
pub fn system_key(am: &Common, request: &ApiRequest, api_id: &str) -> String {
    [&system_api_key(am, api_id), ":", &hash_of_asked(am, request, None)].concat()
}

/// The key the answers of a custom API are kept under (`getRedisKeyCustomApis`) : every answer of the API has a
/// key which starts with it.
#[must_use]
pub fn custom_api_key(am: &Common) -> String {
    let user = am.user_id().map(|id| id.to_hex()).unwrap_or_default();
    let parts = ["AM:temp:user", &user, "custom-api", &am.api.id];
    parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(":")
}

/// The key the answer of a request for a custom API is kept under (`getRedisKey`).
#[must_use]
pub fn custom_key(am: &Common, request: &ApiRequest) -> String {
    [&custom_api_key(am), ":", &hash_of_asked(am, request, None)].concat()
}

/// Whether what was kept is dropped before the request is answered (`shouldResetCache`) : the caller asks for it
/// (`x-am-cache-control: reset_cache`), or the API changes data.
#[must_use]
pub fn resets(request: &ApiRequest, modifies_data: bool) -> bool {
    match request.header(header::CACHE_CONTROL) {
        Some("reset_cache") => true,
        Some("no_action" | "") | None => modifies_data,
        Some(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    fn request(headers: Document, query: Document) -> ApiRequest {
        ApiRequest { headers, query: Bson::Document(query), ..ApiRequest::default() }
    }

    #[test]
    fn an_answer_is_kept_when_it_has_few_enough_characters_of_javascript() {
        assert!(fits("", 0));
        assert!(fits("abc", 3));
        assert!(!fits("abcd", 3));
        // `é` is two bytes and one character, `😀` four bytes and two characters.
        assert!(fits("éé", 2));
        assert!(!fits("ééé", 2));
        assert!(fits("😀", 2));
        assert!(!fits("😀a", 2));
        assert!(fits(&"é".repeat(1000), 1000));
        assert!(!fits(&"😀".repeat(501), 1000));
    }

    const ACCOUNT: &str = "60ae24c8c37cd955cc144162";

    /// A call API Maker makes itself can name its row by more than the id : what is kept for one row of a team is no answer for the
    /// row of another member.
    #[test]
    fn a_row_which_is_named_by_more_than_its_id_has_an_answer_of_its_own() {
        let mut am = orders(bson::doc! { "name": "shop" });
        let mut key = |beside: Option<Document>| {
            am.common.internals.beside = beside.map(Arc::new);
            hash_of_asked(&am.common, &request(Document::new(), Document::new()), Some((&am, false)))
        };
        let (none, first, second) =
            (key(None), key(Some(bson::doc! { "user_id": 1 })), key(Some(bson::doc! { "user_id": 2 })));
        assert!(none != first && first != second && none != second);
        assert_eq!(first, key(Some(bson::doc! { "user_id": 1 })));
    }

    /// A request for the orders of the database `main` (`main_x1` on its server), of the account [`ACCOUNT`].
    fn orders(instance: Document) -> AmData {
        let user = bson::doc! { "_id": bson::oid::ObjectId::parse_str(ACCOUNT).expect("an id"), "apiPath": "acme" };
        let mut common = Common::of_account(std::sync::Arc::new(user));
        common.base_params = bson::doc! {
            "apiPath": "acme", "instanceName": "shop", "dbEnvironment": "main", "dbUser": "main_x1",
            "collection": "orders", "reqMethod": "POST",
        };
        AmData {
            common,
            kind: crate::consts::InstanceApi { kind: crate::consts::InstanceApiKind::Query, schema: false },
            schema: None,
            instance: std::sync::Arc::new(instance),
            engine: std::sync::Arc::new(crate::engine::mongo::MongoDb::default()),
            deep_errors: Vec::new(),
            to_caller: false,
            to_code: false,
            rendered: None,
            fills: crate::instance::fills::Fills::default(),
        }
    }

    fn asked(headers: Document, body: Bson) -> ApiRequest {
        ApiRequest { headers, body, url: "/api/custom-api/acme/report".to_owned(), ..ApiRequest::default() }
    }

    /// What the keys of the answers of the table of a request start with ([`crate::links::Links::own_table`] has it).
    fn table_key(am: &AmData) -> String {
        place_of(am).key(am.common.base_param("dbUser"), am.common.base_param("collection"))
    }

    /// The text of [`key_of_table`].
    fn key(am: &AmData, request: &ApiRequest) -> String {
        format!("{}:{}", table_key(am), hash_of_asked(&am.common, request, Some((am, false))))
    }

    #[test]
    fn the_answers_of_a_table_are_kept_under_its_names() {
        assert_eq!(
            table_key(&orders(bson::doc! { "name": "shop" })),
            format!("AM:temp:user:{ACCOUNT}:instance-api:shop:main_x1:orders")
        );
    }

    #[test]
    fn the_key_of_an_answer_is_the_same_for_the_same_question_however_it_is_written() {
        let am = orders(bson::doc! { "name": "shop" });
        let key_of = |headers: Document, body: Bson| key(&am, &asked(headers, body));
        let first = key_of(
            bson::doc! { "x-am-response-case": "camelCase", "accept": "*/*" },
            bson!({ "find": { "b": 1, "a": { "$in": [2, 1] } }, "limit": 5 }),
        );
        let prefix = format!("AM:temp:user:{ACCOUNT}:instance-api:shop:main_x1:orders:");
        assert!(first.starts_with(&prefix), "{first}");
        let hash = &first[prefix.len()..];
        assert!(hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()), "{hash}");

        // The order of the keys and of the lists does not count, nor does a header which does not change the answer.
        assert_eq!(
            key_of(
                bson::doc! { "x-am-response-case": "camelCase" },
                bson!({ "limit": 5, "find": { "a": { "$in": [1, 2] }, "b": 1 } }),
            ),
            first
        );
        // What is asked, and how the answer is written, do.
        let others = [
            key_of(
                bson::doc! { "x-am-response-case": "snakeCase" },
                bson!({ "find": { "b": 1, "a": { "$in": [1, 2] } }, "limit": 5 }),
            ),
            key_of(
                bson::doc! { "x-am-response-case": "camelCase" },
                bson!({ "find": { "b": 2, "a": { "$in": [1, 2] } }, "limit": 5 }),
            ),
            key_of(
                bson::doc! { "x-am-response-case": "camelCase", "x-am-content-type-response": "text/xml" },
                bson!({ "find": { "b": 1, "a": { "$in": [1, 2] } }, "limit": 5 }),
            ),
            key_of(
                bson::doc! { "x-am-response-case": "camelCase", "x-am-user-authorization": "token-of-a-person" },
                bson!({ "find": { "b": 1, "a": { "$in": [1, 2] } }, "limit": 5 }),
            ),
        ];
        for other in &others {
            assert_ne!(other, &first);
        }
        // Every person asks for its own answer, whatever its token comes in : of a table, and of code.
        let mut of_people = std::collections::BTreeSet::from([first.clone()]);
        for name in HEADERS_OF_A_PERSON {
            for token in ["of one", "of another"] {
                let mut headers = bson::doc! { "x-am-response-case": "camelCase" };
                headers.insert(name, token);
                let request = asked(headers, bson!({ "find": { "b": 1, "a": { "$in": [1, 2] } }, "limit": 5 }));
                assert!(of_people.insert(key(&am, &request)), "{name} : a table");
                assert!(of_people.insert(custom_key(&am.common, &request)), "{name} : a custom API");
            }
        }

        // Another API user asks for its own answer.
        let mut of_a_user = orders(bson::doc! { "name": "shop" });
        of_a_user.common.api_user = Some(crate::request::ApiUser {
            document: std::sync::Arc::new(bson::doc! { "_id": "u1" }),
            groups: std::sync::Arc::new([]),
        });
        let theirs = key(
            &of_a_user,
            &asked(
                bson::doc! { "x-am-response-case": "camelCase" },
                bson!({ "find": { "b": 1, "a": { "$in": [1, 2] } }, "limit": 5 }),
            ),
        );
        assert_ne!(theirs, first);
    }

    /// Whatever an answer is made of is in its key : two questions, or two forms of an answer, never have the same one.
    #[test]
    fn two_answers_never_have_one_key() {
        let query = |body: Bson| asked(Document::new(), body);
        let plain = || orders(bson::doc! { "name": "shop" });
        let text = "60ae24c8c37cd955cc144162";
        let id = bson::oid::ObjectId::parse_str(text).expect("an id");
        let mut keys = std::collections::BTreeMap::new();
        let mut add = |what: &str, key: String| {
            let other = keys.insert(key, what.to_owned());
            assert_eq!(other, None, "{what} has the key of another one");
        };
        // The order of what goes one after the other, and the types of values.
        for (what, body) in [
            ("nothing", bson!({})),
            ("sorted by a and b", bson!({ "sort": { "a": 1, "b": 1 } })),
            ("sorted by b and a", bson!({ "sort": { "b": 1, "a": 1 } })),
            ("a list", bson!({ "ids": ["a", "b"] })),
            ("the list the other way round", bson!({ "ids": ["b", "a"] })),
            ("a - b", bson!([{ "$project": { "x": { "$subtract": ["$a", "$b"] } } }])),
            ("b - a", bson!([{ "$project": { "x": { "$subtract": ["$b", "$a"] } } }])),
            ("an id", bson!({ "find": { "owner": id } })),
            ("its text", bson!({ "find": { "owner": text } })),
        ] {
            add(what, key(&plain(), &query(body.clone())));
            add(&format!("{what} : a custom API"), custom_key(&plain().common, &query(body)));
        }
        // How the call is made, and what its answer is to look like.
        type Change = fn(&mut Common);
        let changes: [(&str, Change); 4] = [
            ("with its meta data", |am| am.is_having_meta_header = true),
            ("made by API Maker", |am| am.internals.is_internal_api_call = true),
            ("without hooks", |am| am.internals.skip_hook_execution = true),
            ("made by API Maker, without hooks", |am| {
                am.internals.is_internal_api_call = true;
                am.internals.skip_hook_execution = true;
            }),
        ];
        for (what, change) in changes {
            let mut am = plain();
            change(&mut am.common);
            add(what, key(&am, &query(bson!({}))));
            add(&format!("{what} : a custom API"), custom_key(&am.common, &query(bson!({}))));
            add(&format!("{what} : a system API"), system_key(&am.common, &query(bson!({})), "GET_SECRET"));
        }
        let mut am = plain();
        am.common.internals.raw_body = Some(bytes::Bytes::from_static(b"<a/>"));
        add("with its body as it came", custom_key(&am.common, &query(bson!({}))));
        am.common.internals.raw_body = Some(bytes::Bytes::from_static(b"<b/>"));
        add("with another body as it came", custom_key(&am.common, &query(bson!({}))));
        let of_url = |url: &str| ApiRequest { url: url.to_owned(), ..query(bson!({})) };
        add("another URL", custom_key(&plain().common, &of_url("/api/custom-api/acme/report?a=1")));
        // Count and query are asked with the same body.
        let mut am = plain();
        am.kind.kind = crate::consts::InstanceApiKind::Count;
        add("a count", key(&am, &query(bson!({}))));
    }

    /// An answer is made with definitions. Once one of them was saved again, the same question has another key, on every server
    /// which knows it.
    #[test]
    fn an_answer_made_with_another_definition_has_another_key() {
        use std::sync::Arc;

        type Change = fn(&mut AmData, i64);
        fn saved(at: i64) -> Document {
            bson::doc! { "_id": "one", "updatedAt": at }
        }
        fn hooks(at: i64) -> Option<Arc<Document>> {
            let mut hooks = saved(at);
            hooks.insert("preHooks", vec![bson::doc! { "hookCode": "module.exports = () => {}" }]);
            Some(Arc::new(hooks))
        }
        fn of_a_group(group: Document) -> Option<crate::request::ApiUser> {
            let document = Arc::new(bson::doc! { "_id": "u1" });
            Some(crate::request::ApiUser { document, groups: Arc::new([Arc::new(group)]) })
        }
        let keys = |change: Change, is_custom: bool| {
            [1, 1, 2].map(|at| {
                let mut am = orders(bson::doc! { "_id": 1, "name": "shop" });
                change(&mut am, at);
                let request = asked(Document::new(), bson!({}));
                if is_custom {
                    am.common.api_category = crate::consts::ApiCategory::CustomApis;
                    custom_key(&am.common, &request)
                } else {
                    key(&am, &request)
                }
            })
        };
        let of_tables: [(&str, Change); 8] = [
            ("the instance", |am, at| am.instance = Arc::new(bson::doc! { "_id": at, "name": "shop" })),
            ("the schema", |am, at| am.schema = Some(Arc::new(saved(at)))),
            ("the hooks of the instance", |am, at| am.common.hooks.instance = hooks(at)),
            ("the hooks of the database", |am, at| am.common.hooks.database = hooks(at)),
            ("the hooks of the table", |am, at| am.common.hooks.collection = hooks(at)),
            ("the hooks of the API", |am, at| am.common.hooks.api = hooks(at)),
            ("a group which says something of columns", |am, at| {
                let mut group = saved(at);
                group.insert("fields", bson::doc! { "shop": {} });
                am.common.api_user = of_a_group(group);
            }),
            ("who asks, as the hooks are told", |am, at| {
                am.common.hooks.api = hooks(1);
                am.common.auth = bson::doc! { "authAMDB": { "city": at } };
            }),
        ];
        let of_custom_apis: [(&str, Change); 2] = [
            ("the custom API", |am, at| am.common.api_settings = Arc::new(saved(at))),
            ("who asks, as its code is told", |am, at| am.common.auth = bson::doc! { "authAMDB": { "city": at } }),
        ];
        for (of, is_custom) in [(&of_tables[..], false), (&of_custom_apis[..], true)] {
            for (what, change) in of {
                let [first, again, later] = keys(*change, is_custom);
                assert_eq!(first, again, "{what}");
                assert_ne!(first, later, "{what}");
            }
        }
        // What an answer does not go by : whoever asks is let in or not before a kept one is looked for.
        let nothing: [(&str, Change); 3] = [
            ("the settings of the API", |am, at| am.common.api_settings = Arc::new(saved(at))),
            ("a group which says nothing of columns", |am, at| am.common.api_user = of_a_group(saved(at))),
            ("who asks, without code", |am, at| am.common.auth = bson::doc! { "authAMDB": { "city": at } }),
        ];
        for (what, change) in nothing {
            let [first, _, later] = keys(change, false);
            assert_eq!(first, later, "{what}");
        }
    }

    #[test]
    fn a_failure_of_the_moment_is_not_kept() {
        for status in [408, 425, 429, 500, 502, 503, 504, 599] {
            assert!(is_of_the_moment(status), "{status}");
        }
        for status in [200, 201, 204, 304, 400, 401, 403, 404, 409, 422] {
            assert!(!is_of_the_moment(status), "{status}");
        }
    }

    #[tokio::test]
    async fn an_answer_is_kept_with_its_headers_but_no_cookie_and_no_failure_of_the_moment() {
        let Some((answers, account)) = on_redis() else { return };
        let key = |name: &str| format!("{account}:custom-api:report:{name}");
        let named = |name: &str, value: &str| (name.to_owned(), value.to_owned());
        let headers = [
            named("content-disposition", "attachment; filename=\"a.pdf\""),
            named("Set-Cookie", "of=one"),
            named("Content-Type", "application/pdf"),
            named("x-more", "é"),
        ];
        let given = Kept {
            body: "%PDF".to_owned(),
            status: Some(200),
            content_type: Some("application/pdf".to_owned()),
            more: for_everybody(&headers),
        };
        let making = begun(&answers, &key("file")).await;
        answers.put(&making, &given).await;
        let Looked::Kept(found) = answers.look_up(key("file"), false).await else { panic!("it is kept") };
        assert_eq!(found, given);
        assert_eq!(found.more, [headers[0].clone(), headers[3].clone()]);
        for (status, is_kept) in [(404, true), (400, true), (500, false), (503, false), (429, false)] {
            let key = key(&status.to_string());
            let making = begun(&answers, &key).await;
            answers.put(&making, &Kept { status: Some(status), ..answer("refused") }).await;
            assert_eq!(kept(&answers, &key).await.is_some(), is_kept, "{status}");
        }
        answers.remove(&format!("{account}:*")).await;
    }

    #[test]
    fn the_group_of_an_answer_is_its_table_or_its_api() {
        let table = format!("AM:temp:user:{ACCOUNT}:instance-api:shop:main_x1:orders");
        assert_eq!(group_of(&format!("{table}:5f2c")), Some(table.as_str()));
        // (A `:` of a name is written in another way : no name makes the group shorter.)
        assert_eq!(group_of(&format!("{table}%3A2024:5f2c")), Some(format!("{table}%3A2024").as_str()));
        let custom = format!("AM:temp:user:{ACCOUNT}:custom-api:report");
        assert_eq!(group_of(&format!("{custom}:5f2c")), Some(custom.as_str()));
        let system = format!("AM:temp:user:{ACCOUNT}:system-api:geo");
        assert_eq!(group_of(&format!("{system}:5f2c")), Some(system.as_str()));
        // No answer after the group, another kind of key.
        assert_eq!(group_of(&table), None);
        assert_eq!(group_of(&format!("AM:temp:user:{ACCOUNT}:console:5f2c")), None);
        assert_eq!(group_of("AM:temp:internal:custom-api:x:y"), None);
        assert_eq!(group_of(&format!("XX:temp:user:{ACCOUNT}:custom-api:x:y")), None);
    }

    #[test]
    fn a_pattern_names_a_group_or_more_than_one() {
        let table = format!("AM:temp:user:{ACCOUNT}:instance-api:shop:main_x1:orders");
        let custom = format!("AM:temp:user:{ACCOUNT}:custom-api:report");
        for of_a_group in [&table, &custom] {
            assert_eq!(start_of(&format!("{of_a_group}:*")), Some(of_a_group.as_str()));
            assert!(is_of_a_group(of_a_group), "{of_a_group}");
        }
        // More than a group : every key is looked at.
        for broader in [
            format!("AM:temp:user:{ACCOUNT}:instance-api:shop:main_x1"),
            format!("AM:temp:user:{ACCOUNT}:instance-api:shop"),
            format!("AM:temp:user:{ACCOUNT}:custom-api"),
            format!("AM:temp:user:{ACCOUNT}"),
            "AM:temp:user".to_owned(),
            "key-of-code".to_owned(),
            String::new(),
        ] {
            assert!(!is_of_a_group(&broader), "{broader}");
        }
        // Not the start of keys followed by `:*`, or a start which is a pattern itself.
        for other in [
            format!("{table}:5f2c"),
            format!("{table}5*"),
            format!("{table}:[ab]:*"),
            format!("{table}:?:*"),
            "AM:temp:user*".to_owned(),
        ] {
            assert_eq!(start_of(&other), None, "{other}");
        }
    }

    #[test]
    fn the_code_of_an_answer_writes_for_it_and_for_the_ones_above_it() {
        let mut am = Common::of_account(std::sync::Arc::new(bson::doc! { "apiPath": "acme" }));
        assert_eq!(for_answers(&am), None, "nothing is kept of it");
        am.internals.for_answers = Some(Arc::from("above"));
        assert_eq!(for_answers(&am).as_deref(), Some("above"), "called by the code of an answer which is kept");
        let hash = "0123456789abcdef0123456789abcdef-the-rest-of-the-hash";
        am.making = Some(Box::new(Making::of(&format!("AM:temp:user:{ACCOUNT}:custom-api:report:{hash}"))));
        assert_eq!(for_answers(&am).as_deref(), Some("0123456789abcdef0123456789abcdef above"));
        am.internals.for_answers = None;
        assert_eq!(for_answers(&am).as_deref(), Some("0123456789abcdef0123456789abcdef"));
    }

    #[test]
    fn who_runs_code_for_an_answer_notes_that_with_it_and_with_the_ones_above_it() {
        let mut am = Common::of_account(std::sync::Arc::new(bson::doc! { "apiPath": "acme" }));
        let above = MadeOf::under(None);
        let making = Making::of(&format!("AM:temp:user:{ACCOUNT}:instance-api:shop:main_x1:orders:h1"));
        let made_of = MadeOf::under(Some(&above));
        am.making = Some(Box::new(Making { seen: Some(Seen::default()), made_of: Arc::clone(&made_of), ..making }));
        assert_eq!(rows_for(&am, Internals::default()).for_answers.as_deref(), Some("h1"));
        assert!(!made_of.is_helped() && !above.is_helped(), "rows are read for it, no code runs");
        assert_eq!(for_answers(&am).as_deref(), Some("h1"));
        assert!(made_of.is_helped() && above.is_helped());
        // Nothing is kept of the request itself : its code works for the answer it is made for.
        let above = MadeOf::under(None);
        am.making = None;
        am.internals.made_of = Some(Arc::clone(&above));
        assert!(for_answers(&am).is_none() && above.is_helped());
    }

    /// The cache on the Redis of the tests (`AM_TEST_REDIS`), and how the keys of an account of its own start.
    fn on_redis() -> Option<(Answers, String)> {
        let redis = std::env::var("AM_TEST_REDIS").ok().filter(|redis| !redis.is_empty())?;
        let (host, port) = redis.rsplit_once(':').expect("host:port");
        let answers = Answers::new(Some(of_node(host, port.parse::<u16>().expect("a port"))));
        answers.every_write_tells();
        Some((answers, format!("AM:temp:user:{}", uuid::Uuid::new_v4().simple())))
    }

    fn answer(body: &str) -> Kept {
        Kept { body: body.to_owned(), status: Some(200), ..Kept::default() }
    }

    /// Begins an answer : none is kept.
    async fn begun(answers: &Answers, key: &str) -> Box<Making> {
        match answers.look_up(key.to_owned(), false).await {
            Looked::Nothing(making) => making,
            Looked::Kept(kept) => panic!("{key} : {kept:?} is kept"),
        }
    }

    /// The text which is kept under a key.
    async fn kept(answers: &Answers, key: &str) -> Option<String> {
        match answers.look_up(key.to_owned(), false).await {
            Looked::Kept(kept) => Some(kept.body),
            Looked::Nothing(_) => None,
        }
    }

    /// Makes an answer and keeps it, nothing changes meanwhile.
    async fn keep(answers: &Answers, key: &str, body: &str) {
        let making = begun(answers, key).await;
        answers.put(&making, &answer(body)).await;
        assert_eq!(kept(answers, key).await.as_deref(), Some(body), "{key}");
    }

    #[tokio::test]
    async fn answers_are_named_by_the_index_of_their_group_and_dropped_through_it() {
        let Some((answers, account)) = on_redis() else { return };
        let table = format!("{account}:instance-api:shop:main:orders");
        let (one, two) = (format!("{table}:h1"), format!("{table}:h2"));
        let visit = format!("{account}:instance-api:shop:main:visits:h1");
        for key in [&one, &two, &visit] {
            keep(&answers, key, key).await;
        }
        // What a server kept there which does not count is no answer.
        let mut connection = answers.connection().await.expect("a connection");
        let foreign = format!("{table}:h4");
        let _: () = redis::cmd("SET").arg(&foreign).arg("stale").query_async(&mut connection).await.expect("set");
        assert_eq!(kept(&answers, &foreign).await, None);
        let (facts, uncounted) = (format!("{foreign}{META}"), r#"{"statusCode":200,"headers":{}}"#);
        let _: () = redis::cmd("SET").arg(&facts).arg(uncounted).query_async(&mut connection).await.expect("set");
        assert_eq!(kept(&answers, &foreign).await, None);
        // The index is no key of anybody, nor what is known of the changes.
        let mut listed = answers.listed(&format!("{account}:*")).await.expect("listed");
        listed.sort();
        let mut own: Vec<String> = [&one, &two, &visit, &foreign].iter().map(|key| format!("{key}{META}")).collect();
        own.extend([one.clone(), two.clone(), visit.clone(), foreign.clone()]);
        own.sort();
        assert_eq!(listed, own);

        // The answers of a table, then the ones of the other one : the answer and its facts each.
        let mut of_visits = Stale::default();
        of_visits.answers_of(&place(&account), "main", "visits");
        assert_eq!(answers.tell(&of_visits, Change::Written(None)).await, 2);
        assert_eq!(kept(&answers, &visit).await, None);
        assert_eq!(kept(&answers, &one).await, Some(one.clone()));
        assert_eq!(answers.remove(&format!("{table}:*")).await, 4);
        assert_eq!(kept(&answers, &one).await, None);
        assert_eq!(kept(&answers, &two).await, None);
        let exists = |key: String| {
            let mut connection = connection.clone();
            async move { redis::cmd("EXISTS").arg(key).query_async::<i64>(&mut connection).await.expect("exists") }
        };
        let changes = counters::hash_of(&format!("{account}:instance-api:shop")).to_string();
        assert_eq!(exists(format!("{one}{META}")).await, 0);
        assert_eq!(exists(index_of(&table)).await, 0);
        // What the index did not name stays, until it expires.
        assert_eq!(exists(foreign.clone()).await, 1);

        // Kept again after the drop ; a pattern of more than a group looks at every key, the index too. What is known of
        // the changes goes with them, and is not counted.
        keep(&answers, &one, "again").await;
        assert_eq!(exists(changes.clone()).await, 1);
        assert_eq!(answers.remove(&format!("{account}:*")).await, 5);
        assert_eq!(kept(&answers, &one).await, None);
        assert_eq!(exists(index_of(&table)).await, 0);
        assert_eq!(exists(foreign).await, 0);
        answers.remove(&format!("{account}:*")).await;
        assert_eq!(exists(changes).await, 0);
    }

    /// The instance of the tests.
    fn place(account: &str) -> Place {
        Place::new(account.trim_start_matches("AM:temp:user:"), "shop")
    }

    /// An answer is made of what was there when it began. What changes until it is made drops the kept ones, and this one
    /// is not kept either : whatever names it, and nothing else.
    #[tokio::test]
    async fn an_answer_which_a_change_overtook_is_not_kept() {
        let Some((answers, account)) = on_redis() else { return };
        let instance = format!("{account}:instance-api:shop");
        let table = format!("{instance}:main:orders");
        // The answers of two tables, and of a custom API.
        let report = format!("{account}:custom-api:report");
        let keys = [format!("{table}:h1"), format!("{instance}:main:visits:h1"), format!("{report}:h1")];
        #[rustfmt::skip]
        let changes: [(Vec<String>, [bool; 3]); 11] = [
            (vec![], [true, true, true]),
            (vec![format!("{table}:*")], [false, true, true]),
            (vec![format!("{report}:*")], [true, true, false]),
            (vec![format!("{table}:*"), format!("{report}:*")], [false, true, false]),
            // More than a group.
            (vec![format!("{instance}:*")], [false, false, true]),
            (vec![format!("{account}:custom-api:*")], [true, true, false]),
            (vec![format!("{account}:*")], [false, false, false]),
            // Another table, whose name starts the same ; another database.
            (vec![format!("{table}_old:*")], [true, true, true]),
            (vec![format!("{instance}:other:*")], [true, true, true]),
            // A table whose name ends so, of any database.
            (vec![format!("{instance}:*:*ders:*")], [false, true, true]),
            (vec![format!("{instance}:*:*visits:*")], [true, false, true]),
        ];
        for (dropped, wanted) in changes {
            let mut made = Vec::new();
            for key in &keys {
                made.push(begun(&answers, key).await);
            }
            answers.drop_kept(&dropped, Change::Written(None)).await;
            let mut found = Vec::new();
            for making in &made {
                answers.put(making, &answer("old")).await;
                found.push(kept(&answers, &making.key).await.is_some());
            }
            assert_eq!(found, wanted, "{dropped:?}");
            // The next answer begins after the change : it is kept.
            for key in &keys {
                if kept(&answers, key).await.is_none() {
                    keep(&answers, key, "new").await;
                }
            }
            answers.remove(&format!("{account}:*")).await;
        }
        // Tables which are named one by one, in small letters or not.
        let of = |change: &dyn Fn(&mut Stale)| {
            let mut stale = Stale::default();
            change(&mut stale);
            stale
        };
        let shop = place(&account);
        #[rustfmt::skip]
        let changes: [(Stale, [bool; 3]); 9] = [
            (of(&|stale| stale.table(&shop, "main", "orders")), [false, true, true]),
            (of(&|stale| stale.table(&shop, "Main", "Orders")), [false, true, true]),
            (of(&|stale| stale.table(&shop, "main", "order")), [true, true, true]),
            (of(&|stale| stale.answers_of(&shop, "main", "orders")), [false, true, true]),
            (of(&|stale| stale.tables_starting(&shop, "main", "ord")), [false, true, true]),
            (of(&|stale| stale.tables_starting(&shop, "main", "vis")), [true, false, true]),
            (of(&|stale| stale.database(&shop, "MAIN")), [false, false, true]),
            (of(&|stale| stale.database(&shop, "other")), [true, true, true]),
            (of(&|stale| stale.instance(&shop)), [false, false, true]),
        ];
        for (at, (stale, wanted)) in changes.iter().enumerate() {
            for is_kept in [false, true] {
                let mut made = Vec::new();
                for key in &keys {
                    let making = begun(&answers, key).await;
                    if is_kept {
                        answers.put(&making, &answer("old")).await;
                        assert!(kept(&answers, key).await.is_some());
                    }
                    made.push(making);
                }
                answers.tell(stale, Change::Written(None)).await;
                let mut found = Vec::new();
                for making in &made {
                    if !is_kept {
                        answers.put(making, &answer("old")).await;
                    }
                    found.push(kept(&answers, &making.key).await.is_some());
                }
                assert_eq!(&found, wanted, "{at}, kept before : {is_kept}, {stale:?}");
                answers.remove(&format!("{account}:*")).await;
            }
        }
        // What is known of the changes went while an answer was made (Redis was emptied) : nobody knows what changed.
        let making = begun(&answers, &keys[0]).await;
        answers.forget(&[counters::hash_of(&instance).to_string()]).await;
        answers.put(&making, &answer("old")).await;
        assert_eq!(kept(&answers, &keys[0]).await, None);
        // And it is there again, counted from its start : it is not what the answer saw.
        answers.put(&making, &answer("old")).await;
        assert_eq!(kept(&answers, &keys[0]).await, None);
        answers.remove(&format!("{account}:*")).await;
    }

    /// An answer of a statement nobody can read is made of any table, of a database or of the server. One can say what tables are
    /// made of, and holds no row.
    #[tokio::test]
    async fn an_answer_of_which_nobody_can_say_what_it_was_made_of_goes_with_whatever_can_be_in_it() {
        let Some((answers, account)) = on_redis() else { return };
        let of_account = account.trim_start_matches("AM:temp:user:").to_owned();
        let place = Place::new(&of_account, "shop");
        let made_of = [place.any_table("Main"), place.any_table(""), place.made("main"), place.made("")];
        let of = |change: &dyn Fn(&mut Stale)| {
            let mut stale = Stale::default();
            change(&mut stale);
            stale
        };
        let elsewhere = Place::new(&of_account, "crm");
        #[rustfmt::skip]
        let changes: [(Stale, [bool; 4]); 8] = [
            (of(&|stale| stale.any_table(&place, "main")), [false, false, true, true]),
            (of(&|stale| stale.any_table(&place, "other")), [true, false, true, true]),
            (of(&|stale| stale.made(&place, "MAIN")), [true, true, false, false]),
            (of(&|stale| stale.made(&place, "other")), [true, true, true, false]),
            (of(&|stale| stale.database(&place, "main")), [false, true, false, true]),
            (of(&|stale| stale.instance(&place)), [false, false, false, false]),
            (of(&|stale| stale.instance(&elsewhere)), [true, true, true, true]),
            // (Who writes a table says besides that one was written : `any_table`.)
            (of(&|stale| stale.table(&place, "main", "orders")), [true, true, true, true]),
        ];
        for (stale, wanted) in &changes {
            let mut keys = Vec::new();
            for (at, counters) in made_of.iter().enumerate() {
                let making = begun(&answers, &format!("{account}:system-api:query:h{at}")).await;
                answers.note(counters, &making.made_of).await;
                answers.put(&making, &answer("old")).await;
                assert!(kept(&answers, &making.key).await.is_some(), "{at}");
                keys.push(making.key.clone());
            }
            answers.tell(stale, Change::Written(None)).await;
            let mut found = Vec::new();
            for key in &keys {
                found.push(kept(&answers, key).await.is_some());
            }
            assert_eq!(&found, wanted, "{stale:?}");
            answers.remove(&format!("{account}:*")).await;
        }
    }

    /// A name can hold what tells the parts of a key apart : the answers of its table go with a write of it all the same.
    #[tokio::test]
    async fn an_answer_goes_with_its_table_whatever_it_is_called() {
        let Some((answers, account)) = on_redis() else { return };
        let account = account.trim_start_matches("AM:temp:user:").to_owned();
        for instance in ["shop", "sh:op"] {
            for (database, table) in
                [("main", "orders"), ("main", "ord:ers"), ("ma:in", "orders"), ("m:a:in", "o:r:ders")]
            {
                let place = Place::new(&account, instance);
                let key = format!("{}:h1", place.key(database, table));
                let of: [&dyn Fn(&mut Stale); 4] = [
                    &|stale| stale.table(&place, database, table),
                    &|stale| stale.answers_of(&place, database, table),
                    &|stale| stale.database(&place, database),
                    &|stale| stale.instance(&place),
                ];
                for (at, change) in of.iter().enumerate() {
                    // The answer of the table, and one which holds rows of it.
                    let named = format!("{at} : {instance} {database} {table}");
                    let own = || Key::of_table(key.clone(), place.counters(database, table).into());
                    let Looked::Nothing(making) = answers.look_up(own(), false).await else { panic!("{named}") };
                    answers.put(&making, &answer("old")).await;
                    assert!(matches!(answers.look_up(own(), false).await, Looked::Kept(_)), "{named}");
                    let above = begun(&answers, &format!("AM:temp:user:{account}:custom-api:report:h1")).await;
                    answers.note(&place.counters(database, table), &above.made_of).await;
                    answers.put(&above, &answer("old")).await;
                    assert!(kept(&answers, &above.key).await.is_some());
                    let mut stale = Stale::default();
                    change(&mut stale);
                    answers.tell(&stale, Change::Written(None)).await;
                    assert!(matches!(answers.look_up(own(), false).await, Looked::Nothing(_)), "{named}");
                    assert_eq!(kept(&answers, &above.key).await, None, "{named}");
                }
            }
        }
        answers.remove(&format!("AM:temp:user:{account}:*")).await;
    }

    /// The code of an API can write what its own answer depends on : the answer is kept, as long as nobody else wrote.
    #[tokio::test]
    async fn an_answer_is_kept_when_only_its_own_code_wrote_meanwhile() {
        use Change::{Called, Written};
        let Some((answers, account)) = on_redis() else { return };
        let report = format!("{account}:custom-api:report");
        let (key, other) = (format!("{report}:mine"), format!("{report}:other"));
        let (own, foreign, nobody) = (Written(Some("mine")), Written(Some("other")), Written(None));
        // Its code called an API whose answers are kept too, and that one wrote.
        let (through, among) = (Written(Some("inner mine")), Written(Some("mine outer")));
        #[rustfmt::skip]
        let changes: [(&[Change<'_>], bool); 16] = [
            (&[own], true),
            (&[own, own, own], true),
            (&[through, own, among], true),
            (&[foreign], false),
            (&[nobody], false),
            (&[own, foreign], false),
            (&[foreign, own], false),
            (&[own, nobody, own], false),
            (&[nobody, own], false),
            (&[through, foreign, through], false),
            // An id which starts or ends the same is another one.
            (&[Written(Some("mine2"))], false),
            (&[Written(Some("amine"))], false),
            // The call of a custom API says nothing of whose code made it.
            (&[Called], true),
            (&[own, Called, own], true),
            (&[Called, nobody], false),
            (&[nobody, Called], false),
        ];
        for (made, wanted) in changes {
            let making = begun(&answers, &key).await;
            making.has_code();
            for change in made {
                answers.drop_kept(&[format!("{report}:*")], *change).await;
            }
            answers.put(&making, &answer("mine")).await;
            assert_eq!(kept(&answers, &key).await.is_some(), wanted, "{made:?}");
            answers.remove(&format!("{report}:*")).await;
        }

        // The same question asked again meanwhile : its code writes the same, for both. Another question does not.
        let (first, of_other) = (begun(&answers, &key).await, begun(&answers, &other).await);
        first.has_code();
        answers.drop_kept(&[format!("{report}:*")], own).await;
        let second = begun(&answers, &key).await;
        second.has_code();
        answers.drop_kept(&[format!("{report}:*")], own).await;
        answers.put(&of_other, &answer("other")).await;
        assert_eq!(kept(&answers, &other).await, None);
        answers.put(&second, &answer("second")).await;
        assert_eq!(kept(&answers, &key).await.as_deref(), Some("second"));
        answers.put(&first, &answer("first")).await;
        assert_eq!(kept(&answers, &key).await.as_deref(), Some("first"));
        // What was kept goes with every change, whoever made it.
        for change in [own, Called, nobody] {
            assert_eq!(answers.drop_kept(&[format!("{report}:*")], change).await, 2, "{change:?}");
            keep(&answers, &key, "again").await;
        }
        answers.remove(&format!("{account}:*")).await;
    }

    /// Who wants an answer anew (`reset_cache`) gets it, and it is the one which is kept : not one to the same question
    /// which began before.
    #[tokio::test]
    async fn who_wants_an_answer_anew_leaves_the_newest_one() {
        let Some((answers, account)) = on_redis() else { return };
        let table = format!("{account}:instance-api:shop:main:orders");
        let (key, other) = (format!("{table}:h1"), format!("{table}:h2"));
        let anew = async || match answers.look_up(key.clone(), true).await {
            Looked::Nothing(making) => making,
            Looked::Kept(kept) => panic!("{kept:?} is kept"),
        };
        keep(&answers, &key, "first").await;
        keep(&answers, &other, "of another question").await;
        let making = anew().await;
        assert_eq!(kept(&answers, &key).await, None, "what was kept goes");
        assert_eq!(kept(&answers, &other).await.as_deref(), Some("of another question"));

        // One which began before, made after the new one and before it.
        let before = anew().await;
        let after = anew().await;
        answers.put(&before, &answer("old")).await;
        assert_eq!(kept(&answers, &key).await, None);
        answers.put(&after, &answer("new")).await;
        for old in [&making, &before] {
            answers.put(old, &answer("old")).await;
            assert_eq!(kept(&answers, &key).await.as_deref(), Some("new"));
        }
        // Another question is asked as before.
        let of_other = begun(&answers, &format!("{table}:h3")).await;
        drop(anew().await);
        answers.put(&of_other, &answer("h3")).await;
        assert_eq!(kept(&answers, &format!("{table}:h3")).await.as_deref(), Some("h3"));
        // The mark of who asked is no key of anybody, and is not counted : two answers, their facts, the index, and the
        // facts of the one which went.
        let listed = answers.listed(&format!("{account}:*")).await.expect("listed");
        assert_eq!(listed.iter().filter(|key| key.ends_with(RESET) || key.ends_with(CHANGES)).count(), 0, "{listed:?}");
        let gone = answers.remove(&format!("{account}:*")).await;
        assert_eq!(usize::try_from(gone).expect("a count"), listed.len() + 1, "{listed:?}");
    }

    /// The answers of a shop, one of a row of each table : an order shows its customer, who shows the country. The cities
    /// are asked for the order too, and nothing is kept of them.
    struct Rows {
        answers: Answers,
        /// How the keys of the account start, and the ones of the tables of its database.
        account: String,
        tables: String,
    }

    impl Rows {
        fn open() -> Option<Self> {
            let (answers, account) = on_redis()?;
            Some(Self { answers, tables: format!("{account}:instance-api:shop:main"), account })
        }

        fn key(&self, table: &str) -> String {
            format!("{}:{table}:h1", self.tables)
        }

        /// What a call for the rows of another table does for the answer `above` : the answer which is kept, else one
        /// which is made of the tables `of`, and kept.
        async fn asked_for(&self, table: &str, above: &Arc<MadeOf>, of: &[&str]) {
            if let Looked::Nothing(making) = self.answers.look_up_for(self.key(table), false, true, Some(above)).await {
                for other in of {
                    Box::pin(self.asked_for(other, &making.made_of, &[])).await;
                }
                self.answers.put(&making, &answer(table)).await;
            }
        }

        /// Begins the answer of the orders : the other tables are read, the answer is not kept yet.
        async fn order(&self) -> Box<Making> {
            let making = begun(&self.answers, &self.key("orders")).await;
            self.asked_for("customers", &making.made_of, &["countries"]).await;
            self.answers.note_tables(&[format!("{}:cities", self.tables)], &making.made_of).await;
            making
        }

        async fn is_kept(&self, table: &str) -> bool {
            kept(&self.answers, &self.key(table)).await.is_some()
        }

        async fn changed(&self, pattern: &str, change: Change<'_>) {
            self.answers.drop_kept(&[pattern], change).await;
        }

        /// Everything goes, what is known of the changes too.
        async fn forget(&self) {
            self.answers.remove(&format!("{}:*", self.account)).await;
        }

        /// The hash of the counters of the tables.
        fn counters(&self) -> String {
            counters::hash_of(&format!("{}:instance-api:shop", self.account)).to_string()
        }

        /// Forgets the counter of a table.
        async fn forget_counter(&self, table: &str) {
            let mut connection = self.answers.connection().await.expect("a connection");
            let field = counters::field_of("main", table);
            let gone: i64 =
                redis::cmd("HDEL").arg(self.counters()).arg(field).query_async(&mut connection).await.expect("gone");
            assert_eq!(gone, 1, "{table}");
        }
    }

    /// An answer holds rows of other tables, one of them by another answer. It is one until any of them changes, whether
    /// something is kept of that table or not, and whoever tells of the change. Before it is kept, and afterwards.
    #[tokio::test]
    async fn an_answer_is_one_while_none_of_the_tables_it_is_made_of_changed() {
        let Some(rows) = Rows::open() else { return };
        let (tables, account) = (rows.tables.clone(), rows.account.clone());
        // Then : whether the answers of the orders, of the customers and of the countries are still ones.
        #[rustfmt::skip]
        let changes: [(Vec<String>, [bool; 3]); 12] = [
            (vec![], [true, true, true]),
            (vec![format!("{tables}:orders:*")], [false, true, true]),
            (vec![format!("{tables}:customers:*")], [false, false, true]),
            (vec![format!("{tables}:cities:*")], [false, true, true]),
            (vec![format!("{tables}:countries:*")], [false, false, false]),
            (vec![format!("{tables}:notes:*"), format!("{tables}:countries:*")], [false, false, false]),
            // More than a table.
            (vec![format!("{tables}:*")], [false, false, false]),
            (vec![format!("{account}:*")], [false, false, false]),
            // A table it holds no row of, one whose name starts the same, another database, the custom APIs.
            (vec![format!("{tables}:notes:*")], [true, true, true]),
            (vec![format!("{tables}:customers_old:*"), format!("{tables}:cit:*")], [true, true, true]),
            (vec![format!("{account}:instance-api:shop:other:*")], [true, true, true]),
            (vec![format!("{account}:custom-api:report:*")], [true, true, true]),
        ];
        for (changed, wanted) in &changes {
            for customers_are_kept in [false, true] {
                for change_comes_first in [false, true] {
                    rows.forget().await;
                    if customers_are_kept {
                        // By another question, which had the same customers.
                        rows.asked_for("customers", &MadeOf::under(None), &["countries"]).await;
                    }
                    let making = rows.order().await;
                    if change_comes_first {
                        rows.answers.drop_kept(changed, Change::Written(None)).await;
                    }
                    rows.answers.put(&making, &answer("order")).await;
                    if !change_comes_first {
                        assert!(rows.is_kept("orders").await, "{changed:?}");
                        assert!(rows.is_kept("orders").await, "{changed:?} : a second time");
                        rows.answers.drop_kept(changed, Change::Written(None)).await;
                    }
                    let mut found = Vec::new();
                    for table in ["orders", "customers", "countries"] {
                        found.push(rows.is_kept(table).await);
                    }
                    assert_eq!(found, wanted, "{changed:?}, {customers_are_kept}, {change_comes_first}");
                }
            }
        }
        // What is made anew after a change is kept again.
        rows.changed(&format!("{tables}:cities:*"), Change::Written(None)).await;
        for _ in 0..2 {
            rows.changed(&format!("{tables}:countries:*"), Change::Written(None)).await;
            assert!(!rows.is_kept("orders").await);
            let making = rows.order().await;
            rows.answers.put(&making, &answer("order")).await;
            assert!(rows.is_kept("orders").await);
        }
        rows.forget().await;
    }

    /// The code of an answer can write a table the answer holds rows of : it is kept, as long as nobody else wrote, and
    /// goes with whoever writes next.
    #[tokio::test]
    async fn an_answer_whose_own_code_wrote_another_table_of_it_is_kept() {
        use Change::{Called, Written};
        let Some(rows) = Rows::open() else { return };
        let (customers, cities) = (format!("{}:customers:*", rows.tables), format!("{}:cities:*", rows.tables));
        let (own, foreign, nobody) = (Written(Some("h1")), Written(Some("h2")), Written(None));
        #[rustfmt::skip]
        let changes: [(&[(&str, Change<'_>)], bool); 8] = [
            (&[(&customers, own)], true),
            (&[(&customers, own), (&cities, own), (&customers, own)], true),
            (&[(&customers, Written(Some("inner h1"))), (&cities, Called)], true),
            (&[(&customers, foreign)], false),
            (&[(&cities, nobody)], false),
            (&[(&customers, own), (&customers, foreign)], false),
            (&[(&customers, own), (&cities, foreign)], false),
            (&[(&cities, nobody), (&cities, own)], false),
        ];
        for (made, wanted) in changes {
            rows.forget().await;
            let making = rows.order().await;
            making.has_code();
            for (pattern, change) in made {
                rows.changed(pattern, *change).await;
            }
            rows.answers.put(&making, &answer("order")).await;
            assert_eq!(rows.is_kept("orders").await, wanted, "{made:?}");
            if wanted {
                rows.changed(&customers, own).await;
                assert!(!rows.is_kept("orders").await, "{made:?} : then its code wrote for another answer");
            }
        }
        rows.forget().await;
    }

    /// Redis gives up keys when its memory is full, whichever they are : an answer is one only while everything is there which
    /// says that it still is.
    #[tokio::test]
    async fn an_answer_is_none_once_redis_gave_up_a_key_of_it() {
        let Some(rows) = Rows::open() else { return };
        let orders = rows.key("orders");
        let index = index_of(group_of(&orders).expect("the group of a table"));
        // (The index says which answers there are to be dropped : without it one is as right as before.)
        let keys =
            [(orders.clone(), false), (format!("{orders}{META}"), false), (rows.counters(), false), (index, true)];
        for (gone, stays) in keys {
            for changes in [false, true] {
                rows.forget().await;
                let making = rows.order().await;
                rows.answers.put(&making, &answer("order")).await;
                assert!(rows.is_kept("orders").await);
                rows.answers.forget(std::slice::from_ref(&gone)).await;
                if changes {
                    rows.changed(&format!("{}:cities:*", rows.tables), Change::Written(None)).await;
                }
                let wanted = stays && !changes;
                assert_eq!(rows.is_kept("orders").await, wanted, "without {gone}, the cities change : {changes}");
            }
        }
        rows.forget().await;
    }

    /// Nobody can tell whether a table changed once its changes are not known any more : what was made of it is no answer.
    #[tokio::test]
    async fn an_answer_whose_tables_nobody_counts_any_more_is_none() {
        let Some(rows) = Rows::open() else { return };
        let of_cities = || [format!("{}:cities", rows.tables)];
        let is_made = async || {
            let making = rows.order().await;
            rows.answers.put(&making, &answer("order")).await;
            rows.is_kept("orders").await
        };
        assert!(is_made().await);
        rows.forget_counter("cities").await;
        assert!(!rows.is_kept("orders").await, "not counted");
        // Counted again, from its start : as often as the answer saw it.
        rows.answers.note_tables(&of_cities(), &MadeOf::under(None)).await;
        assert!(!rows.is_kept("orders").await, "counted by another one");
        assert!(is_made().await, "made anew");
        // Its own table.
        rows.forget_counter("orders").await;
        assert!(!rows.is_kept("orders").await, "not counted");
        assert!(is_made().await, "made anew");

        // The same while the answer is made : once with nobody who counts, once with another one who does.
        for table in ["cities", "orders"] {
            for is_counted_again in [false, true] {
                rows.forget().await;
                let making = rows.order().await;
                rows.forget_counter(table).await;
                if is_counted_again {
                    rows.answers.note_tables(&[format!("{}:{table}", rows.tables)], &MadeOf::under(None)).await;
                }
                rows.answers.put(&making, &answer("order")).await;
                assert!(!rows.is_kept("orders").await, "{table} {is_counted_again}");
            }
        }
        rows.forget().await;
    }

    /// Nobody asked for a table in a long time : the next write of it forgets the counter, and what was made of it is as old
    /// as if it had counted. Who writes it from then on has nothing to tell.
    #[tokio::test]
    async fn a_counter_nobody_asked_for_in_a_long_time_goes_with_the_next_change() {
        let Some(rows) = Rows::open() else { return };
        let mut connection = rows.answers.connection().await.expect("a connection");
        let field = counters::field_of("main", "cities");
        begun(&rows.answers, &rows.key("orders")).await;
        let run = rows.answers.reached.current().run.read().clone().expect("the run of Redis");
        let now = now_of(&rows.answers).await;
        for (epoch, is_forgotten) in [(format!("1000.{run}.old"), true), (format!("{now}.{run}.new"), false)] {
            rows.forget().await;
            begun(&rows.answers, &rows.key("orders")).await;
            let counter = format!("{epoch} 7");
            let _: () = redis::cmd("HSET")
                .arg(rows.counters())
                .arg(&field)
                .arg(&counter)
                .query_async(&mut connection)
                .await
                .expect("set");
            // One which is being made, one which is kept.
            let (early, kept_one) = (rows.order().await, rows.order().await);
            rows.answers.put(&kept_one, &answer("order")).await;
            assert!(rows.is_kept("orders").await);
            // The code of an answer writes for it : that is noted with the counter, so it stays.
            rows.changed(&format!("{}:cities:*", rows.tables), Change::Written(Some("h9"))).await;
            let is_there = async |connection: &mut ConnectionManager| {
                let ask = redis::cmd("HEXISTS").arg(rows.counters()).arg(&field).clone();
                ask.query_async::<bool>(connection).await.expect("asked")
            };
            assert!(is_there(&mut connection).await);
            assert!(!rows.is_kept("orders").await);
            rows.answers.read_names(vec![rows.counters()]).await;
            let before = rows.answers.watches.begun(&rows.counters());
            rows.changed(&format!("{}:cities:*", rows.tables), Change::Written(None)).await;
            assert_eq!(is_there(&mut connection).await, !is_forgotten, "{epoch}");
            rows.answers.put(&early, &answer("old")).await;
            assert!(!rows.is_kept("orders").await, "{epoch}");
            // Every process reads the names again after that.
            rows.answers.read_names(vec![rows.counters()]).await;
            assert_eq!(rows.answers.watches.begun(&rows.counters()) != before, is_forgotten, "{epoch}");
            // Asked for again, it counts from its start.
            let making = rows.order().await;
            rows.answers.put(&making, &answer("order")).await;
            assert!(rows.is_kept("orders").await, "{epoch}");
        }
        rows.forget().await;
    }

    /// The seconds of the clock of Redis.
    async fn now_of(answers: &Answers) -> u64 {
        let mut connection = answers.connection().await.expect("a connection");
        let (seconds, _): (u64, u64) = redis::cmd("TIME").query_async(&mut connection).await.expect("a time");
        seconds
    }

    /// What is known of the changes of a table lasts longer than every answer which is made of it.
    #[tokio::test]
    async fn the_changes_of_a_table_are_known_as_long_as_an_answer_which_is_made_of_it() {
        let Some(rows) = Rows::open() else { return };
        let long = CHANGES_SECONDS * 3;
        for (seconds, known) in [(None, CHANGES_SECONDS), (Some(60), CHANGES_SECONDS), (Some(long), long)] {
            rows.forget().await;
            let settings = rows
                .answers
                .settings()
                .map(|settings| RedisSettings { redis_value_expire_in_seconds: seconds, ..settings });
            let rows = Rows { answers: Answers::new(settings), ..rows_of(&rows) };
            rows.answers.every_write_tells();
            let mut connection = rows.answers.connection().await.expect("a connection");
            let mut lives = async |key: String| {
                let left: i64 = redis::cmd("TTL").arg(&key).query_async(&mut connection).await.expect("a time");
                u64::try_from(left).unwrap_or_else(|_| panic!("{key} : {left}"))
            };
            let making = rows.order().await;
            let tables = [rows.counters()];
            for table in &tables {
                assert!(lives(table.clone()).await.abs_diff(known) <= 5, "{table} : begun, {seconds:?}");
            }
            // An hour later, when the answer is kept.
            let mut late = rows.answers.connection().await.expect("a connection");
            for table in &tables {
                let _: () = redis::cmd("EXPIRE").arg(table).arg(60).query_async(&mut late).await.expect("set");
            }
            rows.answers.put(&making, &answer("order")).await;
            let answer = lives(rows.key("orders")).await;
            assert!(answer.abs_diff(seconds.unwrap_or(EXPIRE_SECONDS)) <= 5, "{answer} {seconds:?}");
            for table in &tables {
                assert!(lives(table.clone()).await.abs_diff(known) <= 5, "{table} : kept, {seconds:?}");
            }
        }
        rows.forget().await;
    }

    /// The same names on the same Redis, for another cache.
    fn rows_of(rows: &Rows) -> Rows {
        let answers = Answers::new(rows.answers.settings());
        answers.every_write_tells();
        Rows { answers, account: rows.account.clone(), tables: rows.tables.clone() }
    }

    /// Redis does not say how often a table was changed : the answer which is made of its rows is not kept.
    #[tokio::test]
    async fn an_answer_is_not_kept_when_redis_did_not_say_how_a_table_of_it_was() {
        let Some(rows) = Rows::open() else { return };
        let silent = Answers::new(None);
        let making = begun(&rows.answers, &rows.key("orders")).await;
        silent.note_tables(&[format!("{}:cities", rows.tables)], &making.made_of).await;
        rows.answers.put(&making, &answer("order")).await;
        assert!(!rows.is_kept("orders").await, "a table of which nothing is kept");
        // Asked again, and answered : what was read before stays unknown.
        rows.answers.note_tables(&[format!("{}:cities", rows.tables)], &making.made_of).await;
        rows.answers.put(&making, &answer("order")).await;
        assert!(!rows.is_kept("orders").await);

        let making = begun(&rows.answers, &rows.key("orders")).await;
        let looked = silent.look_up_for(rows.key("customers"), false, false, Some(&making.made_of)).await;
        assert!(matches!(looked, Looked::Nothing(_)));
        rows.answers.put(&making, &answer("order")).await;
        assert!(!rows.is_kept("orders").await, "a table of which answers are kept");
        // A table of no group.
        let making = begun(&rows.answers, &rows.key("orders")).await;
        rows.answers.note_tables(&["am-core-test".to_owned()], &making.made_of).await;
        rows.answers.put(&making, &answer("order")).await;
        assert!(!rows.is_kept("orders").await);
        rows.forget().await;
    }

    /// What code read in a sandbox is said by its agent. An answer which is said to be made of a table of another account is not
    /// kept : when the answers of one account go is no matter of another one.
    #[tokio::test]
    async fn an_answer_which_is_said_to_be_made_of_a_table_of_another_account_is_not_kept() {
        let Some(rows) = Rows::open() else { return };
        let another = format!("{}of-another", rows.account);
        for (account, is_kept) in [(&rows.account, true), (&another, false)] {
            let making = begun(&rows.answers, &rows.key("orders")).await;
            let in_sandbox = MadeOf::for_another(Some(&making.made_of.told())).expect("a list");
            rows.answers.note_tables(&[format!("{account}:instance-api:shop:main:cities")], &in_sandbox).await;
            making.made_of.note_elsewhere(&in_sandbox.noted());
            rows.answers.put(&making, &answer("order")).await;
            assert_eq!(rows.is_kept("orders").await, is_kept, "{account}");
            rows.forget().await;
        }
        rows.answers.remove(&format!("{another}:*")).await;
    }

    /// The table of a kept answer changes, and its answer with it, while that answer is asked for : what is said of the
    /// table is not newer than the answer, and one which is made of it is no old one afterwards.
    #[tokio::test]
    async fn a_kept_answer_is_not_newer_than_what_is_noted_for_the_one_made_of_it() {
        let Some(rows) = Rows::open() else { return };
        let redis = std::env::var("AM_TEST_REDIS").expect("a Redis");
        let customers = format!("{}:customers", rows.tables);
        keep(&rows.answers, &rows.key("customers"), "old").await;
        let making = begun(&rows.answers, &rows.key("orders")).await;
        let (port, held, go) = held_from(&redis, first_command_of(customers.clone())).await;
        let asked = {
            let (key, above) = (rows.key("customers"), Arc::clone(&making.made_of));
            tokio::spawn(async move {
                match Answers::new(Some(of_node("127.0.0.1", port))).look_up_for(key, false, false, Some(&above)).await
                {
                    Looked::Kept(kept) => kept.body,
                    Looked::Nothing(_) => "new".to_owned(),
                }
            })
        };
        held.await.expect("a command which asks for the answer, after the one which asks for its counters");
        // (For Redis to have done what it was told until then.)
        tokio::time::sleep(Duration::from_millis(10)).await;
        rows.changed(&format!("{customers}:*"), Change::Written(None)).await;
        keep(&rows.answers, &rows.key("customers"), "new").await;
        go.send(()).expect("the connection waits");
        let customer = asked.await.expect("asked");
        rows.answers.put(&making, &answer(&customer)).await;
        let order = kept(&rows.answers, &rows.key("orders")).await;
        assert!(order.as_deref().is_none_or(|order| order == "new"), "{order:?}, asked : {customer}");
        rows.forget().await;
    }

    #[test]
    fn a_table_which_is_read_again_counts_from_the_first_time_on() {
        let counter = |hash: &str, field: &str| -> Counter { (hash.into(), field.into()) };
        let count = |hash: &str, field: &str, was: &str| Count { counter: counter(hash, field), was: was.to_owned() };
        let above = MadeOf::under(None);
        let made_of = MadeOf::under(Some(&above));
        assert_eq!(made_of.besides(&[]), Some(vec![]));
        assert!(!made_of.is_settled(&[counter("shop", "cities")]));

        made_of.note(&[count("shop", "cities", "e1 9"), count("shop", "", "e1 2"), count("store", "orders", "e3 1")]);
        // As a number : 10 is more than 9.
        made_of.note(&[count("shop", "cities", "e1 10"), count("shop", "", "e1 1")]);
        let noted = [count("shop", "", "e1 1"), count("shop", "cities", "e1 9"), count("store", "orders", "e3 1")];
        for made_of in [&made_of, &above] {
            assert_eq!(made_of.besides(&[]).as_deref(), Some(noted.as_slice()));
            // The counters the answer falls under itself were looked at first.
            assert_eq!(made_of.besides(&[count("shop", "", "e1 3")]).as_deref(), Some(&noted[1..]));
            assert!(made_of.is_settled(&[counter("shop", "cities"), counter("shop", "")]));
            assert!(!made_of.is_settled(&[counter("shop", "cities"), counter("shop", "orders")]));
        }

        // Counted from another start on : nobody knows what changed between the two. One of what is below spoils the
        // answer above, not the other way round.
        let beside = MadeOf::under(Some(&above));
        beside.note(&[count("store", "orders", "e4 1")]);
        assert_eq!(beside.besides(&[]).as_deref(), Some([count("store", "orders", "e4 1")].as_slice()));
        assert_eq!(above.besides(&[]), None);
        assert_eq!(made_of.besides(&[]).as_deref(), Some(noted.as_slice()));
        above.note(&noted);
        assert_eq!(above.besides(&[]), None, "it stays unknown");
        assert!(above.is_settled(&[counter("nothing", "is asked any more")]));
        made_of.note_unknown();
        assert_eq!(made_of.besides(&[]), None);
        // Nothing which can be read as a count.
        for was in ["", "e1", "e1 many", "e1 1 h1=0"] {
            let made_of = MadeOf::under(None);
            made_of.note(&[count("shop", "cities", "e1 1")]);
            made_of.note(&[count("shop", "cities", was)]);
            assert_eq!(made_of.besides(&[]), None, "{was:?}");
        }

        // What was read with the look for an answer is noted without a question, by the ones it is a part of too.
        let known = |counter: Counter| crate::FastMap::from_iter([(counter, "e1 5".to_owned())]);
        let above = MadeOf::knowing(None, known(counter("shop", "cities")));
        let made_of = MadeOf::knowing(Some(&above), known(counter("shop", "teams")));
        assert_eq!(made_of.known(&[counter("shop", "teams")]), Some(vec![count("shop", "teams", "e1 5")]));
        assert_eq!(made_of.known(&[counter("shop", "cities")]), Some(vec![count("shop", "cities", "e1 5")]));
        assert_eq!(above.known(&[counter("shop", "teams")]), None);
        assert_eq!(made_of.known(&[counter("shop", "orders")]), None);
        assert_eq!(made_of.besides(&[]), Some(vec![]), "nothing is noted by that");
        // What another process is told, and what it noted.
        let (teams, cities) = (count("shop", "teams", "e1 5"), count("shop", "cities", "e1 5"));
        made_of.note(std::slice::from_ref(&teams));
        let there = MadeOf::for_another(Some(&made_of.told())).expect("a list");
        assert_eq!(
            there.known(&[teams.counter.clone(), cities.counter.clone()]),
            Some(vec![teams.clone(), cities.clone()])
        );
        assert_eq!(there.noted(), bson::bson!([]), "nothing is noted by that");
        there.note(std::slice::from_ref(&cities));
        made_of.note_elsewhere(&there.noted());
        assert_eq!(made_of.besides(&[]), Some(vec![cities.clone(), teams]));
        assert_eq!(above.besides(&[]).map(|noted| noted.len()), Some(2), "it is a part of that one");
        // What was noted is how it was before anything was read, whatever is known now.
        let elsewhere = MadeOf::for_another(Some(&bson::bson!([]))).expect("a list");
        elsewhere.note(&[count("shop", "cities", "e1 3"), count("shop", "teams", "e1 4")]);
        assert_eq!(MadeOf::for_another(Some(&elsewhere.told())).expect("a list").known(&[cities.counter]), {
            Some(vec![count("shop", "cities", "e1 3")])
        });
        made_of.note_unknown();
        elsewhere.note_elsewhere(&made_of.noted());
        assert_eq!(elsewhere.besides(&[]), None);
        // Nobody asks, and what is no list of counters.
        let hash = "AM:temp:user:a:instance-api:shop:__changes";
        for told in [
            None,
            Some(Bson::Null),
            Some(Bson::from("text")),
            Some(bson::bson!([hash])),
            Some(bson::bson!([[]])),
            Some(bson::bson!([[hash, "a field without a count"]])),
            Some(bson::bson!([[hash, "field", 1]])),
        ] {
            assert!(MadeOf::for_another(told.as_ref()).is_none(), "{told:?}");
            if let Some(noted) = told {
                let made_of = MadeOf::under(None);
                made_of.note_elsewhere(&noted);
                assert_eq!(made_of.noted(), Bson::Null, "{noted}");
            }
        }
    }

    /// The agent of a sandbox says which counters an answer falls under : the ones of another account are not taken.
    #[test]
    fn an_answer_falls_under_counters_of_its_own_account_only() {
        let key = "AM:temp:user:a:instance-api:shop:db:orders:0";
        for (hash, is_its_own) in [
            ("AM:temp:user:a:instance-api:shop:__changes", true),
            ("AM:temp:user:a:custom-api:1:__changes", true),
            ("AM:temp:user:b:instance-api:shop:__changes", false),
            ("AM:temp:user:ab:instance-api:shop:__changes", false),
            ("AM:temp:user:", false),
            ("anything", false),
            ("", false),
        ] {
            assert_eq!(is_of_its_account(key, hash), is_its_own, "{hash}");
        }
    }

    #[test]
    fn a_call_notes_its_table_with_the_answer_it_is_made_for() {
        let mut am = Common::of_account(std::sync::Arc::new(bson::doc! { "apiPath": "acme" }));
        let told = |am: &Common| {
            let internals = rows_for(am, Internals { skip_api_access_check: true, ..Internals::default() });
            assert!(internals.skip_api_access_check, "the rest stays");
            (internals.made_of, internals.for_answers)
        };
        assert!(matches!(told(&am), (None, None)), "nothing is kept");
        // The rows of a call which is made for a kept answer, and is none itself.
        let above = MadeOf::under(None);
        am.internals.made_of = Some(Arc::clone(&above));
        am.internals.for_answers = Some(Arc::from("above"));
        let (made_of, ids) = told(&am);
        assert!(made_of.is_some_and(|made_of| Arc::ptr_eq(&made_of, &above)));
        assert_eq!(ids.as_deref(), Some("above"));
        // Its answer will not be kept : Redis did not say how its table was.
        am.making = Some(Box::new(Making::of("AM:temp:user:u:custom-api:report:h1")));
        assert!(told(&am).0.is_some_and(|made_of| Arc::ptr_eq(&made_of, &above)));
        // One which will : it tells the one above itself. The code of the table runs for both.
        let own = MadeOf::under(Some(&above));
        let making = Making {
            key: "AM:temp:user:u:custom-api:report:h1".to_owned(),
            seen: Some(Seen { counts: Vec::new(), reset: String::new() }),
            made_of: Arc::clone(&own),
            told: 0,
        };
        am.making = Some(Box::new(making));
        let (made_of, ids) = told(&am);
        assert!(made_of.is_some_and(|made_of| Arc::ptr_eq(&made_of, &own)));
        assert_eq!(ids.as_deref(), Some("h1 above"));
    }

    #[test]
    fn what_an_answer_is_made_of_is_read_from_its_facts() {
        let body = || Some("[]".to_owned());
        let found = |facts: &str| found_of(body(), Some(facts.to_owned()), |_| true);
        let plain = r#"{"statusCode":200,"headers":{"x-b":"1","x-am-content-type-response":"a/b","x-a":"\"2\""},"own":["e1 1","e1 2"]}"#;
        let is_one = |facts: &Facts<'_>| facts.own.iter().map(|was| &*was.0).eq(["e1 1", "e1 2"]);
        let answer = found_of(body(), Some(plain.to_owned()), is_one).expect("an answer");
        assert!(answer.made_of.is_empty());
        let more = [("x-b", "1"), ("x-a", "\"2\"")].map(|(name, value)| (name.to_owned(), value.to_owned()));
        let content_type = Some("a/b".to_owned());
        assert_eq!(answer.answer, Kept { body: "[]".to_owned(), status: Some(200), content_type, more: more.to_vec() });
        assert!(found_of(body(), Some(plain.to_owned()), |_| false).is_none(), "its own counters are others now");
        // Without facts nobody knows what it is made of.
        assert!(found_of(body(), None, |_| true).is_none());
        assert!(found_of(None, Some(r#"{"statusCode":200,"own":[]}"#.to_owned()), |_| true).is_none());
        assert!(found_of(Some(String::new()), Some(plain.to_owned()), |_| true).is_none());
        // A status nobody can send.
        for (facts, status) in [(r#"{"own":[]}"#, None), (r#"{"statusCode":7,"own":[]}"#, None)] {
            assert_eq!(found(facts).expect("an answer").answer.status, status, "{facts}");
        }

        let of_two = r#"{"statusCode":200,"madeOf":[["a__changes","","t"],["b__changes","s:u"]],"own":["e1 4"],"counts":["e1 4","e1 7","e2 0"]}"#;
        let made_of = found(of_two).expect("an answer").made_of;
        let named: Vec<_> =
            made_of.iter().map(|Count { counter: (hash, field), was }| (&**hash, &**field, was.as_str())).collect();
        assert_eq!(named, [("a__changes", "", "e1 4"), ("a__changes", "t", "e1 7"), ("b__changes", "s:u", "e2 0")]);
        // As they are written, whatever the names are.
        let count = |(hash, field, was): (&str, &str, &str)| Count {
            counter: (hash.into(), field.into()),
            was: was.to_owned(),
        };
        let others = [("a\"\\b", "ü:\n", "e1 1"), ("a\"\\b", "", "e1 2"), ("c", "😀", "e1 3"), ("a\"\\b", "x", "e1 4")]
            .map(count);
        for mark in ["", "m1"] {
            let seen =
                Seen { counts: vec![count(("a", "", "e1 1")), count(("a", "s", "e1 9"))], reset: mark.to_owned() };
            let facts = serde_json::to_string(&Facts::of(&answer.answer, &seen, &others)).expect("a text");
            let is_one = |facts: &Facts<'_>| {
                facts.own.iter().map(|was| &*was.0).eq(["e1 1", "e1 9"])
                    && facts.reset.as_ref().map_or("", |mark| &*mark.0) == mark
            };
            let read = found_of(body(), Some(facts.clone()), is_one).expect("an answer");
            assert_eq!(read.answer, answer.answer);
            assert_eq!(read.made_of, others, "{facts}");
            // (The script finds the end of them so.)
            assert_eq!(facts.matches(r#","own":["#).count(), 1, "{facts}");
            assert!(facts.ends_with(r#","own":["e1 1","e1 9"],"counts":["e1 1","e1 2","e1 3","e1 4"]}"#), "{facts}");
        }
        // Facts which do not say what each table was are no facts of an answer, nor what a server of 4.8.0 kept.
        for facts in [
            r#"{"own":["e1 1"],"madeOf":[["a",""]]}"#,
            r#"{"own":["e1 1"],"madeOf":[["a",""]],"counts":[]}"#,
            r#"{"own":["e1 1"],"madeOf":[["a",""]],"counts":["e1 1","e1 2"]}"#,
            r#"{"own":["e1 1"],"madeOf":[["a"]],"counts":["e1 1"]}"#,
            r#"{"own":["e1 1"],"madeOf":[["a",""]],"counts":[7]}"#,
            r#"{"own":["e1 1"],"madeOf":"a","counts":["e1 1"]}"#,
            r#"{"own":[7]}"#,
            r#"{"own":"e1 1"}"#,
            r#"{"statusCode":200,"headers":{}}"#,
            r#"{"statusCode":200"#,
            "[]",
        ] {
            assert!(found(facts).is_none(), "{facts}");
        }
    }

    /// The first questions of a group, all asked at the same moment : its changes are counted from one beginning, so none of
    /// the answers keeps another one from being kept.
    #[tokio::test]
    async fn the_first_answers_of_a_group_are_all_kept() {
        let Some((answers, account)) = on_redis() else { return };
        for round in 0..5 {
            let table = format!("{account}:instance-api:shop:main:orders_{round}");
            let keys = (0..8).map(|one| format!("{table}:h{one}")).collect::<Vec<_>>();
            let made = futures_util::future::join_all(keys.iter().map(|key| begun(&answers, key))).await;
            for making in &made {
                answers.put(making, &answer("made")).await;
            }
            for key in &keys {
                assert_eq!(kept(&answers, key).await.as_deref(), Some("made"), "{key}");
            }
            answers.forget(&[counters::hash_of(&format!("{account}:instance-api:shop")).to_string()]).await;
        }
        answers.remove(&format!("{account}:*")).await;
    }

    #[tokio::test]
    async fn nothing_is_kept_when_redis_did_not_say_what_was_there_at_first() {
        let Some((answers, account)) = on_redis() else { return };
        let key = format!("{account}:custom-api:report:h1");
        let of_redis = answers.settings();
        // No Redis when the answer begins, one when it is made.
        let late = Answers::new(None);
        let making = begun(&late, &key).await;
        assert!(late.begin_with_root(of_redis));
        late.put(&making, &answer("old")).await;
        assert_eq!(kept(&answers, &key).await, None);
        // A key of no group is no answer.
        let making = begun(&answers, "am-core-test:cache:h1").await;
        answers.put(&making, &answer("none")).await;
        assert_eq!(kept(&answers, "am-core-test:cache:h1").await, None);
        answers.remove(&format!("{account}:*")).await;
    }

    /// Where the first script begins in what is asked.
    fn first_script(asked: &[u8]) -> Option<usize> {
        (0..asked.len()).find(|at| asked[*at..].starts_with(b"$7\r\nEVALSHA\r\n")).map(|at| at.saturating_sub(4))
    }

    /// Where each command begins in what is asked, and what it is.
    fn commands_of(asked: &[u8]) -> Vec<(usize, &[u8])> {
        let begins = |at: usize| asked[at] == b'*' && (at == 0 || asked[..at].ends_with(b"\r\n"));
        let begins: Vec<usize> = (0..asked.len()).filter(|at| begins(*at)).collect();
        let ends = begins.iter().skip(1).copied().chain([asked.len()]);
        begins.iter().copied().zip(ends).map(|(from, to)| (from, &asked[from..to])).collect()
    }

    /// Whether a command names something.
    fn names(command: &[u8], text: &str) -> bool {
        command.windows(text.len()).any(|part| part == text.as_bytes())
    }

    /// Where the first command which names a key of a group begins in what is asked.
    fn first_command_of(group: String) -> impl Fn(&[u8]) -> Option<usize> + Send + 'static {
        move |asked| commands_of(asked).into_iter().find(|(_, command)| names(command, &group)).map(|(at, _)| at)
    }

    /// The Redis at `redis` (`host:port`), over a connection which holds back what is asked from the place on which
    /// `holds_from` finds in it. Gives its port, what says that it holds back, and what lets the rest go.
    async fn held_from(
        redis: &str,
        holds_from: impl Fn(&[u8]) -> Option<usize> + Send + 'static,
    ) -> (u16, tokio::sync::oneshot::Receiver<()>, tokio::sync::oneshot::Sender<()>) {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a free port binds");
        let port = listener.local_addr().expect("bound address").port();
        let (holds, held) = tokio::sync::oneshot::channel();
        let (go, goes) = tokio::sync::oneshot::channel::<()>();
        let (mut said, mut told) = tokio::net::TcpStream::connect(redis).await.expect("Redis").into_split();
        tokio::spawn(async move {
            let (mut asked, mut answered) = listener.accept().await.expect("a connection").0.into_split();
            tokio::spawn(async move { tokio::io::copy(&mut said, &mut answered).await });
            let (mut all, mut passed, mut hold) = (Vec::new(), 0, Some((holds, goes)));
            while asked.read_buf(&mut all).await.is_ok_and(|read| read > 0) {
                if let Some(place) = holds_from(&all).map(|at| at.max(passed))
                    && let Some((holds, goes)) = hold.take()
                {
                    told.write_all(&all[passed..place]).await.expect("told");
                    passed = place;
                    let _ = holds.send(());
                    let _ = goes.await;
                }
                told.write_all(&all[passed..]).await.expect("told");
                passed = all.len();
            }
        });
        (port, held, go)
    }

    /// What is dropped together goes in one step, whichever way it is named. The connection of the write is held back when all
    /// keys were gone through, before that step : who asks for the report then makes it from the answer of the table, which
    /// can still be there, and does not leave an old one.
    #[tokio::test]
    async fn an_answer_which_is_made_from_a_kept_one_in_the_middle_of_a_drop_is_not_an_old_one() {
        let Ok(redis) = std::env::var("AM_TEST_REDIS") else { return };
        // The answers a write names, then all there is of an account, or of its custom APIs and its instance one after the
        // other : which of its keys Redis comes to first is another one for each account.
        for round in 0..32 {
            let Some((answers, account)) = on_redis() else { return };
            let (report, table) =
                (format!("{account}:custom-api:report"), format!("{account}:instance-api:shop:main:orders"));
            let (of_report, of_table) = (format!("{report}:h1"), format!("{table}:h1"));
            keep(&answers, &of_table, "old").await;
            keep(&answers, &of_report, "old").await;

            let stale = match round {
                0 | 1 => vec![format!("{report}:*"), format!("{table}:*")],
                2..12 => vec![format!("{account}:custom-api:*"), format!("{account}:instance-api:shop:*")],
                _ => vec![format!("{account}:*")],
            };
            let (port, held, go) = held_from(&redis, first_script).await;
            let write = tokio::spawn(async move {
                Answers::new(Some(of_node("127.0.0.1", port))).drop_kept(&stale, Change::Written(None)).await
            });
            held.await.expect("one script");
            // (For Redis to have done what it was told until then.)
            tokio::time::sleep(Duration::from_millis(10)).await;
            if let Looked::Nothing(making) = answers.look_up(of_report.clone(), false).await {
                let said = kept(&answers, &of_table).await.unwrap_or_else(|| "old".to_owned());
                answers.put(&making, &answer(&said)).await;
            }
            // (Nothing changed yet as far as anybody knows : what was made meanwhile can be kept until it does.)
            go.send(()).expect("the connection waits");
            assert!(write.await.expect("dropped") >= 4, "two answers and their facts");
            for key in [&of_report, &of_table] {
                assert_eq!(kept(&answers, key).await, None, "round {round} : {key}");
            }
            answers.remove(&format!("{account}:*")).await;
        }
    }

    /// Two servers answer and write at the same time : a table of one row, a number, and a custom API which answers with
    /// what the API of the table says. Who asks after a write is never told of what was there before it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn no_answer_is_older_than_the_last_write_whoever_asks_and_writes_meanwhile() {
        use std::sync::atomic::{AtomicU64, Ordering};

        struct Shop {
            servers: [Answers; 2],
            table: String,
            report: String,
            /// The row of the table, and the last number whose write is over : the kept answers were dropped.
            row: AtomicU64,
            written: AtomicU64,
            /// How many answers were kept ones.
            kept: AtomicU64,
        }
        impl Shop {
            /// What an API answers : the kept answer, else the one which is made now, and takes a while.
            async fn asked(&self, turn: u64, key: &str, make: impl Future<Output = u64>) -> u64 {
                let server = &self.servers[usize::from(turn % 2 == 0)];
                match server.look_up(format!("{key}:h1"), false).await {
                    Looked::Kept(kept) => {
                        self.kept.fetch_add(1, Ordering::Relaxed);
                        kept.body.parse().expect("a number")
                    }
                    Looked::Nothing(making) => {
                        let read = make.await;
                        tokio::time::sleep(Duration::from_micros(turn * 397 % 1500)).await;
                        server.put(&making, &answer(&read.to_string())).await;
                        read
                    }
                }
            }
            async fn table(&self, turn: u64) -> u64 {
                self.asked(turn, &self.table, async { self.row.load(Ordering::SeqCst) }).await
            }
            async fn report(&self, turn: u64) -> u64 {
                self.asked(turn, &self.report, self.table(turn + 1)).await
            }
        }

        let Some((answers, account)) = on_redis() else { return };
        let shop = Arc::new(Shop {
            servers: [Answers::new(answers.settings()), Answers::new(answers.settings())],
            table: format!("{account}:instance-api:shop:main:orders"),
            report: format!("{account}:custom-api:report"),
            row: AtomicU64::new(0),
            written: AtomicU64::new(0),
            kept: AtomicU64::new(0),
        });
        let everything = format!("{account}:*");
        let writer = {
            let shop = Arc::clone(&shop);
            tokio::spawn(async move {
                for number in 1..=300 {
                    shop.row.store(number, Ordering::SeqCst);
                    // What the write names, or all there is of the account.
                    let stale = if number % 4 == 0 {
                        vec![everything.clone()]
                    } else {
                        vec![format!("{}:*", shop.report), format!("{}:*", shop.table)]
                    };
                    shop.servers[usize::from(number % 3 == 0)].drop_kept(&stale, Change::Written(None)).await;
                    shop.written.store(number, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_micros(number * 733 % 6000)).await;
                }
            })
        };
        let readers = (0..12_u64).map(|reader| {
            let shop = Arc::clone(&shop);
            tokio::spawn(async move {
                let mut turn = reader;
                while shop.written.load(Ordering::SeqCst) < 300 {
                    turn += 12;
                    let written = shop.written.load(Ordering::SeqCst);
                    let told = if reader % 3 == 0 { shop.table(turn).await } else { shop.report(turn).await };
                    assert!(told >= written, "{told} after the write of {written}");
                }
            })
        });
        for reader in readers.collect::<Vec<_>>() {
            reader.await.expect("no old answer");
        }
        writer.await.expect("written");
        // Nobody writes any more : the last row, kept or not. (The answers were kept most of the time.)
        assert_eq!((shop.table(1).await, shop.report(2).await), (300, 300));
        assert_eq!((shop.table(3).await, shop.report(4).await), (300, 300));
        assert!(
            shop.kept.load(Ordering::Relaxed) > 300,
            "{} answers were kept ones",
            shop.kept.load(Ordering::Relaxed)
        );
        answers.remove(&format!("{account}:*")).await;
    }

    #[test]
    fn a_count_and_a_query_of_the_same_body_are_kept_apart() {
        let query = orders(bson::doc! { "name": "shop" });
        let mut count = orders(bson::doc! { "name": "shop" });
        count.kind.kind = crate::consts::InstanceApiKind::Count;
        let request = asked(Document::new(), bson!({ "find": { "status": "open" } }));
        let (of_query, of_count) = (key(&query, &request), key(&count, &request));
        assert_ne!(of_query, of_count);
        // Both are answers of the table : a write drops them both.
        assert!(of_count.starts_with(&format!("{}:", table_key(&count))));
        assert!(of_query.starts_with(&format!("{}:", table_key(&query))));
        // The other APIs are asked by what is asked only, as the Node.js backend has it.
        let mut get_all = orders(bson::doc! { "name": "shop" });
        get_all.kind.kind = crate::consts::InstanceApiKind::GetAll;
        assert_eq!(key(&get_all, &request), of_query);
    }

    #[test]
    fn the_answers_of_a_custom_api_and_of_a_system_api_are_kept_by_url() {
        let mut am = Common::of_account(std::sync::Arc::new(
            bson::doc! { "_id": bson::oid::ObjectId::parse_str(ACCOUNT).expect("an id"), "apiPath": "acme" },
        ));
        am.api.id = "report".to_owned();
        assert_eq!(custom_api_key(&am), format!("AM:temp:user:{ACCOUNT}:custom-api:report"));
        assert_eq!(system_api_key(&am, "geo"), format!("AM:temp:user:{ACCOUNT}:system-api:geo"));

        let by_url = |url: &str, query: Bson| {
            let request = ApiRequest { url: url.to_owned(), query, ..ApiRequest::default() };
            custom_key(&am, &request)
        };
        assert!(by_url("/api/custom-api/acme/report?a=1", Bson::Null).starts_with(&custom_api_key(&am)));
        // The URL holds the query : the query itself does not count.
        assert_eq!(
            by_url("/api/custom-api/acme/report?a=1", bson!({ "a": "1" })),
            by_url("/api/custom-api/acme/report?a=1", bson!({ "a": "2" }))
        );
        assert_ne!(
            by_url("/api/custom-api/acme/report?a=1", Bson::Null),
            by_url("/api/custom-api/acme/report?a=2", Bson::Null)
        );
        let request = ApiRequest { url: "/x".to_owned(), ..ApiRequest::default() };
        assert!(system_key(&am, &request, "geo").starts_with(&system_api_key(&am, "geo")));
    }

    #[test]
    fn what_was_kept_is_dropped_when_the_caller_says_so_or_data_changes() {
        let with = |value: &str| request(bson::doc! { "x-am-cache-control": value }, Document::new());
        assert!(resets(&with("reset_cache"), false));
        assert!(!resets(&with("no_action"), false));
        assert!(resets(&with("no_action"), true));
        assert!(!resets(&request(Document::new(), Document::new()), false));
        assert!(resets(&request(Document::new(), Document::new()), true));
    }

    #[test]
    fn nothing_is_kept_without_settings() {
        assert_eq!(Answers::default().unavailable(), Some("cache settings of the root user"));
        let one = RedisSettings { nodes: vec![am_settings::RedisNode::default()], ..RedisSettings::default() };
        assert_eq!(Answers::new(Some(one.clone())).unavailable(), None);
        let two = RedisSettings { nodes: vec![am_settings::RedisNode::default(); 2], ..one };
        assert_eq!(Answers::new(Some(two)).unavailable(), Some("cached answers on a Redis cluster"));
    }

    #[test]
    fn the_redis_of_the_deployment_settings_wins_over_the_one_of_the_settings() {
        const KEY: &str = "0123456789abcdef0123456789abcdef";
        let root = |details: &str| bson::doc! { "externalRedisSettingsJsonString": am_crypto::fixed_iv::encrypt(details, KEY).expect("encrypted") };
        let of_root = of_root_settings(
            &root("{ nodes: [{ host: '10.0.0.9', port: 6390, pass: 'p' }], redisValueExpireInSeconds: 60 }"),
            KEY,
        )
        .expect("read");
        assert_eq!(
            (of_root.nodes[0].host.as_str(), of_root.nodes[0].port, of_root.redis_value_expire_in_seconds),
            ("10.0.0.9", 6390, Some(60))
        );
        // Nothing, no nodes, what does not decrypt or does not read : none.
        assert!(of_root_settings(&Document::new(), KEY).is_none());
        assert!(of_root_settings(&root("{ nodes: [] }"), KEY).is_none());
        assert!(of_root_settings(&root("{ nodes: ["), KEY).is_none());
        assert!(of_root_settings(&root("{ nodes: [] }"), "fedcba9876543210fedcba9876543210").is_none());

        let of_server = RedisSettings {
            nodes: vec![am_settings::RedisNode { port: 6379, host: "127.0.0.1".to_owned(), pass: String::new() }],
            ..RedisSettings::default()
        };
        let answers = Answers::new(Some(of_server.clone()));
        assert_eq!(answers.settings(), Some(of_server.clone()));
        assert!(answers.use_root(Some(of_root.clone())), "the root user names another Redis");
        assert_eq!(answers.settings(), Some(of_root.clone()));
        assert!(!answers.use_root(Some(of_root)), "the same Redis is kept with its connection");
        assert!(answers.use_root(None), "back to the Redis of the server");
        assert_eq!(answers.settings(), Some(of_server));
        let none = Answers::new(None);
        assert!(!none.use_root(None));
        assert!(!none.is_configured());
    }

    /// The settings of one Redis, without a password.
    fn of_node(host: &str, port: u16) -> RedisSettings {
        let node = am_settings::RedisNode { port, host: host.to_owned(), pass: String::new() };
        RedisSettings { nodes: vec![node], ..RedisSettings::default() }
    }

    /// A Redis which answers nobody until it is let go (`true` is sent), as in the tests of `events` : the
    /// connections made to it meanwhile wait, unread, as they do while Redis takes back the channels of a process
    /// which listened on a million of them. Then they are passed on to the Redis at `redis` (`host:port`). Gives its
    /// port.
    async fn stalled(redis: &str) -> (u16, tokio::sync::watch::Sender<bool>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a free port binds");
        let port = listener.local_addr().expect("bound address").port();
        let (release, released) = tokio::sync::watch::channel(false);
        let redis = redis.to_owned();
        tokio::spawn(async move {
            while let Ok((mut asked, _)) = listener.accept().await {
                let (mut released, redis) = (released.clone(), redis.clone());
                tokio::spawn(async move {
                    if released.wait_for(|go| *go).await.is_err() {
                        return;
                    }
                    let Ok(mut answering) = tokio::net::TcpStream::connect(&redis).await else { return };
                    let _ = tokio::io::copy_bidirectional(&mut asked, &mut answering).await;
                });
            }
        });
        (port, release)
    }

    #[tokio::test]
    async fn a_redis_which_answered_nobody_at_first_is_used_once_it_answers() {
        let Some(redis) = std::env::var("AM_TEST_REDIS").ok().filter(|redis| !redis.is_empty()) else { return };
        let (port, release) = stalled(&redis).await;
        let answers = Answers::new(Some(of_node("127.0.0.1", port)));

        // Nothing answers : the first try fails, and who asks right after it is told at once that there is no
        // connection.
        assert!(answers.connection().await.is_none());
        let started = Instant::now();
        assert!(answers.connection().await.is_none());
        assert!(started.elapsed() < AGAIN_AFTER, "not tried again at once");

        // Redis answers : the next try makes the connection, which is kept, and answers are kept again.
        release.send_replace(true);
        let started = Instant::now();
        let mut connection = loop {
            if let Some(connection) = answers.connection().await {
                break connection;
            }
            assert!(started.elapsed() < PATIENCE * 2, "the connection is made once Redis answers");
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        let answer: String = redis::cmd("PING").query_async(&mut connection).await.expect("Redis answers");
        assert_eq!(answer, "PONG");
        let group = format!("AM:temp:user:{}:custom-api:report", uuid::Uuid::new_v4().simple());
        let key = format!("{group}:h1");
        let written = Kept {
            body: "[]".to_owned(),
            status: Some(200),
            content_type: Some("application/json".to_owned()),
            ..Kept::default()
        };
        let making = begun(&answers, &key).await;
        answers.put(&making, &written).await;
        assert!(matches!(answers.look_up(key, false).await, Looked::Kept(kept) if kept == written));
        answers.remove(&format!("{group}:*")).await;
        answers.forget(&[format!("{group}{CHANGES}")]).await;
    }

    #[tokio::test]
    async fn a_redis_named_in_place_of_one_which_did_not_answer_is_tried_at_once() {
        let Some(redis) = std::env::var("AM_TEST_REDIS").ok().filter(|redis| !redis.is_empty()) else { return };
        let (host, port) = redis.rsplit_once(':').expect("host:port");
        let answering = of_node(host, port.parse::<u16>().expect("a port"));
        let (port, _release) = stalled(&redis).await;
        let answers = Answers::new(Some(of_node("127.0.0.1", port)));
        assert!(answers.connection().await.is_none());
        assert!(answers.connection().await.is_none(), "not tried again at once");

        // The root user names a Redis which answers : it is tried at once, the try which failed on the other one does
        // not count for it.
        assert!(answers.use_root(Some(answering)));
        let mut connection = answers.connection().await.expect("the connection to the Redis of the root user");
        let answer: String = redis::cmd("PING").query_async(&mut connection).await.expect("Redis answers");
        assert_eq!(answer, "PONG");
    }
}
