//! Realtime : the channels of Supabase Realtime on `/realtime/v1/websocket` (Phoenix channels, serializers 1.0.0 and
//! 2.0.0) and its REST broadcast (`POST /realtime/v1/api/broadcast`), answered as Realtime answers them.
//!
//! - Broadcast : from a client (JSON, or the binary frames of 2.0.0, with `self` and `ack`), from REST, and from the
//!   database (`realtime.send`, read from `realtime.messages` : [`feed`]).
//! - Presence : `track` and `untrack`, `presence_state` on join (or on the first track), `presence_diff` to every
//!   client of the channel, a leave when a client goes.
//! - `postgres_changes` : each binding of a join is a row of `realtime.subscription` with the claims of the client,
//!   and the feed sends each change to the subscriptions Realtime's own SQL says see it ([`feed`]).
//! - Private channels : a join, a broadcast or a track is allowed by the policies of `realtime.messages`, through
//!   Realtime's own `realtime.authorize`.
//!
//! Across the processes of an installation, through its Redis ([`cluster`]) : what a process's clients and feed make
//! is told to the clients of the others, presence is kept in Redis, one process of the cluster reads the database.
//! Each change of a table of the publication is told as the WebSocket event `supabase/realtime/<schema>/<table>` too,
//! so that API Maker's own clients hear it ([`feed`]).

pub mod cluster;
mod feed;
pub mod frames;

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use base64::Engine as _;
use serde_json::{Map, Value, json};
use tokio::sync::mpsc;

use am_supabase::rest::error::ApiError;

use super::{Asked, Context, Reply};
use crate::app::App;
use cluster::{Bus, Remote};
use frames::{Push, Vsn, quote};

/// What a socket is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Out {
    /// A text message.
    Text(String),
    /// A binary message.
    Binary(Vec<u8>),
}

/// How many messages wait for a socket which does not read : more are dropped.
pub const WAITING: usize = 8192;

/// The first part of the ids of the subscriptions an engine makes : what tells them from the ones of Supabase
/// Realtime, when both serve one database, and what the feed sweeps when the process which made them went.
const MARK: &str = "a3a1e000";

/// Makes the subscriptions of a binding, one for each table of the publication it names : `$1` the publication, `$2`
/// the schema, `$3` the table (`*` : any), `$4` the id of the subscription, `$5` the filters (JSON), `$6` the claims,
/// `$7` the action (`*`, `INSERT`…). Realtime's own statement.
const SUBSCRIBE: &str = "WITH sub_tables AS (
  SELECT format('%I.%I', pub.schemaname, pub.tablename)::regclass AS entity
  FROM pg_publication_tables pub
  WHERE pub.pubname = $1::text
    AND pub.schemaname LIKE (CASE $2::text WHEN '*' THEN '%' ELSE $2::text END)
    AND pub.tablename LIKE (CASE $3::text WHEN '*' THEN '%' ELSE $3::text END)
)
INSERT INTO realtime.subscription AS x (subscription_id, entity, filters, claims, action_filter)
SELECT $4::text::uuid, sub_tables.entity,
  ARRAY(SELECT ROW(f ->> 0, (f ->> 1)::realtime.equality_op, f ->> 2, (f ->> 3)::boolean)::realtime.user_defined_filter
        FROM jsonb_array_elements($5::jsonb) f),
  $6::jsonb, $7::text
FROM sub_tables
RETURNING id";

/// Removes subscriptions : `$1` their ids.
const UNSUBSCRIBE: &str = "DELETE FROM realtime.subscription WHERE subscription_id = ANY($1::uuid[])";

/// Gives subscriptions the claims of a new token : `$1` the claims, `$2` their ids.
const RECLAIM: &str = "UPDATE realtime.subscription SET claims = $1::jsonb WHERE subscription_id = ANY($2::uuid[])";

/// What the policies of `realtime.messages` allow on a topic, by Realtime's own function : `$1` the role, `$2` the topic,
/// `$3` the claims, `$4` the user, `$5` the headers, `$6` the extensions to read, `$7` the ones to write.
const AUTHORIZE: &str = "SELECT array_to_json(read_allowed)::text, array_to_json(write_allowed)::text
  FROM realtime.authorize($1::text, $2::text, $3::text, $4::text, $5::text, $6::text[], $7::text[])";

/// The operators of a filter of `postgres_changes` (`realtime.equality_op`).
const OPERATORS: [&str; 13] =
    ["eq", "neq", "lt", "lte", "gt", "gte", "in", "like", "ilike", "is", "match", "imatch", "isdistinct"];

/// The channels of a project : who is joined to each topic, the presence of each, and which channel each
/// subscription of `postgres_changes` belongs to.
#[derive(Default)]
pub struct Hub {
    next_socket: AtomicU64,
    members: parking_lot::Mutex<HashMap<String, Vec<Member>>>,
    presence: parking_lot::Mutex<HashMap<String, BTreeMap<String, Vec<Meta>>>>,
    routes: parking_lot::Mutex<HashMap<String, Route>>,
    feed: feed::Feed,
    /// The other processes of the installation, once the project started with a Redis.
    bus: parking_lot::RwLock<Option<Arc<Bus>>>,
    /// The server, once the project started : what the WebSocket events of the changes are told through.
    app: parking_lot::RwLock<Option<Weak<App>>>,
    /// The feed runs whether a client is joined or not : the account has WebSocket events of tables, or webhooks.
    always_on: std::sync::atomic::AtomicBool,
    /// The process stops : the feed is not started again ([`Self::leave`]).
    leaving: std::sync::atomic::AtomicBool,
}

impl std::fmt::Debug for Hub {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Hub")
            .field("topics", &self.members.lock().len())
            .field("subscriptions", &self.routes.lock().len())
            .finish_non_exhaustive()
    }
}

/// A client joined to a topic.
#[derive(Debug, Clone)]
struct Member {
    socket: u64,
    out: mpsc::Sender<Out>,
    vsn: Vsn,
    private: bool,
    /// It is told of presence : `presence.enabled`, or since it tracked.
    presence: bool,
}

/// One presence of a key : what a client tracked.
#[derive(Debug, Clone)]
struct Meta {
    socket: u64,
    phx_ref: String,
    phx_ref_prev: Option<String>,
    state: Map<String, Value>,
}

