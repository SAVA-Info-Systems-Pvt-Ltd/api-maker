//! Where a statement somebody wrote runs (`executeQuery`, `execute-plain-query`, a script of the SQL page), when a table it
//! names has no database : in the one its own request went to (`USE two`), else in the one of the connection string. Never in
//! the one another request, another caller, a script or API Maker itself left the connection in which it gets from the pool.
//! (Two schemas of one database on PostgreSQL.)
//!
//! The tests need what the ones of [`super::kept_follow_tests`] need.

use std::sync::Arc;
use std::time::Duration;

use am_sandbox::{Calls as _, There, Wrong};
use bson::oid::ObjectId;
use bson::{Bson, Document, doc};
use futures_util::future::{BoxFuture, join_all};

use super::kept_follow_tests::{Place, on_every_server};
use crate::app::collection;
use crate::engine::script::{RunOptions, Statement};
use crate::request::ApiRequest;
use crate::sys::Sys;
use crate::system::SystemApi;

/// Asks which database a statement runs in.
pub(super) const WHERE: &str = "SELECT name FROM here";

/// How long a statement can take at the most.
const LONG: Duration = Duration::from_secs(20);

/// The runner of the code : its calls ask nothing of it.
#[derive(Debug)]
pub(super) struct Runner;

impl There for Runner {
    fn runtime(&self) -> &str {
        "node"
    }

    fn ask<'a>(&'a self, what: &'a str, _: Bson) -> BoxFuture<'a, Result<Bson, Wrong>> {
        Box::pin(async move { Err(Wrong::said(&format!("the runner of the test does not do '{what}'"))) })
    }
}

/// A server with two databases, each with a table `here` whose row says which one it is : `home`, where the connections begin,
/// and `two`.
pub(super) struct Servers {
    pub(super) place: Place,
    pub(super) home: String,
    pub(super) two: String,
    /// The database the statements are sent with : none, so it is the one of the connection string.
    named: String,
}

