//! What this process tells the other processes of the installation, on the Redis they share (`redisInternal`).
//!
//! Processes keep things in memory which depend on the rows of a table (the users behind the tokens of a
//! database token generator). A process which writes such a table says so on the Redis channel of the cache
//! events, in the words of the Node.js backend, and every process drops what it kept.
//!
//! A process which does not hear that goes on with what it kept, for as long as it runs. So what the others can not be told
//! now (the connection broke, Redis is away) they are told as soon as they can be. (One which could not hear for a while
//! drops everything once it can : [`am_meta::events::listen`].)

use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use am_meta::events::{self, CacheEvent, ClusterEvent};
use am_settings::Settings;
use parking_lot::Mutex;
use redis::AsyncCommands as _;
use redis::aio::{ConnectionManager, ConnectionManagerConfig};

/// A call to Redis never takes longer : an answer is not held up by an event.
const PATIENCE: Duration = Duration::from_secs(5);

/// How long the connection itself waits for an answer of Redis : as long as the most patient of who asks through
/// it (ten seconds : the keys of the installation, the clients of web socket events), each of whom counts its own
/// time. Left to itself the connection gives up after half a second : a server which tells many clients at once
/// has more than that waiting in front of a question, and what it was telling them was dropped.
const ANSWER_PATIENCE: Duration = Duration::from_secs(10);

/// How long after a try to connect which failed the next one is made : who asks meanwhile is told at once that
/// there is no connection.
const AGAIN_AFTER: Duration = Duration::from_secs(1);

/// How many messages wait to be told. Were there more, one is told in their place : that everything can be another.
const MOST_UNTOLD: usize = 1_000;

/// The events of the cluster which are right whenever they are heard : something is to be made anew. (Not one which asks for
/// something now, as a restart.)
const RIGHT_LATER: [&str; 2] = ["REMOVE_SANDBOX_OF_ADMIN_USER", "ROOT_SETTINGS_UPDATED"];

/// The connection events are published on (`redisInternal`), made on first use.
pub struct Publisher {
    node: Option<(String, u16, String)>,
    process: String,
    /// The connection, once it is made : it makes itself again whenever it breaks.
    connection: OnceLock<ConnectionManager>,
    /// Held by who tries to make the connection : one try at a time.
    making: tokio::sync::Mutex<()>,
    /// When the last try failed, while the connection is not made.
    failed: Mutex<Option<Instant>>,
    /// What the other processes could not be told yet.
    untold: Arc<Mutex<Untold>>,
}

/// What waits to be told.
#[derive(Debug, Default)]
struct Untold {
    messages: BTreeSet<Message>,
    /// Somebody tells them, and comes back until all are told.
    is_being_told: bool,
}

/// Something the other processes are told.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Message {
    channel: &'static str,
    text: String,
    /// It is about something which goes when every cache is dropped.
    is_of_cache: bool,
}

impl Untold {
    /// `all` : the message which says that every cache is to be dropped.
    fn add(&mut self, messages: impl IntoIterator<Item = Message>, all: impl FnOnce() -> Message) {
        self.messages.extend(messages);
        if self.messages.iter().filter(|message| message.is_of_cache).count() > MOST_UNTOLD {
            self.messages.retain(|message| !message.is_of_cache);
            self.messages.insert(all());
        }
    }
}

impl std::fmt::Debug for Publisher {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Publisher").field("process", &self.process).finish_non_exhaustive()
    }
}

impl Publisher {
    /// The publisher of a process with these settings.
    #[must_use]
    pub fn new(settings: &Settings) -> Self {
        let node = settings.am.redis_internal.nodes.first();
        Self {
            node: node.map(|node| (node.host.clone(), node.port, node.pass.clone())),
            process: settings.identity.unique_process_id.clone(),
            connection: OnceLock::new(),
            making: tokio::sync::Mutex::new(()),
            failed: Mutex::default(),
            untold: Arc::default(),
        }
    }

