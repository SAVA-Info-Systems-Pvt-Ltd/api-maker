//! Answers kept for a while (`enableCaching` of the settings of an API).
//!
//! The answer of an API which only reads is kept in the Redis for cached answers under a key made of who asks
//! and what is asked, and is given again until it expires or something writes the table. The keys are laid out
//! as the Node.js backend lays them out, so that a write through either backend drops what the other one kept :
//! `AM:temp:user:<account>:instance-api:<instance>:<database>:<table>:<hash>`.
//!
//! The same Redis keeps the keys the code of the accounts sets (`g.sys.redis…`). It is the Redis the root user names
//! on the page Deployment settings (`externalRedisSettingsJsonString` of the settings of the root user), else the one
//! of the settings of the server (`redisExternal`) : [`follow_root_settings`] reads which, when a server starts and
//! whenever the settings of the root user change.

use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use am_settings::Redis as RedisSettings;
use am_value::js::value::{is_empty, to_text};
use bson::{Bson, Document};
use redis::aio::ConnectionManager;

use crate::consts::header;
use crate::request::{AmData, ApiRequest, Common};

/// How long an answer is kept when the settings do not say, in seconds.
const EXPIRE_SECONDS: u64 = 7200;
/// The longest answer which is kept when the settings do not say, in characters.
const MAX_CHARS: usize = 1_000_000;
/// What the key of the facts about a kept answer ends with.
const META: &str = "_meta";
/// A call to Redis never takes longer : an answer is not held up by its cache.
const PATIENCE: Duration = Duration::from_secs(5);
/// How many keys one call of `SCAN` looks at, when kept answers are dropped by a pattern. Every key Redis holds is
/// looked at, whatever the pattern : a million keys take 500 calls of 2,000 (each holds Redis about a millisecond),
/// where 2,000 calls of 500 took half as long again on a Redis one millisecond away.
const SCAN_COUNT: u32 = 2000;
/// How long after a try to connect which failed the next one is made : who asks meanwhile is told at once that
/// there is no connection, and nothing is kept.
const AGAIN_AFTER: Duration = Duration::from_secs(1);

/// The headers which change what an answer looks like.
const HEADERS_OF_AN_ANSWER: [&str; 5] = [
    "content-type",
    header::CONTENT_TYPE_RESPONSE,
    header::RESPONSE_CASE,
    header::RESPONSE_OBJECT_TYPE,
    header::GET_ENCRYPTED_DATA,
];
/// The headers which say which person of an API user asks.
const HEADERS_OF_A_PERSON: [&str; 5] = [
    header::AUTHORIZATION_AM_USER,
    header::AUTHORIZATION_AWS,
    header::AUTHORIZATION_GOOGLE,
    header::AUTHORIZATION_AZURE,
    header::AUTHORIZATION_CUSTOM,
];

/// An answer which was kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    /// The body, as it was sent.
    pub body: String,
    /// The HTTP status it was sent with.
    pub status: Option<u16>,
    /// The kind of content it is (`application/json`, `text/xml`).
    pub content_type: Option<String>,
}

/// The Redis of the cached answers.
#[derive(Default)]
pub struct Answers {
    /// The Redis of the settings of the server (`redisExternal`).
    of_settings: Option<RedisSettings>,
    /// The Redis in use, and its connection.
    current: parking_lot::RwLock<Arc<Current>>,
}

/// A Redis of the cached answers, and its connection once it is made. The Redis which takes its place starts afresh :
/// the tries which failed on this one do not count for it.
#[derive(Default)]
struct Current {
    settings: Option<RedisSettings>,
    /// The connection, once it is made : it makes itself again whenever it breaks.
    connection: OnceLock<ConnectionManager>,
    /// Held by who tries to make the connection : one try at a time.
    making: tokio::sync::Mutex<()>,
    /// When the last try failed, while the connection is not made.
    failed: parking_lot::Mutex<Option<Instant>>,
}

impl std::fmt::Debug for Answers {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Answers").field("configured", &self.is_configured()).finish_non_exhaustive()
    }
}

