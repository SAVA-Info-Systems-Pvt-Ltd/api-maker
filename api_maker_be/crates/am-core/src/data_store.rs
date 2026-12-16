//! API Maker's own data : how its stores are opened (the main one, and the one of the logs), and what the agents of
//! the sandboxes ask of them through their server (an agent opens no store : no password of a database, no file of
//! an embedded store, in any container). What an agent may ask is checked first ([`agents`]).

use std::path::Path;
use std::sync::Arc;

use am_internal_db::remote::error_to_document;
use am_internal_db::{Kind, Operation, Store, StoreOptions};
use am_settings::Settings;
use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;

use crate::app::App;

mod agents;
#[cfg(test)]
mod agents_tests;

/// What the settings of an agent name as its store : nothing it opens, its server answers for it.
pub const OF_AN_AGENT: &str = "agent:server";

/// Who makes a new embedded store : kept in it (`store info`).
fn made_by(settings: &Settings) -> String {
    let version = if settings.am.version.is_empty() { env!("CARGO_PKG_VERSION") } else { settings.am.version.as_str() };
    format!("api_maker_be {version}")
}

/// How a store of this installation is opened : the hidden settings `storeOptions`, the folder of a relative `sqlite:`
/// path (`--appRoot`), a new file made when a setting names it. `logs` : the store of the logs, whose last writes
/// before a power cut may be lost, and which is not checked at the start (it can be large).
#[must_use]
pub fn options(settings: &Settings, logs: bool) -> StoreOptions {
    let store = &settings.am.store_options;
    StoreOptions {
        app_root: Some(settings.app_root.clone()),
        create: true,
        cache_kb: Some(if logs { store.cache_kb.min(2_048) } else { store.cache_kb }),
        busy_timeout_ms: Some(store.busy_timeout_ms),
        readers: Some(usize::try_from(store.readers).unwrap_or(3).max(1)),
        relaxed_sync: logs,
        made_by: Some(made_by(settings)),
        quick_check: !logs,
        ..StoreOptions::default()
    }
}

/// Opens the store of API Maker's own data, as the settings name it (`dataStore`, else `mongo_db_connection`).
///
/// # Errors
///
/// What the store says : a URL of another kind, a MongoDB URL without a database, a file of a newer format, a store
/// which moved.
pub async fn open_main(settings: &Settings) -> Result<Store, am_internal_db::Error> {
    Store::open(settings.am.store_url(), &options(settings, false)).await
}

/// The URL of the store of the logs next to an embedded store of the main data : `data/api_maker_logs.db` beside
/// `data/api_maker.db`, a temporary one beside a temporary one. `None` beside MongoDB : there the logs have a store
/// only when a setting names one, as before.
#[must_use]
pub fn logs_next_to(main: &Store) -> Option<String> {
    if main.kind() != Kind::Embedded {
        return None;
    }
    if main.is_temporary() {
        return Some("sqlite::memory:".to_owned());
    }
    let file = main.file()?;
    Some(format!("sqlite:{}", logs_file_of(file).display()))
}

/// `api_maker_logs.db` beside `api_maker.db`.
fn logs_file_of(file: &Path) -> std::path::PathBuf {
    let stem =
        file.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_else(|| "api_maker".to_owned());
    let name = match file.extension() {
        Some(extension) => format!("{stem}_logs.{}", extension.to_string_lossy()),
        None => format!("{stem}_logs"),
    };
    file.with_file_name(name)
}

/// The settings an agent is briefed with : its server's, without the URLs of its stores (the agent asks its server).
pub(crate) fn without_stores(raw: &mut serde_json::Value) {
    raw["mongo_db_connection"] = serde_json::Value::String(String::new());
    raw["dataStore"] = serde_json::Value::String(OF_AN_AGENT.to_owned());
    if let Some(logs) = raw.get_mut("logs").and_then(serde_json::Value::as_object_mut) {
        logs.insert("mongo_db_connection_logs".to_owned(), serde_json::Value::String(String::new()));
        logs.insert("dataStore".to_owned(), serde_json::Value::String(String::new()));
    }
}

/// The store of an agent : what it asks goes to its server ([`crate::agent::STORE_ELSEWHERE`]), which runs it on its
/// own store, the main one or the one of the logs.
struct AskTheServer {
    backend: Arc<dyn crate::agent::Backend>,
    logs: bool,
}

impl am_internal_db::remote::Asker for AskTheServer {
    fn ask(&self, request: Document) -> BoxFuture<'_, Result<Document, String>> {
        Box::pin(async move {
            let asked = doc! { "store": if self.logs { "logs" } else { "main" }, "operation": request };
            let called = self.backend.ask(crate::agent::STORE_ELSEWHERE, vec![Bson::Document(asked)]).await;
            match called.outcome {
                Ok(Bson::Document(answer)) => Ok(answer),
                Ok(_) => Err("the server answered nothing for the store".to_owned()),
                Err(errors) => Err(errors
                    .iter()
                    .filter_map(Bson::as_document)
                    .find_map(|error| error.get_str("message").ok())
                    .unwrap_or("the server could not answer for the store")
                    .to_owned()),
            }
        })
    }
}