/// Who sends a statement.
pub(super) enum By {
    /// The code of the request with this id.
    Request(&'static str),
    /// Code which has no request.
    Run(Box<Sys>),
    /// The caller with this token, by the API `execute-plain-query`.
    Caller(&'static str),
    /// API Maker itself.
    Nobody,
}

impl Servers {
    /// `None` for a kind of database which is not one of `kinds`.
    pub(super) async fn of(place: Place, kinds: &[&str]) -> Option<Self> {
        if !kinds.contains(&place.server.kind) {
            place.close().await;
            return None;
        }
        let named = place.server.database.clone();
        let is_postgresql = place.server.kind == "POSTGRE_SQL_DB";
        let (home, two) = if is_postgresql {
            ("public".to_owned(), "two".to_owned())
        } else {
            (named.clone(), format!("{named}_two"))
        };
        let servers = Self { place, home, two, named: String::new() };
        if is_postgresql {
            servers.place.run("CREATE SCHEMA two").await;
        }
        for (database, name) in [(&servers.home, "home"), (&servers.two, "two")] {
            servers.fill(database, name).await;
        }
        Some(servers)
    }

    /// The statements are sent with the name of the database, as the calls of the APIs of its tables are. (On PostgreSQL the ones
    /// which name it have other connections than the ones which do not.)
    pub(super) fn naming_it(mut self) -> Self {
        self.named = self.place.server.database.clone();
        self
    }

    /// The table of a database.
    async fn fill(&self, database: &str, name: &str) {
        let table = self.table_in(database);
        self.place.run(&format!("CREATE TABLE {table} (name VARCHAR(20))")).await;
        self.place.run(&format!("INSERT INTO {table} (name) VALUES ('{name}')")).await;
    }

    fn is_postgresql(&self) -> bool {
        self.place.server.kind == "POSTGRE_SQL_DB"
    }

    /// The table `here` of a database, by its whole name.
    pub(super) fn table_in(&self, database: &str) -> String {
        if self.is_postgresql() { format!("{database}.here") } else { format!("`{database}`.here") }
    }

    /// An instance with a pool of its own, which has so many connections. `names_home` : its connection string names `home`.
    pub(super) async fn instance(&self, name: &str, connections: i32, names_home: bool) {
        let app = &self.place.shop.app;
        let of = doc! { "user": self.place.shop.account, "name": if names_home { "sql" } else { "server" } };
        let stored = app.meta.database().collection::<Document>(collection::INSTANCES);
        let mut instance = stored.find_one(of).await.expect("read").expect("the instance");
        let text = instance.get_str("connectionStringForTesting").expect("a text").trim_end_matches('/');
        // (A pool is for one text of a connection.)
        let text = format!("{text}{}?{name}", if names_home { "" } else { "/" });
        instance.extend(doc! {
            "_id": ObjectId::new(), "name": name, "maxPoolConnections": connections, "connectionStringForTesting": text,
        });
        self.place.shop.store(collection::INSTANCES, vec![instance]).await;
    }

    /// `g.sys` of code of a custom API.
    pub(super) fn code(&self, request: Option<&str>) -> Sys {
        let mut req = doc! { "headers": {}, "params": { "apiPath": "shop" } };
        if let Some(id) = request {
            req.insert("requestId", id);
        }
        Sys::new(Arc::clone(&self.place.shop.app), "CUSTOM_APIS", "shop", &req)
    }

    /// Runs a statement, and gives what it says : the text of its one value, else the error. One which waits for something for so
    /// long that nothing is to be expected any more is given up.
    pub(super) async fn ask(&self, by: &By, instance: &str, statement: &str) -> String {
        let said = tokio::time::timeout(LONG, self.said(by, instance, statement)).await;
        said.unwrap_or_else(|_| "refused : it waits".to_owned())
    }

    async fn said(&self, by: &By, instance: &str, statement: &str) -> String {
        let body = doc! { "instance": instance, "database": &self.named, "query": statement };
        let of_code = async |sys: &Sys| {
            let called = sys.call("system.executeQuery", vec![Bson::Document(body.clone())], Arc::new(Runner)).await;
            called.outcome.map_err(Bson::Array)
        };
        let said = match by {
            By::Request(id) => of_code(&self.code(Some(id))).await,
            By::Run(sys) => of_code(sys).await,
            By::Caller(token) => {
                let api = SystemApi::ExecutePlainQuery;
                let request = ApiRequest {
                    method: "POST".to_owned(),
                    url: format!("/api/system-api/shop{}", api.path()),
                    params: doc! { "apiPath": "shop" },
                    headers: doc! { "x-custom-authorization": *token },
                    body: Bson::Document(body.clone()),
                    remote_ip: "203.0.113.9".to_owned(),
                    request_id: uuid::Uuid::new_v4().to_string(),
                    ..ApiRequest::default()
                };
                let given = crate::system::call(&self.place.shop.app, request, api).await.expect("an answer");
                let super::Given::Envelope(mut envelope) = given else { panic!("{statement} : no envelope") };
                let is_done = envelope.get_bool("success").unwrap_or(false);
                let part = envelope.remove(if is_done { "data" } else { "errors" }).unwrap_or(Bson::Null);
                if is_done { Ok(part) } else { Err(part) }
            }
            By::Nobody => {
                let stored = self.place.shop.app.meta.database().collection::<Document>(collection::INSTANCES);
                let of = doc! { "user": self.place.shop.account, "name": instance };
                let instance = Arc::new(stored.find_one(of).await.expect("read").expect("the instance"));
                let (am, engine) = self.place.reach_by(&instance).await;
                let ran =
                    engine.plain(&self.place.shop.app, &am, &self.named, &Bson::String(statement.to_owned())).await;
                ran.map_err(|thrown| Bson::String(format!("{thrown:?}")))
            }
        };
        match said {
            Ok(Bson::Array(rows)) => {
                let value = rows.first().and_then(Bson::as_document).and_then(|row| row.values().next().cloned());
                value.map_or_else(|| "done".to_owned(), |value| am_value::js::value::to_text(&value))
            }
            Ok(_) => "done".to_owned(),
            Err(why) => format!("refused : {why}"),
        }
    }

    /// Says what is wrong when a statement does not say `expected`.
    pub(super) async fn expect(
        &self,
        wrong: &mut Vec<String>,
        what: &str,
        by: &By,
        asked: (&str, &str),
        expected: &str,
    ) {
        let said = self.ask(by, asked.0, asked.1).await;
        if !(said == expected || expected == "refused" && said.starts_with("refused")) {
            wrong.push(format!("{} : {what} : {} : {said}, not {expected}", self.place.server.kind, asked.1));
        }
    }

    /// The statement which goes to a database.
    pub(super) fn goes_to(&self, database: &str) -> String {
        if self.is_postgresql() { format!("SET search_path TO \"{database}\"") } else { format!("USE `{database}`") }
    }
}

pub(super) const EACH: [&str; 3] = ["MYSQL_DB", "MARIA_DB", "POSTGRE_SQL_DB"];
/// Their connections can be in no database, and in one somebody drops.
const WITH_NONE: [&str; 2] = ["MYSQL_DB", "MARIA_DB"];

/// A request goes to another database, and the connection goes back to its pool. Whoever gets it next is where they belong :
/// the request itself where it went, everybody else in the database of the connection string.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_statement_is_at_home_wherever_another_one_left_its_connection() {
    on_every_server("whose", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &EACH).await else { return wrong };
        for (instance, connections) in [("one", 1), ("three", 3)] {
            servers.instance(instance, connections, true).await;
            let (first, without_id) = (By::Request("first"), By::Run(Box::new(servers.code(None))));
            let others = [
                ("another request", By::Request("second")),
                ("code without a request", By::Run(Box::new(servers.code(None)))),
                ("a caller", By::Caller("somebody")),
                ("API Maker", By::Nobody),
            ];
            for (who, sender) in [("a request", &first), ("code without a request", &without_id)] {
                servers.expect(&mut wrong, who, sender, (instance, &servers.goes_to(&servers.two)), "done").await;
                servers.expect(&mut wrong, who, sender, (instance, WHERE), "two").await;
                for (other, by) in &others {
                    let after = format!("{instance}, {other} after {who}");
                    servers.expect(&mut wrong, &after, by, (instance, WHERE), "home").await;
                    let before = format!("{instance}, {who} after {other}");
                    servers.expect(&mut wrong, &before, sender, (instance, WHERE), "two").await;
                    // (What names its database runs on a connection wherever it is, and leaves it there.)
                    let table = servers.table_in(&servers.two);
                    let asks = format!("SELECT name FROM {table}");
                    servers.expect(&mut wrong, &after, by, (instance, &asks), "two").await;
                }
                servers.expect(&mut wrong, who, sender, (instance, &servers.goes_to(&servers.home)), "done").await;
                servers.expect(&mut wrong, who, sender, (instance, WHERE), "home").await;
            }
        }
        servers.place.close().await;
        wrong
    })
    .await;
}

