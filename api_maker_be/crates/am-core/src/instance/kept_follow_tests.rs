//! Kept answers and what a database does by itself ([`crate::links`]) : a view shows the rows of other tables, a trigger
//! writes them, a foreign key changes or removes them with the rows it refers to. Whatever is written, by an API or by a
//! statement somebody wrote, what is answered next is what the database holds by then, and what the write did not reach is
//! still kept.
//!
//! The tests need a MongoDB (`AM_TEST_MONGODB`), a Redis (`AM_TEST_REDIS`) and the servers they are about (`AM_TEST_MYSQL`,
//! `AM_TEST_MARIADB`, `AM_TEST_POSTGRESQL`) : else they do nothing.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use bson::oid::ObjectId;
use bson::{Bson, Document, bson, doc};

use super::kept_deep_tests::{Keeping, Shop, plain, schema};
use super::{Given, Handled};
use crate::app::collection;
use crate::consts::{InstanceApi, InstanceApiKind as K, path, text};
use crate::request::{ApiRequest, Internals};
use crate::system::SystemApi;

/// A server of the test, and what a test makes there.
pub(crate) struct Server {
    /// The type of its instances (`EInstanceType`).
    pub(crate) kind: &'static str,
    /// What an instance says which reaches the server, whatever database it works in.
    server: Document,
    /// What one says which works in the database of the test.
    reached: Document,
    /// The database of the test, as the calls name it.
    pub(crate) database: String,
    /// The statements which make the database, run without it.
    makes: Vec<String>,
    /// The ones which remove it.
    removes: Vec<String>,
    /// The tables, the views and the triggers, made in it.
    tables: Vec<String>,
    /// Statements which put the rows of the start in the place of what is there.
    fills: Vec<String>,
    /// The tables and views whose answers are kept.
    shown: Vec<&'static str>,
}

/// The statements of a text, between lines which hold nothing.
fn statements(text: &str) -> Vec<String> {
    text.split("\n\n").map(str::trim).filter(|statement| !statement.is_empty()).map(str::to_owned).collect()
}

/// The tables of every kind : an order is of a customer and goes with it, a visit is of one and stays without it. What
/// becomes of the orders is written into `changes` by a trigger, and a trigger of that one counts it in `totals`. Nothing has
/// to do with a note.
const SHOWN: [&str; 9] = [
    "customers",
    "orders",
    "visits",
    "changes",
    "totals",
    "notes",
    // The orders with the names of their customers, some columns of that view, and the notes.
    "named_orders",
    "short_orders",
    "all_notes",
];

/// The rows of the start.
const ROWS: [&str; 5] = [
    "INSERT INTO customers (id, name) VALUES (1, 'first'), (2, 'second')",
    "INSERT INTO orders (id, name, customer_id) VALUES (1, 'first', 1), (2, 'second', 2)",
    "INSERT INTO visits (id, name, customer_id) VALUES (1, 'first', 1), (2, 'second', 2)",
    "INSERT INTO totals (id, name) VALUES (1, 0)",
    "INSERT INTO notes (id, name) VALUES (1, 'first')",
];

fn fills(more: &[&str]) -> Vec<String> {
    let empties = ["visits", "orders", "customers", "changes", "totals", "notes"];
    let empties = empties.into_iter().map(|table| format!("DELETE FROM {table}"));
    // (The triggers wrote while the orders went and came : these two are filled last.)
    let last = ["DELETE FROM changes".to_owned(), "UPDATE totals SET name = 0".to_owned()];
    empties.chain(ROWS.map(str::to_owned)).chain(more.iter().map(|more| (*more).to_owned())).chain(last).collect()
}

/// A connection string of the test, for a database of the server.
fn at_database(server: &str, database: &str) -> String {
    let (before, _) = server.rsplit_once('/').filter(|(before, _)| !before.ends_with('/')).unwrap_or((server, ""));
    format!("{before}/{database}")
}

impl Server {
    /// MySQL and MariaDB.
    fn mysql(kind: &'static str, server: &str, name: &str) -> Self {
        let database = format!("am_follow_{name}_{}", std::process::id());
        let other = format!("{database}_two");
        let tables = format!(
            "CREATE TABLE customers (id INT PRIMARY KEY, name VARCHAR(40))

CREATE TABLE orders (id INT PRIMARY KEY, name VARCHAR(40), customer_id INT, FOREIGN KEY (customer_id)
    REFERENCES customers (id) ON DELETE CASCADE ON UPDATE CASCADE)

CREATE TABLE visits (id INT PRIMARY KEY, name VARCHAR(40), customer_id INT, FOREIGN KEY (customer_id)
    REFERENCES customers (id) ON DELETE SET NULL ON UPDATE CASCADE)

CREATE TABLE changes (id INT AUTO_INCREMENT PRIMARY KEY, name VARCHAR(40))

CREATE TABLE totals (id INT PRIMARY KEY, name INT)

CREATE TABLE notes (id INT PRIMARY KEY, name VARCHAR(40))

CREATE TABLE `{other}`.archive (id INT AUTO_INCREMENT PRIMARY KEY, name VARCHAR(40))

CREATE VIEW named_orders AS SELECT o.id, o.name, c.name AS customer FROM orders o JOIN customers c ON c.id = o.customer_id

CREATE VIEW short_orders AS SELECT id, name FROM named_orders

CREATE VIEW all_notes AS SELECT id, name FROM notes

CREATE VIEW `{other}`.orders_there AS SELECT id, name FROM `{database}`.orders

CREATE PROCEDURE note_change(IN what VARCHAR(40)) INSERT INTO changes (name) VALUES (what)

CREATE TRIGGER orders_i AFTER INSERT ON orders FOR EACH ROW INSERT INTO changes (name) VALUES (CONCAT('new ', NEW.id))

CREATE TRIGGER orders_u AFTER UPDATE ON orders FOR EACH ROW CALL note_change(CONCAT('changed ', NEW.id))

CREATE TRIGGER orders_d AFTER DELETE ON orders FOR EACH ROW BEGIN
    IF OLD.id > 0 THEN
        INSERT INTO changes (name) VALUES (CONCAT('gone ', OLD.id));
        INSERT INTO `{other}`.archive (name) VALUES (OLD.name);
    END IF;
END

CREATE TRIGGER changes_i AFTER INSERT ON changes FOR EACH ROW UPDATE totals t SET t.name = t.name + 1 WHERE t.id = 1"
        );
        let more = format!("DELETE FROM `{other}`.archive");
        Self {
            kind,
            server: doc! { "connectionStringForTesting": server },
            reached: doc! { "connectionStringForTesting": at_database(server, &database) },
            makes: [&database, &other]
                .iter()
                .flat_map(|name| [format!("DROP DATABASE IF EXISTS `{name}`"), format!("CREATE DATABASE `{name}`")])
                .collect(),
            removes: [&database, &other].iter().map(|name| format!("DROP DATABASE IF EXISTS `{name}`")).collect(),
            tables: statements(&tables),
            fills: fills(&[&more]),
            shown: SHOWN.to_vec(),
            database,
        }
    }