impl Meta {
    /// As Realtime writes it : what was tracked and `phx_ref`, in the order of their names.
    fn json(&self) -> Value {
        let mut fields: BTreeMap<String, Value> =
            self.state.iter().map(|(name, value)| (name.clone(), frames::sorted(value))).collect();
        fields.insert("phx_ref".to_owned(), Value::String(self.phx_ref.clone()));
        if let Some(previous) = &self.phx_ref_prev {
            fields.insert("phx_ref_prev".to_owned(), Value::String(previous.clone()));
        }
        Value::Object(fields.into_iter().collect())
    }
}

/// The channel a subscription belongs to.
#[derive(Debug, Clone)]
struct Route {
    socket: u64,
    topic: String,
    binding: u32,
}

/// The key of the presence of a topic : the presence of a private channel is not the one of the public channel of
/// the same name.
fn presence_key(topic: &str, private: bool) -> String {
    if private { format!("private:{topic}") } else { topic.to_owned() }
}

/// `{"key":{"metas":[…]}}`, keys in order.
fn metas_json(entries: &BTreeMap<String, Vec<Meta>>) -> Value {
    Value::Object(
        entries
            .iter()
            .filter(|(_, metas)| !metas.is_empty())
            .map(|(key, metas)| (key.clone(), json!({ "metas": metas.iter().map(Meta::json).collect::<Vec<_>>() })))
            .collect(),
    )
}

/// Gives a message to a client : a client which does not read loses what it can not hold.
fn send(member: &Member, out: Out) {
    send_to(&member.out, out);
}

fn send_to(sender: &mpsc::Sender<Out>, out: Out) {
    if let Err(mpsc::error::TrySendError::Full(_)) = sender.try_send(out) {
        tracing::debug!("realtime : a client reads too slowly, a message to it was dropped");
    }
}

/// A broadcast of a client in a binary message, as a client of a serializer gets it : the binary frame of 2.0.0 (its
/// fields as they came), else JSON with the payload as its JSON or as Base64.
fn binary_broadcast(vsn: Vsn, topic: &str, event: &str, meta: &[u8], json: bool, payload: &[u8]) -> Out {
    let as_json = |vsn: Vsn| {
        let payload = if json {
            serde_json::from_slice::<Value>(payload).map(|value| frames::sorted(&value)).unwrap_or(Value::Null)
        } else {
            Value::String(base64::engine::general_purpose::STANDARD.encode(payload))
        };
        let mut fields = Map::new();
        fields.insert("event".to_owned(), Value::String(event.to_owned()));
        if let Ok(meta) = serde_json::from_slice::<Value>(meta) {
            fields.insert("meta".to_owned(), frames::sorted(&meta));
        }
        fields.insert("payload".to_owned(), payload);
        fields.insert("type".to_owned(), Value::String("broadcast".to_owned()));
        Out::Text(frames::text(vsn, None, None, topic, "broadcast", &Value::Object(fields).to_string()))
    };
    match vsn {
        Vsn::V2 => {
            frames::user_broadcast(topic, event, meta, json, payload).map_or_else(|| as_json(Vsn::V2), Out::Binary)
        }
        Vsn::V1 => as_json(Vsn::V1),
    }
}

/// The name of the WebSocket event of the changes of a table : `supabase/realtime/public/tasks`, as the names of
/// WebSocket events are written (letters, digits, `_`, `-`, spaces and `/` : [`name_part`]).
#[must_use]
pub fn event_name(schema: &str, table: &str) -> String {
    format!("supabase/realtime/{}/{}", name_part(schema), name_part(table))
}

/// A part of the name of a WebSocket event : what the names of items take (`[a-zA-Z0-9_ -]`), any other letter `_`.
#[must_use]
pub fn name_part(text: &str) -> String {
    text.chars()
        .map(|letter| if letter.is_ascii_alphanumeric() || matches!(letter, '_' | ' ' | '-') { letter } else { '_' })
        .collect()
}

/// A new `phx_ref` : 12 random bytes in Base64, 16 characters, as Phoenix makes them.
fn new_ref() -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&uuid::Uuid::new_v4().as_bytes()[..12])
}

impl Hub {
    /// Joins the hub to its server and to the other processes : what they publish reaches the clients of this one, and
    /// this one renews its presence and says whether it has clients, while it runs.
    pub fn attach(&self, app: &Arc<App>, context: &Arc<Context>) {
        *self.app.write() = Some(Arc::downgrade(app));
        let Some(bus) = Bus::start(app, context) else { return };
        *self.bus.write() = Some(Arc::clone(&bus));
        let context = Arc::clone(context);
        tokio::spawn(async move {
            let mut every = tokio::time::interval(std::time::Duration::from_secs(10));
            let mut turn: u32 = 0;
            loop {
                every.tick().await;
                turn = turn.wrapping_add(1);
                let hub = &context.realtime;
                bus.note_demand(!hub.is_empty()).await;
                // A process with clients, or a project whose events need the feed, takes it when nobody holds it (the
                // process which held it went).
                if (!hub.is_empty() || hub.always_on()) && !hub.feed.runs_here().await {
                    let _ = hub.feed.ensure(&context).await;
                }
                // The metas of this process are renewed well before they are no longer good.
                if turn % 2 == 0 {
                    for (presence_key, entries) in hub.presence.lock().iter() {
                        for (key, metas) in entries {
                            for meta in metas {
                                bus.presence_set(
                                    presence_key,
                                    bus.presence_field(meta.socket, &meta.phx_ref),
                                    key,
                                    &meta.json(),
                                );
                            }
                        }
                    }
                }
            }
        });
    }

    /// The bus of the cluster, when there is one.
    fn bus(&self) -> Option<Arc<Bus>> {
        self.bus.read().clone()
    }

    /// The server, while it runs.
    pub(crate) fn app(&self) -> Option<Arc<App>> {
        self.app.read().as_ref().and_then(Weak::upgrade)
    }

    /// Tells the other processes, when there are some.
    fn publish(&self, remote: Remote) {
        if let Some(bus) = self.bus() {
            bus.publish(remote);
        }
    }