/// The statements of a request run where one of them went, also when they run at the same time as others, on other connections
/// than the one which went there ; and so do the statements of all its code (a hook of the API, then the API).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_the_statements_of_a_request_run_where_one_of_them_went() {
    on_every_server("stays", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &EACH).await else { return wrong };
        servers.instance("three", 3, true).await;
        let goes = servers.goes_to(&servers.two);
        let without_id = By::Run(Box::new(servers.code(None)));
        for round in 0..5 {
            for (who, by) in [("a request", &By::Request("first")), ("code without one", &without_id)] {
                servers.expect(&mut wrong, who, by, ("three", &goes), "done").await;
                let (other, caller) = (By::Request("second"), By::Caller("somebody"));
                let all = (0..36).map(|at| [(by, "two"), (&other, "home"), (&caller, "home")][at % 3]);
                let said = join_all(all.map(async |(by, expected)| (servers.ask(by, "three", WHERE).await, expected)));
                let false_ones = said.await.into_iter().filter(|(said, expected)| said != expected).count();
                if false_ones > 0 {
                    wrong.push(format!("{} : {who}, round {round} : {false_ones} of 36", servers.place.server.kind));
                }
            }
        }
        servers.place.close().await;
        wrong
    })
    .await;
}

/// A caller who sends statements of their own finds a connection where they left it, also when others used it meanwhile. Nobody
/// else finds it there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_caller_finds_a_connection_where_they_left_it() {
    on_every_server("caller", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &EACH).await else { return wrong };
        servers.instance("one", 1, true).await;
        let (goes, back) = (servers.goes_to(&servers.two), servers.goes_to(&servers.home));
        let (first, second) = (By::Caller("first"), By::Caller("second"));
        let code = By::Request("first");
        servers.expect(&mut wrong, "the first", &first, ("one", &goes), "done").await;
        for by in [&second, &code, &By::Nobody, &second] {
            servers.expect(&mut wrong, "the first", &first, ("one", WHERE), "two").await;
            servers.expect(&mut wrong, "after the first", by, ("one", WHERE), "home").await;
        }
        // Who goes somewhere else leaves the first one out of it. (On PostgreSQL it is somewhere else also when somebody sets
        // what is there from the start.)
        servers.expect(&mut wrong, "the second goes home", &second, ("one", &back), "done").await;
        let is = if servers.is_postgresql() { "home" } else { "two" };
        servers.expect(&mut wrong, "the first after the second", &first, ("one", WHERE), is).await;
        servers.expect(&mut wrong, "the first goes home", &first, ("one", &back), "done").await;
        servers.expect(&mut wrong, "the first at home", &first, ("one", WHERE), "home").await;
        servers.expect(&mut wrong, "the second goes", &second, ("one", &goes), "done").await;
        servers.expect(&mut wrong, "the first after the second went", &first, ("one", WHERE), "home").await;
        servers.expect(&mut wrong, "the second", &second, ("one", WHERE), "two").await;
        servers.place.close().await;
        wrong
    })
    .await;
}

