//! The oldest sandboxes of an account on every server of an installation (`x-am-run-in-sandbox`).
//!
//! A request which asks for one of the `N` oldest sandboxes of its account (`x-am-run-in-sandbox: N`) has its code
//! run in one of them, on whichever server of the installation that sandbox is : with `1` every request meets the same
//! runner, and the same `g.shared`, whichever server took the request (`getRedisKeyToRunCodeInSandbox` and
//! `runByRedis` of the Node.js backend).
//!
//! - Every server says on the Redis of the installation which of its sandboxes take runs, by their pools (the account
//!   and its environment : the language and the runtime, the group of separate sandboxes),
//!   and since when ([`REGISTRY`]). It says it again when that changed, at every [`servers::BEAT`], and only while
//!   the installation has more than one server.
//! - A request which asks for the oldest sandboxes reads what the other servers which are there said of its pool, and
//!   adds the sandboxes of this server as they are : the `N` oldest of them all, by when they started, take its runs in
//!   turn. A sandbox of this server runs it here, among the oldest of this server
//!   ([`am_sandbox::Account::among_oldest`]) ; one of another server has it handed to that server on its channel
//!   ([`CHANNEL`]), which runs it among its own oldest and sends back what the code left. A server alone asks Redis
//!   nothing for it, and nothing at all is asked without the header.
//! - The server a run is handed to takes it first ([`HANDED`], once) and says so : a run nobody takes in
//!   [`TAKE_PATIENCE`] (its server stopped, or did not hear it) is taken back and runs here. No run runs twice.
//! - What is handed to no other server : code on the machine of the server (`runOnNativeProcess`), a request with
//!   files (they are on this machine), the runs of test cases (their mocks and their coverage are of this process).

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use am_value::js::value::as_number;
use bson::{Bson, Document, doc};

use crate::agent::MADE_OF;
use crate::app::{App, collection};
use crate::cache::MadeOf;
use crate::code::CodeToRun;
use crate::consts::status;
use crate::error::Thrown;
use crate::servers::{self, Server};

/// What a server says of its sandboxes, under its id : a hash of `process` (the process which says it) and, by the
/// key of each pool, its sandboxes which take runs, the oldest first (`port:since,port:since`, `since` in milliseconds
/// since 1970). It goes on its own a while after its server stopped saying it.
pub const REGISTRY: &str = "AM:important:sandboxes:";
/// How long what a server says of its sandboxes stays after it said it last.
const REGISTRY_SECONDS: u64 = 30;
/// The channel of a server, under its id : the runs handed to it, and the answers of the runs it handed on.
pub const CHANNEL: &str = "AM:run-in-sandbox:";
/// Who took a run handed on, under the id of the run : the server it was handed to, or the one which handed it.
pub const HANDED: &str = "AM:temp:handed:";
/// How long who took a run is kept.
const HANDED_MS: u64 = 60_000;
/// How long the server a run is handed to may take to take it.
pub const TAKE_PATIENCE: Duration = Duration::from_secs(3);
/// How long, beyond the time of its code, the answer of a run handed on is waited for : its sandbox may start first.
const ANSWER_MARGIN: Duration = Duration::from_secs(2 * 60);
/// How long a request waits for what the other servers said of their sandboxes : it runs here after that.
const READ_PATIENCE: Duration = Duration::from_secs(2);
/// The most a run handed on weighs : a larger one runs here, Redis does not carry it to the other server.
const MOST_BYTES: usize = 8 * 1024 * 1024;
/// What a run handed on said when its server did not answer in time (`runByRedis` of the Node.js backend).
const NO_ANSWER: &str = "Request timeout while getting specific sandbox.";

/// The key what a server says of its sandboxes is kept under.
#[must_use]
pub fn registry_key(server: &str) -> String {
    format!("{REGISTRY}{server}")
}

/// The channel of a server.
#[must_use]
pub fn channel_of(server: &str) -> String {
    format!("{CHANNEL}{server}")
}

/// What a server knows of the oldest sandboxes of its installation : the other servers which are there, what it said of
/// its own sandboxes, the runs it handed on and waits for.
#[derive(Default)]
pub struct Oldest {
    /// The other servers which are there, and when that was looked at.
    others: parking_lot::RwLock<(Vec<Server>, Option<Instant>)>,
    /// What this server said of its sandboxes last, by pool. `None` while it says nothing.
    said: parking_lot::Mutex<Option<HashMap<String, String>>>,
    /// The runs this server handed to others, waiting for what those say, by their ids.
    waiting: parking_lot::Mutex<HashMap<String, tokio::sync::mpsc::Sender<Document>>>,
    /// Whether this server listens on its channel : nothing it hands on could be answered otherwise.
    listening: AtomicBool,
    /// The turn of the next run among the oldest sandboxes.
    turn: AtomicUsize,
    /// What this server says of its sandboxes is being written.
    saying: AtomicBool,
}

