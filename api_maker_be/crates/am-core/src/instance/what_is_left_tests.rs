//! What a statement somebody wrote leaves on its connection and is on no other one : a table of the session, a lock of it, a
//! statement it prepared, a cursor. It is there for the next statements of the same request, on
//! whichever connection the others run, and for nobody else. Once the request is over, it is gone.
//!
//! The tests need what the ones of [`super::kept_follow_tests`] need.

use std::time::{Duration, Instant};

use futures_util::future::join_all;

use super::kept_follow_tests::on_a_server_of;
use super::open_transactions_tests::POSTGRESQL;
use super::where_statements_run_tests::{By, Servers, WHERE};
use crate::system::SystemApi;

/// How long a statement can take which waits for nobody. (One which waits for others gives up after 5 seconds.)
const SOON: Duration = Duration::from_secs(4);

/// Runs a test on PostgreSQL, whose sessions keep such things.
async fn on_postgresql(name: &str, test: impl AsyncFn(&Servers) -> Vec<String>) {
    on_a_server_of(POSTGRESQL, name, async |place| {
        let Some(servers) = Servers::of(place, &[POSTGRESQL]).await else { return Vec::new() };
        for makes in FUNCTIONS {
            servers.place.run(makes).await;
        }
        let wrong = test(&servers).await;
        servers.place.close().await;
        wrong
    })
    .await;
}

/// What the statements of [`LEFT`] call.
const FUNCTIONS: [&str; 3] = [
    "CREATE FUNCTION makes_it() RETURNS VOID LANGUAGE plpgsql AS $$ BEGIN CREATE TEMP TABLE made_by_a_function AS SELECT 'mine'::text AS name; END $$",
    "CREATE FUNCTION calls_it() RETURNS VOID LANGUAGE sql AS $$ SELECT makes_it() $$",
    "CREATE FUNCTION takes_it() RETURNS VOID LANGUAGE plpgsql AS $$ BEGIN PERFORM pg_advisory_lock(4712); END $$",
];

/// Something a statement leaves.
struct Left {
    what: &'static str,
    makes: &'static str,
    /// What that says.
    made: &'static str,
    /// Asks for it, and what that says to whom it is there for, and to everybody else.
    asks: &'static str,
    mine: &'static str,
    others: &'static str,
    /// The text which asks for it names it. (Whoever asks what is on a connection finds what others left there, when nothing of it
    /// is in the way of the statement.)
    is_named: bool,
}

const TABLE: Left = Left {
    what: "a table which hides another one",
    makes: "CREATE TEMP TABLE here AS SELECT 'mine'::text AS name",
    made: "done",
    asks: WHERE,
    mine: "mine",
    others: "home",
    is_named: true,
};

const LEFT: [Left; 8] = [
    TABLE,
    Left {
        what: "a table",
        makes: "CREATE TEMP TABLE of_it AS SELECT 'mine'::text AS name",
        asks: "SELECT name FROM of_it",
        others: "refused",
        ..TABLE
    },
    Left {
        what: "a lock",
        makes: "SELECT pg_advisory_lock(4711)",
        made: "",
        asks: "SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND pid = pg_backend_pid()",
        mine: "1",
        others: "0",
        is_named: false,
    },
    Left {
        what: "a statement",
        makes: "PREPARE of_it AS SELECT 'mine'::text AS name",
        asks: "EXECUTE of_it",
        others: "refused",
        ..TABLE
    },
    Left {
        what: "a cursor",
        makes: "DECLARE of_it SCROLL CURSOR WITH HOLD FOR SELECT 'mine'::text AS name",
        asks: "FETCH FIRST FROM of_it",
        others: "refused",
        ..TABLE
    },
    Left {
        what: "a channel",
        makes: "LISTEN of_it",
        made: "done",
        asks: "SELECT pg_listening_channels()",
        mine: "of_it",
        others: "done",
        is_named: false,
    },
    Left {
        what: "a table of a function",
        makes: "SELECT calls_it()",
        made: "",
        asks: "SELECT name FROM made_by_a_function",
        others: "refused",
        ..TABLE
    },
    Left {
        what: "a lock of a function",
        makes: "SELECT takes_it()",
        made: "",
        asks: "SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND pid = pg_backend_pid()",
        mine: "1",
        others: "0",
        is_named: false,
    },
];