    /// The publisher of a process `process` on one Redis server : for tests, which have no settings.
    #[must_use]
    pub fn of_node(host: &str, port: u16, password: &str, process: &str) -> Self {
        Self {
            node: Some((host.to_owned(), port, password.to_owned())),
            process: process.to_owned(),
            connection: OnceLock::new(),
            making: tokio::sync::Mutex::new(()),
            failed: Mutex::default(),
            untold: Arc::default(),
        }
    }

    /// The publisher of a process whose settings name no Redis : for tests of a server which is alone.
    #[cfg(test)]
    pub(crate) fn alone(process: &str) -> Self {
        Self {
            node: None,
            process: process.to_owned(),
            connection: OnceLock::new(),
            making: tokio::sync::Mutex::new(()),
            failed: Mutex::default(),
            untold: Arc::default(),
        }
    }

    /// Whether the settings name a Redis for the installation : a server without one is alone.
    #[must_use]
    pub fn has_node(&self) -> bool {
        self.node.is_some()
    }

    /// The connection to the Redis of the installation, made on first use. `None` while it can not be reached.
    ///
    /// A try which failed is made again, a second later at the soonest. A process whose first try failed was left
    /// without Redis for the rest of its life : no registration of its clients of web socket events was ever written,
    /// and nothing it was asked to tell reached anybody. That is what happened to the process which started in the
    /// place of one which held more than a million clients : Redis was taking back the channels that one had listened
    /// on, one for each registration, and answered nobody for seconds.
    #[am_boxed::boxed]
    pub(crate) async fn connection(&self) -> Option<ConnectionManager> {
        if let Some(connection) = self.connection.get() {
            return Some(connection.clone());
        }
        let (host, port, password) = self.node.as_ref()?;
        // Until a try failed, who asks waits for the one which is being made, as at the start of the process. Once
        // one failed, who asks while the next one is made is told at once that there is no connection.
        let _making = match self.making.try_lock() {
            Ok(making) => making,
            Err(_) if self.failed.lock().is_none() => self.making.lock().await,
            Err(_) => return None,
        };
        if let Some(connection) = self.connection.get() {
            return Some(connection.clone());
        }
        let failed = *self.failed.lock();
        if failed.is_some_and(|at| at.elapsed() < AGAIN_AFTER) {
            return None;
        }
        let client = events::client(host, *port, password).ok()?;
        let config = ConnectionManagerConfig::new().set_response_timeout(Some(ANSWER_PATIENCE));
        let made = tokio::time::timeout(PATIENCE, ConnectionManager::new_with_config(client, config)).await;
        let connection = match made {
            Ok(Ok(connection)) => connection,
            // Said once, not at every try.
            Ok(Err(error)) => {
                if failed.is_none() {
                    tracing::warn!(%error, "the Redis of the cache events can not be reached : it is tried again");
                }
                *self.failed.lock() = Some(Instant::now());
                return None;
            }
            Err(_) => {
                if failed.is_none() {
                    tracing::warn!("the Redis of the cache events does not answer : it is asked again");
                }
                *self.failed.lock() = Some(Instant::now());
                return None;
            }
        };
        if failed.is_some() {
            tracing::info!("the Redis of the cache events answers again");
        }
        // Who makes it holds `making` : nobody made it meanwhile.
        let _ = self.connection.set(connection.clone());
        *self.failed.lock() = None;
        Some(connection)
    }

    /// Tells every process that this one wrote one of API Maker's own collections, so that what they keep of
    /// it is read again (what the model of the Node.js backend does after every write).
    pub async fn collection_written(&self, collection: &str) {
        self.tell_of_cache(&CacheEvent::collection_written(collection, &self.process)).await;
    }

    /// Tells the other processes that something they keep is old.
    async fn tell_of_cache(&self, event: &CacheEvent) {
        self.tell(Message { channel: events::CHANNEL, text: event.to_message(), is_of_cache: true }).await;
    }

