//! Web socket events (`WebSocketUtils`, `RedisUtils.triggerWSEvent` of the Node.js backend) : clients of the
//! accounts register for an API, a system API or an event of their own, with a condition on the rows, and are told
//! when it is called. The clients are kept in Redis ([`keys`], [`registry`]), so the process which is called tells
//! them ([`notify`]) wherever they are connected.
//!
//! Every process keeps what Redis holds of the shapes of the conditions ([`Shapes`], `cacheDBWS`) : an API which
//! is called reads them without asking Redis. The processes tell each other what they add and remove on
//! `NODE_CACHE_EVENTS_WS`, and each reads them again from Redis every five minutes.
//!
//! Who may connect, and what each kind of client may ask once it is connected, is in [`server`].

pub mod hub;
pub mod keys;
mod local_changes;
pub(crate) mod local_client;
pub mod notify;
pub mod qs;
pub mod registry;
pub mod server;
pub mod watch;

use std::sync::Arc;
use std::time::{Duration, Instant};

use bson::{Bson, Document};
use futures_util::StreamExt as _;
use futures_util::future::BoxFuture;
use indexmap::IndexMap;
use parking_lot::Mutex;

use crate::app::App;

/// The channel the processes tell each other what they changed of the shapes on.
const SHAPES_CHANNEL: &str = "NODE_CACHE_EVENTS_WS";
/// The most shapes kept (`new CacheManager(100_000)`) : the oldest go first.
const MOST_SHAPES: usize = 100_000;
/// How often the shapes are read again from Redis (`startSchedulerToKeepWSConditionsWithoutDataInSync`).
const RESYNC: &str = "0 */5 * * * *";
/// How many answers are told to their clients at the same time. Telling one is a few questions to Redis, all on
/// one connection : with every answer of a busy server asking at once, each waited behind the others until Redis
/// was given up on, and its clients were not told. The others wait their turn here, and are told in their order.
const TOLD_AT_THE_SAME_TIME: usize = 64;
/// The turns of the answers which are told ([`TOLD_AT_THE_SAME_TIME`]) : of the process, as its connection is.
static TELLING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(TOLD_AT_THE_SAME_TIME);
/// How many notifications the answers which are told, or wait to be, may be for at the same time, for each thread
/// of the process : an answer which comes on top of them waits before it is sent ([`Flow`]).
const TOLD_PER_THREAD: u32 = 16_384;
/// The most threads that is counted for.
const MOST_THREADS: u32 = 16;
/// The most answers which are told or wait to be at the same time : each counts as that share of all the
/// notifications at the least, however few clients it has.
const MOST_TELLS: u32 = 256;
/// How long an answer waits for the answers before it to be told : it is sent then, whatever waits.
const ADMIT_PATIENCE: Duration = Duration::from_secs(10);
/// How often at most the process says that its answers wait longer than that.
const ADMIT_SAID_EVERY: Duration = Duration::from_secs(60);
/// The most events whose number of clients is remembered.
const MOST_WEIGHTS: usize = 4096;

/// How much telling the process takes on at the same time.
///
/// An API answers before its clients are told, and a call takes far less than telling a thousand clients : calls
/// which come as fast as the server answers them outrun what it tells, and what they left to tell piled up for as
/// long as they came (a server which told forty thousand notifications a second was asked for six hundred thousand,
/// held hundreds of megabytes of them, and went on telling for half a minute after the calls had stopped). So the
/// answers which are told, or wait to be, are counted by the clients they are for : an event is counted with as
/// many clients as it had the last time it was told. Past [`TOLD_PER_THREAD`] notifications for each thread, the
/// next answer waits before it is sent : the caller is answered as fast as its clients are told, and no faster,
/// and what the server keeps of answers which wait stays small.
#[derive(Debug)]
pub struct Flow {
    admitted: Arc<tokio::sync::Semaphore>,
    /// The notifications which are told or wait to be at the same time, at the most.
    most: u32,
    /// How many clients each event had the last time it was told, by the key of its conditions.
    weights: Mutex<crate::FastMap<String, u32>>,
    /// How long an answer waits for room.
    patience: Duration,
    /// When the process last said that its answers wait too long.
    said: Mutex<Option<Instant>>,
    /// How many answers were told : what the tests look at.
    #[cfg(test)]
    tellings: std::sync::atomic::AtomicU64,
}

impl Default for Flow {
    fn default() -> Self {
        let threads = std::thread::available_parallelism().map_or(1, |threads| threads.get());
        Self::of(TOLD_PER_THREAD * u32::try_from(threads).unwrap_or(1).clamp(1, MOST_THREADS))
    }
}

