//! A request works on the database it names, whichever one the connection string of its instance names. What the login of the
//! connection string may do there says the database : its own words are the answer when it refuses.
//!
//! The tests need a MongoDB (`AM_TEST_MONGODB`), a Redis (`AM_TEST_REDIS`) and the servers they are about (`AM_TEST_MYSQL`,
//! `AM_TEST_MARIADB`, `AM_TEST_PERCONA`, `AM_TEST_TIDB`, `AM_TEST_POSTGRESQL`). `AM_TEST_MONGODB_LOGINS` is the administrator of a
//! MongoDB which asks who signs in : one of those knows what a login may do.

use bson::{Bson, Document, bson, doc};

use super::row_owner_live_tests::{Said, Site};
use crate::app::collection;
use crate::consts::{InstanceApi, InstanceApiKind as K};
use crate::request::ApiRequest;
use crate::system::SystemApi;

/// The password of the login which may open one database.
const PASSWORD: &str = "Reader_2026";
/// The row of `orders` in the other database.
const ROW: &str = "(1, 1, 900, 'elsewhere', 1)";

/// What makes another database with a table `orders`, and a login which may open the first one alone.
struct Makes {
    /// Statements of the administrator of the server.
    server: Vec<String>,
    /// In the first database, and in the other one.
    first: Vec<String>,
    other: Vec<String>,
    /// What removes them.
    gone: Vec<String>,
    /// What the database says to the login which may not open the other one.
    refusal: &'static str,
}

fn makes(kind: &str, first: &str, other: &str, login: &str) -> Makes {
    let columns = |number: &str, text: &str| {
        [("id", number), ("customer_id", number), ("total", number), ("status", text), ("only_here", number)]
            .map(|(name, of)| format!("{name} {of}{}", if name == "id" { " PRIMARY KEY" } else { "" }))
            .join(", ")
    };
    match kind {
        "MYSQL_DB" | "MARIA_DB" => Makes {
            server: vec![
                format!("CREATE DATABASE `{other}`"),
                format!("CREATE TABLE `{other}`.orders ({})", columns("INT", "VARCHAR(80)")),
                format!("INSERT INTO `{other}`.orders VALUES {ROW}"),
                format!("CREATE USER '{login}'@'%' IDENTIFIED BY '{PASSWORD}'"),
                format!("GRANT ALL ON `{first}`.* TO '{login}'@'%'"),
            ],
            first: vec![],
            other: vec![],
            gone: vec![format!("DROP DATABASE `{other}`"), format!("DROP USER '{login}'@'%'")],
            refusal: "denied to user",
        },
        "POSTGRE_SQL_DB" => Makes {
            server: vec![
                format!("CREATE DATABASE \"{other}\""),
                format!("REVOKE CONNECT ON DATABASE \"{other}\" FROM PUBLIC"),
                format!("CREATE ROLE {login} LOGIN PASSWORD '{PASSWORD}'"),
            ],
            first: vec![format!("GRANT SELECT ON ALL TABLES IN SCHEMA public TO {login}")],
            other: vec![
                format!("CREATE TABLE orders ({})", columns("INT", "VARCHAR(80)")),
                format!("INSERT INTO orders VALUES {ROW}"),
            ],
            gone: vec![format!("DROP DATABASE \"{other}\" WITH (FORCE)"), format!("DROP ROLE {login}")],
            refusal: "permission denied for database",
        },
        kind => panic!("{kind} is asked in documents"),
    }
}

/// A server with two databases, each with a table `orders` of its own. The connection string of the instance `db` names the first
/// one.
struct Two {
    site: Site,
    other: String,
    login: String,
    /// The instance whose login may open both, and what the database says to one which may not.
    both: &'static str,
    refusal: &'static str,
}

impl Two {
    async fn open(name: &str, kind: &'static str, variable: &str) -> Option<Self> {
        let mut site = Box::pin(Site::open(name, kind, variable)).await?;
        // (A name which has to be quoted.)
        let other = format!("Am-Other_{name}_{}", std::process::id());
        let login = format!("am_reader_{name}_{}", std::process::id());
        let both = "db";
        if kind == "MONGO_DB" {
            let two = Self { site, other, login, both, refusal: "not authorized on" };
            let id = bson::oid::ObjectId::parse_str(two.site.id(1)).expect("an id");
            let row = doc! { "_id": id, "customer_id": 1, "total": 900, "status": "elsewhere", "only_here": 1 };
            two.mongodb().await.collection("orders").insert_one(row).await.expect("a row");
            two.settle().await;
            return Some(two);
        }
        let made = makes(kind, &site.database, &other, &login);
        for statement in &made.server {
            site.run(&site.whole, statement).await;
        }
        for statement in &made.first {
            site.run(&site.instance, statement).await;
        }
        site.removes_after(made.gone);
        let two = Self { site, other, login, both, refusal: made.refusal };
        for statement in &made.other {
            two.sql("db", &two.other, statement).await;
        }
        two.settle().await;
        Some(two)
    }

