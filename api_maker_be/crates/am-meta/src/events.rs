//! Cache events between the processes of one installation.
//!
//! Every process keeps its own copy of what it read from API Maker's collections. A process which writes a
//! collection tells the others on the Redis channel `NODE_CACHE_EVENTS`, and each of them drops its copy. The
//! messages are the ones the Node.js backend publishes and understands, so processes of both kinds can serve the
//! same installation and never see each other's stale data.
//!
//! What every process of the installation has to do is said on the channel `CLUSTER_EVENTS` ([`ClusterEvent`]).
//! The one heard here : the connections to the database server of an instance are to
//! be made anew, because the server is another one now.

use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt as _;
use redis::AsyncCommands as _;
use serde::{Deserialize, Serialize};

use crate::cache::MetaCache;

/// Wait between two attempts to subscribe. Until one succeeds, everything this process remembers is said to be old this often :
/// less than half the time after which a change is told once more (`ONCE_MORE_AFTER` of am-core), so nothing remembered before a
/// change is left when that comes.
pub const RETRY_AFTER: Duration = Duration::from_secs(2);
/// After so long without a word the connection is asked whether it is still there.
const LOOK_AFTER: Duration = Duration::from_secs(10);
/// How long an answer may take. (A Redis which has a lot to do can say nothing for seconds.)
const PATIENCE: Duration = Duration::from_secs(10);

/// A client for one Redis server.
///
/// # Errors
///
/// When the host is not a valid address.
pub fn client(host: &str, port: u16, password: &str) -> redis::RedisResult<redis::Client> {
    use redis::IntoConnectionInfo as _;
    let mut info = redis::ConnectionAddr::Tcp(host.to_owned(), port).into_connection_info()?;
    if !password.is_empty() {
        let settings = info.redis_settings().clone().set_password(password);
        info = info.set_redis_settings(settings);
    }
    redis::Client::open(info)
}

/// Applies the cache events of the other processes to `cache`, for as long as the process runs.
///
/// The cache is on only while the channel is subscribed : events published while this process could not hear
/// them would leave stale data behind, so it reads from the database until it hears again.
pub async fn listen(client: redis::Client, cache: Arc<MetaCache>, own_process_id: String) {
    let patience = Patience { again: RETRY_AFTER, quiet: LOOK_AFTER, answer: PATIENCE };
    listen_with(&client, &cache, &own_process_id, patience).await;
}

/// How long who listens waits for what : [`RETRY_AFTER`], [`LOOK_AFTER`] and [`PATIENCE`].
#[derive(Debug, Clone, Copy)]
struct Patience {
    again: Duration,
    quiet: Duration,
    answer: Duration,
}

async fn listen_with(client: &redis::Client, cache: &MetaCache, own_process_id: &str, patience: Patience) {
    cache.set_enabled(false);
    let mut pause = Duration::ZERO;
    // Whether this Redis says something when a connection which is subscribed asks it.
    let mut answers = false;
    loop {
        let subscribed = async {
            tokio::time::sleep(pause).await;
            subscribed(client, patience).await
        };
        let (mut asks, mut messages) = while_deaf(cache, patience.again, subscribed).await;
        cache.set_enabled(true);
        tracing::info!("listening to the cache events of the other processes");
        hear(cache, own_process_id, patience, (&mut asks, &mut messages), &mut answers).await;
        cache.set_enabled(false);
        tracing::warn!("the connection for cache events was lost : reading without the cache until it is back");
        pause = patience.again;
    }
}

/// Waits for something while nobody can be heard. Not only the cache follows from the collections : whoever remembers something
/// else is told again and again that it can be old.
async fn while_deaf<T>(cache: &MetaCache, again: Duration, what: impl Future<Output = T>) -> T {
    let mut what = std::pin::pin!(what);
    loop {
        match tokio::time::timeout(again, &mut what).await {
            Ok(done) => return done,
            Err(_) => cache.set_enabled(false),
        }
    }
}

/// Does what the others say, until the connection ends.
///
/// One can end without a word : a firewall forgets it, or the machine of Redis is gone. Nothing would ever be heard again then,
/// and this process would go on with what it knew. So a connection which was quiet for a while is asked whether it is still
/// there. (An error is an answer too : not every user of Redis may ask that. A Redis which never answered it, `answers`, is not
/// taken for one which is gone.)
async fn hear(
    cache: &MetaCache,
    own_process_id: &str,
    patience: Patience,
    (asks, messages): (&mut redis::aio::PubSubSink, &mut redis::aio::PubSubStream),
    answers: &mut bool,
) {
    // (Asked at once the first time : it is known then whether it answers.)
    let mut quiet = Duration::ZERO;
    loop {
        let message = match tokio::time::timeout(quiet, messages.next()).await {
            Ok(message) => message,
            Err(_) => tokio::select! {
                message = messages.next() => message,
                answer = tokio::time::timeout(patience.answer, asks.ping::<redis::Value>()) => {
                    if answer.is_err() && *answers {
                        return;
                    }
                    *answers |= answer.is_ok();
                    quiet = patience.quiet;
                    continue;
                }
            },
        };
        let Some(message) = message else { return };
        heard(cache, own_process_id, message.get_channel_name(), message.get_payload_bytes());
        quiet = patience.quiet;
    }
}

