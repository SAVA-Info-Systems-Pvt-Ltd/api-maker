//! The schedulers of the accounts, run on their clocks.
//!
//! Every scheduler runs on one server of the installation, and the schedulers are spread evenly over the servers
//! which are there (`crate::servers`) : each scheduler belongs on the server rendezvous hashing picks for it
//! ([`owner_of`]). Every server works that out by itself from the same list of servers, so they agree without
//! asking each other, and when a server comes or goes only the schedulers of that server move. A server takes a
//! scheduler with a key of its own on Redis (`AM:important:scheduler:<id>`, the id of the server, set only when
//! no server holds it, kept alive while the server runs it) : a scheduler never runs on two servers at once,
//! also while the servers do not agree for a moment.
//!
//! A server looks at what it should run when it starts, every few seconds, and at once when a scheduler changed
//! (`SCHEDULER_UPDATED`) : it starts the schedulers which belong on it, stops the ones which do not any more, and
//! starts again the ones which changed ([`plan`]). The schedulers of a server which went away are taken over once
//! its keys expired, within twenty seconds.
//!
//! A scheduler which runs on every server ([`RunOn`]) is held by no key : every server starts it, and says on Redis
//! every few seconds that it runs it ([`EVERYWHERE_PREFIX`]), for the panel. At each moment every server runs it once,
//! or once in each runner of the sandbox of its language ([`am_sandbox::Sandboxes::every_runner`]) : the most work done
//! at once. Each run is told where it is among the runs of its moment (`g.req.scheduler`, [`Share`]) : the servers
//! number the runs the same way, server after server in the order of their ids, so that the runs can share the work ;
//! what one run only may do, a run takes the lock of (`g.sys.system.getLock`, [`crate::code_locks`]).
//!
//! A run is the code of the scheduler in the sandbox of its account (`SCHEDULERS`), with `g.req.params.apiPath`;
//! its start and its end are noted for the panel of the scheduler (`crate::sites::schedulers`) with the server
//! which ran it, and a run which succeeded is written to the logs as the profile of the account says.

use std::sync::Arc;
use std::time::Duration;

use bson::{Bson, Document, doc};
use futures_util::StreamExt as _;

use am_sandbox::Code;
use am_value::js::value::{is_truthy, to_text};

use super::clock::{Clock, now_millis};
use crate::FastMap;
use crate::app::{App, collection};
use crate::code::{CodeToRun, Exchange};
use crate::consts::{ApiCategory, header};
use crate::error::Thrown;
use crate::sites::generic;
use crate::sites::models::Model;

/// The key which says which server runs a scheduler : the id of that server (`keyPrefixScheduler`).
pub(crate) const OWNER_PREFIX: &str = "AM:important:scheduler";
/// How long the key of a scheduler lives without being renewed : four looks of the server which holds it.
const OWNER_SECONDS: u64 = 20;
/// How often a server looks at what it should run.
const LOOK_EVERY: Duration = Duration::from_secs(5);
/// The channel a scheduler which changed is told on.
const UPDATED: &str = "SCHEDULER_UPDATED";
/// The recent runs of a scheduler, and the ones in progress (`SchedulerRunsUtils`).
const RUNS_PREFIX: &str = "AM:important:scheduler-runs";
const RUNS_NOW_PREFIX: &str = "AM:important:scheduler-runs-now";
/// The servers which run a scheduler of every server : a hash of their ids, by when each said it last (milliseconds
/// since 1970). A server says it at every look, and is taken for gone once it did not say it for [`OWNER_SECONDS`].
pub(crate) const EVERYWHERE_PREFIX: &str = "AM:important:scheduler-servers";
/// The runs kept per scheduler : a scheduler which runs in every runner starts many at each moment.
const KEEP_RUNS: i64 = 100;
const KEEP_RUNS_SECONDS: u64 = 30 * 24 * 60 * 60;
const IN_PROGRESS_GRACE_MS: u64 = 60_000;
const ERROR_LENGTH: usize = 300;

/// Takes the key of a scheduler for a server, when no server holds it or the server holds it already : 1 when the
/// server holds it now.
const CLAIM: &str = r#"local held = redis.call("get", KEYS[1])
if held == false then redis.call("set", KEYS[1], ARGV[1], "EX", ARGV[2]) return 1 end
if held == ARGV[1] then redis.call("expire", KEYS[1], ARGV[2]) return 1 end
return 0"#;
/// Keeps the key of a scheduler alive while the server holds it : 1 when it does.
const RENEW: &str =
    r#"if redis.call("get", KEYS[1]) == ARGV[1] then return redis.call("expire", KEYS[1], ARGV[2]) else return 0 end"#;
/// Gives the key of a scheduler back, when the server holds it.
const RELEASE: &str =
    r#"if redis.call("get", KEYS[1]) == ARGV[1] then return redis.call("del", KEYS[1]) else return 0 end"#;

/// The schedulers this server runs, by their ids.
#[derive(Debug, Default)]
pub struct Running {
    started: parking_lot::Mutex<FastMap<String, Started>>,
    /// Wakes the server to look at what it should run now, not at its next look. A wake while it looks is kept for
    /// after the look.
    look_now: Arc<tokio::sync::Notify>,
}

/// A scheduler which runs here : what it was when it was started, and its clocks.
#[derive(Debug)]
struct Started {
    scheduler: Arc<Document>,
    /// What the scheduler was made of when it started ([`version_of`]) : another value means it changed.
    version: u64,
    /// It runs on every server : no key holds it.
    everywhere: bool,
    /// Held : the clocks stop when they are dropped.
    #[expect(dead_code, reason = "held for its drop : the clocks stop with it")]
    clocks: Vec<Clock>,
}

impl Running {
    /// The ids of the schedulers which run here.
    #[must_use]
    pub fn ids(&self) -> Vec<String> {
        self.started.lock().keys().cloned().collect()
    }

    /// The scheduler of an id, as it was started, when it runs here.
    fn scheduler(&self, id: &str) -> Option<Arc<Document>> {
        self.started.lock().get(id).map(|started| Arc::clone(&started.scheduler))
    }

    /// What each scheduler which runs here was made of when it started, by its id : the ones which run on every server,
    /// or the ones which run on one.
    fn versions(&self, everywhere: bool) -> FastMap<String, u64> {
        self.started
            .lock()
            .iter()
            .filter(|(_, started)| started.everywhere == everywhere)
            .map(|(id, started)| (id.clone(), started.version))
            .collect()
    }

    /// Asks the server to look at what it should run now.
    pub fn look_now(&self) {
        self.look_now.notify_one();
    }
}

/// Where a scheduler runs (`runOn`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunOn {
    /// Each run happens once, on the server of the installation the scheduler belongs on ([`owner_of`]).
    OneServer,
    /// Each run happens on every server, once on each.
    EveryServer,
    /// Each run happens on every server, once in each runner of the sandbox of its language : as many runs as the
    /// server has processor cores. Code which runs on the machine of the server has one runner : once per server.
    EveryRunner,
}