impl Flow {
    /// A flow of `most` notifications at the same time.
    fn of(most: u32) -> Self {
        let most = most.max(1);
        Self {
            admitted: Arc::new(tokio::sync::Semaphore::new(most as usize)),
            most,
            weights: Mutex::default(),
            patience: ADMIT_PATIENCE,
            said: Mutex::default(),
            #[cfg(test)]
            tellings: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// What an answer for the event of `key` counts as : the clients it had the last time, one of the
    /// [`MOST_TELLS`] shares at the least, everything at the most (it is then told alone). `None` for an event
    /// nobody waited for the last time : its answer is told at once, to nobody.
    fn weight(&self, key: &str) -> Option<u32> {
        let unit = (self.most / MOST_TELLS).max(1);
        match self.weights.lock().get(key) {
            Some(0) => None,
            Some(clients) => Some((*clients).clamp(unit, self.most)),
            None => Some(unit),
        }
    }

    /// How many answers were told.
    #[cfg(test)]
    pub(crate) fn tellings(&self) -> u64 {
        self.tellings.load(std::sync::atomic::Ordering::Acquire)
    }

    /// Notes how many clients an event had when it was told.
    fn told(&self, key: &str, clients: usize) {
        #[cfg(test)]
        self.tellings.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        let clients = u32::try_from(clients).unwrap_or(u32::MAX);
        let mut weights = self.weights.lock();
        match weights.get_mut(key) {
            Some(known) => *known = clients,
            None => {
                // An installation with more events than are remembered starts again : each is counted as one
                // share until it is told once more.
                if weights.len() >= MOST_WEIGHTS {
                    weights.clear();
                }
                weights.insert(key.to_owned(), clients);
            }
        }
    }

    /// Room to tell an answer for the event of `key` : waited for while the answers before it are told, and held
    /// until this one is. `None` when it needs none, or waited [`ADMIT_PATIENCE`] in vain : it is told anyway.
    async fn admit(&self, key: &str) -> Option<tokio::sync::OwnedSemaphorePermit> {
        let weight = self.weight(key)?;
        let admitted = Arc::clone(&self.admitted);
        // Room which is free is taken at once : the wait for it is made apart, so that an answer which never
        // waits keeps no room for it.
        if let Ok(room) = Arc::clone(&admitted).try_acquire_many_owned(weight) {
            return Some(room);
        }
        match tokio::time::timeout(self.patience, Box::pin(admitted.acquire_many_owned(weight))).await {
            Ok(room) => room.ok(),
            Err(_) => {
                let now = Instant::now();
                let mut said = self.said.lock();
                if said.is_none_or(|said| now.duration_since(said) >= ADMIT_SAID_EVERY) {
                    *said = Some(now);
                    tracing::warn!(
                        "the clients of web socket events are told more slowly than the APIs are called : an answer \
                         waited {:?} for the ones before it, and is sent without waiting any longer",
                        self.patience
                    );
                }
                None
            }
        }
    }

    /// How many notifications more may be told at the same time now.
    #[must_use]
    pub fn room(&self) -> usize {
        self.admitted.available_permits()
    }

    /// How many notifications may be told at the same time at the most.
    #[must_use]
    pub fn most(&self) -> usize {
        self.most as usize
    }
}

/// What this process keeps of the shapes of the conditions of the clients, by their keys, in the order they came.
#[derive(Debug, Default)]
pub struct Shapes {
    entries: Mutex<IndexMap<String, (String, Option<Instant>)>>,
}

/// When what is kept for `ttl_seconds` ends : never with `0`, at once with less.
fn end_of(ttl_seconds: i64) -> Option<Instant> {
    (ttl_seconds != 0).then(|| {
        let now = Instant::now();
        u64::try_from(ttl_seconds).map_or(now, |seconds| now + Duration::from_secs(seconds))
    })
}

impl Shapes {
    /// Keeps a shape for `ttl_seconds` (`cacheDBWS.set`) : for ever with `0`.
    pub fn set(&self, key: &str, value: &str, ttl_seconds: i64) {
        let expires = end_of(ttl_seconds);
        let mut entries = self.entries.lock();
        if !entries.contains_key(key) && entries.len() >= MOST_SHAPES {
            entries.shift_remove_index(0);
        }
        entries.insert(key.to_owned(), (value.to_owned(), expires));
    }

    /// The shape of `key` it holds, and the time it has left (`None` : for ever). Nothing once it expired.
    #[must_use]
    pub fn held(&self, key: &str) -> Option<(String, Option<Duration>)> {
        let now = Instant::now();
        let entries = self.entries.lock();
        let (value, expires) = entries.get(key)?;
        match expires {
            None => Some((value.clone(), None)),
            Some(expires) if *expires > now => Some((value.clone(), Some(*expires - now))),
            Some(_) => None,
        }
    }

    /// Gives a shape a new time to live (`cacheDBWS.updateTTL`) : as [`Shapes::set`] counts it, for ever with `0`.
    pub fn update_ttl(&self, key: &str, ttl_seconds: i64) {
        let mut entries = self.entries.lock();
        if let Some(entry) = entries.get_mut(key) {
            entry.1 = end_of(ttl_seconds);
        }
    }

    /// Forgets the shapes under a pattern (`cacheDBWS.delPattern`) : the text before its first `*`.
    pub fn remove_prefix(&self, pattern: &str) {
        let prefix = pattern.replacen('*', "", 1);
        self.entries.lock().retain(|key, _| !key.starts_with(&prefix));
    }

    /// How many shapes are kept, and about what they take in memory (their keys, their texts, their entries).
    #[must_use]
    pub fn footprint(&self) -> (usize, usize) {
        let entries = self.entries.lock();
        let entry = std::mem::size_of::<(String, (String, Option<Instant>))>() + 16;
        let bytes = entries.iter().map(|(key, (value, _))| entry + key.len() + value.len()).sum();
        (entries.len(), bytes)
    }

    /// The shapes whose keys begin with `prefix` and which did not expire, in the order they came
    /// (`cacheDBWS.keysPattern`).
    #[must_use]
    pub fn with_prefix(&self, prefix: &str) -> Vec<(String, String)> {
        let now = Instant::now();
        let mut entries = self.entries.lock();
        entries.retain(|_, (_, expires)| expires.is_none_or(|expires| expires > now));
        entries
            .iter()
            .filter(|(key, _)| key.starts_with(prefix))
            .map(|(key, (value, _))| (key.clone(), value.clone()))
            .collect()
    }
}

/// Starts keeping the shapes : read from Redis now and every five minutes, and changed as the other processes say.
/// And the look at the processes which take clients : what one of them which was killed left in Redis is taken
/// out, by this server too when it is the one which comes back ([`watch`]).
pub fn start(app: &Arc<App>) {
    watch::start(app);
    keep_shapes(app);
}

/// Starts keeping the shapes in an agent. The code it runs tells clients too (`g.sys.system.emitEventWS`, the APIs
/// that code calls), and they are found by the shapes, as in a server : an agent without them told nobody. They are
/// read before the agent answers its first call, so a client which registered before the sandbox started is told.
pub async fn start_in_agent(app: &Arc<App>) {
    read_shapes(app).await;
    keep_shapes(app);
}

/// Keeps the shapes : changed as the other processes say, and read from Redis every five minutes and each time the
/// process listens again (what was said while it did not listen is not lost).
fn keep_shapes(app: &Arc<App>) {
    let state = Arc::downgrade(app);
    // Work of the process : it starts again after a panic, with the shapes read anew.
    crate::background::forever("the shapes of the conditions of web socket events", move || {
        let state = state.clone();
        async move {
            loop {
                let Some(app) = state.upgrade() else { return };
                let process = app.settings.identity.unique_process_id.clone();
                let own = own_shapes(&app);
                let subscribed = app.events.subscribe(&[SHAPES_CHANNEL]).await;
                // Read once the process listens : what is said meanwhile is heard.
                if subscribed.is_some() {
                    read_shapes(&app).await;
                }
                drop(app);
                if let Some(mut messages) = subscribed {
                    while let Some(message) = messages.next().await {
                        let Some(app) = state.upgrade() else { return };
                        let Ok(text) = message.get_payload::<String>() else { continue };
                        let Ok(Bson::Document(event)) = am_value::json::parse(&text) else { continue };
                        // What this process changed, it changed already.
                        if event.get_str("uniqueProcessId").ok() == Some(process.as_str()) {
                            continue;
                        }
                        let data = event.get_document("data").ok();
                        let text_of = |name: &str| {
                            data.and_then(|data| data.get(name)).map(am_value::js::value::to_text).unwrap_or_default()
                        };
                        #[expect(clippy::cast_possible_truncation, reason = "a number of seconds")]
                        let ttl = data
                            .and_then(|data| data.get("ttl"))
                            .and_then(am_value::js::value::as_number)
                            .map_or(0, |ttl| ttl as i64);
                        match event.get_str("type").unwrap_or_default() {
                            "REMOVE_KEYS_OF_PATTERN_WS" => {
                                app.ws_shapes.remove_prefix(event.get_str("pattern").unwrap_or_default());
                            }
                            "ADD_KEY_WS" if text_of("key").starts_with(&own) => {
                                app.ws_shapes.set(&text_of("key"), &text_of("value"), ttl);
                            }
                            "UPDATE_TTL_WS" => app.ws_shapes.update_ttl(&text_of("key"), ttl),
                            _ => {}
                        }
                    }
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    });
    crate::jobs::every(app, RESYNC, |app| async move {
        read_shapes(&app).await;
    });
}

/// What the shapes the process keeps begin with ([`registry::shapes`]). The agent of a sandbox keeps those of the
/// clients of its own account : it runs the code of that account only. Every other process keeps all of them.
fn own_shapes(app: &App) -> String {
    match &app.agent {
        Some(agent) if !agent.native => format!("{}:{}:", keys::CONDITIONS, agent.account),
        _ => String::new(),
    }
}

/// `syncWSClientKeysFromRedisToInternalCache` : every shape of Redis the process keeps, with the time it has left.
async fn read_shapes(app: &App) {
    for (key, shape, seconds) in registry::shapes(app, &own_shapes(app)).await {
        match seconds {
            // What Redis says of a key which never ends.
            -1 => app.ws_shapes.set(&key, &shape, 0),
            // Redis counts whole seconds : a key in its last second has none left, and is not kept (kept with `0`
            // it would stay for ever, and every call of its API would look for clients which are gone).
            seconds if seconds <= 0 => {}
            seconds => app.ws_shapes.set(&key, &shape, seconds),
        }
    }
}

/// How many batches of messages the tellings of the process write to sockets at the same time, for each thread of
/// it ([`Kept::publish`]).
const WRITTEN_PER_THREAD: usize = 2;

/// The batches written at the same time by every telling of the process : [`WRITTEN_PER_THREAD`] for each thread.
static WRITERS: std::sync::LazyLock<Arc<tokio::sync::Semaphore>> = std::sync::LazyLock::new(|| {
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    Arc::new(tokio::sync::Semaphore::new(threads.saturating_mul(WRITTEN_PER_THREAD).max(1)))
});

/// The clients as Redis and this process keep them.
struct Kept<'a> {
    app: &'a Arc<App>,
    /// The answer of an API of a table, whose clients are told what their own call would have been answered of it.
    answer: Option<crate::instance::heard::Answer<'a>>,
    /// The batches given to other tasks, waited for when the telling ends ([`notify::Store::written`]).
    writing: Mutex<Vec<tokio::task::JoinHandle<()>>>,
}

impl<'a> Kept<'a> {
    fn of(app: &'a Arc<App>) -> Self {
        Self { app, answer: None, writing: Mutex::default() }
    }

    /// The clients of the event of an API which answered `by` this call.
    fn of_call(app: &'a Arc<App>, event: &'a keys::Event, by: &'a By) -> Self {
        let answer = (event.kind == "INSTANCES")
            .then(|| crate::instance::heard::Answer::of(app, event, &by.api_path, by.person.as_deref()));
        Self { answer, ..Self::of(app) }
    }
}

/// Writes messages to the sockets of the clients of this process, and publishes the others on Redis.
async fn write(app: &Arc<App>, messages: Vec<(String, String)>) {
    // The clients which are connected to this process are told here, without a word to Redis : what is for them
    // is written to their sockets now. Redis carries the rest to the servers which hold them.
    let elsewhere = hub::told_here(app, messages);
    registry::publish(app, &elsewhere).await;
}

impl notify::Store for Kept<'_> {
    fn shapes(&self, prefix: &str) -> Vec<(String, String)> {
        self.app.ws_shapes.with_prefix(prefix)
    }

    fn clients<'a>(&'a self, prefixes: &'a [String]) -> BoxFuture<'a, Vec<Vec<(String, String)>>> {
        Box::pin(registry::clients(self.app, prefixes))
    }

    fn heard<'a>(&'a self, registered: &'a Document, rows: &'a [Bson]) -> BoxFuture<'a, crate::instance::heard::Heard> {
        Box::pin(async move {
            match &self.answer {
                Some(answer) => answer.heard_by(registered, rows).await,
                None => crate::instance::heard::Heard::All,
            }
        })
    }

    fn publish<'a>(&'a self, messages: Vec<(String, String)>) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            // A whole batch is one of many : it is written by another task, on another thread, while the next one
            // is made. Written by the task which tells, a broadcast to 500,000 clients took 10 seconds on one core
            // of eight. A batch which is not whole is the last one, or the only one : it is written here, as a
            // notification for a few clients always is.
            if messages.len() < notify::MOST_AT_ONCE {
                write(self.app, messages).await;
                return;
            }
            // The semaphore is never closed : room always comes.
            let Ok(room) = Arc::clone(&WRITERS).acquire_owned().await else { return };
            let app = Arc::clone(self.app);
            let writing = tokio::spawn(async move {
                write(&app, messages).await;
                drop(room);
            });
            self.writing.lock().push(writing);
        })
    }

    fn written<'a>(&'a self) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let writing = std::mem::take(&mut *self.writing.lock());
            for one in writing {
                // A batch whose task panicked is not written : the others are, and the telling ends.
                let _ = one.await;
            }
        })
    }
}