/// Does what one message of the channels says.
///
/// What an event starts in this process (who asked the cache to hear of the pools of an instance, of the sandboxes
/// of an account, of a table) may panic. The events are heard on one task for the whole life of the process : a
/// panic there would end it, with the cache left on and deaf, serving what it kept for ever. So the panic stops
/// here, the next event is heard, and since nobody knows how far this one got, everything this process kept goes.
fn heard(cache: &MetaCache, own_process_id: &str, channel: &str, payload: &[u8]) {
    let applied = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if channel == CLUSTER_CHANNEL {
            // (The pages this process dropped are made anew since : they are not dropped twice.)
            if let Some(event) = ClusterEvent::from_message(payload)
                && (event.kind != PAGES_DROPPED || event.unique_process_id.as_deref() != Some(own_process_id))
            {
                event.apply(cache);
            }
        } else if let Some(event) = CacheEvent::from_message(payload) {
            event.apply(cache, own_process_id);
        }
    }));
    if applied.is_err() {
        tracing::error!(
            channel,
            "what an event of the other processes started here panicked : everything this process kept is dropped"
        );
        // Who hears of what is dropped may be what panicked : not a second time.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cache.invalidate_all()));
    }
}

/// A connection which is subscribed, however many attempts it takes.
async fn subscribed(client: &redis::Client, patience: Patience) -> (redis::aio::PubSubSink, redis::aio::PubSubStream) {
    loop {
        match tokio::time::timeout(patience.answer, subscribe(client)).await {
            Ok(Ok(subscribed)) => return subscribed,
            Ok(Err(error)) => {
                tracing::warn!(%error, "cache events can not be subscribed : reading without the cache");
            }
            Err(_) => tracing::warn!("the Redis of the cache events does not answer : reading without the cache"),
        }
        tokio::time::sleep(patience.again).await;
    }
}

async fn subscribe(client: &redis::Client) -> redis::RedisResult<(redis::aio::PubSubSink, redis::aio::PubSubStream)> {
    let mut pubsub = client.get_async_pubsub().await?;
    pubsub.subscribe(CHANNEL).await?;
    pubsub.subscribe(CLUSTER_CHANNEL).await?;
    Ok(pubsub.split())
}

/// Tells the other processes that this one wrote `collection`.
///
/// # Errors
///
/// When Redis does not take the message. The caller's own cache is not affected.
pub async fn publish<C>(connection: &mut C, event: &CacheEvent) -> redis::RedisResult<()>
where
    C: redis::aio::ConnectionLike + Send + Sync,
{
    connection.publish::<_, _, ()>(CHANNEL, event.to_message()).await
}

/// The Redis channel of the cache events.
pub const CHANNEL: &str = "NODE_CACHE_EVENTS";

/// The Redis channel of what every process of the installation is told to do.
pub const CLUSTER_CHANNEL: &str = "CLUSTER_EVENTS";

/// The kind of [`ClusterEvent`] which says that the connections to the database server of an instance are to be
/// made anew (`DESTROY_POOL_OF_INSTANCE`).
const POOL_DESTROYED: &str = "DESTROY_POOL_OF_INSTANCE";
/// The kind of [`ClusterEvent`] which says that the sandboxes of an account are to be made anew
/// (`REMOVE_SANDBOX_OF_ADMIN_USER`) : its packages, its settings or its process initializers changed.
const SANDBOXES_REMOVED: &str = "REMOVE_SANDBOX_OF_ADMIN_USER";
/// The kind of [`ClusterEvent`] which says that the kept pages of an SSR website with some tags are to be dropped
/// (`ctx.revalidate`). Its data names the website and the tags ; without a website every kept page is meant. The process
/// which says it dropped its own already.
pub const PAGES_DROPPED: &str = "SSR_PAGES_DROPPED";

/// One message of the channel of the cluster (`IClusterEvent`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClusterEvent {
    /// The id of the publishing process.
    #[serde(rename = "_id", default)]
    pub id: Option<String>,
    /// `AM` or `STORE` : the product of the publishing process.
    pub be_type: String,
    /// What is to be done.
    #[serde(rename = "type")]
    pub kind: String,
    /// Id of the publishing process.
    #[serde(default)]
    pub unique_process_id: Option<String>,
    /// What it is about.
    #[serde(default)]
    pub data: serde_json::Value,
}