impl Servers {
    /// The request is over (the one with this id, or the one of the code). What a caller left is closed.
    fn goes(&self, by: &By, id: &str) {
        match by {
            By::Run(code) => code.request_is_over(),
            By::Caller(_) => self.place.shop.app.engines.retire(),
            _ => self.is_over(id),
        }
    }

    /// Everybody but the request with this id.
    fn others(&self) -> [(&'static str, By); 4] {
        [
            ("another request", By::Request("left-other")),
            ("other code", By::Run(Box::new(self.code(None)))),
            ("a caller", By::Caller("left-other")),
            ("API Maker", By::Nobody),
        ]
    }
}

/// One statement leaves something, and the next one of anybody else gets a connection : it is not there. For the ones of the same
/// request it is, however many others ran in between, and when the pools were made anew. Once the request is over, it is gone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_a_request_left_is_there_for_itself_only() {
    on_postgresql("left", async |servers| {
        let mut wrong = Vec::new();
        servers.instance("three", 3, true).await;
        for left in &LEFT {
            for is_made_anew in [false, true] {
                let without_id = By::Run(Box::new(servers.code(None)));
                for (who, by) in [("a request", &By::Request("left")), ("code without one", &without_id)] {
                    let what = |step: &str| format!("{}, {is_made_anew}, {who}, {step}", left.what);
                    servers.expect(&mut wrong, &what("makes it"), by, ("three", left.makes), left.made).await;
                    if is_made_anew {
                        servers.place.shop.app.engines.retire();
                    }
                    for (name, somebody) in &servers.others() {
                        let what = what(name);
                        servers.expect(&mut wrong, &what, somebody, ("three", left.asks), left.others).await;
                        servers.expect(&mut wrong, &what, somebody, ("three", "SELECT 1"), "1").await;
                        servers.expect(&mut wrong, &what, by, ("three", left.asks), left.mine).await;
                    }
                    servers.goes(by, "left");
                }
            }
            // One whose text fails after it.
            let fails = format!("{}; SELECT nothing FROM nowhere", left.makes);
            let others = servers.others();
            for (who, by) in &others {
                servers.expect(&mut wrong, who, by, ("three", &fails), "refused").await;
                for (name, somebody) in &servers.others() {
                    if name != who {
                        let what = format!("{}, {name} after {who} failed", left.what);
                        servers.expect(&mut wrong, &what, somebody, ("three", left.asks), left.others).await;
                    }
                }
                servers.goes(by, "left-other");
            }
        }
        wrong
    })
    .await;
}

/// The pool has one connection. What would find something of another request there waits until that one is over, and everybody can
/// make the same, one after the other. Whatever has nothing to do with it waits for nobody.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_a_request_left_is_in_the_way_of_nobody_for_longer_than_it() {
    on_postgresql("left_one", async |servers| {
        let mut wrong = Vec::new();
        servers.instance("one", 1, true).await;
        let (first, second) = (By::Request("left-one"), By::Request("left-one-next"));
        for left in &LEFT {
            let mut expect = |what: &str, said: &str, is: &str| {
                if !(said == is || is == "refused" && said.starts_with("refused")) {
                    wrong.push(format!("{}, {what} : {said}, not {is}", left.what));
                }
            };
            for by in [&By::Caller("left-one"), &By::Nobody, &second] {
                expect("makes it", &servers.ask(&first, "one", left.makes).await, left.made);
                expect("asks", &servers.ask(&first, "one", left.asks).await, left.mine);
                let one = tokio::time::timeout(SOON, servers.ask(by, "one", "SELECT 1")).await;
                expect("another one asks for something else", one.as_deref().unwrap_or("it waits"), "1");
                let ends = async {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    servers.is_over("left-one");
                };
                let makes = async {
                    let began = Instant::now();
                    (servers.ask(by, "one", left.makes).await, began.elapsed())
                };
                let ((said, waited), ()) = tokio::join!(makes, ends);
                expect("another one makes it", &said, left.made);
                if waited > SOON {
                    expect("it waited", &format!("{waited:?}"), "until the request is over");
                }
                if let By::Request(_) = by {
                    expect("asks as well", &servers.ask(by, "one", left.asks).await, left.mine);
                }
                servers.goes(by, "left-one-next");
            }
            expect("asks at the end", &servers.ask(&first, "one", left.asks).await, left.others);
        }
        wrong
    })
    .await;
}