/// The clients of the web socket event of an API, to be told once the API answered (`triggerWSEvent`, for the
/// calls which arrived : not the ones API Maker makes itself), when the call worked ([`crate::response::worked`]) :
/// the Node.js backend told them of any call.
#[derive(Debug)]
pub struct Tell {
    user: String,
    event: keys::Event,
    by: By,
    /// The room it has to be told, once it waited for it ([`Tell::admitted`]) : held until its clients are told.
    room: Option<tokio::sync::OwnedSemaphorePermit>,
}

/// Whose call it was, for what its clients are told of the answer of an API of a table ([`crate::instance::heard`]).
#[derive(Debug, Clone, Default)]
struct By {
    /// The path of the account.
    api_path: String,
    /// The person whose rows alone the call reached.
    person: Option<String>,
}

impl Clone for Tell {
    /// The same clients, told for another answer : the room of this one is its own.
    fn clone(&self) -> Self {
        Self { user: self.user.clone(), event: self.event.clone(), by: self.by.clone(), room: None }
    }
}

impl Tell {
    /// The clients to tell of a request, when its API has a web socket event.
    #[must_use]
    pub fn of(am: &crate::request::Common) -> Option<Box<Self>> {
        if am.internals.is_internal_api_call {
            return None;
        }
        let event = am.code.ws_event.clone()?;
        let user = am.user.get("_id").map(am_value::js::value::to_text)?;
        let by = By {
            api_path: am.user.get_str("apiPath").unwrap_or_default().to_owned(),
            person: crate::instance::row_owner::person_of(am),
        };
        Some(Box::new(Self { user, event, by, room: None }))
    }

