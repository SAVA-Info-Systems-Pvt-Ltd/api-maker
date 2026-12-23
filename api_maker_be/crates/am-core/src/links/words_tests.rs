//! A word which means something in a statement is a name all the same where a server takes it for one : of a table
//! (`SELECT * FROM values`), of what a table is called in a statement (`UPDATE orders log … SET log.state = 1`), of a routine.
//! The servers are asked for every word the reader of statements ([`super::sql`]) knows : what one of them runs has to be found
//! in its text.
//!
//! The tests need what the ones of [`crate::instance::kept_follow_tests`] need : else they do nothing.

use std::collections::BTreeSet;

use am_ddl::Kind;
use bson::Bson;

use super::sql::{self, Does, Name};
use crate::instance::kept_follow_tests::{Place, on_every_server};
use crate::request::AmData;

/// What has to be found in a statement : a table it writes, or one it reads.
#[derive(Debug, Clone, Copy)]
enum Has<'a> {
    Written(&'a str),
    Read(&'a str),
}

impl Has<'_> {
    fn is_in(self, does: &Does) -> bool {
        let is_it = |name: &Name, table: &str| name.0.last().is_some_and(|last| last == table);
        match self {
            Has::Written(table) => does.writes_unknown || does.writes.iter().any(|write| is_it(&write.table, table)),
            Has::Read(table) => does.reads_unknown || does.reads.iter().any(|name| is_it(name, table)),
        }
    }
}

/// Runs a statement as somebody would send it. What the server answers, when it takes it.
async fn run(place: &Place, am: &AmData, statement: &str) -> Option<String> {
    let query = Bson::String(statement.to_owned());
    let ran = am.engine.run_plain(&place.shop.app, am, &place.server.database, &query).await;
    ran.ok().map(|answer| format!("{answer:?}"))
}

/// The statements which name a table, as each kind of server writes them.
fn of_a_table(kind: Kind, word: &str) -> Vec<(String, Vec<Has<'_>>)> {
    use Has::{Read, Written};
    let mut statements = vec![
        (format!("INSERT INTO {word} (id, n) VALUES (1, 2)"), vec![Written(word)]),
        (format!("INSERT INTO {word} VALUES (3, 4)"), vec![Written(word)]),
        (format!("SELECT * FROM {word}"), vec![Read(word)]),
        (format!("SELECT 1 FROM notes, {word}"), vec![Read(word), Read("notes")]),
        (format!("SELECT 1 FROM {word}, notes"), vec![Read(word), Read("notes")]),
        (format!("SELECT 1 FROM notes JOIN {word} ON 1 = 1"), vec![Read(word), Read("notes")]),
        (
            format!("INSERT INTO notes (id, name) SELECT 90, 'x' FROM {word} WHERE id = 90"),
            vec![Read(word), Written("notes")],
        ),
        (format!("UPDATE {word} SET n = 1"), vec![Written(word)]),
        (format!("UPDATE {word} SET n = 1 WHERE id = 1"), vec![Written(word)]),
        (format!("DELETE FROM {word} WHERE id = 7"), vec![Written(word)]),
        (format!("DELETE FROM {word}"), vec![Written(word)]),
        (format!("TRUNCATE TABLE {word}"), vec![Written(word)]),
    ];
    let more: &[(&str, bool)] = match kind {
        Kind::MySql | Kind::MariaDb => &[
            ("INSERT {} VALUES (1, 2)", true),
            ("REPLACE INTO {} VALUES (1, 2)", true),
            ("UPDATE {} JOIN notes t ON 1 = 1 SET {}.n = 5", true),
            ("UPDATE notes t, {} x SET x.n = 5", true),
            ("DELETE {} FROM {} JOIN notes t ON 1 = 1", true),
            ("DELETE FROM {} USING {} JOIN notes t ON 1 = 1", true),
            ("CHECKSUM TABLE {}", false),
            ("TABLE {}", false),
        ],
        Kind::PostgreSql => &[
            ("UPDATE ONLY {} SET n = 1", true),
            ("UPDATE {} AS x SET n = 1 FROM notes", true),
            ("DELETE FROM ONLY {}", true),
            ("DELETE FROM {} USING notes", true),
            ("TRUNCATE ruled, {}", true),
            ("MERGE INTO {} USING notes t ON t.id = 1 WHEN MATCHED THEN DELETE", true),
            ("WITH gone AS (DELETE FROM {} RETURNING *) SELECT * FROM gone", true),
            ("TABLE {}", false),
        ],
        Kind::MongoDb => &[],
    };
    statements.extend(
        more.iter()
            .map(|(text, writes)| (text.replace("{}", word), vec![if *writes { Written(word) } else { Read(word) }])),
    );
    statements
}