/// Whoever waited for too long gets a connection more than the pool has. It is closed once what was in the way is gone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_pool_has_no_more_connections_than_it_is_to_have_for_long() {
    on_postgresql("left_most", async |servers| {
        let mut wrong = Vec::new();
        servers.instance("one", 1, true).await;
        let counts = "SELECT COUNT(*) FROM pg_stat_activity WHERE datname = current_database()";
        let count = async || servers.ask(&By::Nobody, "sql", counts).await.parse::<i32>().expect("a number");
        let left = &LEFT[0];
        // (API Maker reads the catalog of a server once it is asked for something there. It is one of the others.)
        servers.ask(&By::Request("left-first"), "one", left.makes).await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        servers.is_over("left-first");
        tokio::time::sleep(Duration::from_secs(1)).await;
        let names = ["left-most-a", "left-most-b", "left-most-c"];
        servers.expect(&mut wrong, "the first one", &By::Request(names[0]), ("one", left.makes), left.made).await;
        // (Whatever asked the server for something beside it goes in a moment.)
        let steady = async || {
            let (mut last, mut since) = (count().await, Instant::now());
            while since.elapsed() < Duration::from_secs(2) {
                tokio::time::sleep(Duration::from_millis(50)).await;
                let now = count().await;
                if now != last {
                    (last, since) = (now, Instant::now());
                }
            }
            last
        };
        let before = steady().await;
        let others = names[1..].iter().map(async |name| servers.ask(&By::Request(name), "one", left.makes).await);
        let said = join_all(others).await;
        if said != [left.made; 2] || count().await < before + 2 {
            wrong.push(format!("two more : {said:?}, {} connections, {before} before", count().await));
        }
        names.iter().for_each(|name| servers.is_over(name));
        let after = steady().await;
        if after > before {
            wrong.push(format!("{after} connections once all are over, {before} before"));
        }
        servers.expect(&mut wrong, "after it", &By::Nobody, ("one", left.asks), left.others).await;
        wrong
    })
    .await;
}

/// All statements of a request find what it left, also when they are sent at the same time, and beside the ones of many others which
/// left the same.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_many_requests_at_the_same_time_find_what_is_theirs() {
    on_postgresql("left_many", async |servers| {
        let mut wrong = Vec::new();
        for (instance, connections) in [("one", 1), ("three", 3)] {
            servers.instance(instance, connections, true).await;
            let all = (0..18).map(async |number: usize| {
                let mut wrong = Vec::new();
                let id = format!("left-many-{instance}-{number}");
                let by = By::Run(Box::new(servers.code((!number.is_multiple_of(3)).then_some(&id))));
                let (makes, asks) = {
                    let makes = format!("CREATE TEMP TABLE here AS SELECT 'of {number}'::text AS name");
                    (makes, [WHERE, "SELECT max(name) FROM here"])
                };
                servers.expect(&mut wrong, &id, &by, (instance, &makes), "done").await;
                for _ in 0..3 {
                    let at_once = join_all((0..4).map(|at: usize| servers.ask(&by, instance, asks[at % 2]))).await;
                    if at_once.iter().any(|said| *said != format!("of {number}")) {
                        wrong.push(format!("{id} : {at_once:?}"));
                    }
                }
                if let By::Run(sys) = &by {
                    sys.request_is_over();
                }
                wrong
            });
            for said in join_all(all).await {
                wrong.extend(said);
            }
            let left = &LEFT[0];
            servers.expect(&mut wrong, "at the end", &By::Nobody, (instance, left.asks), left.others).await;
        }
        wrong
    })
    .await;
}