/// All the pools are made anew when an instance is saved, or a table in the admin panel. A request which is on its way stays where
/// it went, and everybody else at home.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_request_stays_where_it_went_when_the_pools_are_made_anew() {
    on_every_server("anew", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &EACH).await else { return wrong };
        servers.instance("two", 2, true).await;
        let made_anew = || servers.place.shop.app.engines.retire();
        let (without_id, other) = (By::Run(Box::new(servers.code(None))), By::Request("anew-other"));
        for (who, by) in [("a request", &By::Request("anew")), ("code without one", &without_id)] {
            for (database, is) in [(&servers.two, "two"), (&servers.home, "home")] {
                servers.expect(&mut wrong, who, by, ("two", &servers.goes_to(database)), "done").await;
                for _ in 0..2 {
                    made_anew();
                    servers.expect(&mut wrong, "another one", &other, ("two", WHERE), "home").await;
                    servers.expect(&mut wrong, who, by, ("two", WHERE), is).await;
                }
            }
        }
        servers.place.close().await;
        wrong
    })
    .await;
}

/// A connection string can name no database : the connections of such a pool are in none, and are there again for everybody
/// but the one who went somewhere.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_connection_which_begins_in_no_database_is_in_none_again() {
    on_every_server("none", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &WITH_NONE).await else { return wrong };
        servers.instance("one", 1, false).await;
        let (first, second) = (By::Request("first"), By::Request("second"));
        let asks = "SELECT DATABASE()";
        servers.expect(&mut wrong, "at first", &first, ("one", asks), "null").await;
        for goes in [servers.goes_to(&servers.two), servers.goes_to(&servers.home)] {
            let is = if goes.contains(&servers.two) { &servers.two } else { &servers.home };
            servers.expect(&mut wrong, "the first", &first, ("one", &goes), "done").await;
            for by in [&second, &By::Caller("somebody"), &By::Nobody] {
                servers.expect(&mut wrong, "after the first", by, ("one", asks), "null").await;
                servers.expect(&mut wrong, "after the first", by, ("one", WHERE), "refused").await;
                servers.expect(&mut wrong, "the first", &first, ("one", asks), is).await;
            }
        }
        // A caller finds the connection where they left it, also once it was taken out of there for somebody else.
        let caller = By::Caller("first");
        servers.expect(&mut wrong, "a caller", &caller, ("one", &servers.goes_to(&servers.two)), "done").await;
        for by in [&second, &By::Caller("somebody"), &By::Nobody] {
            servers.expect(&mut wrong, "after a caller", by, ("one", asks), "null").await;
            servers.expect(&mut wrong, "a caller", &caller, ("one", WHERE), "two").await;
        }
        servers.place.close().await;
        wrong
    })
    .await;
}

