//! The locks of the code of the accounts : `g.sys.system.getLock` and `g.sys.system.releaseLock`.
//!
//! Code takes a lock by its name, does what only one run (or a few) may do at a time, and gives it back. The runs which
//! ask for the same name are of the same account, wherever they run : on every server of the installation, in every
//! sandbox and in every runner, on the machines of the servers. That is how the runs of a scheduler which runs on every
//! server share their work : each run takes the lock of an item before it does it, and leaves the items others hold.
//!
//! A lock lives in the Redis of the installation as a sorted set : the tokens of its holders, each with the moment its
//! time is over by the clock of Redis (`TIME`), so that no two machines disagree on it. Up to `maxHolders` hold it at
//! once (one by default). Taking it (or keeping it longer) and giving it back are one script each : one trip to Redis.
//! A holder whose code is gone (a crash, a timeout, a server which went away) frees the lock when its time is over
//! (`ttlSeconds`, a minute unless the code says otherwise) ; code which needs it longer asks for it again with its token.
//!
//! The agent of the runner of the code does all of it, on its own connection to Redis : a call never goes through the
//! server, nothing of it waits for another process. A call which waits for a lock tries again `retryDelayMs` apart, when
//! the first hold of the others ends, and at once when the lock is given back : a lock somebody waits for is published
//! when it is given back ([`FREED`]), and every process with a call waiting for it hears it. Code the server runs itself
//! takes the locks the same way ; a server without Redis in its settings is alone, and keeps its locks in its process.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use bson::{Bson, Document, doc};
use futures_util::StreamExt as _;

use am_value::js::value::{as_number, is_nullish, is_truthy};

use crate::FastMap;
use crate::app::App;

/// The call of `g.sys` which takes a lock : no system API answers it over HTTP, only code makes it.
pub const GET: &str = "system.getLock";
/// The call of `g.sys` which gives a lock back : code only, as [`GET`].
pub const RELEASE: &str = "system.releaseLock";

/// What the keys of the locks start with : `AM:locks:{<account>:<name>}`, and the mark that somebody waits for it after.
const PREFIX: &str = "AM:locks";
/// The channel a lock somebody waits for is published on when it is given back : the key of the lock.
pub const FREED: &str = "AM:locks:freed";

/// How long a lock is held when the code says nothing : given back by then, even when the code never gives it back.
const DEFAULT_TTL: Duration = Duration::from_secs(60);
/// The longest a lock is held without being asked for again : thirty days.
const LONGEST_TTL_SECONDS: f64 = 30.0 * 24.0 * 3600.0;
/// The longest a call waits for a lock : a day (the time of the code ends it before).
const LONGEST_WAIT_SECONDS: f64 = 24.0 * 3600.0;
/// The pause between two tries when the code says nothing, and the longest it may say.
const DEFAULT_RETRY_DELAY: Duration = Duration::from_millis(100);
const LONGEST_RETRY_DELAY_MS: f64 = 60_000.0;
/// The most holders a lock may have at once, and the most tries of one call.
const MOST_HOLDERS: f64 = 100_000.0;
const MOST_TRIES: f64 = 1_000_000.0;
/// The longest name of a lock, in characters.
const LONGEST_NAME: usize = 256;
/// A token is 32 hexadecimal digits, `:`, and the name of its lock.
const RANDOM_OF_TOKEN: usize = 32;
/// How long the mark that somebody waits for a lock outlives the wait it was set for.
const MARK_LINGERS: Duration = Duration::from_secs(1);

/// Takes a lock, or keeps it longer for the holder whose token it is (taken again when its hold ended and the lock is
/// free). One trip to Redis. KEYS : the lock, the mark that somebody waits for it. ARGV : the token, its time in
/// milliseconds, how many may hold the lock at once, and how long the caller waits for it when it is not taken (0 : it
/// does not wait). Gives `{ taken, when its hold ends (taken) or when the first hold ends (not taken), holders, now }`,
/// every moment by the clock of Redis.
const TAKE: &str = r"local time = redis.call('TIME')
local now = tonumber(time[1]) * 1000 + math.floor(tonumber(time[2]) / 1000)
redis.call('ZREMRANGEBYSCORE', KEYS[1], '-inf', now)
local holders = redis.call('ZCARD', KEYS[1])
local held = redis.call('ZSCORE', KEYS[1], ARGV[1])
if held or holders < tonumber(ARGV[3]) then
    local ends = now + tonumber(ARGV[2])
    redis.call('ZADD', KEYS[1], ends, ARGV[1])
    if not held then
        holders = holders + 1
    end
    local last = redis.call('ZRANGE', KEYS[1], -1, -1, 'WITHSCORES')
    redis.call('PEXPIREAT', KEYS[1], last[2])
    return {1, ends, holders, now}
end
local wait = tonumber(ARGV[4])
if wait > 0 and redis.call('PTTL', KEYS[2]) < wait then
    redis.call('SET', KEYS[2], '1', 'PX', wait)
end
local first = redis.call('ZRANGE', KEYS[1], 0, 0, 'WITHSCORES')
local soonest = 0
if first[2] then
    soonest = tonumber(first[2])
end
return {0, soonest, holders, now}";

/// Gives a lock back. KEYS : the lock, the mark that somebody waits for it. ARGV : the token, the channel [`FREED`].
/// Gives 1 when the token held the lock until now, 0 when it did not hold it (any more). A lock somebody waits for is
/// published on the channel.
const GIVE_BACK: &str = r"local time = redis.call('TIME')
local now = tonumber(time[1]) * 1000 + math.floor(tonumber(time[2]) / 1000)
local ends = redis.call('ZSCORE', KEYS[1], ARGV[1])
if not ends then
    return 0
