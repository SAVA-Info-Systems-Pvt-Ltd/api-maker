//! What the database tells the channels : the changes of the tables of the publication (`postgres_changes`), and
//! the broadcasts written in `realtime.messages` (`realtime.send`, `realtime.broadcast_changes`).
//!
//! Both are read from logical replication, as Supabase Realtime reads them : two temporary slots of `wal2json` on
//! a connection of their own, read every 100 ms while something needs the changes (at once again while they come
//! faster than a read takes them). The changes go through Realtime's own SQL (`realtime.apply_rls`), which checks
//! each subscriber's row against the policies of the table with the subscriber's claims, and gives the subscriptions
//! which see it : only the changes of the tables somebody subscribed to. A temporary slot goes with its connection :
//! nothing is kept in the database when the feed stops, or when the process goes.
//!
//! One process of the cluster reads the slots : the one which holds the lock of the project ([`super::cluster`]). It
//! tells the clients of the other processes through the bus. A change of a table is read raw too (its record cast by
//! Realtime's own `realtime.cast`) when something needs it whoever subscribed : the database webhooks of its table,
//! API Maker clients which wait for the WebSocket event `supabase/realtime/<schema>/<table>` of the project's account.
//!
//! The feed runs while something needs it ([`super::Hub`]) : a client of the channels is joined, in any process, an
//! API Maker client waits for a WebSocket event of the changes, or the engine delivers the database webhooks. Then it
//! stops, a minute after the last one went.

use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::Value;
use tokio::sync::watch;

use crate::engine::postgres::{Dedicated, Failed, Rows};

use super::super::Context;
use super::kept::Payload;

/// How often the slots are read.
const POLL: Duration = Duration::from_millis(100);
/// How long the feed runs once nothing needs it.
#[cfg(not(test))]
const IDLE: Duration = Duration::from_secs(60);
/// A few seconds in the tests : they see it stop.
#[cfg(test)]
const IDLE: Duration = Duration::from_secs(2);
/// How long a feed which failed to start is not tried again.
const RETRY_AFTER: Duration = Duration::from_secs(30);
/// How long making the slots may take : a slot waits for the transactions which run when it is made.
const START_PATIENCE: Duration = Duration::from_secs(15);
/// How often the subscriptions of this process are marked as alive, and the ones no process keeps are removed.
const SWEEP: Duration = Duration::from_secs(60);
/// The most changes read at a time (Realtime's `poll_max_changes` is 100, its `max_record_bytes` 1 MiB) : a slot which
/// gave as many is read again at once.
const MOST_CHANGES: usize = 1000;
const MOST_RECORD_BYTES: &str = "1048576";

/// Why the feed does not start : the process stops.
const STOPS: &str = "The server stops.";

/// The publication of the tables whose changes are sent : Supabase's.
pub(super) const PUBLICATION: &str = "supabase_realtime";