/// What is made in a transaction of a request is there after it, for the same request only.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_a_request_left_in_a_transaction_is_there_after_it() {
    on_postgresql("left_tx", async |servers| {
        let mut wrong = Vec::new();
        servers.instance("two", 2, true).await;
        let by = By::Request("left-tx");
        for left in &LEFT {
            for ends in ["COMMIT", "ROLLBACK"] {
                let what = |step: &str| format!("{}, {ends}, {step}", left.what);
                servers.turns(&mut wrong, &what("opens"), &by, ("two", servers.opens())).await;
                servers.expect(&mut wrong, &what("makes it"), &by, ("two", left.makes), left.made).await;
                // (Who listens hears it once the transaction is committed.)
                let in_it = if left.what == "a channel" { left.others } else { left.mine };
                servers.expect(&mut wrong, &what("asks in it"), &by, ("two", left.asks), in_it).await;
                let others = async |wrong: &mut Vec<String>, when: &str| {
                    for (name, somebody) in &servers.others() {
                        let what = format!("{}, {when}", what(name));
                        servers.expect(wrong, &what, somebody, ("two", left.asks), left.others).await;
                    }
                };
                others(&mut wrong, "in it").await;
                servers.turns(&mut wrong, &what("ends"), &by, ("two", ends)).await;
                if ends == "COMMIT" {
                    servers.expect(&mut wrong, &what("asks after it"), &by, ("two", left.asks), left.mine).await;
                }
                others(&mut wrong, "after it").await;
                servers.is_over("left-tx");
                servers.expect(&mut wrong, &what("asks at the end"), &by, ("two", left.asks), left.others).await;
            }
        }
        wrong
    })
    .await;
}

/// All the requests of an application can be one outside caller here : what one of them left is there for the next one. It gives way
/// as soon as others need the connection, and other callers never find it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_a_caller_left_is_there_for_them_until_others_need_the_connection() {
    on_postgresql("left_caller", async |servers| {
        let mut wrong = Vec::new();
        servers.instance("one", 1, true).await;
        servers.instance("two", 2, true).await;
        let by = By::Caller("left-caller");
        // (API Maker reads the catalog of a server once it is asked for something there. It is one of the others.)
        for instance in ["one", "two"] {
            servers.ask(&by, instance, LEFT[0].makes).await;
            tokio::time::sleep(Duration::from_secs(1)).await;
            servers.goes(&by, "");
        }
        for left in &LEFT {
            let what = |step: &str| format!("{}, {step}", left.what);
            servers.expect(&mut wrong, &what("makes it"), &by, ("two", left.makes), left.made).await;
            for (name, somebody) in &servers.others() {
                servers.expect(&mut wrong, &what("asks"), &by, ("two", left.asks), left.mine).await;
                servers.expect(&mut wrong, &what(name), somebody, ("two", left.asks), left.others).await;
            }
            servers.goes(&by, "");
            for (name, somebody) in &servers.others() {
                servers.expect(&mut wrong, &what("makes it alone"), &by, ("one", left.makes), left.made).await;
                servers.expect(&mut wrong, &what("asks alone"), &by, ("one", left.asks), left.mine).await;
                if left.is_named {
                    servers.at_once(&mut wrong, &what(name), somebody, ("one", left.asks), left.others).await;
                    servers.expect(&mut wrong, &what("has none"), &by, ("one", left.asks), left.others).await;
                }
                servers.at_once(&mut wrong, &what(name), somebody, ("one", left.makes), left.made).await;
                servers.goes(somebody, "left-other");
            }
        }
        wrong
    })
    .await;
}

/// Whoever has a table of their own which hides one of the database is given nothing which was kept of that one, and what they read
/// is kept for nobody else.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_somebody_reads_of_their_own_is_kept_for_nobody() {
    on_postgresql("left_kept", async |servers| {
        let mut wrong = Vec::new();
        servers.place.shop.keep_system(&[SystemApi::ExecutePlainQuery]).await;
        servers.instance("two", 2, true).await;
        let (by, other) = (By::Caller("left-kept"), By::Caller("left-kept-other"));
        let left = &LEFT[0];
        for round in 0..2 {
            let what = |step: &str| format!("round {round}, {step}");
            servers.expect(&mut wrong, &what("another one before"), &other, ("two", left.asks), left.others).await;
            servers.expect(&mut wrong, &what("before"), &by, ("two", left.asks), left.others).await;
            servers.expect(&mut wrong, &what("makes it"), &by, ("two", left.makes), left.made).await;
            for _ in 0..2 {
                servers.expect(&mut wrong, &what("asks"), &by, ("two", left.asks), left.mine).await;
                servers.expect(&mut wrong, &what("another one"), &other, ("two", left.asks), left.others).await;
            }
            let goes = "DROP TABLE pg_temp.here";
            servers.expect(&mut wrong, &what("takes it off"), &by, ("two", goes), "done").await;
        }
        wrong
    })
    .await;
}