    /// Waits for room to tell them, before the answer is sent : while the answers before this one are still being
    /// told, a caller is answered as fast as its clients are told ([`Flow`]). An event nobody waits for needs none.
    pub async fn admitted(&mut self, app: &App) {
        if self.room.is_none() {
            self.room = app.ws_flow.admit(&flow_key(&self.user, &self.event)).await;
        }
    }

    /// Tells them, behind the answer.
    pub fn start(self, app: &Arc<App>, answer: Told) {
        let Self { user, event, by, room } = self;
        tell(app, user, event, by, answer, room);
    }
}

/// What an event is counted by ([`Flow`]) : the key every shape of its conditions begins with.
fn flow_key(user: &str, event: &keys::Event) -> String {
    keys::key(keys::CONDITIONS, user, event, "", "", "", "")
}

/// Tells the clients of the event of an API which was called, behind its answer (`triggerWSEvent`). The room it
/// was given is held until they are told.
fn tell(
    app: &Arc<App>,
    user: String,
    event: keys::Event,
    by: By,
    answer: Told,
    room: Option<tokio::sync::OwnedSemaphorePermit>,
) {
    let state = Arc::clone(app);
    let work = async move {
        let app = state;
        let answered = match &answer {
            Told::Envelope(envelope) => notify::Answered::Envelope(envelope),
            Told::Kept(text) => notify::Answered::Kept(text),
        };
        // The semaphore is never closed : a turn always comes.
        let _turn = TELLING.acquire().await;
        let clients = notify::trigger(&Kept::of_call(&app, &event, &by), &user, &event, answered).await;
        app.ws_flow.told(&flow_key(&user, &event), clients);
        drop(room);
    };
    app.background.spawn(work);
}

