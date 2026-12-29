//! Realtime : the channels of Supabase Realtime on `/realtime/v1/websocket` (Phoenix channels, serializers 1.0.0 and
//! 2.0.0 : [`socket`]) and its broadcasts over HTTP ([`over_http`]), answered as Realtime answers them.
//!
//! - Broadcast : from a client (JSON, or the binary frames of 2.0.0, with `self` and `ack`), over HTTP, and from the
//!   database (`realtime.send`, read from `realtime.messages` : [`feed`]). A message of a private topic can be kept for a
//!   while, and what was said before is said again to a client which asks for it as it joins ([`kept`]).
//! - Presence : `track` and `untrack`, `presence_state` on join (or on the first track), `presence_diff` to every
//!   client of the channel, a leave when a client goes.
//! - `postgres_changes` : each binding of a join is a row of `realtime.subscription` with the claims of the client,
//!   and the feed sends each change to the subscriptions Realtime's own SQL says see it ([`feed`]).
//! - Private channels : a join, a broadcast or a track is allowed by the policies of `realtime.messages`, through
//!   Realtime's own `realtime.authorize`. The table is split by day : the engine makes the days ([`days`]).
//!
//! Across the processes of an installation, through its Redis ([`cluster`]) : what a process's clients and feed make
//! is told to the clients of the others, presence is kept in Redis, one process of the cluster reads the database.
//! Each change of a table of the publication is told as the WebSocket event `supabase/realtime/<schema>/<table>` too,
//! so that API Maker's own clients hear it ([`feed`]).
//!
//! The database is read only while something needs its changes : a client joined to a channel, an API Maker client
//! which waits for the WebSocket events of the changes (`supabase/…`), the database webhooks the engine delivers. A
//! client which joins, or registers for such an event, starts the feed before it is answered : nothing written from
//! then on is missed. Each read does only the work its changes are needed for.

pub mod cluster;
mod days;
mod feed;
mod filters;
pub mod frames;
mod join;
mod kept;
pub mod over_http;
mod refusals;
mod socket;

pub use socket::{Socket, until};

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Weak};

use base64::Engine as _;
use serde_json::{Map, Value, json};
use tokio::sync::mpsc;

use super::{Context, SqlError};
use crate::app::App;
use cluster::{Bus, Remote};
use frames::{Vsn, quote};
use kept::Payload;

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
/// the schema, `$3` the table (`*` : any ; a name which is there names that table alone, else its `_` and `%` stand for
/// other letters), `$4` the id of the subscription, `$5` the filters (JSON), `$6` the claims, `$7` the action (`*`,
/// `INSERT`…), `$8` the columns (JSON ; none : all). Realtime's own statement.
const SUBSCRIBE: &str = "WITH candidates AS (
  SELECT pub.schemaname, pub.tablename
  FROM pg_publication_tables pub
  WHERE pub.pubname = $1::text
    AND pub.schemaname LIKE (CASE $2::text WHEN '*' THEN '%' ELSE $2::text END) ESCAPE ''
    AND pub.tablename LIKE (CASE $3::text WHEN '*' THEN '%' ELSE $3::text END) ESCAPE ''
),
sub_tables AS (
  SELECT format('%I.%I', c.schemaname, c.tablename)::regclass AS entity
  FROM candidates c
  WHERE ($2::text = '*' OR c.schemaname = $2::text OR NOT EXISTS (SELECT 1 FROM candidates e WHERE e.schemaname = $2::text))
    AND ($3::text = '*' OR c.tablename = $3::text OR NOT EXISTS (SELECT 1 FROM candidates e WHERE e.tablename = $3::text))
)
INSERT INTO realtime.subscription AS x (subscription_id, entity, filters, claims, action_filter, selected_columns)
SELECT $4::text::uuid, sub_tables.entity,
  ARRAY(SELECT ROW(f ->> 0, (f ->> 1)::realtime.equality_op, f ->> 2, (f ->> 3)::boolean)::realtime.user_defined_filter
        FROM jsonb_array_elements($5::jsonb) f),
  $6::jsonb, $7::text,
  CASE WHEN $8::jsonb IS NOT NULL THEN ARRAY(SELECT jsonb_array_elements_text($8::jsonb)) END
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
    /// Whether API Maker clients connected to this process wait for the WebSocket events of the changes.
    listening: parking_lot::Mutex<Listening>,
    /// The process stops : the feed is not started again ([`Self::leave`]).
    leaving: std::sync::atomic::AtomicBool,
    /// When the last message was kept, in microseconds : the next one is later.
    last_kept: parking_lot::Mutex<i64>,
    /// How many messages wait to be kept.
    keeping: AtomicUsize,
}