    /// What another process published : to the clients of this one.
    pub(super) fn remote(&self, remote: Remote) {
        match remote {
            Remote::Broadcast { topic, private, payload } => self.to_topic(&topic, private, None, |member| {
                Out::Text(frames::text(member.vsn, None, None, &topic, "broadcast", &payload))
            }),
            Remote::Binary { topic, private, event, meta, json, payload } => {
                let decode = |text: &str| base64::engine::general_purpose::STANDARD.decode(text).unwrap_or_default();
                let (meta, payload) = (decode(&meta), decode(&payload));
                self.to_topic(&topic, private, None, |member| {
                    binary_broadcast(member.vsn, &topic, &event, &meta, json, &payload)
                });
            }
            Remote::Rest { topic, private, fields } => self.to_topic(&topic, private, None, |member| {
                Out::Text(frames::text(member.vsn, None, None, &topic, "broadcast", &fields))
            }),
            Remote::Database { id, topic, event, private, payload } => {
                self.deliver_database_broadcast(&feed::Message { id, topic, event, private, payload });
            }
            Remote::Change { ids, data } => self.deliver_change(&ids, &data),
            Remote::Presence { topic, private, joins, leaves } => self.presence_diff(&topic, private, &joins, &leaves),
        }
    }

    /// Whether no client is joined to any topic.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.members.lock().is_empty()
    }

    /// Whether the feed runs whether a client is joined or not.
    #[must_use]
    pub fn always_on(&self) -> bool {
        self.always_on.load(Ordering::Relaxed)
    }

    /// Whether the process stops ([`Self::leave`]).
    #[must_use]
    pub fn is_leaving(&self) -> bool {
        self.leaving.load(Ordering::SeqCst)
    }

    /// The process stops : its feed of the database ends, and the lock of the feed is let go, so that another process
    /// of the installation (or the next engine of the project, started at once) reads the changes now, not once the
    /// lock runs out ; this process no longer counts as one with clients. Nothing starts the feed here afterwards.
    pub async fn leave(&self) {
        self.leaving.store(true, Ordering::SeqCst);
        self.feed.halt().await;
        if let Some(bus) = self.bus() {
            bus.release_feed().await;
            bus.note_demand(false).await;
        }
    }

    /// Says whether the feed runs whether a client is joined or not : the account has WebSocket events of tables, or
    /// webhooks. Started at once when it has to.
    pub async fn set_always_on(&self, context: &Arc<Context>, on: bool) {
        self.always_on.store(on, Ordering::Relaxed);
        if on && let Err(why) = self.feed.ensure(context).await {
            tracing::warn!(%why, "realtime : the changes of the database can not be read for the WebSocket events of the tables");
        }
    }

    /// A raw change of a table : told as the WebSocket event `supabase/realtime/<schema>/<table>` of the project's
    /// account, with the payload supabase-js gives a callback of `postgres_changes`, to API Maker's own clients.
    async fn tell_event(&self, context: &Arc<Context>, raw: &feed::Raw) -> usize {
        // The webhooks of its table : delivered once in the cluster, by the process which holds the feed.
        super::webhooks::deliver(
            context,
            &raw.kind,
            &raw.schema,
            &raw.table,
            raw.record.as_deref(),
            raw.old_record.as_deref(),
        );
        let (Some(app), Some(account)) = (self.app(), context.account()) else { return 0 };
        let user = account.to_hex();
        let mut told = 0;
        for webhook in context.webhooks.list().iter().filter(|webhook| {
            webhook.table == format!("{}.{}", raw.schema, raw.table) && webhook.events.contains(&raw.kind)
        }) {
            let event = crate::ws::keys::Event {
                kind: "CUSTOM_WS_EVENTS".to_owned(),
                api_name: super::webhooks::event_name(&webhook.name),
                ..crate::ws::keys::Event::default()
            };
            let body = super::webhooks::payload(
                &raw.kind,
                &raw.schema,
                &raw.table,
                raw.record.as_deref(),
                raw.old_record.as_deref(),
            );
            let data = serde_json::from_str::<Value>(&body).map(am_value::json5::from_json).unwrap_or(bson::Bson::Null);
            told += crate::ws::tell_now(&app, &user, &event, &bson::doc! { "data": data }).await;
        }
        let event = crate::ws::keys::Event {
            kind: "CUSTOM_WS_EVENTS".to_owned(),
            api_name: event_name(&raw.schema, &raw.table),
            ..crate::ws::keys::Event::default()
        };
        let data = am_value::json5::from_json(raw.payload());
        told + crate::ws::tell_now(&app, &user, &event, &bson::doc! { "data": data }).await
    }

    /// The topics clients of this process are joined to, with how many clients each, by name.
    #[must_use]
    pub fn topics(&self) -> Vec<(String, usize)> {
        let mut topics: Vec<(String, usize)> =
            self.members.lock().iter().map(|(topic, members)| (topic.clone(), members.len())).collect();
        topics.sort();
        topics
    }

    /// How many clients are joined, all topics counted.
    #[must_use]
    pub fn joined(&self) -> usize {
        self.members.lock().values().map(Vec::len).sum()
    }

    /// The ids of the subscriptions of this process.
    fn subscription_ids(&self) -> Vec<String> {
        self.routes.lock().keys().cloned().collect()
    }

    fn add(&self, topic: &str, member: Member) {
        self.members.lock().entry(topic.to_owned()).or_default().push(member);
    }

    fn remove(&self, socket: u64, topic: &str) {
        let mut members = self.members.lock();
        if let Some(list) = members.get_mut(topic) {
            list.retain(|member| member.socket != socket);
            if list.is_empty() {
                members.remove(topic);
            }
        }
    }

    fn presence_on(&self, socket: u64, topic: &str) {
        if let Some(member) =
            self.members.lock().get_mut(topic).and_then(|list| list.iter_mut().find(|member| member.socket == socket))
        {
            member.presence = true;
        }
    }

    /// Sends to the clients of a topic which are on its private or its public channel, but one.
    fn to_topic(&self, topic: &str, private: bool, except: Option<u64>, make: impl Fn(&Member) -> Out) {
        if let Some(list) = self.members.lock().get(topic) {
            for member in list.iter().filter(|member| member.private == private && Some(member.socket) != except) {
                send(member, make(member));
            }
        }
    }

    /// A change of the database, to the channels of the subscriptions which see it.
    fn deliver_change(&self, ids: &[String], data: &str) {
        let mut channels: Vec<(u64, String, Vec<u32>)> = Vec::new();
        {
            let routes = self.routes.lock();
            for route in ids.iter().filter_map(|id| routes.get(id)) {
                match channels.iter_mut().find(|(socket, topic, _)| *socket == route.socket && *topic == route.topic) {
                    Some((_, _, bindings)) if !bindings.contains(&route.binding) => bindings.push(route.binding),
                    Some(_) => {}
                    None => channels.push((route.socket, route.topic.clone(), vec![route.binding])),
                }
            }
        }
        if channels.is_empty() {
            return;
        }
        let members = self.members.lock();
        for (socket, topic, bindings) in channels {
            let Some(member) = members.get(&topic).and_then(|list| list.iter().find(|member| member.socket == socket))
            else {
                continue;
            };
            let ids: Vec<String> = bindings.iter().map(u32::to_string).collect();
            let payload = format!("{{\"data\":{data},\"ids\":[{}]}}", ids.join(","));
            send(member, Out::Text(frames::text(member.vsn, None, None, &topic, "postgres_changes", &payload)));
        }
    }

    /// A broadcast written in `realtime.messages`, to the clients of its topic : in a binary frame with its id as
    /// meta, the payload as PostgreSQL wrote it.
    fn deliver_database_broadcast(&self, message: &feed::Message) {
        let topic = format!("realtime:{}", message.topic);
        let meta = format!("{{\"id\":{}}}", quote(&message.id));
        let as_json = |vsn: Vsn| {
            let payload = format!(
                "{{\"event\":{},\"meta\":{meta},\"payload\":{},\"type\":\"broadcast\"}}",
                quote(&message.event),
                message.payload
            );
            Out::Text(frames::text(vsn, None, None, &topic, "broadcast", &payload))
        };
        self.to_topic(&topic, message.private, None, |member| match member.vsn {
            Vsn::V2 => {
                frames::user_broadcast(&topic, &message.event, meta.as_bytes(), true, message.payload.as_bytes())
                    .map_or_else(|| as_json(Vsn::V2), Out::Binary)
            }
            Vsn::V1 => as_json(Vsn::V1),
        });
    }

    /// Tracks the presence of a client under a key : what changed, as `joins` and `leaves`.
    fn track(&self, topic: &str, private: bool, socket: u64, key: &str, state: Map<String, Value>) -> (Value, Value) {
        let mut presence = self.presence.lock();
        let metas = presence.entry(presence_key(topic, private)).or_default().entry(key.to_owned()).or_default();
        let previous = metas.iter().position(|meta| meta.socket == socket).map(|at| metas.remove(at));
        let meta = Meta {
            socket,
            phx_ref: new_ref(),
            phx_ref_prev: previous.as_ref().map(|meta| meta.phx_ref.clone()),
            state,
        };
        let joins = json!({ key: { "metas": [meta.json()] } });
        if let Some(bus) = self.bus() {
            let name = presence_key(topic, private);
            if let Some(previous) = &previous {
                bus.presence_del(&name, vec![bus.presence_field(socket, &previous.phx_ref)]);
            }
            bus.presence_set(&name, bus.presence_field(socket, &meta.phx_ref), key, &meta.json());
        }
        metas.push(meta);
        let leaves = previous.map_or_else(|| json!({}), |meta| json!({ key: { "metas": [meta.json()] } }));
        (joins, leaves)
    }

    /// Forgets the presence of a client on a topic : the `leaves` it makes, when it had one.
    fn untrack(&self, topic: &str, private: bool, socket: u64) -> Option<Value> {
        let mut presence = self.presence.lock();
        let name = presence_key(topic, private);
        let entries = presence.get_mut(&name)?;
        let mut leaves: BTreeMap<String, Vec<Meta>> = BTreeMap::new();
        for (key, metas) in entries.iter_mut() {
            let (gone, kept): (Vec<Meta>, Vec<Meta>) = metas.drain(..).partition(|meta| meta.socket == socket);
            *metas = kept;
            if !gone.is_empty() {
                leaves.insert(key.clone(), gone);
            }
        }
        entries.retain(|_, metas| !metas.is_empty());
        if entries.is_empty() {
            presence.remove(&name);
        }
        if let Some(bus) = self.bus() {
            let fields = leaves.values().flatten().map(|meta| bus.presence_field(meta.socket, &meta.phx_ref)).collect();
            bus.presence_del(&name, fields);
        }
        if leaves.is_empty() { None } else { Some(metas_json(&leaves)) }
    }

    /// The presence of a topic in this process, as `presence_state` gives it.
    fn presence_state(&self, topic: &str, private: bool) -> String {
        self.presence
            .lock()
            .get(&presence_key(topic, private))
            .map_or_else(|| "{}".to_owned(), |entries| metas_json(entries).to_string())
    }

    /// The presence of a topic in every process : this process's metas first, in their order, then the other
    /// processes' ones kept in Redis.
    async fn presence_state_of_all(&self, topic: &str, private: bool) -> String {
        let name = presence_key(topic, private);
        let others = match self.bus() {
            Some(bus) => bus.presence_of_others(&name).await,
            None => Vec::new(),
        };
        if others.is_empty() {
            return self.presence_state(topic, private);
        }
        let mut state = match serde_json::from_str::<Value>(&self.presence_state(topic, private)) {
            Ok(Value::Object(state)) => state,
            _ => Map::new(),
        };
        for (key, meta) in others {
            let entry = state.entry(key).or_insert_with(|| json!({ "metas": [] }));
            if let Some(metas) = entry.get_mut("metas").and_then(Value::as_array_mut) {
                metas.push(meta);
            }
        }
        let ordered: BTreeMap<String, Value> = state.into_iter().collect();
        Value::Object(ordered.into_iter().collect()).to_string()
    }

    /// Tells the clients of a topic which hear presence what changed, in this process and the others.
    fn presence_changed(&self, topic: &str, private: bool, joins: &Value, leaves: &Value) {
        self.presence_diff(topic, private, joins, leaves);
        self.publish(Remote::Presence {
            topic: topic.to_owned(),
            private,
            joins: joins.clone(),
            leaves: leaves.clone(),
        });
    }

    /// Tells the clients of a topic in this process which hear presence what changed.
    fn presence_diff(&self, topic: &str, private: bool, joins: &Value, leaves: &Value) {
        let payload = format!("{{\"joins\":{joins},\"leaves\":{leaves}}}");
        if let Some(list) = self.members.lock().get(topic) {
            for member in list.iter().filter(|member| member.private == private && member.presence) {
                send(member, Out::Text(frames::text(member.vsn, None, None, topic, "presence_diff", &payload)));
            }
        }
    }
}

