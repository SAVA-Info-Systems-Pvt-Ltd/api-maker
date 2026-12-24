//! A transaction somebody opens with a statement of their own (`BEGIN` of `executeQuery`, of `execute-plain-query`) and does not
//! end with it. It is theirs : no statement of another request, of another caller or of API Maker itself runs in it, and what
//! those write is there at once. The next statements of the request which opened it run in it, on whichever connection of the
//! pool the others run, until it is ended. One nobody ends is rolled back.
//!
//! The tests need what the ones of [`super::kept_follow_tests`] need.

use std::sync::Arc;
use std::time::Duration;

use am_sandbox::{Calls as _, There, Wrong};
use bson::{Bson, Document, bson, doc};
use futures_util::future::{BoxFuture, join_all};

use super::kept_deep_tests::plain;
use super::kept_follow_tests::{on_a_server_of, on_every_server};
use super::where_statements_run_tests::{By, EACH, Servers};
use crate::app::collection;
use crate::consts::{InstanceApiKind as K, text};
use crate::request::Sender;
use crate::sys::Sys;
use crate::system::SystemApi;

pub(super) const POSTGRESQL: &str = "POSTGRE_SQL_DB";

/// How long a statement which waits for nobody can take.
const SOON: Duration = Duration::from_secs(10);

/// Runs a test on PostgreSQL, whose connections can be left in a transaction.
async fn on_postgresql(name: &str, test: impl AsyncFn(&Servers) -> Vec<String>) {
    on_a_server_of(POSTGRESQL, name, async |place| {
        let Some(servers) = Servers::of(place, &[POSTGRESQL]).await.map(Servers::naming_it) else { return Vec::new() };
        let wrong = test(&servers).await;
        servers.place.close().await;
        wrong
    })
    .await;
}

pub(super) fn writes(name: &str) -> String {
    format!("INSERT INTO here (name) VALUES ('{name}')")
}

pub(super) fn counts(name: &str) -> String {
    format!("SELECT count(*) AS n FROM here WHERE name = '{name}'")
}

impl Servers {
    /// The request with this id was answered, and nothing of it runs any more.
    pub(super) fn is_over(&self, id: &str) {
        self.place.shop.app.engines.request_is_over(Sender::number_of(id));
    }

    /// How many rows with this name everybody sees : on a connection of another pool.
    pub(super) async fn seen(&self, name: &str) -> String {
        self.ask(&By::Nobody, "sql", &counts(name)).await
    }

    /// Somebody opens a transaction which goes on after the text, or ends one from before it.
    pub(super) async fn turns(&self, wrong: &mut Vec<String>, what: &str, by: &By, asked: (&str, &str)) {
        let said = self.ask(by, asked.0, asked.1).await;
        let is_right = said == "done";
        if !is_right {
            wrong.push(format!("{} : {what} : {} : {said}", self.place.server.kind, asked.1));
        }
    }

    /// The table for some notes, by its whole name.
    pub(super) fn notes(&self) -> &'static str {
        "public.notes"
    }

    /// The statement which opens a transaction.
    pub(super) fn opens(&self) -> &'static str {
        match self.place.server.kind {
            POSTGRESQL => "BEGIN",
            _ => "START TRANSACTION",
        }
    }

    /// Everybody may call the APIs of the tables an instance reaches. Nothing they answer is kept.
    pub(super) async fn opens_to_all(&self, instance: &str) {
        let shop = &self.place.shop;
        let settings = doc! {
            "user": shop.account, "instanceName": instance, "databaseName": &self.place.server.database,
            "collectionName": text::DATABASE_SETTINGS, "apiId": text::DATABASE_SETTINGS, "apiAccessType": "IS_PUBLIC",
        };
        shop.store(collection::INSTANCE_API_SETTINGS, vec![settings]).await;
    }

    /// Somebody sends a statement, and it does not wait for anybody.
    pub(super) async fn at_once(
        &self,
        wrong: &mut Vec<String>,
        what: &str,
        by: &By,
        asked: (&str, &str),
        expected: &str,
    ) {
        let expects = self.expect(wrong, what, by, asked, expected);
        if tokio::time::timeout(SOON, expects).await.is_err() {
            wrong.push(format!("{} : {what} : {} : it waits", self.place.server.kind, asked.1));
        }
    }
}