impl std::fmt::Debug for Oldest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Oldest")
            .field("others", &self.others.read().0.len())
            .field("waiting", &self.waiting.lock().len())
            .field("listening", &self.listening.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

/// The other servers of the installation which are there, as this server looked last : none when it did not look
/// lately (it has no Redis, or Redis does not answer).
fn others(app: &App) -> Vec<Server> {
    let others = app.oldest.others.read();
    match others.1 {
        Some(at) if at.elapsed() < servers::GONE_AFTER => others.0.clone(),
        _ => Vec::new(),
    }
}

/// Starts what this server does for the oldest sandboxes of the installation : it looks at the other servers every
/// [`servers::BEAT`], and says its own sandboxes while it is not alone ; it listens to the runs handed to it. The agent
/// of a sandbox has no sandboxes : nothing is started for it.
pub fn start(app: &Arc<App>) {
    if app.agent.is_some() {
        return;
    }
    let state = Arc::downgrade(app);
    crate::background::forever("what this server says of its sandboxes", move || {
        let state = state.clone();
        async move {
            let mut every = tokio::time::interval(servers::BEAT);
            every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                every.tick().await;
                let Some(app) = state.upgrade() else { return };
                look(&app).await;
            }
        }
    });
    listen(app);
}

/// Looks at the other servers which are there, with what each says it is (its process) : a server which did not say it
/// yet is left out. Says the sandboxes of this server while it is not alone, else takes back what it said. A server
/// alone asks Redis one thing.
pub(crate) async fn look(app: &App) {
    let ids: Vec<String> = servers::live_ids(app).await.into_iter().filter(|id| *id != app.server.id).collect();
    let others: Vec<Server> = if ids.is_empty() {
        Vec::new()
    } else {
        let mut described = servers::described(app, &ids).await;
        ids.iter().filter_map(|id| described.remove(id)).collect()
    };
    let alone = others.is_empty();
    *app.oldest.others.write() = (others, Some(Instant::now()));
    if alone {
        silent(app).await;
    } else {
        say(app).await;
    }
}

/// Clears a flag once the work it marks is over, however it ends.
struct Flag<'a>(&'a AtomicBool);

impl Drop for Flag<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Says on Redis which sandboxes of this server take runs, when that changed since it said it last, or when what it
/// said is gone (Redis started again) ; keeps it a while longer otherwise. One write at a time : one which is going on
/// is not waited for.
pub(crate) async fn say(app: &App) {
    if app.oldest.saying.swap(true, Ordering::AcqRel) {
        return;
    }
    let _saying = Flag(&app.oldest.saying);
    let now: HashMap<String, String> =
        app.sandboxes.taking_runs().into_iter().map(|(pool, taking)| (pool, written(&taking))).collect();
    let Some(mut connection) = app.events.connection().await else { return };
    let key = registry_key(&app.server.id);
    if app.oldest.said.lock().as_ref() == Some(&now) {
        let kept: redis::RedisResult<i64> =
            redis::cmd("EXPIRE").arg(&key).arg(REGISTRY_SECONDS).query_async(&mut connection).await;
        if matches!(kept, Ok(1)) {
            return;
        }
    }
    let mut all = redis::cmd("HSET");
    all.arg(&key).arg("process").arg(&app.server.process);
    for (pool, sandboxes) in &now {
        all.arg(pool).arg(sandboxes);
    }
    let mut pipe = redis::pipe();
    pipe.atomic().cmd("DEL").arg(&key).ignore().add_command(all).ignore();
    pipe.cmd("EXPIRE").arg(&key).arg(REGISTRY_SECONDS).ignore();
    let done: redis::RedisResult<()> = pipe.query_async(&mut connection).await;
    match done {
        Ok(()) => *app.oldest.said.lock() = Some(now),
        Err(error) => tracing::warn!(%error, "this server could not say its sandboxes on Redis"),
    }
}

