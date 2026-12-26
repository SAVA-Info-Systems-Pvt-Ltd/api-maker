//! The embedded store : its file, its threads, its transactions, its tools.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::too_many_lines)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use bson::{Bson, Document, doc};
use futures_util::TryStreamExt as _;

use crate::options::{IndexOptions, ReturnDocument};
use crate::{Error, IndexModel, Kind, Store, StoreOptions};

fn options() -> StoreOptions {
    StoreOptions { create: true, ..StoreOptions::default() }
}

async fn memory() -> Store {
    Store::open("sqlite::memory:", &options()).await.expect("an embedded store")
}

fn url_of(path: &Path) -> String {
    format!("sqlite:{}", path.display())
}

fn backend(store: &Store) -> &super::SqliteBackend {
    match store.backend() {
        crate::Backend::Sqlite(backend) => backend,
        _ => panic!("not an embedded store"),
    }
}

async fn count(store: &Store, collection: &str, filter: Document) -> u64 {
    store.collection::<Document>(collection).count_documents(filter).await.expect("a count")
}

/// Waits until a condition holds, at most `seconds`.
async fn eventually(seconds: u64, mut condition: impl AsyncFnMut() -> bool) -> bool {
    let until = std::time::Instant::now() + Duration::from_secs(seconds);
    while std::time::Instant::now() < until {
        if condition().await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    false
}

#[tokio::test]
async fn a_store_is_made_only_when_a_setting_names_it_and_keeps_its_data() {
    let folder = tempfile::tempdir().expect("a folder");
    let file = folder.path().join("data").join("api_maker.db");
    let url = url_of(&file);
    let refused = Store::open(&url, &StoreOptions::default()).await.expect_err("never a store by surprise");
    assert!(refused.to_string().contains("is not there"), "{refused}");
    assert!(!file.exists());

    let made_by = StoreOptions { made_by: Some("api_maker_be 4.5.0".into()), ..options() };
    let store = Store::open(&url, &made_by).await.expect("made");
    assert_eq!(store.kind(), Kind::Embedded);
    assert_eq!(store.name(), "api_maker", "the name of the file");
    store.collection::<Document>("am_users").insert_one(doc! { "_id": 1, "name": "a" }).await.expect("inserted");
    store
        .collection::<Document>("am_users")
        .create_index(
            IndexModel::builder()
                .keys(doc! { "name": 1 })
                .options(IndexOptions::builder().unique(true).build())
                .build(),
        )
        .await
        .expect("an index");
    let info = store.info().await.expect("information");
    assert_eq!(info.get_str("kind").ok(), Some("embedded"));
    assert_eq!(info.get_i64("format").ok(), Some(super::FORMAT));
    assert_eq!(info.get_str("madeBy").ok(), Some("api_maker_be 4.5.0"));
    assert_eq!(info.get_str("file").ok(), Some(file.display().to_string().as_str()));
    store.close().await;
    assert!(store.ping().await.is_err(), "a closed store answers nothing");

    // Opened again : the same data, the same indexes.
    let store =
        Store::open(&url, &StoreOptions { quick_check: true, ..StoreOptions::default() }).await.expect("opened again");
    let found = store.collection::<Document>("am_users").find_one(doc! { "name": "a" }).await.expect("a read");
    assert_eq!(found, Some(doc! { "_id": 1, "name": "a" }));
    let duplicate =
        store.collection::<Document>("am_users").insert_one(doc! { "_id": 2, "name": "a" }).await.expect_err("unique");
    assert_eq!(
        duplicate.message(),
        "E11000 duplicate key error collection: api_maker.am_users index: name_1 dup key: { name: \"a\" }"
    );
    store.close().await;
}

#[tokio::test]
async fn a_file_which_is_no_store_is_refused() {
    let folder = tempfile::tempdir().expect("a folder");
    let text = folder.path().join("text.db");
    std::fs::write(&text, "not a database at all, but text which is long enough to have a header").expect("written");
    let error = Store::open(&url_of(&text), &options()).await.expect_err("not a database");
    assert!(error.to_string().contains("not a SQLite database"), "{error}");

    let foreign = folder.path().join("foreign.db");
    rusqlite::Connection::open(&foreign).expect("a file").execute_batch("CREATE TABLE things (a)").expect("a table");
    let error = Store::open(&url_of(&foreign), &options()).await.expect_err("foreign");
    assert!(error.to_string().contains("no store of API Maker"), "{error}");

    let newer = folder.path().join("newer.db");
    let store = Store::open(&url_of(&newer), &options()).await.expect("made");
    store.close().await;
    rusqlite::Connection::open(&newer)
        .expect("a file")
        .execute("UPDATE am_store_info SET value = 99 WHERE key = 'format'", [])
        .expect("a newer format");
    let error = Store::open(&url_of(&newer), &options()).await.expect_err("a newer format");
    assert!(error.to_string().contains("has the format 99 : it needs API Maker a newer release or later"), "{error}");
    assert_eq!(super::file_format(&newer).expect("read"), Some(99));
    assert_eq!(super::file_format(&foreign).expect("read"), None);
}

#[tokio::test]
async fn a_store_which_moved_is_refused_unless_asked() {
    let folder = tempfile::tempdir().expect("a folder");
    let file = folder.path().join("api_maker.db");
    let store = Store::open(&url_of(&file), &options()).await.expect("made");
    store.mark_moved(Some("mongodb://admin:secret@server-2:27017/api_maker")).await.expect("marked");
    store.close().await;
    let error = Store::open(&url_of(&file), &StoreOptions::default()).await.expect_err("moved");
    let text = error.to_string();
    assert!(text.contains("moved to mongodb://admin:***@server-2:27017/api_maker"), "{text}");
    assert!(!text.contains("secret"), "never the password");
    let old = Store::open(&url_of(&file), &StoreOptions { ignore_moved: true, ..StoreOptions::default() })
        .await
        .expect("read anyway");
    old.mark_moved(None).await.expect("unmarked");
    old.close().await;
    Store::open(&url_of(&file), &StoreOptions::default()).await.expect("opened").close().await;
}

#[tokio::test]
async fn a_temporary_store_leaves_no_file() {
    let store = memory().await;
    let file = store.file().expect("a file").to_path_buf();
    store.collection::<Document>("c").insert_one(doc! { "a": 1 }).await.expect("inserted");
    assert!(file.exists());
    store.close().await;
    assert!(!file.exists(), "removed at the close");

    let store = memory().await;
    let file = store.file().expect("a file").to_path_buf();
    store.collection::<Document>("c").insert_one(doc! { "a": 1 }).await.expect("inserted");
    let left = || {
        let named = |suffix: &&str| Path::new(&format!("{}{suffix}", file.display())).exists();
        ["", "-wal", "-shm"].into_iter().filter(named).collect::<Vec<_>>()
    };
    assert_eq!(left(), ["", "-wal", "-shm"]);
    drop(store);
    // At once : a process which ends right after leaves nothing. (Windows removes a file once nothing has it open.)
    if cfg!(unix) {
        assert_eq!(left(), Vec::<&str>::new(), "removed when the store is dropped");
    }
    assert!(eventually(5, async || left().is_empty()).await, "removed when the store is dropped");
    // Its threads close their connections after that : they make no file again.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(left(), Vec::<&str>::new());
}

#[tokio::test]
async fn documents_keep_every_type_and_their_bytes() {
    let store = memory().await;
    let document = doc! {
        "_id": bson::oid::ObjectId::new(),
        "double": -0.0_f64,
        "nan": f64::NAN,
        "string": "é ✓ \u{0}",
        "doc": { "z": 1, "a": 2 },
        "list": [1, "two", { "three": 3 }],
        "binary": bson::Binary { subtype: bson::spec::BinarySubtype::Generic, bytes: vec![0, 1, 2] },
        "uuid": bson::Binary { subtype: bson::spec::BinarySubtype::Uuid, bytes: vec![7; 16] },
        "bool": true,
        "date": bson::DateTime::from_millis(-1),
        "null": null,
        "regex": bson::Regex { pattern: "^a".try_into().expect("a pattern"), options: "i".try_into().expect("options") },
        "code": Bson::JavaScriptCode("x".into()),
        "int32": 1_i32,
        "timestamp": bson::Timestamp { time: 1, increment: 2 },
        "int64": i64::MAX,
        "decimal": "1.50".parse::<bson::Decimal128>().expect("a decimal"),
        "min": Bson::MinKey,
        "max": Bson::MaxKey,
    };
    let c = store.collection::<Document>("types");
    c.insert_one(&document).await.expect("inserted");
    let found = c.find_one(doc! {}).await.expect("read").expect("found");
    assert_eq!(found.to_vec().expect("bytes"), document.to_vec().expect("bytes"), "the same bytes");
    store.close().await;
}

#[tokio::test]
async fn the_natural_order_is_the_order_of_the_inserts() {
    let store = memory().await;
    let c = store.collection::<Document>("order");
    c.insert_many([doc! { "_id": 3 }, doc! { "_id": 1 }, doc! { "_id": 2 }]).await.expect("inserted");
    c.update_one(doc! { "_id": 3 }, doc! { "$set": { "changed": true } }).await.expect("updated");
    c.delete_one(doc! { "_id": 1 }).await.expect("deleted");
    c.insert_one(doc! { "_id": 1 }).await.expect("inserted again");
    let ids: Vec<Bson> = c
        .find(doc! {})
        .await
        .expect("a cursor")
        .try_collect::<Vec<_>>()
        .await
        .expect("read")
        .into_iter()
        .map(|document| document.get("_id").cloned().unwrap_or(Bson::Null))
        .collect();
    assert_eq!(
        ids,
        vec![Bson::Int32(3), Bson::Int32(2), Bson::Int32(1)],
        "an update keeps the place ; a new insert goes last"
    );
    let backwards: Vec<Document> =
        c.find(doc! {}).sort(doc! { "$natural": -1 }).await.expect("a cursor").try_collect().await.expect("read");
    assert_eq!(backwards.first().and_then(|document| document.get("_id")), Some(&Bson::Int32(1)));
    store.close().await;
}

#[tokio::test]
async fn expired_documents_are_removed() {
    let store =
        Store::open("sqlite::memory:", &StoreOptions { ttl_period: Some(Duration::from_millis(100)), ..options() })
            .await
            .expect("a store");
    let c = store.collection::<Document>("am_sessions");
    c.create_index(
        IndexModel::builder()
            .keys(doc! { "expireAt": 1 })
            .options(IndexOptions::builder().expire_after(Duration::from_secs(0)).build())
            .build(),
    )
    .await
    .expect("a TTL index");
    let hour = 3_600_000;
    let now = bson::DateTime::now().timestamp_millis();
    c.insert_many([
        doc! { "_id": "past", "expireAt": bson::DateTime::from_millis(now - hour) },
        doc! { "_id": "future", "expireAt": bson::DateTime::from_millis(now + hour) },
        doc! { "_id": "none" },
        doc! { "_id": "text", "expireAt": "yesterday" },
        doc! { "_id": "list", "expireAt": [bson::DateTime::from_millis(now + hour), bson::DateTime::from_millis(now - hour)] },
    ])
    .await
    .expect("inserted");
    assert!(
        eventually(5, async || count(&store, "am_sessions", doc! {}).await == 3).await,
        "removed by the store itself"
    );
    let left: Vec<Document> = c
        .find(doc! {})
        .sort(doc! { "_id": 1 })
        .projection(doc! { "_id": 1 })
        .await
        .expect("a cursor")
        .try_collect()
        .await
        .expect("read");
    assert_eq!(left, vec![doc! { "_id": "future" }, doc! { "_id": "none" }, doc! { "_id": "text" }]);

    // A TTL index with seconds : an hour after the date.
    let logs = store.collection::<Document>("am_logs");
    logs.create_index(
        IndexModel::builder()
            .keys(doc! { "createdAt": -1 })
            .options(IndexOptions::builder().expire_after(Duration::from_secs(3_600)).build())
            .build(),
    )
    .await
    .expect("a TTL index");
    logs.insert_many([
        doc! { "_id": 1, "createdAt": bson::DateTime::from_millis(now - hour / 2) },
        doc! { "_id": 2, "createdAt": bson::DateTime::from_millis(now - 2 * hour) },
    ])
    .await
    .expect("inserted");
    store.expire_now().await.expect("expired");
    let ids: Vec<Document> =
        logs.find(doc! {}).projection(doc! { "_id": 1 }).await.expect("a cursor").try_collect().await.expect("read");
    assert_eq!(ids, vec![doc! { "_id": 1 }]);
    store.close().await;
}

#[tokio::test]
async fn many_expired_documents_are_removed_in_batches() {
    let store = memory().await;
    let c = store.collection::<Document>("many");
    c.create_index(
        IndexModel::builder()
            .keys(doc! { "expireAt": 1 })
            .options(IndexOptions::builder().expire_after(Duration::from_secs(0)).build())
            .build(),
    )
    .await
    .expect("a TTL index");
    let past = bson::DateTime::from_millis(bson::DateTime::now().timestamp_millis() - 1_000);
    c.insert_many((0..2_500).map(|n| doc! { "_id": n, "expireAt": past })).await.expect("inserted");
    assert_eq!(store.expire_now().await.expect("expired"), 2_500);
    assert_eq!(count(&store, "many", doc! {}).await, 0);
    assert!(store.check().await.expect("checked").problems.is_empty());
    store.close().await;
}

#[tokio::test]
async fn a_read_stops_at_its_deadline() {
    let store = memory().await;
    let c = store.collection::<Document>("slow");
    c.insert_many((0..5_000).map(|n| doc! { "n": n, "text": format!("line {n} of a long text") }))
        .await
        .expect("inserted");
    let error = c
        .find(doc! { "text": { "$regex": "z$" } })
        .max_time(Duration::from_nanos(1))
        .await
        .expect_err("past its deadline");
    assert_eq!(error.code(), Some(50), "{error}");
    let error = c
        .aggregate([doc! { "$match": { "text": { "$regex": "z$" } } }])
        .max_time(Duration::from_nanos(1))
        .await
        .expect_err("past its deadline");
    assert_eq!(error.code(), Some(50), "{error}");
    // Without a deadline : the whole answer.
    assert_eq!(count(&store, "slow", doc! { "text": { "$regex": "9 of" } }).await, 500);
    store.close().await;
}

#[tokio::test]
async fn a_transaction_holds_the_writer_while_reads_go_on() {
    let store = memory().await;
    store.collection::<Document>("t").insert_one(doc! { "_id": 0 }).await.expect("made");
    let transaction = store.start_transaction().await.expect("a transaction");
    let (inserted, _) =
        crate::scoped(&transaction, store.collection::<Document>("t").insert_one(doc! { "_id": 1 })).await;
    inserted.expect("inserted in the transaction");
    // Another task : its write waits, its read does not (and sees the data before the transaction).
    let writer = {
        let store = store.clone();
        tokio::spawn(async move { store.collection::<Document>("t").insert_one(doc! { "_id": 2 }).await })
    };
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(!writer.is_finished(), "a write waits for the transaction");
    assert_eq!(count(&store, "t", doc! {}).await, 1, "a read sees the snapshot before the transaction");
    transaction.commit().await.expect("committed");
    writer.await.expect("a task").expect("written after the commit");
    assert_eq!(count(&store, "t", doc! {}).await, 3);
    store.close().await;
}

#[tokio::test]
async fn a_transaction_dropped_or_cancelled_is_rolled_back() {
    let store = memory().await;
    store.collection::<Document>("t").insert_one(doc! { "_id": 0 }).await.expect("made");
    {
        let transaction = store.start_transaction().await.expect("a transaction");
        let (inserted, _) =
            crate::scoped(&transaction, store.collection::<Document>("t").insert_one(doc! { "_id": 1 })).await;
        inserted.expect("inserted");
    }
    tokio::time::timeout(Duration::from_secs(5), store.collection::<Document>("t").insert_one(doc! { "_id": 2 }))
        .await
        .expect("the writer is free again")
        .expect("inserted");
    assert_eq!(count(&store, "t", doc! { "_id": 1 }).await, 0, "the dropped transaction stored nothing");

    // A task cancelled while its transaction is open.
    let (started, opened) = tokio::sync::oneshot::channel();
    let task = {
        let store = store.clone();
        tokio::spawn(async move {
            let transaction = store.start_transaction().await.expect("a transaction");
            let (inserted, _) =
                crate::scoped(&transaction, store.collection::<Document>("t").insert_one(doc! { "_id": 3 })).await;
            inserted.expect("inserted");
            let _ = started.send(());
            std::future::pending::<()>().await;
            drop(transaction);
        })
    };
    opened.await.expect("the transaction is open");
    task.abort();
    let _ = task.await;
    tokio::time::timeout(Duration::from_secs(5), store.collection::<Document>("t").insert_one(doc! { "_id": 4 }))
        .await
        .expect("the writer is free again")
        .expect("inserted");
    assert_eq!(count(&store, "t", doc! { "_id": 3 }).await, 0, "the cancelled transaction stored nothing");
    store.close().await;
}

#[tokio::test]
async fn a_transaction_open_too_long_is_ended() {
    let store = Store::open(
        "sqlite::memory:",
        &StoreOptions { longest_transaction: Some(Duration::from_millis(200)), ..options() },
    )
    .await
    .expect("a store");
    store.collection::<Document>("t").insert_one(doc! { "_id": 0 }).await.expect("made");
    let transaction = store.start_transaction().await.expect("a transaction");
    let (inserted, _) =
        crate::scoped(&transaction, store.collection::<Document>("t").insert_one(doc! { "_id": 1 })).await;
    inserted.expect("inserted");
    tokio::time::sleep(Duration::from_millis(500)).await;
    // Others write again.
    store.collection::<Document>("t").insert_one(doc! { "_id": 2 }).await.expect("the writer was given back");
    let (late, passing) =
        crate::scoped(&transaction, store.collection::<Document>("t").insert_one(doc! { "_id": 3 })).await;
    let late = late.expect_err("the transaction is over");
    assert_eq!(late.code(), Some(251));
    assert!(passing, "the work can be done again in a new transaction");
    let error = transaction.commit().await.expect_err("ended");
    assert_eq!(error.code(), Some(251));
    assert!(error.message().contains("stayed open longer than"), "{error}");
    let ids: Vec<Document> =
        store.collection::<Document>("t").find(doc! {}).await.expect("a cursor").try_collect().await.expect("read");
    assert_eq!(ids, vec![doc! { "_id": 0 }, doc! { "_id": 2 }]);
    store.close().await;
}

#[tokio::test]
async fn an_error_in_a_transaction_refuses_what_follows() {
    let store = memory().await;
    let c = store.collection::<Document>("t");
    c.insert_one(doc! { "_id": 1 }).await.expect("made");
    let transaction = store.start_transaction().await.expect("a transaction");
    let (answers, passing) = crate::scoped(&transaction, async {
        let first = c.insert_one(doc! { "_id": 2 }).await.map(|_| ());
        let duplicate = c.insert_one(doc! { "_id": 1 }).await.map(|_| ());
        let read = c.find_one(doc! {}).await.map(|_| ());
        (first, duplicate, read)
    })
    .await;
    assert!(answers.0.is_ok());
    assert!(answers.1.as_ref().is_err_and(Error::is_duplicate_key));
    let read = answers.2.expect_err("refused after the error");
    assert_eq!(read.code(), Some(251));
    assert!(read.is_transient());
    assert!(passing);
    transaction.abort().await.expect("ended");
    assert_eq!(count(&store, "t", doc! {}).await, 1, "nothing of the transaction");
    // The store goes on.
    store.transaction(|| async { c.insert_one(doc! { "_id": 5 }).await.map(|_| ()) }).await.expect("a new transaction");
    assert_eq!(count(&store, "t", doc! {}).await, 2);
    store.close().await;
}

#[tokio::test]
async fn many_tasks_write_at_once() {
    let store = memory().await;
    let counter = store.collection::<Document>("counter");
    counter.insert_one(doc! { "_id": "c", "n": 0 }).await.expect("made");
    let mut tasks = Vec::new();
    for task in 0..20 {
        let store = store.clone();
        tasks.push(tokio::spawn(async move {
            for n in 0..25 {
                store
                    .collection::<Document>("items")
                    .insert_one(doc! { "task": task, "n": n })
                    .await
                    .expect("inserted");
                store
                    .collection::<Document>("counter")
                    .update_one(doc! { "_id": "c" }, doc! { "$inc": { "n": 1 } })
                    .await
                    .expect("counted");
                if n % 5 == 0 {
                    // A transaction among the plain writes.
                    store
                        .transaction(|| {
                            let store = store.clone();
                            async move {
                                store.collection::<Document>("pairs").insert_one(doc! { "task": task, "n": n }).await?;
                                store
                                    .collection::<Document>("pairs")
                                    .insert_one(doc! { "task": task, "n": n, "second": true })
                                    .await?;
                                Ok(())
                            }
                        })
                        .await
                        .expect("a transaction");
                }
            }
        }));
    }
    for task in tasks {
        task.await.expect("a task");
    }
    assert_eq!(count(&store, "items", doc! {}).await, 500);
    assert_eq!(count(&store, "pairs", doc! {}).await, 200);
    let n = counter.find_one(doc! {}).await.expect("read").expect("found");
    assert_eq!(n.get_i32("n").ok(), Some(500));
    store.close().await;
}

#[tokio::test]
async fn find_one_and_update_is_one_step_for_every_task() {
    let store = memory().await;
    let c = store.collection::<Document>("seq");
    c.insert_one(doc! { "_id": "s", "n": 0 }).await.expect("made");
    let mut tasks = Vec::new();
    for _ in 0..10 {
        let c = c.clone();
        tasks.push(tokio::spawn(async move {
            let mut seen = Vec::new();
            for _ in 0..20 {
                let after = c
                    .find_one_and_update(doc! { "_id": "s" }, doc! { "$inc": { "n": 1 } })
                    .return_document(ReturnDocument::After)
                    .await
                    .expect("updated")
                    .expect("found");
                seen.push(after.get_i32("n").expect("a number"));
            }
            seen
        }));
    }
    let mut all = Vec::new();
    for task in tasks {
        all.extend(task.await.expect("a task"));
    }
    all.sort_unstable();
    assert_eq!(all, (1..=200).collect::<Vec<_>>(), "every number once");
    store.close().await;
}

#[tokio::test]
async fn a_backup_is_one_file_which_opens_as_the_store() {
    let folder = tempfile::tempdir().expect("a folder");
    let store = Store::open(&url_of(&folder.path().join("api_maker.db")), &options()).await.expect("made");
    let c = store.collection::<Document>("am_items");
    c.create_index(IndexModel::builder().keys(doc! { "tags": 1 }).build()).await.expect("an index");
    c.insert_many((0..300).map(|n| doc! { "n": n, "tags": [n % 3, n % 5] })).await.expect("inserted");
    let target: PathBuf = folder.path().join("backups").join("copy.db");
    let backup = store.backup(&target).await.expect("a backup");
    assert_eq!(backup.file, target);
    assert_eq!(super::hash_file(&target).expect("hashed"), (backup.bytes, backup.sha256.clone()));
    assert!(store.backup(&target).await.is_err(), "never over a file");
    assert!(!PathBuf::from(format!("{}-wal", target.display())).exists(), "one file");

    let copy = Store::open(&url_of(&target), &StoreOptions::default()).await.expect("the copy opens");
    assert_eq!(count(&copy, "am_items", doc! { "tags": 4 }).await, 60);
    assert!(copy.check().await.expect("checked").problems.is_empty());
    copy.close().await;

    // Compacted after many deletes.
    c.delete_many(doc! { "n": { "$gte": 10 } }).await.expect("deleted");
    let (before, after) = store.compact().await.expect("compacted");
    assert!(after <= before, "{after} <= {before}");
    assert_eq!(count(&store, "am_items", doc! {}).await, 10);
    store.close().await;
}

#[tokio::test]
async fn the_check_finds_keys_which_do_not_match_their_documents() {
    let folder = tempfile::tempdir().expect("a folder");
    let file = folder.path().join("api_maker.db");
    let store = Store::open(&url_of(&file), &options()).await.expect("made");
    let c = store.collection::<Document>("am_items");
    c.create_index(IndexModel::builder().keys(doc! { "name": 1 }).build()).await.expect("an index");
    c.insert_many((0..20).map(|n| doc! { "_id": n, "name": format!("n{n}") })).await.expect("inserted");
    let checked = store.check().await.expect("checked");
    assert_eq!((checked.collections, checked.documents, checked.keys), (1, 20, 20));
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    store.close().await;

    // A key lost, a key of no document.
    let raw = rusqlite::Connection::open(&file).expect("the file");
    raw.execute("DELETE FROM \"am_items$ix\" WHERE seq = (SELECT min(seq) FROM \"am_items$ix\")", [])
        .expect("a key removed");
    raw.execute("INSERT INTO \"am_items$ix\" (ix, key, seq) VALUES (1, x'00', 999)", []).expect("a key added");
    drop(raw);
    let store = Store::open(&url_of(&file), &StoreOptions::default()).await.expect("opened");
    let checked = store.check().await.expect("checked");
    assert_eq!(checked.problems.len(), 2, "{:?}", checked.problems);
    assert!(checked.problems[0].contains("misses the key"), "{:?}", checked.problems);
    assert!(checked.problems[1].contains("1 keys of no document"), "{:?}", checked.problems);
    store.close().await;
}

#[tokio::test]
async fn the_tools_of_the_embedded_store_refuse_other_stores() {
    let store = memory().await;
    assert!(store.file().is_some());
    let mongo = Store::from_mongo(
        mongodb::Client::with_uri_str("mongodb://127.0.0.1:1/x").await.expect("a client").database("x"),
    );
    assert!(mongo.check().await.is_err());
    assert!(mongo.backup(Path::new("/nowhere")).await.is_err());
    assert_eq!(mongo.expire_now().await.expect("nothing"), 0);
    assert!(mongo.file().is_none());
    store.close().await;
}

#[test]
fn the_format_is_upgraded_after_a_copy_and_all_or_nothing() {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime");
    let folder = tempfile::tempdir().expect("a folder");
    let file = folder.path().join("api_maker.db");
    runtime.block_on(async {
        let store = Store::open(&url_of(&file), &options()).await.expect("made");
        store.collection::<Document>("c").insert_one(doc! { "_id": 1 }).await.expect("inserted");
        store.close().await;
    });
    fn adds_a_table(connection: &rusqlite::Connection) -> crate::Result<()> {
        connection.execute_batch("CREATE TABLE am_store_extra (a)").map_err(super::sql_error)
    }
    fn fails(_connection: &rusqlite::Connection) -> crate::Result<()> {
        Err(Error::store("a step which fails"))
    }
    let format = |connection: &rusqlite::Connection| super::schema::info_value(connection, "format").expect("read");
    let mut connection = rusqlite::Connection::open(&file).expect("the file");
    // A step which fails : nothing changes.
    let steps: &[(i64, super::Step)] = &[(1, adds_a_table), (2, fails)];
    let error = super::migrate(&mut connection, &file, 1, 3, steps, false).expect_err("a failed step");
    assert!(error.to_string().contains("a step which fails"));
    assert_eq!(format(&connection), Some(rusqlite::types::Value::Integer(1)));
    let tables: i64 = connection
        .query_row("SELECT count(*) FROM sqlite_schema WHERE name = 'am_store_extra'", [], |row| row.get(0))
        .expect("read");
    assert_eq!(tables, 0, "the first step was undone too");
    // No step for a format : refused before anything.
    assert!(super::migrate(&mut connection, &file, 1, 3, &[(1, adds_a_table)], false).is_err());
    // Upgraded, after a copy of the file.
    let copy =
        super::migrate(&mut connection, &file, 1, 2, &[(1, adds_a_table)], true).expect("upgraded").expect("a copy");
    assert_eq!(format(&connection), Some(rusqlite::types::Value::Integer(2)));
    let copied = rusqlite::Connection::open(&copy).expect("the copy");
    assert_eq!(format(&copied), Some(rusqlite::types::Value::Integer(1)), "the copy is the way back");
    let documents: i64 = copied.query_row("SELECT count(*) FROM c", [], |row| row.get(0)).expect("read");
    assert_eq!(documents, 1);
}

#[tokio::test]
async fn a_panic_of_a_job_is_an_error_and_the_store_lives_on() {
    let store = memory().await;
    let backend = backend(&store);
    let error = super::on_thread(&backend.shared.writer, |_conn| -> crate::Result<()> { panic!("a bug") })
        .await
        .expect_err("a panic");
    assert!(error.to_string().contains("a bug"), "{error}");
    store.collection::<Document>("c").insert_one(doc! { "a": 1 }).await.expect("the writer lives on");
    assert_eq!(count(&store, "c", doc! {}).await, 1);
    store.close().await;
}

#[tokio::test]
async fn the_logs_file_is_relaxed_and_the_main_file_is_not() {
    let read = |store: Store| async move {
        let backend = backend(&store).clone();
        let level = super::on_thread(&backend.shared.writer, |conn| {
            conn.sql.query_row("PRAGMA synchronous", [], |row| row.get::<_, i64>(0)).map_err(super::sql_error)
        })
        .await
        .expect("read");
        store.close().await;
        level
    };
    let folder = tempfile::tempdir().expect("a folder");
    let main = Store::open(&url_of(&folder.path().join("api_maker.db")), &options()).await.expect("made");
    let logs = Store::open(
        &url_of(&folder.path().join("api_maker_logs.db")),
        &StoreOptions { relaxed_sync: true, ..options() },
    )
    .await
    .expect("made");
    assert_eq!(read(main).await, 2, "FULL");
    assert_eq!(read(logs).await, 1, "NORMAL");
}

#[tokio::test]
async fn a_large_read_goes_in_batches_while_writes_go_on() {
    let store = memory().await;
    let c = store.collection::<Document>("big");
    c.insert_many((0..2_500).map(|n| doc! { "n": n })).await.expect("inserted");
    let mut cursor = c.find(doc! {}).await.expect("a cursor");
    let mut read = 0;
    while let Some(document) = cursor.try_next().await.expect("a document") {
        assert_eq!(document.get_i32("n").ok(), Some(read));
        read += 1;
        if read == 10 {
            // A write between two batches : new documents come at the end.
            c.insert_one(doc! { "n": 2_500 }).await.expect("inserted");
            c.delete_one(doc! { "n": 2_000 }).await.expect("deleted");
        }
        if read == 2_000 {
            read += 1;
        }
    }
    assert_eq!(read, 2_501);
    store.close().await;
}

/// Reads which find more reads waiting than readers start readers (as many as the options say at the most), and the
/// readers which have nothing to do end, but the last one : an idle store keeps one, and reads on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_readers_grow_with_the_reads_and_end_when_idle_but_the_last() {
    let idle = Duration::from_millis(300);
    let options = StoreOptions { readers: Some(3), idle: Some(idle), ..options() };
    let store = Store::open("sqlite::memory:", &options).await.expect("made");
    store.collection::<Document>("c").insert_one(doc! { "_id": 1 }).await.expect("inserted");
    let backend = backend(&store).clone();
    assert_eq!(backend.shared.readers.alive(), 1, "one reader at the start");
    for round in 0..2 {
        // Six reads at once, which each hold their reader a moment : three readers, never more.
        let reads: Vec<_> = (0..6)
            .map(|_| {
                let backend = backend.clone();
                tokio::spawn(async move {
                    backend
                        .on_reader(true, |conn| {
                            std::thread::sleep(Duration::from_millis(250));
                            let found: i64 = conn
                                .sql
                                .query_row("SELECT count(*) FROM c", [], |row| row.get(0))
                                .map_err(super::sql_error)?;
                            Ok(found)
                        })
                        .await
                })
            })
            .collect();
        let mut most = 0;
        let watched = std::time::Instant::now();
        while watched.elapsed() < Duration::from_millis(400) {
            most = most.max(backend.shared.readers.alive());
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        for read in reads {
            assert_eq!(read.await.expect("joined").expect("read"), 1);
        }
        assert_eq!(most, 3, "round {round} : as many readers as the options allow");
        // Nothing to read : the readers end, one each idle time, but the last.
        let ended = eventually(10, async || backend.shared.readers.alive() == 1).await;
        assert!(ended, "round {round} : {} readers left", backend.shared.readers.alive());
        tokio::time::sleep(idle * 3).await;
        assert_eq!(backend.shared.readers.alive(), 1, "the last reader stays");
        assert_eq!(count(&store, "c", doc! {}).await, 1, "and reads");
    }
    // A store with readers which ended closes at once.
    tokio::time::timeout(Duration::from_secs(10), store.close()).await.expect("closed");
}

/// Every connection of a store reads the catalog of a version in one copy, the writer outside a transaction too, and a
/// collection made in a transaction which is undone never reaches the copy they share.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_connections_share_one_catalog_and_never_one_which_was_not_committed() {
    let store = Store::open("sqlite::memory:", &StoreOptions { readers: Some(2), ..options() }).await.expect("made");
    let c = store.collection::<Document>("c");
    c.insert_one(doc! { "_id": 1 }).await.expect("inserted");
    let backend = backend(&store).clone();
    let read_catalog = |backend: super::SqliteBackend| async move {
        backend
            .on_reader(true, |conn| {
                std::thread::sleep(Duration::from_millis(150));
                conn.catalog()
            })
            .await
            .expect("the catalog")
    };
    let (first, second) = tokio::join!(read_catalog(backend.clone()), read_catalog(backend.clone()));
    assert_eq!(backend.shared.readers.alive(), 2, "two readers read");
    assert!(std::sync::Arc::ptr_eq(&first, &second), "one copy for both readers");
    let writer = backend.on_writer(|conn| conn.catalog()).await.expect("the catalog");
    assert!(std::sync::Arc::ptr_eq(&first, &writer), "and for the writer");
    // A collection made in a transaction which is undone.
    let transaction = store.start_transaction().await.expect("a transaction");
    let made = crate::scoped(&transaction, async {
        store.collection::<Document>("undone").insert_one(doc! { "_id": 1 }).await.map(|_| ())
    })
    .await;
    assert!(made.0.is_ok());
    transaction.abort().await.expect("undone");
    for catalog in [read_catalog(backend.clone()).await, backend.on_writer(|conn| conn.catalog()).await.expect("read")]
    {
        assert!(catalog.collections.contains_key("c"));
        assert!(!catalog.collections.contains_key("undone"), "{:?}", catalog.collections.keys());
    }
    // A collection made and committed : every connection reads it, in one copy again.
    store.collection::<Document>("kept").insert_one(doc! { "_id": 1 }).await.expect("inserted");
    let (first, second) = tokio::join!(read_catalog(backend.clone()), read_catalog(backend.clone()));
    assert!(first.collections.contains_key("kept") && second.collections.contains_key("kept"));
    assert!(std::sync::Arc::ptr_eq(&first, &second));
    assert_eq!(store.collection::<Document>("undone").count_documents(doc! {}).await.expect("a count"), 0);
    store.close().await;
}

