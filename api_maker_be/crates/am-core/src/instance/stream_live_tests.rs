//! Rows as they arrive, for code, on real servers of every kind of database : the code of a custom API calls
//! `g.sys.db.gen.getAllByStreamGen` and `queryByStreamGen` ([`crate::sys`]), the rows come from the database a bunch
//! at a time ([`super::stream::deliver`]), and each bunch is handed to the runner of the code as the frame of a runner
//! carries it ([`am_sandbox::There`]). The runner of the test reads each bunch the way the runner of JavaScript reads
//! it : JSON which keeps the kinds of the values.
//!
//! What is checked, on 2,345 rows (three bunches) :
//!
//! - every row arrives once, in the order of the query, a bunch of 1,000 rows at a time ;
//! - each row is what the code gets of the same row from `getAllGen` : the same values, in both forms ;
//! - the query is the one of the call : `find`, `sort`, `skip`, `limit`, `select`, in the query string of a get all
//!   and in the body of a query ;
//! - a query which matches nothing hands nothing over, and the call is answered ;
//! - what the function of the code throws ends the call with it, and no bunch is handed over after it ;
//! - references (`deep`) and the case of the names (`x-am-response-case`) are in every row, as `getAllGen` has them.
//!
//! API Maker's own database is an embedded store of each test. Each kind runs when its variable is set (the scratch
//! servers of `scripts/test-all/services.sh`) :
//!
//! ```sh
//! AM_TEST_MONGODB='mongodb://127.0.0.1:27197/am_test_all?replicaSet=rs0&directConnection=true' \
//! AM_TEST_MYSQL='mysql://root:scratch@127.0.0.1:33417' AM_TEST_MARIADB='mysql://root:scratch@127.0.0.1:33418' \
//! AM_TEST_POSTGRESQL='postgres://postgres:scratch@127.0.0.1:54417/postgres' \
//! CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm cargo test -p am-core --lib instance::stream_live_tests
//! ```

use std::sync::Arc;

use am_sandbox::{Called, Calls as _, There, Wrong};
use am_value::js::value::{as_number, to_text};
use bson::oid::ObjectId;
use bson::{Bson, Document, bson, doc};
use futures_util::future::BoxFuture;

use crate::app::{App, collection};
use crate::rows::BUNCH;
use crate::sys::Sys;

/// The rows of the table of items : three bunches, the last one not full.
const ITEMS: i64 = 2345;
/// What the code names the rows of a stream with (`{ "$rows": … }`) : the runner finds its function by it.
const TO: i32 = 7;

/// A kind of database the test runs on, with the tables it makes there.
struct Server {
    /// The type of the instance (`EInstanceType`).
    kind: &'static str,
    /// What the instance connects with.
    connection: String,
    /// The database, as the calls of the code name it.
    database: String,
    /// The table of items and the one of their categories, as the calls of the code name them.
    items: String,
    categories: String,
    /// The column of the primary key.
    key: &'static str,
    /// The statements which make the tables and their rows, each run in the database it names.
    setup: Vec<(String, String)>,
    /// The statements which remove what the test made.
    gone: Vec<(String, String)>,
}

/// The numbers from 1 to [`ITEMS`] as the rows of a statement : four tables of ten digits, crossed, `numbers.n`.
fn numbers(digits: &dyn Fn(&str) -> String) -> String {
    format!(
        "(SELECT a.n * 1000 + b.n * 100 + c.n * 10 + d.n + 1 AS n FROM {} CROSS JOIN {} CROSS JOIN {} CROSS JOIN {}) numbers WHERE numbers.n <= {ITEMS}",
        digits("a"),
        digits("b"),
        digits("c"),
        digits("d")
    )
}

