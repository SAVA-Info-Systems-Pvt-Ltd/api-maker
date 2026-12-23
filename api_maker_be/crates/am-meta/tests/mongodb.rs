//! The cache of the store against a real store : an embedded one by default, the MongoDB `AM_TEST_STORE` names
//! otherwise (a scratch database, which the tests drop).
//!
//!   AM_TEST_STORE='mongodb://user:pass@127.0.0.1:27017/am_meta_test?authSource=admin' cargo test -p am-meta

#![expect(clippy::expect_used, reason = "test helpers state what they expect, like the tests themselves")]

use std::sync::Arc;

use am_meta::{Is, MetaStore};
use bson::{Document, doc};

/// The store of the tests : the MongoDB `AM_TEST_STORE` names, else an embedded one of the test's own.
fn test_store() -> String {
    std::env::var("AM_TEST_STORE")
        .ok()
        .filter(|store| store.starts_with("mongodb"))
        .unwrap_or_else(|| "sqlite::memory:".to_owned())
}

async fn connect() -> MetaStore {
    let options = am_internal_db::StoreOptions { create: true, ..am_internal_db::StoreOptions::default() };
    MetaStore::connect(&test_store(), &options).await.expect("a valid store URL")
}

/// A store on a fresh collection of the scratch database. Always `Some` : the `Option` stays from when a store needed
/// a server.
async fn store(collection: &str) -> Option<MetaStore> {
    let store = connect().await;
    store.database().collection::<Document>(collection).drop().await.expect("the collection drops");
    Some(store)
}

#[tokio::test]
async fn reads_are_cached_until_the_collection_is_invalidated() {
    let collection = "am_users";
    let Some(store) = store(collection).await else { return };
    let users = store.database().collection::<Document>(collection);
    users.insert_one(doc! { "apiPath": "test", "active": true, "name": "first" }).await.expect("insert");

    let filter = doc! { "apiPath": "test", "active": true };
    let read = store.find_one(collection, filter.clone()).await.expect("read").expect("a user");
    assert_eq!(read.get_str("name").ok(), Some("first"));

    // Changed behind the back of the store : the cached document is served, the very same one.
    users.update_one(filter.clone(), doc! { "$set": { "name": "second" } }).await.expect("update");
    let cached = store.find_one(collection, filter.clone()).await.expect("read").expect("a user");
    assert!(Arc::ptr_eq(&read, &cached));

    // The same filter written in another order is the same cached read.
    let reordered = store.find_one(collection, doc! { "active": true, "apiPath": "test" }).await.expect("read");
    assert!(Arc::ptr_eq(&read, &reordered.expect("a user")));

    store.cache().invalidate(collection);
    let fresh = store.find_one(collection, filter).await.expect("read").expect("a user");
    assert_eq!(fresh.get_str("name").ok(), Some("second"));
}

/// The reads every request makes name their fields : they are the same reads.
#[tokio::test]
async fn a_read_by_fields_is_the_one_of_their_filter() {
    let collection = "am_secrets";
    let Some(store) = store(collection).await else { return };
    let secrets = store.database().collection::<Document>(collection);
    let (user, other) = (bson::oid::ObjectId::new(), bson::oid::ObjectId::new());
    for name in ["first", "second"] {
        secrets.insert_one(doc! { "name": name, "user": user, "active": true }).await.expect("insert");
    }
    let of = |user| [("active", Is::Flag(true)), ("name", Is::Text("second")), ("user", Is::Id(user))];
    let filter = doc! { "name": "second", "user": user, "active": true };

    // Whoever comes first : the other one finds what he read.
    let read = store.find_one_by(collection, &of(user)).await.expect("read").expect("a secret");
    assert_eq!(read.get_str("name").ok(), Some("second"));
    let same = store.find_one(collection, filter.clone()).await.expect("read").expect("a secret");
    assert!(Arc::ptr_eq(&read, &same));
    let all = store.find(collection, doc! { "user": user }).await.expect("read");
    assert_eq!(all.len(), 2);
    assert!(Arc::ptr_eq(&all, &store.find_by(collection, &[("user", Is::Id(user))]).await.expect("read")));
    // (And nothing is nothing.)
    assert!(store.find_one_by(collection, &of(other)).await.expect("read").is_none());
    assert!(store.find_by(collection, &[("user", Is::Id(other))]).await.expect("read").is_empty());

    // Changed behind the back of the store : the same document is given until the collection is said to have changed.
    secrets.update_one(filter, doc! { "$set": { "keys": "new" } }).await.expect("update");
    let kept = store.find_one_by(collection, &of(user)).await.expect("read").expect("a secret");
    assert!(Arc::ptr_eq(&read, &kept));
    store.cache().invalidate(collection);
    let fresh = store.find_one_by(collection, &of(user)).await.expect("read").expect("a secret");
    assert_eq!(fresh.get_str("keys").ok(), Some("new"));
    let fresh = store.find_by(collection, &[("user", Is::Id(user))]).await.expect("read");
    assert!(fresh.iter().any(|secret| secret.get_str("keys").ok() == Some("new")));
}