/// The writer and the last reader give back the memory of their connections when they have nothing to do : their
/// caches are empty, and they read on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_connections_with_nothing_to_do_give_back_their_caches() {
    let folder = tempfile::tempdir().expect("a folder");
    let idle = Duration::from_millis(200);
    let options = StoreOptions { readers: Some(1), idle: Some(idle), ..options() };
    let store = Store::open(&url_of(&folder.path().join("api_maker.db")), &options).await.expect("made");
    let c = store.collection::<Document>("c");
    c.insert_many((0..3_000).map(|n| doc! { "n": n, "text": "some words to fill the pages of the file" }))
        .await
        .expect("inserted");
    assert_eq!(count(&store, "c", doc! { "n": { "$gte": 0 } }).await, 3_000);
    let backend = backend(&store).clone();
    let cache_of = |conn: &mut super::Conn| -> crate::Result<i64> { Ok(cache_bytes(&conn.sql)) };
    let busy_reader = backend.on_reader(false, cache_of).await.expect("read");
    let busy_writer = backend.on_writer(cache_of).await.expect("read");
    assert!(
        busy_reader > 100_000 && busy_writer > 100_000,
        "the caches after the reads : {busy_reader}, {busy_writer}"
    );
    tokio::time::sleep(idle * 4).await;
    // The job which reads the cache is the first after the rest : nothing was read into it yet.
    let rested_reader = backend.on_reader(false, cache_of).await.expect("read");
    let rested_writer = backend.on_writer(cache_of).await.expect("read");
    assert!(rested_reader < busy_reader / 4, "{rested_reader} of {busy_reader}");
    assert!(rested_writer < busy_writer / 4, "{rested_writer} of {busy_writer}");
    assert_eq!(count(&store, "c", doc! { "n": { "$gte": 0 } }).await, 3_000, "and the store reads on");
    store.close().await;
}

