//! The recorder on real servers : recorded changes made by `applyRecordedChanges` on an installation, the way a server
//! which deploys the project makes them.
//!
//! An embedded store of each test keeps the notes of the installation. The changes are made on the servers
//! `AM_TEST_MONGODB`, `AM_TEST_POSTGRESQL`, `AM_TEST_MYSQL` and `AM_TEST_MARIADB`. Without them the tests do nothing.
//!
//! ```sh
//! AM_TEST_MONGODB='mongodb://127.0.0.1:27118/am_core_test?replicaSet=rs0' \
//! AM_TEST_POSTGRESQL='postgres://postgres:scratch@127.0.0.1:54119/postgres' \
//! AM_TEST_MYSQL='mysql://root:scratch@127.0.0.1:33119' \
//! AM_TEST_MARIADB='mysql://root:scratch@127.0.0.1:33120' \
//! cargo test -p am-core --lib recorder::live
//! ```
//!
//! Each database plays the story of a table ([`Story`]) : the changes the panel recorded run once ; a run again makes
//! nothing ; the table removed by hand is made again with what the changes after it did to it ; a column or an index
//! removed by hand comes back ; what a server has without having run the changes is found there and left as it is ; a
//! table a change removed and somebody made again stays ; a table renamed by a later change is looked for under its
//! new name.

use std::sync::Arc;

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use super::apply::{Asked, apply};
use super::record::runs_of;
use crate::app::{App, collection};

/// An installation with one account, whose instance `db` reaches `server`.
async fn installation(
    test: &str,
    kind: &str,
    server: &str,
) -> Option<(Arc<App>, tempfile::TempDir, Arc<Document>, Arc<Document>)> {
    let (app, root) = crate::testing::app_on_store_with(test, &[]).await?;
    let user_id = ObjectId::new();
    let user = doc! {
        "_id": user_id, "apiPath": test, "email": "dev@shop.test", "userType": "ADMIN", "active": true,
    };
    let database = app.meta.database();
    database.collection::<Document>(collection::USERS).insert_one(user.clone()).await.expect("the account");
    let instance = doc! {
        "_id": ObjectId::new(), "user": user_id, "active": true, "name": "db", "type": kind,
        "connectionStringForTesting": server,
    };
    database.collection::<Document>(collection::INSTANCES).insert_one(instance.clone()).await.expect("the instance");
    Some((app, root, Arc::new(user), Arc::new(instance)))
}

/// A change of the recorder in `database`, as the panel writes it.
fn change(id: &str, operation: &str, database: &str, statements: &[&str]) -> Document {
    doc! {
        "id": id, "operation": operation, "summary": format!("{operation} {id}"), "instance": "db", "database": database,
        "statements": statements.iter().map(|text| Bson::String((*text).to_owned())).collect::<Vec<_>>(),
    }
}

/// Runs a statement by hand on the database `real` : what the test prepares or reads behind the recorder.
async fn by_hand(
    app: &Arc<App>,
    user: &Arc<Document>,
    instance: &Arc<Document>,
    real: &str,
    sql: &str,
) -> Result<Bson, String> {
    let (am, engine) = crate::sites::instances::reach(app, user, Arc::clone(instance), real, "")
        .await
        .map_err(|thrown| crate::system::indexes::said(&thrown))?;
    engine
        .plain(app, &am, real, &Bson::String(sql.to_owned()))
        .await
        .map_err(|thrown| crate::system::indexes::said(&thrown))
}

fn statuses(results: &[Document]) -> Vec<String> {
    results.iter().map(|result| result.get_str("status").unwrap_or_default().to_owned()).collect()
}

