//! Permanently Delete of the page of databases (`table-designer/:instanceName/drop-database`) on real servers, for every
//! kind : the statements are shown first, then run, and the database goes. The pages of the panel which read its
//! tables first leave connections of this server open to it : they never keep it from going. The connections of
//! another server make PostgreSQL refuse until the person asks to close them (`force`). A database which is not there
//! is a statement which failed, said in the report the panel shows. Edit of the page renames a database the panel read the same way.
//!
//! The servers are the scratch ones of `scripts/test-all/services.sh` ; a kind whose variable is not set is skipped.
//!
//! ```sh
//! AM_TEST_MONGODB='mongodb://127.0.0.1:27197/am_test_all?replicaSet=rs0&directConnection=true' AM_TEST_REDIS=127.0.0.1:6497 \
//! AM_TEST_MYSQL='mysql://root:scratch@127.0.0.1:33417' AM_TEST_MARIADB='mysql://root:scratch@127.0.0.1:33418' \
//! AM_TEST_POSTGRESQL='postgres://postgres:scratch@127.0.0.1:54417/postgres' \
//! CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm cargo test -p am-core --lib sites::instances::drop_database_tests
//! ```

use bson::{Bson, Document, doc};

use crate::request::ApiRequest;
use crate::testing::{Installation, first};

/// A request of a page of the instance `db` of the account `api_path`.
fn request(api_path: &str, body: Document) -> ApiRequest {
    ApiRequest {
        method: "POST".to_owned(),
        params: doc! { "apiPath": api_path, "instanceName": "db" },
        body: Bson::Document(body),
        ..ApiRequest::default()
    }
}

/// What the page which removes a database answers : the statements shown (`run` not set), or what became of them.
async fn drop_page(site: &Installation, api_path: &str, body: Document) -> Document {
    let asked = request(api_path, body.clone());
    let answer = Box::pin(super::designer::drop_database(&site.app, &asked, api_path, None))
        .await
        .unwrap_or_else(|thrown| panic!("{body} : {thrown:?}"));
    answer.as_document().cloned().unwrap_or_else(|| panic!("an object : {answer}"))
}

/// What the page which changes a database answers (Edit of the page of databases).
async fn alter_page(site: &Installation, api_path: &str, body: Document) -> Document {
    let asked = request(api_path, body.clone());
    let answer = Box::pin(super::designer::alter_database(&site.app, &asked, api_path, None))
        .await
        .unwrap_or_else(|thrown| panic!("{body} : {thrown:?}"));
    answer.as_document().cloned().unwrap_or_else(|| panic!("an object : {answer}"))
}