    /// The other database of MongoDB.
    async fn mongodb(&self) -> mongodb::Database {
        crate::testing::mongodb_of_instances().await.database(&self.other)
    }

    /// The schemas of the tables, and the system APIs of the tests open to anybody.
    async fn settle(&self) {
        let open = [
            SystemApi::ExecutePlainQuery,
            SystemApi::GetTableMeta,
            SystemApi::GetIndexes,
            SystemApi::CreateIndexes,
            SystemApi::DropIndexes,
        ];
        let open = open.map(
            |api| doc! { "user": self.site.account, "apiId": api.id(), "active": true, "apiAccessType": "IS_PUBLIC" },
        );
        self.site.store(collection::SYSTEM_API_SETTINGS, open.into()).await;
        let id = if self.site.kind == "MONGO_DB" { "objectId" } else { "number" };
        let schema = doc! {
            "user": self.site.account, "active": true, "instanceName": self.both, "databaseName": &self.other,
            "collectionName": self.site.table("orders"), "calculated": { "primaryKey": self.site.key() },
            "properties": {
                self.site.key(): { "__type": id, "isPrimaryKey": true }, "customer_id": { "__type": "number" },
                "total": { "__type": "number" }, "status": { "__type": "string" },
            },
        };
        self.site.store(collection::SCHEMAS, vec![schema]).await;
    }

    /// Another instance of the account.
    async fn instance(&self, name: &str, connection_string: &str, more: Document) {
        let mut instance = doc! {
            "user": self.site.account, "active": true, "name": name, "type": self.site.kind,
            "connectionStringForTesting": connection_string,
        };
        instance.extend(more);
        self.site.store(collection::INSTANCES, vec![instance]).await;
    }

    /// An instance whose login may open the first database alone : its name.
    async fn of_the_login(&self) -> &'static str {
        let own = self.site.instance.get_str("connectionStringForTesting").expect("a connection string");
        let (scheme, address) = own.split_once("://").expect("an URL");
        let address = address.split_once('@').expect("a login").1;
        let as_login = format!("{scheme}://{}:{PASSWORD}@{address}", self.login);
        self.instance("login", &as_login, doc! {}).await;
        "login"
    }

    /// The rows a statement gives on a database of an instance, as a text.
    async fn sql(&self, instance: &str, database: &str, statement: &str) -> String {
        let app = &self.site.app;
        let user = app.find_one(collection::USERS, doc! { "_id": self.site.account }).await.expect("read");
        let of = doc! { "user": self.site.account, "name": instance };
        let instance = app.find_one(collection::INSTANCES, of).await.expect("read").expect("the instance");
        let user = user.expect("the account");
        let (am, engine) =
            crate::sites::instances::reach(app, &user, instance, database, "").await.expect("the server");
        let ran = engine.run_plain(app, &am, database, &Bson::from(statement)).await;
        ran.unwrap_or_else(|thrown| panic!("{database} : {statement} : {thrown:?}")).to_string()
    }

    /// What an API of the table `orders` answers, of a database of an instance.
    async fn ask(&self, of: (&str, &str), api: InstanceApi, id: Option<u8>, body: Bson) -> Said {
        let (instance, database) = of;
        let mut request = self.site.request("root", "orders", api, (id, doc! {}, body));
        request.url = request.url.replace(&format!("/db/{}/", self.site.database), &format!("/{instance}/{database}/"));
        request.params.extend(doc! { "instanceName": instance, "database": database, "field": "total" });
        self.site.sent(request, api).await
    }

    /// The totals of the rows the APIs which read give of a database, all of them the same.
    async fn totals(&self, of: (&str, &str)) -> String {
        let mut answers = std::collections::BTreeMap::<String, Vec<InstanceApi>>::new();
        for schema in [false, true] {
            // (The other database has a schema for the instance which may open both, the first one for the one of the site.)
            if schema && of != (self.both, self.other.as_str()) && of != ("db", self.site.database.as_str()) {
                continue;
            }
            let mut asked = vec![(K::GetAll, Bson::Undefined), (K::GetAllStream, Bson::Undefined)];
            asked.extend(
                [K::Query, K::QueryStream, K::Distinct, K::DistinctQuery].map(|kind| (kind, bson!({ "find": {} }))),
            );
            if self.site.kind == "MONGO_DB" {
                asked.push((K::Aggregate, bson!([{ "$match": {} }])));
            }
            for (kind, body) in asked {
                let api = InstanceApi { kind, schema };
                answers.entry(totals_of(&self.ask(of, api, None, body).await)).or_default().push(api);
            }
        }
        if answers.len() == 1 { answers.into_keys().next().expect("an answer") } else { format!("{answers:?}") }
    }

    /// What a system API answers.
    async fn system(&self, api: SystemApi, body: Bson) -> Said {
        let request = ApiRequest {
            method: "POST".to_owned(),
            url: format!("/api/system-api/shop{}", api.path()),
            params: doc! { "apiPath": "shop" },
            body,
            request_id: uuid::Uuid::new_v4().to_string(),
            remote_ip: "127.0.0.1".to_owned(),
            ..ApiRequest::default()
        };
        let given = Box::pin(crate::system::call(&self.site.app, request, api)).await.expect("an answer");
        let crate::instance::Given::Envelope(envelope) = given else { panic!("an envelope") };
        Said::of(&envelope)
    }

    async fn close(self) {
        if self.site.kind == "MONGO_DB" {
            self.mongodb().await.drop().await.expect("dropped");
        }
        self.site.close().await;
    }
}