/// A binding of `postgres_changes` in a join : the changes a channel asks for.
#[derive(Debug, Clone, PartialEq)]
struct Binding {
    /// What the client is told, and what each change it sees names (`ids`).
    id: u32,
    event: String,
    schema: String,
    table: String,
    filter: Option<String>,
    /// The binding as the client gave it.
    asked: Map<String, Value>,
}

impl Binding {
    fn of(value: &Value) -> Option<Self> {
        let asked = value.as_object()?.clone();
        let text = |name: &str| asked.get(name).and_then(Value::as_str).map(str::to_owned);
        let event = text("event").unwrap_or_else(|| "*".to_owned());
        let schema = text("schema").unwrap_or_else(|| "public".to_owned());
        let table = text("table").unwrap_or_else(|| "*".to_owned());
        let filter = text("filter").filter(|filter| !filter.is_empty());
        let id = binding_id(&event, &schema, &table, filter.as_deref());
        Some(Self { id, event, schema, table, filter, asked })
    }

    /// The binding in the answer to the join : its id first, then what the client gave, in the order of the names.
    fn answer(&self) -> String {
        let mut names: Vec<&String> = self.asked.keys().filter(|name| *name != "id").collect();
        names.sort();
        let mut fields = vec![format!("\"id\":{}", self.id)];
        fields.extend(names.into_iter().map(|name| format!("{}:{}", quote(name), frames::sorted(&self.asked[name]))));
        format!("{{{}}}", fields.join(","))
    }