/// The bytes of the pages a connection keeps in its cache, as SQLite counts them (`SQLITE_DBSTATUS_CACHE_USED`).
#[allow(unsafe_code, reason = "a count SQLite gives only through a function of C")]
fn cache_bytes(connection: &rusqlite::Connection) -> i64 {
    let (mut now, mut most) = (0, 0);
    // SAFETY: the handle of a connection which stays open for the whole call, and two numbers for SQLite to write.
    let done = unsafe {
        rusqlite::ffi::sqlite3_db_status(
            connection.handle(),
            rusqlite::ffi::SQLITE_DBSTATUS_CACHE_USED,
            &raw mut now,
            &raw mut most,
            0,
        )
    };
    assert_eq!(done, rusqlite::ffi::SQLITE_OK);
    i64::from(now)
}

/// The writer reads the catalog inside its transactions, where it keeps what it read to itself : once a reader shares
/// a copy of that version, the writer takes it at its next operation, and the store holds one copy.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_writer_takes_the_shared_catalog_after_its_writes() {
    let store = Store::open("sqlite::memory:", &StoreOptions { readers: Some(1), ..options() }).await.expect("made");
    let c = store.collection::<Document>("c");
    // Writes which make the collection and read the catalog in their transactions.
    c.insert_one(doc! { "_id": 1 }).await.expect("inserted");
    c.insert_one(doc! { "_id": 2 }).await.expect("inserted");
    let backend = backend(&store).clone();
    let read = backend.on_reader(true, |conn| conn.catalog()).await.expect("the catalog");
    // Another write : the writer reads the catalog again, in a transaction.
    c.insert_one(doc! { "_id": 3 }).await.expect("inserted");
    let written = backend
        .on_writer(|conn| {
            let catalog = conn.catalog()?;
            Ok(catalog)
        })
        .await
        .expect("the catalog");
    assert!(std::sync::Arc::ptr_eq(&read, &written), "one copy for the reader and the writer");
    // The copy of the store, the reader, the writer, and the two taken here : nothing else holds it.
    assert_eq!(std::sync::Arc::strong_count(&read), 5);
    store.close().await;
}