end
redis.call('ZREM', KEYS[1], ARGV[1])
if redis.call('EXISTS', KEYS[2]) == 1 then
    redis.call('PUBLISH', ARGV[2], KEYS[1])
end
if tonumber(ends) > now then
    return 1
end
return 0";

/// What the code asked `getLock` for : the name of the lock alone (`getLock('orders')`), or with what says how it is
/// taken.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    /// The name of the lock.
    pub name: String,
    /// How long the lock is held, unless it is given back before.
    pub ttl: Duration,
    /// How long the call waits for the lock while others hold it : not at all unless the code says so.
    pub wait: Duration,
    /// How many times the lock is asked for at most. `None` : as many times as the wait leaves room for, at least once.
    pub tries: Option<u32>,
    /// The pause between two tries.
    pub retry_delay: Duration,
    /// How many may hold the lock at once.
    pub max_holders: u32,
    /// The token of a hold the code has : that hold is kept longer, and nothing else is taken.
    pub token: Option<String>,
    /// A lock which was not taken is an error the call throws, not an answer.
    pub throw_if_not_acquired: bool,
}

impl Asked {
    /// What `getLock` was given : a name, or an object with one.
    ///
    /// # Errors
    ///
    /// What is wrong with it, in words for the developer.
    pub fn of(given: &Bson) -> Result<Self, String> {
        let empty = Document::new();
        let (name, options) = match given {
            Bson::String(name) => (Some(name.as_str()), &empty),
            Bson::Document(options) => (options.get_str("name").ok(), options),
            _ => (None, &empty),
        };
        let name = name.unwrap_or_default();
        if name.trim().is_empty() {
            return Err(
                "Please provide the name of the lock : getLock('orders') or getLock({ name: 'orders' }).".to_owned()
            );
        }
        if name.chars().count() > LONGEST_NAME {
            return Err(format!("The name of a lock is {LONGEST_NAME} characters long at most."));
        }
        let number = |key: &str| options.get(key).filter(|value| !is_nullish(value));
        let ttl = match number("ttlSeconds") {
            None => DEFAULT_TTL,
            Some(value) => seconds(value, 0.001, LONGEST_TTL_SECONDS).ok_or_else(|| {
                format!("ttlSeconds of a lock is a number of seconds above 0, up to {LONGEST_TTL_SECONDS} (30 days).")
            })?,
        };
        let wait = match number("waitSeconds") {
            None => Duration::ZERO,
            Some(value) => seconds(value, 0.0, LONGEST_WAIT_SECONDS).ok_or_else(|| {
                format!("waitSeconds of a lock is a number of seconds from 0, up to {LONGEST_WAIT_SECONDS} (a day).")
            })?,
        };
        let tries = match number("tries") {
            None => None,
            Some(value) => Some(
                whole(value, 1.0, MOST_TRIES)
                    .ok_or_else(|| format!("tries of a lock is a whole number from 1 to {MOST_TRIES}."))?,
            ),
        };
        let retry_delay = match number("retryDelayMs") {
            None => DEFAULT_RETRY_DELAY,
            Some(value) => {
                Duration::from_millis(u64::from(whole(value, 1.0, LONGEST_RETRY_DELAY_MS).ok_or_else(|| {
                    format!(
                        "retryDelayMs of a lock is a whole number of milliseconds from 1 to {LONGEST_RETRY_DELAY_MS}."
                    )
                })?))
            }
        };
        let max_holders = match number("maxHolders") {
            None => 1,
            Some(value) => whole(value, 1.0, MOST_HOLDERS)
                .ok_or_else(|| format!("maxHolders of a lock is a whole number from 1 to {MOST_HOLDERS}."))?,
        };
        let token = match options.get("token").filter(|token| is_truthy(token)) {
            None => None,
            Some(Bson::String(token)) => {
                if name_of_token(token) != Some(name) {
                    return Err(format!(
                        "This token is no token of the lock '{name}' : give getLock the token it gave you for that name."
                    ));
                }
                Some(token.clone())
            }
            Some(_) => return Err("The token of a lock is the text getLock gave you.".to_owned()),
        };
        Ok(Self {
            name: name.to_owned(),
            ttl,
            wait,
            tries,
            retry_delay,
            max_holders,
            token,
            throw_if_not_acquired: options.get("throwIfNotAcquired").is_some_and(is_truthy),
        })
    }

    /// How many times the lock is asked for at most : once unless the code waits or says how many.
    fn most_tries(&self) -> u32 {
        self.tries.unwrap_or(if self.wait.is_zero() { 1 } else { u32::MAX })
    }
}

/// A number of seconds from `least` to `most`, as a time.
fn seconds(value: &Bson, least: f64, most: f64) -> Option<Duration> {
    let seconds = as_number(value).filter(|seconds| seconds.is_finite() && (least..=most).contains(seconds))?;
    Duration::try_from_secs_f64(seconds).ok()
}

/// A whole number from `least` to `most`.
fn whole(value: &Bson, least: f64, most: f64) -> Option<u32> {
    let number = as_number(value).filter(|number| number.fract() == 0.0 && (least..=most).contains(number))?;
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a whole number from 1 to a million")]
    let whole = number as u32;
    Some(whole)
}