/// A store of an agent : the main one, or the one of the logs (`logs`).
pub(crate) fn of_an_agent(backend: Arc<dyn crate::agent::Backend>, logs: bool) -> Store {
    Store::remote(Arc::new(AskTheServer { backend, logs }), if logs { "api_maker_logs" } else { "api_maker" })
}

/// What a server answers an agent which asks its store : the reply of the operation, or its error, as documents.
///
/// `agent` is what the server started the agent for ([`am_sandbox::There::agent`] of its runner), never what the agent
/// says : the agent of a sandbox reads and writes the documents of its account only, and every agent only what the
/// code of an agent does ([`agents`]). Anything else is refused with a text which says what, and the server logs it.
pub(crate) async fn for_an_agent(app: &Arc<App>, agent: Option<&am_sandbox::AgentOf>, asked: &Document) -> Document {
    let refused = |message: String| doc! { "error": error_to_document(&am_internal_db::Error::store(message)) };
    let Some(agent) = agent else {
        return refused("The server answers the store only for the agent of a runner it started.".to_owned());
    };
    let asker = match agents::Asker::of(agent) {
        Ok(asker) => asker,
        Err(why) => return refused(why),
    };
    let Ok(request) = asked.get_document("operation") else {
        return refused("An ask of the store which names no operation.".to_owned());
    };
    let operation = match Operation::from_document(request) {
        Ok(operation) => operation,
        Err(error) => return doc! { "error": error_to_document(&error) },
    };
    let (operation, hidden) = match agents::allowed(asker, operation) {
        Ok(allowed) => allowed,
        Err(why) => {
            let account = &agent.account;
            tracing::warn!(%account, native = agent.native, %why, "an agent asked the store what it may not");
            return refused(why);
        }
    };
    let store = match asked.get_str("store") {
        Ok("logs") => app.logs.database(app).await,
        _ => Some(app.meta.database().clone()),
    };
    let Some(store) = store else {
        return refused("This server keeps no logs.".to_owned());
    };
    match store.execute(operation).await {
        Ok(reply) => agents::without(reply, hidden).to_document(),
        Err(error) => doc! { "error": error_to_document(&error) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_logs_go_next_to_an_embedded_store() {
        assert_eq!(logs_file_of(Path::new("/srv/am/data/api_maker.db")), Path::new("/srv/am/data/api_maker_logs.db"));
        assert_eq!(logs_file_of(Path::new("data/main")), Path::new("data/main_logs"));
    }

    #[tokio::test]
    async fn the_store_of_the_logs_is_beside_the_main_one_only_when_it_is_embedded() {
        let temporary = Store::open("sqlite::memory:", &StoreOptions { create: true, ..StoreOptions::default() })
            .await
            .expect("a store");
        assert_eq!(logs_next_to(&temporary).as_deref(), Some("sqlite::memory:"));
        temporary.close().await;
        let folder = tempfile::tempdir().expect("a folder");
        let file = folder.path().join("api_maker.db");
        let main = Store::open(
            &format!("sqlite:{}", file.display()),
            &StoreOptions { create: true, ..StoreOptions::default() },
        )
        .await
        .expect("a store");
        assert_eq!(logs_next_to(&main), Some(format!("sqlite:{}", folder.path().join("api_maker_logs.db").display())));
        main.close().await;
        // A store in memory : the logs are in memory too.
        let memory = Store::open("sqlite::memory:", &StoreOptions::default()).await.expect("a store");
        assert_eq!(logs_next_to(&memory).as_deref(), Some("sqlite::memory:"));
        // MongoDB : the logs are where the settings say, nowhere beside it.
        let mongo = Store::open("mongodb://127.0.0.1:1/am", &StoreOptions::default()).await.expect("a store");
        assert_eq!(logs_next_to(&mongo), None);
    }

    #[test]
    fn an_agent_is_briefed_without_the_urls_of_the_stores() {
        let mut raw = serde_json::json!({
            "mongo_db_connection": "mongodb://admin:secret@127.0.0.1:27017/am",
            "dataStore": "sqlite:data/api_maker.db",
            "logs": { "mongo_db_connection_logs": "mongodb://admin:secret@127.0.0.1:27017/logs", "dataStore": "x" },
        });
        without_stores(&mut raw);
        let text = raw.to_string();
        assert!(!text.contains("secret") && !text.contains("api_maker.db"), "{text}");
        assert_eq!(raw["dataStore"], OF_AN_AGENT);
    }
}