impl Server {
    /// MySQL and MariaDB : a database of the test with the two tables.
    fn mysql(kind: &'static str, connection: String, tag: &str) -> Self {
        let database = format!("am_st_{}_{tag}", std::process::id());
        let digits = |alias: &str| {
            let rows: Vec<String> = (0..10).map(|n| format!("SELECT {n} AS n")).collect();
            format!("({}) {alias}", rows.join(" UNION ALL "))
        };
        let items = format!(
            "INSERT INTO `{database}`.items (id, n, item_name, price, made_at, category_id, note) SELECT n, n, CONCAT('item ', n), n * 1.25, TIMESTAMP('2024-01-01 00:00:00') + INTERVAL n MINUTE, n % 3 + 1, IF(n % 10 = 0, NULL, CONCAT('note ', n)) FROM {}",
            numbers(&digits)
        );
        Self {
            kind,
            connection,
            database: database.clone(),
            items: "items".to_owned(),
            categories: "categories".to_owned(),
            key: "id",
            setup: vec![
                (String::new(), format!("DROP DATABASE IF EXISTS `{database}`")),
                (String::new(), format!("CREATE DATABASE `{database}`")),
                (
                    String::new(),
                    format!("CREATE TABLE `{database}`.categories (id INT PRIMARY KEY, title VARCHAR(40))"),
                ),
                (
                    String::new(),
                    format!(
                        "INSERT INTO `{database}`.categories (id, title) VALUES (1, 'category 1'), (2, 'category 2'), (3, 'category 3')"
                    ),
                ),
                (
                    String::new(),
                    format!(
                        "CREATE TABLE `{database}`.items (id INT PRIMARY KEY, n INT, item_name VARCHAR(40), price DECIMAL(10, 2), made_at DATETIME(3), category_id INT, note VARCHAR(40))"
                    ),
                ),
                (String::new(), items),
            ],
            gone: vec![(String::new(), format!("DROP DATABASE IF EXISTS `{database}`"))],
        }
    }

    /// PostgreSQL : a schema of the test in the database of the connection string.
    fn postgresql(connection: String) -> Self {
        let schema = format!("am_st_{}", std::process::id());
        let database = connection.rsplit_once('/').map_or("postgres", |(_, database)| database).to_owned();
        let at = |sql: String| (database.clone(), sql);
        Self {
            kind: "POSTGRE_SQL_DB",
            connection,
            database: database.clone(),
            items: format!("{schema}.items"),
            categories: format!("{schema}.categories"),
            key: "id",
            setup: vec![
                at(format!("DROP SCHEMA IF EXISTS {schema} CASCADE")),
                at(format!("CREATE SCHEMA {schema}")),
                at(format!("CREATE TABLE {schema}.categories (id integer PRIMARY KEY, title varchar(40))")),
                at(format!(
                    "INSERT INTO {schema}.categories SELECT n, 'category ' || n FROM generate_series(1, 3) AS n"
                )),
                at(format!(
                    "CREATE TABLE {schema}.items (id integer PRIMARY KEY, n integer, item_name varchar(40), price numeric(10, 2), made_at timestamp(3), category_id integer, note varchar(40))"
                )),
                at(format!(
                    "INSERT INTO {schema}.items SELECT n, n, 'item ' || n, n * 1.25, timestamp '2024-01-01 00:00:00' + n * interval '1 minute', n % 3 + 1, CASE WHEN n % 10 = 0 THEN NULL ELSE 'note ' || n END FROM generate_series(1, {ITEMS}) AS n"
                )),
            ],
            gone: vec![(database, format!("DROP SCHEMA IF EXISTS {schema} CASCADE"))],
        }
    }

    /// MongoDB : a database of the test on the server `AM_TEST_MONGODB`. Its documents have numbers for ids, as the
    /// rows of the other kinds have, and hold what only documents hold : ids, lists, objects.
    fn mongodb(connection: String, tag: &str) -> Self {
        Self {
            kind: "MONGO_DB",
            connection,
            database: format!("am_st_{tag}_{}", std::process::id()),
            items: "items".to_owned(),
            categories: "categories".to_owned(),
            key: "_id",
            setup: Vec::new(),
            gone: Vec::new(),
        }
    }

    fn is_mongodb(&self) -> bool {
        self.kind == "MONGO_DB"
    }
}