    fn postgresql(server: &str, name: &str) -> Self {
        let database = format!("am_follow_{name}_{}", std::process::id());
        let tables = "CREATE TABLE customers (id INT PRIMARY KEY, name TEXT)

CREATE TABLE orders (id INT PRIMARY KEY, name TEXT, customer_id INT REFERENCES customers (id) ON DELETE CASCADE ON UPDATE CASCADE)

CREATE TABLE visits (id INT PRIMARY KEY, name TEXT, customer_id INT REFERENCES customers (id) ON DELETE SET NULL ON UPDATE CASCADE)

CREATE TABLE changes (id INT GENERATED ALWAYS AS IDENTITY PRIMARY KEY, name TEXT)

CREATE TABLE totals (id INT PRIMARY KEY, name INT)

CREATE TABLE notes (id INT PRIMARY KEY, name TEXT)

CREATE TABLE ruled (id INT, name TEXT)

CREATE VIEW named_orders AS SELECT o.id, o.name, c.name AS customer FROM orders o JOIN customers c ON c.id = o.customer_id

CREATE VIEW short_orders AS SELECT id, name FROM named_orders

CREATE VIEW all_notes AS SELECT id, name FROM notes

CREATE FUNCTION first_orders() RETURNS SETOF orders LANGUAGE sql STABLE AS $$ SELECT * FROM public.orders WHERE id = 1 $$

CREATE VIEW of_a_function AS SELECT id, name FROM first_orders()

CREATE MATERIALIZED VIEW kept_orders AS SELECT id, name FROM orders

CREATE TABLE events (id INT, name TEXT) PARTITION BY RANGE (id)

CREATE TABLE events_low PARTITION OF events FOR VALUES FROM (0) TO (100)

CREATE TABLE events_high PARTITION OF events FOR VALUES FROM (100) TO (1000)

CREATE FUNCTION note_change(what TEXT) RETURNS void LANGUAGE plpgsql AS $$ BEGIN INSERT INTO changes (name) VALUES (what); END $$

CREATE FUNCTION order_changed() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN
    IF TG_OP = 'INSERT' THEN
        INSERT INTO changes (name) VALUES ('new ' || NEW.id);
    ELSIF TG_OP = 'UPDATE' THEN
        PERFORM note_change('changed ' || NEW.id);
    ELSE
        EXECUTE format('INSERT INTO %I (name) VALUES ($1)', 'changes') USING 'gone ' || OLD.id;
    END IF;
    RETURN NULL;
END $$

CREATE TRIGGER orders_changed AFTER INSERT OR UPDATE OR DELETE ON orders FOR EACH ROW EXECUTE FUNCTION order_changed()

CREATE FUNCTION count_change() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN
    UPDATE totals AS t SET name = t.name + 1 WHERE t.id = 1;
    RETURN NULL;
END $$

CREATE TRIGGER changes_counted AFTER INSERT ON changes FOR EACH ROW EXECUTE FUNCTION count_change()

CREATE FUNCTION rename_order() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN
    UPDATE orders SET name = NEW.name WHERE id = OLD.id;
    RETURN NEW;
END $$

CREATE TRIGGER named_renamed INSTEAD OF UPDATE ON named_orders FOR EACH ROW EXECUTE FUNCTION rename_order()

CREATE RULE ruled_too AS ON INSERT TO notes DO ALSO INSERT INTO ruled VALUES (NEW.id, NEW.name)";
        let more = [
            "DELETE FROM ruled",
            "DELETE FROM events",
            "INSERT INTO events VALUES (1, 'low'), (101, 'high')",
            "REFRESH MATERIALIZED VIEW kept_orders",
        ];
        let mut shown = SHOWN.to_vec();
        shown.extend(["ruled", "of_a_function", "kept_orders", "events", "events_low", "events_high"]);
        // (`WITH (FORCE)` is known from PostgreSQL 13 on.)
        // (What the server runs there itself ends with the database.)
        let alone = format!(
            "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = '{database}' AND usename = current_user"
        );
        let drop = format!("DROP DATABASE IF EXISTS {database}");
        Self {
            kind: "POSTGRE_SQL_DB",
            server: doc! { "connectionStringForTesting": server },
            reached: doc! { "connectionStringForTesting": at_database(server, &database) },
            makes: vec![drop.clone(), format!("CREATE DATABASE {database}")],
            removes: vec![format!("ALTER DATABASE {database} WITH ALLOW_CONNECTIONS false"), alone, drop],
            tables: statements(tables),
            fills: fills(&more),
            shown,
            database,
        }
    }