#[tokio::test]
async fn on_a_server_recorded_changes_of_postgresql_are_made_once_each_in_their_order() {
    let Ok(server) = std::env::var("AM_TEST_POSTGRESQL") else { return };
    let Some((app, _root, user, instance)) = installation("recorder_pg", "POSTGRE_SQL_DB", &server).await else {
        return;
    };
    let schema = format!("am_recorder_{}", std::process::id());
    let _ = by_hand(&app, &user, &instance, "postgres", &format!("DROP SCHEMA IF EXISTS {schema} CASCADE")).await;
    let mut created = change(
        "1",
        "CREATE_TABLE",
        "postgres",
        &[&format!("CREATE TABLE {schema}.items (id INT PRIMARY KEY, name TEXT)")],
    );
    created.insert("atomic", true);
    let changes = vec![
        change("0", "RUN_SCRIPT", "postgres", &[&format!("CREATE SCHEMA {schema}")]),
        created,
        change(
            "2",
            "ALTER_TABLE",
            "postgres",
            &[&format!("ALTER TABLE {schema}.items ADD COLUMN price NUMERIC(10, 2)")],
        ),
        // An insert made twice would fail on the key : made once, it never runs again.
        change(
            "3",
            "RUN_SCRIPT",
            "postgres",
            &[&format!("INSERT INTO {schema}.items (id, name, price) VALUES (1, 'pen', 2.5)")],
        ),
    ];
    let asked = Asked { changes: changes.clone(), dry_run: false, script: "add_items".to_owned() };
    let mut logs = Vec::new();
    let results = apply(&app, &user, &asked, &mut logs).await.expect("the changes ran");
    assert_eq!(statuses(&results), ["APPLIED"; 4], "{results:?}");
    assert_eq!(logs.len(), 4, "{logs:?}");
    assert!(logs[1].starts_with("[recorded change] APPLIED 1 : CREATE_TABLE 1 ("), "{logs:?}");
    let rows = by_hand(&app, &user, &instance, "postgres", &format!("SELECT name, price FROM {schema}.items")).await;
    assert!(rows.as_ref().is_ok_and(|rows| rows.to_string().contains("pen")), "{rows:?}");

    // A second run, the next deploy : nothing runs again.
    let again = apply(&app, &user, &asked, &mut logs).await.expect("ran");
    assert_eq!(statuses(&again), ["ALREADY_APPLIED"; 4], "{again:?}");
    let user_id = user.get_object_id("_id").expect("an id");
    let runs = runs_of(&app, user_id, &["3".to_owned()]).await.expect("the notes");
    assert_eq!(runs.get("3").and_then(|run| run.get_str("how").ok()), Some("RUN"));
    assert_eq!(runs.get("3").and_then(|run| run.get_str("script").ok()), Some("add_items"));

    // A new change, looked at only : it would run.
    let mut more = changes;
    more.push(change("4", "DROP_TABLE", "postgres", &[&format!("DROP TABLE {schema}.items")]));
    let looked = Asked { changes: more.clone(), dry_run: true, script: String::new() };
    assert_eq!(
        statuses(&apply(&app, &user, &looked, &mut logs).await.expect("looked")).last().map(String::as_str),
        Some("PENDING")
    );
    let made = apply(&app, &user, &Asked { changes: more, dry_run: false, script: String::new() }, &mut logs)
        .await
        .expect("ran");
    assert_eq!(statuses(&made).last().map(String::as_str), Some("APPLIED"));
    let gone = by_hand(&app, &user, &instance, "postgres", &format!("SELECT 1 FROM {schema}.items")).await;
    assert!(gone.is_err(), "the table is removed : {gone:?}");
    let _ = by_hand(&app, &user, &instance, "postgres", &format!("DROP SCHEMA IF EXISTS {schema} CASCADE")).await;
    let _ = app.meta.database().drop().await;
}

#[tokio::test]
async fn on_a_server_a_change_which_failed_half_way_on_mysql_starts_again_from_its_failed_statement() {
    let Ok(server) = std::env::var("AM_TEST_MYSQL") else { return };
    let real = format!("am_recorder_{}", std::process::id());
    let Some((app, _root, user, instance)) = installation("recorder_mysql", "MYSQL_DB", &server).await else {
        return;
    };
    let _ = by_hand(&app, &user, &instance, "", &format!("DROP DATABASE IF EXISTS `{real}`")).await;
    let mut logs = Vec::new();
    // The database of the account, written again for the name this installation gives it.
    let database = doc! {
        "id": "db", "operation": "CREATE_DATABASE", "instance": "db", "database": real.as_str(),
        "design": { "name": real.as_str(), "charset": "utf8mb4" },
    };
    let script = doc! {
        "id": "tables", "operation": "RUN_SCRIPT", "instance": "db", "database": real.as_str(),
        "statements": ["CREATE TABLE a (id INT)", "INSERT INTO b VALUES (1)", "CREATE TABLE c (id INT)"],
    };
    let after = change("after", "RUN_SCRIPT", &real, &["CREATE TABLE d (id INT)"]);
    let asked = Asked {
        changes: vec![database.clone(), script.clone(), after.clone()],
        dry_run: false,
        script: "s".to_owned(),
    };
    let results = apply(&app, &user, &asked, &mut logs).await.expect("ran");
    assert_eq!(statuses(&results), ["APPLIED", "FAILED", "NOT_RUN"], "{results:?}");
    let message = results[1].get_str("message").unwrap_or_default();
    assert!(message.starts_with("statement 2 : ") && message.contains('b'), "{message}");
    assert_eq!(results[1].get_i64("statements").ok(), Some(1), "the first statement ran");
    let failure = super::apply::failure_of(&results).expect("a failure");
    let crate::error::Thrown::Errors(errors) = failure else { panic!("errors") };
    let said = errors[0].get_str("message").unwrap_or_default();
    assert!(said.starts_with("The recorded change tables () failed : statement 2 : "), "{said}");
    assert!(said.ends_with("1 change was made before it ; 1 left for the next run."), "{said}");

    // The table the statement needs, made by hand : the next run starts again from it, not from the first statement
    // (made again, `CREATE TABLE a` would fail : the table is there).
    // (A query by hand on MySQL names its database : `executeQuery` runs on the connection of the instance.)
    by_hand(&app, &user, &instance, &real, &format!("CREATE TABLE `{real}`.b (id INT)")).await.expect("made by hand");
    let results = apply(&app, &user, &asked, &mut logs).await.expect("ran");
    assert_eq!(statuses(&results), ["ALREADY_APPLIED", "APPLIED", "APPLIED"], "{results:?}");
    assert_eq!(results[1].get_i64("statements").ok(), Some(2), "the two statements left");
    for table in ["a", "b", "c", "d"] {
        let read = by_hand(&app, &user, &instance, &real, &format!("SELECT COUNT(*) AS n FROM `{real}`.{table}")).await;
        assert!(read.is_ok(), "{table} : {read:?}");
    }

    // The database removed, in the name of this installation.
    let removed = doc! { "id": "gone", "operation": "DROP_DATABASE", "instance": "db", "database": real.as_str() };
    let results =
        apply(&app, &user, &Asked { changes: vec![removed], dry_run: false, script: String::new() }, &mut logs)
            .await
            .expect("ran");
    assert_eq!(statuses(&results), ["APPLIED"], "{results:?}");
    let left = by_hand(&app, &user, &instance, "", &format!("SHOW DATABASES LIKE '{real}'")).await.expect("listed");
    assert!(!left.to_string().contains(&real), "{left}");
    let _ = app.meta.database().drop().await;
}

