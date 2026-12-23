//! What each kind of database says of its tables ([`super::catalog`]), asked of real servers, and what follows from it.
//!
//! The tests need what the ones of [`crate::instance::kept_follow_tests`] need, the one of a server which leaves out part of
//! its catalog a superuser of PostgreSQL, and the one of a user of MongoDB with few rights a server which looks at rights
//! (`AM_TEST_MONGODB_WITH_RIGHTS`, with the name and the password of an administrator) : else they do nothing.

use std::collections::BTreeSet;
use std::sync::Arc;

use am_ddl::Kind;
use bson::oid::ObjectId;
use bson::{Document, doc};

use super::catalog::{Asked, MOST_DATABASES, read};
use super::graph::{Facts, Graph, Reached, table};
use super::sql::{Columns, Event};
use crate::app::collection;
use crate::instance::kept_deep_tests::{Keeping, Shop};
use crate::instance::kept_follow_tests::{Place, on_every_server};
use crate::request::AmData;

/// How the tables of a database hang together, read now.
async fn read_now(place: &Place, am: &AmData) -> (Graph, Facts) {
    let kind = Kind::of(am.engine.name()).expect("a kind");
    let databases = BTreeSet::from([place.server.database.to_lowercase()]);
    let asked = Asked { app: &place.shop.app, am };
    read(&asked, kind, &databases, Facts::default()).await.unwrap_or_else(|thrown| panic!("{kind:?} : {thrown:?}"))
}

fn update(columns: &[&str]) -> Event {
    Event::Update(Columns::Some(columns.iter().map(|column| (*column).to_owned()).collect()))
}

/// What a write of a table of the test reaches, as one text : the names of the tables in their order, the ones of another
/// database with `there.`, and `anything` when nobody can tell which ones of a database.
fn said(place: &Place, graph: &Graph, name: &str, event: &Event) -> String {
    let own = place.server.database.to_lowercase();
    let of = table(&own, "", name);
    assert!(graph.has(&of), "{} : {name}", place.server.kind);
    let reached = graph.follow(&of, std::slice::from_ref(event));
    let Reached { tables, starting, databases, .. } = reached.as_ref();
    let shown = |database: &str, name: &str| if database == own { name.to_owned() } else { format!("there.{name}") };
    let mut names: Vec<String> = tables.iter().map(|(database, name)| shown(database, name)).collect();
    names.extend(starting.iter().map(|(database, start)| format!("{}*", shown(database, start))));
    names.extend(databases.iter().map(|database| shown(database, "anything")));
    names.sort();
    names.join(" ")
}

/// Every kind of database says which views show a table, which tables its triggers write, and what goes with a row.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_the_catalog_says_what_a_write_reaches() {
    on_every_server("catalog", async |place| {
        let am = place.reach().await;
        let (graph, facts) = read_now(&place, &am).await;
        let mut wrong = Vec::new();
        let mut check = |name: &str, event: Event, expected: &str| {
            let found = said(&place, &graph, name, &event);
            if found != expected {
                wrong.push(format!("{} : {event:?} of {name} : {found}", place.server.kind));
            }
        };
        let (name, id) = (update(&["name"]), update(&["id"]));
        // Nothing hangs together with a note but the view of all of them (and a rule of PostgreSQL).
        let notes = if place.server.kind == "POSTGRE_SQL_DB" { "all_notes notes ruled" } else { "all_notes notes" };
        check("notes", Event::Insert, notes);
        check("notes", name.clone(), "all_notes notes");
        match place.server.kind {
            "MYSQL_DB" | "MARIA_DB" => {
                check("customers", name.clone(), "customers named_orders short_orders");
                // (They run no trigger for the rows which go with the one they refer to. A later version can : the tables its
                // triggers write are taken for written.)
                let changed = "changes customers named_orders orders short_orders there.orders_there totals visits";
                check("customers", id, changed);
                check("customers", Event::Delete, &changed.replace("there.orders", "there.archive there.orders"));
                let orders = "changes named_orders orders short_orders there.orders_there totals";
                check("orders", Event::Insert, orders);
                check("orders", name.clone(), orders);
                check("orders", Event::Delete, &orders.replace("there.orders", "there.archive there.orders"));
                check("changes", Event::Insert, "changes totals");
                check("changes", name, "changes");
                check("all_notes", update(&["name"]), "all_notes notes");
                assert_eq!(facts.databases.len(), 2, "{} : the other database is read too", place.server.kind);
            }
            "POSTGRE_SQL_DB" => {
                let of_orders = "named_orders of_a_function orders short_orders";
                check("customers", name.clone(), "customers named_orders short_orders");
                let changed = format!("changes customers {of_orders} totals visits");
                check("customers", id, &changed);
                check("customers", Event::Delete, &changed);
                check("orders", name.clone(), &format!("changes {of_orders} totals"));
                check("changes", Event::Insert, "changes totals");
                check("changes", name, "changes");
                check("events", Event::Insert, "events events_high events_low");
                check("events_low", Event::Delete, "events events_low");
                check("kept_orders", Event::Refresh, "kept_orders");
            }
            other => panic!("{other}"),
        }
        place.close().await;
        wrong
    })
    .await;
}