    /// The servers the environment names, each with a database of its own for the test `name`.
    fn all(name: &str) -> Vec<Self> {
        let named = |variable: &str| std::env::var(variable).ok();
        let mut servers = Vec::new();
        servers.extend(named("AM_TEST_MYSQL").map(|server| Self::mysql("MYSQL_DB", &server, &format!("{name}_my"))));
        servers.extend(named("AM_TEST_MARIADB").map(|server| {
            Self::mysql("MARIA_DB", &server.replacen("mysql://", "mariadb://", 1), &format!("{name}_ma"))
        }));
        servers.extend(named("AM_TEST_POSTGRESQL").map(|server| Self::postgresql(&server, name)));
        servers
    }
}

/// The database of a test, with an account whose instance `sql` reaches it, and keeps the answers of all its tables.
pub(crate) struct Place {
    pub(crate) shop: Shop,
    pub(crate) server: Server,
    instance: Arc<Document>,
}

impl Place {
    async fn open(server: Server, name: &str, settings: &[(&str, &str)]) -> Option<Self> {
        let name = format!("follow_{name}_{}", server.kind.split('_').next().unwrap_or_default().to_lowercase());
        let shop = Shop::open_with(&name, Keeping::EachTable, settings).await?;
        let instance = |named: &str, reached: &Document| {
            let mut instance = doc! {
                "_id": ObjectId::new(), "user": shop.account, "active": true, "name": named, "type": server.kind,
            };
            instance.extend(reached.clone());
            instance
        };
        let (whole, own) = (instance("server", &server.server), instance("sql", &server.reached));
        shop.store(collection::INSTANCES, vec![whole.clone(), own.clone()]).await;
        let place = Self { shop, server, instance: Arc::new(own) };
        for statement in &place.server.makes {
            place.run_on(&Arc::new(whole.clone()), statement).await;
        }
        for statement in place.server.tables.iter().chain(&place.server.fills) {
            place.run(statement).await;
        }
        let settings = doc! {
            "user": place.shop.account, "instanceName": "sql", "databaseName": &place.server.database,
            "collectionName": text::DATABASE_SETTINGS, "apiId": text::DATABASE_SETTINGS, "apiAccessType": "IS_PUBLIC",
            "enableCaching": true,
        };
        place.shop.store(collection::INSTANCE_API_SETTINGS, vec![settings]).await;
        let open = doc! {
            "user": place.shop.account, "apiId": SystemApi::ExecutePlainQuery.id(), "active": true,
            "apiAccessType": "IS_PUBLIC",
        };
        place.shop.store(collection::SYSTEM_API_SETTINGS, vec![open]).await;
        Some(place)
    }

    /// Runs a statement behind the back of API Maker, which is told nothing.
    pub(crate) async fn run(&self, statement: &str) {
        self.run_on(&self.instance, statement).await;
    }

    /// What a statement answers which is run behind the back of API Maker, as JSON.
    pub(crate) async fn says(&self, statement: &str) -> String {
        let (am, engine) = self.reach_by(&self.instance).await;
        let database = self.server.database.as_str();
        let ran = engine.run_plain(&self.shop.app, &am, database, &Bson::String(statement.to_owned())).await;
        am_value::json::to_string(
            &ran.unwrap_or_else(|thrown| panic!("{} : {statement} : {thrown:?}", self.server.kind)),
        )
    }

    async fn run_on(&self, instance: &Arc<Document>, statement: &str) {
        let (am, engine) = self.reach_by(instance).await;
        // (An instance for the whole server works in no database.)
        let database = if Arc::ptr_eq(instance, &self.instance) { self.server.database.as_str() } else { "" };
        let ran = engine.run_plain(&self.shop.app, &am, database, &Bson::String(statement.to_owned())).await;
        ran.unwrap_or_else(|thrown| panic!("{} : {statement} : {thrown:?}", self.server.kind));
    }

    /// What reaches the database of the test, as a request of the account has it.
    pub(crate) async fn reach(&self) -> crate::request::AmData {
        self.reach_by(&self.instance).await.0
    }

    pub(super) async fn reach_by(
        &self,
        instance: &Arc<Document>,
    ) -> (crate::request::AmData, Arc<dyn crate::engine::Engine>) {
        let app = &self.shop.app;
        let account = app.find_one(collection::USERS, doc! { "_id": self.shop.account }).await.expect("read");
        let account = account.expect("the account");
        let database = &self.server.database;
        let reached = crate::sites::instances::reach(app, &account, Arc::clone(instance), database, "").await;
        reached.expect("the database of the test")
    }

    /// The rows of the start, in the place of what is there. API Maker is told nothing.
    pub(crate) async fn fill(&self) {
        for statement in &self.server.fills {
            self.run(statement).await;
        }
    }

    /// The answer of an API of a table of the database, as JSON.
    pub(crate) async fn call(&self, table: &str, api: InstanceApi, body: Bson) -> String {
        self.call_as(("sql", &self.server.database, table), api, body).await
    }