/// The removal of `database` a server recorded, as a deploy makes it here.
async fn removed(app: &Arc<App>, user: &Arc<Document>, database: &str) -> Vec<Document> {
    let removed = doc! { "id": "gone", "operation": "DROP_DATABASE", "instance": "db", "database": database };
    let mut logs = Vec::new();
    apply(app, user, &Asked { changes: vec![removed], dry_run: false, script: String::new() }, &mut logs)
        .await
        .expect("ran")
}

#[tokio::test]
async fn on_a_server_a_recorded_removal_of_a_database_of_mongodb_removes_the_one_of_this_installation() {
    let Ok(server) = std::env::var("AM_TEST_MONGODB") else { return };
    let real = format!("am_recorder_gone_{}", std::process::id());
    let Some((app, _root, user, _instance)) = installation("recorder_mongo_gone", "MONGO_DB", &server).await else {
        return;
    };
    let client = mongodb::Client::with_uri_str(&server).await.expect("a client");
    client.database(&real).collection::<Document>("orders").insert_one(doc! { "n": 1 }).await.expect("made");
    // The script of the removal says `use` of the database first : it runs there.
    let results = removed(&app, &user, &real).await;
    assert_eq!(statuses(&results), ["APPLIED"], "{results:?}");
    let names = client.list_database_names().await.expect("listed");
    assert!(!names.contains(&real), "{names:?}");
    let _ = app.meta.database().drop().await;
}

#[tokio::test]
async fn on_a_server_a_recorded_removal_of_a_database_of_postgresql_is_made_while_this_server_reads_it() {
    let Ok(server) = std::env::var("AM_TEST_POSTGRESQL") else { return };
    // The instance names no database : each statement runs in the one it names.
    let server: String = server.splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
    let real = format!("am_recorder_pg_gone_{}", std::process::id());
    let Some((app, _root, user, instance)) = installation("recorder_pg_gone", "POSTGRE_SQL_DB", &server).await else {
        return;
    };
    let _ = by_hand(&app, &user, &instance, "postgres", &format!("DROP DATABASE IF EXISTS {real} WITH (FORCE)")).await;
    by_hand(&app, &user, &instance, "postgres", &format!("CREATE DATABASE {real}")).await.expect("the database");
    // This server reads it : the connection stays in its pool, which PostgreSQL counts as a user of the database.
    by_hand(&app, &user, &instance, &real, "SELECT 1 AS one").await.expect("read");
    let results = removed(&app, &user, &real).await;
    assert_eq!(statuses(&results), ["APPLIED"], "{results:?}");
    let listed = format!("SELECT datname FROM pg_database WHERE datname = '{real}'");
    let left = by_hand(&app, &user, &instance, "postgres", &listed).await.expect("listed");
    assert!(!left.to_string().contains(&real), "{left}");
    let _ = app.meta.database().drop().await;
}

#[tokio::test]
async fn on_a_server_statements_written_between_backticks_run_as_they_were_recorded() {
    let Ok(server) = std::env::var("AM_TEST_MYSQL") else { return };
    let real = format!("am_recorder_ticks_{}", std::process::id());
    let Some((app, _root, user, instance)) = installation("recorder_ticks", "MYSQL_DB", &server).await else {
        return;
    };
    let _ = by_hand(&app, &user, &instance, "", &format!("DROP DATABASE IF EXISTS `{real}`")).await;
    by_hand(&app, &user, &instance, "", &format!("CREATE DATABASE `{real}`")).await.expect("the database");
    // As MySQL statements are recorded : names between backticks, a text with a backslash (`'C:\\temp'` is C:\temp),
    // a comment with backticks and `${`, a text over two lines whose second line is indented.
    let created = "CREATE TABLE `notes` (\n    `id` INT NOT NULL AUTO_INCREMENT,\n    `path` VARCHAR(50) NOT NULL DEFAULT 'C:\\\\temp',\n    `body` TEXT NULL COMMENT 'quotes `names` and ${x}',\n    PRIMARY KEY (`id`)\n) ENGINE = InnoDB";
    let filled = "INSERT INTO `notes` (`body`)\n    VALUES ('first\n    second')";
    let code = super::script::build("notes", &[change("ticks", "RUN_SCRIPT", &real, &[created, filled])]);
    assert!(code.contains("            `CREATE TABLE \\`notes\\` (\n                \\`id\\` INT"), "{code}");
    // Another server reads the script it pulled, and makes its change.
    let read = super::script::parse(&code);
    assert_eq!(read.error, None);
    let asked = Asked { changes: read.changes, dry_run: false, script: "notes".to_owned() };
    let mut logs = Vec::new();
    let results = apply(&app, &user, &asked, &mut logs).await.expect("ran");
    assert_eq!(statuses(&results), ["APPLIED"], "{results:?}");
    let checks = [
        format!(
            "SELECT IF(COUNT(*) = 1, 'yes', 'no') AS ok FROM `{real}`.`notes` WHERE `path` = CONCAT('C:', CHAR(92), 'temp') AND `body` = CONCAT('first', CHAR(10), '    second')"
        ),
        format!(
            "SELECT IF(COUNT(*) = 1, 'yes', 'no') AS ok FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = '{real}' AND TABLE_NAME = 'notes' AND COLUMN_NAME = 'body' AND COLUMN_COMMENT = 'quotes `names` and ${{x}}'"
        ),
    ];
    for check in checks {
        let said = by_hand(&app, &user, &instance, &real, &check).await.expect("read");
        assert!(said.to_string().contains("yes"), "{check} : {said}");
    }
    let _ = by_hand(&app, &user, &instance, "", &format!("DROP DATABASE IF EXISTS `{real}`")).await;
    let _ = app.meta.database().drop().await;
}