/// The runner of the code, as the backend sees it : what it is asked comes as the text a frame carries, read the way
/// the runner reads it, and its function takes the rows. It can throw, as the function of the code does.
#[derive(Debug)]
struct Runner {
    /// What is written for it reaches it as it is, as it reaches a runner over its link ([`There::takes_written`]) :
    /// the rows come written once, in its form. Else they come as values, which are written for it.
    written: bool,
    /// The bunch (from 1) whose rows make the function throw, and what it throws.
    fails: Option<(usize, Wrong)>,
    /// What each bunch was handed with : the text of the frame, as it came.
    handed: parking_lot::Mutex<Vec<Vec<u8>>>,
}

impl Runner {
    /// A runner over its link : the rows come written in its form.
    fn new() -> Arc<Self> {
        Arc::new(Self { written: true, fails: None, handed: parking_lot::Mutex::default() })
    }

    /// A place of code which takes values : the rows are written for it as values are.
    fn of_values() -> Arc<Self> {
        Arc::new(Self { written: false, fails: None, handed: parking_lot::Mutex::default() })
    }

    fn failing(at: usize, wrong: Wrong) -> Arc<Self> {
        Arc::new(Self { written: true, fails: Some((at, wrong)), handed: parking_lot::Mutex::default() })
    }

    /// How many bunches were handed over.
    fn asked(&self) -> usize {
        self.handed.lock().len()
    }

    /// The bunches, each the rows the function took, as the runner reads them. Each names the function of the code.
    fn bunches(&self) -> Vec<Vec<Bson>> {
        let handed = self.handed.lock();
        handed
            .iter()
            .map(|text| {
                let Bson::Document(mut of) = read_written(text) else {
                    panic!("an object : {}", String::from_utf8_lossy(text))
                };
                assert_eq!(of.get("to").and_then(as_number), Some(f64::from(TO)), "{of}");
                match of.remove("rows") {
                    Some(Bson::Array(rows)) => rows,
                    other => panic!("rows : {other:?}"),
                }
            })
            .collect()
    }

    /// Every row, in the order the function took them.
    fn rows(&self) -> Vec<Bson> {
        self.bunches().into_iter().flatten().collect()
    }
}

impl There for Runner {
    fn runtime(&self) -> &str {
        "node"
    }

    fn takes_written(&self) -> bool {
        self.written
    }

    fn ask<'a>(&'a self, what: &'a str, of: Bson) -> BoxFuture<'a, Result<Bson, Wrong>> {
        // As the link to a runner sends it : written in the form the runner reads.
        self.ask_written(what, written_for(&of))
    }

    fn ask_written<'a>(&'a self, what: &'a str, of: Vec<u8>) -> BoxFuture<'a, Result<Bson, Wrong>> {
        Box::pin(async move {
            if what != "rows" {
                return Err(Wrong::said(&format!("the runner of the test does not do '{what}'")));
            }
            let count = {
                let mut handed = self.handed.lock();
                handed.push(of);
                handed.len()
            };
            match &self.fails {
                Some((at, wrong)) if *at == count => Err(wrong.clone()),
                _ => Ok(Bson::Undefined),
            }
        })
    }
}

/// A value as the link to a runner writes it for that runner.
fn written_for(value: &Bson) -> Vec<u8> {
    let mut written = Vec::new();
    am_sandbox::value::write(&mut written, value);
    written
}

/// What a runner reads of a text the backend wrote for it.
fn read_written(written: &[u8]) -> Bson {
    let text = std::str::from_utf8(written).expect("UTF-8");
    let read = am_value::json::parse(text).unwrap_or_else(|error| panic!("JSON ({error:?}) : {text}"));
    am_sandbox::value::read(read)
}

/// Each row as one text which says what each value is (a date is no text of a date) : rows which read the same are
/// the same rows.
fn texts(rows: &[Bson]) -> Vec<String> {
    rows.iter()
        .map(|row| {
            let mut text = Vec::new();
            am_sandbox::value::write(&mut text, row);
            String::from_utf8_lossy(&text).into_owned()
        })
        .collect()
}