/// Tells the clients of an event now, and gives how many they were (`triggerWSEvent` awaited) : once the answers
/// before it are told ([`Flow`]).
pub(crate) async fn tell_now(app: &Arc<App>, user: &str, event: &keys::Event, envelope: &Document) -> usize {
    let key = flow_key(user, event);
    let _room = app.ws_flow.admit(&key).await;
    let _turn = TELLING.acquire().await;
    let clients = notify::trigger(&Kept::of(app), user, event, notify::Answered::Envelope(envelope)).await;
    app.ws_flow.told(&key, clients);
    clients
}

/// The answer an API gave, for the clients of its event.
#[derive(Debug, Clone)]
pub enum Told {
    /// The envelope of the answer.
    Envelope(Document),
    /// An answer which was kept, as its text.
    Kept(String),
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    #[test]
    fn shapes_are_kept_in_order_and_expire() {
        let shapes = Shapes::default();
        shapes.set("AM:important:ws:con:u:custom-api:a:1", "{}", 60);
        shapes.set("AM:important:ws:con:u:custom-api:b:1", "{}", 60);
        shapes.set("AM:important:ws:con:u:custom-api:ab:1", "{}", 60);
        shapes.set("AM:important:ws:con:u:custom-api:gone:1", "{}", -1);
        let found: Vec<String> =
            shapes.with_prefix("AM:important:ws:con:u:custom-api:a").into_iter().map(|(key, _)| key).collect();
        assert_eq!(found, ["AM:important:ws:con:u:custom-api:a:1", "AM:important:ws:con:u:custom-api:ab:1"]);
        assert!(shapes.with_prefix("AM:important:ws:con:u:custom-api:gone").is_empty(), "a time to live which ran out");
        shapes.remove_prefix("AM:important:ws:con:u:custom-api:a*");
        assert_eq!(shapes.with_prefix("AM:important:ws:con:").len(), 1);
    }

    #[test]
    fn a_shape_lives_as_long_as_it_is_kept_for() {
        let shapes = Shapes::default();
        // For ever with `0`, as the cache of the Node.js backend keeps what has no time to live.
        shapes.set("k:for-ever", "a", 0);
        shapes.set("k:an-hour", "b", 3600);
        assert_eq!(
            shapes.with_prefix("k:"),
            [("k:for-ever".to_owned(), "a".to_owned()), ("k:an-hour".to_owned(), "b".to_owned())]
        );
        // A shape which is set again keeps its place, and has its new value and its new time.
        shapes.set("k:for-ever", "c", 3600);
        assert_eq!(
            shapes.with_prefix("k:"),
            [("k:for-ever".to_owned(), "c".to_owned()), ("k:an-hour".to_owned(), "b".to_owned())]
        );
        // A new time to live : one which is over ends the shape, one of a key which is not there adds nothing.
        shapes.update_ttl("k:an-hour", -5);
        shapes.update_ttl("k:not-there", 60);
        assert_eq!(shapes.with_prefix("k:"), [("k:for-ever".to_owned(), "c".to_owned())]);
        shapes.update_ttl("k:for-ever", 60);
        assert_eq!(shapes.with_prefix("k:").len(), 1);
        // What ran out is gone for good : a longer time afterwards does not bring it back.
        shapes.set("k:short", "d", -1);
        assert!(shapes.with_prefix("k:short").is_empty());
        shapes.update_ttl("k:short", 3600);
        assert!(shapes.with_prefix("k:short").is_empty());
        // A pattern is what comes before its star ; without a star, every key which begins with it.
        shapes.set("other:1", "e", 0);
        shapes.remove_prefix("k:*");
        assert!(shapes.with_prefix("k:").is_empty());
        assert_eq!(shapes.with_prefix("").len(), 1);
        shapes.remove_prefix("other");
        assert!(shapes.with_prefix("").is_empty());
    }