/// Realtime's `realtime.list_changes`, without the `SET log_min_messages` of the function, which only a superuser may
/// run : `$1` the publication, `$2` the slot, `$3` the most changes, `$4` the most bytes of a record, `$5` the tables of
/// the webhooks (read raw, in the publication or not), `$6` whether the changes of the tables of the publication are
/// read raw too. One row first with how many changes were read ; then one a change someone sees : what `wal` holds,
/// the subscriptions which see it, its errors ; then one a change read raw. Only the changes of a table with
/// subscriptions go through `apply_rls` : the others, nobody sees. The slot is read also when the publication has no
/// table or is missing (aggregates without `GROUP BY` give one row) : else it would keep the WAL.
const LIST_CHANGES: &str = "WITH published AS (
  SELECT coalesce(nullif(concat_ws(',',
      CASE WHEN bool_or(pubinsert) THEN 'insert' ELSE NULL END,
      CASE WHEN bool_or(pubupdate) THEN 'update' ELSE NULL END,
      CASE WHEN bool_or(pubdelete) THEN 'delete' ELSE NULL END), ''), 'insert,update,delete') AS w2j_actions,
    coalesce(string_agg(realtime.quote_wal2json(format('%I.%I', ppt.schemaname, ppt.tablename)::regclass), ',')
      FILTER (WHERE ppt.tablename IS NOT NULL), '') AS w2j_add_tables
  FROM pg_publication pp
  LEFT JOIN pg_publication_tables ppt ON pp.pubname = ppt.pubname
  WHERE pp.pubname = $1::text
),
extra AS (
  SELECT coalesce(string_agg(realtime.quote_wal2json(to_regclass(t)), ',') FILTER (WHERE to_regclass(t) IS NOT NULL), '') AS tables,
    coalesce(array_agg(to_regclass(t)) FILTER (WHERE to_regclass(t) IS NOT NULL), '{}') AS classes
  FROM unnest($5::text[]) t
),
pub AS (
  SELECT CASE WHEN extra.tables = '' THEN published.w2j_actions ELSE 'insert,update,delete' END AS w2j_actions,
    concat_ws(',', nullif(published.w2j_add_tables, ''), nullif(extra.tables, '')) AS w2j_add_tables
  FROM published, extra
),
w2j AS MATERIALIZED (
  SELECT x.*, pub.w2j_add_tables
  FROM pub, pg_logical_slot_get_changes($2::text, NULL, $3::int,
    'include-pk', 'true', 'include-transaction', 'false', 'include-timestamp', 'true', 'include-type-oids', 'true',
    'format-version', '2', 'actions', pub.w2j_actions,
    'add-tables', CASE pub.w2j_add_tables WHEN '' THEN 'am_realtime_none.am_realtime_none' ELSE pub.w2j_add_tables END) x
),
changed AS MATERIALIZED (
  SELECT parsed.wal, to_regclass(format('%I.%I', parsed.wal ->> 'schema', parsed.wal ->> 'table')) AS entity
  FROM (SELECT w2j.data::jsonb AS wal FROM w2j WHERE w2j.w2j_add_tables <> '') parsed
),
subscribed AS MATERIALIZED (
  SELECT changed.wal FROM changed
  WHERE EXISTS (SELECT 1 FROM realtime.subscription s WHERE s.entity = changed.entity)
),
rls_filtered AS (
  SELECT xyz.wal, xyz.subscription_ids, xyz.errors
  FROM subscribed, realtime.apply_rls(wal := subscribed.wal, max_record_bytes := $4::int) xyz(wal, is_rls_enabled, subscription_ids, errors)
  WHERE xyz.subscription_ids[1] IS NOT NULL
),
raw AS (
  SELECT changed.wal FROM changed, extra WHERE $6::boolean OR changed.entity = ANY(extra.classes)
)
SELECT 'read', NULL, NULL, NULL, count(*)::text, NULL, NULL, NULL, NULL, NULL
FROM w2j
UNION ALL
SELECT 'rls', wal ->> 'type', wal ->> 'table', wal ->> 'schema', (wal -> 'record')::text, (wal -> 'columns')::text,
  (wal -> 'old_record')::text, wal ->> 'commit_timestamp', array_to_json(subscription_ids)::text, array_to_json(errors)::text
FROM rls_filtered
UNION ALL
SELECT 'raw',
  CASE wal ->> 'action' WHEN 'I' THEN 'INSERT' WHEN 'U' THEN 'UPDATE' WHEN 'D' THEN 'DELETE' ELSE 'ERROR' END,
  wal ->> 'table', wal ->> 'schema',
  (SELECT jsonb_object_agg(x ->> 'name', realtime.cast((x -> 'value') #>> '{}',
      coalesce((x ->> 'typeoid')::regtype, (x ->> 'type')::regtype))) FROM jsonb_array_elements(wal -> 'columns') x)::text,
  NULL,
  (SELECT jsonb_object_agg(x ->> 'name', realtime.cast((x -> 'value') #>> '{}',
      coalesce((x ->> 'typeoid')::regtype, (x ->> 'type')::regtype))) FROM jsonb_array_elements(wal -> 'identity') x)::text,
  to_char(((wal ->> 'timestamp')::timestamptz AT TIME ZONE 'utc'), 'YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"'),
  NULL, NULL
FROM raw";

/// The rows written in `realtime.messages` (a table split by day : `messages_2026_12_14`…) : `$1` the slot, `$2` the
/// most changes.
const MESSAGES: &str = "SELECT data FROM pg_logical_slot_get_changes($1::text, NULL, $2::int, 'format-version', '2',
  'include-timestamp', 'true', 'include-transaction', 'false', 'actions', 'insert', 'add-tables', 'realtime.*')";

/// Makes a temporary slot of `wal2json` : `$1` its name.
const MAKE_SLOT: &str = "SELECT 1 FROM pg_create_logical_replication_slot($1::text, 'wal2json', true)";

/// Marks the subscriptions this process keeps as alive : `$1` their ids.
const TOUCH: &str = "UPDATE realtime.subscription SET created_at = now() WHERE subscription_id = ANY($1::uuid[])";
/// Removes the subscriptions made by an engine which no process marked for a while (a process which went).
const SWEEP_GONE: &str = "DELETE FROM realtime.subscription WHERE subscription_id::text LIKE 'a3a1e000-%' AND created_at < now() - interval '10 minutes'";

/// The state of the feed.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Status {
    Starting,
    Ready,
    Failed(String),
    Stopped,
}