/// The key of a row can be worked out of its other columns : an update which names none of its columns changes the rows which
/// refer to it all the same, and runs the triggers of that column.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_key_which_is_worked_out_of_other_columns_changes_with_these() {
    on_every_server("worked_out", async |place| {
        let made: &[&str] = match place.server.kind {
            "MYSQL_DB" | "MARIA_DB" => &[
                "CREATE TABLE codes (id INT PRIMARY KEY, name VARCHAR(20), code VARCHAR(30) GENERATED ALWAYS AS (CONCAT(name, '!')) STORED, other VARCHAR(20), UNIQUE (code))",
                "CREATE TABLE coded (id INT PRIMARY KEY, name VARCHAR(30), FOREIGN KEY (name) REFERENCES codes (code) ON UPDATE CASCADE)",
            ],
            "POSTGRE_SQL_DB" => &[
                "CREATE TABLE codes (id INT PRIMARY KEY, name TEXT, code TEXT GENERATED ALWAYS AS (name || '!') STORED UNIQUE, other TEXT)",
                "CREATE TABLE coded (id INT PRIMARY KEY, name TEXT REFERENCES codes (code) ON UPDATE CASCADE)",
                "CREATE TRIGGER codes_changed AFTER UPDATE OF code ON codes FOR EACH ROW EXECUTE FUNCTION count_change()",
            ],
            other => panic!("{other}"),
        };
        for statement in made {
            place.run(statement).await;
        }
        let (graph, _) = read_now(&place, &place.reach().await).await;
        let mut wrong = Vec::new();
        let mut check = |what: &str, is_right: bool| {
            if !is_right {
                wrong.push(format!("{} : {what}", place.server.kind));
            }
        };
        let reaches = |event: &Event| said(&place, &graph, "codes", event);
        let with_the_trigger = if place.server.kind == "POSTGRE_SQL_DB" { "coded codes totals" } else { "coded codes" };
        check(&reaches(&update(&["name"])), reaches(&update(&["name"])) == with_the_trigger);

        // And so it is with what is kept.
        place.shop.app.links.start_anew();
        place.run("INSERT INTO codes (id, name) VALUES (1, 'one')").await;
        place.run("INSERT INTO coded (id, name) VALUES (1, 'one!')").await;
        let first = place.rows("coded").await;
        check(&format!("the row refers to it : {first}"), first.contains("one!"));
        let name = crate::instance::kept_deep_tests::plain(crate::consts::InstanceApiKind::UpdateById);
        place.call("codes", name, bson::bson!({ "name": "two" })).await;
        let next = place.rows("coded").await;
        check(&format!("the row after the change : {next}"), next.contains("two!"));
        place.close().await;
        wrong
    })
    .await;
}

/// What a server does not know it says so of, and is asked the rest. Any other refusal is one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_it_does_not_know_is_told_from_what_it_refuses() {
    on_every_server("unknown", async |place| {
        let am = place.reach().await;
        let asked = Asked { app: &place.shop.app, am: &am };
        let is_postgresql = place.server.kind == "POSTGRE_SQL_DB";
        let (catalog, unknown_table) = if is_postgresql {
            ("pg_catalog.pg_class", "pg_catalog.pg_not_a_table")
        } else {
            ("information_schema.TABLES", "information_schema.NOT_A_TABLE")
        };
        let broken = "SELECT FROM WHERE";
        let mut wrong = Vec::new();
        let mut unknown =
            vec![format!("SELECT not_a_column AS id FROM {catalog}"), format!("SELECT id FROM {unknown_table}")];
        if is_postgresql {
            unknown.push("SELECT pg_catalog.pg_not_a_function(1) AS id".to_owned());
            unknown.push("SELECT 'pg_catalog.pg_not_a_table'::pg_catalog.regclass AS id".to_owned());
        }
        for statement in unknown {
            match asked.rows_if_known(statement.as_str(), &[]).await {
                Ok(None) => {}
                Ok(Some(_)) => wrong.push(format!("{} : {statement} : rows", place.server.kind)),
                Err(thrown) => wrong.push(format!("{} : {statement} : {thrown:?}", place.server.kind)),
            }
        }
        let known = format!("SELECT COUNT(*) AS id FROM {catalog}");
        if !matches!(asked.rows_if_known(known, &[]).await, Ok(Some(rows)) if rows.len() == 1) {
            wrong.push(format!("{} : what it knows", place.server.kind));
        }
        if asked.rows_if_known(broken, &[]).await.is_ok() {
            wrong.push(format!("{} : {broken}", place.server.kind));
        }
        place.close().await;
        wrong
    })
    .await;
}