    /// Tells the other processes something which is right whenever they hear it. When they can not be told now, they are told
    /// later.
    async fn tell(&self, message: Message) {
        // (Who still waits to be told something is told this with it : nobody waits here to find out that it can not be told.)
        if self.has_node() && (self.untold.lock().is_being_told || !self.says(&message).await) {
            self.tell_later(message);
        }
    }

    /// Whether the other processes were told now.
    async fn says(&self, message: &Message) -> bool {
        // A connection which ended while nobody used it is noticed by who uses it next. It makes itself again then.
        for _ in 0..2 {
            let Some(mut connection) = self.connection().await else { return false };
            let said = connection.publish::<_, _, ()>(message.channel, &message.text);
            match tokio::time::timeout(PATIENCE, said).await {
                Ok(Ok(())) => return true,
                Ok(Err(error)) => tracing::debug!(%error, message.text, "an event was not published"),
                Err(_) => break,
            }
        }
        false
    }

    fn tell_later(&self, message: Message) {
        let Some((host, port, password)) = self.node.clone() else { return };
        let process = self.process.clone();
        let everything = move || {
            let text = CacheEvent::flush_all(&process).to_message();
            Message { channel: events::CHANNEL, text, is_of_cache: true }
        };
        {
            let mut untold = self.untold.lock();
            untold.add([message], &everything);
            if std::mem::replace(&mut untold.is_being_told, true) {
                return;
            }
        }
        tracing::warn!("the other processes can not be told what changed here : they are told as soon as they can be");
        let untold = Arc::clone(&self.untold);
        tokio::spawn(async move {
            loop {
                let messages = {
                    let mut untold = untold.lock();
                    untold.is_being_told = !untold.messages.is_empty();
                    std::mem::take(&mut untold.messages)
                };
                if messages.is_empty() {
                    tracing::info!("the other processes were told what changed here");
                    return;
                }
                let left = tell_all((&host, port, &password), messages).await;
                if !left.is_empty() {
                    untold.lock().add(left, &everything);
                    tokio::time::sleep(AGAIN_AFTER).await;
                }
            }
        });
    }

    /// Tells every process to drop what it keeps under the keys a pattern names, for a collection
    /// (`RedisShadowUtils.removeKeysAsync`) : the answers of the API of a table whose schema changed.
    pub async fn keys_removed(&self, pattern: &str, collection: &str) {
        let mut event = CacheEvent::collection_written(collection, &self.process);
        event.pattern = Some(pattern.to_owned());
        self.tell_of_cache(&event).await;
    }

    /// Tells every process to drop everything it keeps of API Maker's collections (`FLUSH_ALL`).
    pub async fn flush_all(&self) {
        self.tell_of_cache(&CacheEvent::flush_all(&self.process)).await;
    }