/// Why Realtime refuses something : its code, and its words.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Refusal {
    code: &'static str,
    said: String,
}

impl Refusal {
    fn new(code: &'static str, said: impl Into<String>) -> Self {
        Self { code, said: said.into() }
    }

    fn uncoded(said: &str) -> Self {
        Self::new("", said)
    }

    /// As the answer to a join says it : `Unauthorized: You do not have…`.
    fn coded(&self) -> String {
        if self.code.is_empty() { self.said.clone() } else { format!("{}: {}", self.code, self.said) }
    }
}

/// Whether API Maker clients connected to this process wait for the WebSocket events of the changes of the project's
/// account (`supabase/…`) : looked at now and then ([`Hub::refresh_listening`]), and said by each client which
/// registers ([`Hub::listener_came`]).
#[derive(Debug, Default)]
struct Listening {
    /// They do, as last looked at, or one registered since.
    on: bool,
    /// How many registered : a look which began before one registered does not undo it.
    came: u64,
}

/// What the names of the WebSocket events of the changes begin with : the tables' (`supabase/realtime/…`) and the
/// webhooks' (`supabase/webhooks/…`).
const EVENTS: &str = "supabase/";
/// What the names of the WebSocket events of the tables begin with.
const TABLE_EVENTS: &str = "supabase/realtime/";
/// How often each process looks at what it needs the feed for, and starts it when nobody reads.
const LOOK: std::time::Duration = std::time::Duration::from_secs(10);

/// How often the days of `realtime.messages` are looked at.
const TEND: std::time::Duration = std::time::Duration::from_secs(4 * 60 * 60);

/// Held by the tests which read the changes of the test database, one after the other : each makes two slots, and the
/// PostgreSQL of Supabase's image has five (`max_replication_slots`).
#[cfg(test)]
static SLOTS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The key of Redis of what clients of the account's events register under `prefix` (the shapes of their conditions,
/// their registrations), for the events whose names begin with `name` : as [`crate::ws::notify::trigger`] looks them up.
fn events_key(prefix: &str, account: &str, name: &str) -> String {
    let event = crate::ws::keys::Event {
        kind: "CUSTOM_WS_EVENTS".to_owned(),
        api_name: name.to_owned(),
        ..crate::ws::keys::Event::default()
    };
    crate::ws::keys::key(prefix, account, &event, "", "", "", "")
}

/// Whether a client connected to this process waits for an event of the changes of the account : the shape of its
/// condition is kept (every process keeps it while a client waits with it, and for hours after), and the process
/// listens for its registration.
fn listened_here(app: &App, account: &str) -> bool {
    !app.ws_shapes.with_prefix(&events_key(crate::ws::keys::CONDITIONS, account, EVENTS)).is_empty()
        && app.ws_hub.listens_under(&events_key(crate::ws::keys::CLIENTS, account, EVENTS))
}

/// What the changes of a read are needed for, besides the channels : looked at once a read, not for each change.
#[derive(Debug, Default)]
pub(super) struct Wants {
    /// The id of the project's account, once it is known.
    account: Option<String>,
    /// The keys of the shapes of the conditions of the API Maker clients which wait for the WebSocket events of the
    /// changes, in any process : none when no client waits.
    shapes: Vec<String>,
    /// The engine delivers the database webhooks : the changes of their tables are read raw.
    pub webhooks: bool,
    /// A client waits for the event of a table : the changes of the tables of the publication are read raw.
    pub tables: bool,
}