/// The feed of a project : started by what needs it first (a join, an API Maker client which registers for the events
/// of the changes, the webhooks), stopped a minute after nothing needs it.
#[derive(Default)]
pub(super) struct Feed {
    state: tokio::sync::Mutex<Option<Running>>,
}

struct Running {
    status: watch::Receiver<Status>,
    task: tokio::task::JoinHandle<()>,
    began: Instant,
}

impl Feed {
    /// Starts the feed when it does not run, and waits until it reads the database.
    ///
    /// # Errors
    ///
    /// Why it can not run : the database has no logical replication (`wal_level`), no `wal2json`, no `realtime` schema.
    pub(super) async fn ensure(&self, context: &Arc<Context>) -> Result<(), String> {
        // The process stops ([`super::Hub::leave`]) : the feed is not started again, and its lock stays let go.
        if context.realtime.is_leaving() {
            return Err(STOPS.to_owned());
        }
        // Another process of the cluster holds the feed : it tells the clients of this one, and keeps the feed while
        // this one needs it (said before the lock is asked for).
        if let Some(bus) = context.realtime.bus()
            && !self.runs_here().await
        {
            context.realtime.note_demand(&bus).await;
            if !bus.hold_feed().await {
                return Ok(());
            }
        }
        let mut status = {
            let mut state = self.state.lock().await;
            // Read again under the lock [`Self::halt`] takes : a feed started before is ended there, and the lock this
            // call may have taken after `leave` let it go is let go again.
            if context.realtime.is_leaving() {
                drop(state);
                if let Some(bus) = context.realtime.bus() {
                    bus.release_feed().await;
                }
                return Err(STOPS.to_owned());
            }
            let usable = state.as_ref().is_some_and(|running| {
                let status = running.status.borrow().clone();
                match status {
                    Status::Starting | Status::Ready => !running.task.is_finished(),
                    // A feed which could not start is not tried again at once : every join would wait for it.
                    Status::Failed(_) => running.began.elapsed() < RETRY_AFTER,
                    Status::Stopped => false,
                }
            });
            if !usable {
                let (told, status) = watch::channel(Status::Starting);
                let task = tokio::spawn(run(Arc::clone(context), told));
                *state = Some(Running { status, task, began: Instant::now() });
            }
            state.as_ref().map(|running| running.status.clone())
        };
        let Some(status) = status.as_mut() else { return Err("The feed of the database did not start.".to_owned()) };
        let waited = tokio::time::timeout(START_PATIENCE, status.wait_for(|status| *status != Status::Starting)).await;
        match waited {
            Ok(Ok(status)) => match &*status {
                Status::Ready => Ok(()),
                Status::Failed(why) => Err(why.clone()),
                Status::Starting | Status::Stopped => Err("The feed of the database stopped.".to_owned()),
            },
            Ok(Err(_)) => Err("The feed of the database stopped.".to_owned()),
            Err(_) => {
                Err("The feed of the database did not start in time : a long transaction may be running.".to_owned())
            }
        }
    }

    /// Ends the feed of this process, as the server stops ([`super::Hub::leave`]) : its task ends, its connection goes
    /// and its temporary slots with it.
    pub(super) async fn halt(&self) {
        let running = self.state.lock().await.take();
        if let Some(running) = running {
            running.task.abort();
            // Ended before the lock of the cluster is let go : it renews the lock no more.
            let _ = running.task.await;
        }
    }

    /// Whether the feed runs in this process.
    pub(super) async fn runs_here(&self) -> bool {
        self.state.lock().await.as_ref().is_some_and(|running| {
            matches!(*running.status.borrow(), Status::Starting | Status::Ready) && !running.task.is_finished()
        })
    }

    /// Whether the feed stops : nothing needs it, here or in another process (no client of the channels is joined, no
    /// API Maker client waits for the WebSocket events of the changes, the engine delivers no webhook). Decided under
    /// the lock [`Self::ensure`] takes, so that a client which joins or registers meanwhile starts it again rather than
    /// finding it ready as it goes.
    async fn stops(&self, context: &Context, told: &watch::Sender<Status>) -> bool {
        // A fresh look at the API Maker clients of this process.
        context.realtime.refresh_listening(context);
        let others = match context.realtime.bus() {
            Some(bus) => bus.others_have_clients().await,
            None => false,
        };
        let _state = self.state.lock().await;
        if !context.realtime.needed_here(context) && !others {
            told.send_replace(Status::Stopped);
            if let Some(bus) = context.realtime.bus() {
                bus.release_feed().await;
            }
            return true;
        }
        false
    }
}

/// The connection of the feed and its two slots.
struct Session {
    connection: Dedicated,
    changes: String,
    messages: String,
}

