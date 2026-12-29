//! Realtime across the processes of an installation, on the Redis they share (`redisInternal`), as API Maker's own
//! WebSocket events go across them.
//!
//! - **One channel of the project** (`AM:supabase:<project>:realtime`) : each process publishes what its clients and
//!   its feed made (broadcasts, broadcasts of the database, changes with the subscriptions which see them, presence
//!   diffs), every other process tells its own clients ([`super::Hub::remote`]).
//! - **Presence** is kept in a hash of Redis per topic (`AM:supabase:<project>:presence:<topic>`), each meta with the
//!   time it is good until : a process renews its own, so what a process which went had tracked goes after a minute.
//!   A join reads the presence of every process.
//! - **One feed of the database** for the cluster : the process which holds the lock of the project
//!   (`AM:supabase:<project>:realtime:feed`, renewed while it runs) reads the slots ; another one takes it when it
//!   goes. The subscriptions of `postgres_changes` are rows of `realtime.subscription` : the holder sees the ones of
//!   every process, and names them with each change.
//! - **What each process needs the feed for** (`AM:supabase:<project>:realtime:demand`) : its clients of the channels,
//!   and the API Maker clients connected to it which wait for the WebSocket events of the changes. The holder keeps
//!   the feed while another process needs it.
//!
//! A server without Redis is alone : nothing is published, the presence and the feed are its own.

use std::sync::{Arc, Weak};
use std::time::Duration;

use futures_util::StreamExt as _;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::mpsc;

use crate::app::App;

/// How long the lock of the feed holds without being renewed.
pub(super) const FEED_LOCK: Duration = Duration::from_secs(30);
/// How long a meta of presence is good without being renewed.
pub(super) const PRESENCE_LIFE: Duration = Duration::from_secs(60);
/// How long a note that a process has clients joined is good.
pub(super) const DEMAND_LIFE: Duration = Duration::from_secs(30);
/// What the field of a process in the hash of the demand ends with when it says that API Maker clients connected to
/// it wait for the WebSocket events of the changes. The field of its clients of the channels is the process alone.
const LISTENERS: &str = "|listeners";

/// What the other processes of a project need the feed for.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Demand {
    /// Clients of the channels are joined to one of them.
    pub clients: bool,
    /// API Maker clients connected to one of them wait for the WebSocket events of the changes.
    pub listeners: bool,
}

/// What a process tells the others of the project : what its clients, its REST broadcasts and its feed made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Remote {
    /// A broadcast of a client in a text message : the payload as the clients get it.
    Broadcast {
        /// `realtime:<topic>`.
        topic: String,
        /// On the private channel of the topic.
        private: bool,
        /// The payload, its fields in order.
        payload: String,
    },
    /// A broadcast of a client in a binary message (serializer 2.0.0).
    Binary {
        /// `realtime:<topic>`.
        topic: String,
        /// On the private channel of the topic.
        private: bool,
        /// Its event.
        event: String,
        /// Its meta, in Base64.
        meta: String,
        /// Whether its payload is JSON.
        json: bool,
        /// Its payload, in Base64.
        payload: String,
    },
    /// A broadcast of `POST /realtime/v1/api/broadcast` : its fields as the clients get them.
    Rest {
        /// `realtime:<topic>`.
        topic: String,
        /// On the private channel of the topic.
        private: bool,
        /// `{"event","payload","type"}`.
        fields: String,
    },
    /// A broadcast of the database (`realtime.messages`).
    Database {
        /// Its id.
        id: String,
        /// The topic, without `realtime:`.
        topic: String,
        /// Its event.
        event: String,
        /// On the private channel of the topic.
        private: bool,
        /// Its payload, as PostgreSQL wrote it ; in Base64 when it is bytes.
        payload: String,
        /// Whether its payload is bytes.
        #[serde(default)]
        bytes: bool,
    },
    /// A change of the database, with the subscriptions which see it.
    Change {
        /// The subscriptions which see it.
        ids: Vec<String>,
        /// Its `data`, as Realtime writes it.
        data: String,
    },
    /// What changed of the presence of a topic.
    Presence {
        /// `realtime:<topic>`.
        topic: String,
        /// On the private channel of the topic.
        private: bool,
        /// What joined.
        joins: Value,
        /// What left.
        leaves: Value,
    },
}