/// What `runOn` of a scheduler may say.
pub const RUN_ON: [&str; 3] = ["ONE_SERVER", "EVERY_SERVER", "EVERY_RUNNER"];

impl RunOn {
    /// Where a scheduler runs : on one server when it says nothing (the schedulers saved before they could say it).
    #[must_use]
    pub fn of(scheduler: &Document) -> Self {
        match scheduler.get_str("runOn").unwrap_or_default() {
            "EVERY_SERVER" => Self::EveryServer,
            "EVERY_RUNNER" => Self::EveryRunner,
            _ => Self::OneServer,
        }
    }

    /// Its name, as a scheduler says it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::OneServer => RUN_ON[0],
            Self::EveryServer => RUN_ON[1],
            Self::EveryRunner => RUN_ON[2],
        }
    }

    /// Every server runs the scheduler.
    #[must_use]
    pub fn everywhere(self) -> bool {
        self != Self::OneServer
    }
}

/// Where a run is among the runs of its moment (`g.req.scheduler`) : what lets the runs share the work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Share {
    /// This server among the servers which run the scheduler, from 0.
    pub server_index: usize,
    /// How many servers run it.
    pub servers: usize,
    /// The runner of the run on its server, from 0.
    pub runner_index: usize,
    /// How many runs its server starts.
    pub runners: usize,
    /// The run among all the runs of the moment, from 0.
    pub worker: usize,
    /// How many runs the moment has, on all the servers.
    pub workers: usize,
}

/// The shares of the `here` runs this server (`me`) starts at a moment. `starts` says how many runs each server which
/// runs the scheduler starts, by its id : this one among them (it is added with `here` when it is not). The runs are
/// numbered server after server in the order of their ids, so every server finds the same numbers. A server which
/// starts fewer runs than it says (a runner which did not open) leaves a hole : the numbers of the others stay.
#[must_use]
pub fn shares(me: &str, starts: &[(String, usize)], here: usize) -> Vec<Share> {
    let mut servers = starts.to_vec();
    if !servers.iter().any(|(id, _)| id == me) {
        servers.push((me.to_owned(), here));
    }
    servers.sort();
    let server_index = servers.iter().position(|(id, _)| id == me).unwrap_or_default();
    let before: usize = servers[..server_index].iter().map(|(_, count)| count).sum();
    let workers: usize = servers.iter().map(|(_, count)| count).sum();
    (0..here)
        .map(|runner_index| Share {
            server_index,
            servers: servers.len(),
            runner_index,
            runners: here,
            worker: before + runner_index,
            workers: workers.max(before + here),
        })
        .collect()
}

/// The server a scheduler belongs on among `servers` (rendezvous hashing) : the one whose pair with the scheduler
/// weighs most. Every server finds the same one from the same list, whatever its order, and a server which comes
/// or goes takes or leaves only its own share. `None` without servers.
#[must_use]
pub fn owner_of<'a>(scheduler: &str, servers: &'a [String]) -> Option<&'a str> {
    servers.iter().map(String::as_str).max_by_key(|server| (weight(scheduler, server), *server))
}