/// Whatever somebody leaves open, on whichever kind of server : what the others write afterwards is there, on the same few
/// connections, and none of them is refused because a statement before theirs failed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_transaction_which_is_left_open_takes_no_write_of_others() {
    on_every_server("left_open", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &EACH).await else { return wrong };
        servers.instance("three", 3, true).await;
        let opens = servers.opens();
        let missing = "SELECT nothing FROM nowhere";
        let texts = [
            opens.to_owned(),
            format!("{opens}; {}", writes("theirs")),
            format!("{opens}; {}; {missing}; COMMIT", writes("theirs")),
        ];
        let mut written = 0;
        for text in &texts {
            for (who, by) in [
                ("a request", By::Request("left-open")),
                ("code without one", By::Run(Box::new(servers.code(None)))),
                ("a caller", By::Caller("left-open")),
                ("API Maker", By::Nobody),
            ] {
                // (Some are refused : what they leave is what this is about.)
                servers.ask(&by, "three", text).await;
                let others = [
                    ("another request", By::Request("left-open-other")),
                    ("other code", By::Run(Box::new(servers.code(None)))),
                    ("another caller", By::Caller("left-open-other")),
                    ("API Maker", By::Nobody),
                ];
                for (other, by) in &others {
                    let what = format!("{other} after {who} sent {text}");
                    written += 1;
                    let name = format!("row {written}");
                    servers.at_once(&mut wrong, &what, by, ("three", &writes(&name)), "done").await;
                    let seen = servers.seen(&name).await;
                    if seen != "1" {
                        wrong.push(format!("{} : {what} : {seen} of its row", servers.place.server.kind));
                    }
                }
                servers.is_over("left-open");
            }
        }
        servers.place.close().await;
        wrong
    })
    .await;
}

/// A transaction code opens is one over all its calls : they see what it wrote, on one of few connections others use at the same
/// time, and nobody else does until it is ended. What `ROLLBACK` takes back was never there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_transaction_of_code_is_its_own() {
    on_postgresql("own_tx", async |servers| {
        let mut wrong = Vec::new();
        let ends = ["COMMIT", "ROLLBACK", "END;", "abort"];
        for (instance, connections) in [("two", 2), ("five", 5)] {
            servers.instance(instance, connections, true).await;
            let without_id = By::Run(Box::new(servers.code(None)));
            for (who, by) in [("a request", &By::Request("own-tx")), ("code without one", &without_id)] {
                for (at, ends) in ends.into_iter().enumerate() {
                    let stays = if at.is_multiple_of(2) { "1" } else { "0" };
                    let what = |step: &str| format!("{instance}, {who}, {ends}, {step}");
                    let [mine, other] = ["mine", "other"].map(|name| format!("{name} {instance}{}{at}", who.len()));
                    servers.turns(&mut wrong, &what("opens"), by, (instance, servers.opens())).await;
                    servers.expect(&mut wrong, &what("writes"), by, (instance, &writes(&mine)), "done").await;
                    for (name, somebody) in [
                        ("another request", By::Request("own-tx-other")),
                        ("other code", By::Run(Box::new(servers.code(None)))),
                        ("a caller", By::Caller("own-tx-other")),
                        ("API Maker", By::Nobody),
                    ] {
                        let what = what(name);
                        servers.at_once(&mut wrong, &what, &somebody, (instance, &counts(&mine)), "0").await;
                        servers.at_once(&mut wrong, &what, &somebody, (instance, &writes(&other)), "done").await;
                        servers.expect(&mut wrong, &what, by, (instance, &counts(&mine)), "1").await;
                    }
                    let seen = (servers.seen(&mine).await, servers.seen(&other).await);
                    if seen != ("0".to_owned(), "4".to_owned()) {
                        wrong.push(format!("{} : {seen:?} are there", what("before its end")));
                    }
                    servers.expect(&mut wrong, &what("sees the others"), by, (instance, &counts(&other)), "4").await;
                    servers.turns(&mut wrong, &what("ends"), by, (instance, ends)).await;
                    let seen = servers.seen(&mine).await;
                    if seen != stays {
                        wrong.push(format!("{} : {seen} are there", what("after its end")));
                    }
                    // What it writes next is there at once.
                    servers.expect(&mut wrong, &what("goes on"), by, (instance, &writes(&mine)), "done").await;
                    let seen = servers.seen(&mine).await;
                    if seen.parse::<i32>() != stays.parse::<i32>().map(|stays| stays + 1) {
                        wrong.push(format!("{} : {seen} are there", what("goes on")));
                    }
                }
            }
        }
        wrong
    })
    .await;
}