/// A database can be dropped while connections are in it. Whoever dropped the one they went to is in none, everybody else is
/// at home ; and when it was the one of the connection string, it can be made again, by whomever, and everybody is in it again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_database_which_is_dropped_takes_nobody_with_it() {
    on_every_server("dropped", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &WITH_NONE).await else { return wrong };
        servers.instance("one", 1, true).await;
        let (first, second) = (By::Request("first"), By::Request("second"));
        let asks = "SELECT DATABASE()";
        let three = format!("{}_three", servers.home);
        for (drops, by) in
            [("DROP DATABASE", &first), ("/* now */ drop schema if exists", &By::Run(Box::new(servers.code(None))))]
        {
            for statement in
                [&format!("CREATE DATABASE {three}"), &servers.goes_to(&three), &format!("{drops} {three}")]
            {
                servers.expect(&mut wrong, "who drops", by, ("one", statement), "done").await;
            }
            servers.expect(&mut wrong, "who dropped it", by, ("one", asks), "null").await;
            servers.expect(&mut wrong, "another one", &second, ("one", WHERE), "home").await;
            servers.expect(&mut wrong, "who dropped it", by, ("one", WHERE), "refused").await;
            servers.expect(&mut wrong, "who dropped it", by, ("one", &servers.goes_to(&servers.two)), "done").await;
            servers.expect(&mut wrong, "who went on", by, ("one", WHERE), "two").await;
        }
        // Somebody else drops the database a request went to : it is told so, and is not taken elsewhere.
        for statement in [&format!("CREATE DATABASE {three}"), &servers.goes_to(&three)] {
            servers.expect(&mut wrong, "who goes", &first, ("one", statement), "done").await;
        }
        servers.expect(&mut wrong, "who drops it", &second, ("one", &format!("DROP DATABASE {three}")), "done").await;
        servers.expect(&mut wrong, "who was there", &first, ("one", WHERE), "refused").await;

        // The database of the connection string is made anew : by the one who dropped it, by another one, and by one who left
        // it before.
        let makes = format!("CREATE DATABASE {}", servers.home);
        let drops = format!("DROP DATABASE {}", servers.home);
        let (third, away) = (By::Request("third"), By::Request("away"));
        servers.expect(&mut wrong, "who is away", &away, ("one", &servers.goes_to(&servers.two)), "done").await;
        for (what, drop_by, make_by) in [
            ("the same one", &second, &second),
            ("another one", &second, &third),
            ("a caller", &By::Caller("somebody"), &By::Caller("somebody")),
            ("one who is away", &away, &away),
            ("API Maker", &By::Nobody, &By::Nobody),
        ] {
            servers.expect(&mut wrong, what, drop_by, ("one", &drops), "done").await;
            servers.expect(&mut wrong, what, make_by, ("one", &makes), "done").await;
            for (who, by) in [("who dropped it", drop_by), ("who made it", make_by), ("another one", &third)] {
                if std::ptr::eq(by, &raw const away) {
                    continue;
                }
                servers.expect(&mut wrong, &format!("{what}, {who}"), by, ("one", asks), &servers.home).await;
            }
            servers.expect(&mut wrong, what, &away, ("one", WHERE), "two").await;
        }
        servers.place.close().await;
        wrong
    })
    .await;
}

/// The server can end a connection while it waits in its pool, wherever it was left. The next statement finds another one, and
/// runs where it belongs.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_connection_which_was_ended_takes_nobody_with_it() {
    on_every_server("ended", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &EACH).await else { return wrong };
        servers.instance("one", 1, true).await;
        let (first, second, aside) = (By::Request("first"), By::Request("second"), By::Request("aside"));
        let (numbers, ends, closes, open) = if servers.is_postgresql() {
            let open = "SELECT count(*) FROM pg_stat_activity WHERE pid =";
            ("SELECT pg_backend_pid()", "SELECT pg_terminate_backend(", ")", open)
        } else {
            let open = "SELECT COUNT(*) FROM information_schema.processlist WHERE id =";
            ("SELECT CONNECTION_ID()", "KILL ", "", open)
        };
        // (The first one has the only connection of its pool, and another pool ends it.)
        let end = async || {
            let number = servers.ask(&first, "one", numbers).await;
            servers.ask(&aside, "sql", &format!("{ends}{number}{closes}")).await;
            while servers.ask(&aside, "sql", &format!("{open} {number}")).await != "0" {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        let many = async |name: &str| {
            let counts = format!("SELECT COUNT(*) FROM {}", servers.table_in(name));
            servers.ask(&aside, "sql", &counts).await
        };
        let (goes, back) = (servers.goes_to(&servers.two), servers.goes_to(&servers.home));
        let adds = "INSERT INTO here (name) VALUES ('home')";

        servers.expect(&mut wrong, "who goes", &first, ("one", &goes), "done").await;
        end().await;
        servers.expect(&mut wrong, "another one", &second, ("one", WHERE), "home").await;
        servers.expect(&mut wrong, "who went", &first, ("one", WHERE), "two").await;
        end().await;
        servers.expect(&mut wrong, "who went", &first, ("one", WHERE), "two").await;
        end().await;
        servers.expect(&mut wrong, "another one adds a row", &second, ("one", adds), "done").await;
        assert_eq!((many(&servers.home).await, many(&servers.two).await), ("2".to_owned(), "1".to_owned()));

        servers.expect(&mut wrong, "who comes home", &first, ("one", &back), "done").await;
        end().await;
        servers.expect(&mut wrong, "at home", &second, ("one", WHERE), "home").await;
        end().await;
        servers.expect(&mut wrong, "at home, a row is added", &second, ("one", adds), "done").await;
        assert_eq!(many(&servers.home).await, "3");
        servers.place.close().await;
        wrong
    })
    .await;
}

