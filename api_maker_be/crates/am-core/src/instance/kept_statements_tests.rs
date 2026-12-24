//! Kept answers of system APIs (`enableCaching` of their settings) : one of a statement somebody wrote (`executeQuery`) is
//! given until something it was made of changes, whatever changes it ; one of an API which does something is never given
//! again, it is done each time.
//!
//! The tests need what the ones of [`super::kept_follow_tests`] need.

use std::time::{Duration, Instant};

use bson::{Bson, Document, bson, doc};

use super::kept_deep_tests::{Keeping, Shop, plain, schema};
use super::kept_follow_tests::{Place, on_a_server_of, on_every_server};
use crate::app::collection;
use crate::consts::InstanceApiKind as K;
use crate::engine::script::{Ran, RunOptions, Statement};
use crate::system::SystemApi;

const KEPT: [SystemApi; 3] = [SystemApi::ExecutePlainQuery, SystemApi::GetTableMeta, SystemApi::GetIndexes];

impl Place {
    /// Keeps the answers of system APIs, and none of a table.
    async fn keep_only_system(&self) {
        let stored = self.shop.app.meta.database().collection::<Document>(collection::INSTANCE_API_SETTINGS);
        let none = doc! { "$set": { "enableCaching": false } };
        stored.update_many(doc! { "user": self.shop.account }, none).await.expect("the settings");
        self.shop.app.meta.cache().invalidate(collection::INSTANCE_API_SETTINGS);
        self.shop.keep_system(&KEPT).await;
    }

    async fn ask(&self, statement: &str) -> String {
        let body = bson!({ "instance": "sql", "database": &self.server.database, "query": statement });
        self.shop.system(SystemApi::ExecutePlainQuery, body).await
    }