/// What `getLock` answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lock {
    /// The code holds the lock now.
    pub acquired: bool,
    /// The name of the lock.
    pub name: String,
    /// What says that the code holds it : `releaseLock` and a `getLock` which keeps it longer are given it. Empty when the
    /// lock was not taken.
    pub token: String,
    /// When the hold ends, in milliseconds since 1970 ; when the lock was not taken, when the first hold of the others
    /// ends.
    pub expires_at: i64,
    /// How long the lock is held.
    pub ttl: Duration,
    /// How many hold it now, the code among them when it took it.
    pub holders: u32,
    /// How many may hold it at once.
    pub max_holders: u32,
    /// How many times it was asked for.
    pub tries: u32,
    /// How long the call waited for it.
    pub waited: Duration,
}

impl Lock {
    /// The answer as the code reads it.
    #[must_use]
    pub fn to_document(&self) -> Document {
        doc! {
            "acquired": self.acquired,
            "name": &self.name,
            "token": &self.token,
            "expiresAt": self.expires_at,
            "ttlSeconds": self.ttl.as_secs_f64(),
            "holders": i64::from(self.holders),
            "maxHolders": i64::from(self.max_holders),
            "tries": i64::from(self.tries),
            "waitedMs": i64::try_from(self.waited.as_millis()).unwrap_or(i64::MAX),
        }
    }
}

/// The name of the lock of a token : what follows its random part.
#[must_use]
pub fn name_of_token(token: &str) -> Option<&str> {
    let (random, rest) = token.split_at_checked(RANDOM_OF_TOKEN)?;
    let name = rest.strip_prefix(':')?;
    (random.bytes().all(|byte| byte.is_ascii_hexdigit()) && !name.is_empty()).then_some(name)
}

/// A new token of a lock : 128 random bits, and the name of the lock, so that the token alone says which lock it holds.
fn new_token(name: &str) -> String {
    format!("{}:{name}", uuid::Uuid::new_v4().simple())
}

/// The token `releaseLock` was given : the token itself, or the lock `getLock` answered. `None` for a lock which was not
/// taken (it has no token) : nothing is given back then.
///
/// # Errors
///
/// What is given is neither, in words for the developer.
pub fn token_of(given: &Bson) -> Result<Option<String>, String> {
    let token = match given {
        Bson::String(token) => token.as_str(),
        Bson::Document(lock) => match lock.get("token") {
            Some(Bson::String(token)) => token.as_str(),
            None | Some(Bson::Null | Bson::Undefined) => "",
            Some(_) => return Err(NO_TOKEN.to_owned()),
        },
        _ => return Err(NO_TOKEN.to_owned()),
    };
    if token.is_empty() {
        return Ok(None);
    }
    if name_of_token(token).is_none() {
        return Err(NO_TOKEN.to_owned());
    }
    Ok(Some(token.to_owned()))
}

/// What a developer is told of what is no token.
const NO_TOKEN: &str = "releaseLock takes the lock getLock answered, or its token.";

/// The key of a lock of an account (its path) : the name of the account and of the lock between braces, so that a Redis
/// cluster keeps the lock and its mark together.
fn key_of(account: &str, name: &str) -> String {
    format!("{PREFIX}:{{{account}:{name}}}")
}

/// The key of the mark that somebody waits for a lock.
fn mark_of(key: &str) -> String {
    format!("{key}:waiting")
}

/// One try for a lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Tried {
    /// The lock was taken (or kept longer).
    taken: bool,
    /// Taken : when the hold ends. Not taken : when the first hold of the others ends (0 when none is known). In
    /// milliseconds since 1970.
    ends_at: i64,
    /// How long until then, by the clock of what keeps the lock : the clocks of two machines may differ.
    left: Duration,
    /// How many hold it now.
    holders: u32,
}

/// What went wrong while a lock was taken or given back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// What the code asked is wrong : in words for the developer.
    Asked(String),
    /// The Redis of the installation did not answer.
    Redis(String),
}

/// The locks of a process : the calls of it which wait for a lock, and the locks themselves when the installation has no
/// Redis.
#[derive(Debug, Default)]
pub struct Locks {
    /// The calls of this process which wait for a lock, by its key : woken when it is given back.
    waiting: parking_lot::Mutex<FastMap<String, Arc<tokio::sync::Notify>>>,
    /// The process listens to the locks given back by other processes ([`FREED`]).
    listening: AtomicBool,
    /// The locks of a server without Redis : the tokens of the holders of each lock, with when each hold ends.
    kept: parking_lot::Mutex<FastMap<String, Vec<(String, Instant)>>>,
}

impl Locks {
    /// What wakes the calls which wait for a lock.
    fn waiter(&self, key: &str) -> Arc<tokio::sync::Notify> {
        Arc::clone(self.waiting.lock().entry(key.to_owned()).or_default())
    }

    /// A call stopped waiting for a lock : nothing is kept for the lock once no call waits for it.
    fn done_waiting(&self, key: &str, waiter: Arc<tokio::sync::Notify>) {
        let mut waiting = self.waiting.lock();
        drop(waiter);
        if waiting.get(key).is_some_and(|kept| Arc::strong_count(kept) == 1) {
            waiting.remove(key);
        }
    }

    /// A lock was given back : the calls of this process which wait for it try again at once.
    fn wake(&self, key: &str) {
        if let Some(waiter) = self.waiting.lock().get(key) {
            waiter.notify_waiters();
        }
    }