impl Wants {
    /// Whether a client may wait for the event `name` : the shape of a condition is kept for it.
    fn waits_for(&self, name: &str) -> bool {
        let Some(account) = &self.account else { return false };
        if self.shapes.is_empty() {
            return false;
        }
        let prefix = events_key(crate::ws::keys::CONDITIONS, account, name);
        self.shapes.iter().any(|key| key.starts_with(&prefix))
    }
}

/// API Maker clients registered for WebSocket events (`REGISTER`) : a client of the events of the changes of the
/// project's account (`supabase/…`) starts the feed, before it is told that it is registered, so that what is written
/// from then on reaches it.
pub async fn registered(app: &App, account: &str, events: &[bson::Document]) {
    let waits = events.iter().any(|event| {
        event.get_str("eventType").ok() == Some("CUSTOM_WS_EVENTS")
            && event.get_str("apiName").is_ok_and(|name| name.starts_with(EVENTS))
    });
    if !waits {
        return;
    }
    let Some(context) = app.supabase.get() else { return };
    if context.account().is_none_or(|id| id.to_hex() != account) {
        return;
    }
    context.realtime.listener_came(&context).await;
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
    /// It hears broadcasts : always on a public channel, as the policies say on a private one.
    hears: bool,
    /// It is told of presence : `presence.enabled`, or since it tracked, and the policies let it see that.
    presence: bool,
    /// The ids of the messages it was told as it joined, for they were said before : not told once more.
    replayed: Arc<[String]>,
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
    /// Its changes are events of their own (`INSERT`…), as supabase-js 1 hears them.
    is_an_event: bool,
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

/// A broadcast as a client of a serializer gets it : the binary frame of 2.0.0 (its fields as they came), else JSON with the
/// payload as it came. `None` : a client of 1.0.0 can not be told bytes, nor what is no JSON.
fn binary_broadcast(vsn: Vsn, topic: &str, event: &str, meta: &[u8], json: bool, payload: &[u8]) -> Option<Out> {
    if vsn == Vsn::V2
        && let Some(frame) = frames::user_broadcast(topic, event, meta, json, payload)
    {
        return Some(Out::Binary(frame));
    }
    let payload = std::str::from_utf8(payload).ok().filter(|_| json)?;
    serde_json::from_str::<serde::de::IgnoredAny>(payload).ok()?;
    let meta = std::str::from_utf8(meta).ok().filter(|meta| !meta.is_empty());
    let meta = meta.map(|meta| format!("\"meta\":{meta},")).unwrap_or_default();
    let said = format!("{{\"event\":{},{meta}\"payload\":{payload},\"type\":\"broadcast\"}}", quote(event));
    Some(Out::Text(frames::text(vsn, None, None, topic, "broadcast", &said)))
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
    /// this one renews its presence and says what it needs the feed for, while it runs. It looks every few seconds
    /// whether API Maker clients connected to it wait for the events of the changes, and starts the feed when it needs
    /// it and nobody reads (the process which read went, or the feed could not start).
    pub fn attach(&self, app: &Arc<App>, context: &Arc<Context>) {
        *self.app.write() = Some(Arc::downgrade(app));
        let bus = Bus::start(app, context);
        if let Some(bus) = &bus {
            *self.bus.write() = Some(Arc::clone(bus));
        }
        let context = Arc::clone(context);
        tokio::spawn(async move {
            // The first look once the project started : what needs the feed at its start starts it ([`Self::wake`]).
            let mut every = tokio::time::interval_at(tokio::time::Instant::now() + LOOK, LOOK);
            let mut turn: u32 = 0;
            // The days of the messages : looked at as the project starts, then every few hours, sooner when it failed.
            let mut tended: Option<tokio::time::Instant> = None;
            loop {
                if tended.is_none_or(|next| next <= tokio::time::Instant::now()) && !context.realtime.is_leaving() {
                    let done = days::tend(&context).await;
                    if let Err(why) = &done {
                        tracing::warn!(%why, "realtime : the days of realtime.messages could not be made");
                    }
                    tended = Some(tokio::time::Instant::now() + if done.is_ok() { TEND } else { TEND / 24 });
                }
                every.tick().await;
                let hub = &context.realtime;
                if hub.is_leaving() {
                    return;
                }
                turn = turn.wrapping_add(1);
                hub.refresh_listening(&context);
                if let Some(bus) = &bus {
                    hub.note_demand(bus).await;
                }
                if hub.needed_here(&context) && !hub.feed.runs_here().await {
                    let _ = hub.feed.ensure(&context).await;
                }
                let Some(bus) = &bus else { continue };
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
                Some(Out::Text(frames::text(member.vsn, None, None, &topic, "broadcast", &payload)))
            }),
            Remote::Binary { topic, private, event, json, payload, .. } => {
                let payload = base64::engine::general_purpose::STANDARD.decode(payload).unwrap_or_default();
                self.to_topic(&topic, private, None, |member| {
                    binary_broadcast(member.vsn, &topic, &event, b"", json, &payload)
                });
            }
            Remote::Rest { topic, private, fields } => self.to_topic(&topic, private, None, |member| {
                Some(Out::Text(frames::text(member.vsn, None, None, &topic, "broadcast", &fields)))
            }),
            Remote::Database { id, topic, event, private, payload, bytes } => {
                let payload = if bytes {
                    Payload::Bytes(base64::engine::general_purpose::STANDARD.decode(payload).unwrap_or_default())
                } else {
                    Payload::Json(payload)
                };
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

    /// Whether API Maker clients connected to this process wait for the WebSocket events of the changes, as last looked
    /// at.
    #[must_use]
    pub fn listening(&self) -> bool {
        self.listening.lock().on
    }

    /// Whether this process needs the feed : a client of the channels is joined here, an API Maker client connected
    /// here waits for the WebSocket events of the changes, or the engine delivers the database webhooks.
    fn needed_here(&self, context: &Context) -> bool {
        !self.is_empty() || self.listening() || super::webhooks::delivered_by_engine(context)
    }

    /// Looks again whether API Maker clients connected to this process wait for the WebSocket events of the changes of
    /// the project's account. A client which registered meanwhile counts ([`Self::listener_came`]).
    fn refresh_listening(&self, context: &Context) {
        let came = self.listening.lock().came;
        let found = match (self.app(), context.account()) {
            (Some(app), Some(account)) => listened_here(&app, &account.to_hex()),
            _ => false,
        };
        let mut listening = self.listening.lock();
        listening.on = found || listening.came != came;
    }

    /// An API Maker client connected to this process registered for the WebSocket events of the changes : the feed runs
    /// before it is told that it is registered, here or in the process which holds it (told first that this one needs
    /// it).
    pub async fn listener_came(&self, context: &Arc<Context>) {
        {
            let mut listening = self.listening.lock();
            listening.on = true;
            listening.came = listening.came.wrapping_add(1);
        }
        if let Err(why) = self.feed.ensure(context).await {
            tracing::warn!(%why, "realtime : the changes of the database can not be read for the WebSocket events of the tables");
        }
    }

    /// Starts the feed when this process needs it : once the project's account is known, for the webhooks the engine
    /// delivers and the API Maker clients which wait for the events of the changes.
    pub async fn wake(&self, context: &Arc<Context>) {
        self.refresh_listening(context);
        if self.needed_here(context)
            && let Err(why) = self.feed.ensure(context).await
        {
            tracing::warn!(%why, "realtime : the changes of the database can not be read for the webhooks and the WebSocket events of the tables");
        }
    }

    /// Tells the other processes what this one needs the feed for : the one which holds it keeps it meanwhile.
    async fn note_demand(&self, bus: &Bus) {
        bus.note_demand(!self.is_empty(), self.listening()).await;
    }

    /// What the changes of a read are needed for, besides the channels. The shapes of the conditions of the clients
    /// of the events of the changes come to every process at once, but outlive their clients by hours : they count
    /// while a client which waits is connected to this process or to another.
    async fn wants(&self, context: &Context) -> Wants {
        let webhooks = super::webhooks::delivered_by_engine(context);
        let (Some(app), Some(account)) = (self.app(), context.account()) else {
            return Wants { webhooks, ..Wants::default() };
        };
        let account = account.to_hex();
        let mut shapes: Vec<String> = app
            .ws_shapes
            .with_prefix(&events_key(crate::ws::keys::CONDITIONS, &account, EVENTS))
            .into_iter()
            .map(|(key, _)| key)
            .collect();
        if !shapes.is_empty() && !self.listening() {
            let elsewhere = match self.bus() {
                Some(bus) => bus.others_demand().await.listeners,
                None => false,
            };
            if !elsewhere {
                shapes.clear();
            }
        }
        let tables_key = events_key(crate::ws::keys::CONDITIONS, &account, TABLE_EVENTS);
        let tables = shapes.iter().any(|key| key.starts_with(&tables_key));
        Wants { account: Some(account), shapes, webhooks, tables }
    }

    /// Whether the process stops ([`Self::leave`]).
    #[must_use]
    pub fn is_leaving(&self) -> bool {
        self.leaving.load(Ordering::SeqCst)
    }

    /// The process stops : its feed of the database ends, and the lock of the feed is let go, so that another process
    /// of the installation (or the next engine of the project, started at once) reads the changes now, not once the
    /// lock runs out ; this process no longer counts as one which needs the feed. Nothing starts the feed here
    /// afterwards.
    pub async fn leave(&self) {
        self.leaving.store(true, Ordering::SeqCst);
        self.feed.halt().await;
        if let Some(bus) = self.bus() {
            bus.release_feed().await;
            bus.note_demand(false, false).await;
        }
    }

    /// A raw change of a table : delivered to the database webhooks of its table, and told as the WebSocket event
    /// `supabase/realtime/<schema>/<table>` of the project's account, with the payload supabase-js gives a callback of
    /// `postgres_changes`, to API Maker's own clients. Only what `wants` needs : an event no client waits for is not
    /// told.
    async fn tell_event(&self, context: &Arc<Context>, raw: &feed::Raw, wants: &Wants) -> usize {
        // The webhooks of its table : delivered once in the cluster, by the process which holds the feed.
        if wants.webhooks {
            super::webhooks::deliver(
                context,
                &raw.kind,
                &raw.schema,
                &raw.table,
                raw.record.as_deref(),
                raw.old_record.as_deref(),
            );
        }
        if wants.shapes.is_empty() {
            return 0;
        }
        let (Some(app), Some(user)) = (self.app(), wants.account.as_deref()) else { return 0 };
        let mut told = 0;
        let webhooks = if wants.webhooks { context.webhooks.list() } else { Arc::default() };
        for webhook in webhooks.iter().filter(|webhook| {
            webhook.table == format!("{}.{}", raw.schema, raw.table) && webhook.events.contains(&raw.kind)
        }) {
            let name = super::webhooks::event_name(&webhook.name);
            if !wants.waits_for(&name) {
                continue;
            }
            let event = crate::ws::keys::Event {
                kind: "CUSTOM_WS_EVENTS".to_owned(),
                api_name: name,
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
            told += crate::ws::tell_now(&app, user, &event, &bson::doc! { "data": data }).await;
        }
        let name = event_name(&raw.schema, &raw.table);
        if !wants.waits_for(&name) {
            return told;
        }
        let event = crate::ws::keys::Event {
            kind: "CUSTOM_WS_EVENTS".to_owned(),
            api_name: name,
            ..crate::ws::keys::Event::default()
        };
        let data = am_value::json5::from_json(raw.payload());
        told + crate::ws::tell_now(&app, user, &event, &bson::doc! { "data": data }).await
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

    /// Changes what is known of a client joined to a topic.
    fn change(&self, socket: u64, topic: &str, change: impl FnOnce(&mut Member)) {
        let mut members = self.members.lock();
        if let Some(member) = members.get_mut(topic).and_then(|list| list.iter_mut().find(|one| one.socket == socket)) {
            change(member);
        }
    }

    /// Sends a broadcast to the clients of a topic which are on its private or its public channel, but one, and may hear it.
    fn to_topic(&self, topic: &str, private: bool, except: Option<u64>, make: impl Fn(&Member) -> Option<Out>) {
        if let Some(list) = self.members.lock().get(topic) {
            for member in list {
                if member.private == private
                    && member.hears
                    && Some(member.socket) != except
                    && let Some(out) = make(member)
                {
                    send(member, out);
                }
            }
        }
    }

    /// A broadcast of one message, to the clients of its topic in every process : of a client in a binary message, or over HTTP.
    fn say(&self, topic: &str, private: bool, except: Option<u64>, event: &str, json: bool, payload: &[u8]) {
        self.to_topic(topic, private, except, |member| socket::said(member.vsn, topic, event, json, payload));
        self.publish(Remote::Binary {
            topic: topic.to_owned(),
            private,
            event: event.to_owned(),
            meta: String::new(),
            json,
            payload: base64::engine::general_purpose::STANDARD.encode(payload),
        });
    }

    /// A change of the database, to the channels of the subscriptions which see it.
    fn deliver_change(&self, ids: &[String], data: &str) {
        let mut channels: Vec<(u64, String, bool, Vec<u32>)> = Vec::new();
        {
            let routes = self.routes.lock();
            for route in ids.iter().filter_map(|id| routes.get(id)) {
                match channels.iter_mut().find(|(socket, topic, ..)| *socket == route.socket && *topic == route.topic) {
                    Some((.., bindings)) if !bindings.contains(&route.binding) => bindings.push(route.binding),
                    Some(_) => {}
                    None => channels.push((route.socket, route.topic.clone(), route.is_an_event, vec![route.binding])),
                }
            }
        }
        if channels.is_empty() {
            return;
        }
        let members = self.members.lock();
        for (socket, topic, is_an_event, bindings) in channels {
            let Some(member) = members.get(&topic).and_then(|list| list.iter().find(|member| member.socket == socket))
            else {
                continue;
            };
            if is_an_event {
                let kind = serde_json::from_str::<Value>(data).ok();
                let kind = kind.as_ref().and_then(|data| data.get("type")).and_then(Value::as_str).unwrap_or("*");
                send(member, Out::Text(frames::text(member.vsn, None, None, &topic, kind, data)));
                continue;
            }
            let ids: Vec<String> = bindings.iter().map(u32::to_string).collect();
            let payload = format!("{{\"data\":{data},\"ids\":[{}]}}", ids.join(","));
            send(member, Out::Text(frames::text(member.vsn, None, None, &topic, "postgres_changes", &payload)));
        }
    }

    /// A broadcast written in `realtime.messages`, to the clients of its topic : in a binary frame with its id as
    /// meta, the payload as PostgreSQL wrote it. One a client was told as it joined is not told again.
    fn deliver_database_broadcast(&self, message: &feed::Message) {
        let topic = format!("realtime:{}", message.topic);
        let meta = format!("{{\"id\":{}}}", quote(&message.id));
        let (json, payload) = match &message.payload {
            Payload::Json(json) => (true, json.as_bytes()),
            Payload::Bytes(bytes) => (false, bytes.as_slice()),
        };
        self.to_topic(&topic, message.private, None, |member| {
            if member.replayed.contains(&message.id) {
                return None;
            }
            binary_broadcast(member.vsn, &topic, &message.event, meta.as_bytes(), json, payload)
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

/// What the policies of `realtime.messages` allow : for each extension asked, whether it may be read, then written. (Each is a
/// row which is written and rolled back : without a table of today, it is made, and asked once more.)
///
/// # Errors
///
/// What the database answered instead.
async fn authorize(
    context: &Context,
    claims: &Map<String, Value>,
    sub_topic: &str,
    headers: &str,
    read: &[&str],
    write: &[&str],
) -> Result<(Vec<bool>, Vec<bool>), SqlError> {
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
    let rows = match context.sql(AUTHORIZE, &values).await {
        Err(error) if error.code() == Some("23514") && days::tend(context).await.is_ok() => {
            context.sql(AUTHORIZE, &values).await?
        }
        asked => asked?,
    };
    let flags = |place: usize| -> Vec<bool> {
        rows.rows
            .first()
            .and_then(|row| row.get(place).cloned().flatten())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    };
    Ok((flags(0), flags(1)))
}

#[cfg(test)]
mod tests;