impl Session {
    async fn open(context: &Context) -> Result<Self, String> {
        let pool = context.pool().map_err(|error| error.message)?;
        let mut connection = Dedicated::connect(&pool).await.map_err(|thrown| format!("{thrown:?}"))?;
        let tag = uuid::Uuid::new_v4().simple().to_string();
        let changes = format!("am_realtime_{}_changes", &tag[..12]);
        let messages = format!("am_realtime_{}_messages", &tag[..12]);
        for slot in [&changes, &messages] {
            let made =
                tokio::time::timeout(START_PATIENCE, connection.run(&[(MAKE_SLOT, &[Some(slot.clone())])], false))
                    .await;
            match made {
                Ok(Ok(_)) => {}
                Ok(Err(failed)) => return Err(said(&failed)),
                Err(_) => {
                    return Err("The slots of the feed could not be made in time : a long transaction may be running."
                        .to_owned());
                }
            }
        }
        Ok(Self { connection, changes, messages })
    }

    /// Reads both slots in one round trip : the broadcasts first, for `apply_rls` changes the role of the transaction.
    /// What the changes are needed for besides the channels is looked at once, before. Whether a slot gave as many
    /// changes as are read at a time : more wait.
    async fn poll(&mut self, context: &Arc<Context>) -> Result<bool, String> {
        let wants = context.realtime.wants(context).await;
        let most = MOST_CHANGES.to_string();
        let messages_values = [Some(self.messages.clone()), Some(most.clone())];
        let webhook_tables = if wants.webhooks { context.webhooks.tables() } else { Vec::new() };
        let extra = am_supabase::ident::array_literal(webhook_tables.iter().map(|table| Some(table.as_str())));
        let changes_values = [
            Some(PUBLICATION.to_owned()),
            Some(self.changes.clone()),
            Some(most),
            Some(MOST_RECORD_BYTES.to_owned()),
            Some(extra),
            Some(wants.tables.to_string()),
        ];
        let found = self
            .connection
            .run(&[(MESSAGES, &messages_values), (LIST_CHANGES, &changes_values)], true)
            .await
            .map_err(|failed| said(&failed))?;
        let mut found = found.into_iter();
        let mut full = false;
        if let Some(messages) = found.next() {
            full |= messages.rows.len() >= MOST_CHANGES;
            deliver_messages(context, &messages);
        }
        if let Some(changes) = found.next() {
            full |= deliver_changes(context, &changes, &wants).await >= MOST_CHANGES;
        }
        Ok(full)
    }
}

/// The feed itself : reads the slots until nothing needs them for a while.
async fn run(context: Arc<Context>, told: watch::Sender<Status>) {
    let mut session = match Session::open(&context).await {
        Ok(session) => session,
        Err(why) => {
            tracing::warn!(%why, "realtime : the changes of the database can not be read ; channels still carry broadcasts and presence");
            told.send_replace(Status::Failed(why));
            return;
        }
    };
    told.send_replace(Status::Ready);
    tracing::debug!(changes = %session.changes, messages = %session.messages, "realtime : the feed of the database runs");
    let mut idle_since: Option<Instant> = None;
    let mut swept = Instant::now();
    let mut renewed = Instant::now();
    // A read gave as many changes as are read at a time : the next one is made at once.
    let mut more = false;
    loop {
        if more {
            tokio::task::yield_now().await;
        } else {
            tokio::time::sleep(POLL).await;
        }
        if context.realtime.needed_here(&context) {
            idle_since = None;
        } else {
            let since = *idle_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= IDLE {
                if context.realtime.feed.stops(&context, &told).await {
                    tracing::debug!("realtime : nothing needs the changes of the database, the feed stops");
                    return;
                }
                // Another process needs it : looked at again in a while, not at every read.
                idle_since = Some(Instant::now());
            }
        }
        // The lock of the cluster is renewed while the feed runs : a process which lost it stops, another reads.
        if let Some(bus) = context.realtime.bus()
            && renewed.elapsed() >= super::cluster::FEED_LOCK / 3
        {
            renewed = Instant::now();
            if !bus.hold_feed().await {
                tracing::warn!("realtime : another process reads the changes of the database now ; this one stops");
                told.send_replace(Status::Stopped);
                return;
            }
        }
        match session.poll(&context).await {
            Ok(full) => more = full,
            Err(why) => {
                more = false;
                // A failed statement drops the temporary slots with it : the feed starts again, with new ones. What
                // was written meanwhile is not sent, as with Supabase when its slot is made again.
                tracing::warn!(%why, "realtime : reading the changes of the database failed ; the feed starts again");
                tokio::time::sleep(Duration::from_secs(1)).await;
                match Session::open(&context).await {
                    Ok(again) => session = again,
                    Err(why) => {
                        tracing::warn!(%why, "realtime : the feed of the database stopped");
                        told.send_replace(Status::Failed(why));
                        return;
                    }
                }
            }
        }
        if swept.elapsed() >= SWEEP {
            swept = Instant::now();
            sweep(&context).await;
        }
    }
}