impl ClusterEvent {
    /// An event of the cluster of any kind, with its data (`publishClusterEvent`).
    #[must_use]
    pub fn of_kind(kind: &str, data: serde_json::Value, unique_process_id: &str) -> Self {
        Self {
            id: Some(unique_process_id.to_owned()),
            be_type: "AM".to_owned(),
            kind: kind.to_owned(),
            unique_process_id: Some(unique_process_id.to_owned()),
            data,
        }
    }

    /// The event which says that the connections to the database server of an instance are to be made anew.
    #[must_use]
    pub fn pool_destroyed(instance: &str, unique_process_id: &str) -> Self {
        let mut data = serde_json::Map::new();
        data.insert("instanceId".to_owned(), serde_json::Value::String(instance.to_owned()));
        Self {
            id: Some(unique_process_id.to_owned()),
            be_type: "AM".to_owned(),
            kind: POOL_DESTROYED.to_owned(),
            unique_process_id: Some(unique_process_id.to_owned()),
            data: serde_json::Value::Object(data),
        }
    }

    /// The event which says that the kept pages of a website with one of these tags are to be dropped, or every kept
    /// page of every website.
    #[must_use]
    pub fn pages_dropped(website: Option<&str>, tags: &[String], unique_process_id: &str) -> Self {
        let data =
            website.map_or_else(|| serde_json::json!({}), |id| serde_json::json!({ "website": id, "tags": tags }));
        Self::of_kind(PAGES_DROPPED, data, unique_process_id)
    }

    /// The texts of a list of its data.
    fn texts(&self, name: &str) -> Vec<String> {
        let listed = self.data.get(name).and_then(serde_json::Value::as_array);
        listed.map_or_else(Vec::new, |texts| {
            texts.iter().filter_map(serde_json::Value::as_str).map(str::to_owned).collect()
        })
    }

    /// Does what the event says, as far as this process keeps something it is about. Returns whether it did.
    /// The events of this process itself count too, as they do for a process of the Node.js backend.
    pub fn apply(&self, cache: &MetaCache) -> bool {
        if self.be_type == "AM" && self.kind == SANDBOXES_REMOVED {
            let account = match self.data.get("adminId") {
                Some(serde_json::Value::String(id)) => id.clone(),
                // An id the Node.js backend publishes as it is : an ObjectId is its text.
                Some(other) => other.to_string().trim_matches('"').to_owned(),
                None => return false,
            };
            cache.sandboxes_removed(&account);
            return true;
        }
        if self.be_type == "AM" && self.kind == PAGES_DROPPED {
            cache.pages_dropped(self.data.get("website").and_then(serde_json::Value::as_str), &self.texts("tags"));
            return true;
        }
        if self.be_type != "AM" || self.kind != POOL_DESTROYED {
            return false;
        }
        let Some(instance) = self.data.get("instanceId").and_then(serde_json::Value::as_str) else { return false };
        cache.pools_destroyed(instance);
        true
    }

    /// Reads a message of the channel. `None` for text which is not an event.
    #[must_use]
    pub fn from_message(message: &[u8]) -> Option<Self> {
        serde_json::from_slice(message).ok()
    }

    /// The message to publish.
    #[must_use]
    pub fn to_message(&self) -> String {
        serde_json::to_string(self).unwrap_or_default() // texts only : this never fails.
    }
}

/// Tells every process of the installation what `event` says.
///
/// # Errors
///
/// When Redis does not take the message.
pub async fn publish_to_cluster<C>(connection: &mut C, event: &ClusterEvent) -> redis::RedisResult<()>
where
    C: redis::aio::ConnectionLike + Send + Sync,
{
    connection.publish::<_, _, ()>(CLUSTER_CHANNEL, event.to_message()).await
}

/// Prefix of the keys the Node.js backend files its cached reads under : `AM:temp:internal:<collection>`.
const KEY_PREFIX: &str = "AM:temp:internal:";

/// What happened to the cache of the process which published the event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CacheEventKind {
    /// Everything was dropped.
    FlushAll,
    /// One collection was dropped.
    RemoveCollectionCache,
    /// One cached answer was dropped.
    RemoveKey,
    /// The cached users of one table, kept for database tokens, were dropped.
    RemoveDbTokenCacheOfTable,
    /// Another kind, which says nothing about API Maker's collections.
    #[serde(other)]
    Other,
}

/// Further data of an event.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheEventData {
    /// The key the event is about.
    #[serde(default)]
    pub key: String,
}