/// A server which speaks as PostgreSQL and leaves out part of its catalog : what it says is followed, and a view of which it does
/// not say what it shows can show anything.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_postgresql_a_catalog_without_some_of_its_tables_is_read_all_the_same() {
    on_every_server("left_out", async |place| {
        if place.server.kind != "POSTGRE_SQL_DB" {
            place.close().await;
            return Vec::new();
        }
        let am = place.reach().await;
        // (Only an administrator of the server changes its own tables, and before PostgreSQL 13 only a server started for it.)
        let superuser = "SELECT 1 AS id FROM pg_catalog.pg_roles WHERE rolname = current_user AND rolsuper
             AND current_setting('server_version_num')::int >= 130000";
        let asked = Asked { app: &place.shop.app, am: &am };
        if asked.rows(superuser, &[]).await.expect("asked").is_empty() {
            place.close().await;
            return Vec::new();
        }
        // (The server knows its own tables by their numbers : it goes on working when they are called something else.)
        let without = async |renamed: &str| {
            let all = format!("SET allow_system_table_mods = on; {renamed}; SET allow_system_table_mods = off");
            place.run(&all).await;
        };
        let mut wrong = Vec::new();
        let mut check = |what: &str, found: &str, expected: &str| {
            if found != expected {
                wrong.push(format!("{what} : {found}"));
            }
        };
        without("ALTER TABLE pg_catalog.pg_policy RENAME TO pg_policy_not_there").await;
        without("ALTER TABLE pg_catalog.pg_attribute RENAME COLUMN attgenerated TO att_not_there").await;
        let (graph, _) = read_now(&place, &am).await;
        let of_orders = "changes named_orders of_a_function orders short_orders totals";
        check("no policies", &said(&place, &graph, "orders", &update(&["name"])), of_orders);
        without("ALTER TABLE pg_catalog.pg_trigger RENAME TO pg_trigger_not_there").await;
        let (graph, _) = read_now(&place, &am).await;
        let shown = "named_orders of_a_function orders short_orders";
        check("no triggers", &said(&place, &graph, "orders", &update(&["name"])), shown);
        without("ALTER TABLE pg_catalog.pg_inherits RENAME TO pg_inherits_not_there").await;
        let (graph, _) = read_now(&place, &am).await;
        let views = "all_notes named_orders of_a_function short_orders";
        check(
            "no word of what a view shows",
            &said(&place, &graph, "totals", &Event::Insert),
            &format!("{views} totals"),
        );
        without("ALTER TABLE pg_catalog.pg_constraint RENAME TO pg_constraint_not_there").await;
        let (graph, _) = read_now(&place, &am).await;
        let gone = said(&place, &graph, "customers", &Event::Delete);
        check("no foreign keys", &gone, &format!("all_notes customers {}", views.replace("all_notes ", "")));
        for table in ["pg_policy", "pg_trigger", "pg_inherits", "pg_constraint"] {
            without(&format!("ALTER TABLE pg_catalog.{table}_not_there RENAME TO {table}")).await;
        }
        place.close().await;
        wrong
    })
    .await;
}

