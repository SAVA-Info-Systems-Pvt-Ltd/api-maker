//! The indexes of API Maker's own collections, made when the process starts (`createIndexes` of each model :
//! `assets/model_indexes.json`, where a new index is added). A new installation gets them all, unique ones included :
//! the checks of names and of guids rely on them.
//!
//! Two ways, as the models have them :
//! - `rebuild` : when an index of the keys a model wants is missing (`shouldRebuildIndex` : the keys are compared,
//!   not the names or the options), every index of the collection but the one of `_id` is dropped and the ones the
//!   model wants are made (`syncIndexes`). An installation whose indexes have the keys is left as it is.
//! - `missing` : each index whose name is not there is made, one at a time, and the ones the model no longer wants
//!   are dropped once the others are there (the collections of the logs, which can be large).
//!
//! Before either, `repair` : an index which has the name the model gives it and holds other documents than the model
//! says (another `partialFilterExpression`, or unique where the model is not, or the other way round) is dropped and
//! made as the model has it. An installation can have them from an older edition (`{ apiCategory: {} }` where the model says `{ apiCategory: 'INSTANCES' }`) :
//! that index holds no document and refuses none, so what the model means to be unique is not.
//!
//! An index which can not be made (values which are not unique) is logged : the process goes on.

use std::sync::Arc;
use std::time::Duration;

use am_internal_db::{Operation, Store};
use bson::{Bson, Document, doc};

use crate::app::App;

/// What the store answers.
type Answered<T> = Result<T, am_internal_db::Error>;

/// What the models want, by collection : read for each use (the start, a store of the logs
/// connected, a copy of the store), so that a process does not keep the half megabyte it is once read.
fn wanted() -> Document {
    match am_value::json::parse(&am_packed::packed!("assets/model_indexes.json").text()) {
        Ok(Bson::Document(wanted)) => wanted,
        _ => Document::new(),
    }
}

/// How long after the start the indexes are looked at.
const AFTER_START: Duration = Duration::from_secs(3);

/// The collection of the entries of the logs : its indexes are made only in a database of the logs.
const LOGS: &str = "am_logs";

/// Looks at the indexes of API Maker's own collections a moment after the start, and makes what is missing. The
/// collections of the database of the logs get theirs when that database is connected ([`of_logs_database`]); without
/// one, the logs are kept in the main database and get their indexes there.
pub fn start(app: &Arc<App>) {
    let app = Arc::clone(app);
    let making = Making::new();
    tokio::spawn(async move {
        // Counted until the task ends, however it ends.
        let _making = making;
        tokio::time::sleep(AFTER_START).await;
        let main = app.meta.database().clone();
        let logs = app.logs.database(&app).await;
        for (collection, spec) in &wanted() {
            let Bson::Document(spec) = spec else { continue };
            if !in_logs_database(spec) || (logs.is_none() && collection != LOGS) {
                make(&main, collection, spec).await;
            }
        }
    });
}

/// How many starts of this process still look at the indexes of the main database ([`start`]).
static MAKING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// One start which looks at the indexes, counted in [`MAKING`] while it lives.
struct Making;

impl Making {
    fn new() -> Self {
        MAKING.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Self
    }
}

