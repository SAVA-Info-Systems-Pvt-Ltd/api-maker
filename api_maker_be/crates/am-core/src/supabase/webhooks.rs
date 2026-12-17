//! Database webhooks of Supabase's Dashboard as WebSocket events (design 8.9, 26.4) : a webhook is
//! `api_maker/webhooks/<name>.json` (written by the importer from its trigger, which the engine disables), and the
//! WebSocket event `supabase/webhooks/<name>` of the project's account.
//!
//! The change feed of the database sees every change of its table, whoever wrote it ([`super::realtime`]) : for each
//! change of an event the webhook names, the engine sends Supabase's payload (`{"type","table","record","schema",
//! "old_record"}`, as `supabase_functions.http_request` builds it) where the webhook says, with its method, headers,
//! parameters and time limit, once in the cluster (the process which holds the feed sends). An Edge Function of the
//! project (`…/functions/v1/<name>` on this machine) is called inside the process. Each delivery is kept in a log the
//! panel shows. The payload is told to the WebSocket event too : API Maker's own clients hear the webhook.
//!
//! `[webhooks] mode = "database"` keeps the triggers : the engine enables them again at its start, and sends nothing.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use am_supabase::import::classify::DashboardWebhook;
use parking_lot::{Mutex, RwLock};
use serde_json::{Value, json};

use super::Context;

/// The folder of the webhooks in the project folder.
pub const FOLDER: &str = "webhooks";
/// The most deliveries the log keeps.
const MOST_KEPT: usize = 200;
/// The most of an answer the log keeps.
const ANSWER_KEPT: usize = 500;
/// The hosts a URL of this machine has : an Edge Function there is called inside the process.
const LOCAL_HOSTS: [&str; 6] = ["127.0.0.1", "localhost", "[::1]", "host.docker.internal", "kong", "0.0.0.0"];

/// The webhooks of a project and what was delivered.
#[derive(Debug, Default)]
pub struct Webhooks {
    list: RwLock<Arc<Vec<DashboardWebhook>>>,
    log: Mutex<VecDeque<Value>>,
    /// The deliveries waiting, one line per webhook : a webhook gets the changes of its table one after the other, in
    /// the order they were made.
    queues: Mutex<std::collections::HashMap<String, tokio::sync::mpsc::UnboundedSender<(DashboardWebhook, String)>>>,
}

impl Webhooks {
    /// The webhooks of a project folder : `webhooks/*.json`, in the order of their names. A file which is no webhook
    /// is left out, and said.
    #[must_use]
    pub fn read(folder: &Path) -> Self {
        let webhooks = Self::default();
        webhooks.reload(folder);
        webhooks
    }

    /// Reads the webhooks of the folder again.
    pub fn reload(&self, folder: &Path) {
        let mut found: Vec<(String, DashboardWebhook)> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(folder.join(FOLDER)) {
            for entry in entries.filter_map(Result::ok) {
                let path = entry.path();
                if path.extension().is_none_or(|extension| extension != "json") {
                    continue;
                }
                match std::fs::read_to_string(&path).map(|text| serde_json::from_str::<DashboardWebhook>(&text)) {
                    Ok(Ok(webhook)) => found.push((path.display().to_string(), webhook)),
                    Ok(Err(error)) => tracing::warn!(%error, file = %path.display(), "webhooks : a file is no webhook"),
                    Err(error) => tracing::warn!(%error, file = %path.display(), "webhooks : a file can not be read"),
                }
            }
        }
        found.sort_by(|left, right| left.0.cmp(&right.0));
        *self.list.write() = Arc::new(found.into_iter().map(|(_, webhook)| webhook).collect());
    }

    /// The webhooks.
    #[must_use]
    pub fn list(&self) -> Arc<Vec<DashboardWebhook>> {
        Arc::clone(&self.list.read())
    }

    /// The tables whose changes the webhooks need, once each.
    #[must_use]
    pub fn tables(&self) -> Vec<String> {
        let mut tables: Vec<String> = self.list().iter().map(|webhook| webhook.table.clone()).collect();
        tables.sort();
        tables.dedup();
        tables
    }