    /// One try for a lock kept in this process, as [`TAKE`] does it in Redis.
    fn try_kept(&self, key: &str, token: &str, ttl: Duration, max_holders: u32) -> Tried {
        let now = Instant::now();
        let mut kept = self.kept.lock();
        let holds = kept.entry(key.to_owned()).or_default();
        holds.retain(|(_, ends)| *ends > now);
        let held = holds.iter().position(|(holder, _)| holder == token);
        let count = u32::try_from(holds.len()).unwrap_or(u32::MAX);
        if held.is_some() || count < max_holders {
            let ends = now + ttl;
            match held {
                Some(at) => holds[at].1 = ends,
                None => holds.push((token.to_owned(), ends)),
            }
            let holders = u32::try_from(holds.len()).unwrap_or(u32::MAX);
            return Tried { taken: true, ends_at: wall_clock(ends, now), left: ttl, holders };
        }
        // Somebody holds it : it has a first hold to end.
        let first = holds.iter().map(|(_, ends)| *ends).min().unwrap_or(now);
        Tried {
            taken: false,
            ends_at: wall_clock(first, now),
            left: first.saturating_duration_since(now),
            holders: count,
        }
    }

    /// Gives back a lock kept in this process : `true` when the token held it until now.
    fn give_back_kept(&self, key: &str, token: &str) -> bool {
        let now = Instant::now();
        let mut kept = self.kept.lock();
        let Some(holds) = kept.get_mut(key) else { return false };
        let held = holds.iter().position(|(holder, _)| holder == token).map(|at| holds.swap_remove(at));
        holds.retain(|(_, ends)| *ends > now);
        if holds.is_empty() {
            kept.remove(key);
        }
        held.is_some_and(|(_, ends)| ends > now)
    }
}

/// A moment of the clock of the process, in milliseconds since 1970.
fn wall_clock(moment: Instant, now: Instant) -> i64 {
    let ahead = i64::try_from(moment.saturating_duration_since(now).as_millis()).unwrap_or(i64::MAX);
    crate::instance::now_millis().saturating_add(ahead)
}

/// What a process takes its locks with : the Redis of the installation, and what the process keeps of the locks.
#[derive(Debug, Clone, Copy)]
struct Keeper<'a> {
    redis: &'a crate::events::Publisher,
    locks: &'a Locks,
}

impl<'a> Keeper<'a> {
    /// The keeper of the locks of a process.
    fn of(app: &'a App) -> Self {
        Self { redis: &app.events, locks: &app.code_locks }
    }
}

/// Where the locks of this process are : in the Redis of the installation, or in the process itself for a server whose
/// settings name no Redis (an agent always has one).
enum Place {
    Redis(redis::aio::ConnectionManager),
    Process,
}

async fn place(keeper: Keeper<'_>) -> Result<Place, Trouble> {
    if !keeper.redis.has_node() {
        return Ok(Place::Process);
    }
    keeper.redis.connection().await.map(Place::Redis).ok_or_else(|| {
        Trouble::Redis("The Redis of the installation, where the locks are kept, can not be reached.".to_owned())
    })
}

/// A script of Lua run by Redis : by its SHA-1 digest, which Redis keeps once it ran the script ; sent whole the first
/// time a Redis has not seen it.
pub(crate) async fn run_script(
    connection: &mut redis::aio::ConnectionManager,
    script: &'static str,
    digest: &str,
    keys: &[&str],
    args: &[String],
) -> redis::RedisResult<redis::Value> {
    let command = |first: &str, with: &str| {
        let mut command = redis::cmd(first);
        command.arg(with).arg(keys.len());
        for key in keys {
            command.arg(*key);
        }
        for arg in args {
            command.arg(arg);
        }
        command
    };
    match command("EVALSHA", digest).query_async(connection).await {
        Err(error) if error.code() == Some("NOSCRIPT") => command("EVAL", script).query_async(connection).await,
        answered => answered,
    }
}

/// The SHA-1 digests of the scripts, as Redis names them.
static TAKE_DIGEST: std::sync::LazyLock<String> =
    std::sync::LazyLock::new(|| am_crypto::hash::sha1_hex(TAKE.as_bytes()));
static GIVE_BACK_DIGEST: std::sync::LazyLock<String> =
    std::sync::LazyLock::new(|| am_crypto::hash::sha1_hex(GIVE_BACK.as_bytes()));

/// The whole numbers of an answer of a script.
pub(crate) fn numbers_of(value: &redis::Value) -> Vec<i64> {
    match value {
        redis::Value::Array(items) => {
            items.iter().filter_map(|item| redis::from_redis_value_ref::<i64>(item).ok()).collect()
        }
        _ => Vec::new(),
    }
}

/// One try for a lock, where the locks are. `wait` : how long the caller waits for it when it is not taken now.
async fn try_once(
    keeper: Keeper<'_>,
    place: &mut Place,
    key: &str,
    token: &str,
    asked: &Asked,
    wait: Duration,
) -> Result<Tried, Trouble> {
    let connection = match place {
        Place::Process => return Ok(keeper.locks.try_kept(key, token, asked.ttl, asked.max_holders)),
        Place::Redis(connection) => connection,
    };
    let mark = mark_of(key);
    let args = [
        token.to_owned(),
        millis(asked.ttl).max(1).to_string(),
        asked.max_holders.to_string(),
        if wait.is_zero() { "0".to_owned() } else { millis(wait + MARK_LINGERS).to_string() },
    ];
    let answered = run_script(connection, TAKE, &TAKE_DIGEST, &[key, &mark], &args)
        .await
        .map_err(|error| Trouble::Redis(format!("The lock could not be taken : {error}")))?;
    match numbers_of(&answered).as_slice() {
        [taken, ends_at, holders, now] => Ok(Tried {
            taken: *taken == 1,
            ends_at: *ends_at,
            left: u64::try_from(ends_at.saturating_sub(*now)).map_or(Duration::ZERO, Duration::from_millis),
            holders: u32::try_from(*holders).unwrap_or(u32::MAX),
        }),
        _ => Err(Trouble::Redis("Redis answered what is no answer of a lock.".to_owned())),
    }
}