impl Drop for Making {
    fn drop(&mut self) {
        MAKING.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Waits until this process has made the indexes of the main database it looks at after its start, at most
/// `patience` : `false` when they are still being made then. A transaction which writes a collection while it gets
/// an index is ended by the database ("due to catalog changes") : who is about to open a long one waits here first.
pub async fn made(patience: Duration) -> bool {
    let until = tokio::time::Instant::now() + patience;
    while MAKING.load(std::sync::atomic::Ordering::SeqCst) > 0 {
        if tokio::time::Instant::now() >= until {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    true
}

/// Makes the indexes of the collections of a database of the logs which was just connected.
pub fn of_logs_database(database: Store) {
    tokio::spawn(async move {
        for (collection, spec) in &wanted() {
            if let Bson::Document(spec) = spec
                && in_logs_database(spec)
            {
                make(&database, collection, spec).await;
            }
        }
    });
}

/// The collections the models keep in the store of the logs (`am_logs`) : what a copy of the main
/// data can leave for the store of the logs (`api_maker_be store copy --logs=skip`).
#[must_use]
pub fn logs_collections() -> Vec<String> {
    wanted()
        .iter()
        .filter(|(_, spec)| spec.as_document().is_some_and(in_logs_database))
        .map(|(name, _)| name.clone())
        .collect()
}

/// Whether the model keeps its collection in the database of the logs.
fn in_logs_database(spec: &Document) -> bool {
    spec.get_array("databases")
        .is_ok_and(|databases| databases.iter().any(|database| database.as_str() == Some("logs")))
}

/// The indexes of one collection.
async fn make(database: &Store, collection: &str, spec: &Document) {
    let wanted: Vec<&Document> = spec
        .get_array("indexes")
        .map(|indexes| indexes.iter().filter_map(Bson::as_document).collect())
        .unwrap_or_default();
    let existing = match existing_indexes(database, collection).await {
        Ok(existing) => existing,
        Err(error) => {
            tracing::error!(%error, collection, "the indexes of a collection could not be read");
            return;
        }
    };
    repair(database, collection, &wanted, &existing).await;
    let done = match spec.get_str("kind").unwrap_or_default() {
        "rebuild" => rebuild(database, collection, spec, &wanted, &existing).await,
        "missing" => missing(database, collection, spec, &wanted, &existing).await,
        _ => Ok(()),
    };
    if let Err(error) = done {
        tracing::error!(%error, collection, "the indexes of a collection could not be made");
    }
}

/// The indexes a collection has; none when it is not there yet.
async fn existing_indexes(database: &Store, collection: &str) -> Answered<Vec<Document>> {
    let listed = match database.collection::<Document>(collection).list_indexes().await {
        Ok(listed) => listed,
        // NamespaceNotFound : the collection is not there yet.
        Err(error) if error.code() == Some(26) => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    Ok(listed
        .into_iter()
        .map(|index| {
            let mut there = doc! {
                "name": index.get_str("name").unwrap_or_default(),
                "key": index.get_document("key").cloned().unwrap_or_default(),
            };
            if let Ok(filter) = index.get_document("partialFilterExpression") {
                there.insert("partialFilterExpression", filter.clone());
            }
            if index.get_bool("unique").unwrap_or(false) {
                there.insert("unique", true);
            }
            there
        })
        .collect())
}

/// The indexes which have the name of the model and hold other documents than it says, made anew as the model has
/// them. One which can not be made is logged, and the others are still looked at.
async fn repair(database: &Store, collection: &str, wanted: &[&Document], existing: &[Document]) {
    for index in wanted {
        let Ok(options) = index.get_document("options") else { continue };
        let Ok(name) = options.get_str("name") else { continue };
        let Some(there) = existing.iter().find(|there| there.get_str("name").ok() == Some(name)) else { continue };
        if same_documents(options, there) {
            continue;
        }
        tracing::info!("🔨 [INDEX] : {collection}.{name} holds other documents than its model says, it is made anew");
        let made = match database.collection::<Document>(collection).drop_index(name).await {
            Ok(()) => create(database, collection, index).await,
            Err(error) => Err(error),
        };
        if let Err(error) = made {
            tracing::error!(%error, collection, index = name, "an index could not be made as its model has it");
        }
    }
}

/// Whether an index which is there holds the documents the options of the model say : the same filter, and unique
/// or not as the model is.
fn same_documents(wanted: &Document, there: &Document) -> bool {
    let unique = |index: &Document| index.get_bool("unique").unwrap_or(false);
    let same_filter =
        match (wanted.get_document("partialFilterExpression"), there.get_document("partialFilterExpression")) {
            (Ok(wanted), Ok(there)) => same_keys(wanted, there),
            (Err(_), Err(_)) => true,
            _ => false,
        };
    same_filter && unique(wanted) == unique(there)
}

/// `shouldRebuildIndex` then `syncIndexes` : everything but `_id` dropped, the wanted indexes made.
async fn rebuild(
    database: &Store,
    collection: &str,
    spec: &Document,
    wanted: &[&Document],
    existing: &[Document],
) -> Answered<()> {
    let compared: Vec<&Document> =
        spec.get_array("compare").map(|keys| keys.iter().filter_map(Bson::as_document).collect()).unwrap_or_default();
    let keys_there = |keys: &Document| {
        existing.iter().any(|index| index.get_document("key").is_ok_and(|there| same_keys(keys, there)))
    };
    let should = compared.iter().any(|keys| !keys_there(keys)) || (compared.is_empty() && existing.len() > 1);
    if !should {
        return Ok(());
    }
    tracing::info!("🔨 [INDEX] : {collection}");
    if existing.iter().any(|index| index.get_str("name").unwrap_or_default() != "_id_") {
        database.collection::<Document>(collection).drop_indexes().await?;
    }
    for index in wanted {
        create(database, collection, index).await?;
    }
    Ok(())
}

/// The indexes whose names are not there, made one by one; then the ones no longer wanted, dropped.
async fn missing(
    database: &Store,
    collection: &str,
    spec: &Document,
    wanted: &[&Document],
    existing: &[Document],
) -> Answered<()> {
    let named = |name: &str| existing.iter().any(|index| index.get_str("name").unwrap_or_default() == name);
    for index in wanted {
        let name =
            index.get_document("options").ok().and_then(|options| options.get_str("name").ok()).unwrap_or_default();
        if !named(name) {
            create(database, collection, index).await?;
        }
    }
    for dropped in spec.get_array("drops").map(Vec::as_slice).unwrap_or_default().iter().filter_map(Bson::as_str) {
        if named(dropped) {
            database.collection::<Document>(collection).drop_index(dropped).await?;
            tracing::info!("Dropped redundant index '{dropped}' on '{collection}'.");
        }
    }
    Ok(())
}

/// `createIndex(key, options)` : the index with the options the model gives it, as they are.
async fn create(database: &Store, collection: &str, index: &Document) -> Answered<()> {
    let mut made = doc! { "key": index.get_document("key").cloned().unwrap_or_default() };
    if let Ok(options) = index.get_document("options") {
        for (name, value) in options {
            made.insert(name.clone(), value.clone());
        }
    }
    database
        .execute(Operation::CreateIndexes { collection: collection.to_owned(), indexes: vec![made] })
        .await
        .map(|_| ())
}

/// `_.isEqual` of the keys of two indexes : the same fields, each with the same value, in any order.
fn same_keys(wanted: &Document, there: &Document) -> bool {
    wanted.len() == there.len()
        && wanted.iter().all(|(field, value)| {
            there.get(field).is_some_and(|other| {
                match (am_value::js::value::as_number(value), am_value::js::value::as_number(other)) {
                    (Some(left), Some(right)) => left == right,
                    _ => match (value, other) {
                        (Bson::Document(value), Bson::Document(other)) => same_keys(value, other),
                        _ => value == other,
                    },
                }
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the models want, read once for the tests.
    static WANTED: std::sync::LazyLock<Document> = std::sync::LazyLock::new(wanted);

    /// The counter is the one of the process : the tests which count are one test.
    #[tokio::test]
    async fn who_opens_a_long_transaction_waits_while_the_indexes_are_made() {
        let short = Duration::from_millis(120);
        assert!(made(short).await, "nothing is being made");
        let first = Making::new();
        let second = Making::new();
        let started = tokio::time::Instant::now();
        assert!(!made(short).await, "two starts still look at the indexes");
        assert!(started.elapsed() >= short, "waited as long as it may");
        drop(first);
        assert!(!made(short).await, "one of them is still at it");
        // The wait ends as soon as the last one is done, not when the patience is over.
        let waiting = tokio::spawn(made(Duration::from_secs(30)));
        tokio::time::sleep(Duration::from_millis(60)).await;
        drop(second);
        assert!(tokio::time::timeout(Duration::from_secs(5), waiting).await.expect("the wait ended").expect("it ran"));
        assert!(made(Duration::ZERO).await);
    }

    #[test]
    fn the_indexes_are_the_ones_of_the_models() {
        // The models, the recorded changes (`am_recorded_change_runs`), the sessions of the panel (`am_user_sessions`)
        // and the websites (`am_ssr_websites` and `am_ssr_files`).
        assert_eq!(WANTED.len(), 34);
        for name in
            ["am_recorded_change_runs", "am_user_sessions", "am_ssr_websites", "am_ssr_files", "am_deployment_hooks"]
        {
            assert!(WANTED.get_document(name).is_ok(), "{name}");
        }
        let users = WANTED.get_document("am_users").expect("am_users");
        assert_eq!(users.get_str("kind").ok(), Some("rebuild"));
        let indexes = users.get_array("indexes").expect("indexes");
        let first = indexes[0].as_document().expect("an index");
        assert_eq!(first.get_document("key").ok(), Some(&doc! { "email": 1 }));
        assert_eq!(first.get_document("options").ok(), Some(&doc! { "unique": true, "name": "email_users_index_1" }));
        let logs = WANTED.get_document(LOGS).expect("am_logs");
        assert!(in_logs_database(logs));
        assert_eq!(logs.get_str("kind").ok(), Some("missing"));
        assert_eq!(logs.get_array("drops").ok(), Some(&vec![Bson::from("user_createdAt_am_logs_i2")]));
        // The order of the fields of a key is the one of the model.
        let explorer = logs.get_array("indexes").expect("indexes")[1].as_document().expect("an index");
        let fields: Vec<&str> = explorer.get_document("key").expect("key").keys().map(String::as_str).collect();
        assert_eq!(fields, ["user", "createdAt", "_id", "success"]);
    }

    /// Every index on an empty store, then a second start which changes nothing. On the store of the tests
    /// (`testing::test_store` : the embedded one, or the scratch database `AM_TEST_STORE` names, which it drops).
    #[tokio::test]
    async fn every_index_is_made_on_an_empty_database_once() {
        let options = am_internal_db::StoreOptions { create: true, ..am_internal_db::StoreOptions::default() };
        let database =
            Store::open(&crate::testing::test_store("model_indexes"), &options).await.expect("the store of the test");
        database.drop().await.expect("dropped");
        for (collection, spec) in WANTED.iter() {
            make(&database, collection, spec.as_document().expect("a spec")).await;
        }
        let made = |collection: &str| {
            let database = database.clone();
            let collection = collection.to_owned();
            async move { existing_indexes(&database, &collection).await.expect("the indexes") }
        };
        for (collection, spec) in WANTED.iter() {
            let spec = spec.as_document().expect("a spec");
            let there = made(collection).await;
            for index in spec.get_array("indexes").expect("indexes") {
                let index = index.as_document().expect("an index");
                let name = index.get_document("options").expect("options").get_str("name").expect("a name");
                let found = there.iter().find(|there| there.get_str("name").ok() == Some(name));
                assert!(found.is_some(), "{collection} has no {name}");
                assert_eq!(
                    found.and_then(|found| found.get_document("key").ok()),
                    index.get_document("key").ok(),
                    "{collection} {name}"
                );
            }
        }
        // The options too : an index is unique, and holds only some of the documents, as the model says. (An index
        // with the key of the model and another filter is no index of the model : `{ apiCategory: {} }` in the place
        // of `{ apiCategory: 'INSTANCES' }` holds no document, and refuses none.)
        for (collection, spec) in WANTED.iter() {
            let listed = database.collection::<Document>(collection).list_indexes().await.expect("listed");
            let there: Vec<&Document> = listed.iter().collect();
            for index in spec.as_document().and_then(|spec| spec.get_array("indexes").ok()).expect("indexes") {
                let options =
                    index.as_document().and_then(|index| index.get_document("options").ok()).expect("options");
                let name = options.get_str("name").expect("a name");
                let found = there.iter().find(|there| there.get_str("name").ok() == Some(name)).expect("made above");
                assert_eq!(
                    found.get("partialFilterExpression"),
                    options.get("partialFilterExpression"),
                    "the filter of {collection} {name}"
                );
                assert_eq!(
                    found.get_bool("unique").unwrap_or(false),
                    options.get_bool("unique").unwrap_or(false),
                    "{collection} {name} is unique or not"
                );
            }
        }
        // A unique index : a second user with the same address is refused.
        let users = database.collection::<Document>("am_users");
        users.insert_one(doc! { "email": "a@b.c", "apiPath": "a" }).await.expect("the first");
        assert!(users.insert_one(doc! { "email": "a@b.c", "apiPath": "b" }).await.is_err(), "unique email");
        // Again : nothing is dropped (an index of each collection gets a mark which would be lost).
        let marked = database.collection::<Document>("am_events");
        marked.insert_one(doc! { "name": "x", "user": 1, "guid": "g" }).await.expect("a document");
        database
            .execute(Operation::CreateIndexes {
                collection: "am_events".to_owned(),
                indexes: vec![doc! { "key": { "guid": -1 }, "name": "mark" }],
            })
            .await
            .expect("a mark");
        for (collection, spec) in WANTED.iter() {
            make(&database, collection, spec.as_document().expect("a spec")).await;
        }
        assert!(
            made("am_events").await.iter().any(|index| index.get_str("name").ok() == Some("mark")),
            "nothing rebuilt"
        );
        // A key the model wants which is not there : the collection is rebuilt, the mark goes.
        database.collection::<Document>("am_events").drop_index("guid_user_am_event_index_1").await.expect("dropped");
        make(&database, "am_events", WANTED.get_document("am_events").expect("am_events")).await;
        let rebuilt = made("am_events").await;
        assert!(!rebuilt.iter().any(|index| index.get_str("name").ok() == Some("mark")), "rebuilt");
        assert!(rebuilt.iter().any(|index| index.get_str("name").ok() == Some("guid_user_am_event_index_1")));
        // An index of an older edition : the name and the key of the model, a filter which holds no document. It is
        // made anew as the model has it, and nothing else of the collection is touched.
        let events = database.collection::<Document>("am_web_socket_events");
        events.drop_index("wse_instance_apis").await.expect("dropped");
        let mut older = doc! { "name": "wse_instance_apis", "unique": true, "background": true };
        let model = WANTED
            .get_document("am_web_socket_events")
            .and_then(|spec| spec.get_array("indexes"))
            .expect("indexes")
            .iter()
            .filter_map(Bson::as_document)
            .find(|index| {
                index
                    .get_document("options")
                    .is_ok_and(|options| options.get_str("name").ok() == Some("wse_instance_apis"))
            })
            .expect("the index of the model");
        older.insert("key", model.get_document("key").expect("key").clone());
        let mut filter = model
            .get_document("options")
            .and_then(|options| options.get_document("partialFilterExpression"))
            .expect("a filter")
            .clone();
        filter.insert("apiCategory", doc! {});
        older.insert("partialFilterExpression", filter);
        let index = |spec: Document| Operation::CreateIndexes {
            collection: "am_web_socket_events".to_owned(),
            indexes: vec![spec],
        };
        database.execute(index(older)).await.expect("the index of an older edition");
        database.execute(index(doc! { "key": { "guid": -1 }, "name": "mark" })).await.expect("a mark");
        let event = doc! {
            "user": 1, "apiCategory": "INSTANCES", "instanceName": "i", "databaseName": "d", "collectionName": "c",
            "instanceApiName": "a",
        };
        let mut first = event.clone();
        first.insert("guid", "g1");
        events.insert_one(first).await.expect("the first");
        make(&database, "am_web_socket_events", WANTED.get_document("am_web_socket_events").expect("a spec")).await;
        let repaired = made("am_web_socket_events").await;
        let found =
            repaired.iter().find(|index| index.get_str("name").ok() == Some("wse_instance_apis")).expect("there");
        assert_eq!(
            found.get_document("partialFilterExpression").ok(),
            model.get_document("options").and_then(|options| options.get_document("partialFilterExpression")).ok()
        );
        assert!(
            repaired.iter().any(|index| index.get_str("name").ok() == Some("mark")),
            "only that index is made anew"
        );
        let mut second = event;
        second.insert("guid", "g2");
        assert!(events.insert_one(second).await.is_err(), "the same instance API twice is refused");
        database.drop().await.expect("dropped");
        database.close().await;
    }

    #[test]
    fn an_index_holds_the_documents_of_its_model_or_not() {
        let model = doc! { "unique": true, "name": "n", "partialFilterExpression": { "apiCategory": "INSTANCES", "name": { "$exists": true } } };
        // The order of the fields and what else the index has (`background`) say nothing.
        assert!(same_documents(
            &model,
            &doc! { "name": "n", "key": { "a": 1 }, "partialFilterExpression": { "name": { "$exists": true }, "apiCategory": "INSTANCES" }, "unique": true }
        ));
        assert!(!same_documents(
            &model,
            &doc! { "name": "n", "partialFilterExpression": { "apiCategory": {}, "name": { "$exists": true } }, "unique": true }
        ));
        assert!(!same_documents(&model, &doc! { "name": "n", "unique": true }));
        assert!(!same_documents(
            &model,
            &doc! { "name": "n", "partialFilterExpression": { "apiCategory": "INSTANCES", "name": { "$exists": true } } }
        ));
        assert!(same_documents(&doc! { "name": "n" }, &doc! { "name": "n", "key": { "a": 1 } }));
    }

    #[test]
    fn keys_are_compared_as_lodash_compares_them() {
        assert!(same_keys(&doc! { "name": 1, "user": 1 }, &doc! { "user": 1_i64, "name": 1.0 }));
        assert!(!same_keys(&doc! { "name": 1 }, &doc! { "name": -1 }));
        assert!(!same_keys(&doc! { "name": 1 }, &doc! { "name": 1, "user": 1 }));
        assert!(same_keys(&doc! { "text": "text" }, &doc! { "text": "text" }));
    }
}