    /// What was delivered, the last first.
    #[must_use]
    pub fn log(&self) -> Vec<Value> {
        self.log.lock().iter().rev().cloned().collect()
    }

    fn note(&self, entry: Value) {
        let mut log = self.log.lock();
        log.push_back(entry);
        while log.len() > MOST_KEPT {
            log.pop_front();
        }
    }
}

/// Whether the engine delivers the database webhooks of the project : it has some, and `[webhooks] mode` is `events`
/// (with `database`, the triggers send, and the engine nothing). They need the changes of their tables, whether a
/// client listens or not.
#[must_use]
pub fn delivered_by_engine(context: &Context) -> bool {
    context.project.webhooks == am_supabase::config::WebhookMode::Events && !context.webhooks.list().is_empty()
}

/// The name of the WebSocket event of a webhook : `supabase/webhooks/<name>`, a letter the names of items do not take
/// written `_`.
#[must_use]
pub fn event_name(webhook: &str) -> String {
    format!("supabase/webhooks/{}", super::realtime::name_part(webhook))
}

/// Supabase's payload of a change, as `supabase_functions.http_request` builds it with `jsonb_build_object` : its
/// keys in the order of jsonb (`type`, `table`, `record`, `schema`, `old_record`), the rows as PostgreSQL wrote them.
#[must_use]
pub fn payload(kind: &str, schema: &str, table: &str, record: Option<&str>, old_record: Option<&str>) -> String {
    use super::realtime::frames::quote;
    let record = if kind == "DELETE" { "null" } else { record.unwrap_or("null") };
    let old_record = if kind == "INSERT" { "null" } else { old_record.unwrap_or("null") };
    format!(
        "{{\"type\": {}, \"table\": {}, \"record\": {record}, \"schema\": {}, \"old_record\": {old_record}}}",
        quote(kind),
        quote(table),
        quote(schema)
    )
}

/// The Edge Function a URL names on this machine : `http://127.0.0.1:54321/functions/v1/on-task` is `on-task`, with
/// what follows its name.
#[must_use]
pub fn local_function(url: &str) -> Option<String> {
    let rest = url.strip_prefix("http://").or_else(|| url.strip_prefix("https://"))?;
    let (authority, path) = rest.split_once('/')?;
    let host = if authority.starts_with('[') {
        authority.split_once(']').map(|(host, _)| format!("{host}]"))?
    } else {
        authority.split(':').next()?.to_owned()
    };
    if !LOCAL_HOSTS.contains(&host.as_str()) {
        return None;
    }
    let function = path.strip_prefix("functions/v1/")?;
    (!function.is_empty()).then(|| function.to_owned())
}

/// A change of the database : sent to the webhooks of its table which name its event, and told to their WebSocket
/// events. The writes are not held (as pg_net sends, after the change) : each webhook has a line of its own, where
/// its deliveries go one after the other in the order of the changes, so an update never arrives before the insert
/// of its row.
pub fn deliver(context: &Arc<Context>, kind: &str, schema: &str, table: &str, record: Option<&str>, old: Option<&str>) {
    let qualified = format!("{schema}.{table}");
    for webhook in context.webhooks.list().iter() {
        if webhook.table != qualified || !webhook.events.iter().any(|event| event == kind) {
            continue;
        }
        let body = payload(kind, schema, table, record, old);
        let mut queues = context.webhooks.queues.lock();
        let queue = queues.entry(webhook.name.clone()).or_insert_with(|| line_of(context));
        if let Err(refused) = queue.send((webhook.clone(), body)) {
            // The line went (its project is going) : a line of its own for this one.
            let line = line_of(context);
            let _ = line.send(refused.0);
            queues.insert(webhook.name.clone(), line);
        }
    }
}

/// A line of deliveries : a task which sends what it is given, one after the other, while its project lives.
fn line_of(context: &Arc<Context>) -> tokio::sync::mpsc::UnboundedSender<(DashboardWebhook, String)> {
    let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel::<(DashboardWebhook, String)>();
    let project = Arc::downgrade(context);
    tokio::spawn(async move {
        while let Some((webhook, body)) = receiver.recv().await {
            let Some(context) = project.upgrade() else { break };
            send(&context, &webhook, body).await;
        }
    });
    sender
}

