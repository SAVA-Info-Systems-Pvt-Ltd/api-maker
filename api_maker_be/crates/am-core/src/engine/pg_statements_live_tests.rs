//! The statements a transaction keeps prepared ([`super::super::pg_statements`]), on a server : `AM_TEST_POSTGRESQL` (a
//! scratch one ; `AM_TEST_SUPABASE_DB` does too), else the tests do nothing. Each test makes a schema of its own and
//! removes it. Its pool has one connection : what the server keeps for that connection is read from
//! `pg_prepared_statements`, on it.

use super::super::pg_statements::MOST;
use super::*;

/// The server of the tests, when one is named.
fn server() -> Option<String> {
    std::env::var("AM_TEST_POSTGRESQL").or_else(|_| std::env::var("AM_TEST_SUPABASE_DB")).ok()
}

/// A pool of one connection, and a schema of its own (named after `test`) with a table of two notes.
async fn with_notes(server: &str, test: &str) -> (Arc<Pool>, String) {
    let pool = Pools::default().get(server, "postgres", 1).expect("a connection string");
    let schema = format!("am_prepared_{test}_{}", std::process::id());
    for statement in [
        format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
        format!("CREATE SCHEMA {schema}"),
        format!("CREATE TABLE {schema}.notes (id int PRIMARY KEY, note text)"),
        format!("INSERT INTO {schema}.notes VALUES (1, 'one'), (2, 'two')"),
    ] {
        if let Err(thrown) = rows(&pool, &statement, &[], false).await {
            panic!("{statement} : {thrown:?}");
        }
    }
    (pool, schema)
}

async fn remove(pool: &Arc<Pool>, schema: &str) {
    rows(pool, &format!("DROP SCHEMA {schema} CASCADE"), &[], false).await.expect("the schema goes");
}

/// Runs statements in a transaction which keeps them prepared or not (`on`), committed with them : the rows of each.
async fn transaction(
    pool: &Arc<Pool>,
    statements: &[(&str, &[Option<String>])],
    on: bool,
) -> Result<Vec<Rows>, Failed> {
    let mut transaction = Transaction::open(Arc::clone(pool), "BEGIN READ ONLY").await.expect("a connection");
    transaction.prepare_statements(on);
    transaction.run(statements, true).await
}

/// A statement the server keeps on the connection of a pool.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Kept {
    name: String,
    sql: String,
    /// The runs which took the plan for every value.
    generic: i64,
    /// The runs which were planned for their values.
    custom: i64,
}

/// What the server keeps prepared on the connection of the pool, from the protocol (not `PREPARE`).
async fn kept(pool: &Arc<Pool>) -> Vec<Kept> {
    let sql = "SELECT name, statement, generic_plans, custom_plans FROM pg_prepared_statements WHERE NOT from_sql";
    let found = rows(pool, sql, &[], true).await.expect("the statements kept");
    found
        .rows
        .into_iter()
        .map(|row| {
            let text = |at: usize| row.get(at).cloned().flatten().unwrap_or_default();
            Kept {
                name: text(0),
                sql: text(1),
                generic: text(2).parse().unwrap_or(0),
                custom: text(3).parse().unwrap_or(0),
            }
        })
        .collect()
}

/// The texts of the statements kept, in order.
fn texts(kept: &[Kept]) -> Vec<String> {
    let mut texts: Vec<String> = kept.iter().map(|kept| kept.sql.clone()).collect();
    texts.sort();
    texts
}

fn names(kept: &[Kept]) -> Vec<String> {
    let mut names: Vec<String> = kept.iter().map(|kept| kept.name.clone()).collect();
    names.sort();
    names
}

fn value(text: &str) -> [Option<String>; 1] {
    [Some(text.to_owned())]
}

/// The first value of the first row of the statement at `at`.
fn first(found: &[Rows], at: usize) -> Option<String> {
    found.get(at)?.rows.first()?.first()?.clone()
}

/// The code of the error of a statement which was refused, and its place.
fn refusal(ran: Result<Vec<Rows>, Failed>) -> (usize, String) {
    match ran {
        Err(Failed::Statement(place, error)) => (place, error.code),
        other => panic!("a refusal was wanted : {other:?}"),
    }
}