/// The totals an answer holds, of rows or by themselves, or how it was refused.
fn totals_of(said: &Said) -> String {
    if said.status >= 300 {
        return format!("{} {}", said.status, said.message);
    }
    let total = |row: &Bson| {
        let value = row.as_document().map_or(Some(row), |row| row.get("total"))?;
        am_value::js::value::as_number(value).map(|total| total.to_string())
    };
    let mut totals: Vec<String> = match &said.data {
        Bson::Array(rows) => rows.iter().filter_map(total).collect(),
        row => total(row).into_iter().collect(),
    };
    totals.sort_unstable();
    totals.join(" ")
}

/// The APIs of a table and the ones which are told a database in their body work on the database they are asked for.
async fn each_database_has_its_own_rows(name: &str, kind: &'static str, variable: &str) {
    let Some(two) = Box::pin(Two::open(name, kind, variable)).await else {
        eprintln!("not tested : {kind} ({variable} is not set)");
        return;
    };
    let (first, other, both) = (two.site.database.clone(), two.other.clone(), two.both);
    let mut wrong = Vec::new();
    let mut is = |what: String, found: String, wanted: &str| {
        if found != wanted {
            wrong.push(format!("{kind} : {what} : {found}, not {wanted}"));
        }
    };
    is("the first one".to_owned(), two.totals(("db", &first)).await, "5 6 7");
    is("the other one".to_owned(), two.totals((both, &other)).await, "900");
    for schema in [false, true] {
        for (of, one, count) in [(("db", first.as_str()), "5", "3"), ((both, other.as_str()), "900", "1")] {
            let said = two.ask(of, InstanceApi { kind: K::GetById, schema }, Some(1), Bson::Undefined).await;
            is(format!("the row by its id, of {of:?}"), totals_of(&said), one);
            let said = two.ask(of, InstanceApi { kind: K::Count, schema }, None, bson!({ "find": {} })).await;
            is(format!("the count, of {of:?}"), totals_of(&said), count);
        }
    }
    let table = two.site.table("orders");
    let of_table =
        |instance: &str, database: &str| doc! { "instance": instance, "database": database, "collection": &table };
    // The columns of the table, which are not the same in both.
    for (instance, database, has) in [(both, &other, true), ("db", &first, false)] {
        let said = two.system(SystemApi::GetTableMeta, bson!([of_table(instance, database)])).await;
        let shown = said.data.to_string();
        let found = shown.contains("only_here") && shown.contains("customer_id");
        is(format!("the columns of {database} : {shown} {}", said.message), found.to_string(), &has.to_string());
    }
    // What is written is written there, and nowhere else.
    // (Replace by id is an API of MongoDB.)
    let put = if kind == "MONGO_DB" { K::ReplaceById } else { K::UpdateById };
    let row = |id: u8, total: i32| bson!({ two.site.key(): two.site.id(id), "customer_id": 1, "total": total, "status": "new" });
    for schema in [false, true] {
        for (kind, id, body, wanted) in [
            (K::BulkInsert, None, row(30, 1000), "1000 900"),
            (K::UpdateMany, None, bson!({ "find": { "total": 1000 }, "updateData": { "total": 1001 } }), "1001 900"),
            (K::UpdateById, Some(1), bson!({ "total": 901 }), "1001 901"),
            (put, Some(1), bson!({ "customer_id": 1, "total": 902, "status": "put" }), "1001 902"),
            (K::MasterSave, None, row(31, 2000), "1001 2000 902"),
            (K::DeleteById, Some(31), Bson::Undefined, "1001 902"),
            (K::QueryDelete, None, bson!({ "find": { "total": 1001 } }), "902"),
            (K::UpdateById, Some(1), bson!({ "total": 900 }), "900"),
        ] {
            let said = two.ask((both, &other), InstanceApi { kind, schema }, id, body).await;
            let what = format!("{kind:?}, by its schema : {schema}, {} {}", said.status, said.message);
            is(what, two.totals((both, &other)).await, wanted);
        }
        is("the first one after them".to_owned(), two.totals(("db", &first)).await, "5 6 7");
    }
    if kind == "MONGO_DB" {
        let push = bson!({ "find": {}, "operations": [{ "operation": "push", "path": "tags", "dataToPush": ["x"] }] });
        let said = two.ask((both, &other), InstanceApi { kind: K::ArrayOperations, schema: false }, None, push).await;
        for (of, wanted) in [((both, other.as_str()), "900"), (("db", first.as_str()), "")] {
            let tagged = InstanceApi { kind: K::Query, schema: false };
            let found = two.ask(of, tagged, None, bson!({ "find": { "tags": "x" } })).await;
            is(format!("an array operation, {} {} : {of:?}", said.status, said.message), totals_of(&found), wanted);
        }
    }
    // An index is made there, listed there, and removed there.
    let name = "am_named_total";
    let mut index = of_table(both, &other);
    index.extend(doc! { "name": name, "fields": [{ "name": "total" }] });
    let mut dropped = of_table(both, &other);
    dropped.insert("indexes", vec![name]);
    let said = two.system(SystemApi::CreateIndexes, bson!({ "indexes": [index] })).await;
    is(
        format!("an index : {} {}", said.data, said.message),
        said.data.to_string().contains("CREATED").to_string(),
        "true",
    );
    for (instance, database, has) in [(both, &other, true), ("db", &first, false)] {
        let said = two.system(SystemApi::GetIndexes, bson!([of_table(instance, database)])).await;
        let is_listed = said.status < 300 && said.data.to_string().contains(name);
        is(
            format!("the indexes of {database} : {} {}", said.data, said.message),
            is_listed.to_string(),
            &has.to_string(),
        );
    }
    let said = two.system(SystemApi::DropIndexes, Bson::Document(dropped)).await;
    is(
        format!("no index : {} {}", said.data, said.message),
        said.data.to_string().contains("DROPPED").to_string(),
        "true",
    );
    // The login which may not open the other one is told so by the database, whatever it asks for.
    let login = if kind == "MONGO_DB" { None } else { Some(two.of_the_login().await) };
    if let Some(login) = login {
        is("the first one by its login".to_owned(), two.totals((login, &first)).await, "5 6 7");
        let change = bson!({ "find": { "total": 900 }, "updateData": { "total": 1 } });
        for (kind, body) in [
            (K::Query, bson!({ "find": {} })),
            // (TiDB lets anybody count the rows of a table, as long as no column is named.)
            (K::Count, bson!({ "find": { "total": { "$gt": 0 } } })),
            (K::UpdateMany, change),
            (K::QueryDelete, bson!({ "find": { "total": 900 } })),
        ] {
            let said = two.ask((login, &other), InstanceApi { kind, schema: false }, None, body).await;
            let is_refused = said.status >= 400 && said.message.contains(two.refusal);
            let what = format!("{kind:?} without the right : {} {} {}", said.status, said.data, said.message);
            is(what, is_refused.to_string(), "true");
        }
        is("the other one after them".to_owned(), two.totals((both, &other)).await, "900");
    }
    two.close().await;
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

macro_rules! on_each {
    ($($test:ident($kind:literal, $variable:literal);)*) => {
        $(
            #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
            async fn $test() {
                each_database_has_its_own_rows(concat!("named_", stringify!($test)), $kind, $variable).await;
            }
        )*
    };
}

on_each! {
    mysql("MYSQL_DB", "AM_TEST_MYSQL");
    percona("MYSQL_DB", "AM_TEST_PERCONA");
    tidb("MYSQL_DB", "AM_TEST_TIDB");
    mariadb("MARIA_DB", "AM_TEST_MARIADB");
    postgresql("POSTGRE_SQL_DB", "AM_TEST_POSTGRESQL");
    mongodb("MONGO_DB", "AM_TEST_MONGODB");
}

/// A MongoDB which asks who signs in refuses what a login may not do, in its own words.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn mongodb_says_what_a_login_may_not_do() {
    let Ok(server) = std::env::var("AM_TEST_MONGODB_LOGINS") else {
        eprintln!("not tested : MONGO_DB with logins (AM_TEST_MONGODB_LOGINS is not set)");
        return;
    };
    let Some(two) = Box::pin(Two::open("named_logins", "MONGO_DB", "AM_TEST_MONGODB")).await else { return };
    let client = mongodb::Client::with_uri_str(&server).await.expect("a client");
    let (first, other) = (client.database(&two.site.database), client.database(&two.other));
    for (database, total) in [(&first, 5), (&other, 900)] {
        database.collection("orders").insert_one(doc! { "total": total }).await.expect("a row");
    }
    let user = doc! {
        "createUser": &two.login, "pwd": PASSWORD, "roles": [{ "role": "readWrite", "db": first.name() }],
    };
    first.run_command(user).await.expect("a login");
    // The connection string names the database the login is of, and may open.
    let address = server.rsplit_once('@').expect("a login").1.split(['/', '?']).next().unwrap_or_default();
    let login = format!("mongodb://{}:{PASSWORD}@{address}/{}?directConnection=true", two.login, first.name());
    two.instance("login", &login, doc! {}).await;
    assert_eq!(two.totals(("login", first.name())).await, "5");
    let mut wrong = Vec::new();
    for (kind, body) in [
        (K::Query, bson!({ "find": {} })),
        (K::Aggregate, bson!([{ "$match": {} }])),
        (K::UpdateMany, bson!({ "find": { "total": 900 }, "updateData": { "$set": { "total": 1 } } })),
        (K::QueryDelete, bson!({ "find": { "total": 900 } })),
    ] {
        let said = two.ask(("login", other.name()), InstanceApi { kind, schema: false }, None, body).await;
        if said.status < 400 || !said.message.contains(two.refusal) {
            wrong.push(format!("{kind:?} : {} {} {}", said.status, said.data, said.message));
        }
    }
    let left = other.collection::<Document>("orders").count_documents(doc! { "total": 900 }).await.expect("counted");
    first.run_command(doc! { "dropUser": &two.login }).await.expect("removed");
    for database in [first, other] {
        database.drop().await.expect("dropped");
    }
    two.close().await;
    assert!(wrong.is_empty() && left == 1, "{left} {}", wrong.join("\n"));
}