/// Sends one webhook, and keeps what came of it.
async fn send(context: &Arc<Context>, webhook: &DashboardWebhook, body: String) {
    let started = Instant::now();
    let timeout = Duration::from_millis(webhook.timeout_ms.clamp(100, 60_000));
    let mut headers: Vec<(String, String)> = webhook
        .headers
        .iter()
        .map(|(name, value)| {
            (name.to_ascii_lowercase(), value.as_str().map_or_else(|| value.to_string(), str::to_owned))
        })
        .collect();
    let query: String = webhook
        .params
        .iter()
        .map(|(name, value)| {
            let value = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
            let encode = |text: &str| {
                percent_encoding::utf8_percent_encode(text, percent_encoding::NON_ALPHANUMERIC).to_string()
            };
            format!("{}={}", encode(name), encode(&value))
        })
        .collect::<Vec<_>>()
        .join("&");
    let posts = webhook.method != "GET";
    if posts && !headers.iter().any(|(name, _)| name == "content-type") {
        headers.push(("content-type".to_owned(), "application/json".to_owned()));
    }
    let sent_body = if posts { body.clone().into_bytes() } else { Vec::new() };
    let outcome: Result<(u16, String), String> = match local_function(&webhook.url) {
        Some(function) => {
            let (path, inner_query) =
                function.split_once('?').map_or((function.as_str(), ""), |(path, query)| (path, query));
            let query = [inner_query, query.as_str()]
                .iter()
                .filter(|part| !part.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join("&");
            let asked = super::Asked {
                method: webhook.method.clone(),
                path: format!("/functions/v1/{path}"),
                query,
                headers: headers.clone(),
                body: bytes::Bytes::from(sent_body),
                remote: std::net::IpAddr::from([127, 0, 0, 1]),
            };
            // The first call of a function starts it : that is not the webhook's time.
            let name = path.split('/').next().unwrap_or_default();
            if let Err(why) = super::functions::ready(context, name).await {
                tracing::warn!(%why, function = name, "webhooks : the function of a webhook does not start");
            }
            let called = tokio::time::timeout(timeout, async {
                super::functions::handle(context, &asked, chrono::Utc::now().timestamp()).await.whole().await
            })
            .await;
            match called {
                Ok(reply) => Ok((reply.status, String::from_utf8_lossy(&reply.body).into_owned())),
                Err(_) => Err(format!("Timeout of {} ms reached", timeout.as_millis())),
            }
        }
        None => {
            let url = if query.is_empty() {
                webhook.url.clone()
            } else if webhook.url.contains('?') {
                format!("{}&{query}", webhook.url)
            } else {
                format!("{}?{query}", webhook.url)
            };
            let asked =
                crate::fetch::Asked { method: webhook.method.clone(), url, headers: headers.clone(), body: sent_body };
            crate::fetch::once(asked, timeout, 1024 * 1024)
                .await
                .map(|answered| (answered.status, String::from_utf8_lossy(&answered.body).into_owned()))
                .map_err(|error| error.to_string())
        }
    };
    let elapsed = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let mut entry = json!({
        "at": chrono::Utc::now().timestamp_millis(),
        "webhook": webhook.name,
        "url": webhook.url,
        "method": webhook.method,
        "ms": elapsed,
    });
    match &outcome {
        Ok((status, answer)) => {
            entry["status"] = json!(status);
            entry["answer"] = json!(answer.chars().take(ANSWER_KEPT).collect::<String>());
        }
        Err(error) => entry["error"] = json!(error),
    }
    context.webhooks.note(entry);
}

/// The triggers of the webhooks as the mode wants them : disabled when the engine delivers them (and the old rows of
/// their tables written whole, for `old_record`), enabled when PostgreSQL does. Said and left when a table is not there.
pub async fn enforce(context: &Context) {
    let events = context.project.webhooks == am_supabase::config::WebhookMode::Events;
    for webhook in context.webhooks.list().iter() {
        let Some((schema, table)) = webhook.table.split_once('.') else { continue };
        let table = format!("{}.{}", am_supabase::ident::quote(schema), am_supabase::ident::quote(table));
        let trigger = am_supabase::ident::quote(&webhook.name);
        let mut statements =
            vec![format!("ALTER TABLE {table} {} TRIGGER {trigger}", if events { "DISABLE" } else { "ENABLE" })];
        if events && webhook.events.iter().any(|event| event != "INSERT") {
            statements.push(format!("ALTER TABLE {table} REPLICA IDENTITY FULL"));
        }
        for statement in statements {
            if let Err(error) = context.sql(&statement, &[]).await {
                tracing::warn!(%error, webhook = %webhook.name, "webhooks : the trigger could not be set as the mode wants it");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_payload_is_supabases() {
        assert_eq!(
            payload("INSERT", "public", "tasks", Some(r#"{"id": 1}"#), Some(r#"{"id": 9}"#)),
            r#"{"type": "INSERT", "table": "tasks", "record": {"id": 1}, "schema": "public", "old_record": null}"#
        );
        assert_eq!(
            payload("UPDATE", "public", "tasks", Some(r#"{"id": 1, "n": 2}"#), Some(r#"{"id": 1, "n": 1}"#)),
            r#"{"type": "UPDATE", "table": "tasks", "record": {"id": 1, "n": 2}, "schema": "public", "old_record": {"id": 1, "n": 1}}"#
        );
        assert_eq!(
            payload("DELETE", "public", "tasks", Some("{}"), Some(r#"{"id": 1}"#)),
            r#"{"type": "DELETE", "table": "tasks", "record": null, "schema": "public", "old_record": {"id": 1}}"#
        );
        let parsed: Value = serde_json::from_str(&payload("INSERT", "s", "t\"x", None, None)).unwrap();
        assert_eq!(parsed["table"], "t\"x");
        assert_eq!(parsed["record"], Value::Null);
    }

    #[test]
    fn a_function_of_this_machine_is_called_inside() {
        assert_eq!(local_function("http://127.0.0.1:54321/functions/v1/on-task").as_deref(), Some("on-task"));
        assert_eq!(
            local_function("http://host.docker.internal:54321/functions/v1/a/b?x=1").as_deref(),
            Some("a/b?x=1")
        );
        assert_eq!(local_function("http://kong:8000/functions/v1/hook").as_deref(), Some("hook"));
        assert_eq!(local_function("http://[::1]:54321/functions/v1/hook").as_deref(), Some("hook"));
        assert_eq!(local_function("https://example.com/functions/v1/hook"), None, "another machine");
        assert_eq!(local_function("http://127.0.0.1:54321/rest/v1/tasks"), None, "no function");
        assert_eq!(local_function("http://127.0.0.1:54321/functions/v1/"), None);
        assert_eq!(local_function("ftp://127.0.0.1/functions/v1/x"), None);
    }

    #[test]
    fn webhooks_are_read_from_their_folder() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(folder.path().join(FOLDER)).unwrap();
        let webhook = DashboardWebhook {
            name: "notify".to_owned(),
            table: "public.tasks".to_owned(),
            events: vec!["INSERT".to_owned()],
            url: "http://127.0.0.1:54321/functions/v1/on-task".to_owned(),
            method: "POST".to_owned(),
            headers: serde_json::Map::new(),
            params: serde_json::Map::new(),
            timeout_ms: 1000,
        };
        std::fs::write(folder.path().join(FOLDER).join("notify.json"), serde_json::to_string(&webhook).unwrap())
            .unwrap();
        std::fs::write(folder.path().join(FOLDER).join("broken.json"), "{").unwrap();
        std::fs::write(folder.path().join(FOLDER).join("README.md"), "x").unwrap();
        let read = Webhooks::read(folder.path());
        assert_eq!(read.list().as_slice(), [webhook]);
        assert_eq!(read.tables(), ["public.tasks"]);
        for at in 0..MOST_KEPT + 5 {
            read.note(json!({ "n": at }));
        }
        let log = read.log();
        assert_eq!(log.len(), MOST_KEPT);
        assert_eq!(log[0]["n"], MOST_KEPT + 4, "the last first");
    }
}