/// A message on the channel : who sent it, and what.
#[derive(Debug, Serialize, Deserialize)]
struct Envelope {
    from: String,
    #[serde(flatten)]
    remote: Remote,
}

/// What the task which talks to Redis is given to do, in order.
#[derive(Debug)]
enum Command {
    Publish(String),
    PresenceSet { key: String, field: String, value: String },
    PresenceDel { key: String, fields: Vec<String> },
}

/// The bus of the project of a process.
#[derive(Debug)]
pub struct Bus {
    app: Weak<App>,
    /// This process.
    pub process: String,
    /// `AM:supabase:<project>`.
    prefix: String,
    commands: mpsc::UnboundedSender<Command>,
}

/// Renews a key when this process holds it : `KEYS[1]` the key, `ARGV[1]` the process, `ARGV[2]` the milliseconds.
const RENEW_IF_MINE: &str =
    "if redis.call('get', KEYS[1]) == ARGV[1] then return redis.call('pexpire', KEYS[1], ARGV[2]) else return 0 end";
/// Removes a key when this process holds it.
const RELEASE_IF_MINE: &str =
    "if redis.call('get', KEYS[1]) == ARGV[1] then return redis.call('del', KEYS[1]) else return 0 end";

impl Bus {
    /// The bus of a project, its tasks started : `None` for a server without Redis, which is alone.
    pub fn start(app: &Arc<App>, context: &Arc<super::super::Context>) -> Option<Arc<Self>> {
        if !app.events.has_node() {
            return None;
        }
        let prefix = format!("AM:supabase:{}", context.project.name);
        let (commands, mut waiting) = mpsc::unbounded_channel::<Command>();
        let bus = Arc::new(Self {
            app: Arc::downgrade(app),
            process: app.settings.identity.unique_process_id.clone(),
            prefix,
            commands,
        });
        // What is published and written, in the order it was made.
        let channel = bus.channel();
        let publisher = Arc::downgrade(app);
        let channel_out = channel.clone();
        tokio::spawn(async move {
            while let Some(command) = waiting.recv().await {
                let Some(app) = publisher.upgrade() else { return };
                match command {
                    Command::Publish(text) => app.events.publish(&channel_out, &text).await,
                    Command::PresenceSet { key, field, value } => {
                        let Some(mut connection) = app.events.connection().await else { continue };
                        let _: redis::RedisResult<()> = redis::pipe()
                            .cmd("HSET")
                            .arg(&key)
                            .arg(&field)
                            .arg(&value)
                            .ignore()
                            .cmd("PEXPIRE")
                            .arg(&key)
                            .arg(PRESENCE_LIFE.as_millis() as u64 * 10)
                            .ignore()
                            .query_async(&mut connection)
                            .await;
                    }
                    Command::PresenceDel { key, fields } => {
                        let Some(mut connection) = app.events.connection().await else { continue };
                        let _: redis::RedisResult<i64> =
                            redis::cmd("HDEL").arg(&key).arg(&fields).query_async(&mut connection).await;
                    }
                }
            }
        });
        // What the other processes publish, to the clients of this one.
        let listener = Arc::downgrade(app);
        let (context, process) = (Arc::clone(context), bus.process.clone());
        tokio::spawn(async move {
            loop {
                let Some(app) = listener.upgrade() else { return };
                let stream = app.events.subscribe(&[channel.as_str()]).await;
                drop(app);
                if let Some(mut stream) = stream {
                    while let Some(message) = stream.next().await {
                        let Ok(text) = message.get_payload::<String>() else { continue };
                        match serde_json::from_str::<Envelope>(&text) {
                            Ok(envelope) if envelope.from != process => context.realtime.remote(envelope.remote),
                            Ok(_) => {}
                            Err(error) => tracing::debug!(%error, "realtime : a message of the cluster was not read"),
                        }
                    }
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        });
        Some(bus)
    }

    /// The channel of the project.
    #[must_use]
    pub fn channel(&self) -> String {
        format!("{}:realtime", self.prefix)
    }

    /// Tells the other processes.
    pub fn publish(&self, remote: Remote) {
        let envelope = Envelope { from: self.process.clone(), remote };
        if let Ok(text) = serde_json::to_string(&envelope) {
            let _ = self.commands.send(Command::Publish(text));
        }
    }

    /// The hash of the presence of a topic.
    fn presence_hash(&self, presence_key: &str) -> String {
        format!("{}:presence:{presence_key}", self.prefix)
    }

    /// The field of a meta of this process in the hash of its topic.
    #[must_use]
    pub fn presence_field(&self, socket: u64, phx_ref: &str) -> String {
        format!("{}|{socket}|{phx_ref}", self.process)
    }

    /// Keeps a meta of presence of this process, good for [`PRESENCE_LIFE`].
    pub fn presence_set(&self, presence_key: &str, field: String, key: &str, meta: &Value) {
        let until = chrono::Utc::now().timestamp_millis() + PRESENCE_LIFE.as_millis() as i64;
        let value = serde_json::json!({ "key": key, "meta": meta, "until": until }).to_string();
        let _ = self.commands.send(Command::PresenceSet { key: self.presence_hash(presence_key), field, value });
    }

    /// Forgets metas of presence of this process.
    pub fn presence_del(&self, presence_key: &str, fields: Vec<String>) {
        if !fields.is_empty() {
            let _ = self.commands.send(Command::PresenceDel { key: self.presence_hash(presence_key), fields });
        }
    }

    /// The metas of presence of the other processes on a topic, which are still good : `(key, meta)`, in the order of
    /// their fields.
    pub async fn presence_of_others(&self, presence_key: &str) -> Vec<(String, Value)> {
        let Some(app) = self.app.upgrade() else { return Vec::new() };
        let Some(mut connection) = app.events.connection().await else { return Vec::new() };
        let found: redis::RedisResult<Vec<(String, String)>> =
            redis::cmd("HGETALL").arg(self.presence_hash(presence_key)).query_async(&mut connection).await;
        let now = chrono::Utc::now().timestamp_millis();
        let mut entries: Vec<(String, Value)> = found
            .unwrap_or_default()
            .into_iter()
            .filter(|(field, _)| !field.starts_with(&format!("{}|", self.process)))
            .filter_map(|(field, value)| serde_json::from_str::<Value>(&value).ok().map(|value| (field, value)))
            .filter(|(_, value)| value.get("until").and_then(Value::as_i64).is_some_and(|until| until > now))
            .collect();
        entries.sort_by(|left, right| left.0.cmp(&right.0));
        entries
            .into_iter()
            .filter_map(|(_, value)| {
                let key = value.get("key").and_then(Value::as_str)?.to_owned();
                Some((key, value.get("meta").cloned().unwrap_or(Value::Null)))
            })
            .collect()
    }

    /// The key of the lock of the feed.
    fn feed_lock(&self) -> String {
        format!("{}:realtime:feed", self.prefix)
    }

    /// Takes the lock of the feed, or renews it when this process holds it : whether it holds it now.
    pub async fn hold_feed(&self) -> bool {
        let Some(app) = self.app.upgrade() else { return false };
        let Some(mut connection) = app.events.connection().await else { return false };
        let millis = FEED_LOCK.as_millis() as u64;
        let taken: redis::RedisResult<Option<String>> = redis::cmd("SET")
            .arg(self.feed_lock())
            .arg(&self.process)
            .arg("NX")
            .arg("PX")
            .arg(millis)
            .query_async(&mut connection)
            .await;
        if matches!(taken, Ok(Some(_))) {
            return true;
        }
        let renewed: redis::RedisResult<i64> = redis::cmd("EVAL")
            .arg(RENEW_IF_MINE)
            .arg(1)
            .arg(self.feed_lock())
            .arg(&self.process)
            .arg(millis)
            .query_async(&mut connection)
            .await;
        renewed.is_ok_and(|renewed| renewed == 1)
    }

    /// Lets the lock of the feed go, when this process holds it.
    pub async fn release_feed(&self) {
        let Some(app) = self.app.upgrade() else { return };
        let Some(mut connection) = app.events.connection().await else { return };
        let _: redis::RedisResult<i64> = redis::cmd("EVAL")
            .arg(RELEASE_IF_MINE)
            .arg(1)
            .arg(self.feed_lock())
            .arg(&self.process)
            .query_async(&mut connection)
            .await;
    }

    /// The hash of the processes which have clients joined.
    fn demand_hash(&self) -> String {
        format!("{}:realtime:demand", self.prefix)
    }

    /// Notes what this process needs the feed for (for [`DEMAND_LIFE`]) : clients of the channels joined here, API
    /// Maker clients connected here which wait for the WebSocket events of the changes. What it no longer needs it for
    /// is taken out.
    pub async fn note_demand(&self, clients: bool, listeners: bool) {
        let Some(app) = self.app.upgrade() else { return };
        let Some(mut connection) = app.events.connection().await else { return };
        let until = chrono::Utc::now().timestamp_millis() + DEMAND_LIFE.as_millis() as i64;
        let mut pipeline = redis::pipe();
        for (field, needed) in [(self.process.clone(), clients), (format!("{}{LISTENERS}", self.process), listeners)] {
            if needed {
                pipeline.cmd("HSET").arg(self.demand_hash()).arg(field).arg(until).ignore();
            } else {
                pipeline.cmd("HDEL").arg(self.demand_hash()).arg(field).ignore();
            }
        }
        let _: redis::RedisResult<()> = pipeline.query_async(&mut connection).await;
    }

    /// What the other processes need the feed for, as their notes which are still good say.
    pub async fn others_demand(&self) -> Demand {
        let Some(app) = self.app.upgrade() else { return Demand::default() };
        let Some(mut connection) = app.events.connection().await else { return Demand::default() };
        let found: redis::RedisResult<Vec<(String, i64)>> =
            redis::cmd("HGETALL").arg(self.demand_hash()).query_async(&mut connection).await;
        let now = chrono::Utc::now().timestamp_millis();
        let mut demand = Demand::default();
        for (field, until) in found.unwrap_or_default() {
            let (process, listeners) =
                field.strip_suffix(LISTENERS).map_or((field.as_str(), false), |process| (process, true));
            if process == self.process || until <= now {
                continue;
            }
            if listeners {
                demand.listeners = true;
            } else {
                demand.clients = true;
            }
        }
        demand
    }

    /// Whether another process needs the feed : clients of the channels are joined to it, or API Maker clients
    /// connected to it wait for the WebSocket events of the changes.
    pub async fn others_have_clients(&self) -> bool {
        let demand = self.others_demand().await;
        demand.clients || demand.listeners
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_goes_across_reads_back_as_it_was() {
        let remotes = [
            Remote::Broadcast { topic: "realtime:room".to_owned(), private: false, payload: r#"{"a":1}"#.to_owned() },
            Remote::Binary {
                topic: "realtime:room".to_owned(),
                private: true,
                event: "ev".to_owned(),
                meta: "e30=".to_owned(),
                json: false,
                payload: "AAEC".to_owned(),
            },
            Remote::Rest { topic: "realtime:r".to_owned(), private: false, fields: "{}".to_owned() },
            Remote::Database {
                id: "1".to_owned(),
                topic: "t".to_owned(),
                event: "e".to_owned(),
                private: true,
                payload: r#"{"n": 1}"#.to_owned(),
                bytes: false,
            },
            Remote::Change { ids: vec!["a3a1e000-1".to_owned()], data: r#"{"type":"INSERT"}"#.to_owned() },
            Remote::Presence {
                topic: "realtime:room".to_owned(),
                private: false,
                joins: serde_json::json!({ "k": { "metas": [] } }),
                leaves: serde_json::json!({}),
            },
        ];
        for remote in remotes {
            let text = serde_json::to_string(&Envelope { from: "p1".to_owned(), remote: remote.clone() }).unwrap();
            let read: Envelope = serde_json::from_str(&text).unwrap();
            assert_eq!(read.from, "p1");
            assert_eq!(read.remote, remote, "{text}");
        }
    }

    #[test]
    fn a_message_names_its_kind() {
        let text = serde_json::to_string(&Envelope {
            from: "p".to_owned(),
            remote: Remote::Change { ids: Vec::new(), data: "{}".to_owned() },
        })
        .unwrap();
        assert_eq!(text, r#"{"from":"p","kind":"change","ids":[],"data":"{}"}"#);
    }
}
