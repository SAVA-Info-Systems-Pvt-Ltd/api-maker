//! The pools of every kind of database without a server : what is kept, made once, swept and retired. Nothing here
//! connects anywhere (a pool connects with its first statement, a client of MongoDB to an address nobody listens on).
//! What a server does with its connections is in [`super::pool_live_tests`].

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use super::{Used, mongo, mysql, postgres};

#[test]
fn what_is_asked_for_now_was_not_left_unused_for_a_while() {
    let used = Used::now_used();
    assert!(!used.unused_for(Duration::from_secs(60)));
    // No time at all is a while every pool was left alone for : the sweep of a test takes all of them.
    assert!(used.unused_for(Duration::ZERO));
    used.now();
    assert!(!used.unused_for(Duration::from_secs(1)));
}

#[test]
fn the_pools_of_mysql_nobody_asked_for_lately_go_with_the_sweep() {
    let pools = mysql::Pools::new(Duration::from_secs(600));
    assert!(pools.get("mysql://u:p@127.0.0.1:3306/shop", 5).is_ok());
    assert!(pools.get("mysql://u:p@127.0.0.1:3306/other", 5).is_ok());
    // Asked for again : the same pool, no other.
    assert!(pools.get("mysql://u:p@127.0.0.1:3306/shop", 5).is_ok());
    assert_eq!(pools.len(), 2);
    // Asked for lately : kept. Nobody asked for them since no time at all : they go, and the next request makes a
    // pool again.
    pools.sweep(Duration::from_secs(600));
    assert_eq!(pools.len(), 2);
    pools.sweep(Duration::ZERO);
    assert_eq!(pools.len(), 0);
    assert!(pools.get("mysql://u:p@127.0.0.1:3306/shop", 5).is_ok());
    assert_eq!(pools.len(), 1);
    pools.retire();
    assert_eq!(pools.len(), 0);
}

#[test]
fn the_pools_of_postgresql_nobody_holds_or_asked_for_lately_go_with_the_sweep() {
    let pools = postgres::Pools::default();
    let held = pools.get("postgres://u:p@127.0.0.1:5432/shop", "shop", 5).expect("a pool");
    drop(pools.get("postgres://u:p@127.0.0.1:5432/shop", "other", 5).expect("a pool"));
    pools.sweep(Duration::ZERO);
    assert_eq!(pools.len(), 1);
    drop(held);
    pools.sweep(Duration::ZERO);
    assert_eq!(pools.len(), 0);
}

/// An address nobody listens on : a client of MongoDB made for it watches it in vain, and connects nowhere.
const NOBODY: &str = "mongodb://127.0.0.1:1/?directConnection=true&serverSelectionTimeoutMS=200";

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn many_requests_which_ask_at_once_for_a_client_of_mongodb_make_one() {
    // The clients made are counted for the whole process : in a process of its own.
    if crate::testing::ran_alone("engine::pool_tests::many_requests_which_ask_at_once_for_a_client_of_mongodb_make_one")
    {
        return;
    }
    let clients = Arc::new(mongo::Clients::default());
    let before = mongo::CLIENTS_MADE.load(Ordering::SeqCst);
    let asking: Vec<_> = (0..64)
        .map(|_| {
            let clients = Arc::clone(&clients);
            tokio::spawn(async move { clients.get(NOBODY).await.is_ok() })
        })
        .collect();
    for asked in asking {
        assert!(asked.await.expect("asked"), "a client for the connection string");
    }
    assert_eq!(mongo::CLIENTS_MADE.load(Ordering::SeqCst) - before, 1, "one client for 64 requests at once");
    assert_eq!(clients.len(), 1);
    // Asked for again : no new one.
    assert!(clients.get(NOBODY).await.is_ok());
    assert_eq!(mongo::CLIENTS_MADE.load(Ordering::SeqCst) - before, 1);

    // A connection string which is none : every request is told, nothing is kept.
    assert!(clients.get("mongodb://").await.is_err());
    assert_eq!(clients.len(), 1);

    // Asked for lately : kept. Nobody asked for it since no time at all : it goes, and the next request makes one.
    clients.sweep(Duration::from_secs(600));
    assert_eq!(clients.len(), 1);
    clients.sweep(Duration::ZERO);
    assert_eq!(clients.len(), 0);
    assert!(clients.get(NOBODY).await.is_ok());
    assert_eq!(mongo::CLIENTS_MADE.load(Ordering::SeqCst) - before, 2);
    clients.retire();
    assert_eq!(clients.len(), 0);
}