#[tokio::test]
async fn nothing_matched_is_cached_too() {
    let collection = "am_secrets";
    let Some(store) = store(collection).await else { return };
    let filter = doc! { "isDefault": true };
    assert_eq!(store.find_one(collection, filter.clone()).await.expect("read"), None);

    store.database().collection::<Document>(collection).insert_one(doc! { "isDefault": true }).await.expect("insert");
    assert_eq!(store.find_one(collection, filter.clone()).await.expect("read"), None, "still the cached answer");

    store.cache().invalidate(collection);
    assert!(store.find_one(collection, filter).await.expect("read").is_some());
}

#[tokio::test]
async fn lists_keep_the_order_of_the_collection() {
    let collection = "am_groups";
    let Some(store) = store(collection).await else { return };
    let groups = store.database().collection::<Document>(collection);
    let documents = (1..=5).map(|number| doc! { "name": format!("group {number}"), "user": "u1" });
    groups.insert_many(documents).await.expect("insert");
    groups.insert_one(doc! { "name": "other", "user": "u2" }).await.expect("insert");

    let found = store.find(collection, doc! { "user": "u1" }).await.expect("read");
    let names: Vec<&str> = found.iter().filter_map(|group| group.get_str("name").ok()).collect();
    assert_eq!(names, ["group 1", "group 2", "group 3", "group 4", "group 5"]);

    let again = store.find(collection, doc! { "user": "u1" }).await.expect("read");
    assert!(Arc::ptr_eq(&found, &again), "served from the cache");
    assert!(store.find(collection, doc! { "user": "nobody" }).await.expect("read").is_empty());
}

#[tokio::test]
async fn collections_written_all_the_time_are_read_every_time() {
    let collection = "am_schedulers";
    let Some(store) = store(collection).await else { return };
    let schedulers = store.database().collection::<Document>(collection);
    schedulers.insert_one(doc! { "name": "job", "runs": 1 }).await.expect("insert");

    let filter = doc! { "name": "job" };
    assert_eq!(
        store.find_one(collection, filter.clone()).await.expect("read").expect("a job").get_i32("runs").ok(),
        Some(1)
    );
    schedulers.update_one(filter.clone(), doc! { "$set": { "runs": 2 } }).await.expect("update");
    assert_eq!(store.find_one(collection, filter).await.expect("read").expect("a job").get_i32("runs").ok(), Some(2));
}

#[tokio::test]
async fn readers_at_the_same_time_share_one_query() {
    let collection = "am_instances";
    let Some(store) = store(collection).await else { return };
    let store = Arc::new(store);
    store.database().collection::<Document>(collection).insert_one(doc! { "name": "mongodb" }).await.expect("insert");

    let readers: Vec<_> = (0..64)
        .map(|_| {
            let store = Arc::clone(&store);
            tokio::spawn(async move { store.find_one("am_instances", doc! { "name": "mongodb" }).await })
        })
        .collect();
    let mut documents = Vec::new();
    for reader in readers {
        documents.push(reader.await.expect("the reader ran").expect("read").expect("an instance"));
    }
    // One query answered all of them : they hold the same document, not 64 copies.
    assert!(documents.iter().all(|document| Arc::ptr_eq(document, &documents[0])));
}