/// This server is alone : what it said of its sandboxes goes.
async fn silent(app: &App) {
    if app.oldest.said.lock().take().is_none() {
        return;
    }
    let Some(mut connection) = app.events.connection().await else { return };
    let _: redis::RedisResult<i64> =
        redis::cmd("DEL").arg(registry_key(&app.server.id)).query_async(&mut connection).await;
}

/// A run which asked for the oldest sandboxes ran here : when its pool has sandboxes this server did not say yet (one
/// started for it), the other servers are told now, not at the next beat.
pub(crate) fn ran_here(app: &Arc<App>, account: &am_sandbox::Account) {
    if others(app).is_empty() {
        return;
    }
    let now = written(&app.sandboxes.taking_runs_of(account));
    let said = app.oldest.said.lock().as_ref().and_then(|said| said.get(&account.pool_key()).cloned());
    if said.unwrap_or_default() == now {
        return;
    }
    let app = Arc::clone(app);
    tokio::spawn(async move { say(&app).await });
}

/// Milliseconds since 1970.
fn millis_of(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

/// The sandboxes of a pool as a server says them : `port:since` of each, the oldest first.
fn written(taking: &[am_sandbox::Taking]) -> String {
    taking.iter().map(|one| format!("{}:{}", one.port, millis_of(one.since))).collect::<Vec<String>>().join(",")
}

/// A sandbox of a pool, on a server of the installation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Registered {
    /// The id of its server.
    pub(crate) server: String,
    /// The port of its server it answers on.
    pub(crate) port: u16,
    /// When it started, in milliseconds since 1970, by the clock of its server.
    pub(crate) since: i64,
}

/// The sandboxes a server said of a pool ([`written`]) : what is no sandbox is left out.
fn read(server: &str, text: &str) -> Vec<Registered> {
    text.split(',')
        .filter_map(|one| {
            let (port, since) = one.split_once(':')?;
            Some(Registered {
                server: server.to_owned(),
                port: port.trim().parse().ok()?,
                since: since.trim().parse().ok().filter(|since| *since > 0)?,
            })
        })
        .collect()
}

/// Which server a run goes to : one of the `asked` oldest sandboxes of a pool, in turn, and how many of them that
/// server has (it runs the run among that many of its own oldest). `None` without a sandbox anywhere. Two sandboxes
/// which started at the same moment are told apart by their servers, then their ports : every server sorts them the
/// same way.
pub(crate) fn choose(mut all: Vec<Registered>, asked: usize, turn: usize) -> Option<(String, usize)> {
    all.sort_by(|left, right| (left.since, &left.server, left.port).cmp(&(right.since, &right.server, right.port)));
    all.truncate(asked.max(1));
    if all.is_empty() {
        return None;
    }
    let picked = &all[turn % all.len()];
    let count = all.iter().filter(|one| one.server == picked.server).count();
    Some((picked.server.clone(), count))
}

/// Where the code of a request which asks for one of the oldest sandboxes of its account runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Where {
    /// Here, among this many of the oldest sandboxes of the account on this server ; `None` : as the request asks.
    Here(Option<usize>),
    /// On another server, among this many of its oldest sandboxes of the account.
    There(Server, usize),
}

/// Where the code of a request which asks for one of the `asked` oldest sandboxes of its account runs : among the
/// oldest of every server which is there. Here when this server is alone, without asking Redis.
pub(crate) async fn place_of(app: &App, account: &am_sandbox::Account, asked: usize) -> Where {
    let others = others(app);
    if others.is_empty() {
        return Where::Here(None);
    }
    let Some(mut connection) = app.events.connection().await else { return Where::Here(None) };
    let pool = account.pool_key();
    let mut pipe = redis::pipe();
    for server in &others {
        pipe.cmd("HMGET").arg(registry_key(&server.id)).arg("process").arg(&pool);
    }
    let said = tokio::time::timeout(READ_PATIENCE, pipe.query_async::<Vec<Vec<Option<String>>>>(&mut connection)).await;
    let Ok(Ok(said)) = said else { return Where::Here(None) };
    let mut all: Vec<Registered> = app
        .sandboxes
        .taking_runs_of(account)
        .iter()
        .map(|one| Registered { server: app.server.id.clone(), port: one.port, since: millis_of(one.since) })
        .collect();
    for (server, said) in others.iter().zip(said) {
        let mut said = said.into_iter();
        let (process, sandboxes) = (said.next().flatten(), said.next().flatten());
        // What the process of a server said before it started again is not there any more.
        if server.process.is_empty() || process.as_deref() != Some(server.process.as_str()) {
            continue;
        }
        all.extend(sandboxes.iter().flat_map(|sandboxes| read(&server.id, sandboxes)));
    }
    let turn = app.oldest.turn.fetch_add(1, Ordering::Relaxed);
    match choose(all, asked, turn) {
        None => Where::Here(None),
        Some((server, count)) if server == app.server.id => Where::Here(Some(count)),
        Some((server, count)) => match others.into_iter().find(|other| other.id == server) {
            Some(server) => Where::There(server, count),
            None => Where::Here(None),
        },
    }
}