    /// Tells every process, this one too, something of the cluster (`publishClusterEvent`) :
    /// `REMOVE_SANDBOX_OF_ADMIN_USER`, `ROOT_SETTINGS_UPDATED`, `RESTART_ALL_PROCESSES`…
    pub async fn cluster_event(&self, kind: &str, data: serde_json::Value) {
        // While a pull of git runs in this process, its events wait for its end (`gitPullEventQueue`).
        if crate::git::pull::queued(kind, &data) {
            return;
        }
        let event = ClusterEvent::of_kind(kind, data, &self.process);
        if RIGHT_LATER.contains(&kind) {
            let message = Message { channel: events::CLUSTER_CHANNEL, text: event.to_message(), is_of_cache: false };
            return self.tell(message).await;
        }
        let Some(mut connection) = self.connection().await else { return };
        match tokio::time::timeout(PATIENCE, events::publish_to_cluster(&mut connection, &event)).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!(%error, kind, "an event of the cluster was not published"),
            Err(_) => tracing::warn!(kind, "an event of the cluster was not published in time"),
        }
    }

    /// Tells the other processes to drop their kept pages of an SSR website with one of these tags (`ctx.revalidate`), or
    /// every kept page. `false` when they could not be told. (It does not wait for the end of a pull of git which runs
    /// here, as other events of the cluster do : what the code of a page wrote is there now.)
    pub async fn pages_dropped(&self, website: Option<&str>, tags: &[String]) -> bool {
        let Some(mut connection) = self.connection().await else { return false };
        let event = ClusterEvent::pages_dropped(website, tags, &self.process);
        match tokio::time::timeout(PATIENCE, events::publish_to_cluster(&mut connection, &event)).await {
            Ok(Ok(())) => true,
            Ok(Err(error)) => {
                tracing::warn!(%error, "the other servers were not told which kept pages to drop : they are told again");
                false
            }
            Err(_) => {
                tracing::warn!(
                    "the other servers were not told in time which kept pages to drop : they are told again"
                );
                false
            }
        }
    }

    /// A subscription of its own to channels of the Redis of the installation (`allChannelEvents`) : the messages
    /// as they arrive. `None` when Redis can not be reached.
    pub async fn subscribe(&self, channels: &[&str]) -> Option<redis::aio::PubSubStream> {
        let (host, port, password) = self.node.as_ref()?;
        let client = events::client(host, *port, password).ok()?;
        let subscribed = async {
            let mut pubsub = client.get_async_pubsub().await.ok()?;
            for channel in channels {
                pubsub.subscribe(*channel).await.ok()?;
            }
            Some(pubsub.into_on_message())
        };
        tokio::time::timeout(PATIENCE, subscribed).await.ok().flatten()
    }

    /// A connection of its own for subscriptions which change as it goes (`redisInternalSub`). `None` when Redis
    /// can not be reached.
    pub async fn pubsub(&self) -> Option<redis::aio::PubSub> {
        let (host, port, password) = self.node.as_ref()?;
        let client = events::client(host, *port, password).ok()?;
        tokio::time::timeout(PATIENCE, client.get_async_pubsub()).await.ok()?.ok()
    }

    /// Publishes a message on a channel of the Redis of the installation (`RedisUtils.publish`).
    pub async fn publish(&self, channel: &str, message: &str) {
        let Some(mut connection) = self.connection().await else { return };
        let mut command = redis::cmd("PUBLISH");
        command.arg(channel).arg(message);
        if let Ok(Err(error)) = tokio::time::timeout(PATIENCE, command.query_async::<i64>(&mut connection)).await {
            tracing::warn!(%error, channel, "a message was not published");
        }
    }

    /// Tells every process that the database server of an instance is another one now : the connections to it are
    /// made anew (`DESTROY_POOL_OF_INSTANCE`).
    pub async fn pool_destroyed(&self, instance: &str) {
        let event = ClusterEvent::pool_destroyed(instance, &self.process);
        self.tell(Message { channel: events::CLUSTER_CHANNEL, text: event.to_message(), is_of_cache: true }).await;
    }

    /// Tells every process that the rows of a table changed, so that the users kept for the tokens of a
    /// database token generator which reads that table are read again (`publishTableRemoval`).
    pub async fn db_tokens_of_table_dropped(&self, table_key: &str) {
        self.tell_of_cache(&CacheEvent::db_tokens_of_table_dropped(table_key, &self.process)).await;
    }
}

/// Tells the other processes each of these, on a connection of its own : the one of the process can be a dead one which nobody
/// noticed yet. Gives the ones which could not be told.
async fn tell_all((host, port, password): (&str, u16, &str), mut messages: BTreeSet<Message>) -> BTreeSet<Message> {
    let Ok(client) = events::client(host, port, password) else { return messages };
    let connects = client.get_multiplexed_async_connection();
    let Ok(Ok(mut connection)) = tokio::time::timeout(PATIENCE, connects).await else { return messages };
    while let Some(message) = messages.pop_first() {
        let said = connection.publish::<_, _, ()>(message.channel, &message.text);
        if !matches!(tokio::time::timeout(PATIENCE, said).await, Ok(Ok(()))) {
            messages.insert(message);
            break;
        }
    }
    messages
}