    #[test]
    fn a_shape_is_held_with_the_time_it_has_left() {
        let shapes = Shapes::default();
        shapes.set("k:two-hours", "a", 7200);
        let (value, left) = shapes.held("k:two-hours").expect("held");
        assert_eq!(value, "a");
        let left = left.expect("a time to live");
        assert!(left <= Duration::from_secs(7200) && left > Duration::from_secs(7190), "{left:?}");
        // For ever has no end ; a key it has not, and one whose time ran out, hold nothing.
        shapes.set("k:for-ever", "c", 0);
        assert_eq!(shapes.held("k:for-ever"), Some(("c".to_owned(), None)));
        assert_eq!(shapes.held("k:not-there"), None);
        shapes.set("k:gone", "d", -1);
        assert_eq!(shapes.held("k:gone"), None);
    }

    #[test]
    fn the_oldest_shapes_go_when_there_are_too_many() {
        let shapes = Shapes::default();
        for at in 0..MOST_SHAPES {
            shapes.set(&format!("k:{at}"), "{}", 0);
        }
        assert_eq!(shapes.entries.lock().len(), MOST_SHAPES);
        // One which is known already takes the place of nobody.
        shapes.set("k:0", "again", 0);
        assert_eq!(shapes.entries.lock().len(), MOST_SHAPES);
        assert_eq!(shapes.with_prefix("k:0").first().map(|(_, value)| value.as_str()), Some("again"));
        // A new one takes the place of the oldest.
        shapes.set("k:new", "{}", 0);
        assert_eq!(shapes.entries.lock().len(), MOST_SHAPES);
        assert!(!shapes.entries.lock().contains_key("k:0"));
        assert!(shapes.entries.lock().contains_key("k:1") && shapes.entries.lock().contains_key("k:new"));
    }

    #[test]
    fn the_clients_of_an_api_are_told_for_the_calls_which_arrived() {
        let account = Arc::new(doc! { "_id": bson::oid::ObjectId::new(), "apiPath": "shop" });
        let event =
            keys::Event { kind: "CUSTOM_APIS".to_owned(), api_name: "getOrders".to_owned(), ..keys::Event::default() };
        // An API without an event tells nobody.
        let mut am = crate::request::Common::of_account(Arc::clone(&account));
        assert!(Tell::of(&am).is_none());
        am.code.ws_event = Some(event.clone());
        let tell = Tell::of(&am).expect("the clients are told");
        assert_eq!(tell.event, event);
        assert_eq!(tell.user, account.get_object_id("_id").expect("an id").to_hex());
        // A call API Maker makes itself (to fill a reference, to check a value) tells nobody.
        am.internals.is_internal_api_call = true;
        assert!(Tell::of(&am).is_none());
        // An account without an id has no clients.
        let mut nobody = crate::request::Common::of_account(Arc::new(doc! { "apiPath": "shop" }));
        nobody.code.ws_event = Some(event);
        assert!(Tell::of(&nobody).is_none());
    }