/// API Maker reads the catalog of a database. Nobody finds the connection there, and the panel can remove the database
/// afterwards.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_who_looks_at_a_database_leaves_nobody_in_it() {
    on_every_server("looks", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &WITH_NONE).await else { return wrong };
        servers.instance("one", 1, true).await;
        servers.instance("three", 3, true).await;
        let app = &servers.place.shop.app;
        let stored = app.meta.database().collection::<Document>(collection::INSTANCES);
        for name in ["one", "three"] {
            let of = doc! { "user": servers.place.shop.account, "name": name };
            let instance = Arc::new(stored.find_one(of).await.expect("read").expect("the instance"));
            let (am, engine) = servers.place.reach_by(&instance).await;
            let (catalog, two, table) = (engine.catalog(), servers.two.as_str(), "here");
            let goes = By::Request("goes");
            servers.expect(&mut wrong, "who goes", &goes, (name, &servers.goes_to(two)), "done").await;
            for looks in 0..6 {
                let looked = match looks {
                    0 => catalog.fields(app, &am, two, table).await.map(drop),
                    1 => catalog.indexes(app, &am, two, table).await.map(drop),
                    2 => catalog.table_changes(app, &am, two, None).await.map(drop),
                    3 => catalog.stats(app, &am, two, table).await.map(drop),
                    4 => catalog.rows_up_to(app, &am, two, table, 10).await.map(drop),
                    _ => catalog.collections(app, &am, two).await.map(drop),
                };
                looked.unwrap_or_else(|thrown| panic!("{looks} : {thrown:?}"));
                for by in [
                    &By::Request("another"),
                    &By::Caller("somebody"),
                    &By::Run(Box::new(servers.code(None))),
                    &By::Nobody,
                ] {
                    servers.expect(&mut wrong, &format!("{name}, after {looks}"), by, (name, WHERE), "home").await;
                }
                servers.expect(&mut wrong, &format!("{name}, after {looks}"), &goes, (name, WHERE), "two").await;
            }
            // The connections nothing runs on are in it, or were a moment ago.
            catalog.stats(app, &am, two, table).await.expect("looked");
            if let Err(thrown) = catalog.remove_database(app, &am, two).await {
                wrong.push(format!("{} : {name}, removed : {thrown:?}", servers.place.server.kind));
            }
            servers.expect(&mut wrong, "after it was removed", &By::Request("another"), (name, WHERE), "home").await;
            for sql in [
                format!("CREATE DATABASE {two}"),
                format!("CREATE TABLE {} (name VARCHAR(20))", servers.table_in(two)),
                format!("INSERT INTO {} (name) VALUES ('two')", servers.table_in(two)),
            ] {
                servers.expect(&mut wrong, "made again", &By::Request("another"), (name, &sql), "done").await;
            }
        }
        servers.place.close().await;
        wrong
    })
    .await;
}

/// The catalog of the panel removes a database, on a connection which can be in it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_database_the_panel_removed_is_everybodys_again_once_it_is_made() {
    on_every_server("removed", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &WITH_NONE).await else { return wrong };
        servers.instance("one", 1, true).await;
        let app = &servers.place.shop.app;
        let stored = app.meta.database().collection::<Document>(collection::INSTANCES);
        let of = doc! { "user": servers.place.shop.account, "name": "one" };
        let instance = Arc::new(stored.find_one(of).await.expect("read").expect("the instance"));
        let (am, engine) = servers.place.reach_by(&instance).await;
        servers.expect(&mut wrong, "before", &By::Request("first"), ("one", WHERE), "home").await;
        engine.catalog().remove_database(app, &am, &servers.home).await.expect("removed");
        let makes = format!("CREATE DATABASE {}", servers.home);
        servers.expect(&mut wrong, "who makes it", &By::Request("first"), ("one", &makes), "done").await;
        for by in [&By::Request("first"), &By::Request("second"), &By::Caller("somebody"), &By::Nobody] {
            servers.expect(&mut wrong, "afterwards", by, ("one", "SELECT DATABASE()"), &servers.home).await;
        }
        servers.place.close().await;
        wrong
    })
    .await;
}

/// Whether something was done before it was given up. (The timers of Tokio count in milliseconds, which is longer than a
/// statement takes.)
async fn is_done_within(time: Duration, what: impl Future) -> bool {
    let begun = std::time::Instant::now();
    let is_over = async {
        while begun.elapsed() < time {
            tokio::task::yield_now().await;
        }
    };
    tokio::select! {
        biased;
        _ = what => true,
        () = is_over => false,
    }
}