/// The weight of a pair of a scheduler and a server : FNV-1a over both, mixed (`splitmix64`) so that ids which
/// differ in one letter weigh far apart.
fn weight(scheduler: &str, server: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in scheduler.bytes().chain(std::iter::once(0)).chain(server.bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash = (hash ^ (hash >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    hash = (hash ^ (hash >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    hash ^ (hash >> 31)
}

/// What a server does about the schedulers ([`plan`]).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Schedulers which belong on this server and do not run here : started, once the server holds their keys.
    pub start: Vec<String>,
    /// Schedulers which run here and do not belong on this server any more (another server, switched off,
    /// removed) : stopped, and their keys given back.
    pub stop: Vec<String>,
    /// Schedulers which run here and changed : started again.
    pub restart: Vec<String>,
}

/// What this server (`me`) does : `wanted` are the schedulers which run somewhere, with what each is made of,
/// `servers` the servers which are there, `running` what runs here, with what each was made of when it started.
/// Every list of the plan is sorted.
#[must_use]
pub fn plan(wanted: &FastMap<String, u64>, me: &str, servers: &[String], running: &FastMap<String, u64>) -> Plan {
    let mut plan = Plan::default();
    for (id, version) in wanted {
        if owner_of(id, servers) != Some(me) {
            continue;
        }
        match running.get(id) {
            None => plan.start.push(id.clone()),
            Some(started) if started != version => plan.restart.push(id.clone()),
            Some(_) => {}
        }
    }
    for id in running.keys() {
        if !wanted.contains_key(id) || owner_of(id, servers) != Some(me) {
            plan.stop.push(id.clone());
        }
    }
    plan.start.sort_unstable();
    plan.stop.sort_unstable();
    plan.restart.sort_unstable();
    plan
}

/// What this server does about the schedulers which run on every server : `wanted` are the ones which run, with what
/// each is made of, `running` the ones which run here. Every server runs each of them : the ones which do not run here
/// start, the ones which changed start again, the ones which run no more stop. Every list of the plan is sorted.
#[must_use]
pub fn plan_everywhere(wanted: &FastMap<String, u64>, running: &FastMap<String, u64>) -> Plan {
    let mut plan = Plan::default();
    for (id, version) in wanted {
        match running.get(id) {
            None => plan.start.push(id.clone()),
            Some(started) if started != version => plan.restart.push(id.clone()),
            Some(_) => {}
        }
    }
    plan.stop = running.keys().filter(|id| !wanted.contains_key(*id)).cloned().collect();
    plan.start.sort_unstable();
    plan.stop.sort_unstable();
    plan.restart.sort_unstable();
    plan
}

/// What a scheduler is made of, as one number : another number after any change of the scheduler that matters to
/// its runs (its intervals, its code, where it runs, its timeout, its name, its account).
#[must_use]
pub fn version_of(scheduler: &Document) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for field in [
        "user",
        "name",
        "intervalArr",
        "schedulerCodeJS",
        "runOnNativeProcess",
        "schedulerTimeoutInMinutes",
        "language",
        "codeLanguage",
        "runOn",
    ] {
        let text = scheduler.get(field).map(am_value::json::to_string).unwrap_or_default();
        for byte in field.bytes().chain(std::iter::once(0)).chain(text.bytes()).chain(std::iter::once(0)) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash
}

/// Starts the work of the schedulers for as long as the process runs : what this server should run is looked at
/// now, every few seconds, and when a scheduler changed.
pub fn start(app: &Arc<App>) {
    listen_for_changes(app);
    let state = Arc::downgrade(app);
    crate::background::forever("the look at the schedulers", move || {
        let state = state.clone();
        async move {
            loop {
                let Some(app) = state.upgrade() else { return };
                look(&app).await;
                let wake = Arc::clone(&app.schedulers.look_now);
                drop(app);
                tokio::select! {
                    () = tokio::time::sleep(LOOK_EVERY) => {}
                    () = wake.notified() => {}
                }
            }
        }
    });
}

/// The key which says which server runs a scheduler (`getSchedulerKeyFromId`).
#[must_use]
pub fn owner_key(id: &str) -> String {
    format!("{OWNER_PREFIX}:{id}")
}

/// A scheduler changed (`SCHEDULER_UPDATED`) : every server looks at once at what it should run.
fn listen_for_changes(app: &Arc<App>) {
    let state = Arc::downgrade(app);
    crate::background::forever("the news of schedulers which changed", move || {
        let state = state.clone();
        async move {
            loop {
                let Some(app) = state.upgrade() else { return };
                let subscribed = app.events.subscribe(&[UPDATED]).await;
                drop(app);
                if let Some(mut messages) = subscribed {
                    while messages.next().await.is_some() {
                        let Some(app) = state.upgrade() else { return };
                        app.schedulers.look_now();
                    }
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    });
}

/// A scheduler was saved : this server looks at once at what it should run (`schedulerAdded`, `schedulerUpdated`).
/// The others are told on `SCHEDULER_UPDATED`.
pub(crate) fn pick_up_soon(app: &Arc<App>) {
    app.schedulers.look_now();
}

/// One look : what runs here is put in line with what belongs on this server.
async fn look(app: &Arc<App>) {
    let servers = crate::servers::live_ids(app).await;
    let wanted = match schedulers_in_use(app).await {
        Ok(wanted) => wanted,
        Err(error) => {
            tracing::warn!(?error, "the schedulers could not be read");
            return;
        }
    };
    // The schedulers of one server are spread over the servers ; every server runs the ones of every server.
    let versions = |everywhere: bool| -> FastMap<String, u64> {
        wanted
            .iter()
            .filter(|(_, scheduler)| RunOn::of(scheduler).everywhere() == everywhere)
            .map(|(id, scheduler)| (id.clone(), version_of(scheduler)))
            .collect()
    };
    let plan = plan(&versions(false), &app.server.id, &servers, &app.schedulers.versions(false));
    let everywhere = plan_everywhere(&versions(true), &app.schedulers.versions(true));
    // A scheduler which changed where it runs stops as what it was, and starts as what it is.
    for id in &plan.stop {
        stop(app, id).await;
    }
    for id in &everywhere.stop {
        stop_everywhere(app, id).await;
    }
    for id in plan.restart.iter().chain(&everywhere.restart) {
        if let Some(scheduler) = wanted.get(id) {
            // The key of a scheduler of one server stays this server's : only the clocks are made anew.
            add(app, (**scheduler).clone(), version_of(scheduler));
        }
    }
    for id in &plan.start {
        let Some(scheduler) = wanted.get(id) else { continue };
        if Keys::of(app).claim(id).await {
            add(app, (**scheduler).clone(), version_of(scheduler));
        }
    }
    for id in &everywhere.start {
        if let Some(scheduler) = wanted.get(id) {
            add(app, (**scheduler).clone(), version_of(scheduler));
        }
    }
    // This server says which schedulers of every server it runs.
    let here: Vec<String> = app.schedulers.versions(true).into_keys().collect();
    say_everywhere(app, &here).await;
    // What runs here is kept as this server's; one whose key another server holds now stops here.
    let held: Vec<String> = app.schedulers.versions(false).into_keys().collect();
    let lost = Keys::of(app).renew(&held).await;
    for id in lost {
        let removed = app.schedulers.started.lock().remove(&id);
        if let Some(removed) = removed {
            tracing::info!(
                "Scheduler Stop : {} (another server runs it now)",
                removed.scheduler.get("name").map(to_text).unwrap_or_default()
            );
        }
    }
}

/// The schedulers which run somewhere, by their ids : switched on, of an administrator which is there. A scheduler
/// of an account which is not there any more is switched off, one of a developer is marked as such : neither runs.
async fn schedulers_in_use(app: &App) -> Result<FastMap<String, Arc<Document>>, Thrown> {
    let filter =
        doc! { "isActive": true, "active": true, "isDevUserItem": { "$ne": true }, "user": { "$exists": true } };
    let found = app.find(collection::SCHEDULERS, filter).await?;
    let mut wanted = FastMap::default();
    for scheduler in found.iter() {
        let id = scheduler.get("_id").map(to_text).unwrap_or_default();
        let user = scheduler.get("user").cloned().unwrap_or(Bson::Null);
        let filter = generic::cast_filter(Model::Users, &doc! { "_id": user, "active": true })?;
        match app.find_one(collection::USERS, filter).await? {
            None => {
                set(app, &Bson::String(id.clone()), doc! { "isActive": false }).await?;
                let name = scheduler.get("name").map(to_text).unwrap_or_default();
                tracing::error!("Unable to find user for scheduler : {name}. Marked it as inactive.");
            }
            Some(user) if user.get_str("userType").ok() != Some("ADMIN") => {
                // The schedulers of developers do not run.
                set(app, &Bson::String(id.clone()), doc! { "isDevUserItem": true }).await?;
            }
            Some(_) => {
                wanted.insert(id, Arc::clone(scheduler));
            }
        }
    }
    Ok(wanted)
}

/// Stops a scheduler which runs here (`stopSchedulerFromId`) : its clocks, and its key, so that the server it
/// belongs on now takes it at once.
async fn stop(app: &App, id: &str) {
    let removed = app.schedulers.started.lock().remove(id);
    if let Some(removed) = removed {
        tracing::info!("Scheduler Stop : {}", removed.scheduler.get("name").map(to_text).unwrap_or_default());
    }
    Keys::of(app).release(id).await;
}

/// Stops a scheduler of every server which runs here : its clocks, and what says that this server runs it.
async fn stop_everywhere(app: &App, id: &str) {
    let removed = app.schedulers.started.lock().remove(id);
    if let Some(removed) = removed {
        tracing::info!("Scheduler Stop : {}", removed.scheduler.get("name").map(to_text).unwrap_or_default());
    }
    left_everywhere(app, std::slice::from_ref(&id.to_owned())).await;
}

/// The key which says which servers run a scheduler of every server.
#[must_use]
pub fn everywhere_key(id: &str) -> String {
    format!("{EVERYWHERE_PREFIX}:{id}")
}

/// This server says that it runs these schedulers of every server : for the panel, which lists the servers of each.
async fn say_everywhere(app: &App, ids: &[String]) {
    if ids.is_empty() {
        return;
    }
    let Some(mut connection) = app.events.connection().await else { return };
    let now = now_millis();
    let mut pipe = redis::pipe();
    for id in ids {
        let key = everywhere_key(id);
        pipe.cmd("HSET").arg(&key).arg(&app.server.id).arg(now).ignore();
        pipe.cmd("EXPIRE").arg(&key).arg(OWNER_SECONDS).ignore();
    }
    let _: redis::RedisResult<()> = pipe.query_async(&mut connection).await;
}

/// This server runs these schedulers of every server no more.
async fn left_everywhere(app: &App, ids: &[String]) {
    if ids.is_empty() {
        return;
    }
    let Some(mut connection) = app.events.connection().await else { return };
    let mut pipe = redis::pipe();
    for id in ids {
        pipe.cmd("HDEL").arg(everywhere_key(id)).arg(&app.server.id).ignore();
    }
    let _: redis::RedisResult<()> = pipe.query_async(&mut connection).await;
}

/// The servers which run a scheduler of every server now, by their ids, sorted : the ones which said so lately.
pub async fn everywhere_servers(app: &App, id: &str) -> Vec<String> {
    let now = now_millis();
    let fresh = i64::try_from(OWNER_SECONDS * 1000).unwrap_or(i64::MAX);
    let mut servers: Vec<String> = crate::kv::fields(app, &everywhere_key(id))
        .await
        .into_iter()
        .filter(|(_, said)| said.parse::<i64>().is_ok_and(|said| now - said <= fresh))
        .map(|(server, _)| server)
        .collect();
    servers.sort_unstable();
    servers
}

/// The keys of the schedulers on the Redis of the installation, as one server holds them.
#[derive(Debug, Clone, Copy)]
pub struct Keys<'a> {
    /// The Redis of the installation.
    pub redis: &'a crate::events::Publisher,
    /// The id of the server.
    pub server: &'a str,
}

impl<'a> Keys<'a> {
    /// The keys as this server of `app` holds them.
    #[must_use]
    pub fn of(app: &'a App) -> Self {
        Self { redis: &app.events, server: &app.server.id }
    }

    /// Takes the key of a scheduler for the server. `false` when another server holds it, or Redis does not answer.
    pub async fn claim(self, id: &str) -> bool {
        let Some(mut connection) = self.redis.connection().await else { return false };
        let claimed: redis::RedisResult<i64> = redis::cmd("EVAL")
            .arg(CLAIM)
            .arg(1)
            .arg(owner_key(id))
            .arg(self.server)
            .arg(OWNER_SECONDS)
            .query_async(&mut connection)
            .await;
        matches!(claimed, Ok(1))
    }

    /// Keeps the keys of schedulers the server runs alive. Gives the ones another server holds now : a key which
    /// expired meanwhile is taken again. Without Redis nothing is taken for lost : the server goes on with what it
    /// runs.
    pub async fn renew(self, ids: &[String]) -> Vec<String> {
        if ids.is_empty() {
            return Vec::new();
        }
        let Some(mut connection) = self.redis.connection().await else { return Vec::new() };
        let mut pipe = redis::pipe();
        for id in ids {
            pipe.cmd("EVAL").arg(RENEW).arg(1).arg(owner_key(id)).arg(self.server).arg(OWNER_SECONDS);
        }
        let renewed: redis::RedisResult<Vec<i64>> = pipe.query_async(&mut connection).await;
        let Ok(renewed) = renewed else { return Vec::new() };
        let mut lost = Vec::new();
        let mut expired = Vec::new();
        for (id, kept) in ids.iter().zip(renewed) {
            if kept == 1 {
                continue;
            }
            // Not held : expired while Redis was away (taken again), or held by another server (lost).
            if self.claim(id).await {
                expired.push(id.as_str());
            } else {
                lost.push(id.clone());
            }
        }
        if !expired.is_empty() {
            tracing::info!(schedulers = ?expired, "the keys of schedulers which run here had expired : taken again");
        }
        lost
    }

    /// Gives the key of a scheduler back, when the server holds it.
    pub async fn release(self, id: &str) {
        let Some(mut connection) = self.redis.connection().await else { return };
        let _: redis::RedisResult<i64> = redis::cmd("EVAL")
            .arg(RELEASE)
            .arg(1)
            .arg(owner_key(id))
            .arg(self.server)
            .query_async(&mut connection)
            .await;
    }
}

/// Gives back the keys of every scheduler which runs here : the process stops, the other servers take them at once.
/// The schedulers of every server are said not to run here any more.
pub async fn release_all(app: &App) {
    let (one, every): (Vec<String>, Vec<String>) =
        (app.schedulers.versions(false).into_keys().collect(), app.schedulers.versions(true).into_keys().collect());
    app.schedulers.started.lock().clear();
    for id in one {
        Keys::of(app).release(&id).await;
    }
    left_everywhere(app, &every).await;
}

/// Which server runs each scheduler of `ids` : the id of the server, by the id of the scheduler. A scheduler which
/// runs nowhere is left out.
pub async fn owners(app: &App, ids: &[String]) -> FastMap<String, String> {
    let keys: Vec<String> = ids.iter().map(|id| owner_key(id)).collect();
    let held = crate::kv::values(app, &keys).await;
    ids.iter()
        .zip(held)
        .filter_map(|(id, server)| server.filter(|server| !server.is_empty()).map(|server| (id.clone(), server)))
        .collect()
}

/// Sets fields of a scheduler (`MR.updateOne`).
async fn set(app: &App, id: &Bson, values: Document) -> Result<(), Thrown> {
    let filter = generic::cast_filter(Model::Schedulers, &doc! { "_id": id.clone() })?;
    generic::documents(app, Model::Schedulers)
        .await
        .update_one(filter, doc! { "$set": values })
        .await
        .map_err(crate::engine::mongo::exception)?;
    generic::written(app, Model::Schedulers).await;
    Ok(())
}

/// Starts a scheduler here (`addScheduler`) : a clock per interval in use. A scheduler which runs here already is
/// started anew : the clocks of the start before stop.
fn add(app: &Arc<App>, scheduler: Document, version: u64) {
    let id = scheduler.get("_id").map(to_text).unwrap_or_default();
    let name = scheduler.get("name").map(to_text).unwrap_or_default();
    let mut clocks = Vec::new();
    let intervals = scheduler.get_array("intervalArr").map(Vec::as_slice).unwrap_or_default();
    for interval in intervals.iter().filter_map(Bson::as_document) {
        // An interval switched off in the form does not fire : only `false` says so.
        if matches!(interval.get("active"), Some(Bson::Boolean(false))) {
            continue;
        }
        let expression = if interval.get_str("timeInterval").ok() == Some("CUSTOM") {
            interval.get("customInterval").map(to_text).unwrap_or_default()
        } else {
            interval.get("timeInterval").map(to_text).unwrap_or_default()
        };
        let zone = interval.get("timeZone").filter(|zone| is_truthy(zone)).map(to_text).unwrap_or_default();
        let state = Arc::downgrade(app);
        let (fired_id, fired_expression, fired_zone) =
            (id.clone(), expression.clone(), interval.get("timeZone").cloned());
        let started = Clock::start(&expression, &zone, move |moment| {
            let (state, id, expression, zone) =
                (state.clone(), fired_id.clone(), fired_expression.clone(), fired_zone.clone());
            async move {
                if let Some(app) = state.upgrade() {
                    fire(&app, &id, &expression, zone, moment).await;
                }
            }
        });
        match started {
            Ok(clock) => clocks.push(clock),
            // An interval the package does not take is left out; the others run.
            Err(error) => {
                tracing::error!(%error, scheduler = %name, expression, "an interval of a scheduler can not run");
            }
        }
    }
    let count = clocks.len();
    let everywhere = RunOn::of(&scheduler).everywhere();
    let previous = app
        .schedulers
        .started
        .lock()
        .insert(id.clone(), Started { scheduler: Arc::new(scheduler), version, everywhere, clocks });
    let again = previous.is_some();
    drop(previous);
    if again {
        tracing::info!("Scheduler Restart : {id} {name}, intervals: {count}");
    } else {
        tracing::info!("Scheduler Start : {id} {name}, intervals: {count}");
    }
}

/// One moment of a scheduler of a test, which has no clock.
#[cfg(test)]
pub(crate) async fn fire_now(app: &Arc<App>, scheduler: Document) {
    let id = scheduler.get("_id").map(to_text).unwrap_or_default();
    add(app, scheduler, 0);
    fire(app, &id, "* * * * *", None, now_millis()).await;
    app.schedulers.started.lock().remove(&id);
}

/// One moment of a scheduler, on the clock of one of its intervals (`moment` : the time it was for) : one run, or one
/// run in each runner of the sandbox of its language ([`RunOn`]).
async fn fire(app: &Arc<App>, id: &str, expression: &str, zone: Option<Bson>, moment: i64) {
    let Some(scheduler) = app.schedulers.scheduler(id) else { return };
    let run_on = RunOn::of(&scheduler);
    let user_id = scheduler.get("user").cloned().unwrap_or(Bson::Null);
    let user = match generic::cast_filter(Model::Users, &doc! { "_id": user_id.clone() }) {
        Ok(filter) => app.find_one(collection::USERS, filter).await.ok().flatten(),
        Err(_) => None,
    };
    let Some(user) = user else {
        tracing::warn!("⚠️ Admin user not found with id '{}'. Scheduler stopped.", to_text(&user_id));
        if run_on.everywhere() {
            stop_everywhere(app, id).await;
        } else {
            stop(app, id).await;
        }
        return;
    };
    let code = code_of(&scheduler, &user_id);
    // `((schedulerTimeoutInMinutes || 0) * 60 * 1000) || DEFAULT_UNDICI_TIMEOUT` : on a runner of this machine too.
    let timeout_ms = crate::code::Timed::Scheduler.timeout_ms(app, &scheduler);
    let fired = Fired { app, id, scheduler: &scheduler, user: &user, expression, zone, moment, run_on, timeout_ms };
    let runners = if run_on == RunOn::EveryRunner {
        match crate::code::runners_of_every_run(app, &user, &code, timeout_ms).await {
            Ok(runners) => runners,
            // The sandbox could not be made ready : a run which failed says why.
            Err(thrown) => {
                fired.failed(&thrown).await;
                return;
            }
        }
    } else {
        None
    };
    let Some(runners) = runners else {
        // One run on this server : a scheduler of one server, of every server, or of every runner on the machine of
        // the server (one runner).
        let starts = starts_of(app, run_on, |_| 1).await;
        if let Some(share) = shares(&app.server.id, &starts, 1).first().copied() {
            fired.run(&code, None, share).await;
        }
        return;
    };
    // Every server starts as many runs as its sandboxes have runners : its processor cores.
    let starts = starts_of(app, run_on, |server| usize::try_from(server.threads).unwrap_or(1).max(1)).await;
    let shares = shares(&app.server.id, &starts, runners.len());
    futures_util::future::join_all(
        runners.iter().zip(shares).map(|(runner, share)| fired.run(&code, Some(runner), share)),
    )
    .await;
}

/// How many runs each server which runs a scheduler starts at a moment, by its id : this server alone for a scheduler
/// of one server, every server which is there for a scheduler of every server (`each` : how many runs a server starts).
async fn starts_of(app: &App, run_on: RunOn, each: impl Fn(&crate::servers::Server) -> usize) -> Vec<(String, usize)> {
    if !run_on.everywhere() {
        return vec![(app.server.id.clone(), 1)];
    }
    crate::servers::live(app).await.iter().map(|server| (server.id.clone(), each(server))).collect()
}

/// The code of a scheduler, as it runs (`SCHEDULERS`).
fn code_of(scheduler: &Document, user: &Bson) -> CodeToRun {
    let text = scheduler.get_str("schedulerCodeJS").unwrap_or_default().to_owned();
    let hash = scheduler.get_str("schedulerCodeJSHash").ok().filter(|hash| !hash.is_empty()).map(str::to_owned);
    let hash = hash.unwrap_or_else(|| crate::code::hash_code(&format!("{}{text}", to_text(user))));
    CodeToRun {
        code: Code {
            api_category: ApiCategory::Schedulers.name().to_owned(),
            code: text.into(),
            hash: Some(hash),
            source_map: None,
            kind: None,
            name: None,
            source_file: None,
            do_not_return_on_output: false,
        },
        native: scheduler.get("runOnNativeProcess").cloned().unwrap_or(Bson::Undefined),
        language: crate::code::language_of(scheduler),
        runtime: crate::code::runtime_of(scheduler),
        separate: None,
    }
}

/// A count, as a number of the request.
fn whole(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

/// A moment of a scheduler which fired : what each of its runs is made with.
struct Fired<'a> {
    app: &'a Arc<App>,
    id: &'a str,
    scheduler: &'a Document,
    user: &'a Document,
    expression: &'a str,
    zone: Option<Bson>,
    moment: i64,
    run_on: RunOn,
    timeout_ms: u64,
}

impl Fired<'_> {
    /// What the panel of the scheduler is told of a run : when it started, the interval, the server which runs it, the
    /// moment it is for, and the runner of a scheduler which runs in every runner.
    fn noted(&self, request_id: &str, started: i64, share: Option<Share>) -> Document {
        let mut run_info = doc! { "startedAt": started, "cron": self.expression };
        if let Some(zone) = self.zone.clone().filter(|zone| !matches!(zone, Bson::Undefined)) {
            run_info.insert("timeZone", zone);
        }
        run_info.insert("server", self.app.server.address.clone());
        run_info.insert("serverId", self.app.server.id.clone());
        run_info.insert("serverName", self.app.server.name.clone());
        run_info.insert("requestId", request_id);
        run_info.insert("firedAt", self.moment);
        if self.run_on.everywhere() {
            run_info.insert("runOn", self.run_on.name());
        }
        if let Some(share) = share.filter(|_| self.run_on == RunOn::EveryRunner) {
            run_info.insert("runnerIndex", whole(share.runner_index));
            run_info.insert("runners", whole(share.runners));
        }
        run_info
    }

    /// One run : in `runner` when it is one of the runners which run the scheduler once each, else where its code runs.
    async fn run(&self, code: &CodeToRun, runner: Option<&am_sandbox::Fresh>, share: Share) {
        let (app, id, user) = (self.app, self.id, self.user);
        let name = self.scheduler.get("name").map(to_text).unwrap_or_default();
        let request_id = uuid::Uuid::new_v4().to_string();
        let user_id = user.get("_id").cloned().unwrap_or(Bson::Null);
        let api_path = user.get("apiPath").cloned().unwrap_or(Bson::Undefined);
        let mut headers = Document::new();
        headers.insert(header::REQUEST_ID, request_id.clone());
        // Where the run is among the runs of its moment, on every server alike.
        let scheduler = doc! {
            "name": &name,
            "runOn": self.run_on.name(),
            "firedAt": self.moment,
            "worker": whole(share.worker),
            "workers": whole(share.workers),
            "serverId": &app.server.id,
            "serverName": &app.server.name,
            "serverIndex": whole(share.server_index),
            "servers": whole(share.servers),
            "runnerIndex": whole(share.runner_index),
            "runners": whole(share.runners),
        };
        let req = doc! {
            "body": {},
            "params": { "apiPath": api_path.clone() },
            "query": {},
            "headers": headers.clone(),
            "requestId": &request_id,
            "schedulerName": &name,
            "schedulerLabel": &name,
            "scheduler": scheduler,
        };
        let started = now_millis();
        let run_info = self.noted(&request_id, started, Some(share));
        run_started(app, id, &run_info, self.timeout_ms).await;

        let mut exchange =
            Exchange { req, res: Document::new(), waited_ms: 0, as_is: false, quiet: false, ..Exchange::default() };
        let category = ApiCategory::Schedulers.name();
        app.cycles.hold(&request_id);
        let ran = match runner {
            Some(runner) => {
                crate::code::run_in_fresh(app, category, user, code, &mut exchange, self.timeout_ms, runner).await
            }
            None => {
                crate::code::run(app, category, user, std::slice::from_ref(code), &mut exchange, self.timeout_ms).await
            }
        };
        let waited = i64::try_from(exchange.waited_ms).unwrap_or(i64::MAX);
        let duration = (now_millis() - started - waited).max(0);
        let mut finished = run_info.clone();
        finished.insert("durationMS", duration);
        app.cycles.release(&request_id);
        app.request_is_over(crate::request::Sender::number_of(&request_id));
        if let Err(thrown) = ran {
            finished.insert("success", false);
            finished.insert("errorMessage", error_message(&thrown));
            run_finished(app, id, &finished, &request_id).await;
            tracing::warn!(scheduler = %name, error = ?thrown, "Scheduler name: {name}");
            return;
        }
        finished.insert("success", true);
        run_finished(app, id, &finished, &request_id).await;

        // `getSuccessObject(output, totalCount, logs, meta, warnings)`, its logs taken out for the logs of the run.
        let res = &exchange.res;
        let mut envelope = doc! { "success": true, "statusCode": 200 };
        envelope.insert(
            "data",
            match res.get("output") {
                None | Some(Bson::Undefined) => Bson::Null,
                Some(output) => output.clone(),
            },
        );
        if let Some(total) = res.get("totalCount").filter(|total| !matches!(total, Bson::Null | Bson::Undefined)) {
            envelope.insert("totalCount", total.clone());
        }
        if let Some(warnings) = res.get("warnings").filter(|warnings| not_empty(warnings)) {
            envelope.insert("warnings", warnings.clone());
        }
        envelope.insert("meta", doc! { "executionTime": "0ms", "executionTimeMS": 0 });
        let lines = res.get_array("logs").map(Vec::as_slice).unwrap_or_default();
        let logs = crate::logs::text_of(app, lines).await;

        if let Bson::ObjectId(account) = user_id {
            let ran = crate::logs::entry::Ran {
                user: account,
                scheduler: name,
                request_id,
                headers,
                logs,
                started,
                waited_ms: exchange.waited_ms,
            };
            crate::logs::finish_scheduler(app, ran, &envelope).await;
        }
    }

    /// The runs of the moment could not start (the sandbox of the scheduler could not be made ready) : one run which
    /// failed says why.
    async fn failed(&self, thrown: &Thrown) {
        let request_id = uuid::Uuid::new_v4().to_string();
        let mut finished = self.noted(&request_id, now_millis(), None);
        finished.insert("durationMS", 0);
        finished.insert("success", false);
        finished.insert("errorMessage", error_message(thrown));
        run_finished(self.app, self.id, &finished, &request_id).await;
        let name = self.scheduler.get("name").map(to_text).unwrap_or_default();
        tracing::warn!(scheduler = %name, error = ?thrown, "the runs of a scheduler in every runner could not start");
    }
}

/// `SGeneralUtils.isEmpty` of the warnings of a run : a list with items.
fn not_empty(value: &Bson) -> bool {
    match value {
        Bson::Array(items) => !items.is_empty(),
        Bson::Document(document) => !document.is_empty(),
        Bson::Null | Bson::Undefined => false,
        Bson::String(text) => !text.is_empty(),
        _ => true,
    }
}

/// `getErrorMessage` : the first line of the first error, cut.
fn error_message(thrown: &Thrown) -> String {
    let text = match thrown {
        Thrown::Errors(errors) => errors.first().map_or_else(String::new, |first| {
            first
                .get("message")
                .filter(|message| is_truthy(message))
                .or_else(|| first.get("error"))
                .map(to_text)
                .unwrap_or_default()
        }),
        Thrown::Exception(exception) => exception.message.clone(),
        Thrown::NotDone(what) => format!("Not done by this backend yet : {what}."),
    };
    let first: String = text.split('\n').next().unwrap_or_default().trim().chars().take(ERROR_LENGTH).collect();
    if first.is_empty() { "The scheduler failed.".to_owned() } else { first }
}

/// A run started (`runStarted`) : noted among the runs in progress until a while after it may end.
async fn run_started(app: &App, id: &str, run: &Document, timeout_ms: u64) {
    let Some(mut connection) = app.events.connection().await else { return };
    let key = format!("{RUNS_NOW_PREFIX}:{id}");
    let request_id = run.get_str("requestId").unwrap_or_default();
    let seconds = timeout_ms.saturating_add(IN_PROGRESS_GRACE_MS).div_ceil(1000);
    let _: redis::RedisResult<()> = redis::pipe()
        .cmd("HSET")
        .arg(&key)
        .arg(request_id)
        .arg(am_value::json::document_to_string(run))
        .ignore()
        .cmd("EXPIRE")
        .arg(&key)
        .arg(seconds)
        .ignore()
        .query_async(&mut connection)
        .await;
}

/// A run ended (`runFinished`) : among the recent runs, and not in progress any more.
async fn run_finished(app: &App, id: &str, run: &Document, request_id: &str) {
    let Some(mut connection) = app.events.connection().await else { return };
    let key = format!("{RUNS_PREFIX}:{id}");
    let _: redis::RedisResult<()> = redis::pipe()
        .cmd("LPUSH")
        .arg(&key)
        .arg(am_value::json::document_to_string(run))
        .ignore()
        .cmd("LTRIM")
        .arg(&key)
        .arg(0)
        .arg(KEEP_RUNS - 1)
        .ignore()
        .cmd("EXPIRE")
        .arg(&key)
        .arg(KEEP_RUNS_SECONDS)
        .ignore()
        .query_async(&mut connection)
        .await;
    let _: redis::RedisResult<i64> =
        redis::cmd("HDEL").arg(format!("{RUNS_NOW_PREFIX}:{id}")).arg(request_id).query_async(&mut connection).await;
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    fn servers(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn ids(count: usize) -> Vec<String> {
        (0..count).map(|index| format!("6ac3940fda81c8f2ff9{index:05x}")).collect()
    }

    #[test]
    fn the_key_of_a_scheduler_is_the_one_the_panel_reads() {
        assert_eq!(owner_key("6ac3940fda81c8f2ff97f547"), "AM:important:scheduler:6ac3940fda81c8f2ff97f547");
        assert_eq!(OWNER_PREFIX, crate::sites::schedulers::STATUS);
    }

    #[test]
    fn every_server_finds_the_same_owner_whatever_the_order_of_the_list() {
        let list = servers(&["b:48246", "a:48246", "c:48246"]);
        let mut reversed = list.clone();
        reversed.reverse();
        for id in ids(200) {
            assert_eq!(owner_of(&id, &list), owner_of(&id, &reversed));
            assert!(list.iter().any(|server| Some(server.as_str()) == owner_of(&id, &list)));
        }
        assert_eq!(owner_of("x", &[]), None);
        assert_eq!(owner_of("x", &servers(&["only"])), Some("only"));
    }

    #[test]
    fn schedulers_are_spread_evenly_over_the_servers() {
        let list = servers(&["machine-1:48246", "machine-2:48246", "machine-3:48246", "machine-4:48246"]);
        let mut counts: FastMap<&str, usize> = FastMap::default();
        for id in ids(4000) {
            *counts.entry(owner_of(&id, &list).unwrap_or_default()).or_default() += 1;
        }
        assert_eq!(counts.len(), 4);
        // A thousand each, give or take what chance gives.
        for (server, count) in &counts {
            assert!((850..=1150).contains(count), "{server} runs {count}");
        }
    }

    #[test]
    fn a_server_which_comes_or_goes_moves_only_its_own_share() {
        let three = servers(&["s1", "s2", "s3"]);
        let four = servers(&["s1", "s2", "s3", "s4"]);
        let all = ids(3000);
        let mut moved = 0;
        for id in &all {
            let before = owner_of(id, &three);
            let after = owner_of(id, &four);
            if before != after {
                // What moves goes to the new server, never between the others.
                assert_eq!(after, Some("s4"));
                moved += 1;
            }
        }
        // About a quarter moves.
        assert!((600..=900).contains(&moved), "{moved} moved");
        // The other way round : what the server which went away ran is shared by the others, nothing else moves.
        let two = servers(&["s1", "s3"]);
        for id in &all {
            let before = owner_of(id, &three);
            if before != Some("s2") {
                assert_eq!(owner_of(id, &two), before);
            }
        }
    }

    fn versions(pairs: &[(&str, u64)]) -> FastMap<String, u64> {
        pairs.iter().map(|(id, version)| ((*id).to_owned(), *version)).collect()
    }

    #[test]
    fn a_server_starts_what_belongs_on_it_and_stops_what_does_not() {
        let list = servers(&["me", "other"]);
        let all = ids(40);
        let mine: Vec<&String> = all.iter().filter(|id| owner_of(id, &list) == Some("me")).collect();
        let theirs: Vec<&String> = all.iter().filter(|id| owner_of(id, &list) == Some("other")).collect();
        assert!(!mine.is_empty() && !theirs.is_empty());
        let wanted: FastMap<String, u64> = all.iter().map(|id| (id.clone(), 1)).collect();

        // Nothing runs yet : what belongs here starts.
        let first = plan(&wanted, "me", &list, &FastMap::default());
        let mut expected: Vec<String> = mine.iter().map(|id| (*id).clone()).collect();
        expected.sort_unstable();
        assert_eq!(first, Plan { start: expected.clone(), stop: Vec::new(), restart: Vec::new() });

        // All of it runs : nothing to do.
        let running: FastMap<String, u64> = mine.iter().map(|id| ((*id).clone(), 1)).collect();
        assert_eq!(plan(&wanted, "me", &list, &running), Plan::default());

        // The other server goes away : what it ran starts here too.
        let alone = plan(&wanted, "me", &servers(&["me"]), &running);
        let mut taken: Vec<String> = theirs.iter().map(|id| (*id).clone()).collect();
        taken.sort_unstable();
        assert_eq!(alone, Plan { start: taken, stop: Vec::new(), restart: Vec::new() });

        // A scheduler which changed starts again; one switched off or removed stops; one which runs here but
        // belongs elsewhere stops.
        let changed = mine[0].clone();
        let removed = mine[1].clone();
        let mut now = wanted;
        now.insert(changed.clone(), 2);
        now.remove(&removed);
        let mut with_stray = running;
        with_stray.insert(theirs[0].clone(), 1);
        let next = plan(&now, "me", &list, &with_stray);
        let mut stopped = vec![removed, theirs[0].clone()];
        stopped.sort_unstable();
        assert_eq!(next, Plan { start: Vec::new(), stop: stopped, restart: vec![changed] });
    }

    #[test]
    fn what_a_scheduler_is_made_of_is_one_number() {
        let scheduler = doc! {
            "_id": "a", "name": "nightly", "user": "u", "isActive": true, "isRunning": false,
            "intervalArr": [{ "timeInterval": "0 0 * * *", "timeZone": "UTC" }], "schedulerCodeJS": "module.exports = 1;",
        };
        let version = version_of(&scheduler);
        // What does not change its runs does not change the number.
        let mut same = scheduler.clone();
        same.insert("isRunning", true);
        same.insert("updatedAt", bson::DateTime::now());
        assert_eq!(version_of(&same), version);
        for (field, value) in [
            ("intervalArr", Bson::Array(Vec::new())),
            ("schedulerCodeJS", Bson::String("module.exports = 2;".to_owned())),
            ("runOnNativeProcess", Bson::Boolean(true)),
            ("schedulerTimeoutInMinutes", Bson::Int32(3)),
            ("name", Bson::String("hourly".to_owned())),
            ("runOn", Bson::String("EVERY_SERVER".to_owned())),
        ] {
            let mut changed = scheduler.clone();
            changed.insert(field, value);
            assert_ne!(version_of(&changed), version, "{field}");
        }
        assert_eq!(versions(&[("a", version)]).get("a"), Some(&version));
    }

    /// Two servers on a real Redis (`AM_TEST_REDIS=host:port`, else nothing is done) : a scheduler is held by one
    /// of them at a time, renewed by its holder only, and taken by the other once given back.
    #[tokio::test]
    async fn a_scheduler_is_held_by_one_server_at_a_time() {
        let Ok(address) = std::env::var("AM_TEST_REDIS") else { return };
        let (host, port) = address.rsplit_once(':').expect("host:port");
        let port = port.parse::<u16>().expect("a port");
        let redis = crate::events::Publisher::of_node(host, port, "", "test");
        let id = format!("test-{}", uuid::Uuid::new_v4().simple());
        let (one, two) = (Keys { redis: &redis, server: "one" }, Keys { redis: &redis, server: "two" });

        assert!(one.claim(&id).await);
        // Taken again by its holder : still its own. Not by the other one.
        assert!(one.claim(&id).await);
        assert!(!two.claim(&id).await);
        assert!(one.renew(std::slice::from_ref(&id)).await.is_empty());
        assert_eq!(two.renew(std::slice::from_ref(&id)).await, vec![id.clone()]);
        // Given back by who does not hold it : nothing happens.
        two.release(&id).await;
        assert!(!two.claim(&id).await);
        one.release(&id).await;
        assert!(two.claim(&id).await);
        assert!(!one.claim(&id).await);
        // A key which expired while its holder renews is taken again.
        two.release(&id).await;
        assert!(one.renew(std::slice::from_ref(&id)).await.is_empty());
        assert!(!two.claim(&id).await);
        one.release(&id).await;

        // Many servers racing for many schedulers : each scheduler has exactly one holder.
        let servers: Vec<String> = (0..8).map(|index| format!("s{index}")).collect();
        let schedulers: Vec<String> = (0..50).map(|index| format!("{id}-{index}")).collect();
        let mut races = Vec::new();
        for server in &servers {
            let (redis, server, schedulers) = (&redis, server.as_str(), &schedulers);
            races.push(async move {
                let keys = Keys { redis, server };
                let mut held = Vec::new();
                for scheduler in schedulers {
                    if keys.claim(scheduler).await {
                        held.push(scheduler.clone());
                    }
                }
                held
            });
        }
        let held: Vec<Vec<String>> = futures_util::future::join_all(races).await;
        let mut all: Vec<&String> = held.iter().flatten().collect();
        all.sort_unstable();
        let before = all.len();
        all.dedup();
        assert_eq!((before, all.len()), (schedulers.len(), schedulers.len()));
        for (server, list) in servers.iter().zip(&held) {
            for scheduler in list {
                Keys { redis: &redis, server }.release(scheduler).await;
            }
        }
    }

    #[test]
    fn a_scheduler_runs_on_one_server_unless_it_says_every_server_or_every_runner() {
        assert_eq!(RunOn::of(&doc! {}), RunOn::OneServer);
        assert_eq!(RunOn::of(&doc! { "runOn": Bson::Null }), RunOn::OneServer);
        assert_eq!(RunOn::of(&doc! { "runOn": "SOMEWHERE" }), RunOn::OneServer);
        for run_on in [RunOn::OneServer, RunOn::EveryServer, RunOn::EveryRunner] {
            assert_eq!(RunOn::of(&doc! { "runOn": run_on.name() }), run_on);
            assert!(RUN_ON.contains(&run_on.name()));
        }
        assert!(!RunOn::OneServer.everywhere());
        assert!(RunOn::EveryServer.everywhere() && RunOn::EveryRunner.everywhere());
    }

    #[test]
    fn every_server_starts_what_runs_on_every_server_and_stops_what_does_not_any_more() {
        let wanted = versions(&[("a", 1), ("b", 2), ("c", 3)]);
        let all = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<String>>();
        assert_eq!(
            plan_everywhere(&wanted, &FastMap::default()),
            Plan { start: all(&["a", "b", "c"]), stop: Vec::new(), restart: Vec::new() }
        );
        assert_eq!(plan_everywhere(&wanted, &wanted), Plan::default());
        // One more, one which changed, one which runs no more.
        let running = versions(&[("a", 1), ("b", 1), ("d", 1)]);
        assert_eq!(
            plan_everywhere(&wanted, &running),
            Plan { start: all(&["c"]), stop: all(&["d"]), restart: all(&["b"]) }
        );
    }

    #[test]
    fn the_runs_of_a_moment_are_numbered_alike_on_every_server() {
        let at = |id: &str, count: usize| (id.to_owned(), count);
        // A scheduler of one server : one run, the first of one.
        let alone = shares("me", &[at("me", 1)], 1);
        assert_eq!(alone, [Share { server_index: 0, servers: 1, runner_index: 0, runners: 1, worker: 0, workers: 1 }]);
        // Once on each of three servers : each server finds its own number, in the order of the ids.
        let starts = [at("b:48246", 1), at("a:48246", 1), at("c:48246", 1)];
        for (me, number) in [("a:48246", 0), ("b:48246", 1), ("c:48246", 2)] {
            let share = shares(me, &starts, 1);
            assert_eq!(share.len(), 1);
            assert_eq!(
                (share[0].worker, share[0].workers, share[0].server_index, share[0].servers),
                (number, 3, number, 3)
            );
        }
        // In every runner of servers of 4, 8 and 2 cores : numbered server after server, each number once.
        let starts = [at("a", 4), at("b", 8), at("c", 2)];
        let mut workers: Vec<usize> =
            starts.iter().flat_map(|(me, count)| shares(me, &starts, *count)).map(|share| share.worker).collect();
        workers.sort_unstable();
        assert_eq!(workers, (0..14).collect::<Vec<usize>>());
        let second = shares("b", &starts, 8);
        assert_eq!((second[0].worker, second[7].worker, second[0].workers), (4, 11, 14));
        assert_eq!(
            (second[3].runner_index, second[3].runners, second[3].server_index, second[3].servers),
            (3, 8, 1, 3)
        );
        // A server two of whose runners did not open leaves a hole : the others keep their numbers.
        let short = shares("b", &starts, 6);
        assert_eq!(short.len(), 6);
        assert_eq!((short[5].worker, short[5].workers, short[5].runners), (9, 14, 6));
        // A server the list of servers does not have yet (it just came) counts itself in, after the others.
        let new = shares("d", &starts, 2);
        assert_eq!(
            (new[0].worker, new[1].worker, new[0].workers, new[0].server_index, new[0].servers),
            (14, 15, 16, 3, 4)
        );
    }

    #[test]
    fn an_error_is_kept_as_its_first_line() {
        let errors = Thrown::Errors(vec![doc! { "message": "line one\nline two", "code": 500 }]);
        assert_eq!(error_message(&errors), "line one");
        assert_eq!(error_message(&Thrown::Errors(vec![doc! { "error": "said" }])), "said");
        assert_eq!(error_message(&Thrown::Errors(Vec::new())), "The scheduler failed.");
        assert_eq!(error_message(&Thrown::exception("x".repeat(400))).len(), 300);
    }
}