#[tokio::test]
async fn a_statement_kept_prepared_is_parsed_once_and_planned_once_for_every_value() {
    let Some(server) = server() else { return };
    let (pool, schema) = with_notes(&server, "once").await;
    let select = format!("SELECT note FROM {schema}.notes WHERE id = $1");
    for round in 0..8 {
        let (id, note) = if round % 2 == 0 { ("1", "one") } else { ("2", "two") };
        let found = transaction(&pool, &[(&select, &value(id))], true).await.expect("a read");
        assert_eq!(first(&found, 0).as_deref(), Some(note));
    }
    let kept = kept(&pool).await;
    let mut wanted = vec!["BEGIN READ ONLY".to_owned(), "COMMIT".to_owned(), select.clone()];
    wanted.sort();
    assert_eq!(texts(&kept), wanted, "each parsed once");
    let read = kept.iter().find(|kept| kept.sql == select).expect("kept");
    assert_eq!(read.generic + read.custom, 8, "{read:?}");
    assert!(read.generic > 0, "after its first runs, one plan for every value : {read:?}");
    // A transaction which does not ask for it parses its statements unnamed, as before : the server keeps nothing more.
    let found = transaction(&pool, &[(&select, &value("2"))], false).await.expect("a read");
    assert_eq!(first(&found, 0).as_deref(), Some("two"));
    assert_eq!(texts(&self::kept(&pool).await), wanted);
    remove(&pool, &schema).await;
}

#[tokio::test]
async fn a_statement_whose_columns_changed_is_prepared_again() {
    let Some(server) = server() else { return };
    let (pool, schema) = with_notes(&server, "columns").await;
    let select = format!("SELECT * FROM {schema}.notes WHERE id = $1");
    let found = transaction(&pool, &[(&select, &value("1"))], true).await.expect("a read");
    assert_eq!(found[0].columns.len(), 2);
    let before = names(&kept(&pool).await);
    let added = format!("ALTER TABLE {schema}.notes ADD COLUMN said text DEFAULT 'yes'");
    rows(&pool, &added, &[], false).await.expect("a column");
    // PostgreSQL refuses the kept statement (`cached plan must not change result type`) : the transaction runs again,
    // its statements parsed again.
    let found = transaction(&pool, &[(&select, &value("1"))], true).await.expect("read again, without an error");
    let columns: Vec<&str> = found[0].columns.iter().map(|column| column.name.as_str()).collect();
    assert_eq!(columns, ["id", "note", "said"]);
    assert_eq!(found[0].rows, [[Some("1".to_owned()), Some("one".to_owned()), Some("yes".to_owned())]]);
    // Every statement was forgotten and closed : the ones kept now are new.
    let after = kept(&pool).await;
    assert!(names(&after).iter().all(|name| !before.contains(name)), "{before:?} {after:?}");
    assert_eq!(after.iter().filter(|kept| kept.sql == select).count(), 1, "{after:?}");
    remove(&pool, &schema).await;
}

#[tokio::test]
async fn a_statement_the_server_no_longer_has_is_prepared_again() {
    let Some(server) = server() else { return };
    let (pool, schema) = with_notes(&server, "discard").await;
    let select = format!("SELECT note FROM {schema}.notes WHERE id = $1");
    transaction(&pool, &[(&select, &value("1"))], true).await.expect("a read");
    let before = names(&kept(&pool).await);
    assert_eq!(before.len(), 3);
    // The session forgets every statement it has : `DISCARD ALL` (outside a transaction) or `DEALLOCATE ALL`.
    rows(&pool, "DISCARD ALL", &[], false).await.expect("discarded");
    assert!(kept(&pool).await.is_empty());
    let found = transaction(&pool, &[(&select, &value("2"))], true).await.expect("read again, without an error");
    assert_eq!(first(&found, 0).as_deref(), Some("two"));
    let after = kept(&pool).await;
    assert_eq!(after.len(), 3, "{after:?}");
    assert!(names(&after).iter().all(|name| !before.contains(name)), "{before:?} {after:?}");
    rows(&pool, "DEALLOCATE ALL", &[], false).await.expect("deallocated");
    let found = transaction(&pool, &[(&select, &value("1"))], true).await.expect("read again, without an error");
    assert_eq!(first(&found, 0).as_deref(), Some("one"));
    remove(&pool, &schema).await;
}