impl Answers {
    /// The cache of an installation, with the Redis its settings name (`redisExternal`), until the settings of the
    /// root user are read ([`follow_root_settings`]).
    #[must_use]
    pub fn new(settings: Option<RedisSettings>) -> Self {
        let current = Current { settings: settings.clone(), ..Current::default() };
        Self { of_settings: settings, current: parking_lot::RwLock::new(Arc::new(current)) }
    }

    /// The Redis in use.
    fn current(&self) -> Arc<Current> {
        Arc::clone(&self.current.read())
    }

    /// The Redis in use : the one of the root user, else the one of the settings of the server.
    #[must_use]
    pub fn settings(&self) -> Option<RedisSettings> {
        self.current().settings.clone()
    }

    /// Uses the Redis of the root user (`of_root`), or the one of the settings of the server when the root user names
    /// none. A Redis which changed is connected to anew on its next use, and the old connection goes once nothing
    /// uses it. Whether the Redis changed.
    pub fn use_root(&self, of_root: Option<RedisSettings>) -> bool {
        let wanted = of_root.filter(|settings| !settings.nodes.is_empty()).or_else(|| self.of_settings.clone());
        let mut current = self.current.write();
        if current.settings == wanted {
            return false;
        }
        *current = Arc::new(Current { settings: wanted, ..Current::default() });
        true
    }