/// The databases which show or write tables of each other are read together, up to a number. Beyond it nobody knows.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_mysql_so_many_databases_of_each_other_are_read_and_no_more() {
    on_every_server("many", async |place| {
        if place.server.kind != "MYSQL_DB" {
            place.close().await;
            return Vec::new();
        }
        let am = place.reach().await;
        let asked = Asked { app: &place.shop.app, am: &am };
        let own = place.server.database.to_lowercase();
        let of = |n: usize| format!("{own}_{n}");
        // (One is there already whose tables the triggers of the test write.)
        for n in 1..=MOST_DATABASES {
            place.run(&format!("CREATE DATABASE `{}`", of(n))).await;
            place.run(&format!("CREATE TABLE `{}`.notes (id INT PRIMARY KEY)", of(n))).await;
        }
        let show = async |n: usize| {
            place.run(&format!("CREATE VIEW there_{n} AS SELECT id FROM `{}`.notes", of(n))).await;
        };
        for n in 1..MOST_DATABASES {
            show(n).await;
        }
        let wanted = BTreeSet::from([own.clone()]);
        let read_all = async || read(&asked, Kind::MySql, &wanted, Facts::default()).await;
        let mut wrong = Vec::new();
        match read_all().await {
            Ok((graph, _)) => {
                let last = table(&of(MOST_DATABASES - 1), "", "notes");
                let reached = graph.follow(&last, &[Event::Insert]);
                let view = table(&own, "", &format!("there_{}", MOST_DATABASES - 1));
                if !reached.tables.contains(&view) || graph.databases.len() != MOST_DATABASES + 1 {
                    wrong.push(format!("{} databases : {reached:?}", graph.databases.len()));
                }
            }
            Err(thrown) => wrong.push(format!("{MOST_DATABASES} : {thrown:?}")),
        }
        show(MOST_DATABASES).await;
        if read_all().await.is_ok() {
            wrong.push("one more is read, too".to_owned());
        }
        for n in 1..=MOST_DATABASES {
            place.run(&format!("DROP DATABASE `{}`", of(n))).await;
        }
        place.close().await;
        wrong
    })
    .await;
}

/// A user of MongoDB who may use two collections and not ask for what a view is made of : every view can show anything.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_user_of_mongodb_who_may_not_list_the_collections_is_told_their_names() {
    let Ok(server) = std::env::var("AM_TEST_MONGODB_WITH_RIGHTS") else { return };
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open_with("few_rights", Keeping::TheDatabase, &[]).await else { return };
    let administrator = mongodb::Client::with_uri_str(&server).await.expect("the server with rights");
    let name = format!("am_few_rights_{}", std::process::id());
    let database = administrator.database(&name);
    database.drop().await.expect("it starts empty");
    database.collection::<Document>("notes").insert_one(doc! { "_id": 1 }).await.expect("a note");
    database.run_command(doc! { "create": "all_notes", "viewOn": "notes", "pipeline": [] }).await.expect("a view");
    let rights = ["notes", "all_notes"].map(|collection| {
        doc! { "resource": { "db": &name, "collection": collection }, "actions": ["find", "insert", "update", "remove"] }
    });
    let role = doc! { "createRole": "of_two", "privileges": rights.to_vec(), "roles": [] };
    database.run_command(role).await.expect("a role");
    let user = doc! { "createUser": "few", "pwd": "few-rights", "roles": ["of_two"] };
    database.run_command(user).await.expect("a user");

    let (_, address) = server.rsplit_once('@').expect("the user of the server");
    let address = address.split('/').next().unwrap_or_default();
    let reached = format!("mongodb://few:few-rights@{address}/{name}?authSource={name}");
    let instance = doc! {
        "_id": ObjectId::new(), "user": shop.account, "active": true, "name": "few", "type": "MONGO_DB",
        "connectionStringForTesting": reached,
    };
    shop.store(collection::INSTANCES, vec![instance.clone()]).await;
    let account = shop.app.find_one(collection::USERS, doc! { "_id": shop.account }).await.expect("read");
    let account = account.expect("the account");
    let found = crate::sites::instances::reach(&shop.app, &account, Arc::new(instance), &name, "").await;
    let (am, _) = found.expect("reached");
    let refused = am.engine.catalog().collections(&shop.app, &am, &name).await;
    let asked = Asked { app: &shop.app, am: &am };
    let graph = read(&asked, Kind::MongoDb, &BTreeSet::from([name.clone()]), Facts::default()).await;
    let left = database
        .run_command(doc! { "dropUser": "few" })
        .await
        .and(database.run_command(doc! { "dropRole": "of_two" }).await);
    database.drop().await.expect("the database goes");
    left.expect("the user and the role go");
    shop.close().await;

    assert!(refused.is_err(), "the user may not list the collections with what they are : {refused:?}");
    let (graph, _) = graph.expect("read");
    let reached = graph.follow(&table(&name, "", "notes"), &[Event::Insert]);
    let names: Vec<&str> = reached.tables.iter().map(|(_, name)| name.as_str()).collect();
    assert_eq!(names, ["all_notes", "notes"]);
    assert!(graph.has(&table(&name, "", "all_notes")));
}