/// Readers which can not connect (the file can not be opened any more) are no readers : the reader which is there
/// reads everything, and stays when it has nothing to do.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_reader_which_can_not_connect_never_leaves_the_store_without_one() {
    use std::os::unix::fs::PermissionsExt as _;

    let folder = tempfile::tempdir().expect("a folder");
    let file = folder.path().join("api_maker.db");
    let idle = Duration::from_millis(200);
    let options = StoreOptions { readers: Some(3), idle: Some(idle), ..options() };
    let store = Store::open(&url_of(&file), &options).await.expect("made");
    store.collection::<Document>("c").insert_one(doc! { "_id": 1 }).await.expect("inserted");
    let backend = backend(&store).clone();
    // Nothing can open the file any more : the connections there keep it.
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).expect("no permissions");
    let reads: Vec<_> = (0..6)
        .map(|_| {
            let backend = backend.clone();
            tokio::spawn(async move {
                backend
                    .on_reader(true, |conn| {
                        std::thread::sleep(Duration::from_millis(50));
                        conn.sql
                            .query_row("SELECT count(*) FROM c", [], |row| row.get::<_, i64>(0))
                            .map_err(super::sql_error)
                    })
                    .await
            })
        })
        .collect();
    for read in reads {
        assert_eq!(read.await.expect("joined").expect("read by the reader there"), 1);
    }
    assert_eq!(backend.shared.readers.alive(), 1);
    tokio::time::sleep(idle * 4).await;
    assert_eq!(backend.shared.readers.alive(), 1, "the last reader stays");
    assert_eq!(count(&store, "c", doc! {}).await, 1);
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).expect("permissions again");
    store.close().await;
}