    /// The action of its subscriptions : `*`, `INSERT`, `UPDATE`, `DELETE`.
    fn action(&self) -> Result<String, String> {
        let action = self.event.to_uppercase();
        if ["*", "INSERT", "UPDATE", "DELETE"].contains(&action.as_str()) {
            Ok(action)
        } else {
            Err(format!("Error parsing `event` params: {}", self.event))
        }
    }
}

/// The id of a binding : the same for the same binding, as Realtime's (a hash of its parameters, under 2^27).
fn binding_id(event: &str, schema: &str, table: &str, filter: Option<&str>) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for part in [event, schema, table, filter.unwrap_or("")] {
        for byte in part.bytes().chain(std::iter::once(0)) {
            hash ^= u32::from(byte);
            hash = hash.wrapping_mul(0x0100_0193);
        }
    }
    hash & 0x07ff_ffff
}

/// The filters of a binding, as rows of `realtime.user_defined_filter` (`[column, op, value, negate]`) : `column=op.value`,
/// `column=not.op.value`, `column=in.(a,b)`.
fn filters_of(filter: Option<&str>) -> Result<Vec<Value>, String> {
    let Some(filter) = filter else { return Ok(Vec::new()) };
    let refused = || format!("Error parsing `filter` params: {filter}");
    let (column, rest) = filter.split_once('=').ok_or_else(refused)?;
    let (negate, rest) = rest.strip_prefix("not.").map_or((false, rest), |rest| (true, rest));
    let (operator, value) = rest.split_once('.').ok_or_else(refused)?;
    if column.is_empty() || !OPERATORS.contains(&operator) {
        return Err(refused());
    }
    let value = if operator == "in" {
        format!("{{{}}}", value.trim().trim_start_matches('(').trim_end_matches(')'))
    } else {
        value.to_owned()
    };
    Ok(vec![json!([column, operator, value, negate])])
}

/// A channel a socket joined.
#[derive(Debug)]
struct Channel {
    join_ref: Option<String>,
    /// The topic without `realtime:` : what the policies of `realtime.messages` see.
    sub_topic: String,
    private: bool,
    claims: Map<String, Value>,
    ack: bool,
    hears_itself: bool,
    presence_key: String,
    presence_on: bool,
    subscriptions: Vec<String>,
    /// Whether the policies allow broadcasts on the topic, once asked.
    may_broadcast: Option<bool>,
    /// Whether they allow presence, once asked.
    may_track: Option<bool>,
}

/// What the policies of `realtime.messages` allow : for each extension asked, whether it may be read, then written.
async fn authorize(
    context: &Context,
    claims: &Map<String, Value>,
    sub_topic: &str,
    headers: &str,
    read: &[&str],
    write: &[&str],
) -> Result<(Vec<bool>, Vec<bool>), String> {
    let list = |names: &[&str]| am_supabase::ident::array_literal(names.iter().map(|name| Some(*name)));
    let role = claims.get("role").and_then(Value::as_str).unwrap_or("anon").to_owned();
    let sub = claims.get("sub").and_then(Value::as_str).unwrap_or_default().to_owned();
    let values = [
        Some(role),
        Some(sub_topic.to_owned()),
        Some(Value::Object(claims.clone()).to_string()),
        Some(sub),
        Some(headers.to_owned()),
        Some(list(read)),
        Some(list(write)),
    ];
    let rows = context.sql(AUTHORIZE, &values).await.map_err(|error| error.to_string())?;
    let flags = |place: usize| -> Vec<bool> {
        rows.rows
            .first()
            .and_then(|row| row.get(place).cloned().flatten())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    };
    Ok((flags(0), flags(1)))
}

/// The claims of a token : a JWT of the project, or one of its API keys.
fn claims_of(context: &Context, token: &str, now: i64) -> Result<Map<String, Value>, String> {
    if token.starts_with("eyJ") {
        return context.keys.verify(token, now).map_err(|refused| match refused {
            am_crypto::jws::Refused::Expired => {
                let expired = am_crypto::jws::read_unchecked(token)
                    .and_then(|(_, claims)| claims.get("exp").and_then(Value::as_i64))
                    .map_or(0, |exp| now - exp);
                format!("Token has expired {expired} seconds ago")
            }
            _ => "Invalid token".to_owned(),
        });
    }
    context.keys.api_key(token, now).map(|(_, claims)| claims).ok_or_else(|| "Invalid token".to_owned())
}

/// A client of the channels : what it joined, and where its messages go. Fed by the task which reads its socket.
pub struct Socket {
    id: u64,
    context: Arc<Context>,
    out: mpsc::Sender<Out>,
    vsn: Vsn,
    /// The claims of the API key it came with : the role of a join without a token.
    key_claims: Map<String, Value>,
    /// The headers of its request, as JSON : what `request.headers` is for the policies.
    headers: String,
    channels: HashMap<String, Channel>,
}