/// Marks the subscriptions of this process as alive, and removes the ones of processes which went.
async fn sweep(context: &Context) {
    let alive = context.realtime.subscription_ids();
    if !alive.is_empty() {
        let ids = am_supabase::ident::array_literal(alive.iter().map(|id| Some(id.as_str())));
        if let Err(error) = context.sql(TOUCH, &[Some(ids)]).await {
            tracing::debug!(%error, "realtime : the subscriptions could not be marked as alive");
        }
    }
    if let Err(error) = context.sql(SWEEP_GONE, &[]).await {
        tracing::debug!(%error, "realtime : the subscriptions of processes which went could not be removed");
    }
}

/// What a failed statement says.
fn said(failed: &Failed) -> String {
    match failed {
        Failed::Statement(_, error) => format!("{} ({})", error.message, error.code),
        Failed::Other(thrown) => format!("{thrown:?}"),
    }
}

/// The changes read : each to the channels whose subscriptions see it, in Realtime's payload, in this process and the
/// others ; each raw change of a table to its webhooks and its WebSocket event, as `wants` needs them. How many changes
/// the slot gave.
async fn deliver_changes(context: &Arc<Context>, rows: &Rows, wants: &super::Wants) -> usize {
    let mut read = 0;
    for row in &rows.rows {
        let field = |place: usize| row.get(place).cloned().flatten();
        if field(0).as_deref() == Some("read") {
            read = field(4).and_then(|count| count.parse().ok()).unwrap_or(0);
            continue;
        }
        let (Some(origin), Some(kind), Some(table), Some(schema)) = (field(0), field(1), field(2), field(3)) else {
            continue;
        };
        if origin == "raw" {
            let raw = Raw { kind, schema, table, record: field(4), old_record: field(6), commit_timestamp: field(7) };
            context.realtime.tell_event(context, &raw, wants).await;
            continue;
        }
        let Some(ids) = field(8).and_then(|ids| serde_json::from_str::<Vec<String>>(&ids).ok()) else { continue };
        let errors = field(9).filter(|errors| errors != "[]" && errors != "null");
        let data = change_data(&Change {
            kind: &kind,
            table: &table,
            schema: &schema,
            record: field(4).as_deref(),
            columns: field(5).as_deref(),
            old_record: field(6).as_deref(),
            commit_timestamp: field(7).as_deref(),
            errors: errors.as_deref(),
        });
        context.realtime.deliver_change(&ids, &data);
        context.realtime.publish(super::cluster::Remote::Change { ids, data });
    }
    read
}

/// A change of a table as `wal2json` gave it, its values cast by Realtime's `realtime.cast` : for the WebSocket event of
/// its table and its webhooks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Raw {
    /// `INSERT`, `UPDATE`, `DELETE`.
    pub kind: String,
    /// Its schema.
    pub schema: String,
    /// Its table.
    pub table: String,
    /// The row written (insert, update), as PostgreSQL wrote its JSON.
    pub record: Option<String>,
    /// The row before (update, delete) : its key, or the whole row with `REPLICA IDENTITY FULL`.
    pub old_record: Option<String>,
    /// When it was committed.
    pub commit_timestamp: Option<String>,
}

impl Raw {
    /// The payload supabase-js gives a callback of `postgres_changes` : `schema`, `table`, `commit_timestamp`,
    /// `eventType`, `new`, `old`, `errors`.
    #[must_use]
    pub(super) fn payload(&self) -> Value {
        let parse = |text: &Option<String>| {
            text.as_deref()
                .and_then(|text| serde_json::from_str::<Value>(text).ok())
                .unwrap_or_else(|| serde_json::json!({}))
        };
        serde_json::json!({
            "schema": self.schema,
            "table": self.table,
            "commit_timestamp": self.commit_timestamp,
            "eventType": self.kind,
            "new": if self.kind == "DELETE" { serde_json::json!({}) } else { parse(&self.record) },
            "old": parse(&self.old_record),
            "errors": Value::Null,
        })
    }
}

/// A change as `realtime.apply_rls` gives it : its texts of JSON as PostgreSQL wrote them.
pub(super) struct Change<'a> {
    pub kind: &'a str,
    pub table: &'a str,
    pub schema: &'a str,
    pub record: Option<&'a str>,
    pub columns: Option<&'a str>,
    pub old_record: Option<&'a str>,
    pub commit_timestamp: Option<&'a str>,
    pub errors: Option<&'a str>,
}

