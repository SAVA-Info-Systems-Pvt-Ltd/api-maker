//! A process killed (`kill -9`) while it writes and commits : its file opens again, `check` finds nothing wrong, every
//! transaction it committed is there whole, and nothing of the one it was in.
//!
//! The writer is the test `writer` below, run by the test binary itself in a process of its own.

#![cfg(all(unix, feature = "sqlite"))]
#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use std::io::{BufRead as _, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use am_internal_db::{IndexModel, Store, StoreOptions};
use bson::{Document, doc};
use futures_util::TryStreamExt as _;

/// The file the writer writes, when it is the writer.
const WRITER: &str = "AM_INTERNAL_DB_CRASH_WRITER";

fn options() -> StoreOptions {
    StoreOptions { create: true, ..StoreOptions::default() }
}

/// The writer : transactions of three writes (a document in `am_orders`, one in `am_lines`, a counter updated), as
/// fast as it can, each number printed once committed. It never ends : the test kills it.
#[tokio::test]
#[ignore = "run by a_process_killed_while_it_commits_keeps_every_commit_whole"]
async fn writer() {
    let Ok(file) = std::env::var(WRITER) else { return };
    let store = Store::open(&format!("sqlite:{file}"), &options()).await.expect("the store");
    let orders = store.collection::<Document>("am_orders");
    let lines = store.collection::<Document>("am_lines");
    let counter = store.collection::<Document>("am_counter");
    orders
        .create_index(
            IndexModel::builder()
                .keys(doc! { "n": 1 })
                .options(am_internal_db::options::IndexOptions::builder().unique(true).build())
                .build(),
        )
        .await
        .expect("an index");
    counter.insert_one(doc! { "_id": "orders", "count": 0 }).await.expect("the counter");
    println!("ready");
    let mut n = 0_i64;
    loop {
        n += 1;
        let transaction = store.start_transaction().await.expect("a transaction");
        let (written, _) = am_internal_db::scoped(&transaction, async {
            orders.insert_one(doc! { "n": n, "pad": "x".repeat(512) }).await?;
            lines.insert_one(doc! { "order": n, "pad": "y".repeat(512) }).await?;
            counter.update_one(doc! { "_id": "orders" }, doc! { "$inc": { "count": 1 } }).await?;
            Ok::<_, am_internal_db::Error>(())
        })
        .await;
        written.expect("written");
        transaction.commit().await.expect("committed");
        println!("{n}");
    }
}

#[tokio::test]
async fn a_process_killed_while_it_commits_keeps_every_commit_whole() {
    let dir = tempfile::tempdir().expect("a folder");
    let file = dir.path().join("api_maker.db");
    let mut child = Command::new(std::env::current_exe().expect("the test binary"))
        .args(["--ignored", "--exact", "writer", "--nocapture", "--test-threads=1"])
        .env(WRITER, &file)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the writer starts");
    let mut out = BufReader::new(child.stdout.take().expect("its output"));
    // Killed in the middle of its commits : after some of them, at a time it does not choose.
    let started = Instant::now();
    let mut committed = 0_i64;
    let mut line = String::new();
    while out.read_line(&mut line).expect("a line") > 0 {
        if let Ok(n) = line.trim().parse::<i64>() {
            committed = n;
        }
        line.clear();
        if committed >= 300 || started.elapsed() > Duration::from_secs(60) {
            break;
        }
    }
    // SIGKILL : no destructor, no checkpoint, no close.
    child.kill().expect("killed");
    let _ = child.wait();
    assert!(committed >= 300, "the writer committed {committed} transactions in a minute");

    let store =
        Store::open(&format!("sqlite:{}", file.display()), &StoreOptions::default()).await.expect("it opens again");
    let checked = store.check().await.expect("checked");
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    let orders: Vec<Document> =
        store.collection::<Document>("am_orders").find(doc! {}).await.unwrap().try_collect().await.unwrap();
    let lines = store.collection::<Document>("am_lines").count_documents(doc! {}).await.unwrap();
    let count = store
        .collection::<Document>("am_counter")
        .find_one(doc! { "_id": "orders" })
        .await
        .unwrap()
        .expect("the counter");
    // Every committed transaction whole (the writer printed its number after the commit : more may be there, the
    // last one committed before its number was read) ; the three writes of each together, never a part of one.
    let n = i64::try_from(orders.len()).unwrap();
    assert!(n >= committed, "{n} orders, {committed} committed");
    assert_eq!(u64::try_from(n).unwrap(), lines, "the lines of every order, and none of an order not committed");
    assert_eq!(
        count.get_i64("count").or_else(|_| count.get_i32("count").map(i64::from)).unwrap(),
        n,
        "the counter of every order"
    );
    eprintln!("killed after {committed} commits told : {n} orders found whole");
    let numbers: Vec<i64> = orders.iter().map(|order| order.get_i64("n").unwrap()).collect();
    assert_eq!(numbers, (1..=n).collect::<Vec<_>>(), "in order, none missing");
    // And it takes writes again.
    store.collection::<Document>("am_orders").insert_one(doc! { "n": n + 1 }).await.expect("written after the crash");
    store.close().await;
}