/// Pieces of code of a request, which another server is to run.
pub(crate) struct Handing<'a> {
    /// The category of the code (`CUSTOM_APIS`).
    pub(crate) category: &'a str,
    /// The account of the code.
    pub(crate) user: &'a Document,
    /// The pieces, which run in one place.
    pub(crate) codes: &'a [CodeToRun],
    /// `g.req`, whole.
    pub(crate) req: &'a Document,
    /// `g.res`.
    pub(crate) res: &'a Document,
    /// The code sees the values as they are ([`crate::code::Exchange::as_is`]).
    pub(crate) as_is: bool,
    /// Nobody keeps what the code logs ([`crate::code::Exchange::quiet`]).
    pub(crate) quiet: bool,
    /// The answers the code runs for ([`crate::code::Exchange::for_answers`]).
    pub(crate) for_answers: Option<&'a str>,
    /// What the code reads is noted there ([`crate::code::Exchange::made_of`]).
    pub(crate) made_of: Option<&'a MadeOf>,
    /// The number of the request the code runs for, when `req` does not say it ([`crate::code::Exchange::for_request`]).
    pub(crate) for_request: Option<u64>,
    /// The time of the code.
    pub(crate) timeout_ms: u64,
}

/// What the code a server ran for another one left.
#[derive(Debug, Default)]
pub(crate) struct Answered {
    /// `g.req`, whole.
    pub(crate) req: Document,
    /// `g.res`.
    pub(crate) res: Document,
    /// How long the run waited for its sandbox there.
    pub(crate) waited_ms: u64,
    /// What it threw.
    pub(crate) thrown: Option<Thrown>,
}

/// A run handed to another server, waited for for as long as this value lives.
struct Waiting<'a> {
    oldest: &'a Oldest,
    id: String,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.oldest.waiting.lock().remove(&self.id);
    }
}

/// Hands pieces of code to `server`, which runs them among its `count` oldest sandboxes of their account, and waits for
/// what the code left. `None` when nothing was handed (the run can not be carried, nobody listens on the channel of the
/// server) or the server did not take the run in [`TAKE_PATIENCE`] and it was taken back : it runs here then.
pub(crate) async fn relay(app: &App, server: &Server, count: usize, handing: &Handing<'_>) -> Option<Answered> {
    if !app.oldest.listening.load(Ordering::Acquire) {
        return None;
    }
    let id = uuid::Uuid::new_v4().simple().to_string();
    let mut message = doc! {
        "kind": "run",
        "id": &id,
        "to": &server.process,
        "from": &app.server.id,
        "fromProcess": &app.server.process,
        "count": i64::try_from(count).unwrap_or(1),
        "category": handing.category,
        "user": handing.user.get_object_id("_id").map(|id| id.to_hex()).unwrap_or_default(),
        "codes": written_codes(handing.codes),
        "req": handing.req.clone(),
        "res": handing.res.clone(),
        "asIs": handing.as_is,
        "quiet": handing.quiet,
        "timeoutMs": i64::try_from(handing.timeout_ms).unwrap_or(i64::MAX),
    };
    if let Some(ids) = handing.for_answers {
        message.insert("forAnswers", ids);
    }
    if let Some(made_of) = handing.made_of {
        message.insert(MADE_OF, made_of.told());
    }
    if let Some(number) = handing.for_request {
        crate::agent::tell_request(&mut message, number);
    }
    let bytes = message.to_vec().ok().filter(|bytes| bytes.len() <= MOST_BYTES)?;
    let (sender, mut answers) = tokio::sync::mpsc::channel(2);
    app.oldest.waiting.lock().insert(id.clone(), sender);
    let _waiting = Waiting { oldest: &app.oldest, id: id.clone() };
    let mut connection = app.events.connection().await?;
    let heard: redis::RedisResult<i64> =
        redis::cmd("PUBLISH").arg(channel_of(&server.id)).arg(bytes).query_async(&mut connection).await;
    // Nobody heard it : nothing was handed.
    if !matches!(heard, Ok(listeners) if listeners > 0) {
        return None;
    }
    let mut first = match tokio::time::timeout(TAKE_PATIENCE, answers.recv()).await {
        Ok(Some(answer)) => Some(answer),
        // Not taken in time : taken back, unless the server took it meanwhile (its word is on its way then).
        _ => {
            if take(app, &id).await == Some(true) {
                tracing::warn!(server = %server.id, "a server did not take a run of the oldest sandboxes in time : it runs here");
                return None;
            }
            None
        }
    };
    let code_time = Duration::from_millis(handing.timeout_ms.max(1));
    let deadline = tokio::time::Instant::now() + code_time + ANSWER_MARGIN;
    loop {
        let answer = match first.take() {
            Some(answer) => answer,
            None => match tokio::time::timeout_at(deadline, answers.recv()).await {
                Ok(Some(answer)) => answer,
                _ => break,
            },
        };
        if answer.get_str("kind").ok() == Some("done") {
            if let Some(made_of) = handing.made_of {
                made_of.note_elsewhere(answer.get(MADE_OF).unwrap_or(&Bson::Null));
            }
            return Some(answered(answer));
        }
    }
    tracing::warn!(server = %server.id, "a server which took a run of the oldest sandboxes did not answer in time");
    if let Some(made_of) = handing.made_of {
        made_of.note_unknown();
    }
    Some(Answered {
        req: handing.req.clone(),
        res: handing.res.clone(),
        waited_ms: 0,
        thrown: Some(Thrown::Errors(vec![doc! { "code": status::INTERNAL_SERVER_ERROR, "message": NO_ANSWER }])),
    })
}