/// The `data` of a change, as Realtime writes it : its fields in Realtime's order, the record and the columns as the
/// text PostgreSQL wrote (`{"id": 7, …}`), `old_record` last when there is one.
pub(super) fn change_data(change: &Change<'_>) -> String {
    use super::frames::quote;
    let mut data = format!("{{\"table\":{},\"type\":{}", quote(change.table), quote(change.kind));
    if let Some(record) = change.record {
        data.push_str(",\"record\":");
        data.push_str(record);
    }
    data.push_str(",\"columns\":");
    data.push_str(change.columns.unwrap_or("[]"));
    data.push_str(",\"errors\":");
    data.push_str(change.errors.unwrap_or("null"));
    data.push_str(",\"schema\":");
    data.push_str(&quote(change.schema));
    data.push_str(",\"commit_timestamp\":");
    data.push_str(&change.commit_timestamp.map_or_else(|| "null".to_owned(), quote));
    if let Some(old_record) = change.old_record {
        data.push_str(",\"old_record\":");
        data.push_str(old_record);
    }
    data.push('}');
    data
}

/// The rows written in `realtime.messages` : each broadcast to the channels of its topic, in this process and the
/// others.
fn deliver_messages(context: &Context, rows: &Rows) {
    for row in &rows.rows {
        let Some(Some(data)) = row.first() else { continue };
        if let Some(message) = message_of(data) {
            context.realtime.deliver_database_broadcast(&message);
            let (bytes, payload) = match message.payload {
                Payload::Json(json) => (false, json),
                Payload::Bytes(bytes) => (true, base64::engine::general_purpose::STANDARD.encode(bytes)),
            };
            context.realtime.publish(super::cluster::Remote::Database {
                id: message.id,
                topic: message.topic,
                event: message.event,
                private: message.private,
                payload,
                bytes,
            });
        }
    }
}

/// A broadcast written in `realtime.messages`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Message {
    pub id: String,
    pub topic: String,
    pub event: String,
    pub private: bool,
    /// The payload, as PostgreSQL wrote it.
    pub payload: Payload,
}