    /// Comes back while a script waits with this statement, however long it took to come there.
    async fn sees_waiting(&self, statement: &str) {
        let text = statement.replace('\'', "''");
        let asks = match self.server.kind {
            "POSTGRE_SQL_DB" => format!(
                "SELECT count(*)::int AS n FROM pg_stat_activity WHERE datname = current_database() AND state = 'active' \
                 AND pid <> pg_backend_pid() AND query LIKE '%{text}%'"
            ),
            _ => format!(
                "SELECT count(*) AS n FROM information_schema.processlist WHERE db = DATABASE() \
                 AND id <> CONNECTION_ID() AND info LIKE '%{text}%'"
            ),
        };
        let until = Instant::now() + Duration::from_secs(60);
        while !self.says(&asks).await.contains(r#""n":1"#) {
            assert!(Instant::now() < until, "{} : no script waits with {statement}", self.server.kind);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

/// A statement which is sent again and again makes old what it writes each time, whatever is remembered of it. A view which is
/// made between is followed from then on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_statement_which_is_sent_again_and_again_is_told_each_time() {
    on_every_server("again", async |place| {
        let mut wrong = Vec::new();
        let kind = place.server.kind;
        // (Whoever writes first waits for what is known of the database.)
        place.execute("UPDATE notes SET name = 'none' WHERE id = 1").await;
        let mut told = async |statement: &str, table: &str, says: &str| {
            for round in 0..5 {
                let first = place.rows(table).await;
                place.run("UPDATE notes SET name = 'by nobody' WHERE id = 1").await;
                if place.rows(table).await != first {
                    wrong.push(format!("{kind} : {says}, round {round} : not kept"));
                }
                place.execute(statement).await;
                if place.rows(table).await == first {
                    wrong.push(format!("{kind} : {says}, round {round} : old"));
                }
                // (So that the next round finds another row.)
                place.run("UPDATE notes SET name = 'before' WHERE id = 1").await;
                place.shop.forget().await;
            }
        };
        let write = "UPDATE notes SET name = 'after' WHERE id = 1";
        told(write, "notes", "its table").await;
        told(write, "all_notes", "a view").await;
        place.execute("CREATE VIEW later AS SELECT id, name FROM notes").await;
        told(write, "later", "a view which was made between").await;
        place.close().await;
        wrong
    })
    .await;
}

/// The answer of a statement which reads is given again until one of the tables it reads is written : by an API, by another
/// statement, by a trigger, with a row it refers to. (Nothing is kept of any table itself.)
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_a_statement_answered_goes_with_what_it_reads() {
    on_every_server("asked", async |place| {
        place.keep_only_system().await;
        let mut asked = vec![
            ("SELECT id, name FROM notes ORDER BY id", vec!["notes"]),
            ("SELECT id, name FROM short_orders ORDER BY id", vec!["orders", "customers"]),
            ("SELECT name FROM totals", vec!["orders", "customers"]),
            (
                "SELECT o.id, (SELECT COUNT(*) FROM notes) FROM orders o WHERE o.id IN (SELECT id FROM customers) ORDER BY o.id",
                vec!["notes", "orders", "customers"],
            ),
        ];
        if place.server.kind == "POSTGRE_SQL_DB" {
            asked.push(("SELECT id, name FROM first_orders()", vec!["orders", "customers"]));
        }
        let is_mysql = matches!(place.server.kind, "MYSQL_DB" | "MARIA_DB");
        let mut wrong = Vec::new();
        for (statement, tables) in asked {
            let counts = statement.contains("totals");
            for table in ["notes", "orders", "customers"] {
                // (These two run no trigger for the rows which go with the one they refer to.)
                if is_mysql && counts && table == "customers" {
                    continue;
                }
                for by_api in [true, false] {
                    place.shop.forget().await;
                    let first = place.ask(statement).await;
                    // Nobody tells API Maker : what is kept is what is answered.
                    place.run("DELETE FROM notes").await;
                    place.run("DELETE FROM orders").await;
                    if place.ask(statement).await != first {
                        wrong.push(format!("{} : {statement} : not kept", place.server.kind));
                    }
                    place.fill().await;
                    if by_api {
                        place.call(table, plain(K::DeleteById), Bson::Undefined).await;
                    } else {
                        place.ask(&format!("DELETE FROM {table} WHERE id = 1")).await;
                    }
                    let next = place.ask(statement).await;
                    place.shop.forget().await;
                    let truth = place.ask(statement).await;
                    if next != truth {
                        wrong.push(format!("{} : {statement} : {table} written, by an API {by_api}", place.server.kind));
                    }
                    let shows = tables.contains(&table);
                    if (first != truth) != shows {
                        wrong.push(format!("{} : {statement} : {table} shows {}", place.server.kind, !shows));
                    }
                    // What it does not read leaves it.
                    if !shows {
                        place.run("DELETE FROM notes").await;
                        place.run("DELETE FROM orders").await;
                        place.call(table, plain(K::DeleteById), Bson::Undefined).await;
                        if place.ask(statement).await != truth {
                            wrong.push(format!("{} : {statement} : dropped with {table}", place.server.kind));
                        }
                    }
                    place.fill().await;
                }
            }
        }
        place.close().await;
        wrong
    })
    .await;
}

/// A statement can read a view of another database of its server, of which nothing is kept by settings, and to which nothing
/// of its own database leads : its answer goes with the tables behind the view, whether an API writes them or a statement, and
/// whichever instance of the server was asked.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_is_read_of_another_database_goes_with_the_tables_behind_it() {
    on_every_server("there", async |place| {
        let database = place.server.database.clone();
        let other = format!("{database}_three");
        let (makes, reads, removes) = match place.server.kind {
            "MYSQL_DB" | "MARIA_DB" => (
                [
                    format!("CREATE DATABASE `{other}`"),
                    format!("CREATE VIEW `{other}`.orders_there AS SELECT id, name FROM `{database}`.orders"),
                ],
                format!("SELECT id, name FROM `{other}`.orders_there ORDER BY id"),
                format!("DROP DATABASE `{other}`"),
            ),
            // (A connection to these reaches no other database, or needs rights for it.)
            _ => {
                place.close().await;
                return Vec::new();
            }
        };
        for statement in &makes {
            place.run(statement).await;
        }
        place.keep_only_system().await;
        let app = &place.shop.app;
        let mut wrong = Vec::new();
        for asked in ["sql", "server"] {
            for by_api in [false, true] {
                let ask = async || {
                    let body = bson!({ "instance": asked, "database": &database, "query": &reads });
                    place.shop.system(SystemApi::ExecutePlainQuery, body).await
                };
                // (A server which just started. What it reads of the database is known before anybody asks.)
                app.links.start_anew();
                place.shop.forget().await;
                place.fill().await;
                ask().await;
                place.ask("UPDATE notes SET name = 'before'").await;
                place.shop.forget().await;
                let first = ask().await;
                place.run("UPDATE orders SET name = 'unseen'").await;
                if ask().await != first {
                    wrong.push(format!("{} : asked through {asked} : not kept", place.server.kind));
                }
                if by_api {
                    place.call("orders", plain(K::UpdateById), bson!({ "name": "new" })).await;
                } else {
                    place.ask("UPDATE orders SET name = 'new' WHERE id = 1").await;
                }
                let next = ask().await;
                place.shop.forget().await;
                if next != ask().await {
                    wrong.push(format!("{} : asked through {asked}, written by an API {by_api}", place.server.kind));
                }
            }
        }
        place.run(&removes).await;
        place.close().await;
        wrong
    })
    .await;
}

/// A statement which writes, or calls what writes, runs each time it is asked for, though the answers of the API are kept.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_statement_which_does_something_runs_each_time() {
    on_every_server("does", async |place| {
        place.keep_only_system().await;
        let mut statements = vec!["INSERT INTO changes (name) VALUES ('again')"];
        statements.extend(match place.server.kind {
            "MYSQL_DB" | "MARIA_DB" => vec!["CALL note_change('again')"],
            _ => vec![
                "SELECT note_change('again')",
                "WITH new AS (INSERT INTO changes (name) VALUES ('again') RETURNING name) SELECT * FROM new",
                "DO $$ BEGIN PERFORM note_change('again'); END $$",
            ],
        });
        let mut wrong = Vec::new();
        for statement in statements {
            place.fill().await;
            for times in 1..=3 {
                place.ask(statement).await;
                let there = place.rows("changes").await.matches("again").count();
                if there != times {
                    wrong.push(format!("{} : {statement} : {there} rows after {times}", place.server.kind));
                }
            }
        }
        place.close().await;
        wrong
    })
    .await;
}