#[tokio::test]
async fn on_a_server_an_instance_this_installation_does_not_have_fails_the_change_and_stops_the_others() {
    let Ok(server) = std::env::var("AM_TEST_POSTGRESQL") else { return };
    let Some((app, _root, user, _instance)) = installation("recorder_missing", "POSTGRE_SQL_DB", &server).await else {
        return;
    };
    let mut other = change("x", "RUN_SCRIPT", "postgres", &["SELECT 1"]);
    other.insert("instance", "nowhere");
    let next = change("y", "RUN_SCRIPT", "postgres", &["SELECT 1"]);
    let mut logs = Vec::new();
    let results =
        apply(&app, &user, &Asked { changes: vec![other, next], dry_run: false, script: String::new() }, &mut logs)
            .await
            .expect("ran");
    assert_eq!(statuses(&results), ["FAILED", "NOT_RUN"], "{results:?}");
    assert!(
        results[0].get_str("message").unwrap_or_default().contains("no active instance named \"nowhere\""),
        "{results:?}"
    );
    let _ = app.meta.database().drop().await;
}

// ── The story of a table, on every database ─────────────────────────────────────────────────────────────────────────

/// What a database is told for the story of the table `items` : the statements the panel recorded, and what a person
/// does by hand behind the recorder, in the database `database`.
struct Story {
    /// The table made (and its schema, where tables are in schemas).
    made: Vec<String>,
    /// A column `price` added.
    added: String,
    /// An index made on `name`.
    indexed: String,
    /// A row written.
    filled: String,
    /// `table` of the changes : the table as the catalog names it, which the catalog is asked for.
    table: String,
    /// The database of this installation.
    database: String,
    /// The column and the index as the catalog names them.
    column: &'static str,
    index: String,
    /// By hand : the table removed, the column removed, the index removed ; the rows counted.
    drop_table: String,
    drop_column: String,
    drop_index: String,
    count: String,
    /// A table made then removed by the changes (`t2`), made again by hand ; a table made then renamed (`t3` to `t4`).
    second: [String; 2],
    second_by_hand: String,
    renamed: [String; 2],
    /// The three tables as the catalog names them, and how `t4` is removed by hand.
    tables: [String; 3],
    drop_renamed: String,
    /// The changes are made in one transaction where the database can.
    atomic: bool,
}

/// A change of the story in `database`, naming its table.
fn of_story(id: &str, operation: &str, database: &str, statements: &[String], table: &str) -> Document {
    let texts: Vec<&str> = statements.iter().map(String::as_str).collect();
    let mut made = change(id, operation, database, &texts);
    made.insert("table", table);
    made
}

fn messages(results: &[Document]) -> Vec<String> {
    results.iter().map(|result| result.get_str("message").unwrap_or_default().to_owned()).collect()
}

/// The columns of a table, as `getTableMeta` reads them : the catalog of its database.
async fn columns_of(
    app: &Arc<App>,
    user: &Arc<Document>,
    instance: &Arc<Document>,
    database: &str,
    table: &str,
) -> Vec<String> {
    let (am, engine) =
        crate::sites::instances::reach(app, user, Arc::clone(instance), database, table).await.expect("reached");
    let fields = engine.catalog().fields(app, &am, database, table).await.expect("the fields of the table");
    fields.iter().filter_map(|field| field.get_str("name").ok()).map(str::to_lowercase).collect()
}

/// The indexes of a table.
async fn indexes_of(
    app: &Arc<App>,
    user: &Arc<Document>,
    instance: &Arc<Document>,
    database: &str,
    table: &str,
) -> Vec<String> {
    let (am, engine) =
        crate::sites::instances::reach(app, user, Arc::clone(instance), database, table).await.expect("reached");
    let found = engine.catalog().indexes(app, &am, database, table).await.expect("the indexes of the table");
    found.iter().map(|index| index.name.to_lowercase()).collect()
}

/// How many rows a statement counts : the first number of its answer.
async fn counted(app: &Arc<App>, user: &Arc<Document>, instance: &Arc<Document>, database: &str, sql: &str) -> i64 {
    let answer = by_hand(app, user, instance, database, sql).await.expect("counted");
    let text = answer.to_string();
    let digits: String = text
        .split(|character: char| !character.is_ascii_digit())
        .rfind(|part| !part.is_empty())
        .unwrap_or_default()
        .to_owned();
    digits.parse().unwrap_or_else(|_| panic!("a count in {text}"))
}