    /// The same for a table as the call names it : its instance, its database, its name.
    pub(super) async fn call_as(&self, named: (&str, &str, &str), api: InstanceApi, body: Bson) -> String {
        let mut envelope = self.call_with(named, api, body, Document::new()).await;
        let is_done = envelope.get("success") == Some(&Bson::Boolean(true));
        assert!(is_done, "{} {named:?} {api:?} : {envelope}", self.server.kind);
        am_value::json::to_string(&envelope.remove("data").unwrap_or(Bson::Null))
    }

    /// What such an API answers whoever sends these headers, the whole of it.
    pub(super) async fn call_with(
        &self,
        named: (&str, &str, &str),
        api: InstanceApi,
        body: Bson,
        headers: Document,
    ) -> Document {
        let request = Self::asks(named, api, body, headers);
        let called = Box::pin(crate::instance::call(&self.shop.app, request, api)).await;
        called.unwrap_or_else(|thrown| panic!("{named:?} {api:?} : {thrown:?}"))
    }

    /// The same as it goes out to a client, whose rows can be sent while they are read.
    pub(super) async fn sends(
        &self,
        named: (&str, &str, &str),
        api: InstanceApi,
        body: Bson,
        headers: Document,
    ) -> String {
        let request = Self::asks(named, api, body, headers);
        let sent = match Box::pin(crate::instance::handle(&self.shop.app, request, api)).await {
            Handled::Answer(answer) => answer.body,
            Handled::Stream(mut streamed) => {
                let mut sent = streamed.first.to_vec();
                while let Some(more) = streamed.rest.recv().await {
                    sent.extend_from_slice(&more);
                }
                sent
            }
            other => panic!("{named:?} {api:?} : {other:?}"),
        };
        String::from_utf8(sent).expect("text")
    }

    fn asks(
        (instance, database, table): (&str, &str, &str),
        api: InstanceApi,
        body: Bson,
        headers: Document,
    ) -> ApiRequest {
        let family = if api.schema { path::SCHEMA } else { path::GEN };
        ApiRequest {
            method: "POST".to_owned(),
            url: format!("{family}/shop/{instance}/{database}/{table}/{:?}", api.kind),
            params: doc! {
                "apiPath": "shop", "instanceName": instance, "database": database, "collection": table,
                "id": "1", "primaryKey": "id",
            },
            query: Bson::Document(Document::new()),
            body,
            headers,
            internals: Internals::default(),
            request_id: uuid::Uuid::new_v4().to_string(),
            ..ApiRequest::default()
        }
    }

    /// Runs a statement with the system API which runs what it is given (`executeQuery`).
    pub(crate) async fn execute(&self, statement: &str) -> Given {
        let body = bson!({ "instance": "sql", "database": &self.server.database, "query": statement });
        self.shop.ask_system(SystemApi::ExecutePlainQuery, body).await
    }

    /// What is answered for the rows of a table.
    pub(crate) async fn rows(&self, table: &str) -> String {
        self.call(table, plain(K::Query), bson!({ "sort": { "id": 1 } })).await
    }

    /// What is answered for each table and view.
    async fn everything(&self) -> BTreeMap<&'static str, String> {
        let mut answers = BTreeMap::new();
        for table in &self.server.shown {
            answers.insert(*table, self.rows(table).await);
        }
        answers
    }

    /// Asks everything, makes a change, and asks everything again : what was answered as before though the database holds
    /// something else, and how many answers the change showed in.
    async fn old_after(&self, says: &str, change: impl AsyncFnOnce()) -> (Vec<String>, usize) {
        self.shop.forget().await;
        let first = self.everything().await;
        change().await;
        let next = self.everything().await;
        self.shop.forget().await;
        let truth = self.everything().await;
        let old = truth
            .iter()
            .filter(|(table, rows)| next.get(*table) != Some(rows))
            .map(|(table, _)| format!("{} : {says} : {table}", self.server.kind))
            .collect();
        (old, truth.iter().filter(|(table, rows)| first.get(*table) != Some(rows)).count())
    }

    pub(crate) async fn close(self) {
        let Self { shop, server, .. } = self;
        shop.app.sandboxes.shutdown().await;
        shop.app.engines.retire();
        let whole = shop.app.find_one(collection::INSTANCES, doc! { "user": shop.account, "name": "server" }).await;
        let whole = whole.expect("read").expect("the instance of the server");
        let account = shop.app.find_one(collection::USERS, doc! { "_id": shop.account }).await.expect("read");
        let account = account.expect("the account");
        let reached = crate::sites::instances::reach(&shop.app, &account, whole, "", "").await;
        let (am, engine) = reached.expect("reached");
        for statement in &server.removes {
            if let Err(thrown) = engine.run_plain(&shop.app, &am, "", &Bson::String(statement.clone())).await {
                panic!("what the test made is not removed : {statement} : {thrown:?}");
            }
        }
        shop.close().await;
    }
}

/// Runs a test on every server at the same time, and gives what each found wrong.
pub(crate) async fn on_every_server(name: &str, test: impl AsyncFn(Place) -> Vec<String>) {
    on_each(Server::all(name), name, &[], test).await;
}

/// The same on the server of one kind.
pub(crate) async fn on_a_server_of(kind: &str, name: &str, test: impl AsyncFn(Place) -> Vec<String>) {
    on_each(of_kind(kind, name), name, &[], test).await;
}