/// A statement which goes somewhere can be given up on the way, by a request which takes too long : then nobody knows where
/// its connection is, and the next one is taken to where it belongs.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_statement_which_was_given_up_leaves_nobody_elsewhere() {
    on_every_server("given_up", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &EACH).await else { return wrong };
        servers.instance("one", 1, true).await;
        let (goes, first, second) = (servers.goes_to(&servers.two), By::Request("first"), By::Request("second"));
        servers.expect(&mut wrong, "at first", &second, ("one", WHERE), "home").await;
        let mut done = 0;
        for micros in (0..3_000).step_by(20) {
            let going = servers.ask(&first, "one", &goes);
            done += usize::from(is_done_within(Duration::from_micros(micros), going).await);
            servers.expect(&mut wrong, &format!("after {micros} µs"), &second, ("one", WHERE), "home").await;
        }
        if !(1..150).contains(&done) {
            wrong.push(format!("{} : {done} of 150 were not given up", servers.place.server.kind));
        }
        servers.place.close().await;
        wrong
    })
    .await;
}

/// What a script of the SQL page leaves its connection in is nothing to anybody, and what others left is nothing to a script.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_script_leaves_nobody_elsewhere() {
    on_every_server("script", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &EACH).await else { return wrong };
        servers.instance("one", 1, true).await;
        let app = &servers.place.shop.app;
        let stored = app.meta.database().collection::<Document>(collection::INSTANCES);
        let of = doc! { "user": servers.place.shop.account, "name": "one" };
        let instance = Arc::new(stored.find_one(of).await.expect("read").expect("the instance"));
        let (am, engine) = servers.place.reach_by(&instance).await;
        let is_postgresql = servers.is_postgresql();
        let run = async |database: &str, texts: &[&str]| {
            let statements: Vec<Statement> = texts.iter().map(|text| Statement::Sql((*text).to_owned())).collect();
            let options = RunOptions { stop_on_error: true, atomic: false };
            // (There both are in one database.)
            let is_in_it = is_postgresql && *database == servers.home;
            let database = if is_in_it { &servers.place.server.database } else { database };
            engine.catalog().run_script(app, &am, database, &statements, options).await
        };
        let (first, second) = (By::Request("first"), By::Request("second"));
        let (home, two) = (servers.home.as_str(), servers.two.as_str());
        let (goes, back) = (servers.goes_to(two), servers.goes_to(home));
        let note = |name: &str| format!("UPDATE here SET name = '{name}'");
        let one = "SELECT 1";
        for (database, texts, written) in [
            (two, vec![one], None),
            (home, vec![goes.as_str(), one], None),
            (home, vec![goes.as_str(), "not a statement"], None),
            (two, vec![back.as_str(), one], None),
            // (Where its own statements run.)
            (home, vec!["UPDATE here SET name = 'by a script'"], Some(home)),
            (two, vec!["UPDATE here SET name = 'by a script'"], Some(two)),
            (home, vec![goes.as_str(), "UPDATE here SET name = 'by a script'"], Some(two)),
        ] {
            if is_postgresql && database == two {
                continue;
            }
            servers.expect(&mut wrong, "who goes", &first, ("one", &goes), "done").await;
            let what = format!("{database}, {texts:?}");
            run(database, &texts).await.expect("a report");
            if let Some(database) = written {
                let asks = format!("SELECT name FROM {}", servers.table_in(database));
                servers.expect(&mut wrong, &what, &second, ("one", &asks), "by a script").await;
                let name = if database == home { "home" } else { "two" };
                let by_name = note(name).replace("here", &servers.table_in(database));
                servers.expect(&mut wrong, &what, &second, ("one", &by_name), "done").await;
            }
            servers.expect(&mut wrong, &format!("{what}, another one"), &second, ("one", WHERE), "home").await;
            run(database, &texts).await.expect("a report");
            if let Some(database) = written {
                let name = if database == home { "home" } else { "two" };
                let by_name = note(name).replace("here", &servers.table_in(database));
                servers.expect(&mut wrong, &what, &second, ("one", &by_name), "done").await;
            }
            servers.expect(&mut wrong, &format!("{what}, who went"), &first, ("one", WHERE), "two").await;
        }
        // A script for a database which is not there is refused before it begins. (The connection string of PostgreSQL names the
        // one of all its statements.)
        let refused = run("am_there_is_no_such_database", &[one]).await;
        let is_refused = refused.as_ref().map_or(true, |report| report.first_error().is_some());
        if !is_refused && !is_postgresql {
            wrong.push(format!("{} : a script for a database which is not there", servers.place.server.kind));
        }
        servers.expect(&mut wrong, "after a refused script", &second, ("one", WHERE), "home").await;
        servers.place.close().await;
        wrong
    })
    .await;
}