/// More requests than connections, each with a transaction of its own : each gets what it wrote, and nothing else is there at the
/// end than what was committed. Nobody waits for ever.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_many_transactions_at_the_same_time_do_not_mix() {
    on_postgresql("many_tx", async |servers| {
        let mut wrong = Vec::new();
        let sleeps = "SELECT pg_sleep(0.005)";
        let slept = "";
        for (instance, connections) in [("one", 1), ("three", 3)] {
            servers.instance(instance, connections, true).await;
            let all = (0..24).map(async |number: usize| {
                let mut wrong = Vec::new();
                let id = format!("many-tx-{instance}-{number}");
                let by = By::Run(Box::new(servers.code((!number.is_multiple_of(3)).then_some(&id))));
                let (first, second) = (format!("a {instance} {number}"), format!("b {instance} {number}"));
                let ends = if number.is_multiple_of(2) { "COMMIT" } else { "ROLLBACK" };
                servers.turns(&mut wrong, &id, &by, (instance, servers.opens())).await;
                for (statement, expected) in [
                    (&*writes(&first), "done"),
                    (sleeps, slept),
                    (&writes(&second), "done"),
                    (&counts(&first), "1"),
                    (&counts(&second), "1"),
                ] {
                    servers.expect(&mut wrong, &id, &by, (instance, statement), expected).await;
                }
                servers.turns(&mut wrong, &id, &by, (instance, ends)).await;
                for name in [&first, &second] {
                    let is = servers.seen(name).await;
                    if is != if ends == "COMMIT" { "1" } else { "0" } {
                        wrong.push(format!("{id} : {name} after {ends} : {is}"));
                    }
                }
                wrong
            });
            match tokio::time::timeout(SOON * 3, join_all(all)).await {
                Ok(found) => wrong.extend(found.into_iter().flatten()),
                Err(_) => wrong.push(format!("{instance} : they wait for each other")),
            }
        }
        wrong
    })
    .await;
}

/// A request which ends no transaction it opened leaves nothing of it : it is rolled back once the request is over, and its
/// connection, the only one of its pool, is there for the next one, as it was before.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_transaction_goes_with_its_request() {
    on_postgresql("goes_tx", async |servers| {
        let mut wrong = Vec::new();
        servers.instance("one", 1, true).await;
        let (by, next) = (By::Request("goes-tx"), By::Request("goes-tx-next"));
        let asks_how_it_is =
            "SELECT concat(current_schema(), ' ', current_setting('search_path'), ' ', pg_backend_pid())";
        let is = servers.ask(&next, "one", asks_how_it_is).await;
        for (round, more) in ["SELECT 1", "SELECT nothing FROM nowhere"].iter().enumerate() {
            let (mine, others) = (format!("mine {round}"), format!("others {round}"));
            servers.turns(&mut wrong, "opens", &by, ("one", servers.opens())).await;
            servers.expect(&mut wrong, "writes", &by, ("one", &writes(&mine)), "done").await;
            servers.expect(&mut wrong, "goes on", &by, ("one", more), if round == 0 { "1" } else { "refused" }).await;
            let written = writes(&others);
            let waits = servers.ask(&next, "one", &written);
            let ends = async {
                tokio::time::sleep(Duration::from_millis(100)).await;
                servers.is_over("goes-tx");
            };
            match tokio::time::timeout(SOON, async { tokio::join!(waits, ends) }).await {
                Ok((said, ())) if said == "done" => {}
                other => wrong.push(format!("round {round}, the next request : {other:?}")),
            }
            let seen = (servers.seen(&mine).await, servers.seen(&others).await);
            if seen != ("0".to_owned(), "1".to_owned()) {
                wrong.push(format!("round {round} : {seen:?} are there"));
            }
            servers.at_once(&mut wrong, "how it is", &next, ("one", asks_how_it_is), &is).await;
            // One of the same id is another one.
            servers.at_once(&mut wrong, "the next one", &by, ("one", &counts(&mine)), "0").await;
            servers.at_once(&mut wrong, "the next one", &by, ("one", &writes(&mine)), "done").await;
            servers.at_once(&mut wrong, "after it", &next, ("one", &counts(&mine)), "1").await;
        }
        wrong
    })
    .await;
}

/// A statement which fails in the transaction of a request ends nothing : PostgreSQL refuses the next ones until `ROLLBACK`, and
/// nobody else is refused. A text with its own `COMMIT` is whole : it is taken back as a whole, and the next statement of the
/// same request runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_transaction_which_failed_is_refused_to_nobody_else() {
    on_postgresql("failed_tx", async |servers| {
        let mut wrong = Vec::new();
        servers.instance("two", 2, true).await;
        let (by, next) = (By::Request("failed-tx"), By::Request("failed-tx-next"));
        let missing = "SELECT nothing FROM nowhere";
        for (at, opens) in [&["BEGIN"][..], &["BEGIN; INSERT INTO here (name) VALUES ('lost')"]].iter().enumerate() {
            for statement in *opens {
                servers.expect(&mut wrong, "opens", &by, ("two", statement), "done").await;
            }
            servers.expect(&mut wrong, "fails", &by, ("two", missing), "refused").await;
            for ends in ["ROLLBACK", "COMMIT"] {
                servers.at_once(&mut wrong, "after it", &next, ("two", "SELECT 1"), "1").await;
                servers.expect(&mut wrong, "goes on", &by, ("two", &writes("lost")), "refused").await;
                servers.expect(&mut wrong, "ends", &by, ("two", ends), "done").await;
                servers.expect(&mut wrong, "after its end", &by, ("two", "SELECT 1"), "1").await;
                if ends == "ROLLBACK" {
                    servers.expect(&mut wrong, "opens again", &by, ("two", opens[0]), "done").await;
                    servers.expect(&mut wrong, "fails again", &by, ("two", missing), "refused").await;
                }
            }
            let whole = format!("BEGIN; {}; {missing}; COMMIT", writes("lost"));
            servers.expect(&mut wrong, "a whole text", &by, ("two", &whole), "refused").await;
            servers.expect(&mut wrong, "after it", &by, ("two", &writes(&format!("kept {at}"))), "done").await;
            let seen = (servers.seen("lost").await, servers.seen(&format!("kept {at}")).await);
            if seen != ("0".to_owned(), "1".to_owned()) {
                wrong.push(format!("{opens:?} : {seen:?} are there"));
            }
        }
        wrong
    })
    .await;
}