/// A time in milliseconds.
fn millis(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}

/// Takes a lock for the code of an account (`account` : its path), as the code asked : at once when it is free, else
/// as many times as the code waits for it.
///
/// # Errors
///
/// [`Trouble::Redis`] when Redis does not answer : the lock is neither taken nor given.
pub async fn get(app: &Arc<App>, account: &str, asked: &Asked) -> Result<Lock, Trouble> {
    get_with(Keeper::of(app), account, asked, || listen(app)).await
}

/// [`get`] with what a process takes its locks with. `listen` : the process hears the locks given back elsewhere from
/// now on ([`listen`]), called once the call waits for a lock in Redis.
async fn get_with(keeper: Keeper<'_>, account: &str, asked: &Asked, listen: impl FnOnce()) -> Result<Lock, Trouble> {
    let key = key_of(account, &asked.name);
    let token = asked.token.clone().unwrap_or_else(|| new_token(&asked.name));
    let started = Instant::now();
    let deadline = (!asked.wait.is_zero()).then(|| started + asked.wait);
    let most_tries = asked.most_tries();
    let waits = most_tries > 1;
    let mut kept_in = place(keeper).await?;
    // Every try made as long as the call waits : the lock is given back meanwhile, the call tries again at once.
    let waiter = waits.then(|| keeper.locks.waiter(&key));
    if waits && matches!(kept_in, Place::Redis(_)) {
        listen();
    }
    let mut tries = 0;
    let outcome = loop {
        // Asked for before the try : a lock given back between the try and the wait is not missed.
        let notified = waiter.as_ref().map(|waiter| waiter.notified());
        tokio::pin!(notified);
        if let Some(notified) = notified.as_mut().as_pin_mut() {
            notified.enable();
        }
        tries += 1;
        let left = deadline.map(|deadline| deadline.saturating_duration_since(Instant::now()));
        // How long the call may still wait : for the mark which tells the others that it waits.
        let still = match (left, most_tries.saturating_sub(tries)) {
            (_, 0) => Duration::ZERO,
            (Some(left), _) => left,
            (None, more) => asked.retry_delay.saturating_mul(more),
        };
        let tried = match try_once(keeper, &mut kept_in, &key, &token, asked, still).await {
            Ok(tried) => tried,
            Err(trouble) => break Err(trouble),
        };
        if tried.taken {
            break Ok((tried, true));
        }
        let over = deadline.is_some_and(|deadline| Instant::now() >= deadline);
        if tries >= most_tries || over {
            break Ok((tried, false));
        }
        // The next try : after the pause, when the first hold of the others ends, or at once when the lock is given back.
        let mut pause = asked.retry_delay;
        if tried.ends_at > 0 {
            pause = pause.min(tried.left + Duration::from_millis(1));
        }
        if let Some(deadline) = deadline {
            pause = pause.min(deadline.saturating_duration_since(Instant::now()));
        }
        match notified.as_mut().as_pin_mut() {
            Some(notified) => {
                tokio::select! {
                    () = notified => {}
                    () = tokio::time::sleep(pause) => {}
                }
            }
            None => tokio::time::sleep(pause).await,
        }
    };
    if let Some(waiter) = waiter {
        keeper.locks.done_waiting(&key, waiter);
    }
    let (tried, acquired) = outcome?;
    Ok(Lock {
        acquired,
        name: asked.name.clone(),
        token: if acquired { token } else { String::new() },
        expires_at: tried.ends_at,
        ttl: asked.ttl,
        holders: tried.holders,
        max_holders: asked.max_holders,
        tries,
        waited: started.elapsed(),
    })
}

/// Gives back a lock of the code of an account : `true` when the token held it until now, `false` when its hold had
/// ended (the lock may be held by others since). The calls which wait for it try again at once, in every process.
///
/// # Errors
///
/// [`Trouble::Redis`] when Redis does not answer.
pub async fn release(app: &Arc<App>, account: &str, token: &str) -> Result<bool, Trouble> {
    release_with(Keeper::of(app), account, token).await
}

/// [`release`] with what a process takes its locks with.
async fn release_with(keeper: Keeper<'_>, account: &str, token: &str) -> Result<bool, Trouble> {
    let name = name_of_token(token).ok_or_else(|| Trouble::Asked(NO_TOKEN.to_owned()))?;
    let key = key_of(account, name);
    let released = match place(keeper).await? {
        Place::Process => keeper.locks.give_back_kept(&key, token),
        Place::Redis(mut connection) => {
            let mark = mark_of(&key);
            let answered = run_script(
                &mut connection,
                GIVE_BACK,
                &GIVE_BACK_DIGEST,
                &[&key, &mark],
                &[token.to_owned(), FREED.to_owned()],
            )
            .await
            .map_err(|error| Trouble::Redis(format!("The lock could not be given back : {error}")))?;
            redis::from_redis_value_ref::<i64>(&answered).is_ok_and(|released| released == 1)
        }
    };
    keeper.locks.wake(&key);
    Ok(released)
}