/// The value of a column of each row, as a whole number.
#[expect(clippy::cast_possible_truncation, reason = "the small numbers of the rows of the test")]
fn column(rows: &[Bson], name: &str) -> Vec<i64> {
    rows.iter()
        .map(|row| {
            let value = row.as_document().and_then(|row| row.get(name)).and_then(as_number);
            value.unwrap_or_else(|| panic!("{name} of {row}")) as i64
        })
        .collect()
}

/// An installation with one account, and its instance `db` on the server of the test.
struct Live {
    app: Arc<App>,
    _root: tempfile::TempDir,
    api_path: String,
    user_id: ObjectId,
    instance: Arc<Document>,
    server: Server,
}

impl Live {
    /// The installation, its account, and the tables of the test with their rows.
    async fn start(test: &str, server: Server) -> Option<Self> {
        let (app, root) = crate::testing::app_on_store_with(test, &[]).await?;
        let user_id = ObjectId::new();
        let user = doc! {
            "_id": user_id, "name": test, "apiPath": test, "email": "dev@shop.test", "userType": "ADMIN", "active": true,
        };
        let database = app.meta.database();
        database.collection::<Document>(collection::USERS).insert_one(user).await.expect("the account");
        let instance = doc! {
            "_id": ObjectId::new(), "user": user_id, "active": true, "name": "db", "type": server.kind,
            "connectionStringForTesting": &server.connection,
        };
        database.collection::<Document>(collection::INSTANCES).insert_one(&instance).await.expect("the instance");
        let live = Self { app, _root: root, api_path: test.to_owned(), user_id, instance: Arc::new(instance), server };
        live.make_tables().await;
        Some(live)
    }

    /// Runs a statement on the server of the test, in a database.
    async fn sql(&self, database: &str, sql: &str) -> Result<Bson, String> {
        let said = crate::system::indexes::said;
        let user = crate::testing::fresh_user(&self.app, self.user_id)
            .await
            .map_err(|thrown| said(&thrown))?
            .ok_or("no account")?;
        let (am, engine) =
            crate::sites::instances::reach(&self.app, &Arc::new(user), Arc::clone(&self.instance), database, "")
                .await
                .map_err(|thrown| said(&thrown))?;
        engine.plain(&self.app, &am, database, &Bson::String(sql.to_owned())).await.map_err(|thrown| said(&thrown))
    }

    /// The client of the MongoDB of the test.
    async fn mongodb(&self) -> mongodb::Client {
        mongodb::Client::with_uri_str(&self.server.connection).await.expect("a client of MongoDB")
    }

    async fn make_tables(&self) {
        if self.server.is_mongodb() {
            let database = self.mongodb().await.database(&self.server.database);
            let _ = database.drop().await;
            let categories: Vec<Document> =
                (1..=3).map(|n: i64| doc! { "_id": n, "title": format!("category {n}") }).collect();
            let items: Vec<Document> = (1..=ITEMS)
                .map(|n| {
                    #[expect(clippy::cast_precision_loss, reason = "a small number")]
                    let price = n as f64 * 1.25;
                    let mut item = doc! {
                        "_id": n, "n": n, "item_name": format!("item {n}"), "price": price,
                        "made_at": bson::DateTime::from_millis(1_704_067_200_000 + n * 60_000), "category_id": n % 3 + 1,
                        "code": ObjectId::from_bytes([0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, u8::try_from(n % 256).unwrap_or(0)]),
                        "tags": ["a", format!("t{}", n % 5)], "size": { "w": n, "h": 2.5 },
                    };
                    if n % 10 != 0 {
                        item.insert("note", format!("note {n}"));
                    }
                    item
                })
                .collect();
            database.collection::<Document>("categories").insert_many(categories).await.expect("the categories");
            database.collection::<Document>("items").insert_many(items).await.expect("the items");
            return;
        }
        for (database, statement) in &self.server.setup {
            self.sql(database, statement).await.unwrap_or_else(|error| panic!("{statement} : {error}"));
        }
    }