impl Socket {
    /// A client which asks to become a socket of the channels : its API key checked. The receiver gives what it is
    /// to be sent.
    ///
    /// # Errors
    ///
    /// The answer to a request without a key of the project (401).
    pub fn open(
        context: &Arc<Context>,
        query: &str,
        headers: &[(String, String)],
        now: i64,
    ) -> Result<(Self, mpsc::Receiver<Out>), Reply> {
        let parameter = |name: &str| {
            query.split('&').find_map(|pair| {
                pair.split_once('=')
                    .filter(|(found, _)| *found == name)
                    .map(|(_, value)| am_supabase::rest::parse::decode(value))
            })
        };
        let header = |name: &str| headers.iter().find(|(found, _)| found == name).map(|(_, value)| value.clone());
        let Some(key) = parameter("apikey").or_else(|| header("apikey")).filter(|key| !key.is_empty()) else {
            return Err(Reply::of_error(
                &ApiError::new(401, "", "No API key found in request")
                    .hint("No `apikey` request header or url param was found."),
            ));
        };
        let Some((_, key_claims)) = context.keys.api_key(&key, now) else {
            return Err(Reply::of_error(
                &ApiError::new(401, "", "Invalid API key")
                    .hint("Double check your Supabase `anon` or `service_role` API key."),
            ));
        };
        let kept: Map<String, Value> = headers
            .iter()
            .filter(|(name, _)| !["authorization", "apikey", "cookie", "sec-websocket-key"].contains(&name.as_str()))
            .map(|(name, value)| (name.clone(), Value::String(value.clone())))
            .collect();
        let (out, outbox) = mpsc::channel(WAITING);
        let socket = Self {
            id: context.realtime.next_socket.fetch_add(1, Ordering::Relaxed) + 1,
            context: Arc::clone(context),
            out,
            vsn: Vsn::of_query(query),
            key_claims,
            headers: Value::Object(kept).to_string(),
            channels: HashMap::new(),
        };
        Ok((socket, outbox))
    }