/// The same by an installation whose code runs in sandboxes of this machine, for the installation at `port`. Without Node.js
/// it does nothing.
pub(super) async fn with_code_on_a_server_of(
    kind: &str,
    name: &str,
    port: &str,
    test: impl AsyncFn(Place) -> Vec<String>,
) {
    if !crate::testing::has_node() {
        return;
    }
    let settings = [("AM_SANDBOX_HOST", "local"), ("am__port", port)];
    on_each(of_kind(kind, name), name, &settings, test).await;
    for folder in [format!("sandboxes-{port}"), format!("server-{port}")] {
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("api-maker").join(folder));
    }
}

/// The same with the code of the machine of the server (`runOnNativeProcess`), whose runners have an agent of their own : the
/// libraries built for this machine, in the folder `AM_TEST_NATIVE_CORE` names. The agent reaches the database itself.
pub(super) async fn with_agents_on_a_server_of(
    kind: &str,
    name: &str,
    port: &str,
    test: impl AsyncFn(Place) -> Vec<String>,
) {
    let Some(core) = std::env::var_os("AM_TEST_NATIVE_CORE") else { return };
    let core = std::fs::canonicalize(core).expect("the folder of the libraries").to_string_lossy().into_owned();
    let settings = [("AM_SANDBOX_HOST", "local"), ("am__port", port), ("AM_NATIVE_CORE", core.as_str())];
    let with_agents = async |place: Place| {
        let app = Arc::clone(&place.shop.app);
        crate::agent::enable(&app);
        let wrong = test(place).await;
        app.sandboxes.shutdown().await;
        wrong
    };
    on_each(of_kind(kind, name), name, &settings, with_agents).await;
    for folder in [format!("sandboxes-{port}"), format!("server-{port}")] {
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("api-maker").join(folder));
    }
}

fn of_kind(kind: &str, name: &str) -> Vec<Server> {
    let mut servers = Server::all(name);
    servers.retain(|server| server.kind == kind);
    servers
}

async fn on_each(
    servers: Vec<Server>,
    name: &str,
    settings: &[(&str, &str)],
    test: impl AsyncFn(Place) -> Vec<String>,
) {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let found = futures_util::future::join_all(servers.into_iter().map(async |server| {
        match Place::open(server, name, settings).await {
            Some(place) => test(place).await,
            None => Vec::new(),
        }
    }));
    let old: Vec<String> = found.await.into_iter().flatten().collect();
    assert!(old.is_empty(), "{} : {old:#?}", old.len());
}

/// Whatever an API writes, what is answered next is what the database holds : for the table itself, the views which show
/// it, the tables its triggers write and the ones its foreign keys change, over any number of these.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_write_reaches_what_is_kept_of_all_it_shows_in() {
    on_every_server("writes", async |place| {
        let new = || bson!({ "name": "new" });
        let of = |id: i32, more: Bson| bson!({ "find": { "id": id }, "updateData": more });
        let mut writes = vec![
            ("customers", K::UpdateById, new()),
            ("customers", K::UpdateMany, of(1, new())),
            ("customers", K::DeleteById, Bson::Undefined),
            ("customers", K::QueryDelete, bson!({ "find": { "id": 1 } })),
            ("customers", K::BulkInsert, bson!([{ "id": 9, "name": "ninth" }])),
            ("orders", K::UpdateById, new()),
            ("orders", K::UpdateMany, of(1, new())),
            ("orders", K::DeleteById, Bson::Undefined),
            ("orders", K::QueryDelete, bson!({ "find": { "id": 1 } })),
            ("orders", K::BulkInsert, bson!([{ "id": 9, "name": "ninth", "customer_id": 2 }])),
            ("notes", K::UpdateById, new()),
            ("notes", K::BulkInsert, bson!([{ "id": 9, "name": "ninth" }])),
            // Through a view, which shows one table.
            ("all_notes", K::UpdateById, new()),
            ("customers", K::UpdateMany, of(1, bson!({ "id": 5 }))),
        ];
        if place.server.kind == "POSTGRE_SQL_DB" {
            writes.extend([
                ("named_orders", K::UpdateMany, of(1, new())),
                ("events", K::UpdateMany, of(1, new())),
                ("events_low", K::UpdateMany, of(1, new())),
                ("events", K::BulkInsert, bson!([{ "id": 102, "name": "high too" }])),
                ("events_high", K::QueryDelete, bson!({ "find": { "id": 101 } })),
            ]);
        }
        let mut old = Vec::new();
        let mut shown = 0;
        for (table, kind, body) in &writes {
            let api = plain(*kind);
            let says = format!("{} of {table}", api.id());
            let (found, showed) = place
                .old_after(&says, async || {
                    place.call(table, api, body.clone()).await;
                })
                .await;
            assert!(showed > 0, "{} : {says} shows nowhere", place.server.kind);
            old.extend(found);
            shown += showed;
            place.fill().await;
        }
        assert!(shown > 3 * writes.len(), "{} : {shown} answers changed", place.server.kind);
        place.close().await;
        old
    })
    .await;
}