    /// Removes what the test made : the tables, API Maker's database.
    async fn end(self) {
        if self.server.is_mongodb() {
            let _ = self.mongodb().await.database(&self.server.database).drop().await;
        }
        for (database, statement) in &self.server.gone {
            if let Err(error) = self.sql(database, statement).await {
                panic!("what the test made is not removed : {statement} : {error}");
            }
        }
        crate::testing::drop_database(&self.app).await;
    }

    /// `g.sys` of the code of a custom API of the account.
    fn sys(&self) -> Sys {
        Sys::new(Arc::clone(&self.app), "CUSTOM_APIS", &self.api_path, &doc! { "headers": {}, "params": {} })
    }

    /// What a call of the code names the table of items with, and the rest of what it asks.
    fn asked(&self, more: Document) -> Document {
        let mut asked = doc! { "instance": "db", "database": &self.server.database, "collection": &self.server.items };
        asked.extend(more);
        asked
    }

    /// A call of the code which hands its rows to a function of the runner.
    async fn stream(&self, api: &str, asked: Document, runner: &Arc<Runner>) -> Called {
        let there: Arc<dyn There> = Arc::clone(runner) as Arc<dyn There>;
        self.sys().call(api, vec![Bson::Document(asked), bson!({ "$rows": TO })], there).await
    }

    /// The rows the code gets of `getAllGen`, as a runner reads them.
    async fn all(&self, asked: Document) -> Vec<Bson> {
        let runner = Runner::new();
        let called = self
            .sys()
            .call("db.gen.getAllGen", vec![Bson::Document(asked)], Arc::clone(&runner) as Arc<dyn There>)
            .await;
        let rows = match (called.outcome, called.written) {
            // Rows written already for the runner.
            (Ok(_), Some(written)) => read_written(&written.json),
            // Values, which the link to the runner writes.
            (Ok(value), None) => read_written(&written_for(&value)),
            (Err(errors), _) => panic!("{} : getAllGen : {errors:?}", self.server.kind),
        };
        match rows {
            Bson::Array(rows) => rows,
            other => panic!("{} : rows : {other}", self.server.kind),
        }
    }

    /// The first error of a call which failed.
    fn error_of(&self, called: &Called) -> Document {
        let errors = called.outcome.as_ref().err().unwrap_or_else(|| panic!("{} : the call failed", self.server.kind));
        errors.first().and_then(Bson::as_document).cloned().unwrap_or_else(|| panic!("{errors:?}"))
    }
}