#[tokio::test]
async fn the_statements_are_prepared_again_once_the_pool_forgot_them() {
    let Some(server) = server() else { return };
    let (pool, schema) = with_notes(&server, "forgot").await;
    let select = format!("SELECT note FROM {schema}.notes WHERE id = $1");
    transaction(&pool, &[(&select, &value("1"))], true).await.expect("a read");
    let before = names(&kept(&pool).await);
    pool.forget_prepared();
    assert_eq!(names(&kept(&pool).await), before, "closed by the next statements of the connection");
    let found = transaction(&pool, &[(&select, &value("2"))], true).await.expect("a read");
    assert_eq!(first(&found, 0).as_deref(), Some("two"));
    let after = kept(&pool).await;
    assert_eq!(after.len(), 3, "the old ones closed : {after:?}");
    assert!(names(&after).iter().all(|name| !before.contains(name)), "{before:?} {after:?}");
    remove(&pool, &schema).await;
}

#[tokio::test]
async fn a_kept_statement_refused_for_its_value_stays_kept() {
    let Some(server) = server() else { return };
    let (pool, schema) = with_notes(&server, "value").await;
    let select = format!("SELECT note FROM {schema}.notes WHERE id = $1");
    transaction(&pool, &[(&select, &value("1"))], true).await.expect("a read");
    let before = names(&kept(&pool).await);
    // Refused at its bind : `one` is no integer. The refusal is the statement's own, not run again.
    let refused = refusal(transaction(&pool, &[(&select, &value("one"))], true).await);
    assert_eq!(refused, (0, "22P02".to_owned()));
    assert_eq!(names(&kept(&pool).await), before, "nothing forgotten, nothing parsed again");
    let found = transaction(&pool, &[(&select, &value("2"))], true).await.expect("a read");
    assert_eq!(first(&found, 0).as_deref(), Some("two"));
    remove(&pool, &schema).await;
}

#[tokio::test]
async fn the_statements_after_a_refused_one_are_never_taken_for_kept() {
    let Some(server) = server() else { return };
    let (pool, schema) = with_notes(&server, "after").await;
    let divide = "SELECT 10 / $1::int";
    let count = format!("SELECT count(*) FROM {schema}.notes");
    // The division fails while it runs : the server skips the rest of the exchange, which it never parsed.
    let refused = refusal(transaction(&pool, &[(divide, &value("0")), (&count, &[])], true).await);
    assert_eq!(refused, (0, "22012".to_owned()));
    let mut wanted = vec!["BEGIN READ ONLY".to_owned(), divide.to_owned()];
    wanted.sort();
    assert_eq!(texts(&kept(&pool).await), wanted);
    let found = transaction(&pool, &[(divide, &value("5")), (&count, &[])], true).await.expect("both run");
    assert_eq!((first(&found, 0).as_deref(), first(&found, 1).as_deref()), (Some("2"), Some("2")));
    assert_eq!(kept(&pool).await.len(), 4);
    remove(&pool, &schema).await;
}

#[tokio::test]
async fn the_server_keeps_no_more_statements_than_a_connection_keeps() {
    let Some(server) = server() else { return };
    let (pool, schema) = with_notes(&server, "most").await;
    let statement = |round: usize| format!("SELECT note, {round} AS round FROM {schema}.notes WHERE id = $1");
    for round in 0..MOST + 10 {
        let found = transaction(&pool, &[(&statement(round), &value("1"))], true).await.expect("a read");
        assert_eq!(first(&found, 0).as_deref(), Some("one"));
    }
    let kept = kept(&pool).await;
    assert_eq!(kept.len(), MOST, "the ones used least lately are closed");
    for sql in ["BEGIN READ ONLY".to_owned(), "COMMIT".to_owned(), statement(MOST + 9)] {
        assert!(kept.iter().any(|kept| kept.sql == sql), "{sql} is kept");
    }
    assert!(!kept.iter().any(|kept| kept.sql == statement(0)), "the first one went");
    remove(&pool, &schema).await;
}