/// Every path of an account a caller made up, and every email nobody signs in with, was an answer kept for good :
/// the cache grew with the requests of whoever sent a new one each time.
#[tokio::test]
async fn what_callers_make_up_does_not_make_the_cache_grow() {
    let collection = "am_api_users";
    let connected = connect().await;
    connected.database().collection::<Document>(collection).drop().await.expect("the collection drops");
    let limits = am_meta::cache::Limits { found: 50, not_found: 20, ..am_meta::cache::Limits::default() };
    let store = MetaStore::with_limits(connected.database().clone(), limits);
    let users = store.database().collection::<Document>(collection);
    users
        .insert_many((0..10).map(|at| doc! { "username": format!("user-{at}"), "active": true }))
        .await
        .expect("insert");

    // The users which are there are read once each, and kept.
    for at in 0..10 {
        let found = store.find_one(collection, doc! { "username": format!("user-{at}"), "active": true }).await;
        assert!(found.expect("read").is_some(), "{at}");
    }
    assert_eq!(store.cache().len_of(collection), (10, 0));
    // A thousand names nobody has : each is answered, and no more than a few of the answers are kept.
    for at in 0..1000 {
        let filter = doc! { "username": format!("made-up-{at}"), "active": true };
        assert_eq!(store.find_one(collection, filter).await.expect("read"), None, "{at}");
        assert!(store.find(collection, doc! { "username": format!("nobody-{at}") }).await.expect("read").is_empty());
    }
    assert_eq!(store.cache().len_of(collection), (10, 20));
    // The users which are there are still answered from what is kept : the very same documents.
    let first = store.find_one(collection, doc! { "username": "user-3", "active": true }).await.expect("read");
    users.update_one(doc! { "username": "user-3" }, doc! { "$set": { "active": false } }).await.expect("update");
    let again = store.find_one(collection, doc! { "username": "user-3", "active": true }).await.expect("read");
    assert!(Arc::ptr_eq(&first.expect("a user"), &again.expect("a user")), "served from the cache");

    // A filter with a text as long as no name is, is answered and not kept.
    let long = "x".repeat(limits.longest_key + 1);
    assert_eq!(store.find_one(collection, doc! { "username": long.as_str() }).await.expect("read"), None);
    assert_eq!(store.cache().len_of(collection), (10, 20));
    users.insert_one(doc! { "username": long.as_str() }).await.expect("insert");
    assert!(store.find_one(collection, doc! { "username": long.as_str() }).await.expect("read").is_some(), "read anew");
    assert_eq!(store.cache().len_of(collection), (10, 20));
    store.database().collection::<Document>(collection).drop().await.expect("the collection drops");
}

/// What was not there is looked for again after a while, whether or not anybody said it was written.
#[tokio::test]
async fn nothing_matched_is_kept_for_a_while_only() {
    let collection = "am_git_changes";
    let connected = connect().await;
    connected.database().collection::<Document>(collection).drop().await.expect("the collection drops");
    let limits = am_meta::cache::Limits {
        not_found_for: std::time::Duration::from_millis(150),
        ..am_meta::cache::Limits::default()
    };
    let store = MetaStore::with_limits(connected.database().clone(), limits);
    let filter = doc! { "name": "a change" };
    assert_eq!(store.find_one(collection, filter.clone()).await.expect("read"), None);
    store.database().collection::<Document>(collection).insert_one(filter.clone()).await.expect("insert");
    assert_eq!(store.find_one(collection, filter.clone()).await.expect("read"), None, "still the cached answer");
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    let found = store.find_one(collection, filter.clone()).await.expect("read").expect("found now");
    // And what is found stays : it is kept with the answers which found something.
    store.database().collection::<Document>(collection).delete_many(doc! {}).await.expect("delete");
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    let kept = store.find_one(collection, filter).await.expect("read").expect("the cached document");
    assert!(Arc::ptr_eq(&found, &kept));
    store.database().collection::<Document>(collection).drop().await.expect("the collection drops");
}

#[tokio::test]
async fn a_connection_string_without_a_database_is_refused() {
    let refused = MetaStore::connect("mongodb://127.0.0.1:27017", &am_internal_db::StoreOptions::default()).await;
    assert!(
        matches!(&refused, Err(am_meta::Error::Store(error)) if error.to_string().contains("must name a database")),
        "{refused:?}"
    );
}
