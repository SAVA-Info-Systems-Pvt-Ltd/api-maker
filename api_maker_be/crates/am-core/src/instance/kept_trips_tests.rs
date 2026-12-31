//! What kept answers cost, and what they owe : how often a request goes to Redis for them, and that nobody is given an old one
//! though a write of a table nobody asks for tells nobody of it ([`crate::cache::Answers::nobody_asks`]).
//!
//! The tests need what the ones of [`super::kept_deep_tests`] need : else they do nothing.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use bson::{Bson, Document, bson, doc};

use super::kept_deep_tests::{Keeping, Shop, plain, schema};
use crate::app::collection;
use crate::cache::Place;
use crate::cache::gate::Gate;
use crate::consts::InstanceApiKind as K;
use crate::system::SystemApi;

/// How many trips to Redis each kind of request takes : a kept answer is one, whatever tables it shows, and what is neither
/// kept nor shown takes none.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_request_goes_to_redis_no_more_often_than_it_has_to() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Ok(redis) = std::env::var("AM_TEST_REDIS") else { return };
    let gate = Gate::to(&redis, "AM:temp:user:nobody").await;
    let nodes = gate.as_a_variable();
    let more = [("am__redisExternal", nodes.as_str())];
    let Some(shop) = Shop::open_with("kept_trips", Keeping::OnlyThe("orders"), &more).await else { return };
    let app = &shop.app;
    let open = doc! {
        "user": shop.account, "apiId": SystemApi::ExecutePlainQuery.id(), "active": true, "apiAccessType": "IS_PUBLIC",
    };
    shop.store(collection::SYSTEM_API_SETTINGS, vec![open]).await;
    let command = |of: Document| bson!({ "instance": "mongo", "database": shop.rows.name(), "query": of });
    let all =
        async |table: &str| drop(shop.call(table, plain(K::GetAll), doc! { "sort": "_id" }, Bson::Undefined).await);
    let with_customers = async || {
        let query = doc! { "sort": "_id", "deep": "customer_id" };
        drop(shop.call("orders", schema(K::GetAll), query, Bson::Undefined).await);
    };
    let write = async |table: &str| {
        drop(shop.call(table, plain(K::UpdateById), Document::new(), bson!({ "name": "new" })).await);
    };
    let ask = async |what: &str| {
        match what {
            "the notes" => all("notes").await,
            "a note is written" => write("notes").await,
            "the orders" | "the orders again" => all("orders").await,
            "an order is written" => write("orders").await,
            "the orders with their customers" | "the orders with their customers again" => with_customers().await,
            "a customer is written" => write("customers").await,
            "a command which reads the notes" => {
                drop(shop.ask_system(SystemApi::ExecutePlainQuery, command(doc! { "count": "notes" })).await);
            }
            "a command which writes the notes" => {
                let writes = doc! { "insert": "notes", "documents": [{ "name": "one more" }] };
                drop(shop.ask_system(SystemApi::ExecutePlainQuery, command(writes)).await);
            }
            other => panic!("{other}"),
        }
        app.background.wait_for_all().await;
    };

    // Everything there is to know is known : how the collections hang together, which tables somebody asks for. (An answer
    // which shows a table whose own answers are not kept is kept once every server knows that somebody asks for it.)
    app.answers.go_by_what_is_known_for(Duration::from_secs(3));
    // (A Redis which has just started does not have the scripts of a write yet : each is sent there once more, whole.)
    ask("an order is written").await;
    ask("a customer is written").await;
    let begins = Instant::now();
    loop {
        ask("a note is written").await;
        ask("a command which writes the notes").await;
        ask("the orders").await;
        ask("the orders with their customers").await;
        let (trips, ()) = gate.trips_of(ask("the orders with their customers again")).await;
        let (of_a_command, ()) = gate.trips_of(ask("a command which writes the notes")).await;
        let (of_a_read, ()) = gate.trips_of(ask("the orders again")).await;
        if [trips.len(), of_a_command.len(), of_a_read.len()] == [1, 0, 1] {
            break;
        }
        assert!(begins.elapsed() < Duration::from_secs(30), "{trips:?} {of_a_command:?} {of_a_read:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // Who asks for which tables is read again now and then, when a write begins. Right after that it is not for a while.
    let begins = Instant::now();
    while gate.trips_of(ask("a note is written")).await.0.is_empty() {
        assert!(begins.elapsed() < Duration::from_secs(10), "it is read again");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // (What it was before answers went with the tables they show : a write of a customer told nobody, and an answer which
    // shows it was old. Everything else took as many.)
    let requests: [(&str, usize); 16] = [
        ("the notes", 0),
        ("a note is written", 0),
        ("the orders again", 1),
        ("an order is written", 1),
        ("the orders", 2),
        ("the orders again", 1),
        ("the orders with their customers", 2),
        ("the orders with their customers again", 1),
        ("a customer is written", 1),
        ("the orders with their customers", 2),
        ("the orders again", 1),
        ("a command which reads the notes", 0),
        ("a command which writes the notes", 0),
        ("the orders with their customers again", 1),
        ("the notes", 0),
        ("a note is written", 0),
    ];
    let (begins, mut read_again) = (Instant::now(), 0_u32);
    let mut wrong = Vec::new();
    for (n, (what, wanted)) in requests.into_iter().enumerate() {
        let (mut trips, ()) = gate.trips_of(ask(what)).await;
        let all = trips.len();
        trips.retain(|commands| commands.iter().any(|command| command != "HGET"));
        read_again += u32::from(trips.len() < all);
        if trips.len() != wanted {
            wrong.push(format!("{n} : {what} : {trips:?}, not {wanted}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    // (A machine with other things to do can take longer for these than that is known for : half of the 3 seconds.)
    let lasted = begins.elapsed();
    assert!(lasted >= Duration::from_millis(1_500) * read_again, "{read_again} times in {lasted:?}");

    // For longer than anybody goes by what is known, only commands somebody wrote write a table nobody asks for : who asks for
    // which tables is read beside them now and then, and nobody is told of a write.
    let (begins, mut trips) = (Instant::now(), Vec::new());
    let mut commands = 0;
    while begins.elapsed() < Duration::from_secs(7) {
        trips.extend(gate.trips_of(ask("a command which writes the notes")).await.0);
        commands += 1;
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(trips.iter().flatten().all(|command| command == "HGET"), "{trips:?}");
    // (How many commands there are says how busy the machine is. Few of them take a trip.)
    assert!(
        (2..=6).contains(&trips.len()) && commands > 4 * trips.len(),
        "{} trips for {commands} commands",
        trips.len()
    );
    // Nobody wrote for a while : the first one asks, before it is done or while it runs, and the next one does not.
    for (what, next) in [
        ("a command which writes the notes", "a note is written"),
        ("a note is written", "a command which writes the notes"),
    ] {
        tokio::time::sleep(Duration::from_millis(3_100)).await;
        let begins = Instant::now();
        let (first, ()) = gate.trips_of(ask(what)).await;
        assert!(first.iter().flatten().all(|command| command == "HGET"), "{what} : {first:?}");
        assert!((1..=2).contains(&first.len()), "{what} : {first:?}");
        let (second, ()) = gate.trips_of(ask(next)).await;
        // (Asked again only when these two took longer than half of what it is known for.)
        let took = begins.elapsed();
        let is_known = took < Duration::from_millis(1_500);
        assert!(second.iter().flatten().all(|command| command == "HGET" && !is_known), "{next}, {took:?} : {second:?}");
    }
    shop.close().await;
}

/// The counters of other tables are asked for with the look for an answer which may be made of them, and for no other one. A
/// question which can not be answered without a look at its answer (a pipeline) is asked so once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_kept_answer_is_looked_for_with_what_it_is_made_of_and_nothing_else() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Ok(redis) = std::env::var("AM_TEST_REDIS") else { return };
    let gate = Gate::to(&redis, "AM:temp:user:nobody").await;
    let nodes = gate.as_a_variable();
    let more = [("am__redisExternal", nodes.as_str())];
    let Some(shop) = Shop::open_with("kept_hints", Keeping::OnlyThe("orders"), &more).await else { return };
    let app = &shop.app;
    let place = Place::new(&shop.account.to_hex(), "mongo");
    app.answers.are_asked_for_since_a_minute(&place, shop.rows.name(), &["orders", "customers"]).await;
    // (The time of Redis is asked for with the counters of other tables : whether these are known for long enough.)
    let ask = async |api, body: &Bson| {
        let (trips, answer) = gate.trips_of(shop.call("orders", api, Document::new(), body.clone())).await;
        app.background.wait_for_all().await;
        let of_the_time = trips.iter().flatten().filter(|command| *command == "TIME").count();
        (trips.len(), of_the_time, answer)
    };
    // The answers of the orders show customers, as far as anybody knows.
    let with_customers = doc! { "sort": "_id", "deep": "customer_id" };
    for _ in 0..3 {
        shop.call("orders", schema(K::GetAll), with_customers.clone(), Bson::Undefined).await;
        app.background.wait_for_all().await;
    }

    let of_a_column = bson!({ "find": { "_id": { "$gt": 1 }, "name": "third" } });
    let of_a_customer = bson!({ "find": { "customer_id.name": "first" } });
    let pipeline = bson!([{ "$match": { "_id": { "$gt": 1 } } }]);
    let of_customers = bson!([{ "$lookup": {
        "from": "customers", "localField": "customer_id", "foreignField": "_id", "as": "customer",
    } }]);
    let mut wrong = Vec::new();
    for (what, api, body, wanted) in [
        ("orders by their columns", plain(K::Query), &of_a_column, [(2, 0), (1, 0), (1, 0), (1, 0)]),
        ("orders in stages", plain(K::Aggregate), &pipeline, [(2, 1), (1, 1), (1, 0), (1, 0)]),
        ("orders with their customers", plain(K::Aggregate), &of_customers, [(2, 1), (1, 1), (1, 1), (1, 1)]),
        ("orders by their customer", schema(K::Query), &of_a_customer, [(2, 1), (1, 1), (1, 1), (1, 1)]),
        // (Without a schema that is a column inside of a column of its own.)
        ("orders by what is in a column", plain(K::Query), &of_a_customer, [(2, 1), (1, 1), (1, 0), (1, 0)]),
    ] {
        let mut answers = Vec::new();
        for (n, wanted) in wanted.into_iter().enumerate() {
            let (trips, times, answer) = ask(api, body).await;
            if (trips, times) != wanted {
                wrong.push(format!("{what}, {n} : {trips} trips, {times} times, not {wanted:?} : {answer:?}"));
            }
            answers.push(format!("{answer:?}"));
        }
        answers.dedup();
        if answers.len() != 1 {
            wrong.push(format!("{what} : {answers:#?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    shop.close().await;
}

/// What writes a table.
#[derive(Clone, Copy)]
enum Writer {
    AnApi,
    /// A command somebody wrote (`executeQuery`).
    ACommand,
}

/// Two servers answer, one of them writes a table whose own answers nobody keeps : at first nobody asks for it, and its
/// writes tell nobody. Then somebody does. No answer shows less than what was written before it was asked for.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_answer_is_old_though_the_writes_of_before_told_nobody() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    tokio::join!(no_answer_is_old("kept_lease", Writer::AnApi), no_answer_is_old("kept_lease_sent", Writer::ACommand));
}

async fn no_answer_is_old(name: &str, writer: Writer) {
    let Some(shop) = Shop::open_with(name, Keeping::OnlyThe("orders"), &[]).await else { return };
    let open = doc! {
        "user": shop.account, "apiId": SystemApi::ExecutePlainQuery.id(), "active": true, "apiAccessType": "IS_PUBLIC",
    };
    shop.store(collection::SYSTEM_API_SETTINGS, vec![open]).await;
    let (other, _root) = crate::testing::another_server(&shop.app, &[("uniqueServerId", "other")]).await;
    let servers = [shop.on(std::sync::Arc::clone(&shop.app)), shop.on(other)];
    for server in &servers {
        server.app.answers.go_by_what_is_known_for(Duration::from_secs(1));
    }
    let (written, is_over) = (AtomicU64::new(0), AtomicBool::new(false));
    let (begins, asks) = (Instant::now(), Duration::from_secs(2));
    let writes = async {
        while !is_over.load(Ordering::Acquire) {
            let next = written.load(Ordering::Acquire) + 1;
            let named = doc! { "name": next.to_string() };
            match writer {
                Writer::AnApi => {
                    servers[0].call("customers", plain(K::UpdateById), Document::new(), named.into()).await;
                }
                Writer::ACommand => {
                    let command =
                        doc! { "update": "customers", "updates": [{ "q": { "_id": 1 }, "u": { "$set": named } }] };
                    let asked = bson!({ "instance": "mongo", "database": shop.rows.name(), "query": command });
                    servers[0].system(SystemApi::ExecutePlainQuery, asked).await;
                }
            }
            written.store(next, Ordering::Release);
            // (Now and then nobody writes for a while : answers are kept, and given.)
            let pause = if next.is_multiple_of(20) { 150 } else { 5 };
            tokio::time::sleep(Duration::from_millis(pause)).await;
        }
    };
    // Who asks : how many answers there were, and how many were made though nothing was written since the one before.
    let reads = async |server: &Shop| {
        let (mut asked, mut old) = (0_u64, Vec::new());
        while !is_over.load(Ordering::Acquire) {
            if begins.elapsed() < asks {
                tokio::time::sleep(Duration::from_millis(5)).await;
                continue;
            }
            let before = written.load(Ordering::Acquire);
            let query = doc! { "find": "{\"_id\":1}", "deep": "customer_id" };
            let said = server.call("orders", schema(K::GetById), query, Bson::Undefined).await;
            let row: serde_json::Value = serde_json::from_str(&said).expect("JSON");
            let name = row["customer_id"]["name"].as_str().and_then(|name| name.parse::<u64>().ok()).unwrap_or(0);
            if name < before {
                old.push(format!(
                    "{name}, {before} was written, {:?} after the first question",
                    begins.elapsed() - asks
                ));
            }
            asked += 1;
            tokio::task::yield_now().await;
        }
        (asked, old)
    };
    let ends = async {
        tokio::time::sleep(asks + Duration::from_secs(6)).await;
        is_over.store(true, Ordering::Release);
    };
    let ((), first, second, third, ()) =
        tokio::join!(writes, reads(&servers[0]), reads(&servers[1]), reads(&servers[1]), ends);
    let asked = first.0 + second.0 + third.0;
    let old = [first.1, second.1, third.1].concat();
    assert!(old.is_empty(), "{} of {asked} answers : {:#?}", old.len(), &old[..old.len().min(10)]);
    // Answers were kept, and are : a change nobody hears of is not seen.
    let ask =
        async || servers[1].call("orders", schema(K::GetById), doc! { "deep": "customer_id" }, Bson::Undefined).await;
    let last = ask().await;
    shop.rename_unseen("customers", 1, "unseen").await;
    assert_eq!(ask().await, last, "it is kept");
    assert!(asked > 200, "{asked} answers");
    drop(servers);
    shop.close().await;
}