/// The statement of a plain query runs in the database the body names, and in the one of the connection string when it names none.
/// (A connection of PostgreSQL is one to a database. The statements of the other SQL databases name it themselves.)
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plain_query_on_postgresql_runs_in_the_database_it_names() {
    let Some(two) = Box::pin(Two::open("named_plain", "POSTGRE_SQL_DB", "AM_TEST_POSTGRESQL")).await else { return };
    let (first, other) = (two.site.database.clone(), two.other.clone());
    let query = "SELECT current_database()::text AS name, (SELECT max(total) FROM orders) AS most";
    for (database, name, most) in [(Some(&first), &first, "7"), (Some(&other), &other, "900"), (None, &first, "7")] {
        let mut body = doc! { "instance": "db", "query": query };
        if let Some(database) = database {
            body.insert("database", database);
        }
        let said = two.system(SystemApi::ExecutePlainQuery, Bson::Document(body)).await;
        let shown = said.data.to_string();
        assert!(shown.contains(name.as_str()) && shown.contains(most), "{database:?} : {shown} {}", said.message);
    }
    let body = bson!({ "instance": "db", "database": "am_nowhere", "query": query });
    let said = two.system(SystemApi::ExecutePlainQuery, body).await;
    assert!(said.message.contains(r#"database \"am_nowhere\" does not exist"#), "{} {}", said.status, said.message);
    // A connection string without a database goes to the ones it is asked for as well.
    let named = std::env::var("AM_TEST_POSTGRESQL").expect("the server");
    two.instance("free", &named.splitn(4, '/').take(3).collect::<Vec<_>>().join("/"), doc! {}).await;
    assert_eq!(two.totals(("free", &first)).await, "5 6 7");
    assert_eq!(two.totals(("free", &other)).await, "900");
    two.close().await;
}