    /// Why answers can not be kept by this backend yet, when they can not.
    #[must_use]
    pub fn unavailable(&self) -> Option<&'static str> {
        match &self.current().settings {
            None => Some("cache settings of the root user"),
            Some(settings) if settings.nodes.len() > 1 => Some("cached answers on a Redis cluster"),
            Some(settings) if settings.nodes.is_empty() => Some("cache settings of the root user"),
            Some(_) => None,
        }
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
    pub(crate) async fn connection(&self) -> Option<ConnectionManager> {
        let current = self.current();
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

    /// The answer kept under a key. An answer of a group ([`group_of`]) is one only while the index of its group
    /// holds its key : what another server kept there, or this one before its groups had an index, is no answer.
    pub async fn get(&self, key: &str) -> Option<Kept> {
        let mut connection = self.connection().await?;
        let mut read = redis::pipe();
        read.cmd("MGET").arg(key).arg(format!("{key}{META}"));
        let group = group_of(key);
        if let Some(group) = group {
            read.cmd("SISMEMBER").arg(index_of(group)).arg(key);
        }
        let said: Vec<redis::Value> =
            tokio::time::timeout(PATIENCE, read.query_async(&mut connection)).await.ok()?.ok()?;
        let mut said = said.into_iter();
        let (body, meta): (Option<String>, Option<String>) = redis::from_redis_value(said.next()?).ok()?;
        if group.is_some() && !redis::from_redis_value::<bool>(said.next()?).ok()? {
            return None;
        }
        let body = body.filter(|body| !body.is_empty())?;
        let meta = meta.and_then(|text| am_value::json::parse(&text).ok());
        let meta = meta.as_ref().and_then(Bson::as_document);
        let status = meta
            .and_then(|meta| meta.get("statusCode"))
            .and_then(am_value::js::value::as_number)
            .filter(|code| (100.0..600.0).contains(code))
            .map(|code| {
                #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "the range is checked")]
                let code = code as u16;
                code
            });
        let content_type = meta
            .and_then(|meta| meta.get_document("headers").ok())
            .and_then(|headers| headers.get_str(header::CONTENT_TYPE_RESPONSE).ok())
            .map(str::to_owned);
        Some(Kept { body, status, content_type })
    }

    /// Keeps an answer under a key, unless it is too long.
    pub async fn put(&self, key: &str, kept: &Kept) {
        let current = self.current();
        let settings = current.settings.as_ref();
        let most = settings.and_then(|settings| settings.max_chars_res_to_cache).filter(|most| *most > 0);
        let most = most.map_or(MAX_CHARS, |most| usize::try_from(most).unwrap_or(usize::MAX));
        if !fits(&kept.body, most) {
            return;
        }
        let Some(mut connection) = self.connection().await else { return };
        let seconds =
            settings.and_then(|settings| settings.redis_value_expire_in_seconds).filter(|seconds| *seconds > 0);
        let seconds = seconds.unwrap_or(EXPIRE_SECONDS);
        let mut meta = Document::new();
        meta.insert("statusCode", i32::from(kept.status.unwrap_or(200)));
        let mut headers = Document::new();
        headers.insert(header::CONTENT_TYPE_RESPONSE, kept.content_type.clone().unwrap_or_default());
        meta.insert("headers", headers);
        // The key goes in the index of its group with the answer, at once : an answer is never there without it.
        let mut write = redis::pipe();
        write.atomic();
        write.cmd("SET").arg(key).arg(&kept.body).arg("EX").arg(seconds).ignore();
        write
            .cmd("SET")
            .arg(format!("{key}{META}"))
            .arg(am_value::json::document_to_string(&meta))
            .arg("EX")
            .arg(seconds)
            .ignore();
        if let Some(group) = group_of(key) {
            let index = index_of(group);
            write.cmd("SADD").arg(&index).arg(key).ignore();
            // The index lasts as long as the last answer it names.
            write.cmd("EXPIRE").arg(&index).arg(seconds).ignore();
        }
        let written: Result<redis::RedisResult<()>, _> =
            tokio::time::timeout(PATIENCE, write.query_async(&mut connection)).await;
        if let Ok(Err(error)) = written {
            tracing::warn!(%error, "an answer could not be kept");
        }
    }

    /// Whether the settings name a Redis for the answers (`!!DH.redisExternal`).
    #[must_use]
    pub fn is_configured(&self) -> bool {
        self.current().settings.as_ref().is_some_and(|settings| !settings.nodes.is_empty())
    }

    /// Every key which matches a pattern, in the order Redis lists them (`KEYS`), but the indexes of the groups of
    /// answers, which are no keys of anybody. Nothing without a cache.
    pub async fn listed(&self, pattern: &str) -> Option<Vec<String>> {
        let mut connection = self.connection().await?;
        let mut list = redis::cmd("KEYS");
        list.arg(pattern);
        let keys: Vec<String> = tokio::time::timeout(PATIENCE, list.query_async(&mut connection)).await.ok()?.ok()?;
        Some(keys.into_iter().filter(|key| !key.ends_with(INDEX)).collect())
    }

    /// Sets the text of a key (`RedisUtils.setValue`), for the seconds given, as a text Redis reads. Nothing
    /// without a cache.
    ///
    /// # Errors
    ///
    /// What Redis said, when it refused the value, or that it did not answer.
    pub async fn set(&self, key: &str, value: &str, seconds: Option<&str>) -> Result<(), redis::RedisError> {
        let Some(mut connection) = self.connection().await else { return Ok(()) };
        let mut write = redis::cmd("SET");
        write.arg(key).arg(value);
        if let Some(seconds) = seconds {
            write.arg("EX").arg(seconds);
        }
        match tokio::time::timeout(PATIENCE, write.query_async::<()>(&mut connection)).await {
            Ok(written) => written,
            Err(_) => Err(redis::RedisError::from((redis::ErrorKind::Io, "Command timed out"))),
        }
    }

    /// The text of a key and the seconds it is kept for (`GET`, `TTL`) : no text when the key is not there or
    /// holds no text. Nothing without a cache.
    pub async fn text_and_ttl(&self, key: &str) -> Option<(Option<String>, Option<i64>)> {
        let mut connection = self.connection().await?;
        let mut read = redis::cmd("GET");
        read.arg(key);
        let text = match tokio::time::timeout(PATIENCE, read.query_async::<Option<String>>(&mut connection)).await {
            Ok(Ok(text)) => text,
            _ => None,
        };
        let mut ttl = redis::cmd("TTL");
        ttl.arg(key);
        let ttl =
            tokio::time::timeout(PATIENCE, ttl.query_async::<i64>(&mut connection)).await.ok().and_then(Result::ok);
        Some((text, ttl))
    }

    /// The values of keys, in their order : `None` for a key which is not there. Nothing without a cache.
    pub async fn values(&self, keys: &[String]) -> Option<Vec<Option<String>>> {
        if keys.is_empty() {
            return Some(Vec::new());
        }
        let mut connection = self.connection().await?;
        let mut read = redis::cmd("MGET");
        read.arg(keys);
        tokio::time::timeout(PATIENCE, read.query_async(&mut connection)).await.ok()?.ok()
    }

    /// Runs commands one after the other, and gives what the cache said to each : a text, a number, or `null`.
    /// Nothing without a cache, or when a command failed.
    pub async fn steps(&self, commands: Vec<redis::Cmd>) -> Option<Vec<Bson>> {
        let mut connection = self.connection().await?;
        let mut pipe = redis::pipe();
        for command in commands {
            pipe.add_command(command);
        }
        let said: Vec<redis::Value> =
            tokio::time::timeout(PATIENCE, pipe.query_async(&mut connection)).await.ok()?.ok()?;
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
        let Some(mut connection) = self.connection().await else { return };
        let mut forget = redis::cmd("DEL");
        forget.arg(keys);
        let forgotten: Result<redis::RedisResult<i64>, _> =
            tokio::time::timeout(PATIENCE, forget.query_async(&mut connection)).await;
        if let Ok(Err(error)) = forgotten {
            tracing::warn!(%error, "keys of the cache could not be removed");
        }
    }

    /// Drops the answers whose keys match a pattern (`...:customers:*`), or the one of a key. Gives the number
    /// of keys which were found (`removeKeysAsync`) : two for an answer, its text and what is known about it.
    ///
    /// A pattern is looked for among every key Redis holds, [`SCAN_COUNT`] at a time. Every call to Redis has
    /// [`PATIENCE`] : a Redis which does not answer ends the drop there, a Redis of many keys is gone through to its
    /// end, else the answers it keeps after the pattern was given up on are given as they are, until they expire.
    pub async fn remove(&self, pattern: &str) -> u64 {
        let Some(mut connection) = self.connection().await else { return 0 };
        // The answers of a group, or of a part of it, are named by its index : no other key is looked at.
        if let Some((group, start)) = indexed(pattern) {
            let mut drop = redis::cmd("EVAL");
            drop.arg(DROP_FROM_INDEX).arg(1).arg(index_of(group)).arg(start).arg(META);
            let dropped = tokio::time::timeout(PATIENCE, drop.query_async::<u64>(&mut connection)).await;
            return match dropped {
                Ok(Ok(found)) => found,
                Ok(Err(error)) => {
                    tracing::warn!(%error, pattern, "kept answers could not be dropped");
                    0
                }
                Err(_) => {
                    tracing::warn!(pattern, "kept answers could not be dropped : Redis did not answer");
                    0
                }
            };
        }
        let mut found: u64 = 0;
        let scan = async {
            // One key is removed by its name : looking for it among all the keys takes as long as there are
            // keys.
            if !pattern.contains(['*', '?', '[', '\\']) {
                found = patiently(&mut connection, redis::cmd("DEL").arg(pattern)).await?;
                return Ok(());
            }
            let mut cursor: u64 = 0;
            loop {
                let mut scan = redis::cmd("SCAN");
                scan.arg(cursor).arg("MATCH").arg(pattern).arg("COUNT").arg(SCAN_COUNT);
                let (next, keys): (u64, Vec<String>) = patiently(&mut connection, &scan).await?;
                if !keys.is_empty() {
                    found += keys.len() as u64;
                    let _: i64 = patiently(&mut connection, redis::cmd("DEL").arg(&keys)).await?;
                }
                if next == 0 {
                    return Ok::<(), redis::RedisError>(());
                }
                cursor = next;
            }
        };
        if let Err(error) = scan.await {
            tracing::warn!(%error, pattern, "kept answers could not be dropped");
        }
        found
    }
}

/// What the key of the index of a group of answers ends with ([`group_of`]).
const INDEX: &str = ":__kept";

/// Drops the answers an index names, and their facts (`ARGV[2]` : what their keys end with), in one step : those whose
/// keys start with `ARGV[1]`, and the index with them when that is empty (all of them). Gives how many keys were found.
const DROP_FROM_INDEX: &str = r"
        local found = 0
        for _, key in ipairs(redis.call('SMEMBERS', KEYS[1])) do
            if ARGV[1] == '' or string.sub(key, 1, #ARGV[1]) == ARGV[1] then
                found = found + redis.call('DEL', key, key .. ARGV[2])
                if ARGV[1] ~= '' then
                    redis.call('SREM', KEYS[1], key)
                end
            end
        end
        if ARGV[1] == '' then
            redis.call('DEL', KEYS[1])
        end
        return found
        ";

/// The group the answer of a key belongs to, which keeps an index of the keys of its answers : the table of an API of
/// a table (`AM:temp:user:<account>:instance-api:<instance>:<database>:<table>`), a custom API or a system API (`AM:temp:user:<account>:custom-api:<id>`). `None` for any other key. A name which
/// holds a `:` makes the group shorter than its table : the index then holds the answers of more than the table, and
/// what is dropped of it is told apart by the start of the keys ([`indexed`]).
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

/// The key of the index of a group.
fn index_of(group: &str) -> String {
    format!("{group}{INDEX}")
}

/// The group whose index names the answers a pattern drops, and the start their keys have (empty : all of the
/// group) : for a pattern which is the start of the keys of a group, or of a part of one, followed by `:*`. `None` for
/// a pattern of more than a group (an instance, an account), which is looked for among all the keys.
fn indexed(pattern: &str) -> Option<(&str, &str)> {
    let start = pattern.strip_suffix(":*")?;
    if start.contains(['*', '?', '[', ']', '\\']) {
        return None;
    }
    // The group of a key of the pattern : the start itself, or a part of it.
    let group = group_of(&pattern[..pattern.len() - 1])?;
    if group == start {
        return Some((group, ""));
    }
    // Some of the answers of the group : the ones whose keys continue the start.
    (start.len() > group.len()).then_some((group, &pattern[..pattern.len() - 1]))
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
    if app.answers.use_root(of_root) {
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

/// The key the answers of a table are kept under (`getRedisKeyCollection`) : every answer of the table has a key
/// which starts with it.
#[must_use]
pub fn table_key(am: &AmData) -> String {
    let user = am.common.user_id().map(|id| id.to_hex()).unwrap_or_default();
    let instance = am.instance.get_str("name").unwrap_or_default();
    let parts = [
        "AM:temp:user",
        &user,
        "instance-api",
        instance,
        am.common.base_param("dbUser"),
        am.common.base_param("collection"),
    ];
    parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(":")
}

/// The hash of who asks and what is asked (`getRedisKey`). The order of the parts of a query, of the properties
/// of a body and of the headers does not change it. An API of a table is asked by its parameters and its query,
/// any other API by its URL. `api` names the API of a table when its parameters and its body are the ones of another
/// API of the table.
fn hash_of_asked(am: &Common, request: &ApiRequest, of_table: bool, api: Option<&str>) -> String {
    let picked = |names: &[&str]| -> Document {
        names
            .iter()
            .filter_map(|name| request.headers.get(*name).map(|value| ((*name).to_owned(), value.clone())))
            .collect()
    };
    let mut asked = Document::new();
    let api_user = am.api_user.as_ref().and_then(|user| user.document.get("_id")).cloned();
    asked.insert("apiUserId", api_user.unwrap_or_else(|| Bson::String(String::new())));
    asked.insert("headers", picked(&HEADERS_OF_AN_ANSWER));
    asked.insert("personTokens", picked(&HEADERS_OF_A_PERSON));
    asked.insert("body", request.body.clone());
    if of_table {
        asked.insert("url", "");
        asked.insert("query", request.query.clone());
        // The parameters of the path as the request is understood : the database by both its names, the table
        // with its schema, the method.
        asked.insert("params", am.base_params.clone());
    } else {
        asked.insert("url", request.url.clone());
        asked.insert("query", "");
        asked.insert("params", "");
    }
    if let Some(api) = api {
        asked.insert("api", api);
    }
    let sorted = sorted_object(&Bson::Document(asked));
    am_crypto::hash::sha256_hex(am_value::json::to_string(&sorted).as_bytes())
}

/// The key the answer of a request is kept under (`getRedisKey`) : the key of its table, and the hash of who
/// asks and what is asked.
///
/// A count is asked with the body of a query of rows, by the same parameters : its key names it, else the one who
/// counts is answered with the rows kept for a query, and the one who queries with a number. The other APIs keep the
/// keys of the Node.js backend.
#[must_use]
pub fn key(am: &AmData, request: &ApiRequest) -> String {
    let api = (am.kind.kind == crate::consts::InstanceApiKind::Count).then_some("count");
    format!("{}:{}", table_key(am), hash_of_asked(&am.common, request, true, api))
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
    format!("{}:{}", system_api_key(am, api_id), hash_of_asked(am, request, false, None))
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
    format!("{}:{}", custom_api_key(am), hash_of_asked(am, request, false, None))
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

/// An object with its keys in order, and so the objects in it (`SortObjectByKeys`). Lists are sorted too, by
/// what their items print as. What is no object, or an empty one, is an empty object.
fn sorted_object(value: &Bson) -> Bson {
    let Bson::Document(object) = value else { return Bson::Document(Document::new()) };
    if object.is_empty() {
        return Bson::Document(Document::new());
    }
    let mut keys: Vec<&String> = object.keys().collect();
    keys.sort_by(|left, right| left.encode_utf16().cmp(right.encode_utf16()));
    let mut out = Document::new();
    for key in keys {
        let sorted = match &object[key] {
            Bson::Array(items) => {
                let mut items: Vec<Bson> = items
                    .iter()
                    .map(|item| if is_filled_object(item) { sorted_object(item) } else { item.clone() })
                    .collect();
                // Each item is printed once : the ids a deep populate asks for are thousands.
                items.sort_by_cached_key(|item| to_text(item).encode_utf16().collect::<Vec<u16>>());
                Bson::Array(items)
            }
            inner if is_filled_object(inner) => sorted_object(inner),
            other => other.clone(),
        };
        out.insert(key.clone(), sorted);
    }
    Bson::Document(out)
}

/// An object which holds something. An id is no object here : it stays as it is.
fn is_filled_object(value: &Bson) -> bool {
    matches!(value, Bson::Document(_)) && !is_empty(value)
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    fn request(headers: Document, query: Document) -> ApiRequest {
        ApiRequest { headers, query: Bson::Document(query), ..ApiRequest::default() }
    }

    #[test]
    fn objects_are_sorted_through_and_through() {
        let sorted = sorted_object(
            &bson!({ "b": 1, "a": { "z": [3, 1, 2], "y": { "d": 1, "c": 2 } }, "c": [{ "q": 1, "p": 2 }], "e": {}, "f": [] }),
        );
        assert_eq!(
            am_value::json::to_string(&sorted),
            r#"{"a":{"y":{"c":2,"d":1},"z":[1,2,3]},"b":1,"c":[{"p":2,"q":1}],"e":{},"f":[]}"#
        );
        assert_eq!(am_value::json::to_string(&sorted_object(&bson!("text"))), "{}");
        // A list is sorted by what its items print as.
        assert_eq!(
            am_value::json::to_string(&sorted_object(&bson!({ "a": [10, 9, "b", true] }))),
            r#"{"a":[10,9,"b",true]}"#
        );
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

    #[test]
    fn the_group_of_an_answer_is_its_table_or_its_api() {
        let table = format!("AM:temp:user:{ACCOUNT}:instance-api:shop:main_x1:orders");
        assert_eq!(group_of(&format!("{table}:5f2c")), Some(table.as_str()));
        // A table whose name holds a `:` (`orders:2024`) is in the group of the start of its name.
        assert_eq!(group_of(&format!("{table}:2024:5f2c")), Some(table.as_str()));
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
    fn a_pattern_of_a_group_or_of_a_part_of_one_is_dropped_through_its_index() {
        let table = format!("AM:temp:user:{ACCOUNT}:instance-api:shop:main_x1:orders");
        assert_eq!(indexed(&format!("{table}:*")), Some((table.as_str(), "")));
        // A table whose name holds a `:` (`orders:2024`) : a part of the group of the start of its name.
        let longer = format!("{table}:2024:");
        assert_eq!(indexed(&format!("{longer}*")), Some((table.as_str(), longer.as_str())));
        let custom = format!("AM:temp:user:{ACCOUNT}:custom-api:report");
        assert_eq!(indexed(&format!("{custom}:*")), Some((custom.as_str(), "")));
        // More than a group : every key is looked at.
        for broader in [
            format!("AM:temp:user:{ACCOUNT}:instance-api:shop:*"),
            format!("AM:temp:user:{ACCOUNT}:custom-api:*"),
            format!("AM:temp:user:{ACCOUNT}:*"),
            "AM:temp:user*".to_owned(),
        ] {
            assert_eq!(indexed(&broader), None, "{broader}");
        }
        // Not the start of keys followed by `:*`, or a start which is a pattern itself.
        assert_eq!(indexed(&format!("{table}:5f2c")), None);
        assert_eq!(indexed(&format!("{table}5*")), None);
        assert_eq!(indexed(&format!("{table}:[ab]:*")), None);
        assert_eq!(indexed(&format!("{table}:?:*")), None);
    }

    #[tokio::test]
    async fn answers_are_named_by_the_index_of_their_group_and_dropped_through_it() {
        let Some(redis) = std::env::var("AM_TEST_REDIS").ok().filter(|redis| !redis.is_empty()) else { return };
        let (host, port) = redis.rsplit_once(':').expect("host:port");
        let answers = Answers::new(Some(of_node(host, port.parse::<u16>().expect("a port"))));
        let account = uuid::Uuid::new_v4().simple().to_string();
        let table = format!("AM:temp:user:{account}:instance-api:shop:main:orders");
        let kept = |body: &str| Kept { body: body.to_owned(), status: Some(200), content_type: None };
        let (one, two, longer) = (format!("{table}:h1"), format!("{table}:h2"), format!("{table}:2024:h3"));
        for key in [&one, &two, &longer] {
            answers.put(key, &kept(key)).await;
        }
        assert_eq!(answers.get(&one).await.map(|kept| kept.body), Some(one.clone()));
        assert_eq!(answers.get(&longer).await.map(|kept| kept.body), Some(longer.clone()));
        // What another server kept there, without the index, is no answer.
        let mut connection = answers.connection().await.expect("a connection");
        let foreign = format!("{table}:h4");
        let _: () = redis::cmd("SET").arg(&foreign).arg("stale").query_async(&mut connection).await.expect("set");
        assert_eq!(answers.get(&foreign).await, None);
        // The index is no key of anybody.
        let listed = answers.listed(&format!("AM:temp:user:{account}:*")).await.expect("listed");
        assert!(!listed.is_empty() && listed.iter().all(|key| !key.ends_with(INDEX)), "{listed:?}");

        // The answers of a table whose name holds a `:` (`orders:2024`), then of the whole group : the answer and its
        // facts each.
        assert_eq!(answers.remove(&format!("{table}:2024:*")).await, 2);
        assert_eq!(answers.get(&longer).await, None);
        assert!(answers.get(&one).await.is_some());
        assert_eq!(answers.remove(&format!("{table}:*")).await, 4);
        assert_eq!(answers.get(&one).await, None);
        assert_eq!(answers.get(&two).await, None);
        let exists = |key: String| {
            let mut connection = connection.clone();
            async move { redis::cmd("EXISTS").arg(key).query_async::<i64>(&mut connection).await.expect("exists") }
        };
        assert_eq!(exists(format!("{one}{META}")).await, 0);
        assert_eq!(exists(index_of(&table)).await, 0);
        // What the index did not name stays, until it expires.
        assert_eq!(exists(foreign.clone()).await, 1);

        // Kept again after the drop ; a pattern of more than a group looks at every key, the index too.
        answers.put(&one, &kept("again")).await;
        assert_eq!(answers.get(&one).await.map(|kept| kept.body), Some("again".to_owned()));
        assert_eq!(answers.remove(&format!("AM:temp:user:{account}:*")).await, 4);
        assert_eq!(exists(index_of(&table)).await, 0);
        assert_eq!(exists(foreign).await, 0);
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
        let key = format!("am-core-test:cache:{}", uuid::Uuid::new_v4().simple());
        let kept = Kept { body: "[]".to_owned(), status: Some(200), content_type: Some("application/json".to_owned()) };
        answers.put(&key, &kept).await;
        assert_eq!(answers.get(&key).await, Some(kept));
        answers.forget(&[format!("{key}{META}"), key]).await;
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