/// The process hears the locks other processes give back while calls of it wait for them ([`FREED`]) : from the first
/// call which waits on, for as long as the process runs. A connection to Redis of its own.
fn listen(app: &Arc<App>) {
    if app.code_locks.listening.swap(true, Ordering::AcqRel) {
        return;
    }
    let state = Arc::downgrade(app);
    crate::background::forever("the locks given back", move || {
        let state = state.clone();
        async move {
            loop {
                let Some(app) = state.upgrade() else { return };
                let subscribed = app.events.subscribe(&[FREED]).await;
                drop(app);
                if let Some(mut messages) = subscribed {
                    while let Some(message) = messages.next().await {
                        let Some(app) = state.upgrade() else { return };
                        if let Ok(key) = message.get_payload::<String>() {
                            app.code_locks.wake(&key);
                        }
                    }
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;

    #[test]
    fn a_lock_is_asked_for_by_its_name_alone_or_with_how_it_is_taken() {
        let alone = Asked::of(&Bson::String("orders".to_owned())).expect("a name");
        assert_eq!(alone.name, "orders");
        assert_eq!(alone.ttl, Duration::from_secs(60));
        assert_eq!((alone.wait, alone.tries, alone.most_tries()), (Duration::ZERO, None, 1));
        assert_eq!((alone.retry_delay, alone.max_holders), (Duration::from_millis(100), 1));
        assert!(alone.token.is_none() && !alone.throw_if_not_acquired);

        let token = new_token("invoice-1001");
        let full = Asked::of(&Bson::Document(doc! {
            "name": "invoice-1001", "ttlSeconds": 2.5, "waitSeconds": 10, "tries": 7, "retryDelayMs": 250,
            "maxHolders": 3, "token": &token, "throwIfNotAcquired": true,
        }))
        .expect("every key");
        assert_eq!(full.ttl, Duration::from_millis(2_500));
        assert_eq!((full.wait, full.tries, full.most_tries()), (Duration::from_secs(10), Some(7), 7));
        assert_eq!((full.retry_delay, full.max_holders), (Duration::from_millis(250), 3));
        assert_eq!(full.token.as_deref(), Some(token.as_str()));
        assert!(full.throw_if_not_acquired);

        // Waiting without a count of tries : as many as the wait leaves room for.
        let waits = Asked::of(&Bson::Document(doc! { "name": "x", "waitSeconds": 0.5 })).expect("a wait");
        assert_eq!(waits.most_tries(), u32::MAX);
        // `null` and `undefined` are left out.
        let nothing =
            Asked::of(&Bson::Document(doc! { "name": "x", "ttlSeconds": Bson::Null, "tries": Bson::Undefined }));
        assert_eq!(nothing.map(|asked| (asked.ttl, asked.tries)), Ok((Duration::from_secs(60), None)));
    }

    #[test]
    fn what_is_wrong_with_what_get_lock_was_asked_is_said() {
        let refused = |given: Bson| Asked::of(&given).err().unwrap_or_default();
        assert!(refused(Bson::Null).starts_with("Please provide the name of the lock"));
        assert!(refused(Bson::String("  ".to_owned())).starts_with("Please provide the name of the lock"));
        assert!(refused(Bson::Document(doc! { "ttlSeconds": 5 })).starts_with("Please provide the name of the lock"));
        assert!(refused(Bson::String("x".repeat(257))).contains("256 characters"));
        for (key, value, said) in [
            ("ttlSeconds", Bson::Int32(0), "ttlSeconds"),
            ("ttlSeconds", Bson::Double(f64::NAN), "ttlSeconds"),
            ("ttlSeconds", Bson::Int64(31 * 24 * 3600), "ttlSeconds"),
            ("ttlSeconds", Bson::String("60".to_owned()), "ttlSeconds"),
            ("waitSeconds", Bson::Int32(-1), "waitSeconds"),
            ("waitSeconds", Bson::Int64(90_000), "waitSeconds"),
            ("tries", Bson::Int32(0), "tries"),
            ("tries", Bson::Double(1.5), "tries"),
            ("retryDelayMs", Bson::Int32(0), "retryDelayMs"),
            ("retryDelayMs", Bson::Int32(60_001), "retryDelayMs"),
            ("maxHolders", Bson::Int32(0), "maxHolders"),
            ("maxHolders", Bson::Double(2.5), "maxHolders"),
        ] {
            let said_back = refused(Bson::Document(doc! { "name": "x", key: value.clone() }));
            assert!(said_back.starts_with(said), "{key} {value} : {said_back}");
        }
        // A token is of its lock only.
        let other = new_token("another");
        assert!(
            refused(Bson::Document(doc! { "name": "x", "token": other }))
                .starts_with("This token is no token of the lock 'x'")
        );
        assert!(refused(Bson::Document(doc! { "name": "x", "token": 5 })).starts_with("The token of a lock"));
    }

    #[test]
    fn a_token_says_which_lock_it_holds() {
        let token = new_token("orders:eu");
        assert_eq!(token.len(), 32 + 1 + "orders:eu".len());
        assert_eq!(name_of_token(&token), Some("orders:eu"));
        for no_token in [
            "",
            "orders",
            "0123456789abcdef0123456789abcdef:",
            "0123456789abcdef0123456789abcdeforders",
            "zz23456789abcdef0123456789abcdef:x",
        ] {
            assert_eq!(name_of_token(no_token), None, "{no_token}");
        }
        // What releaseLock takes : the token, or the lock which carries it ; a lock which was not taken gives nothing back.
        assert_eq!(token_of(&Bson::String(token.clone())), Ok(Some(token.clone())));
        assert_eq!(token_of(&Bson::Document(doc! { "acquired": true, "token": &token })), Ok(Some(token)));
        assert_eq!(token_of(&Bson::Document(doc! { "acquired": false, "token": "" })), Ok(None));
        assert_eq!(token_of(&Bson::String(String::new())), Ok(None));
        assert_eq!(token_of(&Bson::String("nope".to_owned())), Err(NO_TOKEN.to_owned()));
        assert_eq!(token_of(&Bson::Int32(3)), Err(NO_TOKEN.to_owned()));
        assert_eq!(key_of("shop", "orders"), "AM:locks:{shop:orders}");
        assert_eq!(mark_of(&key_of("shop", "orders")), "AM:locks:{shop:orders}:waiting");
    }

    #[test]
    fn a_lock_kept_in_the_process_has_its_holders_one_at_a_time_or_a_few() {
        let locks = Locks::default();
        let (one, two, three) = (new_token("a"), new_token("a"), new_token("a"));
        let minute = Duration::from_secs(60);
        assert!(locks.try_kept("k", &one, minute, 1).taken);
        let refused = locks.try_kept("k", &two, minute, 1);
        assert!(!refused.taken);
        assert_eq!(refused.holders, 1);
        // When the hold of the one which holds it ends.
        assert!(refused.ends_at > crate::instance::now_millis() + 59_000);
        // Its holder keeps it longer ; given back, the next one takes it.
        assert!(locks.try_kept("k", &one, minute, 1).taken);
        assert!(locks.give_back_kept("k", &one));
        assert!(!locks.give_back_kept("k", &one), "given back twice");
        assert!(locks.try_kept("k", &two, minute, 1).taken);
        // Up to three at once : the fourth waits.
        assert!(locks.try_kept("k3", &one, minute, 3).taken);
        assert!(locks.try_kept("k3", &two, minute, 3).taken);
        let third = locks.try_kept("k3", &three, minute, 3);
        assert!(third.taken);
        assert_eq!(third.holders, 3);
        assert!(!locks.try_kept("k3", &new_token("a"), minute, 3).taken);
    }

    #[test]
    fn a_hold_ends_by_itself_when_its_time_is_over() {
        let locks = Locks::default();
        let (one, two) = (new_token("a"), new_token("a"));
        assert!(locks.try_kept("k", &one, Duration::from_millis(30), 1).taken);
        assert!(!locks.try_kept("k", &two, Duration::from_secs(1), 1).taken);
        std::thread::sleep(Duration::from_millis(60));
        assert!(locks.try_kept("k", &two, Duration::from_secs(1), 1).taken, "the first hold ended");
        // The one whose hold ended gives back nothing : it did not hold the lock any more.
        assert!(!locks.give_back_kept("k", &one));
        assert!(locks.give_back_kept("k", &two));
        assert!(locks.kept.lock().is_empty(), "nothing is kept of a lock nobody holds");
    }

    /// A process of the tests : its connection to the Redis of `AM_TEST_REDIS` (none : a server which is alone), and what
    /// it keeps of the locks. It hears the locks given back by the others, as a process which waits for one does.
    struct Process {
        redis: Arc<crate::events::Publisher>,
        locks: Arc<Locks>,
    }

    impl Process {
        async fn on(address: &str) -> Self {
            let (host, port) = address.rsplit_once(':').expect("host:port");
            let redis = Arc::new(crate::events::Publisher::of_node(host, port.parse().expect("a port"), "", "test"));
            let locks = Arc::new(Locks::default());
            let mut messages = redis.subscribe(&[FREED]).await.expect("Redis answers");
            let heard = Arc::clone(&locks);
            tokio::spawn(async move {
                while let Some(message) = messages.next().await {
                    if let Ok(key) = message.get_payload::<String>() {
                        heard.wake(&key);
                    }
                }
            });
            Self { redis, locks }
        }

        fn alone() -> Self {
            Self { redis: Arc::new(crate::events::Publisher::alone("test")), locks: Arc::new(Locks::default()) }
        }

        fn keeper(&self) -> Keeper<'_> {
            Keeper { redis: &self.redis, locks: &self.locks }
        }

        async fn get(&self, account: &str, asked: &Asked) -> Lock {
            get_with(self.keeper(), account, asked, || {}).await.expect("the lock is asked for")
        }

        async fn release(&self, account: &str, token: &str) -> bool {
            release_with(self.keeper(), account, token).await.expect("the lock is given back")
        }
    }

    /// What `getLock` is asked : `name` with the keys of `options`.
    fn asked(name: &str, options: Document) -> Asked {
        let mut given = doc! { "name": name };
        given.extend(options);
        Asked::of(&Bson::Document(given)).expect("what getLock takes")
    }

    /// An account of its own for each test : the tests share one Redis.
    fn account() -> String {
        format!("test-{}", uuid::Uuid::new_v4().simple())
    }

    /// Runs which ask for the same lock at once, from three processes, hold it one at a time, in turn ; with
    /// `maxHolders` three at a time. Each holds it a few milliseconds : the next one gets it as soon as it is given back.
    async fn held_in_turn(processes: &[Process], max_holders: i32) -> (usize, usize, Duration) {
        let account = account();
        let asked = asked("orders", doc! { "waitSeconds": 30, "ttlSeconds": 10, "maxHolders": max_holders });
        let (inside, most, done) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0));
        let started = Instant::now();
        let runs = (0..30).map(|run| {
            let (process, account, asked, inside, most, done) =
                (&processes[run % processes.len()], &account, &asked, &inside, &most, &done);
            async move {
                let lock = process.get(account, asked).await;
                assert!(lock.acquired, "run {run} waited and got the lock");
                let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
                most.fetch_max(now, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(5)).await;
                inside.fetch_sub(1, Ordering::SeqCst);
                assert!(process.release(account, &lock.token).await, "run {run} held the lock until it gave it back");
                done.fetch_add(1, Ordering::SeqCst);
            }
        });
        futures_util::future::join_all(runs).await;
        (most.load(Ordering::SeqCst), done.load(Ordering::SeqCst), started.elapsed())
    }

    #[tokio::test]
    async fn runs_on_every_server_hold_a_lock_of_redis_one_at_a_time_or_a_few() {
        let Ok(address) = std::env::var("AM_TEST_REDIS") else { return };
        let processes = [Process::on(&address).await, Process::on(&address).await, Process::on(&address).await];
        let (most, done, took) = held_in_turn(&processes, 1).await;
        assert_eq!((most, done), (1, 30), "one at a time");
        // Thirty holds of 5 ms : handed on as they are given back, not at the next try (100 ms apart).
        assert!(took < Duration::from_secs(2), "thirty holds took {took:?}");
        let (most, done, _) = held_in_turn(&processes, 3).await;
        assert_eq!((most, done), (3, 30), "three at a time");
    }

    #[tokio::test]
    async fn a_lock_of_a_server_without_redis_is_held_one_at_a_time_too() {
        let alone = [Process::alone()];
        let (most, done, took) = held_in_turn(&alone, 1).await;
        assert_eq!((most, done), (1, 30));
        assert!(took < Duration::from_secs(2), "thirty holds took {took:?}");
        let (most, done, _) = held_in_turn(&alone, 3).await;
        assert_eq!((most, done), (3, 30));
    }

    #[tokio::test]
    async fn a_lock_given_back_by_another_server_is_taken_at_once() {
        let Ok(address) = std::env::var("AM_TEST_REDIS") else { return };
        let (one, two) = (Process::on(&address).await, Process::on(&address).await);
        let account = account();
        let held = one.get(&account, &asked("report", doc! { "ttlSeconds": 30 })).await;
        assert!(held.acquired);
        // The other one waits with a minute between its tries : only the news of the release can wake it in time.
        let slowly = asked("report", doc! { "waitSeconds": 20, "retryDelayMs": 60_000 });
        let waiting = two.get(&account, &slowly);
        let given_back = async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert!(one.release(&account, &held.token).await);
        };
        let (taken, ()) = tokio::join!(waiting, given_back);
        assert!(taken.acquired);
        assert_eq!(taken.tries, 2, "asked once, then once more when it was given back");
        assert!(taken.waited < Duration::from_secs(3), "waited {:?}", taken.waited);
        assert!(two.release(&account, &taken.token).await);
    }

    #[tokio::test]
    async fn a_lock_frees_itself_when_its_time_is_over_and_can_be_kept_longer() {
        let Ok(address) = std::env::var("AM_TEST_REDIS") else { return };
        let (one, two) = (Process::on(&address).await, Process::on(&address).await);
        let account = account();
        // Held for 300 ms and never given back : the other one gets it when that time is over, not at its next try.
        let short = one.get(&account, &asked("cleanup", doc! { "ttlSeconds": 0.3 })).await;
        assert!(short.acquired);
        let busy = two.get(&account, &asked("cleanup", doc! {})).await;
        assert!(!busy.acquired && busy.token.is_empty());
        assert_eq!((busy.holders, busy.tries), (1, 1));
        assert!((busy.expires_at - short.expires_at).abs() < 50, "the first hold ends when it said");
        let next = two
            .get(&account, &asked("cleanup", doc! { "waitSeconds": 10, "retryDelayMs": 60_000, "ttlSeconds": 2 }))
            .await;
        assert!(next.acquired);
        assert!(next.waited >= Duration::from_millis(150) && next.waited < Duration::from_secs(3), "{:?}", next.waited);
        // The hold which ended gives nothing back : the lock was not its own any more.
        assert!(!one.release(&account, &short.token).await);
        // Kept longer by its holder : the same token, a new end.
        let kept = two.get(&account, &asked("cleanup", doc! { "ttlSeconds": 30, "token": &next.token })).await;
        assert!(kept.acquired);
        assert_eq!(kept.token, next.token);
        assert!(kept.expires_at > next.expires_at + 20_000);
        assert!(!one.get(&account, &asked("cleanup", doc! {})).await.acquired);
        assert!(two.release(&account, &kept.token).await);
        assert!(!two.release(&account, &kept.token).await, "given back twice");
        assert!(one.get(&account, &asked("cleanup", doc! {})).await.acquired, "free once given back");
    }

    #[tokio::test]
    async fn a_lock_held_by_others_is_asked_for_as_many_times_as_said() {
        let Ok(address) = std::env::var("AM_TEST_REDIS") else { return };
        let (one, two) = (Process::on(&address).await, Process::on(&address).await);
        let account = account();
        assert!(one.get(&account, &asked("sync", doc! {})).await.acquired);
        let tried = two.get(&account, &asked("sync", doc! { "tries": 3, "retryDelayMs": 50 })).await;
        assert!(!tried.acquired);
        assert_eq!(tried.tries, 3);
        assert!(tried.waited >= Duration::from_millis(100), "{:?}", tried.waited);
        // A wait which is over before the lock is free.
        let waited = two.get(&account, &asked("sync", doc! { "waitSeconds": 0.25 })).await;
        assert!(!waited.acquired);
        assert!(
            waited.waited >= Duration::from_millis(250) && waited.waited < Duration::from_secs(2),
            "{:?}",
            waited.waited
        );
        // Another account has a lock of the same name of its own.
        assert!(two.get(&self::account(), &asked("sync", doc! {})).await.acquired);
    }
}