    /// A text message of the client.
    pub async fn text(&mut self, text: &str) {
        let Some(push) = frames::read_text(text) else { return };
        match push.event.as_str() {
            "heartbeat" if push.topic == "phoenix" => self.reply(&push, "ok", "{}"),
            "phx_join" => self.join(push).await,
            "phx_leave" => self.leave(push).await,
            _ if !self.channels.contains_key(&push.topic) => {
                self.reply(&push, "error", r#"{"reason":"unmatched topic"}"#);
            }
            "access_token" => self.access_token(push).await,
            "broadcast" => self.broadcast(push).await,
            "presence" => self.presence(push).await,
            _ => {}
        }
    }

    /// A binary message of the client : a broadcast (serializer 2.0.0).
    pub async fn binary(&mut self, bytes: &[u8]) {
        let Some(push) = frames::read_binary(bytes) else { return };
        let Some(channel) = self.channels.get(&push.topic) else {
            let refused = Push {
                join_ref: push.join_ref,
                reference: push.reference,
                topic: push.topic,
                event: push.event,
                payload: Value::Null,
            };
            self.reply(&refused, "error", r#"{"reason":"unmatched topic"}"#);
            return;
        };
        let (private, ack, except) = (channel.private, channel.ack, (!channel.hears_itself).then_some(self.id));
        if self.may(&push.topic, "broadcast").await {
            let hub = &self.context.realtime;
            hub.to_topic(&push.topic, private, except, |member| {
                binary_broadcast(member.vsn, &push.topic, &push.event, &push.meta, push.json, &push.payload)
            });
            let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
            hub.publish(Remote::Binary {
                topic: push.topic.clone(),
                private,
                event: push.event.clone(),
                meta: encode(&push.meta),
                json: push.json,
                payload: encode(&push.payload),
            });
        }
        if ack {
            let replied = Push {
                join_ref: push.join_ref,
                reference: push.reference,
                topic: push.topic,
                event: push.event,
                payload: Value::Null,
            };
            self.reply(&replied, "ok", "{}");
        }
    }

    /// The socket closed : its channels are left, its presence goes, its subscriptions are removed.
    pub async fn closed(mut self) {
        for (topic, channel) in std::mem::take(&mut self.channels) {
            self.part(&topic, channel).await;
        }
    }

    fn say(&self, join_ref: Option<&str>, reference: Option<&str>, topic: &str, event: &str, payload: &str) {
        send_to(&self.out, Out::Text(frames::text(self.vsn, join_ref, reference, topic, event, payload)));
    }

    fn reply(&self, push: &Push, status: &str, response: &str) {
        let payload = format!("{{\"status\":\"{status}\",\"response\":{response}}}");
        self.say(push.join_ref.as_deref(), push.reference.as_deref(), &push.topic, "phx_reply", &payload);
    }

    async fn join(&mut self, push: Push) {
        let now = chrono::Utc::now().timestamp();
        // A topic joined again : the channel it had goes first.
        if let Some(before) = self.channels.remove(&push.topic) {
            self.part(&push.topic, before).await;
        }
        let config = push.payload.get("config").cloned().unwrap_or(Value::Null);
        let claims = match push.payload.get("access_token").and_then(Value::as_str).filter(|token| !token.is_empty()) {
            Some(token) => match claims_of(&self.context, token, now) {
                Ok(claims) => claims,
                Err(reason) => return self.reply(&push, "error", &json!({ "reason": reason }).to_string()),
            },
            None => self.key_claims.clone(),
        };
        let sub_topic = push.topic.strip_prefix("realtime:").unwrap_or(&push.topic).to_owned();
        let flag = |path: [&str; 2]| {
            config.get(path[0]).and_then(|part| part.get(path[1])).and_then(Value::as_bool).unwrap_or(false)
        };
        let private = config.get("private").and_then(Value::as_bool).unwrap_or(false);
        if private {
            let allowed =
                authorize(&self.context, &claims, &sub_topic, &self.headers, &["broadcast", "presence"], &[]).await;
            match allowed {
                Ok((read, _)) if read.first() == Some(&true) => {}
                Ok(_) => {
                    let reason = format!(
                        "Unauthorized: You do not have permissions to read from this Channel topic: {sub_topic}"
                    );
                    return self.reply(&push, "error", &json!({ "reason": reason }).to_string());
                }
                Err(why) => return self.reply(&push, "error", &json!({ "reason": why }).to_string()),
            }
        }
        let presence_key = config
            .get("presence")
            .and_then(|presence| presence.get("key"))
            .and_then(Value::as_str)
            .filter(|key| !key.is_empty())
            .map_or_else(|| uuid::Uuid::new_v4().to_string(), str::to_owned);
        let presence_on = flag(["presence", "enabled"]);
        let hears_itself = flag(["broadcast", "self"]);
        let bindings: Vec<Binding> = config
            .get("postgres_changes")
            .and_then(Value::as_array)
            .map(|list| list.iter().filter_map(Binding::of).collect())
            .unwrap_or_default();
        let hub = &self.context.realtime;
        hub.add(
            &push.topic,
            Member { socket: self.id, out: self.out.clone(), vsn: self.vsn, private, presence: presence_on },
        );
        // The feed runs while a client is joined : the changes and the broadcasts of the database reach it.
        let feed = hub.feed.ensure(&self.context).await;
        let listed: Vec<String> = bindings.iter().map(Binding::answer).collect();
        self.reply(&push, "ok", &format!("{{\"postgres_changes\":[{}]}}", listed.join(",")));
        let join_ref = push.join_ref.clone();
        if presence_on {
            let state = hub.presence_state_of_all(&push.topic, private).await;
            self.say(join_ref.as_deref(), None, &push.topic, "presence_state", &state);
        }
        let mut subscriptions = Vec::new();
        if !bindings.is_empty() {
            let made = match feed {
                Ok(()) => self.subscribe(&push.topic, &bindings, &claims).await,
                Err(why) => Err(why),
            };
            let system = match made {
                Ok(made) => {
                    subscriptions = made;
                    json!({ "message": "Subscribed to PostgreSQL", "status": "ok", "extension": "postgres_changes", "channel": sub_topic })
                }
                Err(why) => {
                    json!({ "message": why, "status": "error", "extension": "postgres_changes", "channel": sub_topic })
                }
            };
            self.say(join_ref.as_deref(), None, &push.topic, "system", &system.to_string());
        }
        self.channels.insert(
            push.topic,
            Channel {
                join_ref,
                sub_topic,
                private,
                claims,
                ack: flag(["broadcast", "ack"]),
                hears_itself,
                presence_key,
                presence_on,
                subscriptions,
                may_broadcast: None,
                may_track: None,
            },
        );
    }

    /// The subscriptions of the bindings of a channel. All or none : a binding which can not be subscribed undoes the
    /// others.
    async fn subscribe(
        &self,
        topic: &str,
        bindings: &[Binding],
        claims: &Map<String, Value>,
    ) -> Result<Vec<String>, String> {
        let hub = &self.context.realtime;
        let claims_text = Value::Object(claims.clone()).to_string();
        let mut made: Vec<String> = Vec::new();
        let mut outcome = Ok(());
        for binding in bindings {
            let action = match binding.action() {
                Ok(action) => action,
                Err(why) => {
                    outcome = Err(why);
                    break;
                }
            };
            let filters = match filters_of(binding.filter.as_deref()) {
                Ok(filters) => Value::Array(filters).to_string(),
                Err(why) => {
                    outcome = Err(why);
                    break;
                }
            };
            let id = format!("{MARK}{}", &uuid::Uuid::new_v4().to_string()[MARK.len()..]);
            // The route first : a change which comes as the row is written finds its channel.
            hub.routes
                .lock()
                .insert(id.clone(), Route { socket: self.id, topic: topic.to_owned(), binding: binding.id });
            made.push(id.clone());
            let values = [
                Some(feed::PUBLICATION.to_owned()),
                Some(binding.schema.clone()),
                Some(binding.table.clone()),
                Some(id),
                Some(filters.clone()),
                Some(claims_text.clone()),
                Some(action),
            ];
            match self.context.sql(SUBSCRIBE, &values).await {
                Ok(rows) if !rows.rows.is_empty() => {}
                Ok(_) => {
                    outcome = Err(format!(
                        "Unable to subscribe to changes with given parameters. Please check Realtime is enabled for the given connect parameters: [event: {}, schema: {}, table: {}, filters: {}]",
                        binding.event, binding.schema, binding.table, filters
                    ));
                    break;
                }
                Err(error) => {
                    outcome = Err(match &error {
                        super::SqlError::Server(server) => server.message.clone(),
                        super::SqlError::Unreachable(said) => said.clone(),
                    });
                    break;
                }
            }
        }
        match outcome {
            Ok(()) => Ok(made),
            Err(why) => {
                self.unsubscribe(&made).await;
                Err(why)
            }
        }
    }

    async fn unsubscribe(&self, ids: &[String]) {
        if ids.is_empty() {
            return;
        }
        {
            let mut routes = self.context.realtime.routes.lock();
            for id in ids {
                routes.remove(id);
            }
        }
        let list = am_supabase::ident::array_literal(ids.iter().map(|id| Some(id.as_str())));
        if let Err(error) = self.context.sql(UNSUBSCRIBE, &[Some(list)]).await {
            tracing::debug!(%error, "realtime : subscriptions could not be removed ; the feed sweeps them later");
        }
    }

    async fn leave(&mut self, push: Push) {
        let channel = self.channels.remove(&push.topic);
        self.reply(&push, "ok", "{}");
        if let Some(channel) = channel {
            self.say(channel.join_ref.as_deref(), channel.join_ref.as_deref(), &push.topic, "phx_close", "{}");
            self.part(&push.topic, channel).await;
        }
    }

    /// A channel goes : its member, its presence (the others are told), its subscriptions.
    async fn part(&self, topic: &str, channel: Channel) {
        let hub = &self.context.realtime;
        hub.remove(self.id, topic);
        if let Some(leaves) = hub.untrack(topic, channel.private, self.id) {
            hub.presence_changed(topic, channel.private, &json!({}), &leaves);
        }
        self.unsubscribe(&channel.subscriptions).await;
    }

    async fn access_token(&mut self, push: Push) {
        let Some(token) = push.payload.get("access_token").and_then(Value::as_str).filter(|token| !token.is_empty())
        else {
            return;
        };
        let now = chrono::Utc::now().timestamp();
        match claims_of(&self.context, token, now) {
            Ok(claims) => {
                let Some(channel) = self.channels.get_mut(&push.topic) else { return };
                if channel.claims == claims {
                    return;
                }
                channel.claims = claims.clone();
                channel.may_broadcast = None;
                channel.may_track = None;
                if channel.subscriptions.is_empty() {
                    return;
                }
                let list = am_supabase::ident::array_literal(channel.subscriptions.iter().map(|id| Some(id.as_str())));
                let claims = Value::Object(claims).to_string();
                if let Err(error) = self.context.sql(RECLAIM, &[Some(claims), Some(list)]).await {
                    tracing::debug!(%error, "realtime : the subscriptions could not take the new token");
                }
            }
            Err(reason) => {
                // The channel is told why, and closed.
                let Some(channel) = self.channels.remove(&push.topic) else { return };
                let system = json!({ "message": reason, "status": "error", "extension": "system", "channel": channel.sub_topic });
                self.say(channel.join_ref.as_deref(), None, &push.topic, "system", &system.to_string());
                self.say(channel.join_ref.as_deref(), channel.join_ref.as_deref(), &push.topic, "phx_close", "{}");
                self.part(&push.topic, channel).await;
            }
        }
    }

    /// Whether the policies allow an extension (`broadcast`, `presence`) to be written on a channel : always on a
    /// public one, asked once on a private one.
    async fn may(&mut self, topic: &str, extension: &str) -> bool {
        let Some(channel) = self.channels.get(topic) else { return false };
        if !channel.private {
            return true;
        }
        let known = if extension == "broadcast" { channel.may_broadcast } else { channel.may_track };
        if let Some(known) = known {
            return known;
        }
        let (claims, sub_topic) = (channel.claims.clone(), channel.sub_topic.clone());
        let allowed = authorize(&self.context, &claims, &sub_topic, &self.headers, &[], &[extension])
            .await
            .is_ok_and(|(_, write)| write.first() == Some(&true));
        if let Some(channel) = self.channels.get_mut(topic) {
            if extension == "broadcast" {
                channel.may_broadcast = Some(allowed);
            } else {
                channel.may_track = Some(allowed);
            }
        }
        allowed
    }

    /// A broadcast in a text message : to the other clients of the channel, its fields in order.
    async fn broadcast(&mut self, push: Push) {
        let Some(channel) = self.channels.get(&push.topic) else { return };
        let (private, ack, except) = (channel.private, channel.ack, (!channel.hears_itself).then_some(self.id));
        if self.may(&push.topic, "broadcast").await {
            let payload = frames::sorted(&push.payload).to_string();
            self.context.realtime.to_topic(&push.topic, private, except, |member| {
                Out::Text(frames::text(member.vsn, None, None, &push.topic, "broadcast", &payload))
            });
            self.context.realtime.publish(Remote::Broadcast { topic: push.topic.clone(), private, payload });
        }
        if ack {
            self.reply(&push, "ok", "{}");
        }
    }

    async fn presence(&mut self, push: Push) {
        let what = push.payload.get("event").and_then(Value::as_str).unwrap_or_default().to_owned();
        if !self.may(&push.topic, "presence").await {
            let sub_topic = push.topic.strip_prefix("realtime:").unwrap_or(&push.topic);
            let reason = format!(
                "Unauthorized: You do not have permissions to track presence on this Channel topic: {sub_topic}"
            );
            return self.reply(&push, "error", &json!({ "reason": reason }).to_string());
        }
        let Some(channel) = self.channels.get_mut(&push.topic) else { return };
        let (private, key, join_ref) = (channel.private, channel.presence_key.clone(), channel.join_ref.clone());
        let first = !channel.presence_on;
        if what == "track" {
            channel.presence_on = true;
        }
        let hub = &self.context.realtime;
        match what.as_str() {
            "track" => {
                let state = push.payload.get("payload").and_then(Value::as_object).cloned().unwrap_or_default();
                let (joins, leaves) = hub.track(&push.topic, private, self.id, &key, state);
                self.reply(&push, "ok", "{}");
                // A client which did not ask for presence when it joined is told the whole of it once it tracks.
                if first {
                    hub.presence_on(self.id, &push.topic);
                    let state = hub.presence_state_of_all(&push.topic, private).await;
                    self.say(join_ref.as_deref(), None, &push.topic, "presence_state", &state);
                }
                hub.presence_changed(&push.topic, private, &joins, &leaves);
            }
            "untrack" => {
                let leaves = hub.untrack(&push.topic, private, self.id);
                self.reply(&push, "ok", "{}");
                if let Some(leaves) = leaves {
                    hub.presence_changed(&push.topic, private, &json!({}), &leaves);
                }
            }
            _ => self.reply(&push, "error", r#"{"reason":"unknown presence event"}"#),
        }
    }
}

/// `POST /realtime/v1/api/broadcast` : broadcasts to the clients of topics, as `{"messages":[{topic, event, payload,
/// private}]}`. `202` with no body, as Realtime answers.
pub async fn rest_broadcast(context: &Arc<Context>, asked: &Asked, now: i64) -> Reply {
    if asked.method != "POST" {
        return Reply::json(405, &json!({ "message": "Method not allowed" }));
    }
    let caller = match context.keys.caller(asked.header("apikey"), asked.header("authorization"), now) {
        Ok(caller) => caller,
        Err(error) => return Reply::of_error(&error),
    };
    let Ok(body) = serde_json::from_slice::<Value>(&asked.body) else {
        return Reply::json(400, &json!({ "message": "The body is no JSON" }));
    };
    let Some(messages) = body.get("messages").and_then(Value::as_array) else {
        return Reply::json(422, &json!({ "errors": { "messages": ["can't be blank"] } }));
    };
    let headers = Value::Object(
        asked
            .headers
            .iter()
            .filter(|(name, _)| !["authorization", "apikey", "cookie"].contains(&name.as_str()))
            .map(|(name, value)| (name.clone(), Value::String(value.clone())))
            .collect(),
    )
    .to_string();
    for message in messages {
        let (Some(topic), Some(event)) =
            (message.get("topic").and_then(Value::as_str), message.get("event").and_then(Value::as_str))
        else {
            continue;
        };
        let private = message.get("private").and_then(Value::as_bool).unwrap_or(false);
        if private {
            let allowed = authorize(context, &caller.claims, topic, &headers, &[], &["broadcast"]).await;
            if !allowed.is_ok_and(|(_, write)| write.first() == Some(&true)) {
                continue;
            }
        }
        let payload = message.get("payload").map_or_else(|| json!({}), frames::sorted);
        let fields = json!({ "event": event, "payload": payload, "type": "broadcast" }).to_string();
        let full = format!("realtime:{topic}");
        context.realtime.to_topic(&full, private, None, |member| {
            Out::Text(frames::text(member.vsn, None, None, &full, "broadcast", &fields))
        });
        context.realtime.publish(Remote::Rest { topic: full, private, fields });
    }
    Reply {
        status: 202,
        headers: vec![
            ("cache-control".to_owned(), "max-age=0, private, must-revalidate".to_owned()),
            ("access-control-allow-origin".to_owned(), "*".to_owned()),
        ],
        body: bytes::Bytes::new(),
    }
}

#[cfg(test)]
mod tests;