/// One message of the channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheEvent {
    /// `AM` or `STORE` : the product of the publishing process.
    pub be_type: String,
    /// What happened.
    #[serde(rename = "type")]
    pub kind: CacheEventKind,
    /// The keys dropped : `AM:temp:internal:am_users*`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    /// Id of the publishing process. A process ignores its own events.
    #[serde(default)]
    pub unique_process_id: Option<String>,
    /// The collection dropped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collection_name: Option<String>,
    /// Further data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<CacheEventData>,
}

impl CacheEvent {
    /// The event a process publishes after it wrote `collection`.
    #[must_use]
    pub fn collection_written(collection: &str, unique_process_id: &str) -> Self {
        Self {
            be_type: "AM".to_owned(),
            kind: CacheEventKind::RemoveCollectionCache,
            pattern: Some(format!("{KEY_PREFIX}{}*", collection.to_lowercase())),
            unique_process_id: Some(unique_process_id.to_owned()),
            collection_name: Some(collection.to_owned()),
            data: None,
        }
    }

    /// The event which drops every cache of every process (`resetAllCacheInternalRedis`).
    #[must_use]
    pub fn flush_all(unique_process_id: &str) -> Self {
        Self {
            be_type: "AM".to_owned(),
            kind: CacheEventKind::FlushAll,
            pattern: None,
            unique_process_id: Some(unique_process_id.to_owned()),
            collection_name: Some("*".to_owned()),
            data: None,
        }
    }

    /// The event a process publishes after it wrote a table the users of database tokens are read from
    /// (`DBTokenCacheUtils.publishTableRemoval`) : `key` names the table.
    #[must_use]
    pub fn db_tokens_of_table_dropped(key: &str, unique_process_id: &str) -> Self {
        Self {
            be_type: "AM".to_owned(),
            kind: CacheEventKind::RemoveDbTokenCacheOfTable,
            pattern: None,
            unique_process_id: Some(unique_process_id.to_owned()),
            collection_name: None,
            data: Some(CacheEventData { key: key.to_owned() }),
        }
    }

    /// The collection this event drops, from its name or else from its key pattern.
    #[must_use]
    pub fn collection(&self) -> Option<&str> {
        self.collection_name.as_deref().filter(|name| !name.is_empty() && *name != "*").or_else(|| {
            let pattern = self.pattern.as_deref()?.strip_prefix(KEY_PREFIX)?;
            let name = pattern.split([':', '*']).next()?;
            (!name.is_empty()).then_some(name)
        })
    }

    /// Applies the event of another process to the cache of this one. Returns whether anything was dropped.
    ///
    /// Events of this process itself and of the other product are ignored. An event which does not say which
    /// collection it is about drops everything : dropping too much costs a few reads, dropping too little serves
    /// stale data.
    pub fn apply(&self, cache: &MetaCache, own_process_id: &str) -> bool {
        if self.be_type != "AM" || self.unique_process_id.as_deref() == Some(own_process_id) {
            return false;
        }
        match self.kind {
            CacheEventKind::RemoveCollectionCache => match self.collection() {
                Some(collection) => cache.invalidate(collection),
                None => cache.invalidate_all(),
            },
            CacheEventKind::FlushAll | CacheEventKind::RemoveKey => cache.invalidate_all(),
            // The rows of a table of an instance : nothing of API Maker's own collections is dropped.
            CacheEventKind::RemoveDbTokenCacheOfTable => {
                if let Some(table) = self.data.as_ref().map(|data| data.key.as_str()).filter(|key| !key.is_empty()) {
                    cache.table_changed(table);
                }
                return false;
            }
            CacheEventKind::Other => return false,
        }
        true
    }

    /// Reads a message of the channel. `None` for text which is not an event.
    #[must_use]
    pub fn from_message(message: &[u8]) -> Option<Self> {
        serde_json::from_slice(message).ok()
    }