/// All the requests of an application can be one outside caller here. One which opens a transaction and does nothing else in its
/// text has it for its next ones. One which writes in it, and does not end it, is told so : nothing is lost without a word, and
/// nothing is written into what it left open.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_caller_has_a_transaction_they_opened_alone() {
    on_postgresql("caller_tx", async |servers| {
        let mut wrong = Vec::new();
        servers.instance("one", 1, true).await;
        servers.instance("three", 3, true).await;
        let (by, other) = (By::Caller("caller-tx"), By::Caller("caller-tx-other"));
        for opens in ["BEGIN", "/* now */ start transaction;", "BEGIN; SET LOCAL statement_timeout = 5000; SAVEPOINT a"]
        {
            for (ends, stays) in [("COMMIT", "1"), ("ROLLBACK", "0")] {
                let name = format!("{} {ends}", opens.len());
                servers.expect(&mut wrong, "opens", &by, ("three", opens), "done").await;
                servers.expect(&mut wrong, "writes", &by, ("three", &writes(&name)), "done").await;
                for somebody in [&other, &By::Request("caller-tx"), &By::Nobody] {
                    servers.at_once(&mut wrong, "another one", somebody, ("three", &counts(&name)), "0").await;
                    servers.expect(&mut wrong, "goes on", &by, ("three", &counts(&name)), "1").await;
                }
                servers.expect(&mut wrong, "ends", &by, ("three", ends), "done").await;
                let seen = servers.seen(&name).await;
                if seen != stays {
                    wrong.push(format!("{opens}, {ends} : {seen} are there"));
                }
            }
        }
        // It is not ended, and it wrote.
        for text in [
            format!("BEGIN; {}", writes("told")),
            format!("SELECT 1; START TRANSACTION; {}; SELECT 1", writes("told")),
            "BEGIN; SELECT name FROM here FOR UPDATE".to_owned(),
        ] {
            let said = servers.ask(&by, "one", &text).await;
            if !(said.starts_with("refused") && said.contains("COMMIT")) {
                wrong.push(format!("{text} : {said}"));
            }
            servers.at_once(&mut wrong, "after it", &by, ("one", &writes("next")), "done").await;
        }
        // It only reads : its answer is the one it always was.
        servers.expect(&mut wrong, "reads", &by, ("one", "BEGIN; SELECT 7 AS n"), "7").await;
        servers.at_once(&mut wrong, "after it", &by, ("one", &writes("next")), "done").await;
        servers.expect(&mut wrong, "fails", &by, ("one", "BEGIN; SELECT nothing FROM nowhere"), "refused").await;
        servers.at_once(&mut wrong, "after it", &by, ("one", &writes("next")), "done").await;
        servers
            .expect(&mut wrong, "is whole", &by, ("one", &format!("BEGIN; {}; COMMIT", writes("next"))), "done")
            .await;
        let seen = (servers.seen("told").await, servers.seen("next").await);
        if seen != ("0".to_owned(), "6".to_owned()) {
            wrong.push(format!("{seen:?} are there"));
        }
        wrong
    })
    .await;
}

/// A runner which sends a statement of the same request for each bunch of rows it is handed.
#[derive(Debug)]
pub(super) struct Asks {
    of: Arc<Sys>,
    statement: Document,
    said: parking_lot::Mutex<Vec<String>>,
    /// It takes so many bunches, and no more rows then.
    most: usize,
}

impl Asks {
    pub(super) fn of(sys: &Arc<Sys>, statement: Document, most: usize) -> Arc<Self> {
        Arc::new(Self { of: Arc::clone(sys), statement, said: parking_lot::Mutex::default(), most })
    }

    /// How many rows came each time, and what the statement said.
    pub(super) fn said(&self) -> Vec<String> {
        std::mem::take(&mut *self.said.lock())
    }
}

