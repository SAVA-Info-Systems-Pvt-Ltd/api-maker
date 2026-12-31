//! The statements a transaction keeps prepared ([`super::super::pg_statements`]), on a server : `AM_TEST_POSTGRESQL` (a
//! scratch one ; `AM_TEST_SUPABASE_DB` does too), else the tests do nothing. Each test makes a schema of its own and
//! removes it. Its pool has one connection : what the server keeps for that connection is read from
//! `pg_prepared_statements`, on it.

use super::super::pg_statements::{LIVES, MOST, OFTEN};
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

/// What the server keeps prepared on the connection of the pool, from the protocol (not `PREPARE`). (One which does not count
/// the runs, [`counts_runs`], says none of either kind.)
async fn kept(pool: &Arc<Pool>) -> Vec<Kept> {
    let sql = "SELECT name, statement, to_jsonb(it) ->> 'generic_plans', to_jsonb(it) ->> 'custom_plans' \
               FROM pg_prepared_statements it WHERE NOT from_sql";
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

/// Whether the server counts the runs of a kept statement by their plans : from PostgreSQL 14 on.
async fn counts_runs(pool: &Arc<Pool>) -> bool {
    let found = rows(pool, "SHOW server_version_num", &[], true).await.expect("its version");
    first(&[found], 0).and_then(|version| version.parse::<u32>().ok()).is_some_and(|version| version >= 140_000)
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
    if counts_runs(&pool).await {
        assert_eq!(read.generic + read.custom, 8, "{read:?}");
        assert!(read.generic > 0, "after its first runs, one plan for every value : {read:?}");
    }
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

/// Sends a statement as the generated APIs send the ones which find their rows the same way whatever is asked for.
async fn alone(pool: &Arc<Pool>, sql: &str, value: &str) -> Outcome<Rows> {
    alone_as(pool, sql, value, Theirs::default()).await
}

async fn alone_as(pool: &Arc<Pool>, sql: &str, value: &str, theirs: Theirs<'_>) -> Outcome<Rows> {
    let theirs = Theirs { has_one_plan: true, ..theirs };
    super::run(pool, sql, Sent::Texts(&self::value(value)), true, theirs).await
}

/// The names of the columns of rows, and the rows as JSON.
fn said(rows: &Rows) -> (Vec<&str>, String) {
    let columns = rows.columns.iter().map(|column| column.name.as_str()).collect();
    (columns, format!("{:?}", rows.rows))
}

fn code(ran: Outcome<Rows>) -> String {
    match ran {
        Err(Thrown::Exception(exception)) => exception.fields.get_str("code").unwrap_or_default().to_owned(),
        other => panic!("a refusal was wanted : {other:?}"),
    }
}

/// A read of a generated API is kept once it is sent often, and gives what it gives when it is parsed each time : rows, columns
/// (also of no row), the bytes of the rows.
#[tokio::test]
async fn a_statement_sent_alone_is_kept_once_it_is_sent_often() {
    let Some(server) = server() else { return };
    let (pool, schema) = with_notes(&server, "often").await;
    let select = format!("SELECT * FROM {schema}.notes WHERE id = $1");
    let one = (vec!["id", "note"], r#"[[Some("1"), Some("one")]]"#.to_owned());
    for sent in 1..=12_u8 {
        assert_eq!(said(&alone(&pool, &select, "1").await.expect("a read")), one, "{sent}");
        let kept = kept(&pool).await;
        assert_eq!(kept.len(), usize::from(sent >= OFTEN), "{sent} : {kept:?}");
    }
    let (before, counts) = (kept(&pool).await, counts_runs(&pool).await);
    if counts {
        assert!(before[0].generic > 0 && before[0].generic + before[0].custom == 10, "{before:?}");
    }
    assert_eq!(said(&alone(&pool, &select, "7").await.expect("no row")), (vec!["id", "note"], "[]".to_owned()));
    for form in [Form::Json, Form::Tagged] {
        let as_bytes = || alone_as(&pool, &select, "2", Theirs { keeps_bytes: true, ..Theirs::default() });
        let rendered = written_out(as_bytes().await.expect("a read"), form, local_to_utc).expect("rows");
        assert_eq!((rendered.rows, String::from_utf8(rendered.json).unwrap().contains(r#""note":"two""#)), (1, true));
    }
    // Another statement, sent in between : each is counted for itself.
    let page = format!("SELECT note FROM {schema}.notes LIMIT $1");
    for sent in 1..=OFTEN {
        assert_eq!(alone(&pool, &page, "2").await.expect("a page").rows.len(), 2);
        alone(&pool, &select, "1").await.expect("a read");
        assert_eq!(kept(&pool).await.len(), 1 + usize::from(sent >= OFTEN));
    }
    // It is parsed again after a while : what changed behind the back of API Maker is not wrong for long.
    crate::engine::tests_let_pass(LIVES);
    assert_eq!(said(&alone(&pool, &select, "1").await.expect("a read")), one);
    let after = kept(&pool).await;
    let of = |kept: &[Kept]| kept.iter().find(|kept| kept.sql == select).expect("kept").clone();
    assert_ne!(of(&after).name, of(&before).name);
    let runs = of(&after).generic + of(&after).custom;
    assert_eq!((after.len(), runs), (2, i64::from(counts)), "the old one is closed : {after:?}");
    remove(&pool, &schema).await;
}

/// Whatever changes in the database, a statement which is kept gives what it gives when it is sent whole.
#[tokio::test]
async fn a_statement_sent_alone_follows_what_changes_in_the_database() {
    let Some(server) = server() else { return };
    let (pool, schema) = with_notes(&server, "follows").await;
    let admin = Pools::default().get(&server, "postgres", 1).expect("a connection string");
    let change = async |text: &str| {
        let text = text.replace("{}", &schema);
        rows(&admin, &text, &[], false).await.unwrap_or_else(|thrown| panic!("{text} : {thrown:?}"));
    };
    let by_id = format!("SELECT * FROM {schema}.notes WHERE id = $1");
    let page = format!("SELECT * FROM {schema}.notes LIMIT $1");
    let is_kept = async || {
        // (The first of them can be the one which is refused.)
        for _ in 0..=OFTEN {
            alone(&pool, &by_id, "1").await.expect("a read");
            alone(&pool, &page, "1").await.expect("a page");
        }
        assert_eq!(kept(&pool).await.len(), 2);
    };
    is_kept().await;
    // The value is none of the type of the key : the words of the server are the ones of the whole statement.
    assert_eq!(code(alone(&pool, &by_id, "one").await), "22P02");
    is_kept().await;
    change("ALTER TABLE {}.notes ADD COLUMN said text DEFAULT 'yes'").await;
    for sql in [&by_id, &page] {
        assert_eq!(said(&alone(&pool, sql, "1").await.expect("read again")).0, ["id", "note", "said"], "{sql}");
    }
    is_kept().await;
    change("ALTER TABLE {}.notes RENAME COLUMN said TO answered").await;
    for sql in [&by_id, &page] {
        assert_eq!(said(&alone(&pool, sql, "1").await.expect("read again")).0, ["id", "note", "answered"], "{sql}");
    }
    is_kept().await;
    // The key becomes a text : it is compared with the value as a text from then on.
    change("ALTER TABLE {}.notes ALTER COLUMN id TYPE text").await;
    assert_eq!(alone(&pool, &by_id, "one").await.expect("no row, and no error").rows.len(), 0);
    assert_eq!(alone(&pool, &by_id, "2").await.expect("a read").rows.len(), 1);
    is_kept().await;
    change("DROP TABLE {}.notes").await;
    for sql in [&by_id, &page] {
        for _ in 0..=OFTEN {
            assert_eq!(code(alone(&pool, sql, "1").await), "42P01", "{sql}");
        }
    }
    change("CREATE TABLE {}.notes (id bigint, text text); INSERT INTO {}.notes VALUES (5000000000, 'large')").await;
    let large = (vec!["id", "text"], r#"[[Some("5000000000"), Some("large")]]"#.to_owned());
    for _ in 0..=OFTEN {
        assert_eq!(said(&alone(&pool, &by_id, "5000000000").await.expect("a read")), large);
    }
    remove(&pool, &schema).await;
}

/// A server which loses what its connections keep (a pooler hands each transaction to another session) answers all the same, and
/// is not asked to keep anything after a few times.
#[tokio::test]
async fn a_server_which_loses_kept_statements_is_sent_them_whole() {
    let Some(server) = server() else { return };
    let (pool, schema) = with_notes(&server, "loses").await;
    let select = format!("SELECT note FROM {schema}.notes WHERE id = $1");
    for round in 0..MOST_REFUSED {
        assert!(pool.keeps_statements(), "{round}");
        for _ in 0..OFTEN {
            alone(&pool, &select, "1").await.expect("a read");
        }
        assert_eq!(kept(&pool).await.len(), 1, "{round}");
        rows(&pool, "DEALLOCATE ALL", &[], false).await.expect("deallocated");
        let found = alone(&pool, &select, "2").await.expect("read again, without an error");
        assert_eq!(first(&[found], 0).as_deref(), Some("two"), "{round}");
    }
    assert!(!pool.keeps_statements());
    for _ in 0..=OFTEN {
        let found = alone(&pool, &select, "1").await.expect("a read");
        assert_eq!(first(&[found], 0).as_deref(), Some("one"));
    }
    assert!(kept(&pool).await.is_empty());
    remove(&pool, &schema).await;
}

/// In a transaction somebody opened, a refusal would end it : nothing is kept for them there.
#[tokio::test]
async fn nothing_is_kept_in_the_transaction_of_somebody() {
    let Some(server) = server() else { return };
    let (pool, schema) = with_notes(&server, "inside").await;
    let select = format!("SELECT note FROM {schema}.notes WHERE id = $1");
    for _ in 0..OFTEN {
        alone(&pool, &select, "1").await.expect("a read");
    }
    let sender = Some(Sender { request: 1, caller: None });
    let of_them = || Theirs { inside: Inside { sender, made_of: None }, sender, ..Theirs::default() };
    let theirs = async |text: &str| {
        let ran = rows_of_a_text(Arc::clone(&pool), of_them().inside, None, (text, &[]), false).await;
        ran.unwrap_or_else(|thrown| panic!("{text} : {thrown:?}"));
    };
    theirs("BEGIN").await;
    theirs(&format!("ALTER TABLE {schema}.notes ADD COLUMN said text")).await;
    // (Bound to the kept one, this would be refused, and the transaction with it.)
    let found = alone_as(&pool, &select, "1", of_them()).await.expect("a read in the transaction");
    assert_eq!(first(&[found], 0).as_deref(), Some("one"));
    theirs("ROLLBACK").await;
    assert_eq!(first(&[alone(&pool, &select, "2").await.expect("a read")], 0).as_deref(), Some("two"));
    remove(&pool, &schema).await;
}

/// The rows of a page which come as they arrive, as JSON of a form, and in how many bunches. `is_written` : by the driver itself.
async fn streamed_as(
    pool: &Arc<Pool>,
    sql: &str,
    most: &str,
    form: Form,
    is_written: bool,
) -> Outcome<(usize, String)> {
    let theirs = Theirs { has_one_plan: true, ..Theirs::default() };
    let asked = (local_to_utc as fn(i64) -> i64, is_written.then_some(form));
    let (mut json, mut bunches) = (Vec::new(), 0);
    match super::stream(Arc::clone(pool), sql.to_owned(), value(most).to_vec(), None, theirs, asked).await? {
        Arriving::Values(mut read) => {
            assert!(!is_written);
            loop {
                let rows = read.next().await?;
                bunches += usize::from(!rows.is_empty());
                rows.iter().for_each(|row| write_as(&mut json, row, form));
                if rows.is_empty() {
                    break;
                }
            }
        }
        Arriving::Written(mut read, of) => {
            assert!(is_written && of == form);
            loop {
                let rows = read.next().await?;
                bunches += usize::from(!rows.ends.is_empty());
                json.extend_from_slice(&rows.json);
                if rows.ends.is_empty() {
                    break;
                }
            }
        }
    }
    Ok((bunches, String::from_utf8(json).expect("a text")))
}

/// The rows of a stream are the same however they go on : as values, or written straight from their bytes, by a statement which
/// is sent whole or kept, whatever changed in the database meanwhile.
#[tokio::test]
async fn a_stream_gives_the_same_rows_whichever_way_it_is_read() {
    let Some(server) = server() else { return };
    let (pool, schema) = with_notes(&server, "stream").await;
    let admin = Pools::default().get(&server, "postgres", 1).expect("a connection string");
    let change = async |text: &str| {
        let text = text.replace("{}", &schema);
        rows(&admin, &text, &[], false).await.unwrap_or_else(|thrown| panic!("{text} : {thrown:?}"));
    };
    change("INSERT INTO {}.notes SELECT n, 'note \"' || n || '\"' FROM generate_series(3, 2345) n").await;
    let page = format!("SELECT *, now()::date AS day, id AS \"1\" FROM {schema}.notes LIMIT $1");
    let table = format!("SELECT * FROM {schema}.notes LIMIT $1");
    let is_same = async |sql: &str, most: &str, bunches: usize| {
        for form in [Form::Json, Form::Tagged] {
            let values = streamed_as(&pool, sql, most, form, false).await.expect("rows");
            assert_eq!(values.0, bunches, "{sql} {most}");
            assert_eq!(streamed_as(&pool, sql, most, form, true).await.expect("rows"), values, "{sql} {most}");
        }
    };
    for (most, bunches) in [("0", 0), ("1", 1), ("10", 1), ("999", 1), ("1000", 1), ("1001", 2), ("5000", 3)] {
        is_same(&table, most, bunches).await;
        // (A name which is an index of a list : JavaScript says it first.)
        is_same(&page, most, bunches).await;
    }
    assert_eq!(kept(&pool).await.len(), 2);
    let (_, json) = streamed_as(&pool, &table, "2", Form::Json, true).await.expect("rows");
    assert_eq!(json, r#"{"id":1,"note":"one"}{"id":2,"note":"two"}"#);
    change("ALTER TABLE {}.notes ADD COLUMN said text DEFAULT 'yes'").await;
    let (_, json) = streamed_as(&pool, &table, "1", Form::Json, true).await.expect("read again, without an error");
    assert_eq!(json, r#"{"id":1,"note":"one","said":"yes"}"#);
    for _ in 0..=OFTEN {
        is_same(&table, "3", 1).await;
    }
    rows(&pool, "DEALLOCATE ALL", &[], false).await.expect("deallocated");
    is_same(&table, "3", 1).await;
    change("DROP TABLE {}.notes").await;
    for _ in 0..=OFTEN {
        assert_eq!(code(streamed_as(&pool, &table, "1", Form::Json, true).await.map(|_| Rows::default())), "42P01");
    }
    assert_eq!(
        said(&alone(&pool, "SELECT $1::text AS text", "still there").await.expect("the connection is of use")).0,
        ["text"]
    );
    remove(&pool, &schema).await;
}

/// However many streams there are at once, no more of them run than the pool has connections : each has its place until its last
/// row was read.
#[tokio::test]
async fn no_more_streams_run_at_once_than_the_pool_has_connections() {
    let Some(server) = server() else { return };
    let pool = Pools::default().get(&server, "postgres", 2).expect("a connection string");
    let sql = "SELECT pg_backend_pid()::text AS process, pg_sleep(0.01)::text AS slept, $1::text AS many";
    let mut processes = std::collections::BTreeSet::new();
    for is_written in [false, true] {
        let streams = (0..12).map(|_| streamed_as(&pool, sql, "12", Form::Json, is_written));
        for read in futures_util::future::join_all(streams).await {
            let (_, json) = read.expect("a row");
            processes.insert(json);
        }
        assert!(processes.len() <= 2, "{processes:?}");
        assert_eq!(pool.permits.available_permits(), 2, "each place was given back");
    }
}