/// The table of the story as it is after the four changes : its columns, its index, its row.
async fn whole(app: &Arc<App>, user: &Arc<Document>, instance: &Arc<Document>, story: &Story) {
    let columns = columns_of(app, user, instance, &story.database, &story.table).await;
    assert_eq!(columns, ["id", "name", story.column], "the columns of {}", story.table);
    let indexes = indexes_of(app, user, instance, &story.database, &story.table).await;
    assert!(indexes.contains(&story.index.to_lowercase()), "{indexes:?}");
    assert_eq!(counted(app, user, instance, &story.database, &story.count).await, 1, "one row");
}

/// The four changes of the story : the table made, a column added, an index made, a row written.
fn changes_of(story: &Story) -> Vec<Document> {
    let mut made = of_story("made", "CREATE_TABLE", &story.database, &story.made, &story.table);
    if story.atomic {
        made.insert("atomic", true);
    }
    vec![
        made,
        of_story("added", "ALTER_TABLE", &story.database, std::slice::from_ref(&story.added), &story.table),
        of_story("indexed", "RUN_SCRIPT", &story.database, std::slice::from_ref(&story.indexed), &story.table),
        of_story("filled", "RUN_SCRIPT", &story.database, std::slice::from_ref(&story.filled), &story.table),
    ]
}

/// The story of a table on a database.
async fn story_of_a_table(app: &Arc<App>, user: &Arc<Document>, instance: &Arc<Document>, story: &Story) {
    let changes = changes_of(story);
    let asked = |dry_run: bool| Asked { changes: changes.clone(), dry_run, script: "items".to_owned() };
    let mut logs = Vec::new();
    let run = async |dry_run: bool, logs: &mut Vec<String>| apply(app, user, &asked(dry_run), logs).await.expect("ran");
    let by_hand = async |sql: &str| {
        by_hand(app, user, instance, &story.database, sql).await.unwrap_or_else(|error| panic!("{sql} : {error}"))
    };

    // The first run makes every change.
    let results = run(false, &mut logs).await;
    assert_eq!(statuses(&results), ["APPLIED"; 4], "{results:?}");
    whole(app, user, instance, story).await;

    // A run again makes nothing : the row is not written twice.
    let results = run(false, &mut logs).await;
    assert_eq!(statuses(&results), ["ALREADY_APPLIED"; 4], "{results:?}");
    whole(app, user, instance, story).await;

    // The table removed by hand : a run which only looks says what would be made again, and makes nothing.
    by_hand(&story.drop_table).await;
    let looked = run(true, &mut logs).await;
    assert_eq!(statuses(&looked), ["PENDING"; 4], "{looked:?}");
    assert!(messages(&looked)[0].contains(&format!("the table {} was not there", story.table)), "{looked:?}");
    assert!(columns_of(app, user, instance, &story.database, &story.table).await.is_empty(), "nothing was made");
    // The run makes it again, with what the changes after it did to it.
    let results = run(false, &mut logs).await;
    assert_eq!(statuses(&results), ["APPLIED"; 4], "{results:?}");
    let said = messages(&results);
    assert_eq!(said[0], format!("Made again : the table {} was not there.", story.table), "{results:?}");
    assert_eq!(said[3], format!("Made again : its table {} was made again.", story.table), "{results:?}");
    whole(app, user, instance, story).await;
    assert!(logs.iter().any(|line| line.contains("Made again : the table")), "{logs:?}");

    // A column removed by hand comes back ; the others are left as they are.
    by_hand(&story.drop_column).await;
    let results = run(false, &mut logs).await;
    assert_eq!(statuses(&results), ["ALREADY_APPLIED", "APPLIED", "ALREADY_APPLIED", "ALREADY_APPLIED"], "{results:?}");
    // The name of the column as its database writes it.
    let said = &messages(&results)[1];
    let expected = format!("Made again : the column {} of {} was not there.", story.column, story.table);
    assert!(said.eq_ignore_ascii_case(&expected), "{said}");
    whole(app, user, instance, story).await;

    // An index removed by hand comes back.
    by_hand(&story.drop_index).await;
    let results = run(false, &mut logs).await;
    assert_eq!(statuses(&results), ["ALREADY_APPLIED", "ALREADY_APPLIED", "APPLIED", "ALREADY_APPLIED"], "{results:?}");
    whole(app, user, instance, story).await;

    // A server which has the table without having run its changes (made from a copy of the database) : what is there
    // is found there, left as it is, and noted as made here.
    let user_id = user.get_object_id("_id").expect("an id");
    let found = ["made", "added", "indexed"].map(str::to_owned);
    super::record::forget(app, user_id, &found).await.expect("forgotten");
    let results = run(false, &mut logs).await;
    assert_eq!(statuses(&results), ["ALREADY_APPLIED"; 4], "{results:?}");
    // PostgreSQL finds the schema of the table there too.
    let said = &messages(&results)[0];
    assert!(said.starts_with("Already there on this server : "), "{said}");
    assert!(said.ends_with(&format!("the table {}.", story.table)), "{said}");
    let runs = runs_of(app, user_id, &found).await.expect("the notes");
    for id in &found {
        assert_eq!(runs.get(id).and_then(|run| run.get_str("how").ok()), Some("FOUND"), "{id} : {runs:?}");
    }
    whole(app, user, instance, story).await;
}