/// The broadcast a change of `wal2json` (format 2) is, when it is an insert of a broadcast in `realtime.messages` which was not
/// sent already. One without any payload is none.
pub(super) fn message_of(data: &str) -> Option<Message> {
    let change: Value = serde_json::from_str(data).ok()?;
    if change.get("schema").and_then(Value::as_str) != Some("realtime")
        || !change.get("table").and_then(Value::as_str).is_some_and(|table| table.starts_with("messages"))
        || change.get("action").and_then(Value::as_str) != Some("I")
    {
        return None;
    }
    let columns = change.get("columns")?.as_array()?;
    let value = |name: &str| {
        columns
            .iter()
            .find(|column| column.get("name").and_then(Value::as_str) == Some(name))
            .and_then(|column| column.get("value"))
    };
    let text = |name: &str| value(name).and_then(Value::as_str).map(str::to_owned);
    if text("extension").as_deref() != Some("broadcast")
        || value("skip_broadcast").and_then(Value::as_bool) == Some(true)
    {
        return None;
    }
    let payload = match text("binary_payload") {
        Some(bytes) => Payload::Bytes(hex::decode(bytes.strip_prefix("\\x").unwrap_or(&bytes)).ok()?),
        None => Payload::Json(text("payload")?),
    };
    Some(Message {
        id: text("id")?,
        topic: text("topic")?,
        event: text("event").unwrap_or_default(),
        private: value("private").and_then(Value::as_bool).unwrap_or(true),
        payload,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_change_as_realtime_does() {
        // An update as `apply_rls` gave it (recorded), and the data Realtime sent for it.
        let data = change_data(&Change {
            kind: "UPDATE",
            table: "t",
            schema: "am_probe",
            record: Some(r#"{"n": 12, "id": 2}"#),
            columns: Some(r#"[{"name": "id", "type": "int8"}, {"name": "n", "type": "int4"}]"#),
            old_record: Some(r#"{"id": 2}"#),
            commit_timestamp: Some("2026-12-14T13:28:52.272Z"),
            errors: None,
        });
        assert_eq!(
            data,
            r#"{"table":"t","type":"UPDATE","record":{"n": 12, "id": 2},"columns":[{"name": "id", "type": "int8"}, {"name": "n", "type": "int4"}],"errors":null,"schema":"am_probe","commit_timestamp":"2026-12-14T13:28:52.272Z","old_record":{"id": 2}}"#
        );
        let deleted = change_data(&Change {
            kind: "DELETE",
            table: "t",
            schema: "s",
            record: None,
            columns: Some("[]"),
            old_record: Some(r#"{"id": 1}"#),
            commit_timestamp: Some("x"),
            errors: Some(r#"["Error 413: Payload Too Large"]"#),
        });
        assert_eq!(
            deleted,
            r#"{"table":"t","type":"DELETE","columns":[],"errors":["Error 413: Payload Too Large"],"schema":"s","commit_timestamp":"x","old_record":{"id": 1}}"#
        );
    }

    #[test]
    fn reads_a_broadcast_of_the_database() {
        // `realtime.send('{"text": "hi", "n": 1}', 'ev', 'probe:topic', false)` as wal2json wrote it (recorded).
        let data = r#"{"action":"I","timestamp":"2026-12-14 13:30:30.770544+00","schema":"realtime","table":"messages_2026_12_14","columns":[{"name":"topic","type":"text","value":"probe:topic"},{"name":"extension","type":"text","value":"broadcast"},{"name":"payload","type":"jsonb","value":"{\"n\": 1, \"id\": \"a86fc587-530b-4181-b82b-fa72c25103f4\", \"text\": \"hi\"}"},{"name":"event","type":"text","value":"ev"},{"name":"private","type":"boolean","value":false},{"name":"updated_at","type":"timestamp without time zone","value":"2026-12-14 13:30:30.770361"},{"name":"inserted_at","type":"timestamp without time zone","value":"2026-12-14 13:30:30.770378"},{"name":"id","type":"uuid","value":"a86fc587-530b-4181-b82b-fa72c25103f4"},{"name":"binary_payload","type":"bytea","value":null},{"name":"skip_broadcast","type":"boolean","value":false},{"name":"expires_at","type":"timestamp without time zone","value":null}]}"#;
        let message = message_of(data).unwrap();
        assert_eq!(message.topic, "probe:topic");
        assert_eq!(message.event, "ev");
        assert!(!message.private);
        assert_eq!(message.id, "a86fc587-530b-4181-b82b-fa72c25103f4");
        let json = r#"{"n": 1, "id": "a86fc587-530b-4181-b82b-fa72c25103f4", "text": "hi"}"#;
        assert_eq!(message.payload, Payload::Json(json.to_owned()));
        // `realtime.send_binary` writes bytes, and no JSON.
        let bytes = data.replace(r#""type":"bytea","value":null"#, r#""type":"bytea","value":"0001feff""#);
        assert_eq!(message_of(&bytes).unwrap().payload, Payload::Bytes(vec![0, 1, 254, 255]));
        // Not a broadcast : another table, a skipped one, presence.
        assert!(message_of(&data.replace("messages_2026_12_14", "subscription")).is_none());
        assert!(
            message_of(&data.replace(
                r#""skip_broadcast","type":"boolean","value":false"#,
                r#""skip_broadcast","type":"boolean","value":true"#
            ))
            .is_none()
        );
        assert!(message_of(&data.replace(r#""value":"broadcast""#, r#""value":"presence""#)).is_none());
    }

    /// One read of the changes of a session, made as the feed makes it : how many changes the slot gave, and the
    /// origin and the table of each row (`rls`, `raw`), in order.
    async fn read(session: &mut Session, raw_tables: bool, webhook_tables: &[&str]) -> (usize, Vec<(String, String)>) {
        let values = [
            Some(PUBLICATION.to_owned()),
            Some(session.changes.clone()),
            Some(MOST_CHANGES.to_string()),
            Some(MOST_RECORD_BYTES.to_owned()),
            Some(am_supabase::ident::array_literal(webhook_tables.iter().map(|table| Some(*table)))),
            Some(raw_tables.to_string()),
        ];
        let found = session.connection.run(&[(LIST_CHANGES, &values)], true).await.unwrap();
        let mut count = None;
        let mut rows = Vec::new();
        for row in &found[0].rows {
            let field = |place: usize| row.get(place).cloned().flatten().unwrap_or_default();
            if field(0) == "read" {
                count = field(4).parse::<usize>().ok();
            } else {
                rows.push((field(0), field(2)));
            }
        }
        (count.expect("the row of the count"), rows)
    }

    /// A read does only the work its changes are needed for (`AM_TEST_SUPABASE_DB`, a database with Supabase's schemas
    /// and logical replication) : how many changes the slot gave, always ; `apply_rls` only for the changes of a table
    /// somebody subscribed to ; a raw row for the tables of the webhooks, and for the tables of the publication only
    /// when an API Maker client waits for their events. A slot which gave as many changes as are read at a time is read
    /// again at once.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_read_does_only_the_work_its_changes_are_needed_for() {
        let Some(url) = crate::supabase::test_services::supabase_database() else { return };
        let _slots = super::super::SLOTS.lock().await;
        let tag = &uuid::Uuid::new_v4().simple().to_string()[..8];
        let (published, hooked) = (format!("am_read_{tag}"), format!("am_read_hooked_{tag}"));
        let folder = tempfile::tempdir().unwrap();
        let own = folder.path().join("api_maker");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("config.toml"), format!("[project]\nname = \"reads\"\n\n[db]\nurl = \"{url}\"\n"))
            .unwrap();
        let context = Arc::new(Context::of_folder(&own, &|_| None).unwrap());
        for statement in [
            format!("CREATE TABLE public.{published} (id int PRIMARY KEY, label text)"),
            format!("GRANT SELECT ON public.{published} TO anon"),
            format!("ALTER PUBLICATION {PUBLICATION} ADD TABLE public.{published}"),
            format!("CREATE TABLE public.{hooked} (id int PRIMARY KEY)"),
        ] {
            context.sql(&statement, &[]).await.unwrap();
        }
        let hooked_table = format!("public.{hooked}");
        let mut session = Session::open(&context).await.unwrap();
        let raw = |table: &str| ("raw".to_owned(), table.to_owned());
        let rls = |table: &str| ("rls".to_owned(), table.to_owned());

        // Nobody subscribed, no client waits for the events of the tables, no webhook : the changes are only read.
        context.sql(&format!("INSERT INTO public.{published} VALUES (1, 'a'), (2, 'b')"), &[]).await.unwrap();
        assert_eq!(read(&mut session, false, &[]).await, (2, Vec::new()));
        // The tables of the webhooks are read, raw ; the tables of the publication are not read raw.
        context.sql(&format!("INSERT INTO public.{published} VALUES (3, 'c')"), &[]).await.unwrap();
        context.sql(&format!("INSERT INTO public.{hooked} VALUES (1)"), &[]).await.unwrap();
        assert_eq!(read(&mut session, false, &[&hooked_table]).await, (2, vec![raw(&hooked)]));
        // A client waits for the events of the tables : both are read raw.
        context.sql(&format!("INSERT INTO public.{published} VALUES (4, 'd')"), &[]).await.unwrap();
        context.sql(&format!("INSERT INTO public.{hooked} VALUES (2)"), &[]).await.unwrap();
        let (count, mut rows) = read(&mut session, true, &[&hooked_table]).await;
        let mut both = vec![raw(&hooked), raw(&published)];
        rows.sort();
        both.sort();
        assert_eq!((count, rows), (2, both));

        // A subscription of the table : its changes go through `apply_rls`, which says who sees them.
        let id = format!("{}{}", super::super::MARK, &uuid::Uuid::new_v4().to_string()[super::super::MARK.len()..]);
        let subscribed = context
            .sql(
                super::super::SUBSCRIBE,
                &[
                    Some(PUBLICATION.to_owned()),
                    Some("public".to_owned()),
                    Some(published.clone()),
                    Some(id.clone()),
                    Some("[]".to_owned()),
                    Some(r#"{"role":"anon"}"#.to_owned()),
                    Some("*".to_owned()),
                    None,
                ],
            )
            .await
            .unwrap();
        assert_eq!(subscribed.rows.len(), 1);
        context.sql(&format!("INSERT INTO public.{published} VALUES (5, 'e')"), &[]).await.unwrap();
        assert_eq!(read(&mut session, false, &[]).await, (1, vec![rls(&published)]));
        context.sql(&format!("UPDATE public.{published} SET label = 'f' WHERE id = 5"), &[]).await.unwrap();
        assert_eq!(read(&mut session, true, &[]).await, (1, vec![rls(&published), raw(&published)]));
        context.sql(super::super::UNSUBSCRIBE, &[Some(format!("{{{id}}}"))]).await.unwrap();

        // Changes come faster than a read takes them : the slot gave as many as are read at a time, it is read again at
        // once, until it gives fewer.
        for part in 0..3 {
            let first = 100 + part * 600;
            context
                .sql(
                    &format!(
                        "INSERT INTO public.{published} SELECT n, 'many' FROM generate_series({first}, {}) n",
                        first + 599
                    ),
                    &[],
                )
                .await
                .unwrap();
        }
        assert_eq!(session.poll(&context).await, Ok(true), "more wait");
        assert_eq!(session.poll(&context).await, Ok(false));
        assert_eq!(read(&mut session, false, &[]).await, (0, Vec::new()));
        drop(session);
        for table in [&published, &hooked] {
            context.sql(&format!("DROP TABLE public.{table}"), &[]).await.unwrap();
        }
    }
}