/// What a server which ran a run handed on said.
fn answered(mut answer: Document) -> Answered {
    let mut part = |name: &str| match answer.remove(name) {
        Some(Bson::Document(part)) => part,
        _ => Document::new(),
    };
    let (req, res) = (part("req"), part("res"));
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "milliseconds a run waited")]
    let waited_ms = answer.get("waitedMs").and_then(as_number).map_or(0, |waited| waited.max(0.0) as u64);
    let thrown = match answer.remove("thrown") {
        Some(Bson::Document(thrown)) => Some(crate::agent::read_thrown(thrown)),
        _ => None,
    };
    Answered { req, res, waited_ms, thrown }
}

/// Takes a run handed on, for this server : `Some(true)` when it is the first who does, `Some(false)` when the run was
/// taken already, `None` when Redis does not say.
async fn take(app: &App, id: &str) -> Option<bool> {
    let mut connection = app.events.connection().await?;
    let set: redis::RedisResult<Option<String>> = redis::cmd("SET")
        .arg(format!("{HANDED}{id}"))
        .arg(&app.server.id)
        .arg("NX")
        .arg("PX")
        .arg(HANDED_MS)
        .query_async(&mut connection)
        .await;
    set.ok().map(|set| set.is_some())
}

/// The pieces of code of a run handed on : each as the agent of a sandbox hands it to its server.
fn written_codes(codes: &[CodeToRun]) -> Vec<Bson> {
    codes.iter().map(|piece| Bson::Document(crate::agent::written_code(piece))).collect()
}

/// A piece of code of a run handed to this server.
fn read_code(told: &Document) -> CodeToRun {
    crate::agent::read_code(told)
}