/// A table a change removes is removed once ; a table a later change renames is looked for under its new name.
async fn removed_once_and_renamed(app: &Arc<App>, user: &Arc<Document>, instance: &Arc<Document>, story: &Story) {
    let [second, renamed_from, renamed] = &story.tables;
    let changes = vec![
        of_story("second", "CREATE_TABLE", &story.database, &story.second[..1], second),
        of_story("second-gone", "DROP_TABLE", &story.database, &story.second[1..], second),
        of_story("third", "CREATE_TABLE", &story.database, &story.renamed[..1], renamed_from),
        of_story("third-renamed", "ALTER_TABLE", &story.database, &story.renamed[1..], renamed_from),
    ];
    let asked = Asked { changes, dry_run: false, script: "more".to_owned() };
    let mut logs = Vec::new();
    let there = async |table: &str| !columns_of(app, user, instance, &story.database, table).await.is_empty();
    let results = apply(app, user, &asked, &mut logs).await.expect("ran");
    assert_eq!(statuses(&results), ["APPLIED"; 4], "{results:?}");
    assert!(!there(second).await && !there(renamed_from).await && there(renamed).await);

    // The removed table made again by somebody : it stays.
    by_hand(app, user, instance, &story.database, &story.second_by_hand).await.expect("made by hand");
    let results = apply(app, user, &asked, &mut logs).await.expect("ran");
    assert_eq!(statuses(&results), ["ALREADY_APPLIED"; 4], "{results:?}");
    assert!(there(second).await, "a table made again after its removal stays");
    assert!(messages(&results)[2].is_empty(), "{results:?}");

    // The renamed table removed by hand : made again under its first name, then renamed again.
    by_hand(app, user, instance, &story.database, &story.drop_renamed).await.expect("removed by hand");
    let results = apply(app, user, &asked, &mut logs).await.expect("ran");
    assert_eq!(statuses(&results), ["ALREADY_APPLIED", "ALREADY_APPLIED", "APPLIED", "APPLIED"], "{results:?}");
    assert!(!there(renamed_from).await && there(renamed).await);
}

/// An index a later change renames : looked for under its new name ; removed by hand, made and renamed again.
async fn index_renamed_later(
    app: &Arc<App>,
    user: &Arc<Document>,
    instance: &Arc<Document>,
    story: &Story,
    [made, renamed, removed]: [String; 3],
    [before, after]: [&str; 2],
) {
    let changes = vec![
        of_story("ix-made", "RUN_SCRIPT", &story.database, &[made], &story.table),
        of_story("ix-renamed", "RUN_SCRIPT", &story.database, &[renamed], &story.table),
    ];
    let asked = Asked { changes, dry_run: false, script: String::new() };
    let mut logs = Vec::new();
    let names = async || indexes_of(app, user, instance, &story.database, &story.table).await;
    let renamed_only = |names: &[String]| names.contains(&after.to_owned()) && !names.contains(&before.to_owned());
    let results = apply(app, user, &asked, &mut logs).await.expect("ran");
    assert_eq!(statuses(&results), ["APPLIED"; 2], "{results:?}");
    assert!(renamed_only(&names().await), "{:?}", names().await);
    let results = apply(app, user, &asked, &mut logs).await.expect("ran");
    assert_eq!(statuses(&results), ["ALREADY_APPLIED"; 2], "{results:?}");
    assert!(renamed_only(&names().await), "the index is not made twice : {:?}", names().await);
    by_hand(app, user, instance, &story.database, &removed).await.expect("removed by hand");
    let results = apply(app, user, &asked, &mut logs).await.expect("ran");
    assert_eq!(statuses(&results), ["APPLIED"; 2], "{results:?}");
    assert!(renamed_only(&names().await), "{:?}", names().await);
}