#[cfg(test)]
mod tests {
    use futures_util::StreamExt as _;

    use super::*;
    use crate::cache::gate::Gate;

    /// A Redis which answers nobody until it is let go (`true` is sent) : the connections made to it meanwhile wait,
    /// unread, as they do while Redis takes back the channels of a process which listened on a million of them. Then
    /// they are passed on to the Redis at `redis` (`host:port`). Gives its port.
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
        let publisher = Publisher::of_node("127.0.0.1", port, "", "test");

        // Nothing answers : the first try fails, and who asks right after it is told at once that there is no
        // connection.
        assert!(publisher.connection().await.is_none());
        let started = Instant::now();
        assert!(publisher.connection().await.is_none());
        assert!(started.elapsed() < AGAIN_AFTER, "not tried again at once");

        // Redis answers : the next try makes the connection, which is kept.
        release.send_replace(true);
        let started = Instant::now();
        let mut connection = loop {
            if let Some(connection) = publisher.connection().await {
                break connection;
            }
            assert!(started.elapsed() < PATIENCE * 2, "the connection is made once Redis answers");
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        let answer: String = redis::cmd("PING").query_async(&mut connection).await.expect("Redis answers");
        assert_eq!(answer, "PONG");
        let mut again = publisher.connection().await.expect("the connection which was made");
        let answer: String = redis::cmd("PING").query_async(&mut again).await.expect("Redis answers");
        assert_eq!(answer, "PONG");
    }

    /// What the processes of an installation hear of one publisher.
    struct Heard {
        messages: redis::aio::PubSubStream,
        process: String,
    }

    impl Heard {
        async fn of(redis: &str, process: &str) -> Self {
            let (host, port) = redis.split_once(':').expect("host:port");
            let client = events::client(host, port.parse().expect("a port"), "").expect("a client");
            let mut pubsub = client.get_async_pubsub().await.expect("a connection");
            pubsub.subscribe(&[events::CHANNEL, events::CLUSTER_CHANNEL]).await.expect("subscribed");
            Self { messages: pubsub.into_on_message(), process: process.to_owned() }
        }

        /// What was said until nobody said anything for so long : what each event is about.
        async fn until_quiet(&mut self, quiet: Duration) -> Vec<String> {
            let mut heard = Vec::new();
            while let Ok(Some(message)) = tokio::time::timeout(quiet, self.messages.next()).await {
                let event: serde_json::Value = serde_json::from_slice(message.get_payload_bytes()).expect("JSON");
                // (The tests share one Redis.)
                if event["uniqueProcessId"].as_str() == Some(self.process.as_str()) {
                    let kind = event["type"].as_str().expect("a kind");
                    let about = [&event["collectionName"], &event["data"]["key"], &event["data"]["adminId"]];
                    let about = about.into_iter().chain([&event["data"]["instanceId"]]).find_map(|name| name.as_str());
                    heard.push(format!("{kind} {}", about.unwrap_or_default()));
                }
            }
            heard.sort_unstable();
            heard
        }
    }

    /// A publisher which goes to Redis through a gate, and who hears it without one.
    async fn through_a_gate() -> Option<(Gate, Publisher, Heard)> {
        let redis = std::env::var("AM_TEST_REDIS").ok().filter(|redis| !redis.is_empty())?;
        let process = format!("of-a-test-{}", uuid::Uuid::new_v4());
        let gate = Gate::to(&redis, "nobody").await;
        let publisher = Publisher::of_node("127.0.0.1", gate.settings().nodes[0].port, "", &process);
        let mut heard = Heard::of(&redis, &process).await;
        publisher.collection_written("am_users").await;
        assert_eq!(heard.until_quiet(QUIET).await, ["REMOVE_COLLECTION_CACHE am_users"]);
        Some((gate, publisher, heard))
    }