/// What a write does not reach is still kept : no trigger, no view and no foreign key ties the notes to the orders.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_write_leaves_what_is_kept_of_tables_it_does_not_reach() {
    on_every_server("stays", async |place| {
        let wrong = async || {
            let mut wrong = Vec::new();
            for (table, others) in [("orders", vec!["notes", "all_notes"]), ("notes", vec!["orders", "short_orders"])] {
                place.shop.forget().await;
                let mut before = BTreeMap::new();
                for other in &others {
                    before.insert(*other, place.rows(other).await);
                }
                place.run(&format!("UPDATE {} SET name = 'unseen'", others[0])).await;
                place.call(table, plain(K::UpdateById), bson!({ "name": "new" })).await;
                for other in &others {
                    if Some(&place.rows(other).await) != before.get(other) {
                        wrong.push(format!("{} : {table} written, {other} asked", place.server.kind));
                    }
                }
                place.fill().await;
            }
            wrong
        };
        // The first write of a database finds out what it does by itself. A write does not wait for that longer than a
        // moment, and drops all there is of the database then : the first ones are not looked at.
        let until = std::time::Instant::now() + Duration::from_secs(40);
        while !wrong().await.is_empty() && std::time::Instant::now() < until {}
        let wrong = wrong().await;
        place.close().await;
        wrong
    })
    .await;
}

/// Statements somebody wrote (`executeQuery`), of every form which writes rows.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_statement_somebody_wrote_reaches_what_is_kept_of_all_it_shows_in() {
    on_every_server("statements", async |place| {
        let mut written = vec![
            "UPDATE customers SET name = 'new' WHERE id = 1",
            "DELETE FROM customers WHERE id = 1",
            "UPDATE orders SET name = 'new' WHERE id = 1",
            "INSERT INTO notes (id, name) VALUES (9, 'ninth')",
            "INSERT INTO notes (id, name) SELECT id + 20, name FROM orders",
        ];
        match place.server.kind {
            "MYSQL_DB" | "MARIA_DB" => written.extend([
                "REPLACE INTO notes (id, name) VALUES (1, 'new')",
                "UPDATE orders o JOIN customers c ON c.id = o.customer_id SET o.name = 'new', c.name = 'new' WHERE o.id = 1",
                "DELETE o FROM orders o JOIN customers c ON c.id = o.customer_id WHERE c.id = 1",
                "CALL note_change('called')",
                "TRUNCATE TABLE notes",
                "INSERT INTO notes (id, name) VALUES (1, 'x') ON DUPLICATE KEY UPDATE name = 'new'",
            ]),
            _ => written.extend([
                "UPDATE orders AS o SET name = 'new' FROM customers c WHERE c.id = o.customer_id AND c.id = 1",
                "DELETE FROM orders USING customers WHERE customers.id = orders.customer_id AND customers.id = 1",
                "WITH gone AS (DELETE FROM notes RETURNING *) INSERT INTO ruled SELECT * FROM gone",
                "WITH new AS (INSERT INTO visits (id, name) VALUES (8, 'eighth') RETURNING id) SELECT * FROM new",
                "SELECT note_change('called')",
                "DO $$ BEGIN UPDATE notes SET name = 'new'; END $$",
                "DO $$ BEGIN EXECUTE 'UPDATE no' || 'tes SET name = ''new'''; END $$",
                "TRUNCATE notes, ruled",
                // (A table with a rule takes no `ON CONFLICT`.)
                "INSERT INTO visits (id, name) VALUES (1, 'x') ON CONFLICT (id) DO UPDATE SET name = 'new'",
                "UPDATE notes SET name = 'new'; UPDATE orders SET name = 'new'",
            ]),
        }
        let mut old = Vec::new();
        for statement in written {
            let (found, showed) = place
                .old_after(statement, async || {
                    let Given::Envelope(envelope) = place.execute(statement).await else { panic!("an envelope") };
                    assert_eq!(envelope.get("success"), Some(&Bson::Boolean(true)), "{statement} : {envelope}");
                })
                .await;
            assert!(showed > 0, "{} : {statement} shows nowhere", place.server.kind);
            old.extend(found);
            place.fill().await;
        }
        place.close().await;
        old
    })
    .await;
}

/// A trigger, a view and a foreign key which are made while answers are kept, by a statement given to API Maker : the next
/// write reaches what they show and write.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_is_made_later_is_followed_too() {
    on_every_server("later", async |place| {
        let mut old = Vec::new();
        // What the database does is known by then.
        place.rows("notes").await;
        place.call("notes", plain(K::UpdateById), bson!({ "name": "before" })).await;
        let view = "CREATE OR REPLACE VIEW all_notes AS SELECT id, name FROM orders";
        let Given::Envelope(envelope) = place.execute(view).await else { panic!("an envelope") };
        assert_eq!(envelope.get("success"), Some(&Bson::Boolean(true)), "{view} : {envelope}");
        let (found, _) = place
            .old_after("a view which shows other rows now", async || {
                place.call("orders", plain(K::UpdateById), bson!({ "name": "new" })).await;
            })
            .await;
        old.extend(found);
        place.close().await;
        old
    })
    .await;
}