impl There for Asks {
    fn runtime(&self) -> &str {
        "node"
    }

    fn ask<'a>(&'a self, what: &'a str, of: Bson) -> BoxFuture<'a, Result<Bson, Wrong>> {
        Box::pin(async move {
            if what != "rows" {
                return Err(Wrong::said(&format!("the runner of the test does not do '{what}'")));
            }
            let rows = of.as_document().and_then(|of| of.get_array("rows").ok()).map_or(0, Vec::len);
            let asked = vec![Bson::Document(self.statement.clone())];
            let there: Arc<dyn There> = Arc::new(super::where_statements_run_tests::Runner);
            let called = self.of.call("system.executeQuery", asked, there).await;
            let mut said = self.said.lock();
            said.push(format!(
                "{rows} {}",
                called.outcome.map_or_else(|why| format!("refused : {why:?}"), |_| "done".to_owned())
            ));
            if said.len() < self.most { Ok(Bson::Null) } else { Err(Wrong::said("no more rows")) }
        })
    }
}

/// What API Maker reads and writes for the code of a request is in its transaction, by the APIs of the tables and by the ones
/// which hand the rows over as they arrive. A statement sent while such rows are read waits for none of them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_the_apis_of_the_tables_are_in_the_transaction_of_the_code() {
    on_postgresql("apis_tx", async |servers| {
        let mut wrong = Vec::new();
        servers.instance("two", 2, true).await;
        servers.opens_to_all("two").await;
        let holds = "json";
        servers.place.run(&format!("ALTER TABLE notes ADD more {holds}")).await;
        let database = servers.place.server.database.clone();
        let of = |more: Document| {
            let mut asked = doc! { "instance": "two", "database": &database, "collection": servers.notes() };
            asked.extend(more);
            vec![Bson::Document(asked)]
        };
        let statement = |query: &str| doc! { "instance": "two", "database": &database, "query": query };
        for (round, ends) in ["COMMIT", "ROLLBACK"].into_iter().enumerate() {
            let sys = Arc::new(servers.code(Some("apis-tx")));
            let call = async |name: &str, args: Vec<Bson>| {
                let there: Arc<dyn There> = Arc::new(super::where_statements_run_tests::Runner);
                let called = tokio::time::timeout(SOON, sys.call(name, args, there)).await;
                called.map_or_else(|_| "it waits".to_owned(), said_by)
            };
            let outside = async || {
                let answer = servers.place.call_as(("two", &database, servers.notes()), plain(K::Query), bson!({}));
                tokio::time::timeout(SOON, answer).await.unwrap_or_else(|_| "it waits".to_owned())
            };
            let id = i32::try_from(round).expect("a number") + 10;
            let mut expect = |what: &str, said: String, is: &dyn Fn(&str) -> bool| {
                if !is(&said) {
                    wrong.push(format!("{ends}, {what} : {said}"));
                }
            };
            call("system.executeQuery", vec![Bson::Document(statement(servers.opens()))]).await;
            // (Its columns are asked for before a row with a list is written : on the same connection.)
            let row = doc! { "saveData": { "id": id, "name": "mine", "more": [1, 2] } };
            let is_saved = |said: &str| said.contains("mine");
            expect("saves", call("db.gen.saveSingleOrMultipleGen", of(row)).await, &is_saved);
            expect("reads", call("db.gen.getAllGen", of(Document::new())).await, &|said| said.contains("mine"));
            let finds = doc! { "find": { "name": "mine" } };
            expect("queries", call("db.gen.queryGen", of(finds.clone())).await, &|said| said.contains("mine"));
            expect("counts", call("db.gen.countGen", of(finds)).await, &|said| said.contains('1'));
            let updates = doc! { "id": id.to_string(), "primaryKey": "id", "updateData": { "name": "mine again" } };
            expect("updates", call("db.gen.updateByIdGen", of(updates)).await, &|said| !said.contains("refused"));
            // With its values apart from the text.
            let mut apart = statement("");
            apart.insert(
                "query",
                doc! { "text": "UPDATE notes SET name = $1 WHERE id = $2", "values": ["mine again, by values", id] },
            );
            expect("updates", call("system.executeQuery", vec![Bson::Document(apart)]).await, &|said| {
                !said.contains("refused")
            });
            let query = vec![Bson::Document(statement("SELECT name FROM notes ORDER BY id DESC"))];
            expect("asks", call("system.executeQuery", query).await, &|said| said.contains("mine again, by values"));
            expect("somebody else asks", outside().await, &|said| said.contains("first") && !said.contains("mine"));
            // Rows which are handed over as they arrive, with a statement of the same request for each bunch of them.
            let asks = Asks::of(&sys, statement("SELECT 1 AS one"), usize::MAX);
            let streams =
                sys.call("db.gen.getAllByStreamGen", of(Document::new()), Arc::clone(&asks) as Arc<dyn There>);
            let streamed = tokio::time::timeout(SOON, streams).await.map_or_else(|_| "it waits".to_owned(), said_by);
            let said = asks.said();
            let of_two = |said: &[String]| matches!(said, [first] if first.starts_with("2 done"));
            expect("streams", format!("{streamed} {said:?}"), &|_| of_two(&said));
            expect("goes on", call("db.gen.getAllGen", of(Document::new())).await, &|said| said.contains("mine again"));
            call("system.executeQuery", vec![Bson::Document(statement(ends))]).await;
            let stays = ends == "COMMIT";
            expect("afterwards", outside().await, &|said| said.contains("mine again") == stays);
            call("system.executeQuery", vec![Bson::Document(statement(&format!("DELETE FROM notes WHERE id = {id}")))])
                .await;
        }
        wrong
    })
    .await;
}

