//! What this process tells the other processes of the installation, on the Redis they share (`redisInternal`).
//!
//! Processes keep things in memory which depend on the rows of a table (the users behind the tokens of a
//! database token generator). A process which writes such a table says so on the Redis channel of the cache
//! events, in the words of the Node.js backend, and every process drops what it kept.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use am_meta::events::{self, CacheEvent, ClusterEvent};
use am_settings::Settings;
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

/// The connection events are published on (`redisInternal`), made on first use.
pub struct Publisher {
    node: Option<(String, u16, String)>,
    process: String,
    /// The connection, once it is made : it makes itself again whenever it breaks.
    connection: OnceLock<ConnectionManager>,
    /// Held by who tries to make the connection : one try at a time.
    making: tokio::sync::Mutex<()>,
    /// When the last try failed, while the connection is not made.
    failed: parking_lot::Mutex<Option<Instant>>,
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
            failed: parking_lot::Mutex::new(None),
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
            failed: parking_lot::Mutex::new(None),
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
            failed: parking_lot::Mutex::new(None),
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
    /// it is read again (what the model of the Node.js backend does after every write). A process which does
    /// not hear it keeps what it read until something else drops it.
    pub async fn collection_written(&self, collection: &str) {
        let Some(mut connection) = self.connection().await else { return };
        let event = CacheEvent::collection_written(collection, &self.process);
        match tokio::time::timeout(PATIENCE, events::publish(&mut connection, &event)).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!(%error, collection, "the event of a written collection was not published"),
            Err(_) => tracing::warn!(collection, "the event of a written collection was not published in time"),
        }
    }

    /// Tells every process to drop what it keeps under the keys a pattern names, for a collection
    /// (`RedisShadowUtils.removeKeysAsync`) : the answers of the API of a table whose schema changed.
    pub async fn keys_removed(&self, pattern: &str, collection: &str) {
        let Some(mut connection) = self.connection().await else { return };
        let mut event = CacheEvent::collection_written(collection, &self.process);
        event.pattern = Some(pattern.to_owned());
        if let Ok(Err(error)) = tokio::time::timeout(PATIENCE, events::publish(&mut connection, &event)).await {
            tracing::warn!(%error, pattern, "the event of removed keys was not published");
        }
    }

    /// Tells every process to drop everything it keeps of API Maker's collections (`FLUSH_ALL`).
    pub async fn flush_all(&self) {
        let Some(mut connection) = self.connection().await else { return };
        let event = CacheEvent::flush_all(&self.process);
        if let Ok(Err(error)) = tokio::time::timeout(PATIENCE, events::publish(&mut connection, &event)).await {
            tracing::warn!(%error, "the event to drop every cache was not published");
        }
    }

    /// Tells every process, this one too, something of the cluster (`publishClusterEvent`) :
    /// `REMOVE_SANDBOX_OF_ADMIN_USER`, `ROOT_SETTINGS_UPDATED`, `RESTART_ALL_PROCESSES`…
    pub async fn cluster_event(&self, kind: &str, data: serde_json::Value) {
        // While a pull of git runs in this process, its events wait for its end (`gitPullEventQueue`).
        if crate::git::pull::queued(kind, &data) {
            return;
        }
        let Some(mut connection) = self.connection().await else { return };
        let event = ClusterEvent::of_kind(kind, data, &self.process);
        match tokio::time::timeout(PATIENCE, events::publish_to_cluster(&mut connection, &event)).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!(%error, kind, "an event of the cluster was not published"),
            Err(_) => tracing::warn!(kind, "an event of the cluster was not published in time"),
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
        let Some(mut connection) = self.connection().await else { return };
        let event = ClusterEvent::pool_destroyed(instance, &self.process);
        match tokio::time::timeout(PATIENCE, events::publish_to_cluster(&mut connection, &event)).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!(%error, instance, "the event of a moved server was not published"),
            Err(_) => tracing::warn!(instance, "the event of a moved server was not published in time"),
        }
    }

    /// Tells every process that the rows of a table changed, so that the users kept for the tokens of a
    /// database token generator which reads that table are read again (`publishTableRemoval`). A process which
    /// does not hear it still reads them again when they expire.
    pub async fn db_tokens_of_table_dropped(&self, table_key: &str) {
        let Some(mut connection) = self.connection().await else { return };
        let event = CacheEvent::db_tokens_of_table_dropped(table_key, &self.process);
        match tokio::time::timeout(PATIENCE, events::publish(&mut connection, &event)).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!(%error, table_key, "the event of a changed table was not published"),
            Err(_) => tracing::warn!(table_key, "the event of a changed table was not published in time"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