/// A table is the same under every name it is asked by : in other letters where the server takes them for the same, with
/// its schema and without it, of another instance of the account which reaches the same server.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_table_is_the_same_under_every_name_it_has() {
    on_every_server("names", async |place| {
        let database = place.server.database.as_str();
        // An instance of its own for the same server, as a second team of an account makes one.
        let mut twin = place.instance.as_ref().clone();
        twin.extend(doc! { "_id": ObjectId::new(), "name": "twin" });
        place.shop.store(collection::INSTANCES, vec![twin]).await;
        let mut names = vec![("sql", database.to_owned(), "notes"), ("twin", database.to_owned(), "notes")];
        if place.server.kind == "POSTGRE_SQL_DB" {
            // (The connection string says which database it is : what the address names is not looked at.)
            names.extend([("sql", database.to_owned(), "public.notes"), ("sql", "another_name".to_owned(), "notes")]);
        }
        let settings = names.iter().map(|(instance, database, _)| {
            doc! {
                "user": place.shop.account, "instanceName": *instance, "databaseName": database,
                "collectionName": text::DATABASE_SETTINGS, "apiId": text::DATABASE_SETTINGS,
                "apiAccessType": "IS_PUBLIC", "enableCaching": true,
            }
        });
        place.shop.store(collection::INSTANCE_API_SETTINGS, settings.collect()).await;
        let mut old = Vec::new();
        for (written_as, (instance, database, table)) in names.iter().enumerate() {
            place.shop.forget().await;
            let mut before = Vec::new();
            for (instance, database, table) in &names {
                before.push(place.call_as((instance, database, table), plain(K::Query), bson!({})).await);
            }
            let new = bson!({ "name": format!("new {written_as}") });
            place.call_as((instance, database, table), plain(K::UpdateById), new).await;
            for ((instance, database, table), before) in names.iter().zip(before) {
                if place.call_as((instance, database, table), plain(K::Query), bson!({})).await == before {
                    let asked = format!("{instance}:{database}:{table}");
                    old.push(format!("{} : {:?} written, {asked} asked", place.server.kind, names[written_as]));
                }
            }
        }
        place.close().await;
        old
    })
    .await;
}