/// Every check of the test, on the server of one kind of database.
async fn check(test: &str, server: Server) {
    let Some(live) = Live::start(test, server).await else { return };
    let kind = live.server.kind;
    let key = live.server.key;

    let all = live.all(live.asked(doc! { "queryParams": { "sort": "n" } })).await;
    // The rows come written once in the form of the runner, or as values written for it : the same text.
    let mut handed = Vec::new();
    for runner in [Runner::new(), Runner::of_values()] {
        // Every row, in its order, a bunch at a time : what `getAllGen` gives of the same rows.
        let asked = live.asked(doc! { "queryParams": { "sort": "n" } });
        let called = live.stream("db.gen.getAllByStreamGen", asked, &runner).await;
        let how = format!("{kind}, written {}", runner.written);
        assert!(called.outcome.is_ok(), "{how} : {:?}", called.outcome);
        let sizes: Vec<usize> = runner.bunches().iter().map(Vec::len).collect();
        assert_eq!(sizes, [BUNCH, BUNCH, 345], "{how}");
        let rows = runner.rows();
        assert_eq!(column(&rows, "n"), (1..=ITEMS).collect::<Vec<_>>(), "{how}");
        assert_eq!(column(&rows, key), (1..=ITEMS).collect::<Vec<_>>(), "{how}");
        assert_eq!(texts(&rows), texts(&all), "{how} : the rows of getAllGen");
        handed.push(runner.handed.lock().clone());

        // The same rows from a query of a body, every row of the table.
        let runner = if runner.written { Runner::new() } else { Runner::of_values() };
        let called = live.stream("db.gen.queryByStreamGen", live.asked(doc! { "sort": { "n": 1 } }), &runner).await;
        assert!(called.outcome.is_ok(), "{how} : {:?}", called.outcome);
        assert_eq!(texts(&runner.rows()), texts(&all), "{how} : queryByStreamGen");
    }
    // Byte for byte the frames of the values.
    assert_eq!(handed[0], handed[1], "{kind} : rows written once, and values written");

    // What the code asks of the rows : a part of them, in another order, some of their columns.
    let runner = Runner::new();
    let asked = doc! {
        "find": { "n": { "$gt": 1000 } }, "sort": { "n": -1 }, "skip": 5, "limit": 1100,
        "select": { "n": 1, "item_name": 1 },
    };
    let called = live.stream("db.gen.queryByStreamGen", live.asked(asked), &runner).await;
    assert!(called.outcome.is_ok(), "{kind} : {:?}", called.outcome);
    let rows = runner.rows();
    assert_eq!(column(&rows, "n"), (1..=ITEMS - 5).rev().take(1100).collect::<Vec<_>>(), "{kind}");
    assert_eq!(runner.bunches().iter().map(Vec::len).collect::<Vec<_>>(), [BUNCH, 100], "{kind}");
    for row in &rows {
        let row = row.as_document().expect("a row");
        let n = row.get("n").and_then(as_number).unwrap_or_default();
        assert_eq!(row.get("item_name").map(to_text), Some(format!("item {n}")), "{kind} : {row}");
        assert!(!row.contains_key("price"), "{kind} : what was not selected : {row}");
    }
    // The same in the query string of a get all.
    let runner = Runner::new();
    let asked = doc! {
        "queryParams": { "find": { "n": { "$lte": 1500 } }, "sort": "-n", "skip": 2, "limit": 1200, "select": "n,item_name" },
    };
    let called = live.stream("db.gen.getAllByStreamGen", live.asked(asked), &runner).await;
    assert!(called.outcome.is_ok(), "{kind} : {:?}", called.outcome);
    let rows = runner.rows();
    assert_eq!(column(&rows, "n"), (1..=1498).rev().take(1200).collect::<Vec<_>>(), "{kind}");
    assert!(rows.iter().all(|row| row.as_document().is_some_and(|row| !row.contains_key("price"))), "{kind}");

    // A query which matches no row : the function is handed nothing, and the call is answered.
    let runner = Runner::new();
    let called =
        live.stream("db.gen.queryByStreamGen", live.asked(doc! { "find": { "n": { "$lt": 0 } } }), &runner).await;
    assert!(called.outcome.is_ok(), "{kind} : {:?}", called.outcome);
    assert_eq!(runner.asked(), 0, "{kind}");

    // What the function throws ends the call : with the errors it threw, or with what the error of the language
    // said. No bunch is handed over after it.
    let stopped = doc! { "code": 400, "message": "the code stopped at the second bunch" };
    let runner = Runner::failing(2, Wrong::Errors(vec![Bson::Document(stopped.clone())]));
    let called =
        live.stream("db.gen.getAllByStreamGen", live.asked(doc! { "queryParams": { "sort": "n" } }), &runner).await;
    let error = live.error_of(&called);
    assert_eq!(error.get_str("message").ok(), Some("the code stopped at the second bunch"), "{kind} : {error}");
    assert_eq!(runner.asked(), 2, "{kind} : no bunch after the one which failed");
    let thrown = Wrong::Exception { message: "boom in the function".to_owned(), stack: None };
    let runner = Runner::failing(1, thrown);
    let called = live.stream("db.gen.queryByStreamGen", live.asked(doc! { "sort": { "n": 1 } }), &runner).await;
    let error = live.error_of(&called);
    assert!(error.to_string().contains("boom in the function"), "{kind} : {error}");
    assert_eq!(runner.asked(), 1, "{kind} : no bunch after the one which failed");

    // The references of the rows, filled in every bunch, as getAllGen fills them. A table of an SQL database is read
    // by its schema only (`AM_00039`) : the call is refused before any row is handed over.
    let deep = bson!([{
        "s_key": "category_id", "t_instance": "db", "t_db": &live.server.database, "t_col": &live.server.categories,
        "t_key": key,
    }]);
    let runner = Runner::new();
    let asked = doc! { "queryParams": { "sort": "n", "deep": deep.clone() } };
    let called = live.stream("db.gen.getAllByStreamGen", live.asked(asked.clone()), &runner).await;
    if live.server.is_mongodb() {
        assert!(called.outcome.is_ok(), "{kind} : {:?}", called.outcome);
        let rows = runner.rows();
        assert_eq!(rows.len(), usize::try_from(ITEMS).unwrap_or_default(), "{kind}");
        for row in &rows {
            let row = row.as_document().expect("a row");
            let n = row.get("n").and_then(as_number).unwrap_or_default();
            #[expect(clippy::cast_possible_truncation, reason = "the small numbers of the rows of the test")]
            let category = (n as i64) % 3 + 1;
            let title = row.get_document("category_id").ok().and_then(|category| category.get("title")).map(to_text);
            assert_eq!(title, Some(format!("category {category}")), "{kind} : {row}");
        }
        assert_eq!(texts(&rows), texts(&live.all(live.asked(asked)).await), "{kind} : deep");
    } else {
        let error = live.error_of(&called);
        let said = error.get_str("message").unwrap_or_default();
        assert!(said.starts_with("Unable to find collection with name"), "{kind} : {error}");
        assert_eq!(runner.asked(), 0, "{kind} : no row before the refusal");
    }

    // The names of the columns in the case the call asks for.
    let headers = doc! { "x-am-response-case": "camelCase" };
    let runner = Runner::new();
    let asked = doc! { "queryParams": { "sort": "n" }, "headers": headers.clone() };
    let called = live.stream("db.gen.getAllByStreamGen", live.asked(asked.clone()), &runner).await;
    assert!(called.outcome.is_ok(), "{kind} : {:?}", called.outcome);
    let rows = runner.rows();
    assert!(rows.iter().all(|row| row.as_document().is_some_and(|row| row.contains_key("itemName"))), "{kind}");
    assert_eq!(texts(&rows), texts(&live.all(live.asked(asked)).await), "{kind} : camelCase");

    live.end().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_the_code_gets_the_rows_of_a_stream_of_mongodb() {
    let Ok(server) = std::env::var("AM_TEST_MONGODB") else { return };
    check("st_mongo", Server::mongodb(server, "code")).await;
}

/// `g.sys` of the server for the code of a run, which hands over what each call it answered ended with.
struct Answering {
    sys: Sys,
    answered: tokio::sync::mpsc::UnboundedSender<Called>,
}

impl am_sandbox::Calls for Answering {
    fn call<'a>(&'a self, api: &'a str, args: Vec<Bson>, there: Arc<dyn There>) -> BoxFuture<'a, Called> {
        Box::pin(async move {
            let called = self.sys.call(api, args, there).await;
            let _ = self.answered.send(called.clone());
            called
        })
    }
}

/// Code of an account runs on the runner of this machine of a runtime : what the run left, or why it gave nothing.
async fn run_natively(
    live: &Live,
    runtime: &Arc<dyn am_sandbox::Runtime>,
    code: String,
    calls: Arc<dyn am_sandbox::Calls>,
    patience: std::time::Duration,
) -> Result<am_sandbox::Ran, am_sandbox::Error> {
    let job = am_sandbox::Job {
        admin: live.user_id.to_hex(),
        admin_path: live.api_path.clone(),
        codes: vec![am_sandbox::Code {
            api_category: "CUSTOM_API".to_owned(),
            code: code.into(),
            ..am_sandbox::Code::default()
        }],
        req: doc! { "headers": {}, "params": {}, "query": {}, "body": {} },
        res: doc! { "errors": [] },
        ..am_sandbox::Job::default()
    };
    let account = am_sandbox::Account {
        id: live.user_id.to_hex(),
        max: 1,
        environment: am_sandbox::Environment::plain(Arc::clone(runtime)),
        among_oldest: None,
        restart: None,
    };
    live.app.sandboxes.run(am_sandbox::Place::Native, &account, &job, calls, patience).await.map(|(ran, _)| ran)
}

/// The function of the code which takes the rows of a stream never gives back : the code does not end in time, and the
/// runner of this machine which runs it takes no more runs. A runner without an agent has the server read the rows,
/// and the server asks it to take each bunch : that ask was never answered, so the runner was never let go, and the
/// stream held its cursor of the database and its rows, for ever. Now, once the run is over and its calls had a moment
/// more, the runner is let go : the stream ends, and the next code meets a new runner.
///
/// Runs with `AM_TEST_MONGODB` where `node` is installed, without the core of the runners of this machine
/// (`AM_NATIVE_CORE`) : some 35 seconds.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stream_whose_function_never_gives_back_ends_once_its_run_is_over() {
    let Ok(server) = std::env::var("AM_TEST_MONGODB") else { return };
    if std::env::var_os("AM_NATIVE_CORE").is_some() {
        return;
    }
    let node = am_sandbox::Runtimes::built_in().get("node").cloned().expect("the runtime of node");
    let installed = std::process::Command::new(node.native_program()).arg("--version").output();
    if !installed.is_ok_and(|output| output.status.success()) {
        return;
    }
    let Some(live) = Live::start("st_stuck", Server::mongodb(server, "stuck")).await else { return };
    let code = format!(
        "module.exports = async g => {{\n    await g.sys.db.gen.getAllByStreamGen({{ instance: 'db', database: '{}', collection: '{}' }}, () => new Promise(() => {{}}));\n    return 'never';\n}};\n",
        live.server.database, live.server.items
    );
    let (answered, mut calls_ended) = tokio::sync::mpsc::unbounded_channel();
    let calls = Arc::new(Answering { sys: live.sys(), answered });
    let ran = run_natively(&live, &node, code, calls, std::time::Duration::from_secs(3)).await;
    assert!(matches!(ran, Err(am_sandbox::Error::TimedOut(_))), "{ran:?}");
    // The stream is on its way still : the function holds its first bunch.
    assert!(calls_ended.try_recv().is_err(), "the call of the stream waits for the function of the code");
    // Once the calls of the run had their moment (30 s) the runner is let go, and the stream ends with it.
    let called = tokio::time::timeout(std::time::Duration::from_secs(90), calls_ended.recv())
        .await
        .expect("the stream ends")
        .expect("what its call ended with");
    let said = format!("{:?}", called.outcome);
    assert!(said.contains("The runner of the code is gone"), "{said}");
    // The next code of the runtime meets a new runner.
    let (answered, _calls_ended) = tokio::sync::mpsc::unbounded_channel();
    let calls = Arc::new(Answering { sys: live.sys(), answered });
    let again = "module.exports = async () => 'again';\n".to_owned();
    let ran = run_natively(&live, &node, again, calls, std::time::Duration::from_secs(30)).await.expect("a run");
    assert_eq!(ran.res.get_str("output").ok(), Some("again"), "{}", ran.res);
    live.end().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_the_code_gets_the_rows_of_a_stream_of_mysql() {
    let Ok(server) = std::env::var("AM_TEST_MYSQL") else { return };
    check("st_mysql", Server::mysql("MYSQL_DB", server, "my")).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_the_code_gets_the_rows_of_a_stream_of_mariadb() {
    let Ok(server) = std::env::var("AM_TEST_MARIADB") else { return };
    let server = server.replacen("mysql://", "mariadb://", 1);
    check("st_maria", Server::mysql("MARIA_DB", server, "maria")).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_the_code_gets_the_rows_of_a_stream_of_postgresql() {
    let Ok(server) = std::env::var("AM_TEST_POSTGRESQL") else { return };
    check("st_pg", Server::postgresql(server)).await;
}