/// The texts which go somewhere, however they are written, and the ones which only look so.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_statement_goes_somewhere_however_it_is_written() {
    on_every_server("written_so", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &EACH).await else { return wrong };
        servers.instance("one", 1, true).await;
        let two = &servers.two;
        let mut goes = vec![format!("use {two}"), format!("/* first */ USE {two} -- then")];
        // What else such a text says : it goes there all the same.
        let mut says: Vec<(String, &str)> = Vec::new();
        if servers.is_postgresql() {
            goes = vec![
                format!("set Search_Path = {two}, public"),
                format!("/* first */ SET SESSION search_path TO '{two}' -- then"),
                format!("SET SCHEMA '{two}'"),
                format!("SET ROLE NONE; SET search_path TO {two}; SET statement_timeout = 0"),
                format!("BEGIN; SET search_path TO {two}; COMMIT"),
                format!("DO $$ BEGIN SET search_path TO {two}; END $$"),
                format!("DO $$ BEGIN EXECUTE format('SET search_path TO %I', '{two}'); END $$"),
            ];
            says.push((format!("SELECT set_config('search_path', '{two}', false)"), "two"));
            says.push((format!("SET search_path TO {two}; SELECT name FROM here"), "two"));
            says.push((format!("SELECT name FROM here; SET search_path TO {two}"), "home"));
            says.push((format!("SET search_path TO {two}; COMMIT; SELECT * FROM there_is_no_such_table"), "refused"));
        } else {
            goes.push(format!("  USE\n\t`{two}` ;"));
            goes.push(format!("-- first\n# second\nUSE {two};"));
            goes.push(format!("/*!50000 USE {two} */"));
        }
        if servers.place.server.kind == "MARIA_DB" {
            goes.push(format!("/*M!100100 USE {two} */"));
            goes.push(format!("EXECUTE IMMEDIATE 'USE {two}'"));
            goes.push(format!("BEGIN NOT ATOMIC EXECUTE IMMEDIATE 'USE {two}'; END"));
            goes.push(format!("IF 1 = 1 THEN EXECUTE IMMEDIATE 'USE {two}'; END IF"));
        }
        let (first, second) = (By::Request("first"), By::Request("second"));
        let back = servers.goes_to(&servers.home);
        says.extend(goes.into_iter().map(|text| (text, "done")));
        for (text, said) in &says {
            servers.expect(&mut wrong, "who goes", &first, ("one", text), said).await;
            servers.expect(&mut wrong, &format!("another one after {text}"), &second, ("one", WHERE), "home").await;
            servers.expect(&mut wrong, &format!("who went by {text}"), &first, ("one", WHERE), "two").await;
            servers.expect(&mut wrong, "who goes back", &first, ("one", &back), "done").await;
            servers.expect(&mut wrong, "who went back", &first, ("one", WHERE), "home").await;
        }
        // Who can not go somewhere stays where they are.
        let nowhere = if servers.is_postgresql() {
            // (What a text did which fails is undone.)
            format!("SET search_path TO {two}; SELECT * FROM there_is_no_such_table")
        } else {
            "USE am_there_is_no_such_database".to_owned()
        };
        let nowhere = nowhere.as_str();
        for (before, is) in [(None, "home"), (Some(servers.goes_to(two)), "two")] {
            if let Some(goes) = before {
                servers.expect(&mut wrong, "who goes", &first, ("one", &goes), "done").await;
            }
            servers.expect(&mut wrong, "who can not go", &first, ("one", nowhere), "refused").await;
            servers.expect(&mut wrong, "who could not go", &first, ("one", WHERE), is).await;
            servers.expect(&mut wrong, "another one", &second, ("one", nowhere), "refused").await;
            servers.expect(&mut wrong, "another one", &second, ("one", WHERE), "home").await;
        }
        // A hint for an index is no way to go, nor is a name, nor a text which comes back by itself.
        servers.expect(&mut wrong, "who goes", &first, ("one", &servers.goes_to(two)), "done").await;
        let back_by_itself = format!("BEGIN; SET LOCAL search_path TO {}; COMMIT", servers.home);
        let (texts, said) = if servers.is_postgresql() {
            (["SELECT name AS set FROM here", back_by_itself.as_str()], ["two", "done"])
        } else {
            servers.place.run(&format!("CREATE INDEX by_name ON {} (name)", servers.table_in(two))).await;
            (["SELECT name AS `use` FROM here", "SELECT name FROM here USE INDEX (by_name)"], ["two", "two"])
        };
        for (text, said) in texts.into_iter().zip(said) {
            servers.expect(&mut wrong, "a hint", &first, ("one", text), said).await;
            servers.expect(&mut wrong, "after a hint", &first, ("one", WHERE), "two").await;
        }
        servers.place.close().await;
        wrong
    })
    .await;
}