    const QUIET: Duration = Duration::from_millis(300);

    /// A firewall ends a connection nobody used for a while, or Redis is started again : who says something next is heard all the
    /// same.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn what_is_said_on_a_connection_which_ended_is_heard() {
        let Some((gate, publisher, mut heard)) = through_a_gate().await else { return };
        for collection in ["am_secrets", "am_instances"] {
            gate.start_again().await;
            publisher.collection_written(collection).await;
            assert!(!publisher.untold.lock().is_being_told, "{collection} : it was told before anybody went on");
            assert_eq!(heard.until_quiet(QUIET).await, [format!("REMOVE_COLLECTION_CACHE {collection}")]);
        }
    }

    /// The other processes can not be told for a while that something changed : they are told once they can be, so none goes on
    /// with what it knew. Only what is still right then : nobody restarts because of what somebody asked for a while ago.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn what_the_others_could_not_be_told_they_are_told_later() {
        let Some((gate, publisher, mut heard)) = through_a_gate().await else { return };
        gate.shut();
        let account = || serde_json::json!({ "adminId": "acme" });
        tokio::join!(
            publisher.collection_written("am_secrets"),
            publisher.collection_written("am_secrets"),
            publisher.keys_removed("AM:temp:internal:am_schemas*", "am_schemas"),
            publisher.db_tokens_of_table_dropped("acme|shop|users"),
            publisher.pool_destroyed("shop"),
            publisher.flush_all(),
            publisher.cluster_event("REMOVE_SANDBOX_OF_ADMIN_USER", account()),
            publisher.cluster_event("RESTART_ALL_PROCESSES", account()),
        );
        // It is known by now that nobody can be told : nobody waits to find that out.
        let started = Instant::now();
        publisher.collection_written("am_instances").await;
        assert!(started.elapsed() < AGAIN_AFTER / 2, "{:?}", started.elapsed());
        assert_eq!(heard.until_quiet(QUIET).await, Vec::<String>::new());
        gate.open();
        let told = heard.until_quiet(AGAIN_AFTER * 3).await;
        assert_eq!(
            told,
            [
                "DESTROY_POOL_OF_INSTANCE shop",
                "FLUSH_ALL *",
                "REMOVE_COLLECTION_CACHE am_instances",
                "REMOVE_COLLECTION_CACHE am_schemas",
                "REMOVE_COLLECTION_CACHE am_secrets",
                "REMOVE_DB_TOKEN_CACHE_OF_TABLE acme|shop|users",
                "REMOVE_SANDBOX_OF_ADMIN_USER acme",
            ]
        );
        // From now on they are told at once.
        publisher.collection_written("am_users").await;
        assert_eq!(heard.until_quiet(QUIET).await, ["REMOVE_COLLECTION_CACHE am_users"]);
    }

    /// There is an end to what waits to be told : then one message says that everything can be another.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn what_waits_to_be_told_has_an_end() {
        let Some((gate, publisher, mut heard)) = through_a_gate().await else { return };
        gate.shut();
        publisher.cluster_event("REMOVE_SANDBOX_OF_ADMIN_USER", serde_json::json!({ "adminId": "acme" })).await;
        for table in 0..=MOST_UNTOLD {
            publisher.db_tokens_of_table_dropped(&format!("acme|shop|t{table}")).await;
        }
        publisher.collection_written("am_secrets").await;
        gate.open();
        let told = heard.until_quiet(AGAIN_AFTER * 3).await;
        assert_eq!(told, ["FLUSH_ALL *", "REMOVE_COLLECTION_CACHE am_secrets", "REMOVE_SANDBOX_OF_ADMIN_USER acme"]);
    }
}
