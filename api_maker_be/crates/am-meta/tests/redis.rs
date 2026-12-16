//! Cache events over a real Redis.
//!
//! These tests need a Redis server : they run when `AM_TEST_REDIS` holds `host:port` of one that may be used for
//! tests, and pass without doing anything otherwise.
//!
//!   AM_TEST_REDIS=127.0.0.1:6479 cargo test -p am-meta

#![expect(clippy::expect_used, reason = "test helpers state what they expect, like the tests themselves")]
#![expect(clippy::print_stderr, reason = "says why a test did nothing")]

use std::sync::Arc;
use std::time::Duration;

use am_meta::events::{self, CacheEvent};
use am_meta::{Cached, MetaCache};
use bson::doc;

fn client() -> Option<redis::Client> {
    let Ok(address) = std::env::var("AM_TEST_REDIS") else {
        eprintln!("AM_TEST_REDIS is not set : skipped");
        return None;
    };
    let (host, port) = address.rsplit_once(':').expect("host:port");
    Some(events::client(host, port.parse().expect("a port"), "").expect("a valid address"))
}

/// Waits until `condition` holds, for at most two seconds.
async fn eventually(condition: impl Fn() -> bool) -> bool {
    for _ in 0..200 {
        if condition() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    condition()
}

fn fill(cache: &MetaCache) {
    for collection in ["am_users", "am_secrets"] {
        let generation = cache.generation(collection);
        assert!(cache.insert(collection, "k".to_owned(), Cached::One(Some(Arc::new(doc! { "x": 1 }))), generation));
    }
}

#[tokio::test]
async fn events_of_other_processes_invalidate_the_cache() {
    let Some(client) = client() else { return };
    let cache = Arc::new(MetaCache::new());
    cache.set_enabled(false); // as a process starts : nothing is trusted before the channel is heard.
    let listener = tokio::spawn(events::listen(client.clone(), Arc::clone(&cache), "OWN".to_owned()));
    assert!(eventually(|| cache.is_enabled()).await, "the cache turns on once the channel is subscribed");

    fill(&cache);
    let mut publisher = client.get_multiplexed_async_connection().await.expect("a connection");

    // What this process published itself changes nothing.
    events::publish(&mut publisher, &CacheEvent::collection_written("am_users", "OWN")).await.expect("published");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(cache.len(), 2);

    // A message exactly as the Node.js backend publishes it.
    let node_message = r#"{"beType":"AM","type":"REMOVE_COLLECTION_CACHE","pattern":"AM:temp:internal:am_secrets*","uniqueProcessId":"MAIN","workerId":"1","collectionName":"am_secrets"}"#;
    let _: () = redis::cmd("PUBLISH")
        .arg(events::CHANNEL)
        .arg(node_message)
        .query_async(&mut publisher)
        .await
        .expect("published");
    assert!(eventually(|| cache.get("am_secrets", "k").is_none()).await);
    assert!(cache.get("am_users", "k").is_some());

    let _: () = redis::cmd("PUBLISH")
        .arg(events::CHANNEL)
        .arg(r#"{"beType":"AM","type":"FLUSH_ALL","uniqueProcessId":"MAIN","workerId":"1","collectionName":"*"}"#)
        .query_async(&mut publisher)
        .await
        .expect("published");
    assert!(eventually(|| cache.is_empty()).await);

    // Text which is not an event is ignored, and the listener keeps going.
    let _: () = redis::cmd("PUBLISH")
        .arg(events::CHANNEL)
        .arg("not an event")
        .query_async(&mut publisher)
        .await
        .expect("published");
    fill(&cache);
    events::publish(&mut publisher, &CacheEvent::collection_written("am_users", "OTHER")).await.expect("published");
    assert!(eventually(|| cache.get("am_users", "k").is_none()).await);

    listener.abort();
}

#[tokio::test]
async fn without_redis_the_cache_stays_off() {
    // Port 1 of this machine : nothing listens there.
    let client = events::client("127.0.0.1", 1, "").expect("a valid address");
    let cache = Arc::new(MetaCache::new());
    let listener = tokio::spawn(events::listen(client, Arc::clone(&cache), "OWN".to_owned()));
    assert!(eventually(|| !cache.is_enabled()).await);
    assert!(!cache.insert("am_users", "k".to_owned(), Cached::One(None), cache.generation("am_users")));
    listener.abort();
}