    /// The message to publish.
    #[must_use]
    pub fn to_message(&self) -> String {
        serde_json::to_string(self).unwrap_or_default() // text fields only : this never fails.
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bson::doc;

    use super::*;
    use crate::cache::Cached;

    fn filled() -> MetaCache {
        let cache = MetaCache::new();
        for collection in ["am_users", "am_secrets"] {
            assert!(cache.insert(collection, "k".to_owned(), Cached::One(Some(Arc::new(doc! { "x": 1 }))), 0));
        }
        cache
    }

    /// A message as the Node.js backend publishes it after a secret was saved.
    const NODE_MESSAGE: &str = r#"{"beType":"AM","type":"REMOVE_COLLECTION_CACHE","pattern":"AM:temp:internal:am_secrets*","uniqueProcessId":"MAIN","workerId":"1","collectionName":"am_secrets"}"#;

    #[test]
    fn an_event_whose_listener_panics_does_not_end_the_listening() {
        let cache = filled();
        let heard_of = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = Arc::clone(&heard_of);
        cache.on_pools_destroyed(move |instance| {
            count.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
            assert!(instance != "broken", "on purpose");
        });
        let destroyed = |instance: &str| ClusterEvent::pool_destroyed(instance, "OTHER").to_message();
        // The panic stops where the event was heard, and everything kept is dropped : nobody knows how far it got.
        heard(&cache, "ME", CLUSTER_CHANNEL, destroyed("broken").as_bytes());
        assert_eq!(heard_of.load(std::sync::atomic::Ordering::Acquire), 1);
        assert!(cache.is_empty(), "what was kept is dropped");
        // The next events are heard as before.
        assert!(cache.insert(
            "am_users",
            "k".to_owned(),
            Cached::One(Some(Arc::new(doc! { "x": 1 }))),
            cache.generation("am_users")
        ));
        heard(&cache, "ME", CLUSTER_CHANNEL, destroyed("fine").as_bytes());
        assert_eq!(heard_of.load(std::sync::atomic::Ordering::Acquire), 2);
        assert_eq!(cache.len(), 1, "an event which is done drops nothing more than it says");
        heard(&cache, "ME", CHANNEL, NODE_MESSAGE.as_bytes());
        heard(&cache, "ME", CHANNEL, b"not an event");
        assert_eq!(cache.len(), 1, "the secrets were dropped, the users stay");
        // A listener of what is dropped which panics itself is not asked twice.
        cache.on_invalidate(|_| panic!("on purpose"));
        heard(&cache, "ME", CHANNEL, br#"{"beType":"AM","type":"FLUSH_ALL","uniqueProcessId":"P"}"#);
        assert!(cache.is_empty());
    }

    #[test]
    fn the_kept_pages_of_a_website_are_dropped_by_the_other_processes() {
        let cache = filled();
        let dropped = Arc::new(parking_lot::Mutex::new(Vec::new()));
        let notes = Arc::clone(&dropped);
        cache.on_pages_dropped(move |website, tags| notes.lock().push((website.map(str::to_owned), tags.join("+"))));
        let event = ClusterEvent::pages_dropped(Some("shop"), &["products".to_owned(), "prices".to_owned()], "ME");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&event.to_message()).expect("JSON"),
            serde_json::json!({
                "_id": "ME", "beType": "AM", "type": "SSR_PAGES_DROPPED", "uniqueProcessId": "ME",
                "data": { "website": "shop", "tags": ["products", "prices"] },
            })
        );
        heard(&cache, "OTHER", CLUSTER_CHANNEL, event.to_message().as_bytes());
        assert_eq!(*dropped.lock(), [(Some("shop".to_owned()), "products+prices".to_owned())]);
        // Who said it dropped its own before it said so.
        heard(&cache, "ME", CLUSTER_CHANNEL, event.to_message().as_bytes());
        assert_eq!(dropped.lock().len(), 1);
        let all = ClusterEvent::pages_dropped(None, &[], "ME").to_message();
        heard(&cache, "OTHER", CLUSTER_CHANNEL, all.as_bytes());
        assert_eq!(dropped.lock().last(), Some(&(None, String::new())));
        assert_eq!(cache.len(), 2, "nothing else goes");
    }