/// The statements where a word is what a table is called.
fn of_an_alias(kind: Kind, word: &str) -> Vec<(String, Vec<Has<'static>>)> {
    use Has::{Read, Written};
    let both = || vec![Read("notes"), Read("visits")];
    let notes = || vec![Written("notes")];
    let mut statements = vec![
        (format!("SELECT 1 FROM notes {word}, visits"), both()),
        (format!("SELECT 1 FROM notes {word} JOIN visits ON 1 = 1"), both()),
        (format!("SELECT 1 FROM notes AS {word}, visits"), both()),
    ];
    let more: &[&str] = match kind {
        Kind::MySql | Kind::MariaDb => &[
            "UPDATE notes {} JOIN visits v ON 1 = 1 SET {}.name = 'x'",
            "UPDATE notes AS {} JOIN visits v ON 1 = 1 SET {}.name = 'x'",
            "UPDATE visits v, notes {} SET {}.name = 'x'",
            "DELETE {} FROM notes {} JOIN visits v ON 1 = 1",
            "DELETE FROM {} USING notes {} JOIN visits v ON 1 = 1",
        ],
        Kind::PostgreSql => &[
            "UPDATE notes {} SET name = 'x'",
            "UPDATE notes AS {} SET name = 'x' FROM visits",
            "DELETE FROM notes {} USING visits",
        ],
        Kind::MongoDb => &[],
    };
    statements.extend(more.iter().map(|text| (text.replace("{}", word), notes())));
    statements
}

/// Each statement a server takes says what it writes and reads, whatever its tables are called.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_table_is_found_by_every_name_it_can_have() {
    on_every_server("words", async |place| {
        let am = place.reach().await;
        let kind = Kind::of(am.engine.name()).expect("a kind");
        let mut wrong = Vec::new();
        let (mut names, mut taken) = (0, 0);
        for word in sql::words() {
            let word = word.to_lowercase();
            let mut statements = Vec::new();
            if run(&place, &am, &format!("CREATE TABLE {word} (id INT, n INT)")).await.is_some() {
                names += 1;
                statements.extend(of_a_table(kind, &word));
            }
            statements.extend(of_an_alias(kind, &word));
            for (statement, has) in statements {
                if run(&place, &am, &statement).await.is_none() {
                    continue;
                }
                taken += 1;
                let does = sql::read(kind, &statement, None);
                let missing: Vec<_> = has.iter().filter(|has| !has.is_in(&does)).collect();
                if !missing.is_empty() {
                    wrong.push(format!("{kind:?} : {statement} : {missing:?}"));
                }
            }
        }
        assert!(names > 15 && taken > 15 * names, "{kind:?} : {names} names, {taken} statements");
        place.close().await;
        wrong
    })
    .await;
}

/// A function or a procedure somebody made is found by its name, also when every database has a function which is called so.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_routine_is_found_by_every_name_it_can_have() {
    on_every_server("routines", async |place| {
        let am = place.reach().await;
        let kind = Kind::of(am.engine.name()).expect("a kind");
        let app = &place.shop.app;
        if kind == Kind::PostgreSql {
            place.run("CREATE TYPE mood AS ENUM ('fine')").await;
        }
        let writes = |word: &str| format!("INSERT INTO changes (name) VALUES ('ran {word}')");
        let made = |word: &str| -> Vec<(String, String)> {
            let writes = writes(word);
            if kind.is_mysql() {
                let function = format!(
                    "CREATE FUNCTION {word}(x INT) RETURNS INT DETERMINISTIC MODIFIES SQL DATA BEGIN {writes}; RETURN 1; END"
                );
                return vec![
                    (function, format!("SELECT {word}(1)")),
                    (format!("CREATE PROCEDURE {word}() {writes}"), format!("CALL {word}()")),
                ];
            }
            vec![
                (
                    format!("CREATE FUNCTION {word}(x mood) RETURNS INT LANGUAGE sql AS $$ {writes} RETURNING 1 $$"),
                    format!("SELECT {word}('fine'::mood)"),
                ),
                (
                    format!("CREATE PROCEDURE {word}(x INT, y mood) LANGUAGE sql AS $$ {writes} $$"),
                    format!("CALL {word}(1, 'fine'::mood)"),
                ),
            ]
        };
        let words: BTreeSet<String> =
            sql::words().into_iter().chain(sql::functions_of_the_database()).map(str::to_lowercase).collect();
        let mut ran = Vec::new();
        for word in &words {
            for (makes, calls) in made(word) {
                if run(&place, &am, &makes).await.is_none() || run(&place, &am, &calls).await.is_none() {
                    continue;
                }
                // (The server can have called its own function of that name.)
                let asked = format!("SELECT name FROM changes WHERE name = 'ran {word}'");
                if run(&place, &am, &asked).await.is_some_and(|rows| rows.contains("ran ")) {
                    ran.push(calls);
                    place.run(&format!("DELETE FROM changes WHERE name = 'ran {word}'")).await;
                }
            }
        }
        assert!(ran.len() > 15, "{kind:?} : {} ran", ran.len());
        // What is there is read now.
        app.links.start_anew();
        let homes = app.links.homes(app, &am, &place.server.database).await;
        let named = BTreeSet::from([place.server.database.to_lowercase()]);
        let mut wrong = Vec::new();
        for statement in ran {
            let does = sql::read(kind, &statement, None);
            let (reached, _) = app.links.followed(app, &am, &homes, &does, Some(&named)).await.expect("what is there");
            let is_told =
                !reached.databases.is_empty() || reached.tables.iter().any(|(_, table)| table == "changes");
            // (Whoever tells what was written looks for nothing when nothing is said to be called.)
            let is_looked_for = !does.calls.is_empty() || app.links.calls_somebody(app, &am, &homes, &does);
            if !is_told || !is_looked_for {
                wrong.push(format!("{kind:?} : {statement} : told {is_told}, looked for {is_looked_for}"));
            }
        }
        place.close().await;
        wrong
    })
    .await;
}