#[tokio::test]
async fn on_a_server_a_script_of_postgresql_runs_again_and_again_and_makes_what_is_missing() {
    let Ok(server) = std::env::var("AM_TEST_POSTGRESQL") else { return };
    let Some((app, _root, user, instance)) = installation("recorder_pg_story", "POSTGRE_SQL_DB", &server).await else {
        return;
    };
    let s = format!("am_story_{}", std::process::id());
    let _ = by_hand(&app, &user, &instance, "postgres", &format!("DROP SCHEMA IF EXISTS {s} CASCADE")).await;
    let story = Story {
        made: vec![
            format!("CREATE SCHEMA IF NOT EXISTS {s}"),
            format!(
                "CREATE TABLE IF NOT EXISTS {s}.items (\n    id integer NOT NULL,\n    name character varying(40) NOT NULL,\n    CONSTRAINT pk_items PRIMARY KEY (id)\n)"
            ),
        ],
        added: format!("ALTER TABLE {s}.items ADD COLUMN price numeric(10, 2)"),
        indexed: format!("CREATE INDEX IF NOT EXISTS ix_items_name ON {s}.items (name)"),
        filled: format!("INSERT INTO {s}.items (id, name, price) VALUES (1, 'pen', 2.50)"),
        table: format!("{s}.items"),
        database: "postgres".to_owned(),
        column: "price",
        index: "ix_items_name".to_owned(),
        drop_table: format!("DROP TABLE {s}.items"),
        drop_column: format!("ALTER TABLE {s}.items DROP COLUMN price"),
        drop_index: format!("DROP INDEX {s}.ix_items_name"),
        count: format!("SELECT COUNT(*) AS n FROM {s}.items"),
        second: [format!("CREATE TABLE {s}.t2 (id integer)"), format!("DROP TABLE {s}.t2")],
        second_by_hand: format!("CREATE TABLE {s}.t2 (id integer, note text)"),
        renamed: [format!("CREATE TABLE {s}.t3 (id integer)"), format!("ALTER TABLE {s}.t3 RENAME TO t4")],
        tables: [format!("{s}.t2"), format!("{s}.t3"), format!("{s}.t4")],
        drop_renamed: format!("DROP TABLE {s}.t4"),
        atomic: true,
    };
    story_of_a_table(&app, &user, &instance, &story).await;
    removed_once_and_renamed(&app, &user, &instance, &story).await;

    // The whole schema removed by hand : made again, with its table and what the changes did to it.
    by_hand(&app, &user, &instance, "postgres", &format!("DROP SCHEMA {s} CASCADE")).await.expect("removed");
    let mut logs = Vec::new();
    let asked = Asked { changes: changes_of(&story), dry_run: false, script: String::new() };
    let results = apply(&app, &user, &asked, &mut logs).await.expect("ran");
    assert_eq!(statuses(&results), ["APPLIED"; 4], "{results:?}");
    assert_eq!(
        messages(&results)[0],
        format!("Made again : the schema {s} was not there ; the table {s}.items was not there.")
    );
    whole(&app, &user, &instance, &story).await;
    let index = [
        format!("CREATE INDEX ix_items_price ON {s}.items (price)"),
        format!("ALTER INDEX {s}.ix_items_price RENAME TO ix_items_cost"),
        format!("DROP INDEX {s}.ix_items_cost"),
    ];
    index_renamed_later(&app, &user, &instance, &story, index, ["ix_items_price", "ix_items_cost"]).await;
    let _ = by_hand(&app, &user, &instance, "postgres", &format!("DROP SCHEMA IF EXISTS {s} CASCADE")).await;
    let _ = app.meta.database().drop().await;
}

/// The story on MySQL or MariaDB, in a database of its own.
async fn story_of_mysql(test: &str, kind: &str, server: &str) {
    let real = format!("am_story_{}_{}", kind.to_lowercase(), std::process::id());
    let Some((app, _root, user, instance)) = installation(test, kind, server).await else { return };
    let _ = by_hand(&app, &user, &instance, "", &format!("DROP DATABASE IF EXISTS `{real}`")).await;
    by_hand(&app, &user, &instance, "", &format!("CREATE DATABASE `{real}`")).await.expect("the database");
    let story = Story {
        made: vec![
            "CREATE TABLE IF NOT EXISTS `items` (\n    `id` INT NOT NULL,\n    `name` VARCHAR(40) NOT NULL,\n    PRIMARY KEY (`id`)\n) ENGINE = InnoDB".to_owned(),
        ],
        added: "ALTER TABLE `items`\n    ADD COLUMN `price` DECIMAL(10, 2) NULL AFTER `name`".to_owned(),
        indexed: "CREATE INDEX `ix_items_name` ON `items` (`name`)".to_owned(),
        filled: "INSERT INTO `items` (`id`, `name`, `price`) VALUES (1, 'pen', 2.50)".to_owned(),
        table: "items".to_owned(),
        database: real.clone(),
        column: "price",
        index: "ix_items_name".to_owned(),
        drop_table: format!("DROP TABLE `{real}`.`items`"),
        drop_column: format!("ALTER TABLE `{real}`.`items` DROP COLUMN `price`"),
        drop_index: format!("DROP INDEX `ix_items_name` ON `{real}`.`items`"),
        count: format!("SELECT COUNT(*) AS n FROM `{real}`.`items`"),
        second: ["CREATE TABLE `t2` (`id` INT)".to_owned(), "DROP TABLE `t2`".to_owned()],
        second_by_hand: format!("CREATE TABLE `{real}`.`t2` (`id` INT, `note` TEXT)"),
        renamed: ["CREATE TABLE `t3` (`id` INT)".to_owned(), "RENAME TABLE `t3` TO `t4`".to_owned()],
        tables: ["t2".to_owned(), "t3".to_owned(), "t4".to_owned()],
        drop_renamed: format!("DROP TABLE `{real}`.`t4`"),
        atomic: false,
    };
    story_of_a_table(&app, &user, &instance, &story).await;
    removed_once_and_renamed(&app, &user, &instance, &story).await;
    let index = [
        "CREATE INDEX `ix_items_price` ON `items` (`price`)".to_owned(),
        "ALTER TABLE `items`\n    RENAME INDEX `ix_items_price` TO `ix_items_cost`".to_owned(),
        format!("DROP INDEX `ix_items_cost` ON `{real}`.`items`"),
    ];
    index_renamed_later(&app, &user, &instance, &story, index, ["ix_items_price", "ix_items_cost"]).await;

    // A column added among other parts of one ALTER TABLE, removed by hand : the statement runs again with that part
    // alone.
    let parts = of_story(
        "parts",
        "ALTER_TABLE", &real,
        &["ALTER TABLE `items`\n    ADD COLUMN `note` VARCHAR(20) NULL,\n    MODIFY COLUMN `name` VARCHAR(60) NOT NULL".to_owned()],
        "items");
    let mut logs = Vec::new();
    let asked = Asked { changes: vec![parts], dry_run: false, script: String::new() };
    assert_eq!(statuses(&apply(&app, &user, &asked, &mut logs).await.expect("ran")), ["APPLIED"]);
    by_hand(&app, &user, &instance, &real, &format!("ALTER TABLE `{real}`.`items` DROP COLUMN `note`"))
        .await
        .expect("removed");
    let results = apply(&app, &user, &asked, &mut logs).await.expect("ran");
    assert_eq!(statuses(&results), ["APPLIED"], "{results:?}");
    assert_eq!(messages(&results)[0], "Made again : the column note of items was not there.");
    assert!(columns_of(&app, &user, &instance, &real, "items").await.contains(&"note".to_owned()));
    let _ = by_hand(&app, &user, &instance, "", &format!("DROP DATABASE IF EXISTS `{real}`")).await;
    let _ = app.meta.database().drop().await;
}