    #[test]
    fn reads_the_messages_of_the_node_backend() {
        let event = CacheEvent::from_message(NODE_MESSAGE.as_bytes()).expect("an event");
        assert_eq!(event.kind, CacheEventKind::RemoveCollectionCache);
        assert_eq!(event.collection(), Some("am_secrets"));
        assert_eq!(event.unique_process_id.as_deref(), Some("MAIN"));

        let flush = CacheEvent::from_message(
            br#"{"beType":"AM","type":"FLUSH_ALL","uniqueProcessId":"P","workerId":"1","collectionName":"*"}"#,
        );
        let flush = flush.expect("an event");
        assert_eq!(flush.kind, CacheEventKind::FlushAll);
        assert_eq!(flush.collection(), None);

        let unknown =
            CacheEvent::from_message(br#"{"beType":"AM","type":"SOMETHING_NEW","uniqueProcessId":"P","workerId":"1"}"#);
        assert_eq!(unknown.expect("an event").kind, CacheEventKind::Other);
        assert_eq!(CacheEvent::from_message(b"not json"), None);
        assert_eq!(CacheEvent::from_message(br#"{"type":"FLUSH_ALL"}"#), None, "the product is required");
    }

    #[test]
    fn writes_the_message_every_server_reads() {
        let event = CacheEvent::collection_written("am_secrets", "MAIN");
        assert_eq!(
            event.to_message(),
            r#"{"beType":"AM","type":"REMOVE_COLLECTION_CACHE","pattern":"AM:temp:internal:am_secrets*","uniqueProcessId":"MAIN","collectionName":"am_secrets"}"#
        );
        assert_eq!(CacheEvent::from_message(event.to_message().as_bytes()), Some(event.clone()));
        // A message of an older process, with the number of its worker, is the same event.
        assert_eq!(CacheEvent::from_message(NODE_MESSAGE.as_bytes()), Some(event));
    }

    #[test]
    fn the_event_of_a_changed_table_is_the_one_of_the_node_backend() {
        let event = CacheEvent::db_tokens_of_table_dropped("608ea15e890e0c4d20101a4d|mysql|users", "MAIN");
        assert_eq!(
            event.to_message(),
            r#"{"beType":"AM","type":"REMOVE_DB_TOKEN_CACHE_OF_TABLE","uniqueProcessId":"MAIN","data":{"key":"608ea15e890e0c4d20101a4d|mysql|users"}}"#
        );
        // It says nothing about API Maker's own collections : the cache of those stays. Who keeps rows of that
        // table hears of it.
        let cache = filled();
        let heard = Arc::new(parking_lot::Mutex::new(Vec::new()));
        let notes = Arc::clone(&heard);
        cache.on_table_changed(move |table| notes.lock().push(table.to_owned()));
        assert!(!event.apply(&cache, "OWN"));
        assert_eq!(cache.len(), 2);
        assert_eq!(*heard.lock(), ["608ea15e890e0c4d20101a4d|mysql|users"]);

        // The event of this process itself is not heard twice.
        let own = CacheEvent::db_tokens_of_table_dropped("u|mysql|users", "OWN");
        assert!(!own.apply(&cache, "OWN"));
        assert_eq!(heard.lock().len(), 1);
    }

    #[test]
    fn an_event_drops_the_collection_it_names() {
        let cache = filled();
        let event = CacheEvent::from_message(NODE_MESSAGE.as_bytes()).expect("an event");
        assert!(event.apply(&cache, "OWN"));
        assert_eq!(cache.get("am_secrets", "k"), None);
        assert!(cache.get("am_users", "k").is_some());
    }

    #[test]
    fn the_collection_is_read_from_the_pattern_when_it_is_not_named() {
        let mut event = CacheEvent::collection_written("am_users", "P");
        event.collection_name = None;
        assert_eq!(event.collection(), Some("am_users"));

        let cache = filled();
        assert!(event.apply(&cache, "OWN"));
        assert_eq!(cache.get("am_users", "k"), None);
        assert!(cache.get("am_secrets", "k").is_some());
    }

    #[test]
    fn own_events_and_events_of_the_store_are_ignored() {
        let cache = filled();
        let own = CacheEvent::collection_written("am_users", "OWN");
        assert!(!own.apply(&cache, "OWN"));

        let mut store = CacheEvent::collection_written("am_users", "P");
        store.be_type = "STORE".to_owned();
        assert!(!store.apply(&cache, "OWN"));
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn a_flush_and_an_unnamed_key_drop_everything() {
        for kind in [CacheEventKind::FlushAll, CacheEventKind::RemoveKey] {
            let cache = filled();
            let mut event = CacheEvent::collection_written("am_users", "P");
            event.kind = kind;
            assert!(event.apply(&cache, "OWN"));
            assert!(cache.is_empty(), "{kind:?}");
        }

        let cache = filled();
        let mut unnamed = CacheEvent::collection_written("am_users", "P");
        unnamed.collection_name = None;
        unnamed.pattern = None;
        assert!(unnamed.apply(&cache, "OWN"));
        assert!(cache.is_empty());

        let cache = filled();
        let mut other = CacheEvent::collection_written("am_users", "P");
        other.kind = CacheEventKind::Other;
        assert!(!other.apply(&cache, "OWN"));
        assert_eq!(cache.len(), 2);
    }
}

/// Whether who listens still hears.
#[cfg(test)]
mod heard_tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    use bson::doc;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::{TcpListener, TcpStream};
    use tokio::sync::broadcast;

    use super::*;
    use crate::cache::Cached;

    /// What a Redis says when it is asked whether it is there, on a connection which is subscribed.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Pong {
        Said,
        /// The user of the connection may not ask that.
        Refused,
        Never,
    }

    /// A Redis which has channels and nothing else.
    struct Fake {
        port: u16,
        /// How many of the connections, the first ones, are dead : they stay, and nothing goes through them any more.
        dead: Arc<AtomicUsize>,
        made: Arc<AtomicUsize>,
        says: broadcast::Sender<(&'static str, String)>,
    }

    impl Fake {
        /// `dead` : how many of the connections are dead from the start.
        async fn new(pong: Pong, dead: usize) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").await.expect("a free port");
            let port = listener.local_addr().expect("an address").port();
            let (says, _) = broadcast::channel(64);
            let fake = Self { port, dead: Arc::new(AtomicUsize::new(dead)), made: Arc::default(), says: says.clone() };
            let (dead, made) = (Arc::clone(&fake.dead), Arc::clone(&fake.made));
            tokio::spawn(async move {
                while let Ok((connection, _)) = listener.accept().await {
                    let number = made.fetch_add(1, Ordering::AcqRel) + 1;
                    let dead = Arc::clone(&dead);
                    let is_dead = move || dead.load(Ordering::Acquire) >= number;
                    tokio::spawn(Self::serve(connection, says.subscribe(), is_dead, pong));
                }
            });
            fake
        }

        async fn serve(
            mut connection: TcpStream,
            mut says: broadcast::Receiver<(&'static str, String)>,
            is_dead: impl Fn() -> bool,
            pong: Pong,
        ) {
            let mut asked = [0_u8; 4096];
            loop {
                let answer = tokio::select! {
                    read = connection.read(&mut asked) => match read {
                        Ok(length) if length > 0 => Self::answers(&asked[..length], pong),
                        _ => return,
                    },
                    Ok((channel, text)) = says.recv() => {
                        format!("*3\r\n$7\r\nmessage\r\n${}\r\n{channel}\r\n${}\r\n{text}\r\n", channel.len(), text.len())
                    }
                };
                if !is_dead() && connection.write_all(answer.as_bytes()).await.is_err() {
                    return;
                }
            }
        }

        /// (A client sends one question at a time, or all of what it says about itself.)
        fn answers(asked: &[u8], pong: Pong) -> String {
            let asked = String::from_utf8_lossy(asked);
            let mut words = asked.split("\r\n").filter(|line| !line.starts_with(['*', '$']));
            let mut answer = String::new();
            while let Some(word) = words.next() {
                match (word, pong) {
                    ("CLIENT", _) => answer += "+OK\r\n",
                    ("SUBSCRIBE", _) => {
                        let channel = words.next().expect("a channel");
                        answer += &format!("*3\r\n$9\r\nsubscribe\r\n${}\r\n{channel}\r\n:1\r\n", channel.len());
                    }
                    ("PING", Pong::Said) => answer += "*2\r\n$4\r\npong\r\n$0\r\n\r\n",
                    ("PING", Pong::Refused) => answer += "-NOPERM this user has no permissions to run 'ping'\r\n",
                    _ => {}
                }
            }
            answer
        }

        fn say(&self, event: &CacheEvent) {
            let _ = self.says.send((CHANNEL, event.to_message()));
        }

        fn client(&self) -> redis::Client {
            client("127.0.0.1", self.port, "").expect("a client")
        }
    }

    /// A process which listens, and how often it was said that everything it remembers is old.
    struct Process {
        cache: Arc<MetaCache>,
        forgot: Arc<parking_lot::Mutex<Vec<Instant>>>,
        listens: tokio::task::JoinHandle<()>,
    }

    impl Drop for Process {
        fn drop(&mut self) {
            self.listens.abort();
        }
    }

    impl Process {
        fn new(client: redis::Client, patience: Patience) -> Self {
            let (cache, forgot) = (Arc::new(MetaCache::new()), Arc::<parking_lot::Mutex<Vec<Instant>>>::default());
            let notes = Arc::clone(&forgot);
            cache.on_invalidate(move |changed| {
                if changed.is_none() {
                    notes.lock().push(Instant::now());
                }
            });
            // (As a process starts.)
            cache.set_enabled(false);
            forgot.lock().clear();
            let heard = Arc::clone(&cache);
            let listens = tokio::spawn(async move { listen_with(&client, &heard, "OWN", patience).await });
            Self { cache, forgot, listens }
        }

        async fn hears(&self) -> bool {
            self.soon(MetaCache::is_enabled).await
        }

        async fn soon(&self, is_so: impl Fn(&MetaCache) -> bool) -> bool {
            let until = Instant::now() + Duration::from_secs(10);
            while !is_so(&self.cache) && Instant::now() < until {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            is_so(&self.cache)
        }

        fn remember(&self) {
            let secret = Cached::One(Some(Arc::new(doc! { "x": 1 })));
            let generation = self.cache.generation("am_secrets");
            assert!(self.cache.insert("am_secrets", "k".to_owned(), secret, generation));
        }

        fn forgot(&self) -> usize {
            self.forgot.lock().len()
        }
    }

    const SOON: Duration = Duration::from_millis(40);
    const LONG: Duration = Duration::from_secs(5);

    /// The Redis a test is about, and the one of the tests when there is one.
    async fn each_redis(pong: Pong) -> Vec<(redis::Client, Option<Fake>)> {
        let fake = Fake::new(pong, 0).await;
        let mut all = vec![(fake.client(), Some(fake))];
        if let Some((host, port)) = std::env::var("AM_TEST_REDIS").ok().as_deref().and_then(|at| at.split_once(':'))
            && pong == Pong::Said
        {
            all.push((client(host, port.parse().expect("a port"), "").expect("a client"), None));
        }
        all
    }

    /// Redis takes the connection and never says anything : nobody waits for that without an end, and what this process remembers
    /// meanwhile gets old after a moment, whoever remembers it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn while_nobody_can_be_heard_nothing_is_remembered_for_long() {
        let redis = Fake::new(Pong::Said, 2).await;
        let process = Process::new(redis.client(), Patience { again: SOON, quiet: LONG, answer: 20 * SOON });
        tokio::time::sleep(15 * SOON).await;
        assert_eq!(redis.made.load(Ordering::Acquire), 1, "it still waits for the first connection");
        let times = process.forgot.lock().clone();
        assert!(times.len() >= 6, "it was said {} times that everything is old", times.len());
        assert!(!process.cache.is_enabled());
        // The third connection is answered.
        assert!(process.hears().await, "it is tried again");
        assert_eq!(redis.made.load(Ordering::Acquire), 3);
        process.remember();
        redis.say(&CacheEvent::collection_written("am_secrets", "OTHER"));
        assert!(process.soon(|cache| cache.get("am_secrets", "k").is_none()).await, "it hears");
    }

    /// A connection which is there and through which nothing comes any more : what was remembered before goes, and there is
    /// another one.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_connection_which_ended_without_a_word_is_noticed() {
        let redis = Fake::new(Pong::Said, 0).await;
        let process = Process::new(redis.client(), Patience { again: SOON, quiet: SOON, answer: 5 * SOON });
        assert!(process.hears().await);
        // (Several times : it is known then that this Redis answers.)
        tokio::time::sleep(5 * SOON).await;
        process.remember();
        redis.dead.store(redis.made.load(Ordering::Acquire), Ordering::Release);
        redis.say(&CacheEvent::collection_written("am_secrets", "OTHER"));
        assert!(process.soon(|cache| cache.get("am_secrets", "k").is_none()).await, "nobody told it, and it found out");
        assert!(process.hears().await, "it listens again");
        process.remember();
        redis.say(&CacheEvent::collection_written("am_secrets", "OTHER"));
        assert!(process.soon(|cache| cache.get("am_secrets", "k").is_none()).await, "it hears again");
    }

    /// Nobody says anything for a long time : what is remembered stays, and so does the connection.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_connection_which_is_only_quiet_stays() {
        for pong in [Pong::Said, Pong::Refused, Pong::Never] {
            for (client, fake) in each_redis(pong).await {
                let what = format!("{pong:?}, a real Redis : {}", fake.is_none());
                let answer = if pong == Pong::Never { SOON } else { LONG };
                let process = Process::new(client.clone(), Patience { again: SOON, quiet: SOON, answer });
                assert!(process.hears().await, "{what}");
                process.remember();
                let forgot = process.forgot();
                tokio::time::sleep(15 * SOON).await;
                assert_eq!((process.forgot(), process.cache.len()), (forgot, 1), "{what}");
                let event = CacheEvent::collection_written("am_secrets", "OTHER");
                if let Some(fake) = &fake {
                    assert_eq!(fake.made.load(Ordering::Acquire), 1, "{what}");
                    fake.say(&event);
                } else {
                    let mut publisher = client.get_multiplexed_async_connection().await.expect("a connection");
                    publish(&mut publisher, &event).await.expect("published");
                }
                assert!(process.soon(|cache| cache.is_empty()).await, "{what} : it still hears");
                assert_eq!(process.forgot(), forgot, "{what}");
            }
        }
    }

    /// Who is told something all the time does not have to ask, and is not held up by it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn what_is_said_while_an_answer_is_waited_for_is_heard_at_once() {
        let redis = Fake::new(Pong::Never, 0).await;
        let process = Process::new(redis.client(), Patience { again: SOON, quiet: SOON, answer: 100 * LONG });
        assert!(process.hears().await);
        for _ in 0..5 {
            process.remember();
            // (Longer than it is quiet : it asks, and is never answered.)
            tokio::time::sleep(2 * SOON).await;
            redis.say(&CacheEvent::collection_written("am_secrets", "OTHER"));
            assert!(process.soon(|cache| cache.is_empty()).await);
        }
        assert_eq!(redis.made.load(Ordering::Acquire), 1);
    }
}