/// More rows than one bunch are handed over in a transaction. What the code writes for each bunch is in the same transaction :
/// it is there with it, or gone with it. Code which wants no more rows goes on in its transaction.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_is_written_for_each_bunch_of_rows_is_in_the_transaction() {
    on_postgresql("rows_tx", async |servers| {
        let mut wrong = Vec::new();
        servers.instance("one", 1, true).await;
        let numbers = "SELECT 1000 + n, repeat('n', 40) FROM generate_series(1, 3500) AS n";
        servers.place.run(&format!("INSERT INTO notes (id, name) {numbers}")).await;
        let database = servers.place.server.database.clone();
        let of = || doc! { "instance": "one", "database": &database };
        let asks = |name: &str| {
            let mut asked = of();
            asked.insert("query", writes(name));
            asked
        };
        for (round, ends) in ["COMMIT", "ROLLBACK"].into_iter().enumerate() {
            for most in [usize::MAX, 1, 2] {
                let id: &'static str = ["rows-tx-commit", "rows-tx-rollback"][round];
                let (sys, by) = (Arc::new(servers.code(Some(id))), By::Request(id));
                let [each, mine] = ["each", "mine"].map(|name| format!("{name} {round} {}", most.min(9)));
                servers.turns(&mut wrong, "opens", &by, ("one", servers.opens())).await;
                servers.expect(&mut wrong, "writes", &by, ("one", &writes(&mine)), "done").await;
                let asks = Asks::of(&sys, asks(&each), most);
                let mut asked = of();
                asked.insert("collection", servers.notes());
                let there = Arc::clone(&asks) as Arc<dyn There>;
                let streams = sys.call("db.gen.getAllByStreamGen", vec![Bson::Document(asked)], there);
                let streamed =
                    tokio::time::timeout(SOON, streams).await.map_or_else(|_| "it waits".to_owned(), said_by);
                let said = asks.said();
                let all = ["1000 done", "1000 done", "1000 done", "501 done"];
                if said != all[..most.min(all.len())] {
                    wrong.push(format!("{}, {ends}, {most} : {said:?} : {streamed}", servers.place.server.kind));
                }
                let many = said.len().to_string();
                servers.expect(&mut wrong, "goes on", &by, ("one", &counts(&each)), &many).await;
                servers.expect(&mut wrong, "goes on", &by, ("one", &counts(&mine)), "1").await;
                let seen = (servers.seen(&each).await, servers.seen(&mine).await);
                if seen != ("0".to_owned(), "0".to_owned()) {
                    wrong.push(format!("before its end : {seen:?} are there"));
                }
                servers.turns(&mut wrong, "ends", &by, ("one", ends)).await;
                let seen = (servers.seen(&each).await, servers.seen(&mine).await);
                let is = if ends == "COMMIT" { (many, "1".to_owned()) } else { ("0".to_owned(), "0".to_owned()) };
                if seen != is {
                    wrong.push(format!("after {ends}, {most} : {seen:?} are there, not {is:?}"));
                }
            }
        }
        wrong
    })
    .await;
}

pub(super) fn said_by(called: am_sandbox::Called) -> String {
    match (called.written, called.outcome) {
        (Some(written), _) => String::from_utf8_lossy(&written.json).into_owned(),
        (None, Ok(value)) => value.to_string(),
        (None, Err(errors)) => format!("refused : {errors:?}"),
    }
}