#[tokio::test]
async fn on_a_server_a_script_of_mysql_runs_again_and_again_and_makes_what_is_missing() {
    let Ok(server) = std::env::var("AM_TEST_MYSQL") else { return };
    crate::boxed(story_of_mysql("recorder_mysql_story", "MYSQL_DB", &server)).await;
}

#[tokio::test]
async fn on_a_server_a_script_of_mariadb_runs_again_and_again_and_makes_what_is_missing() {
    let Ok(server) = std::env::var("AM_TEST_MARIADB") else { return };
    crate::boxed(story_of_mysql("recorder_maria_story", "MARIA_DB", &server)).await;
}

#[tokio::test]
async fn on_a_server_a_script_of_mongodb_runs_again_and_again_and_makes_what_is_missing() {
    let Ok(server) = std::env::var("AM_TEST_MONGODB") else { return };
    let real = format!("am_story_{}", std::process::id());
    let Some((app, _root, user, _instance)) = installation("recorder_mongo_story", "MONGO_DB", &server).await else {
        return;
    };
    let client = mongodb::Client::with_uri_str(&server).await.expect("a client");
    let database = client.database(&real);
    let _ = database.drop().await;
    let changes = vec![
        of_story("made", "CREATE_TABLE", &real, &["db.createCollection(\"items\", { \"validator\": { \"$jsonSchema\": { \"bsonType\": \"object\", \"required\": [\"name\"] } } });".to_owned()], "items"),
        of_story("indexed", "RUN_SCRIPT", &real, &["db.items.createIndex({ \"name\": 1 }, { \"name\": \"ix_items_name\" });".to_owned()], "items"),
        of_story("filled", "RUN_SCRIPT", &real, &["db.items.insertOne({ \"_id\": 1, \"name\": \"pen\" });".to_owned()], "items"),
        of_story("third", "CREATE_TABLE", &real, &["db.createCollection(\"t3\");".to_owned()], "t3"),
        of_story("third-renamed", "ALTER_TABLE", &real, &[format!("db.adminCommand({{ \"renameCollection\": \"{real}.t3\", \"to\": \"{real}.t4\", \"dropTarget\": false }});")], "t3"),
    ];
    let asked = Asked { changes, dry_run: false, script: "items".to_owned() };
    let mut logs = Vec::new();
    let names = async || {
        let mut names = database.list_collection_names().await.expect("listed");
        names.sort();
        names
    };
    let index_names = async || database.collection::<Document>("items").list_index_names().await.unwrap_or_default();
    let rows = async || database.collection::<Document>("items").count_documents(doc! {}).await.expect("counted");
    let results = apply(&app, &user, &asked, &mut logs).await.expect("ran");
    assert_eq!(statuses(&results), ["APPLIED"; 5], "{results:?}");
    assert_eq!(names().await, ["items", "t4"]);
    assert_eq!((index_names().await.contains(&"ix_items_name".to_owned()), rows().await), (true, 1));
    let results = apply(&app, &user, &asked, &mut logs).await.expect("ran");
    assert_eq!(statuses(&results), ["ALREADY_APPLIED"; 5], "{results:?}");
    assert_eq!(rows().await, 1);

    // The collection removed by hand, the renamed one too : both made again.
    database.collection::<Document>("items").drop().await.expect("removed");
    database.collection::<Document>("t4").drop().await.expect("removed");
    let results = apply(&app, &user, &asked, &mut logs).await.expect("ran");
    assert_eq!(statuses(&results), ["APPLIED"; 5], "{results:?}");
    assert_eq!(messages(&results)[0], "Made again : the collection items was not there.");
    assert_eq!(names().await, ["items", "t4"]);
    assert_eq!((index_names().await.contains(&"ix_items_name".to_owned()), rows().await), (true, 1));

    // An index removed by hand comes back.
    database.collection::<Document>("items").drop_index("ix_items_name").await.expect("removed");
    let results = apply(&app, &user, &asked, &mut logs).await.expect("ran");
    assert_eq!(
        statuses(&results),
        ["ALREADY_APPLIED", "APPLIED", "ALREADY_APPLIED", "ALREADY_APPLIED", "ALREADY_APPLIED"],
        "{results:?}"
    );
    assert!(index_names().await.contains(&"ix_items_name".to_owned()));
    let _ = database.drop().await;
    let _ = app.meta.database().drop().await;
}