    #[tokio::test]
    async fn the_shapes_follow_what_the_other_processes_say_of_them() {
        let Some((app, _root)) = crate::testing::installation("ws_shapes").await else { return };
        // Keys of this test only : the Redis is the one of every test.
        let user = bson::oid::ObjectId::new().to_hex();
        let key = |name: &str| format!("AM:important:ws:con:{user}:custom-ws-event:{name}:1");
        // What Redis holds when the process starts is read.
        let kept = registry::Entry {
            key: format!("AM:important:ws:cli:{user}:custom-ws-event:kept:1:2:g:e"),
            value: "{}".to_owned(),
            listed: None,
            shape: Some((key("kept"), r#"{"condition":{"a":1}}"#.to_owned())),
        };
        assert!(registry::keep(&app, &[&kept], 60).await);
        start(&app);
        let shapes_of = |name: &str| app.ws_shapes.with_prefix(&key(name));
        let until = async |what: &str, holds: &dyn Fn() -> bool| {
            let started = Instant::now();
            while !holds() {
                assert!(started.elapsed() < Duration::from_secs(10), "not within ten seconds : {what}");
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        };
        until("the shapes of Redis are read", &|| shapes_of("kept").len() == 1).await;
        assert_eq!(shapes_of("kept"), [(key("kept"), r#"{"condition":{"a":1}}"#.to_owned())]);

        // Another process says what it adds, keeps alive and removes, in the words of the Node.js backend.
        let said = |kind: &str, process: &str, more: Document| {
            let mut event = doc! { "beType": "AM", "type": kind, "uniqueProcessId": process };
            event.extend(more);
            keys::js_json(&Bson::Document(event))
        };
        // The subscription takes a moment : the same word is said until it is heard.
        let added = said(
            "ADD_KEY_WS",
            "another-process",
            doc! { "data": { "key": key("added"), "value": r#"{"condition":{}}"#, "ttl": 60 } },
        );
        let started = Instant::now();
        while shapes_of("added").is_empty() {
            assert!(started.elapsed() < Duration::from_secs(10), "what another process adds is heard");
            app.events.publish(SHAPES_CHANNEL, &added).await;
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(shapes_of("added"), [(key("added"), r#"{"condition":{}}"#.to_owned())]);
        // What this process says itself, it did already : it is not done again.
        let own = app.settings.identity.unique_process_id.clone();
        app.events
            .publish(
                SHAPES_CHANNEL,
                &said("ADD_KEY_WS", &own, doc! { "data": { "key": key("own"), "value": "{}", "ttl": 60 } }),
            )
            .await;
        // A shape kept alive with a time which is over is gone ; what is no word of the shapes changes nothing.
        app.events
            .publish(
                SHAPES_CHANNEL,
                &said("UPDATE_TTL_WS", "another-process", doc! { "data": { "key": key("added"), "ttl": -1 } }),
            )
            .await;
        app.events.publish(SHAPES_CHANNEL, "no json").await;
        app.events.publish(SHAPES_CHANNEL, &said("SOMETHING_ELSE", "another-process", doc! {})).await;
        until("a shape whose time is over is gone", &|| shapes_of("added").is_empty()).await;
        assert!(shapes_of("own").is_empty());
        // The shapes of an event which was removed go with their pattern.
        app.events
            .publish(
                SHAPES_CHANNEL,
                &said("REMOVE_KEYS_OF_PATTERN_WS", "another-process", doc! { "pattern": format!("{}*", key("kept")) }),
            )
            .await;
        until("the shapes of a pattern are gone", &|| shapes_of("kept").is_empty()).await;
        registry::forget(&app, &[&kept]).await;
        crate::kv::remove(&app, &[key("kept").as_str()]).await;
        crate::testing::drop_database(&app).await;
    }

    #[tokio::test]
    async fn telling_the_clients_of_an_event_nobody_registered_for_asks_nothing() {
        // No shape is kept : neither Redis nor the database is asked, and the answer is told to nobody.
        let (app, _root) = crate::testing::app().await;
        let event = keys::Event {
            kind: "CUSTOM_WS_EVENTS".to_owned(),
            api_name: "orders".to_owned(),
            ..keys::Event::default()
        };
        assert_eq!(tell_now(&app, "608ea15e890e0c4d20101a4d", &event, &doc! { "data": { "a": 1 } }).await, 0);
        let tell = Tell { user: "608ea15e890e0c4d20101a4d".to_owned(), event, by: By::default(), room: None };
        tell.clone().start(&app, Told::Envelope(doc! { "data": [1, 2] }));
        tell.start(&app, Told::Kept(r#"{"data":[1,2]}"#.to_owned()));
        app.background.wait_for_all().await;
        let kept = Kept::of(&app);
        assert!(notify::Store::shapes(&kept, "AM:important:ws:con:").is_empty());
        // An event nobody waited for when it was told needs no room the next time : nothing waits for it.
        let event = keys::Event {
            kind: "CUSTOM_WS_EVENTS".to_owned(),
            api_name: "orders".to_owned(),
            ..keys::Event::default()
        };
        let key = flow_key("608ea15e890e0c4d20101a4d", &event);
        assert_eq!(key, "AM:important:ws:con:608ea15e890e0c4d20101a4d:custom-ws-event:orders");
        assert_eq!(app.ws_flow.weight(&key), None);
        let mut tell = Tell { user: "608ea15e890e0c4d20101a4d".to_owned(), event, by: By::default(), room: None };
        tell.admitted(&app).await;
        assert!(tell.room.is_none());
        assert_eq!(app.ws_flow.room(), app.ws_flow.most as usize);
    }

    #[test]
    fn an_event_counts_as_the_clients_it_had_the_last_time_it_was_told() {
        // A process of one thread tells sixteen thousand notifications at the same time, one of sixteen threads or
        // more sixteen times as many.
        assert!((TOLD_PER_THREAD..=TOLD_PER_THREAD * MOST_THREADS).contains(&Flow::default().most));
        let flow = Flow::of(2560);
        assert_eq!((flow.room(), flow.patience), (2560, ADMIT_PATIENCE));
        let key = "AM:important:ws:con:u:custom-ws-event:orders";
        // An event which was never told counts as one of the shares every answer counts as at the least.
        assert_eq!(flow.weight(key), Some(10));
        // One nobody waited for needs no room at all ; one with a few clients, a share ; one with many, as many.
        flow.told(key, 0);
        assert_eq!(flow.weight(key), None);
        flow.told(key, 3);
        assert_eq!(flow.weight(key), Some(10));
        flow.told(key, 500);
        assert_eq!(flow.weight(key), Some(500));
        // One with more clients than are told at the same time takes all the room : it is told alone.
        flow.told(key, 1_000_000);
        assert_eq!(flow.weight(key), Some(2560));
        flow.told(key, usize::MAX);
        assert_eq!(flow.weight(key), Some(2560));
        // Another event is counted by itself.
        assert_eq!(flow.weight("AM:important:ws:con:u:custom-ws-event:invoices"), Some(10));
        // No more events are remembered than there is room for : past it, they are all counted anew.
        for at in 0..MOST_WEIGHTS {
            flow.told(&format!("event-{at}"), 700);
        }
        assert!(flow.weights.lock().len() <= MOST_WEIGHTS);
        assert_eq!(flow.weight(&format!("event-{}", MOST_WEIGHTS - 1)), Some(700));
        assert_eq!(flow.weight(key), Some(10), "forgotten : a share, as an event which was never told");
        // A flow of nothing at all still tells.
        assert_eq!((Flow::of(0).most, Flow::of(0).weight("x")), (1, Some(1)));
    }

    #[tokio::test]
    async fn an_answer_waits_while_the_answers_before_it_are_told() {
        let mut flow = Flow::of(1000);
        flow.patience = Duration::from_millis(300);
        let flow = Arc::new(flow);
        flow.told("many", 600);
        flow.told("few", 2);
        flow.told("nobody", 0);
        // The first answer for many clients has room.
        let first = flow.admit("many").await.expect("room");
        assert_eq!(flow.room(), 400);
        // An event nobody waits for needs none, whatever is being told ; one with few clients takes a share.
        assert!(flow.admit("nobody").await.is_none());
        let few = flow.admit("few").await.expect("room");
        assert_eq!(flow.room(), 400 - 1000 / MOST_TELLS as usize);
        drop(few);
        // The next answer for many clients waits until the first is told.
        let waiting = {
            let flow = Arc::clone(&flow);
            tokio::spawn(async move { flow.admit("many").await })
        };
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!waiting.is_finished(), "it waits for the answer before it");
        drop(first);
        let second = tokio::time::timeout(Duration::from_secs(5), waiting)
            .await
            .expect("it has room once the first is told")
            .expect("it waited")
            .expect("room");
        assert_eq!(flow.room(), 400);
        // One which waits in vain is told all the same, without room : the caller is answered.
        let started = Instant::now();
        assert!(flow.admit("many").await.is_none());
        assert!(started.elapsed() >= Duration::from_millis(300));
        assert!(flow.said.lock().is_some(), "the process said so");
        drop(second);
        assert_eq!(flow.room(), 1000);
    }

    #[tokio::test]
    async fn the_room_of_an_answer_is_held_until_its_clients_are_told() {
        let (app, _root) = crate::testing::app().await;
        let event = keys::Event {
            kind: "CUSTOM_WS_EVENTS".to_owned(),
            api_name: "orders".to_owned(),
            ..keys::Event::default()
        };
        let user = "608ea15e890e0c4d20101a4d";
        let most = app.ws_flow.most as usize;
        // An event which was told to many clients the last time (more than the share every answer counts as) : its
        // next answer takes room for as many.
        let many = 3 * (app.ws_flow.most / MOST_TELLS) as usize;
        app.ws_flow.told(&flow_key(user, &event), many);
        let mut tell = Tell { user: user.to_owned(), event: event.clone(), by: By::default(), room: None };
        tell.admitted(&app).await;
        tell.admitted(&app).await;
        assert_eq!(app.ws_flow.room(), most - many, "room is taken once");
        // A copy of it is another answer, with no room yet ; an answer which is never sent gives its room back.
        assert!(tell.clone().room.is_none());
        drop(tell);
        assert_eq!(app.ws_flow.room(), most);
        // Told, it gives the room back, and the event is counted with the clients it has now : none.
        let mut tell = Tell { user: user.to_owned(), event: event.clone(), by: By::default(), room: None };
        tell.admitted(&app).await;
        assert_eq!(app.ws_flow.room(), most - many);
        tell.start(&app, Told::Envelope(doc! { "data": { "a": 1 } }));
        app.background.wait_for_all().await;
        assert_eq!((app.ws_flow.room(), app.ws_flow.weight(&flow_key(user, &event))), (most, None));
        // So does a call which tells them itself.
        app.ws_flow.told(&flow_key(user, &event), many);
        assert_eq!(tell_now(&app, user, &event, &doc! { "data": { "a": 1 } }).await, 0);
        assert_eq!((app.ws_flow.room(), app.ws_flow.weight(&flow_key(user, &event))), (most, None));
    }
}