/// Listens to the channel of this server for as long as the process runs : the runs other servers hand to it, and the
/// answers of the runs it handed on.
fn listen(app: &Arc<App>) {
    use futures_util::StreamExt as _;

    let state = Arc::downgrade(app);
    crate::background::forever("the runs of the oldest sandboxes handed to this server", move || {
        let state = state.clone();
        async move {
            loop {
                let Some(app) = state.upgrade() else { return };
                let channel = channel_of(&app.server.id);
                let subscribed = app.events.subscribe(&[channel.as_str()]).await;
                app.oldest.listening.store(subscribed.is_some(), Ordering::Release);
                drop(app);
                if let Some(mut messages) = subscribed {
                    while let Some(message) = messages.next().await {
                        let Some(app) = state.upgrade() else { return };
                        heard(&app, message.get_payload_bytes());
                    }
                }
                let Some(app) = state.upgrade() else { return };
                app.oldest.listening.store(false, Ordering::Release);
                drop(app);
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    });
}

/// What this server heard on its channel. A process of the server which started again answers nothing for the one
/// before it : each message names the process it is for.
fn heard(app: &Arc<App>, bytes: &[u8]) {
    let Ok(message) = Document::from_reader(bytes) else { return };
    if message.get_str("to").ok() != Some(app.server.process.as_str()) {
        return;
    }
    match message.get_str("kind") {
        Ok("run") => {
            let app = Arc::clone(app);
            tokio::spawn(async move { run_handed(&app, message).await });
        }
        Ok("taken" | "done") => {
            let id = message.get_str("id").unwrap_or_default();
            let waiting = app.oldest.waiting.lock().get(id).cloned();
            if let Some(waiting) = waiting {
                let _ = waiting.try_send(message);
            }
        }
        _ => {}
    }
}

/// Runs a run another server handed to this one, once it took it, and tells that server what the code left.
async fn run_handed(app: &Arc<App>, mut asked: Document) {
    let text = |asked: &Document, name: &str| asked.get_str(name).unwrap_or_default().to_owned();
    let (id, from, to) = (text(&asked, "id"), text(&asked, "from"), text(&asked, "fromProcess"));
    if id.is_empty() || from.is_empty() {
        return;
    }
    // The server which handed it may have taken it back.
    if take(app, &id).await != Some(true) {
        return;
    }
    tell(app, &from, doc! { "kind": "taken", "id": &id, "to": &to }).await;
    let mut answer = ran(app, &mut asked).await;
    answer.insert("kind", "done");
    answer.insert("id", &id);
    answer.insert("to", &to);
    tell(app, &from, answer).await;
}

/// Sends a message on the channel of a server.
async fn tell(app: &App, server: &str, message: Document) {
    let bytes = match message.to_vec() {
        Ok(bytes) => bytes,
        Err(error) => {
            tracing::warn!(%error, "what the code of a run handed on left could not be written");
            let id = message.get_str("id").unwrap_or_default();
            let to = message.get_str("to").unwrap_or_default();
            let thrown = crate::agent::written_thrown(Thrown::exception("What the code left could not be sent back."));
            let Ok(bytes) = doc! { "kind": "done", "id": id, "to": to, "thrown": thrown }.to_vec() else { return };
            bytes
        }
    };
    let Some(mut connection) = app.events.connection().await else { return };
    let sent: redis::RedisResult<i64> =
        redis::cmd("PUBLISH").arg(channel_of(server)).arg(bytes).query_async(&mut connection).await;
    if let Err(error) = sent {
        tracing::warn!(%error, server, "the answer of a run handed on was not sent");
    }
}

/// Runs the pieces of code of a run handed on, here, among the oldest sandboxes of their account on this server, and
/// says what they left (as [`crate::agent`] answers the pieces an agent could not run).
async fn ran(app: &Arc<App>, asked: &mut Document) -> Document {
    let mut exchange = crate::agent::exchange_of(asked);
    let thrown = async {
        let user = bson::oid::ObjectId::parse_str(asked.get_str("user").unwrap_or_default())
            .map_err(|_| Thrown::exception("The account of the code is not named."))?;
        let user = app.find_one(collection::USERS, doc! { "_id": user }).await?;
        let user = user.ok_or_else(|| Thrown::exception("The account of the code is not there any more."))?;
        let codes: Vec<CodeToRun> = asked
            .get_array("codes")
            .map(|codes| codes.iter().filter_map(Bson::as_document).map(read_code).collect())
            .unwrap_or_default();
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "small counts and milliseconds")]
        let (count, timeout_ms) = (
            asked.get("count").and_then(as_number).map_or(1, |count| count.max(1.0) as usize),
            asked.get("timeoutMs").and_then(as_number).map_or(1, |timeout| timeout.max(1.0) as u64),
        );
        let category = asked.get_str("category").unwrap_or_default();
        crate::code::run_handed(app, category, &user, &codes, &mut exchange, timeout_ms, count).await
    }
    .await
    .err();
    let mut answered = doc! {
        "req": std::mem::take(&mut exchange.req),
        "res": std::mem::take(&mut exchange.res),
        "waitedMs": i64::try_from(exchange.waited_ms).unwrap_or(i64::MAX),
    };
    if let Some(thrown) = thrown {
        answered.insert("thrown", crate::agent::written_thrown(thrown));
    }
    if let Some(made_of) = &exchange.made_of {
        answered.insert(MADE_OF, made_of.noted());
    }
    answered
}

#[cfg(test)]
#[path = "oldest_tests.rs"]
mod tests;