/// What became of each statement of the report of an answer.
fn statuses(answer: &Document) -> Vec<String> {
    let report = answer.get_document("report").unwrap_or_else(|_| panic!("a report : {answer}"));
    report
        .get_array("statements")
        .map(|statements| {
            statements
                .iter()
                .filter_map(Bson::as_document)
                .map(|statement| statement.get_str("status").unwrap_or_default().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// The words of the database for the statement which failed, as the panel shows them.
fn failed_with(answer: &Document) -> String {
    let report = answer.get_document("report").unwrap_or_else(|_| panic!("a report : {answer}"));
    let failed = report
        .get_array("statements")
        .ok()
        .and_then(|statements| {
            statements
                .iter()
                .filter_map(Bson::as_document)
                .find(|statement| statement.get_str("status").ok() == Some("failed"))
        })
        .unwrap_or_else(|| panic!("a statement which failed : {answer}"));
    failed.get_document("error").ok().and_then(|error| error.get_str("message").ok()).unwrap_or_default().to_owned()
}

/// A statement run on a database of the instance, through the pools of the installation : it panics when it fails.
async fn sql(site: &Installation, database: &str, statement: &str) -> Vec<Document> {
    site.sql(database, statement).await.unwrap_or_else(|error| panic!("{statement} : {error}"))
}

/// A kind of SQL database, as the test makes, reads and counts its databases.
struct Sql {
    kind: &'static str,
    /// The statements which make a database with a table of rows : each in the database it names.
    make: fn(&str) -> Vec<(String, String)>,
    /// A statement which reads the table, as a page of the panel does : the connection stays in the pools.
    read: fn(&str) -> (String, String),
    /// A statement whose first value says how many databases of that name the server has.
    count: fn(&str) -> (String, String),
    /// The statement which removes what is left of a database, whatever holds it.
    clean: fn(&str) -> (String, String),
}

impl Sql {
    async fn make(&self, site: &Installation, database: &str) {
        let _ = self.clean(site, database).await;
        for (inside, statement) in (self.make)(database) {
            sql(site, &inside, &statement).await;
        }
        self.read(site, database).await;
        assert_eq!(self.count(site, database).await, "1", "{} : {database} is made", self.kind);
    }

    async fn read(&self, site: &Installation, database: &str) {
        let (inside, statement) = (self.read)(database);
        assert_eq!(first(&sql(site, &inside, &statement).await), "3", "{} : the rows of {database}", self.kind);
    }

    async fn count(&self, site: &Installation, database: &str) -> String {
        let (inside, statement) = (self.count)(database);
        first(&sql(site, &inside, &statement).await)
    }

    async fn clean(&self, site: &Installation, database: &str) -> Result<Vec<Document>, String> {
        let (inside, statement) = (self.clean)(database);
        site.sql(&inside, &statement).await
    }
}

/// The page removes a database the pages of the panel read : the statements are shown first and nothing runs, then
/// they run in their order and the database is gone. The same page on a database which is not there says the
/// statement failed, with the words of the database.
async fn removed_after_it_was_read(site: &Installation, test: &str, of: &Sql, database: &str) {
    of.make(site, database).await;
    let shown = drop_page(site, test, doc! { "database": database }).await;
    assert_eq!(shown.get_bool("valid").ok(), Some(true), "{shown}");
    assert!(shown.get("report").is_none(), "nothing runs before the person says so : {shown}");
    let statements = shown.get_array("statements").map(Vec::len).unwrap_or_default();
    assert!(statements > 0, "{shown}");
    assert!(!shown.get_str("script").unwrap_or_default().is_empty(), "{shown}");
    assert_eq!(of.count(site, database).await, "1", "{} : shown only", of.kind);

    let ran = drop_page(site, test, doc! { "database": database, "run": true }).await;
    assert_eq!(statuses(&ran), vec!["done"; statements], "{} : {ran}", of.kind);
    assert_eq!(of.count(site, database).await, "0", "{} : {database} is gone", of.kind);

    let again = drop_page(site, test, doc! { "database": database, "run": true }).await;
    assert_eq!(statuses(&again).first().map(String::as_str), Some("failed"), "{} : {again}", of.kind);
    assert!(!failed_with(&again).is_empty(), "{} : the panel shows why : {again}", of.kind);
}

/// Edit of the page of databases renames a database the pages of the panel read, as Permanently Delete removes one : the
/// connections of this server to it never keep it from it. The rows go with it.
async fn renamed_after_it_was_read(site: &Installation, test: &str, of: &Sql, from: &str, to: &str) {
    let _ = of.clean(site, to).await;
    of.make(site, from).await;
    let body = doc! { "database": from, "original": { "name": from }, "design": { "name": to }, "run": true };
    let ran = alter_page(site, test, body).await;
    let said = statuses(&ran);
    assert!(!said.is_empty() && said.iter().all(|status| status == "done"), "{} : {ran}", of.kind);
    assert_eq!((of.count(site, from).await, of.count(site, to).await), ("0".to_owned(), "1".to_owned()), "{}", of.kind);
    of.read(site, to).await;
}

/// The page removes a database another server of the installation reads : the database refuses while that server
/// keeps its connection, and the database stays ; the person asks to close the connections (`force`), and it goes.
async fn removed_with_force_while_another_server_reads_it(
    site: &Installation,
    other: &Installation,
    test: &str,
    of: &Sql,
    database: &str,
) {
    of.make(site, database).await;
    of.read(other, database).await;
    let refused = drop_page(site, test, doc! { "database": database, "run": true }).await;
    assert_eq!(statuses(&refused).last().map(String::as_str), Some("failed"), "{} : {refused}", of.kind);
    assert!(!failed_with(&refused).is_empty(), "{refused}");
    assert_eq!(of.count(site, database).await, "1", "{} : {database} stays", of.kind);
    let forced = drop_page(site, test, doc! { "database": database, "force": true, "run": true }).await;
    assert!(statuses(&forced).iter().all(|status| status == "done"), "{} : {forced}", of.kind);
    assert_eq!(of.count(site, database).await, "0", "{} : {database} is gone", of.kind);
}

fn mysql() -> Sql {
    Sql {
        kind: "MYSQL",
        make: |database| {
            vec![
                (String::new(), format!("CREATE DATABASE `{database}`")),
                (String::new(), format!("CREATE TABLE `{database}`.orders (id INT PRIMARY KEY)")),
                (String::new(), format!("INSERT INTO `{database}`.orders (id) VALUES (1), (2), (3)")),
            ]
        },
        read: |database| (database.to_owned(), format!("SELECT COUNT(*) AS c FROM `{database}`.orders")),
        count: |database| {
            (
                String::new(),
                format!("SELECT COUNT(*) AS c FROM information_schema.SCHEMATA WHERE SCHEMA_NAME = '{database}'"),
            )
        },
        clean: |database| (String::new(), format!("DROP DATABASE IF EXISTS `{database}`")),
    }
}

#[tokio::test]
async fn on_a_server_mysql_and_mariadb_remove_a_database_the_panel_read() {
    for (variable, kind, test) in [("AM_TEST_MYSQL", "MYSQL_DB", "dd_my"), ("AM_TEST_MARIADB", "MARIA_DB", "dd_ma")] {
        let Ok(server) = std::env::var(variable) else { continue };
        let Some(site) = Installation::of(test, kind, &server).await else { return };
        let of = Sql { kind, ..mysql() };
        let database = format!("{test}_{}", std::process::id());
        Box::pin(removed_after_it_was_read(&site, test, &of, &database)).await;
        let _ = of.clean(&site, &database).await;
        site.end().await;
    }
}

fn postgresql() -> Sql {
    Sql {
        kind: "POSTGRE_SQL_DB",
        make: |database| {
            vec![
                ("postgres".to_owned(), format!("CREATE DATABASE {database}")),
                (database.to_owned(), "CREATE TABLE orders (id INT PRIMARY KEY)".to_owned()),
                (database.to_owned(), "INSERT INTO orders (id) VALUES (1), (2), (3)".to_owned()),
            ]
        },
        read: |database| (database.to_owned(), "SELECT count(*) AS c FROM orders".to_owned()),
        count: |database| {
            ("postgres".to_owned(), format!("SELECT count(*) AS c FROM pg_database WHERE datname = '{database}'"))
        },
        clean: |database| ("postgres".to_owned(), format!("DROP DATABASE IF EXISTS {database} WITH (FORCE)")),
    }
}

#[tokio::test]
async fn on_a_server_postgresql_removes_a_database_the_panel_read_and_one_another_server_reads_with_force() {
    let Ok(server) = std::env::var("AM_TEST_POSTGRESQL") else { return };
    // The instance names no database : each statement runs in the one it names.
    let server: String = server.splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
    let test = "dd_pg";
    let Some(site) = Installation::of(test, "POSTGRE_SQL_DB", &server).await else { return };
    let other = Installation::of("dd_pg_other", "POSTGRE_SQL_DB", &server).await.expect("another server");
    let of = postgresql();
    let (read, held) = (format!("dd_pg_{}", std::process::id()), format!("dd_pg_held_{}", std::process::id()));
    Box::pin(removed_after_it_was_read(&site, test, &of, &read)).await;
    Box::pin(removed_with_force_while_another_server_reads_it(&site, &other, test, &of, &held)).await;
    for database in [&read, &held] {
        let _ = of.clean(&site, database).await;
    }
    other.end().await;
    site.end().await;
}

/// A connection string of PostgreSQL can name a database. The statements about another one run in there, where its login may be ;
/// the ones about that one itself run outside of it, as nobody renames or removes the database they are in.
#[tokio::test]
async fn on_a_server_postgresql_renames_and_removes_a_database_whichever_one_the_connection_string_names() {
    let Ok(server) = std::env::var("AM_TEST_POSTGRESQL") else { return };
    let server: String = server.splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
    let test = "dd_pn";
    let name = |what: &str| format!("{test}_{what}_{}", std::process::id());
    let (mine, other, renamed) = (name("mine"), name("other"), name("to"));
    let Some(site) = Installation::of(test, "POSTGRE_SQL_DB", &format!("{server}/{mine}")).await else { return };
    let of = postgresql();
    of.make(&site, &mine).await;
    let account = doc! { "_id": bson::oid::ObjectId::parse_str(&site.account).expect("an id") };
    let user = site.app.find_one(crate::app::collection::USERS, account).await.expect("read").expect("the account");
    let db = Bson::String("db".to_owned());
    let instance = super::active_instance(&site.app, &db, user.get_object_id("_id").expect("an id")).await;
    let instance = instance.expect("read").expect("the instance");
    let (am, _) = super::reach(&site.app, &user, instance, &mine, "").await.expect("the server");
    for (database, place) in [(&other, mine.as_str()), (&mine, "postgres")] {
        let found = super::designer::goes_outside(&site.app, &am, am_ddl::Kind::PostgreSql, database).await;
        assert_eq!(found, place, "the statements about {database}");
    }

    Box::pin(renamed_after_it_was_read(&site, test, &of, &other, &renamed)).await;
    Box::pin(removed_after_it_was_read(&site, test, &of, &other)).await;
    of.read(&site, &mine).await;
    Box::pin(renamed_after_it_was_read(&site, test, &of, &mine, &renamed)).await;
    Box::pin(removed_after_it_was_read(&site, test, &of, &mine)).await;
    for database in [&mine, &other, &renamed] {
        let _ = of.clean(&site, database).await;
    }
    site.end().await;
}

#[tokio::test]
async fn on_a_server_a_database_the_panel_read_is_renamed_by_every_kind_which_renames_one() {
    let kinds = [
        ("AM_TEST_MYSQL", "MYSQL_DB", "rn_my", Sql { kind: "MYSQL_DB", ..mysql() }),
        ("AM_TEST_MARIADB", "MARIA_DB", "rn_ma", Sql { kind: "MARIA_DB", ..mysql() }),
        ("AM_TEST_POSTGRESQL", "POSTGRE_SQL_DB", "rn_pg", postgresql()),
    ];
    for (variable, kind, test, of) in kinds {
        let Ok(mut server) = std::env::var(variable) else { continue };
        if kind == "POSTGRE_SQL_DB" {
            // The instance names no database : each statement runs in the one it names.
            server = server.splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
        }
        let Some(site) = Installation::of(test, kind, &server).await else { return };
        let (from, to) = (format!("{test}_{}", std::process::id()), format!("{test}_to_{}", std::process::id()));
        Box::pin(renamed_after_it_was_read(&site, test, &of, &from, &to)).await;
        for database in [&from, &to] {
            let _ = of.clean(&site, database).await;
        }
        site.end().await;
    }
}

/// The names of the databases of a server of MongoDB.
async fn mongo_databases(client: &mongodb::Client) -> Vec<String> {
    client.list_database_names().await.expect("listed")
}

#[tokio::test]
async fn on_a_server_mongodb_removes_a_database_by_its_script() {
    let Ok(server) = std::env::var("AM_TEST_MONGODB") else { return };
    let test = "dd_mongo";
    let Some(site) = Installation::of(test, "MONGO_DB", &server).await else { return };
    let client = mongodb::Client::with_uri_str(&server).await.expect("a client");
    let tag = std::process::id();
    let (shop, other) = (format!("dd_mg_{tag}"), format!("dd_mg_{tag}_other"));
    for database in [&shop, &other] {
        let _ = client.database(database).drop().await;
        let rows: Vec<Document> = (1..=3).map(|n| doc! { "_id": n }).collect();
        client.database(database).collection::<Document>("orders").insert_many(rows).await.expect("made");
    }

    // The script of MongoDB says the database it runs in, the one of the server : the statements are what runs.
    let shown = drop_page(&site, test, doc! { "database": &shop }).await;
    assert_eq!(shown.get_bool("valid").ok(), Some(true), "{shown}");
    assert_eq!(
        shown.get_str("script").ok(),
        Some(format!("use {shop}\ndb.runCommand({{ \"dropDatabase\": 1 }});\n").as_str())
    );
    assert_eq!(
        shown.get_array("statements").ok(),
        Some(&vec![Bson::String("db.runCommand({ \"dropDatabase\": 1 });".to_owned())])
    );
    assert!(mongo_databases(&client).await.contains(&shop), "shown only");
    let ran = drop_page(&site, test, doc! { "database": &shop, "run": true }).await;
    assert_eq!(statuses(&ran), ["done"], "{ran}");
    let there = mongo_databases(&client).await;
    assert!(!there.contains(&shop) && there.contains(&other), "only the database named : {there:?}");

    for database in [&shop, &other] {
        let _ = client.database(database).drop().await;
    }
    site.end().await;
}