/// Who is in a transaction is given nothing which was kept for others, and what they read is kept for nobody. What they wrote
/// makes the kept answers old once it is there, and only then ; and nothing which has to be read for that waits for the tables
/// they hold.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_kept_answers_know_nothing_of_a_transaction_until_it_is_committed() {
    on_postgresql("kept_tx", async |servers| {
        let mut wrong = Vec::new();
        servers.place.shop.keep_system(&[SystemApi::ExecutePlainQuery]).await;
        let (place, database) = (&servers.place, servers.place.server.database.as_str());
        let (by, other) = (By::Request("kept-tx"), By::Caller("kept-tx-other"));
        // (Whoever reads the table waits after one of these, and so does who asks what its view is made of.)
        let locks = "LOCK TABLE notes, all_notes";
        let asks = "SELECT name FROM notes WHERE id = 1";
        let shows = "SELECT name FROM all_notes WHERE id = 1";
        let ways = ["COMMIT", "ROLLBACK", "over"];
        for (round, ends) in ways.into_iter().enumerate() {
            let is_there = !matches!(ends, "ROLLBACK" | "over");
            place.run("UPDATE notes SET name = 'first' WHERE id = 1").await;
            place.shop.forget().await;
            for text in [asks, shows] {
                servers.expect(&mut wrong, "at first", &other, ("sql", text), "first").await;
            }
            let rows = place.rows("all_notes").await;
            let mut found = Vec::new();
            let steps = async {
                let wrong = &mut found;
                let new = format!("new {round}");
                for rolls_back in [true, false] {
                    servers.turns(wrong, ends, &by, ("sql", servers.opens())).await;
                    servers.expect(wrong, ends, &by, ("sql", locks), "done").await;
                    if rolls_back {
                        servers.turns(wrong, ends, &by, ("sql", "ROLLBACK")).await;
                    }
                }
                let writes = format!("UPDATE notes SET name = '{new}' WHERE id = 1");
                servers.expect(wrong, ends, &by, ("sql", &writes), "done").await;
                // (What it is asked is read, and its answer is no one for others.)
                for text in [asks, shows] {
                    servers.expect(wrong, "in it", &by, ("sql", text), &new).await;
                }
                let sys = servers.code(Some("kept-tx"));
                let row = doc! {
                    "instance": "sql", "database": database, "collection": servers.notes(),
                    "saveData": { "id": 100 + i32::try_from(round).expect("a number"), "name": format!("one more {round}") },
                };
                let there: Arc<dyn There> = Arc::new(super::where_statements_run_tests::Runner);
                let saved = sys.call("db.gen.saveSingleOrMultipleGen", vec![Bson::Document(row)], there).await;
                if let Err(why) = saved.outcome {
                    wrong.push(format!("{ends} : the row : {why:?}"));
                }
                // The others are given what is kept, which is what is there for them.
                for text in [asks, shows] {
                    servers.at_once(wrong, "meanwhile", &other, ("sql", text), "first").await;
                }
                let meanwhile = place.rows("all_notes").await;
                if meanwhile != rows {
                    wrong.push(format!("{ends}, meanwhile : {meanwhile}, not {rows}"));
                }
                match ends {
                    "over" => {
                        servers.is_over("kept-tx");
                        // (The lock goes with it.)
                        servers.ask(&By::Nobody, "sql", "SELECT count(*) FROM notes").await;
                    }
                    _ => servers.turns(wrong, ends, &by, ("sql", ends)).await,
                }
                let is = if is_there { &new } else { "first" };
                for text in [asks, shows] {
                    servers.at_once(wrong, &format!("after {ends}"), &other, ("sql", text), is).await;
                }
                let after = place.rows("all_notes").await;
                if (after != rows) != is_there {
                    wrong.push(format!("after {ends} : {after}"));
                }
                servers.is_over("kept-tx");
            };
            let is_done = tokio::time::timeout(SOON * 2, steps).await.is_ok();
            wrong.extend(found);
            if !is_done {
                wrong.push(format!("{ends} : it waits"));
                servers.is_over("kept-tx");
            }
        }
        wrong
    })
    .await;
}

/// Statements which name the database and ones which do not have connections of their own on PostgreSQL. What is sent with the name
/// is not in a transaction which was opened without it : it is there at once, and stays when the other one is rolled back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_transaction_is_not_the_one_of_statements_which_name_the_database_otherwise() {
    on_postgresql("other_name", async |servers| {
        let mut wrong = Vec::new();
        servers.instance("two", 2, true).await;
        let sys = servers.code(Some("other-name"));
        let said = async |database: &str, query: &str| {
            let there: Arc<dyn There> = Arc::new(super::where_statements_run_tests::Runner);
            let asked = doc! { "instance": "two", "database": database, "query": query };
            said_by(sys.call("system.executeQuery", vec![Bson::Document(asked)], there).await)
        };
        let named = servers.place.server.database.as_str();
        for (opens, writes_beside) in [("", named), (named, "")] {
            let [mine, beside] = ["mine", "beside"].map(|name| format!("{name} {}", opens.is_empty()));
            for (database, query) in
                [(opens, "BEGIN".to_owned()), (opens, writes(&mine)), (writes_beside, writes(&beside))]
            {
                let said = said(database, &query).await;
                if said.contains("refused") {
                    wrong.push(format!("{opens:?} : {query} : {said}"));
                }
            }
            for (step, is) in [("before its end", ["0", "1"]), ("after it", ["0", "1"])] {
                let seen = [servers.seen(&mine).await, servers.seen(&beside).await];
                if seen != is {
                    wrong.push(format!("{opens:?}, {step} : {seen:?} are there"));
                }
                said(opens, "ROLLBACK").await;
            }
        }
        wrong
    })
    .await;
}