/// The rows of a view are in the answer of another table (`deep`), whose own answers are the only ones which are kept.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_an_answer_which_holds_rows_of_a_view_goes_with_the_tables_behind_it() {
    on_every_server("deep", async |place| {
        let stored =
            place.shop.app.meta.database().collection::<Document>(collection::INSTANCE_API_SETTINGS);
        let of_database = doc! { "user": place.shop.account, "instanceName": "sql" };
        let kept = doc! { "$set": { "enableCaching": false } };
        stored.update_one(of_database, kept).await.expect("the settings");
        // (A schema, and a setting, name their table with the schema of the database it is in.)
        let whole = |table: &str| match place.server.kind {
            "POSTGRE_SQL_DB" => format!("public.{table}"),
            _ => table.to_owned(),
        };
        let of_notes = doc! {
            "user": place.shop.account, "instanceName": "sql", "databaseName": &place.server.database,
            "collectionName": whole("notes"), "apiId": text::COLLECTION_SETTINGS, "apiAccessType": "IS_PUBLIC", "enableCaching": true,
        };
        place.shop.store(collection::INSTANCE_API_SETTINGS, vec![of_notes]).await;
        let of = |table: &str, id: Document| {
            doc! {
                "user": place.shop.account, "active": true, "instanceName": "sql",
                "databaseName": &place.server.database, "collectionName": whole(table),
                "properties": { "id": id, "name": { "__type": "string" } }, "calculated": { "primaryKey": "id" },
            }
        };
        let refers = doc! { "__type": "number", "isPrimaryKey": true, "table": whole("short_orders") };
        let schemas = vec![of("notes", refers), of("short_orders", doc! { "__type": "number", "isPrimaryKey": true })];
        place.shop.store(collection::SCHEMAS, schemas).await;
        let ask = async || place.call("notes", schema(K::Query), bson!({ "deep": ["id"] })).await;
        let mut old = Vec::new();
        // (A table nothing is kept of itself is written without a word to Redis until somebody asked for its rows : the
        // answers which hold them are kept from a little later on.)
        place.shop.app.answers.every_write_tells();
        for (table, kind) in [("orders", K::UpdateById), ("orders", K::DeleteById), ("customers", K::DeleteById)] {
            place.shop.forget().await;
            let first = ask().await;
            assert!(first.contains(r#""id":{"#), "the row of the view : {first}");
            place.run("UPDATE notes SET name = 'unseen'").await;
            if ask().await != first {
                old.push(format!("{} : not kept", place.server.kind));
            }
            place.call(table, plain(kind), bson!({ "name": "new" })).await;
            if ask().await == first {
                old.push(format!("{} : {kind:?} of {table}", place.server.kind));
            }
            place.fill().await;
        }
        place.close().await;
        old
    })
    .await;
}

/// A write which changed no row leaves everything as it is, unless a trigger runs for it all the same : one which runs once for
/// a statement, whatever that found.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_write_which_changed_no_row_reaches_only_what_a_trigger_of_it_writes() {
    on_every_server("no_row", async |place| {
        let kind = place.server.kind;
        let triggers: &[&str] = match kind {
            "POSTGRE_SQL_DB" => &[
                "CREATE FUNCTION visits_written() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN INSERT INTO changes (name) VALUES ('visits'); RETURN NULL; END $$",
                "CREATE TRIGGER visits_u AFTER UPDATE ON visits FOR EACH STATEMENT EXECUTE FUNCTION visits_written()",
            ],
            // (These know triggers of single rows only.)
            _ => &["CREATE TRIGGER visits_u AFTER UPDATE ON visits FOR EACH ROW INSERT INTO changes (name) VALUES ('visits')"],
        };
        for statement in triggers {
            place.run(statement).await;
        }
        let of_statements = !matches!(kind, "MYSQL_DB" | "MARIA_DB");
        let nobody = || bson!({ "find": { "id": 999 }, "updateData": { "name": "new" } });
        let unseen = |table: &str| format!("UPDATE {table} SET name = 'unseen'");
        let total = "UPDATE totals SET name = 77".to_owned();
        let mut wrong = Vec::new();
        // (Nobody knows how the tables hang together when the first one is written : everything goes then.)
        place.rows("notes").await;
        place.call("notes", plain(K::UpdateById), bson!({ "name": "before" })).await;
        for _ in 0..200 {
            let before = place.rows("orders").await;
            place.call("customers", plain(K::UpdateMany), nobody()).await;
            place.run(&unseen("orders")).await;
            let is_kept = place.rows("orders").await == before;
            place.fill().await;
            place.shop.forget().await;
            if is_kept {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        for (table, asked, goes) in [
            ("customers", "customers", false),
            ("customers", "named_orders", false),
            ("visits", "visits", of_statements),
            ("visits", "changes", of_statements),
            ("visits", "totals", of_statements),
            ("visits", "orders", false),
        ] {
            place.fill().await;
            place.shop.forget().await;
            let first = place.rows(asked).await;
            place.run(&if asked == "totals" { total.clone() } else { unseen(asked.trim_start_matches("named_")) }).await;
            place.call(table, plain(K::UpdateMany), nobody()).await;
            let went = place.rows(asked).await != first;
            // (Whether a trigger of single rows ran can not be told by how many rows were changed : what it can write goes.)
            let can_go = goes || (table == "visits" && !of_statements && asked != "orders");
            if went != goes && !(went && can_go) {
                wrong.push(format!("{kind} : no row of {table} written, {asked} asked : dropped {went}"));
            }
        }
        place.close().await;
        wrong
    })
    .await;
}

/// The answers of a custom API go with the tables its list names : with a view, whatever is written of what the view shows.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_custom_api_which_names_a_view_goes_with_the_tables_behind_it() {
    on_every_server("named", async |place| {
        let of = |table: &str| format!("DB:sql:{}:{table}", place.server.database);
        // (Nothing is kept of a table itself here.)
        let stored = place.shop.app.meta.database().collection::<Document>(collection::INSTANCE_API_SETTINGS);
        let none = doc! { "$set": { "enableCaching": false } };
        stored.update_many(doc! { "user": place.shop.account }, none).await.expect("the settings");
        place.shop.app.meta.cache().invalidate(collection::INSTANCE_API_SETTINGS);
        let lists =
            [("short_orders", ["orders", "customers"].as_slice()), ("totals", &["orders"]), ("all_notes", &["notes"])];
        let mut keys = Vec::new();
        for (named, tables) in lists {
            keys.push((named, tables, place.shop.custom_api_of(&of(named)).await));
        }
        let mut wrong = Vec::new();
        let write = async |table: &str| {
            for (_, _, key) in &keys {
                place.shop.make(key).await;
            }
            place.call(table, plain(K::UpdateById), bson!({ "name": "new" })).await;
            let mut found = Vec::new();
            for (named, tables, key) in &keys {
                if place.shop.is_kept(key).await == tables.contains(&table) {
                    let done = if tables.contains(&table) { "kept" } else { "dropped" };
                    found.push(format!(
                        "{} : {table} written, the custom API which names {named} is {done}",
                        place.server.kind
                    ));
                }
            }
            place.fill().await;
            found
        };
        // The first writes find out how the tables hang together : everything goes with them.
        let until = std::time::Instant::now() + Duration::from_secs(40);
        while !write("notes").await.is_empty() && std::time::Instant::now() < until {}
        for table in ["notes", "orders", "customers", "visits"] {
            wrong.extend(write(table).await);
        }
        place.close().await;
        wrong
    })
    .await;
}

/// MongoDB : a view shows a collection and the ones its stages read, a view of a view, and so does an aggregation which
/// reads a view.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_which_shows_a_view_of_mongodb_goes_with_the_collections_behind_it() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open_with("follow_views", Keeping::TheDatabase, &[]).await else { return };
    let views = [
        doc! { "create": "named_orders", "viewOn": "orders", "pipeline": [
            { "$lookup": { "from": "customers", "localField": "customer_id", "foreignField": "_id", "as": "customer" } },
        ] },
        doc! { "create": "short_orders", "viewOn": "named_orders", "pipeline": [
            { "$project": { "name": 1, "customer.name": 1 } },
        ] },
        doc! { "create": "all_notes", "viewOn": "notes", "pipeline": [] },
    ];
    for view in views {
        shop.rows.run_command(view).await.expect("a view");
    }
    let sort = || bson!({ "sort": { "_id": 1, "customer_id": 1 } });
    let of_notes =
        bson!([{ "$lookup": { "from": "short_orders", "pipeline": [{ "$sort": { "_id": 1 } }], "as": "all" } }]);
    let questions = [
        ("named_orders", plain(K::Query), sort()),
        ("short_orders", plain(K::Query), sort()),
        ("notes", plain(K::Aggregate), of_notes),
        ("all_notes", plain(K::Query), sort()),
    ];
    let mut old = Vec::new();
    for (table, api) in [
        ("orders", plain(K::UpdateById)),
        ("orders", schema(K::DeleteById)),
        ("customers", plain(K::UpdateById)),
        ("customers", schema(K::UpdateMany)),
    ] {
        shop.forget().await;
        let mut first = Vec::new();
        for (asked, of, body) in &questions {
            first.push(shop.call(asked, *of, Document::new(), body.clone()).await);
        }
        shop.rename_unseen("notes", 1, "unseen").await;
        shop.write(table, api).await;
        for ((asked, of, body), first) in questions.iter().zip(first) {
            let is_kept = shop.call(asked, *of, Document::new(), body.clone()).await == first;
            if is_kept != (*asked == "all_notes") {
                old.push(format!("{} of {table} : {asked}, kept {is_kept}", api.id()));
            }
        }
        for table in ["notes", "orders", "customers"] {
            shop.fill(table).await;
        }
    }
    shop.close().await;
    assert!(old.is_empty(), "{old:#?}");
}