/// A statement which does something without writing a row (`ANALYZE`) runs each time too : also as the first one a server is
/// asked which just started, when nobody knows yet how the tables of the database hang together.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_statement_which_only_acts_runs_each_time() {
    on_a_server_of("POSTGRE_SQL_DB", "acts", async |place| {
        place.keep_only_system().await;
        let mut wrong = Vec::new();
        let mut number = 0;
        for is_known in [false, true, false] {
            for times in 1..=3 {
                if !is_known {
                    place.shop.app.links.start_anew();
                }
                place.run("INSERT INTO changes (name) VALUES ('again')").await;
                place.ask("ANALYZE changes").await;
                // (How many rows the database takes the table to have says when it ran last. No question is asked twice.)
                number += 1;
                let behind = format!(
                    "SELECT (SELECT count(*)::int FROM changes) - reltuples::int AS behind FROM pg_class \
                     WHERE oid = 'changes'::regclass AND {number} > 0"
                );
                let said = place.ask(&behind).await;
                if !said.contains(r#""behind":0"#) {
                    wrong.push(format!("known before : {is_known}, {times} times : {said}"));
                }
            }
        }
        place.close().await;
        wrong
    })
    .await;
}

/// What a table is made of (`getTableMeta`, `getIndexes`, a statement which asks the catalog) is answered anew once somebody
/// changed it : with a statement, with an API of the indexes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_a_table_is_made_of_is_answered_anew_once_it_changed() {
    on_every_server("made", async |place| {
        place.keep_only_system().await;
        let database = place.server.database.clone();
        let is_mysql = matches!(place.server.kind, "MYSQL_DB" | "MARIA_DB");
        let notes = if is_mysql { "notes" } else { "public.notes" };
        let table = || bson!({ "instance": "sql", "database": &database, "collection": notes });
        let catalog = if is_mysql {
            "SHOW COLUMNS FROM notes"
        } else {
            "SELECT column_name FROM information_schema.columns WHERE table_name = 'notes' ORDER BY column_name"
        };
        let meta = async || place.shop.system(SystemApi::GetTableMeta, table()).await;
        let indexes = async || place.shop.system(SystemApi::GetIndexes, table()).await;
        let columns = async || place.ask(catalog).await;
        let mut wrong = Vec::new();
        let mut check = |what: &str, is_right: bool| {
            if !is_right {
                wrong.push(format!("{} : {what}", place.server.kind));
            }
        };
        // (Until it is known how the tables hang together nothing is kept : right after one of them changed.)
        let mut is_kept = false;
        for more in ["", "_2", "_3", "_4", "_5", "_6", "_7", "_8"] {
            let first = (meta().await, columns().await);
            place.run(&format!("ALTER TABLE notes ADD unseen{more} INT")).await;
            is_kept = (meta().await, columns().await) == first;
            if is_kept {
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        check("the columns are kept", is_kept);
        place.ask("ALTER TABLE notes ADD more INT").await;
        let there = |text: &str| text.to_lowercase().contains("unseen") && text.to_lowercase().contains("more");
        check("the columns after a statement", there(&meta().await));
        check("the catalog after a statement", there(&columns().await));

        let of_catalog = match place.server.kind {
            "MYSQL_DB" | "MARIA_DB" => "SHOW INDEX FROM notes",
            _ => "SELECT indexname FROM pg_indexes WHERE tablename = 'notes' ORDER BY indexname",
        };
        let listed = async || place.ask(of_catalog).await;
        is_kept = false;
        for (at, of) in ["name", "name, unseen", "name, more", "unseen", "more", "unseen, name"].into_iter().enumerate()
        {
            let first = (indexes().await, listed().await);
            place.run(&format!("CREATE INDEX by_name_{at} ON notes ({of})")).await;
            is_kept = (indexes().await, listed().await) == first;
            if is_kept {
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        check("the indexes are kept", is_kept);
        place.ask("CREATE INDEX by_both ON notes (name, id)").await;
        let named = |text: &str, name: &str| text.to_lowercase().contains(name);
        let there = |text: &str| named(text, "by_name") && named(text, "by_both");
        check("the indexes after a statement", there(&indexes().await));
        check("the catalog of the indexes after a statement", there(&listed().await));
        // By the APIs of the indexes. (Everybody may call them.)
        place.shop.keep_system(&[KEPT.as_slice(), &[SystemApi::CreateIndexes, SystemApi::DropIndexes]].concat()).await;
        let mut of_made = table();
        let by_code = bson!([{ "name": "name", "order": "DESC" }, { "name": "unseen" }]);
        if let Bson::Document(of_made) = &mut of_made {
            of_made.extend(doc! { "name": "by_code", "fields": by_code });
        }
        let make = || bson!({ "indexes": [of_made.clone()] });
        let made = place.shop.system(SystemApi::CreateIndexes, make()).await;
        check(&format!("the indexes after `createIndexes` : {made}"), named(&indexes().await, "by_code"));
        let mut gone = table();
        if let Bson::Document(gone) = &mut gone {
            gone.insert("indexes", vec!["by_code"]);
        }
        let dropped = place.shop.system(SystemApi::DropIndexes, gone.clone()).await;
        check(&format!("the indexes after `dropIndexes` : {dropped}"), !named(&indexes().await, "by_code"));
        // The same once more : it is done once more.
        place.shop.system(SystemApi::CreateIndexes, make()).await;
        check("the second `createIndexes`", named(&indexes().await, "by_code"));
        place.shop.system(SystemApi::DropIndexes, gone).await;
        check("the second `dropIndexes`", !named(&indexes().await, "by_code"));
        place.close().await;
        wrong
    })
    .await;
}

/// A statement its server refused wrote nothing : what is kept stays. (A table of MySQL can keep the rows before the one which
/// is refused : there only what is refused before it runs is known to have written nothing.)
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_statement_which_is_refused_leaves_what_is_kept() {
    on_every_server("refused", async |place| {
        let is_mysql = matches!(place.server.kind, "MYSQL_DB" | "MARIA_DB");
        let refused = [
            ("UPDATE notes SET nothing = 1", true),
            ("UPDATE nowhere SET name = 'new'", true),
            ("UPDATE notes SET WHERE", true),
            ("INSERT INTO notes (id, name) VALUES (1, 'there already')", !is_mysql),
        ];
        let mut wrong = Vec::new();
        for (statement, stays) in refused {
            let mut is_kept = false;
            // (Until it is known how the tables hang together everything goes with each statement.)
            for _ in 0..100 {
                let first = place.rows("notes").await;
                place.run("UPDATE notes SET name = 'unseen'").await;
                let body = bson!({ "instance": "sql", "database": &place.server.database, "query": &statement });
                place.shop.ask_system_in_vain(SystemApi::ExecutePlainQuery, body).await;
                is_kept = place.rows("notes").await == first;
                place.fill().await;
                place.shop.forget().await;
                if is_kept || !stays {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            if is_kept != stays {
                wrong.push(format!("{} : {statement} : kept {is_kept}", place.server.kind));
            }
        }
        place.close().await;
        wrong
    })
    .await;
}

/// A connection stays in the database a statement went to (`USE two`) : what is written there next is a table of that one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_statement_is_followed_to_the_database_it_goes_to() {
    on_every_server("goes", async |place| {
        let mut wrong = Vec::new();
        if !matches!(place.server.kind, "MYSQL_DB" | "MARIA_DB") {
            place.close().await;
            return wrong;
        }
        let two = format!("{}_two", place.server.database);
        // An instance with one connection, which its requests have one after the other ; and the answers of the other database
        // are kept. (A pool is for one text of a connection.)
        let stored = place.shop.app.meta.database().collection::<Document>(collection::INSTANCES);
        let sql = stored.find_one(doc! { "user": place.shop.account, "name": "sql" }).await.expect("read");
        let mut one = sql.expect("the instance");
        let text = one.get_str("connectionStringForTesting").expect("a text").replacen("127.0.0.1", "localhost", 1);
        one.extend(doc! {
            "_id": bson::oid::ObjectId::new(), "name": "one", "maxPoolConnections": 1, "connectionStringForTesting": text,
        });
        place.shop.store(collection::INSTANCES, vec![one]).await;
        let settings = doc! {
            "user": place.shop.account, "instanceName": "one", "databaseName": &two,
            "collectionName": crate::consts::text::DATABASE_SETTINGS, "apiId": crate::consts::text::DATABASE_SETTINGS,
            "apiAccessType": "IS_PUBLIC", "enableCaching": true,
        };
        place.shop.store(collection::INSTANCE_API_SETTINGS, vec![settings]).await;
        let archive = format!("`{two}`.archive");
        let there = async || {
            let body = bson!({ "sort": { "id": 1 } });
            place.shop.call_of(("one", &two, "archive"), plain(K::Query), Document::new(), body, Document::new()).await
        };
        let done = async |statement: &str| {
            let body = bson!({ "instance": "one", "database": &place.server.database, "query": statement });
            place.shop.system(SystemApi::ExecutePlainQuery, body).await;
        };
        place.run(&format!("DELETE FROM {archive}")).await;
        place.shop.forget().await;
        let first = there().await;
        done(&format!("USE {two}")).await;
        done("INSERT INTO archive (name) VALUES ('apart')").await;
        if there().await == first {
            wrong.push(format!("{} : one after the other", place.server.kind));
        }
        done(&format!("USE {}", place.server.database)).await;
        // The statements of a script (the SQL page of the panel) run on one connection, one after the other.
        let am = place.reach().await;
        for (goes, back) in [(format!("USE {two}"), false), (format!("USE {two}"), true)] {
            let back_again = format!("USE {}", place.server.database);
            let texts = if back {
                vec![goes.as_str(), back_again.as_str(), "INSERT INTO notes (id, name) VALUES (7, 'by a script')"]
            } else {
                vec![goes.as_str(), "SELECT 1", "INSERT INTO archive (name) VALUES ('by a script')"]
            };
            place.run(&format!("DELETE FROM {archive}")).await;
            place.shop.forget().await;
            let first = (there().await, place.rows("notes").await);
            let statements: Vec<Statement> = texts.iter().map(|text| Statement::Sql((*text).to_owned())).collect();
            let options = RunOptions { stop_on_error: true, atomic: false };
            let database = &place.server.database;
            let ran = am.engine.catalog().run_script(&place.shop.app, &am, database, &statements, options).await;
            let report = ran.expect("a report");
            assert!(report.ran.iter().all(|ran| matches!(ran, Ran::Done { .. })), "{:?}", report.first_error());
            let next = (there().await, place.rows("notes").await);
            let is_new = if back { next.1 != first.1 } else { next.0 != first.0 };
            if !is_new {
                wrong.push(format!("{} : a script, {texts:?}", place.server.kind));
            }
        }
        place.close().await;
        wrong
    })
    .await;
}

/// A connection can be in another database since a time nobody had to know that : a statement went there while nothing was kept,
/// or a script of the SQL page worked there. What is written on it next is a table of that database.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_statement_is_followed_to_where_its_connection_was_left() {
    on_every_server("left", async |place| {
        let mut wrong = Vec::new();
        if !matches!(place.server.kind, "MYSQL_DB" | "MARIA_DB") {
            place.close().await;
            return wrong;
        }
        let (own, app) = (place.server.database.as_str(), &place.shop.app);
        let two = format!("{own}_two");
        let archive = format!("`{two}`.archive");
        let notes = format!("`{own}`.notes");
        // (Each of the two has one connection, and a pool of its own : that is for one text of a connection.)
        let stored = app.meta.database().collection::<Document>(collection::INSTANCES);
        let sql = stored.find_one(doc! { "user": place.shop.account, "name": "sql" }).await.expect("read");
        let sql = sql.expect("the instance");
        let text = sql.get_str("connectionStringForTesting").expect("a text");
        for (name, host) in [("late", "localhost"), ("left", "LOCALHOST")] {
            let mut one = sql.clone();
            one.extend(doc! {
                "_id": bson::oid::ObjectId::new(), "name": name, "maxPoolConnections": 1,
                "connectionStringForTesting": text.replacen("127.0.0.1", host, 1),
            });
            place.shop.store(collection::INSTANCES, vec![one]).await;
            let settings = doc! {
                "user": place.shop.account, "instanceName": name, "databaseName": &two,
                "collectionName": crate::consts::text::DATABASE_SETTINGS,
                "apiId": crate::consts::text::DATABASE_SETTINGS, "apiAccessType": "IS_PUBLIC", "enableCaching": true,
            };
            place.shop.store(collection::INSTANCE_API_SETTINGS, vec![settings]).await;
        }
        let keep = async |on: bool| {
            let settings = app.meta.database().collection::<Document>(collection::INSTANCE_API_SETTINGS);
            let change = doc! { "$set": { "enableCaching": on } };
            settings.update_many(doc! { "user": place.shop.account }, change).await.expect("the settings");
            app.meta.cache().invalidate(collection::INSTANCE_API_SETTINGS);
        };
        let done = async |name: &str, statement: &str| {
            let body = bson!({ "instance": name, "database": own, "query": statement });
            place.shop.ask_system(SystemApi::ExecutePlainQuery, body).await
        };
        let there = async |name: &str| {
            let body = bson!({ "sort": { "id": 1 } });
            place.shop.call_of((name, &two, "archive"), plain(K::Query), Document::new(), body, Document::new()).await
        };
        for name in ["late", "left"] {
            if name == "late" {
                keep(false).await;
                done(name, &format!("USE {two}")).await;
                keep(true).await;
            } else {
                let left = app.find_one(collection::INSTANCES, doc! { "user": place.shop.account, "name": name }).await;
                let (am, engine) = place.reach_by(&left.expect("read").expect("the instance")).await;
                let options = RunOptions { stop_on_error: true, atomic: false };
                let only_reads = [Statement::Sql("SELECT 1".to_owned())];
                let ran = engine.catalog().run_script(app, &am, &two, &only_reads, options).await.expect("a report");
                assert!(ran.ran.iter().all(|ran| matches!(ran, Ran::Done { .. })), "{:?}", ran.first_error());
            }
            // (Whoever writes first waits until it is known how the tables hang together.)
            let elsewhere = format!("UPDATE {notes} SET name = 'known'");
            done(name, &elsewhere).await;
            place.shop.forget().await;
            let first = there(name).await;
            place.run(&format!("INSERT INTO {archive} (name) VALUES ('unseen')")).await;
            done(name, &elsewhere).await;
            if there(name).await != first {
                wrong.push(format!("{} : {name} : not kept", place.server.kind));
            }
            done(name, &format!("INSERT INTO archive (name) VALUES ('{name}')")).await;
            // (A server can take a connection back to its own database between two requests.)
            let counts = place.says(&format!("SELECT count(*) AS n FROM {archive} WHERE name = '{name}'")).await;
            let is_written = counts.contains(r#""n":1"#);
            assert!(is_written || name == "left", "{} : {name} : {counts}", place.server.kind);
            if is_written && there(name).await == first {
                wrong.push(format!("{} : {name} : old", place.server.kind));
            }
        }
        place.close().await;
        wrong
    })
    .await;
}

/// Somebody's function can have the name of one every database has (`log(text)`). A server which just started does not know that
/// yet, and keeps what a statement answers which calls it : not for longer than that, also when it is known before the statement
/// is done. From then on it runs each time.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_function_with_the_name_of_one_of_the_database_runs_each_time() {
    on_a_server_of("POSTGRE_SQL_DB", "named_so", async |place| {
        place.keep_only_system().await;
        let app = &place.shop.app;
        let mut wrong = Vec::new();
        for (name, takes) in [("log", 0), ("ln", 1)] {
            let makes = format!(
                "CREATE FUNCTION {name}(text) RETURNS text LANGUAGE plpgsql AS
                $$ BEGIN PERFORM pg_sleep({takes}); INSERT INTO changes (name) VALUES ('{name}'); RETURN $1; END $$"
            );
            place.run(&makes).await;
            let calls = format!("SELECT {name}('again')");
            let counts = format!("SELECT count(*)::int AS n FROM changes WHERE name = '{name}'");
            let ran = async || place.says(&counts).await;
            // Whether it runs once more when it is asked for, soon.
            let runs_again = async || {
                let until = Instant::now() + Duration::from_secs(10);
                loop {
                    let before = ran().await;
                    place.ask(&calls).await;
                    if ran().await != before {
                        break true;
                    }
                    if Instant::now() > until {
                        break false;
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            };
            for round in 0..3 {
                app.links.start_anew();
                app.written.forget();
                place.ask(&calls).await;
                if !runs_again().await {
                    wrong.push(format!("{name}, round {round} : it does not run any more"));
                }
            }
            for times in 0..3 {
                let before = ran().await;
                place.ask(&calls).await;
                if ran().await == before {
                    wrong.push(format!("{name}, once it is known, {times}"));
                }
            }
        }
        place.close().await;
        wrong
    })
    .await;
}

/// The commands of MongoDB : what reads is kept until a collection it reads is written, what writes runs each time.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_a_command_of_mongodb_answered_goes_with_what_it_reads() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open_with("asked_commands", Keeping::OnlyThe("none"), &[]).await else { return };
    shop.keep_system(&KEPT).await;
    shop.rows.run_command(doc! { "create": "all_notes", "viewOn": "notes", "pipeline": [] }).await.expect("a view");
    let database = shop.rows.name().to_owned();
    let run = async |command: Document| {
        let body = bson!({ "instance": "mongo", "database": &database, "query": command });
        shop.system(SystemApi::ExecutePlainQuery, body).await
    };
    let lookup =
        doc! { "$lookup": { "from": "customers", "localField": "customer_id", "foreignField": "_id", "as": "of" } };
    let questions = [
        (doc! { "find": "notes" }, vec!["notes"]),
        (doc! { "count": "all_notes", "query": { "name": "first" } }, vec!["notes"]),
        (doc! { "distinct": "notes", "key": "name" }, vec!["notes"]),
        (doc! { "aggregate": "orders", "pipeline": [lookup], "cursor": {} }, vec!["orders", "customers"]),
    ];
    // (The answer of a command says when it was made.)
    let of = |answer: String| answer.split("\"$clusterTime\"").next().unwrap_or_default().to_owned();
    let mut wrong = Vec::new();
    for (question, tables) in &questions {
        for table in ["notes", "orders", "customers"] {
            for by_api in [true, false] {
                shop.forget().await;
                let first = of(run(question.clone()).await);
                shop.rename_unseen(tables[0], 1, "unseen").await;
                if of(run(question.clone()).await) != first {
                    wrong.push(format!("{question} : not kept"));
                }
                if by_api {
                    shop.call(
                        table,
                        plain(K::UpdateMany),
                        Document::new(),
                        bson!({ "find": {}, "updateData": { "name": "new" } }),
                    )
                    .await;
                } else {
                    run(doc! { "update": table, "updates": [{ "q": {}, "u": { "$set": { "name": "new" } }, "multi": true }] }).await;
                }
                if (of(run(question.clone()).await) != first) != tables.contains(&table) {
                    wrong.push(format!("{question} : {table} written, by an API {by_api}"));
                }
                for table in ["notes", "orders", "customers"] {
                    shop.fill(table).await;
                }
            }
        }
    }
    // What writes is done each time.
    let push = doc! { "update": "notes", "updates": [{ "q": { "_id": 1 }, "u": { "$push": { "tags": "again" } } }] };
    let out = doc! { "aggregate": "notes", "pipeline": [{ "$limit": 1 }, { "$out": "copied" }], "cursor": {} };
    for times in 1..=3 {
        run(push.clone()).await;
        let tags = shop.call("notes", plain(K::Query), Document::new(), bson!({ "find": { "_id": 1 } })).await;
        if tags.matches("again").count() != times {
            wrong.push(format!("{times} times : {tags}"));
        }
        run(out.clone()).await;
        let copied = shop.rows.collection::<Document>("copied");
        if copied.delete_many(doc! {}).await.expect("emptied").deleted_count != 1 {
            wrong.push(format!("`$out` was not run the {times}. time"));
        }
    }
    // What a collection holds, and its indexes.
    let table = || bson!({ "instance": "mongo", "database": &database, "collection": "notes" });
    let first = shop.system(SystemApi::GetTableMeta, table()).await;
    assert_eq!(shop.system(SystemApi::GetTableMeta, table()).await, first);
    shop.call("notes", plain(K::UpdateById), Document::new(), bson!({ "one_more": 1 })).await;
    if !shop.system(SystemApi::GetTableMeta, table()).await.contains("one_more") {
        wrong.push("the fields of a collection".to_owned());
    }
    let first = shop.system(SystemApi::GetIndexes, table()).await;
    assert_eq!(shop.system(SystemApi::GetIndexes, table()).await, first);
    run(doc! { "createIndexes": "notes", "indexes": [{ "key": { "name": 1 }, "name": "by_name" }] }).await;
    if !shop.system(SystemApi::GetIndexes, table()).await.contains("by_name") {
        wrong.push("the indexes of a collection".to_owned());
    }
    shop.close().await;
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The answers of the other system APIs : what one does is done each time, and a check of data goes with the rows it looks at.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_a_system_api_does_is_done_each_time() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open_with("asked_system", Keeping::OnlyThe("none"), &[]).await else { return };
    let all = crate::system::SystemApi::all();
    shop.keep_system(&all).await;
    // A key of the cache of the code : it is set again though the same was asked before, and read as it is now.
    let set = |value: &str| bson!([{ "key": "a", "value": value }]);
    let get = || bson!({ "keys": ["a"] });
    shop.system(SystemApi::SetRedisKey, set("one")).await;
    let one = shop.system(SystemApi::GetRedisKey, get()).await;
    assert!(one.contains("one"), "{one}");
    shop.system(SystemApi::SetRedisKey, set("two")).await;
    let two = shop.system(SystemApi::GetRedisKey, get()).await;
    assert!(two.contains("two"), "{two}");
    shop.system(SystemApi::SetRedisKey, set("one")).await;
    assert_eq!(shop.system(SystemApi::GetRedisKey, get()).await, one);
    for _ in 0..2 {
        shop.system(SystemApi::SetRedisKey, set("one")).await;
        shop.system(SystemApi::RemoveRedisKey, get()).await;
        let none = shop.system(SystemApi::GetRedisKey, get()).await;
        assert!(!none.contains("one"), "{none}");
    }
    // A token : who was switched off gets none, though the same words gave one a moment ago.
    let key = &shop.app.settings.am.pass_db_encrypt_decrypt;
    let password = am_crypto::fixed_iv::encrypt("of the test", key).expect("encrypted");
    let user = doc! {
        "user": shop.account, "guid": "of-the-test", "username": "asha", "password": password, "active": true,
        "apiUserPasswordChangedAt": bson::DateTime::now(),
    };
    shop.store(collection::API_USERS, vec![user]).await;
    let users = shop.app.meta.database().collection::<Document>(collection::API_USERS);
    for is_active in [true, false, true] {
        let switched = doc! { "$set": { "active": is_active } };
        users.update_one(doc! { "user": shop.account }, switched).await.expect("switched");
        shop.app.meta.cache().invalidate(collection::API_USERS);
        let given = shop.system(SystemApi::GetToken, bson!({ "u": "asha", "p": "of the test" })).await;
        assert_eq!(given != "null", is_active, "{given}");
    }
    // A value which has to be unique.
    let stored = shop.app.meta.database().collection::<Document>(collection::SCHEMAS);
    let unique = doc! { "$set": { "properties.name.validations": { "unique": true } } };
    stored.update_one(doc! { "user": shop.account, "collectionName": "notes" }, unique).await.expect("the schema");
    shop.app.meta.cache().invalidate(collection::SCHEMAS);
    let named = |name: &str| bson!({ "instance": "mongo", "database": shop.rows.name(), "collection": "notes", "data": { "name": name } });
    let check = async |name: &str| shop.system(SystemApi::IsValidDataForTable, named(name)).await;
    assert_eq!(check("fresh").await, "[]");
    shop.call("notes", schema(K::UpdateById), Document::new(), bson!({ "name": "fresh" })).await;
    assert!(check("fresh").await.contains("unique"), "it is there now");
    shop.call("notes", schema(K::UpdateById), Document::new(), bson!({ "name": "other" })).await;
    assert_eq!(check("fresh").await, "[]");
    shop.close().await;
}

/// Answers are kept from the moment on somebody switches that on, also while a statement runs which was sent before : what it
/// wrote is told all the same.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_kept_since_a_statement_was_sent_goes_with_it() {
    on_a_server_of("POSTGRE_SQL_DB", "switched_on", async |place| {
        let app = &place.shop.app;
        let stored = app.meta.database().collection::<Document>(collection::INSTANCE_API_SETTINGS);
        let of_database = doc! { "user": place.shop.account, "instanceName": "sql" };
        let switch = async |is_on: bool| {
            let switched = doc! { "$set": { "enableCaching": is_on } };
            stored.update_many(of_database.clone(), switched).await.expect("switched");
            app.meta.cache().invalidate(collection::INSTANCE_API_SETTINGS);
        };
        switch(false).await;
        place.rows("notes").await;
        place.run("UPDATE notes SET name = 'unseen' WHERE id = 1").await;
        assert!(place.rows("notes").await.contains("unseen"), "nothing is kept");

        let slow = "UPDATE notes SET name = 'late' FROM (SELECT pg_sleep(2)) AS slow WHERE id = 1";
        let writes = place.execute(slow);
        let reads = async {
            place.sees_waiting(slow).await;
            switch(true).await;
            let before = place.rows("notes").await;
            place.run("UPDATE notes SET name = 'nobody was told' WHERE id = 2").await;
            assert_eq!(place.rows("notes").await, before, "it is kept from now on");
            before
        };
        let (_, before) = tokio::join!(writes, reads);
        assert!(before.contains("unseen"), "{before}");
        let after = place.rows("notes").await;
        let wrong = if after.contains("late") { Vec::new() } else { vec![after] };
        place.close().await;
        wrong
    })
    .await;
}

/// Nobody can tell what a statement does which API Maker does not know (databases get new ones, extensions bring some), nor
/// one which puts its text together while it runs : nothing is kept of the database after it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_is_kept_after_a_statement_which_can_not_be_read() {
    on_a_server_of("POSTGRE_SQL_DB", "unreadable", async |place| {
        let mut wrong = Vec::new();
        let (app, database) = (&place.shop.app, place.server.database.as_str());
        // (A first write waits until it is known how the tables hang together.)
        place.rows("notes").await;
        place.execute("UPDATE notes SET name = 'known' WHERE id = 1").await;
        let told = async |statement: &str| {
            let am = place.reach().await;
            crate::instance::statements::ran(app, &am, database, &statement.into(), None, None).await;
        };
        for (statement, goes) in [
            ("SELECT 1", false),
            ("DO $$ BEGIN EXECUTE 'UPDATE no' || 'tes SET name = 1'; END $$", true),
            ("FROBNICATE notes", true),
        ] {
            let before = place.rows("notes").await;
            place.run(&format!("UPDATE notes SET name = '{}' WHERE id = 1", statement.len())).await;
            // The statement ran : here nobody is told but by its text.
            told(statement).await;
            if (place.rows("notes").await != before) != goes {
                wrong.push(statement.to_owned());
            }
        }
        place.close().await;
        wrong
    })
    .await;
}

/// A script (the SQL page of the panel, a dump) can begin a transaction of its own : nobody sees what it writes until it ends
/// it, and what is kept until then is what was there before.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_a_script_writes_in_a_transaction_of_its_own_is_told_once_it_ended() {
    on_every_server("own_transaction", async |place| {
        let mut wrong = Vec::new();
        let (begin, waits, ends): (&str, [&str; 2], &[&str]) = match place.server.kind {
            "POSTGRE_SQL_DB" => ("BEGIN", ["SELECT pg_sleep(2.5)", "SELECT pg_sleep(1.5)"], &["COMMIT", "END"]),
            _ => (
                "SET autocommit = 0",
                ["SELECT SLEEP(2.5)", "SELECT SLEEP(1.5)"],
                &["COMMIT", "CREATE TABLE IF NOT EXISTS ended (id INT)", "SET autocommit = 1", "START TRANSACTION"],
            ),
        };
        let am = place.reach().await;
        // (A write waits until it is known how the tables hang together : from then on each is told at once.)
        place.call("notes", plain(K::Query), bson!({})).await;
        place.execute("UPDATE notes SET name = 'known' WHERE id = 1").await;
        for end in ends {
            place.fill().await;
            place.rows("orders").await;
            let texts = [begin, "UPDATE orders SET name = 'by the script'", waits[0], end, waits[1]];
            let statements: Vec<Statement> = texts.iter().map(|text| Statement::Sql((*text).to_owned())).collect();
            let options = RunOptions { stop_on_error: true, atomic: false };
            let script =
                am.engine.catalog().run_script(&place.shop.app, &am, &place.server.database, &statements, options);
            let reader = async {
                place.sees_waiting(waits[0]).await;
                let before = place.rows("orders").await;
                // (The script waits once more. Its end is told already.)
                place.sees_waiting(waits[1]).await;
                (before, place.rows("orders").await)
            };
            let (report, (before, after)) = tokio::join!(script, reader);
            let report = report.expect("a report");
            assert!(report.ran.iter().all(|ran| matches!(ran, Ran::Done { .. })), "{end} : {:?}", report.first_error());
            if before.contains("by the script") {
                wrong.push(format!("{} : {end} : read before its end : {before}", place.server.kind));
            }
            if !after.contains("by the script") {
                wrong.push(format!("{} : {end} : what was there before is given : {after}", place.server.kind));
            }
        }
        place.close().await;
        wrong
    })
    .await;
}