/// The pools are made anew when an instance changes, also while a request is in its transaction : it goes on in it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_transaction_goes_on_when_the_pools_are_made_anew() {
    on_postgresql("anew_tx", async |servers| {
        let mut wrong = Vec::new();
        servers.instance("two", 2, true).await;
        let by = By::Request("anew-tx");
        for (ends, stays) in [("COMMIT", "2"), ("ROLLBACK", "2")] {
            servers.turns(&mut wrong, "opens", &by, ("two", servers.opens())).await;
            for _ in 0..2 {
                servers.expect(&mut wrong, "writes", &by, ("two", &writes("mine")), "done").await;
                servers.place.shop.app.engines.retire();
            }
            servers.turns(&mut wrong, ends, &by, ("two", ends)).await;
            let seen = servers.seen("mine").await;
            if seen != stays {
                wrong.push(format!("{ends} : {seen} are there"));
            }
        }
        wrong
    })
    .await;
}

/// A statement in a transaction can be given up half way, with the one who waits for it, or its connection is lost : the
/// transaction is over then, whoever sent it is told so once it goes on, and the place of the connection is free.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_transaction_whose_connection_is_lost_is_over() {
    on_postgresql("lost_tx", async |servers| {
        let mut wrong = Vec::new();
        servers.instance("one", 1, true).await;
        let by = By::Request("lost-tx");
        let next = By::Request("lost-tx-next");
        let (sleeps, number, ends) =
            ("SELECT pg_sleep(20)", "SELECT pg_backend_pid()", ("SELECT pg_terminate_backend(", ")"));
        for how in ["given up", "ended by the server"] {
            servers.turns(&mut wrong, "opens", &by, ("one", servers.opens())).await;
            servers.expect(&mut wrong, "writes", &by, ("one", &writes("lost")), "done").await;
            if how == "given up" {
                let sleeps = servers.ask(&by, "one", sleeps);
                assert!(tokio::time::timeout(Duration::from_millis(200), sleeps).await.is_err(), "it sleeps");
            } else {
                let number = servers.ask(&by, "one", number).await;
                servers.ask(&By::Nobody, "sql", &format!("{}{number}{}", ends.0, ends.1)).await;
            }
            // It is no statement which can be sent once more, on a connection which knows nothing of the transaction.
            servers.expect(&mut wrong, how, &by, ("one", &counts("lost")), "refused").await;
            servers.at_once(&mut wrong, how, &next, ("one", &writes("next")), "done").await;
            servers.at_once(&mut wrong, how, &by, ("one", &counts("lost")), "0").await;
        }
        let seen = (servers.seen("lost").await, servers.seen("next").await);
        if seen != ("0".to_owned(), "2".to_owned()) {
            wrong.push(format!("{seen:?} are there"));
        }
        wrong
    })
    .await;
}

/// What is set in a transaction holds for the statements of its request, by the rules of PostgreSQL : `ROLLBACK` takes it back,
/// for the ones on other connections too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_is_set_in_a_transaction_goes_with_it() {
    on_postgresql("sets_tx", async |servers| {
        let mut wrong = Vec::new();
        servers.instance("three", 3, true).await;
        let (by, other) = (By::Request("sets-tx"), By::Request("sets-tx-other"));
        let asks = "SELECT coalesce(current_setting('app.tenant', true), '')";
        for (ends, is) in [("ROLLBACK", "before"), ("COMMIT", "inside")] {
            for (statement, expected) in [
                ("SET app.tenant = 'before'", "done"),
                ("BEGIN", "done"),
                (asks, "before"),
                ("SET LOCAL app.tenant = 'local'", "done"),
                (asks, "local"),
                ("SET app.tenant = 'inside'", "done"),
                (asks, "inside"),
                (ends, "done"),
            ] {
                servers.expect(&mut wrong, ends, &by, ("three", statement), expected).await;
                servers.expect(&mut wrong, "another one", &other, ("three", asks), "").await;
            }
            // On whichever connection it runs.
            let all = join_all((0..9).map(|_| servers.ask(&by, "three", asks))).await;
            if all.iter().any(|said| said != is) {
                wrong.push(format!("after {ends} : {all:?}, not {is}"));
            }
        }
        wrong
    })
    .await;
}
