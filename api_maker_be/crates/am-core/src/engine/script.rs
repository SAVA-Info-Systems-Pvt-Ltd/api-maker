//! A script a person wrote, run on a database : its statements one after the other, on a connection of their own,
//! and what became of each.
//!
//! The connection is the script's alone : what a statement leaves on it (a variable, the database it uses, a
//! setting) stays with the script, and is gone with the connection when the script is done. Each engine opens it
//! and says how a statement is sent ([`Session`]); [`run_statements`] does the rest the same way for every database : the
//! time of each statement, its rows, what the database said of it, and what happens after one fails.
//!
//! Run as one transaction (`atomic`, on the databases which hold their statements of DDL in one), a script makes
//! all of its changes or none : when a statement fails, the ones before it are taken back and the ones after it
//! are not run.

use std::time::Instant;

use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;

use crate::error::{Outcome, Thrown};

/// The most rows of a statement an answer holds : the others are counted.
pub const MOST_ROWS: usize = 100;

/// The most statements a script runs.
pub const MOST_STATEMENTS: usize = 2000;

/// A statement of a script : a text of SQL, or a command of MongoDB.
#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    /// A statement of SQL.
    Sql(String),
    /// A command, as the server of MongoDB takes it.
    Command(Document),
}

/// How a script runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RunOptions {
    /// The statements after one which failed are not run.
    pub stop_on_error: bool,
    /// The statements run in one transaction : all of their changes are made, or none.
    pub atomic: bool,
}

/// What a statement gave.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Answer {
    /// Its first rows, [`MOST_ROWS`] at most : the answer of a command of MongoDB is one.
    pub rows: Vec<Bson>,
    /// How many rows it gave.
    pub row_count: u64,
    /// How many rows it wrote, when the database says.
    pub affected: Option<u64>,
    /// What the database said of it besides : notices, warnings.
    pub notices: Vec<String>,
}

impl Answer {
    /// An answer of these rows : the first [`MOST_ROWS`] of them are kept.
    #[must_use]
    pub fn of_rows(mut rows: Vec<Bson>) -> Self {
        let row_count = u64::try_from(rows.len()).unwrap_or(u64::MAX);
        rows.truncate(MOST_ROWS);
        Self { rows, row_count, ..Self::default() }
    }
}

/// What became of a statement.
#[derive(Debug, Clone, PartialEq)]
pub enum Ran {
    /// It ran, and gave this.
    Done {
        /// How long it took.
        millis: f64,
        /// What it gave.
        answer: Answer,
    },
    /// It failed.
    Failed {
        /// How long it took.
        millis: f64,
        /// What the database said, as an error of an answer : `message`, and what else the driver says (`code`,
        /// `position`, `lineNumber` ...).
        error: Document,
    },
    /// It ran, and a statement after it failed : the transaction took its change back.
    RolledBack {
        /// How long it took.
        millis: f64,
        /// What it gave.
        answer: Answer,
    },
    /// It did not run : a statement before it failed.
    Skipped,
}

/// What became of the transaction of a script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transaction {
    /// Every change was made.
    Committed,
    /// No change was made.
    RolledBack,
}

/// What became of every statement of a script, in order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Report {
    /// One for each statement.
    pub ran: Vec<Ran>,
    /// What became of its transaction, when it ran in one.
    pub transaction: Option<Transaction>,
    /// How long the whole took.
    pub millis: f64,
}

impl Report {
    /// How many statements ran, failed, were taken back and were not run.
    #[must_use]
    pub fn counts(&self) -> [usize; 4] {
        let mut counts = [0; 4];
        for ran in &self.ran {
            let place = match ran {
                Ran::Done { .. } => 0,
                Ran::Failed { .. } => 1,
                Ran::RolledBack { .. } => 2,
                Ran::Skipped => 3,
            };
            counts[place] += 1;
        }
        counts
    }

    /// The first error of the script, when one failed.
    #[must_use]
    pub fn first_error(&self) -> Option<&Document> {
        self.ran.iter().find_map(|ran| match ran {
            Ran::Failed { error, .. } => Some(error),
            _ => None,
        })
    }
}

/// A step of the transaction of a script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// It starts.
    Begin,
    /// Its changes are made.
    Commit,
    /// Its changes are taken back.
    Rollback,
}

/// The connection of a script : how a statement is sent on it.
pub trait Session: Send {
    /// Sends a statement and reads what it gives.
    fn run<'a>(&'a mut self, statement: &'a Statement) -> BoxFuture<'a, Outcome<Answer>>;

    /// A step of the transaction of the script, on a database which holds its statements of DDL in one.
    fn transaction(&mut self, _step: Step) -> BoxFuture<'_, Outcome<()>> {
        Box::pin(async {
            Err(Thrown::bad_request("This database commits each statement which makes a table by itself."))
        })
    }
}

/// Who is told of the statements of a script.
pub trait Listener: Send + Sync {
    /// A statement ran, or failed with this, and what it changed can be seen by everybody : the next one runs once this is
    /// done. (The ones of a transaction are told once it is committed.)
    fn ran<'a>(&'a self, statement: &'a Statement, failed: Option<&'a Document>) -> BoxFuture<'a, ()>;
}

/// The milliseconds since `started`, to the hundredth.
fn millis_since(started: Instant) -> f64 {
    (started.elapsed().as_secs_f64() * 100_000.0).round() / 100.0
}

/// What was thrown, as an error of an answer : its message first, then what the driver says of it. The stack of
/// this process is no business of the panel.
#[must_use]
pub fn error_of(thrown: Thrown) -> Document {
    match thrown {
        Thrown::Errors(errors) => {
            errors.into_iter().next().unwrap_or_else(|| doc! { "message": "The statement failed." })
        }
        Thrown::Exception(exception) => {
            let mut error = doc! { "message": exception.message };
            for (name, value) in exception.fields {
                if !error.contains_key(&name) && name != "stack" {
                    error.insert(name, value);
                }
            }
            error
        }
        Thrown::NotDone(what) => {
            doc! { "message": format!("This statement needs what this server does not do yet : {what}.") }
        }
    }
}

/// Runs the statements of a script on a session, one after the other.
///
/// Without a transaction a statement which fails is said, and the next ones run unless `stop_on_error` says not to.
/// In a transaction the first one which fails ends the script : the ones before it are taken back.
///
/// # Errors
///
/// When the transaction can not be started : nothing ran then.
pub async fn run_statements(
    session: &mut dyn Session,
    statements: &[Statement],
    options: RunOptions,
    listener: &dyn Listener,
) -> Outcome<Report> {
    let started = Instant::now();
    if options.atomic {
        session.transaction(Step::Begin).await?;
    }
    let mut ran: Vec<Ran> = Vec::with_capacity(statements.len());
    let mut failed = false;
    for statement in statements {
        if failed && (options.stop_on_error || options.atomic) {
            ran.push(Ran::Skipped);
            continue;
        }
        let at = Instant::now();
        match session.run(statement).await {
            Ok(answer) => {
                ran.push(Ran::Done { millis: millis_since(at), answer });
                if !options.atomic {
                    listener.ran(statement, None).await;
                }
            }
            Err(thrown) => {
                failed = true;
                let (millis, error) = (millis_since(at), error_of(thrown));
                if !options.atomic {
                    listener.ran(statement, Some(&error)).await;
                }
                ran.push(Ran::Failed { millis, error });
            }
        }
    }
    let mut transaction = None;
    if options.atomic {
        if failed {
            // What the rollback says is not what the person asked about : the statement which failed is.
            let _ = session.transaction(Step::Rollback).await;
            // (A `COMMIT` in the script ended the transaction before that : what was written until then stays.)
            let done =
                || statements.iter().zip(&ran).filter(|(_, ran)| matches!(ran, Ran::Done { .. })).map(|(sent, _)| sent);
            if done().any(crate::instance::statements::can_commit) {
                for statement in done() {
                    listener.ran(statement, None).await;
                }
            }
            for each in &mut ran {
                if let Ran::Done { millis, answer } = each {
                    *each = Ran::RolledBack { millis: *millis, answer: std::mem::take(answer) };
                }
            }
            transaction = Some(Transaction::RolledBack);
        } else {
            match session.transaction(Step::Commit).await {
                Ok(()) => {
                    transaction = Some(Transaction::Committed);
                    for statement in statements {
                        listener.ran(statement, None).await;
                    }
                }
                Err(thrown) => {
                    // (Nobody knows whether one was made whose connection broke.)
                    for statement in statements {
                        listener.ran(statement, None).await;
                    }
                    // A commit which fails takes everything back : the error is the one of the last statement.
                    for each in &mut ran {
                        if let Ran::Done { millis, answer } = each {
                            *each = Ran::RolledBack { millis: *millis, answer: std::mem::take(answer) };
                        }
                    }
                    if let Some(last) = ran.last_mut() {
                        *last = Ran::Failed { millis: 0.0, error: error_of(thrown) };
                    }
                    transaction = Some(Transaction::RolledBack);
                }
            }
        }
    }
    Ok(Report { ran, transaction, millis: millis_since(started) })
}

/// [`run_statements`] of a script nobody listens to.
#[cfg(test)]
pub(crate) async fn run_all(
    session: &mut dyn Session,
    statements: &[Statement],
    options: RunOptions,
) -> Outcome<Report> {
    struct Nobody;
    impl Listener for Nobody {
        fn ran<'a>(&'a self, _statement: &'a Statement, _failed: Option<&'a Document>) -> BoxFuture<'a, ()> {
            Box::pin(async {})
        }
    }
    run_statements(session, statements, options, &Nobody).await
}

#[cfg(test)]
mod tests {
    use parking_lot::Mutex;

    use super::*;

    /// What is told of the statements of a script : the text of each, with `!` before one which failed.
    #[derive(Default)]
    struct Heard(Mutex<Vec<String>>);

    impl Listener for Heard {
        fn ran<'a>(&'a self, statement: &'a Statement, failed: Option<&'a Document>) -> BoxFuture<'a, ()> {
            Box::pin(async move {
                let Statement::Sql(text) = statement else { return };
                self.0.lock().push(format!("{}{text}", if failed.is_some() { "!" } else { "" }));
            })
        }
    }

    /// A session which answers what it is told to : a statement `fail` fails, the others give their text as a row.
    #[derive(Default)]
    struct Told {
        sent: Vec<String>,
        transactions: bool,
        failing_commit: bool,
    }

    impl Session for Told {
        fn run<'a>(&'a mut self, statement: &'a Statement) -> BoxFuture<'a, Outcome<Answer>> {
            Box::pin(async move {
                let Statement::Sql(text) = statement else { return Err(Thrown::exception("no SQL")) };
                self.sent.push(text.clone());
                if text.starts_with("fail") {
                    let mut exception = crate::error::Exception::new(format!("{text} failed"));
                    exception.fields.insert("code", "42P01");
                    exception.fields.insert("stack", "secret");
                    return Err(Thrown::from(exception));
                }
                Ok(Answer::of_rows(vec![Bson::from(text.as_str())]))
            })
        }

        fn transaction(&mut self, step: Step) -> BoxFuture<'_, Outcome<()>> {
            Box::pin(async move {
                if !self.transactions {
                    return Err(Thrown::bad_request("no transactions"));
                }
                self.sent.push(format!("{step:?}"));
                if step == Step::Commit && self.failing_commit {
                    return Err(Thrown::exception("commit failed"));
                }
                Ok(())
            })
        }
    }

    fn sql(texts: &[&str]) -> Vec<Statement> {
        texts.iter().map(|text| Statement::Sql((*text).to_owned())).collect()
    }

    fn statuses(report: &Report) -> Vec<&'static str> {
        report
            .ran
            .iter()
            .map(|ran| match ran {
                Ran::Done { .. } => "done",
                Ran::Failed { .. } => "failed",
                Ran::RolledBack { .. } => "rolledBack",
                Ran::Skipped => "skipped",
            })
            .collect()
    }

    #[tokio::test]
    async fn every_statement_runs_and_one_which_fails_is_said() {
        let mut session = Told::default();
        let report = run_all(&mut session, &sql(&["a", "fail b", "c"]), RunOptions::default()).await.expect("a report");
        assert_eq!(statuses(&report), ["done", "failed", "done"]);
        assert_eq!(session.sent, ["a", "fail b", "c"]);
        assert_eq!(report.counts(), [2, 1, 0, 0]);
        assert_eq!(report.transaction, None);
        assert_eq!(report.first_error(), Some(&doc! { "message": "fail b failed", "code": "42P01" }), "no stack");
        let Ran::Done { answer, .. } = &report.ran[0] else { panic!("done") };
        assert_eq!(answer.rows, [Bson::from("a")]);
    }

    #[tokio::test]
    async fn the_statements_after_one_which_failed_are_not_run_when_asked() {
        let mut session = Told::default();
        let options = RunOptions { stop_on_error: true, atomic: false };
        let report = run_all(&mut session, &sql(&["a", "fail b", "c", "d"]), options).await.expect("a report");
        assert_eq!(statuses(&report), ["done", "failed", "skipped", "skipped"]);
        assert_eq!(session.sent, ["a", "fail b"]);
        assert_eq!(report.counts(), [1, 1, 0, 2]);
    }

    #[tokio::test]
    async fn whoever_listens_is_told_of_what_everybody_can_see() {
        let told = async |texts: &[&str], options: RunOptions, failing_commit: bool| {
            let heard = Heard::default();
            let mut session = Told { transactions: true, failing_commit, ..Told::default() };
            run_statements(&mut session, &sql(texts), options, &heard).await.expect("a report");
            heard.0.into_inner()
        };
        let (each, stop) = (RunOptions::default(), RunOptions { stop_on_error: true, atomic: false });
        let atomic = RunOptions { stop_on_error: false, atomic: true };
        assert_eq!(told(&["a", "fail b", "c"], each, false).await, ["a", "!fail b", "c"]);
        assert_eq!(
            told(&["a", "fail b", "c"], stop, false).await,
            ["a", "!fail b"],
            "what did not run changed nothing"
        );
        assert_eq!(told(&["a", "b"], atomic, false).await, ["a", "b"]);
        assert!(told(&["a", "fail b"], atomic, false).await.is_empty(), "it was taken back");
        assert_eq!(
            told(&["a", "commit", "c", "fail b", "d"], atomic, false).await,
            ["a", "commit", "c"],
            "the script ended the transaction itself"
        );
        assert_eq!(told(&["a", "b"], atomic, true).await, ["a", "b"], "nobody knows what a broken commit did");

        /// A session which notes what was told by the time its next statement is sent.
        struct Behind<'a>(&'a Heard, Vec<usize>);
        impl Session for Behind<'_> {
            fn run<'a>(&'a mut self, _statement: &'a Statement) -> BoxFuture<'a, Outcome<Answer>> {
                Box::pin(async move {
                    self.1.push(self.0.0.lock().len());
                    Ok(Answer::default())
                })
            }

            fn transaction(&mut self, _step: Step) -> BoxFuture<'_, Outcome<()>> {
                Box::pin(async { Ok(()) })
            }
        }
        for (options, wanted) in [(each, [0, 1, 2]), (atomic, [0, 0, 0])] {
            let heard = Heard::default();
            let mut session = Behind(&heard, Vec::new());
            run_statements(&mut session, &sql(&["a", "b", "c"]), options, &heard).await.expect("a report");
            assert_eq!(session.1, wanted, "{options:?}");
        }
    }

    #[tokio::test]
    async fn a_transaction_makes_every_change_or_none() {
        let atomic = RunOptions { stop_on_error: false, atomic: true };
        let mut session = Told { transactions: true, ..Told::default() };
        let report = run_all(&mut session, &sql(&["a", "b"]), atomic).await.expect("a report");
        assert_eq!(statuses(&report), ["done", "done"]);
        assert_eq!(report.transaction, Some(Transaction::Committed));
        assert_eq!(session.sent, ["Begin", "a", "b", "Commit"]);

        let mut session = Told { transactions: true, ..Told::default() };
        let report = run_all(&mut session, &sql(&["a", "fail b", "c"]), atomic).await.expect("a report");
        assert_eq!(statuses(&report), ["rolledBack", "failed", "skipped"]);
        assert_eq!(report.transaction, Some(Transaction::RolledBack));
        assert_eq!(session.sent, ["Begin", "a", "fail b", "Rollback"]);

        let mut session = Told { transactions: true, failing_commit: true, ..Told::default() };
        let report = run_all(&mut session, &sql(&["a", "b"]), atomic).await.expect("a report");
        assert_eq!(statuses(&report), ["rolledBack", "failed"]);
        assert_eq!(report.first_error().and_then(|error| error.get_str("message").ok()), Some("commit failed"));

        // A database without transactions of DDL says so before anything runs.
        let mut session = Told::default();
        assert!(run_all(&mut session, &sql(&["a"]), atomic).await.is_err());
        assert!(session.sent.is_empty());
    }

    #[test]
    fn an_answer_keeps_its_first_rows_and_counts_them_all() {
        let answer = Answer::of_rows((0..250).map(Bson::from).collect());
        assert_eq!(answer.rows.len(), MOST_ROWS);
        assert_eq!(answer.row_count, 250);
        assert_eq!(
            error_of(Thrown::Errors(vec![doc! { "message": "m", "code": 400 }])),
            doc! { "message": "m", "code": 400 }
        );
        assert_eq!(error_of(Thrown::Errors(Vec::new())).get_str("message").ok(), Some("The statement failed."));
        assert!(error_of(Thrown::NotDone("x")).get_str("message").is_ok_and(|message| message.ends_with("x.")));
    }
}

/// What every engine is checked with on a server of its kind (the tests `on_a_server_…` of each engine) : the
/// tables of two designs made by their script, rows which keep and break their keys, and a script which fails in its
/// middle.
#[cfg(test)]
pub(crate) mod live {
    use am_ddl::Kind;
    use bson::{Document, doc};

    use super::{Ran, RunOptions, Session, Statement, run_all};

    /// Customers, and their orders with a key to them : what a person designs most, with what each kind offers.
    pub(crate) fn designs(kind: Kind) -> [Document; 2] {
        let name = |name: &str| name.to_owned();
        let schema = kind.default_schema();
        let (id, text, when, now, decimal, long_text) = match kind {
            Kind::MySql | Kind::MariaDb => (
                doc! { "type": "BIGINT", "unsigned": true },
                "VARCHAR",
                "DATETIME",
                "CURRENT_TIMESTAMP",
                "DECIMAL",
                "TEXT",
            ),
            Kind::PostgreSql => (doc! { "type": "bigint" }, "varchar", "timestamptz", "now()", "numeric", "text"),
            Kind::MongoDb => (doc! { "type": "objectId" }, "string", "date", "", "decimal", "string"),
        };
        let key = |column: &str| {
            let mut made = id.clone();
            made.extend(doc! { "name": name(column), "primaryKey": true, "autoIncrement": true, "nullable": false });
            made
        };
        let mut customers = doc! {
            "name": name("customers"),
            "comment": "The customers of the shop",
            "ifNotExists": true,
            "columns": [
                key("id"),
                { "name": name("email"), "type": text, "length": 255, "nullable": false, "unique": true, "comment": "Where mail goes" },
                { "name": name("name"), "type": text, "length": 100, "nullable": false },
                { "name": name("created_at"), "type": when, "nullable": false, "default": { "kind": "expression", "value": now } },
            ],
        };
        let mut reference = id.clone();
        reference.extend(doc! { "name": name("customer_id"), "nullable": false });
        let status = if kind.is_mysql() {
            doc! { "name": name("status"), "type": "ENUM", "values": ["new", "paid"], "nullable": false, "default": { "kind": "value", "value": "new" } }
        } else {
            doc! { "name": name("status"), "type": text, "length": 20, "nullable": false, "default": { "kind": "value", "value": "new" }, "check": format!("{} IN ('new', 'paid')", name("status")) }
        };
        let mut note = doc! { "type": long_text };
        note.extend(doc! { "name": name("note"), "comment": "Free text" });
        let twice = doc! { "name": name("twice"), "type": decimal, "precision": 14, "scale": 2, "computed": { "expression": format!("{} * 2", name("total")), "stored": true } };
        let mut orders = doc! {
            "name": name("orders"),
            "ifNotExists": true,
            "columns": [
                key("id"),
                reference,
                status,
                { "name": name("total"), "type": decimal, "precision": 12, "scale": 2, "nullable": false, "default": { "kind": "value", "value": "0" } },
                note,
                twice,
                { "name": name("ordered_at"), "type": when, "nullable": false, "default": { "kind": "expression", "value": now } },
            ],
            "indexes": [{ "columns": [{ "name": name("customer_id") }, { "name": name("ordered_at"), "order": "DESC" }] }],
            "foreignKeys": [{ "columns": [name("customer_id")], "refTable": name("customers"), "refColumns": [name("id")], "onDelete": "CASCADE" }],
            "checks": [{ "expression": format!("{} >= 0", name("total")) }],
        };
        if let Some(schema) = schema {
            customers.insert("schema", schema);
            orders.insert("schema", schema);
        }
        [customers, orders]
    }

    /// What became of each statement, in words.
    fn statuses(ran: &[Ran]) -> Vec<&'static str> {
        ran.iter()
            .map(|ran| match ran {
                Ran::Done { .. } => "done",
                Ran::Failed { .. } => "failed",
                Ran::RolledBack { .. } => "rolledBack",
                Ran::Skipped => "skipped",
            })
            .collect()
    }

    pub(crate) fn sql(kind: Kind, script: &str) -> Vec<Statement> {
        am_ddl::script::split(kind, script).into_iter().map(|statement| Statement::Sql(statement.text)).collect()
    }

    /// The tables of the designs are made by their scripts, they keep their keys, their defaults and their checks, and
    /// a script which fails in its middle says so, and runs on or stops as it is asked.
    pub(crate) async fn makes_tables(session: &mut dyn Session, kind: Kind) {
        let [customers, orders] = designs(kind);
        let mut script = String::new();
        for design in [&customers, &orders] {
            let made = am_ddl::table(kind, design);
            assert!(!am_ddl::has_errors(&made.issues), "{kind:?} : {:?}", made.issues);
            script.push_str(&made.script);
            script.push('\n');
        }
        let statements = sql(kind, &script);
        let report = run_all(session, &statements, RunOptions::default()).await.expect("a report");
        let failed: Vec<&Ran> = report.ran.iter().filter(|ran| !matches!(ran, Ran::Done { .. })).collect();
        assert!(failed.is_empty(), "{kind:?} : the designs did not make their tables : {failed:?}\n{script}");

        let separator = ";\n";
        let rows = [
            "INSERT INTO customers (email, name) VALUES ('ann@shop.test', 'Ann')",
            "INSERT INTO orders (customer_id, total, note) VALUES (1, 12.5, 'first')",
            // No customer 999 : the foreign key refuses it.
            "INSERT INTO orders (customer_id, total) VALUES (999, 1)",
            // The email is unique.
            "INSERT INTO customers (email, name) VALUES ('ann@shop.test', 'Ann again')",
            // A total below 0 fails its check.
            "INSERT INTO orders (customer_id, total) VALUES (1, -5)",
            "SELECT status, total, twice FROM orders",
        ];
        let report =
            run_all(session, &sql(kind, &rows.join(separator)), RunOptions::default()).await.expect("a report");
        assert_eq!(
            statuses(&report.ran),
            ["done", "done", "failed", "failed", "failed", "done"],
            "{kind:?} : {:?}",
            report.ran
        );
        let Ran::Done { answer, .. } = &report.ran[5] else { panic!("the rows") };
        assert_eq!(answer.row_count, 1, "{kind:?}");
        let row = answer.rows[0].as_document().expect("a row");
        let value = |wanted: &str| {
            row.iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(wanted))
                .map(|(_, value)| am_value::js::value::to_text(value))
        };
        assert_eq!(value("status").as_deref(), Some("new"), "{kind:?} : the default of status : {row}");
        assert!(value("twice").is_some_and(|twice| twice.starts_with("25")), "{kind:?} : the computed column : {row}");
        let Ran::Failed { error, .. } = &report.ran[2] else { panic!("failed") };
        assert!(error.get_str("message").is_ok_and(|message| !message.is_empty()), "{kind:?} : {error}");

        // A failure in the middle : the next statement runs, or is not run when asked.
        let middle = [
            "SELECT COUNT(*) AS n FROM customers",
            "SELECT nope FROM nothing_here",
            "SELECT COUNT(*) AS n FROM orders",
        ]
        .join(separator);
        let report = run_all(session, &sql(kind, &middle), RunOptions::default()).await.expect("a report");
        assert_eq!(statuses(&report.ran), ["done", "failed", "done"], "{kind:?}");
        let stop = RunOptions { stop_on_error: true, atomic: false };
        let report = run_all(session, &sql(kind, &middle), stop).await.expect("a report");
        assert_eq!(statuses(&report.ran), ["done", "failed", "skipped"], "{kind:?}");

        // The same designs again : IF NOT EXISTS makes nothing, and fails nothing.
        let again = am_ddl::table(kind, &customers).script;
        let report = run_all(session, &sql(kind, &again), RunOptions::default()).await.expect("a report");
        assert!(report.ran.iter().all(|ran| matches!(ran, Ran::Done { .. })), "{kind:?} : {:?}", report.ran);

        // The example the editor of scripts offers runs as it is, once the tables of its names are gone.
        let gone = ["DROP TABLE orders", "DROP TABLE customers"].join(separator);
        let report = run_all(session, &sql(kind, &gone), RunOptions::default()).await.expect("a report");
        assert_eq!(statuses(&report.ran), ["done", "done"], "{kind:?} : {:?}", report.ran);
        let example = sql(kind, am_ddl::examples::of(kind));
        let report = run_all(session, &example, RunOptions::default()).await.expect("a report");
        assert!(
            report.ran.iter().all(|ran| matches!(ran, Ran::Done { .. })),
            "{kind:?} : the example : {:?}",
            report.ran
        );
    }

    /// A table of one column of every type of the list of the kind, each with what the panel gives a type when it is
    /// chosen (a length of 255, the smallest dimensions, two values) : the server takes every one, but the types of
    /// versions which may be newer than the server's (`since`), which are said.
    pub(crate) async fn every_type(session: &mut dyn Session, kind: Kind) -> Vec<String> {
        use am_ddl::types::Params;

        let mut refused = Vec::new();
        let mut newer = Vec::new();
        for (number, data_type) in am_ddl::types::of(kind).iter().enumerate() {
            let mut column = doc! { "name": "c", "type": data_type.name };
            match data_type.params {
                Params::Length { bounds, required: true } => {
                    column.insert("length", bounds.max.min(255));
                }
                Params::Precision { bounds, required: true } => {
                    column.insert("precision", bounds.min);
                }
                Params::Values { .. } => {
                    column.insert("values", ["a", "b"]);
                }
                _ => {}
            }
            let name = format!("every_type_{number}");
            let made = am_ddl::table(kind, &doc! { "name": &name, "columns": [column] });
            assert!(!am_ddl::has_errors(&made.issues), "{kind:?} {} : {:?}", data_type.name, made.issues);
            let report = run_all(session, &sql(kind, &made.script), RunOptions::default()).await.expect("a report");
            if let Some(error) = report.first_error() {
                let said = format!("{} : {}", data_type.name, error.get_str("message").unwrap_or_default());
                if data_type.since.is_some() {
                    newer.push(said);
                } else {
                    refused.push(said);
                }
                continue;
            }
            let gone = format!("DROP TABLE {}", am_ddl::names::quote(kind, &name));
            let report = run_all(session, &sql(kind, &gone), RunOptions::default()).await.expect("a report");
            assert_eq!(report.first_error(), None, "{kind:?}");
        }
        assert!(refused.is_empty(), "{kind:?} refuses types of its list : {refused:#?}");
        newer
    }

    /// The design of a table read back from the catalog : `ask` runs a statement of the catalog the way the
    /// server runs one, and gives its rows.
    pub(crate) async fn read_back(
        kind: Kind,
        database: &str,
        table: &str,
        ask: &impl AsyncFn(String) -> Vec<Document>,
    ) -> am_ddl::existing::Read {
        let owner = match kind {
            Kind::PostgreSql => kind.default_schema().unwrap_or_default().to_owned(),
            _ => database.to_owned(),
        };
        let mut rows = am_ddl::existing::Rows::new();
        for query in am_ddl::existing::queries(kind, &owner, table) {
            rows.insert(query.name.to_owned(), ask(query.sql).await);
        }
        am_ddl::existing::design_of(kind, &owner, table, &rows)
    }

    fn column<'a>(design: &'a Document, name: &str) -> &'a Document {
        design
            .get_array("columns")
            .expect("columns")
            .iter()
            .filter_map(bson::Bson::as_document)
            .find(|column| column.get_str("name").ok().is_some_and(|known| known.eq_ignore_ascii_case(name)))
            .unwrap_or_else(|| panic!("no column {name} in {design}"))
    }

    fn column_mut<'a>(design: &'a mut Document, name: &str) -> &'a mut Document {
        design
            .get_array_mut("columns")
            .expect("columns")
            .iter_mut()
            .filter_map(bson::Bson::as_document_mut)
            .find(|column| column.get_str("name").ok().is_some_and(|known| known.eq_ignore_ascii_case(name)))
            .unwrap_or_else(|| panic!("no column {name}"))
    }

    /// A table there is is read back as the designer edits it, changes nothing when its design does not change, and
    /// becomes what a new design says : a table and a column renamed, a number widened, a column which can not be
    /// NULL added with its default, its index, foreign key and check made again, its comment changed. Its rows stay.
    pub(crate) async fn edits_tables(
        session: &mut dyn Session,
        kind: Kind,
        database: &str,
        ask: impl AsyncFn(String) -> Vec<Document>,
    ) {
        let name = |name: &str| name.to_owned();
        let [customers, orders] = designs(kind);
        let mut script = String::new();
        for design in [&customers, &orders] {
            script.push_str(&am_ddl::table(kind, design).script);
            script.push('\n');
        }
        let report = run_all(session, &sql(kind, &script), RunOptions::default()).await.expect("a report");
        assert_eq!(report.first_error(), None, "{kind:?} : {script}");
        let separator = ";\n";
        let filled = [
            "INSERT INTO customers (email, name) VALUES ('ann@shop.test', 'Ann')",
            "INSERT INTO orders (customer_id, total, note) VALUES (1, 12.5, 'first')",
        ]
        .join(separator);
        let report = run_all(session, &sql(kind, &filled), RunOptions::default()).await.expect("a report");
        assert_eq!(report.first_error(), None, "{kind:?}");

        let read = read_back(kind, database, &name("orders"), &ask).await;
        assert!(read.found, "{kind:?}");
        let notes = read.notes.join("\n");
        let old = read.design;
        let (table, mut issues) = am_ddl::design::read(kind, &old);
        issues.extend(am_ddl::design::check(kind, &table));
        assert!(!am_ddl::has_errors(&issues), "{kind:?} : {issues:?}\n{old}");
        assert_eq!(table.columns.len(), 7, "{kind:?} : {old}");
        assert!(table.columns[0].primary_key && table.columns[0].auto_increment, "{kind:?} : {old}");
        assert_eq!(table.foreign_keys.len(), 1, "{kind:?} : {old}");
        assert_eq!(table.foreign_keys[0].on_delete.as_deref(), Some("CASCADE"), "{kind:?}");
        // The check of the table, and the one of `status` where it is no ENUM.
        assert_eq!(table.checks.len(), if kind.is_mysql() { 1 } else { 2 }, "{kind:?} : {old}");
        assert!(table.indexes.iter().any(|index| index.columns.len() == 2), "{kind:?} : {notes}\n{old}");
        let total = column(&old, "total");
        assert_eq!(total.get_i64("precision").ok(), Some(12), "{kind:?} : {total}");
        assert_eq!(
            column(&old, "status").get_document("default").ok().and_then(|default| default.get_str("value").ok()),
            Some("new"),
            "{kind:?}"
        );
        // The design as it is read holds no error, and changes nothing (a design with an error makes no statements
        // either).
        let same = am_ddl::alter::table(kind, &old, &old, database);
        assert!(!am_ddl::has_errors(&same.generated.issues), "{kind:?} : {:?}\n{old}", same.generated.issues);
        assert!(same.generated.statements.is_empty(), "{kind:?} : {:?}\n{old}", same.generated.statements);
        assert!(same.changes.is_empty(), "{kind:?} : {:?}", same.changes);
        let read_customers = read_back(kind, database, &name("customers"), &ask).await;
        let unchanged = am_ddl::alter::table(kind, &read_customers.design, &read_customers.design, database);
        assert!(!am_ddl::has_errors(&unchanged.generated.issues), "{kind:?} : {:?}", unchanged.generated.issues);
        assert!(unchanged.generated.statements.is_empty(), "{kind:?} : {:?}", unchanged.generated.statements);
        assert_eq!(column(&read_customers.design, "email").get_bool("unique").ok(), Some(true), "{kind:?}");

        let mut new = old.clone();
        new.insert("name", name("purchases"));
        new.insert("comment", "What was bought");
        column_mut(&mut new, "note").insert("name", name("remark"));
        column_mut(&mut new, "total").insert("precision", 14);
        let discount = doc! {
            "name": name("discount"), "type": column(&old, "total").get_str("type").unwrap_or_default(), "precision": 5, "scale": 2,
            "nullable": false, "default": { "kind": "value", "value": "0" },
        };
        new.get_array_mut("columns").expect("columns").push(bson::Bson::Document(discount));
        new.insert(
            "indexes",
            vec![doc! { "name": name("ix_purchases_status"), "columns": [{ "name": name("status"), "order": "ASC" }] }],
        );
        if let Ok(keys) = new.get_array_mut("foreignKeys")
            && let Some(key) = keys.get_mut(0).and_then(bson::Bson::as_document_mut)
        {
            key.insert("onDelete", "NO ACTION");
        }
        let expression = format!("{} >= 0 AND {} >= 0", name("total"), name("discount"));
        // The check of the table : the one of `status` lists its values (`IN`).
        let of_the_table = |check: &&mut Document| {
            check
                .get_str("expression")
                .is_ok_and(|text| text.to_lowercase().contains("total") && !text.to_lowercase().contains(" in "))
        };
        if let Ok(checks) = new.get_array_mut("checks")
            && let Some(check) = checks.iter_mut().filter_map(bson::Bson::as_document_mut).find(of_the_table)
        {
            check.insert("expression", &expression);
        }
        let altered = am_ddl::alter::table(kind, &old, &new, database);
        assert!(!am_ddl::has_errors(&altered.generated.issues), "{kind:?} : {:?}", altered.generated.issues);
        let statements: Vec<Statement> = altered.generated.statements.iter().cloned().map(Statement::Sql).collect();
        let options = RunOptions { stop_on_error: true, atomic: kind.transactional_ddl() };
        let report = run_all(session, &statements, options).await.expect("a report");
        assert_eq!(report.first_error(), None, "{kind:?} :\n{}", altered.generated.script);

        let read = read_back(kind, database, &name("purchases"), &ask).await;
        assert!(read.found, "{kind:?}");
        let now = read.design;
        assert_eq!(now.get_str("comment").ok(), Some("What was bought"), "{kind:?}");
        assert_eq!(column(&now, "remark").get_str("comment").ok(), Some("Free text"), "{kind:?} : {now}");
        assert_eq!(column(&now, "total").get_i64("precision").ok(), Some(14), "{kind:?}");
        let discount = column(&now, "discount");
        assert_eq!(discount.get_bool("nullable").ok(), Some(false), "{kind:?} : {discount}");
        let names: Vec<String> = now
            .get_array("indexes")
            .expect("indexes")
            .iter()
            .filter_map(|index| index.as_document()?.get_str("name").ok().map(str::to_owned))
            .collect();
        assert!(names.iter().any(|known| known.eq_ignore_ascii_case("ix_purchases_status")), "{kind:?} : {names:?}");
        let key = now.get_array("foreignKeys").expect("keys")[0].as_document().cloned().expect("a key");
        assert_eq!(key.get_str("onDelete").ok(), Some("NO ACTION"), "{kind:?} : {key}");
        assert!(
            now.get_array("checks").expect("checks").iter().any(|check| check
                .as_document()
                .and_then(|check| check.get_str("expression").ok())
                .is_some_and(|text| text.to_lowercase().contains("discount"))),
            "{kind:?} : {now}"
        );
        // What was read back is the new design : nothing is left to change. The key made again has no index of the
        // table to use any more : MySQL and MariaDB made one, of the name of the key, and the table opens with both.
        let again = am_ddl::alter::table(kind, &now, &now, database);
        assert!(!am_ddl::has_errors(&again.generated.issues), "{kind:?} : {:?}\n{now}", again.generated.issues);
        assert!(again.generated.statements.is_empty(), "{kind:?} : {:?}", again.generated.statements);
        if kind.is_mysql() {
            let key = key.get_str("name").unwrap_or_default();
            assert!(names.iter().any(|index| index.eq_ignore_ascii_case(key)), "{kind:?} : {key} in {names:?}");
        }
        let counted = format!("SELECT COUNT(*) AS n FROM {}", am_ddl::names::quote(kind, &name("purchases")));
        let report = run_all(session, &sql(kind, &counted), RunOptions::default()).await.expect("a report");
        let Some(Ran::Done { answer, .. }) = report.ran.first() else { panic!("{kind:?} : {:?}", report.ran) };
        let count = answer.rows[0].as_document().and_then(|row| row.values().next()).map(am_value::js::value::to_text);
        assert_eq!(count.as_deref(), Some("1"), "{kind:?} : the row stays");

        for table in [name("purchases"), name("customers")] {
            let gone = am_ddl::alter::drop_table(kind, kind.default_schema(), &table, false, false);
            let statements: Vec<Statement> = gone.statements.into_iter().map(Statement::Sql).collect();
            let report = run_all(session, &statements, RunOptions::default()).await.expect("a report");
            assert_eq!(report.first_error(), None, "{kind:?}");
        }
        assert!(!read_back(kind, database, &name("purchases"), &ask).await.found, "{kind:?}");
    }

    /// Tables written by hand, whose indexes have the names of their constraints, open in the designer as they are : no
    /// error, nothing to change while nothing is changed, and a key changed then is made again. MySQL and MariaDB give
    /// the index they make for a key the name of the key (a table the designer made has both), and MariaDB names a
    /// check of a column and an index without a name after the column; PostgreSQL takes an index named as a key or a
    /// check, and SET NULL on a column which can not be NULL.
    pub(crate) async fn opens_tables_whose_indexes_have_the_names_of_constraints(
        session: &mut dyn Session,
        kind: Kind,
        database: &str,
        ask: &impl AsyncFn(String) -> Vec<Document>,
    ) {
        let name = |name: &str| name.to_owned();
        let made: Vec<String> = match kind {
            Kind::MySql | Kind::MariaDb => {
                // MySQL keeps the names of the keys apart from the names of the checks, MariaDB does not.
                let check = if kind == Kind::MySql {
                    ",\n  CONSTRAINT fk_named_children_parent_id CHECK (parent_id > 0)"
                } else {
                    ""
                };
                vec![
                    "CREATE TABLE named_parents (id BIGINT NOT NULL AUTO_INCREMENT, PRIMARY KEY (id))".to_owned(),
                    format!(
                        "CREATE TABLE named_children (\n  id BIGINT NOT NULL AUTO_INCREMENT,\n  parent_id BIGINT NOT NULL,\n  \
                         status VARCHAR(10) NOT NULL CHECK (status IN ('new', 'paid')),\n  PRIMARY KEY (id),\n  INDEX (status),\n  \
                         CONSTRAINT fk_named_children_parent_id FOREIGN KEY (parent_id) REFERENCES named_parents (id) ON DELETE CASCADE{check}\n)"
                    ),
                ]
            }
            Kind::PostgreSql => vec![
                "CREATE TABLE named_parents (id bigint PRIMARY KEY)".to_owned(),
                "CREATE TABLE named_children (\n  id bigint PRIMARY KEY,\n  parent_id bigint NOT NULL,\n  other_id bigint,\n  \
                 qty integer NOT NULL,\n  \
                 CONSTRAINT fk_named_children_parent_id FOREIGN KEY (parent_id) REFERENCES named_parents (id) ON DELETE SET NULL,\n  \
                 CONSTRAINT ck_named_children_qty CHECK (qty >= 0),\n  \
                 CONSTRAINT fk_named_children_other_id FOREIGN KEY (other_id) REFERENCES named_parents (id)\n)"
                    .to_owned(),
                "CREATE INDEX fk_named_children_parent_id ON named_children (parent_id)".to_owned(),
                "CREATE INDEX ck_named_children_qty ON named_children (qty)".to_owned(),
                "CREATE UNIQUE INDEX fk_named_children_other_id ON named_children (other_id, qty)".to_owned(),
            ],
            Kind::MongoDb => return,
        };
        let statements: Vec<Statement> = made.iter().cloned().map(Statement::Sql).collect();
        let report = run_all(session, &statements, RunOptions::default()).await.expect("a report");
        assert_eq!(report.first_error(), None, "{kind:?} : {made:#?}");

        let opened = async |table: &str| {
            let read = read_back(kind, database, table, ask).await;
            assert!(read.found, "{kind:?} : {table}");
            let (designed, mut issues) = am_ddl::design::read(kind, &read.design);
            issues.extend(am_ddl::design::check(kind, &designed));
            assert!(!am_ddl::has_errors(&issues), "{kind:?} : {issues:?}\n{}", read.design);
            let same = am_ddl::alter::table(kind, &read.design, &read.design, database);
            assert!(!am_ddl::has_errors(&same.generated.issues), "{kind:?} : {:?}", same.generated.issues);
            assert!(same.generated.statements.is_empty(), "{kind:?} : {:?}", same.generated.statements);
            (read.design, designed, issues)
        };
        let (old, table, issues) = opened(&name("named_children")).await;
        // The names the test is about are the ones read back : else it proves nothing.
        let indexed =
            |wanted: &str| table.indexes.iter().any(|index| index.name.as_deref() == Some(name(wanted).as_str()));
        let keyed =
            |wanted: &str| table.foreign_keys.iter().any(|key| key.name.as_deref() == Some(name(wanted).as_str()));
        let checked =
            |wanted: &str| table.checks.iter().any(|check| check.name.as_deref() == Some(name(wanted).as_str()));
        assert!(indexed("fk_named_children_parent_id") && keyed("fk_named_children_parent_id"), "{kind:?} : {old}");
        match kind {
            Kind::MySql => assert!(checked("fk_named_children_parent_id"), "{old}"),
            Kind::MariaDb => assert!(indexed("status") && checked("status"), "{old}"),
            _ => {
                assert!(indexed("ck_named_children_qty") && checked("ck_named_children_qty"), "{kind:?} : {old}");
                assert!(indexed("fk_named_children_other_id") && keyed("fk_named_children_other_id"), "{kind:?}");
            }
        }
        let set_null = matches!(kind, Kind::PostgreSql);
        let warned = issues.iter().any(|issue| issue.path.ends_with(".onDelete") && !issue.is_error());
        assert_eq!(warned, set_null, "{kind:?} : {issues:?}");
        opened(&name("named_parents")).await;

        // The key changed is made again under its name, next to the index of its name.
        let mut new = old.clone();
        if let Ok(keys) = new.get_array_mut("foreignKeys") {
            for key in keys.iter_mut().filter_map(bson::Bson::as_document_mut) {
                if key.get_str("name").ok() == Some(name("fk_named_children_parent_id").as_str()) {
                    key.insert("onDelete", "NO ACTION");
                }
            }
        }
        let altered = am_ddl::alter::table(kind, &old, &new, database);
        assert!(!am_ddl::has_errors(&altered.generated.issues), "{kind:?} : {:?}", altered.generated.issues);
        assert!(!altered.generated.statements.is_empty(), "{kind:?}");
        let statements: Vec<Statement> = altered.generated.statements.iter().cloned().map(Statement::Sql).collect();
        let options = RunOptions { stop_on_error: true, atomic: kind.transactional_ddl() };
        let report = run_all(session, &statements, options).await.expect("a report");
        assert_eq!(report.first_error(), None, "{kind:?} :\n{}", altered.generated.script);
        let (now, _, _) = opened(&name("named_children")).await;
        let key = now
            .get_array("foreignKeys")
            .expect("keys")
            .iter()
            .filter_map(bson::Bson::as_document)
            .find(|key| key.get_str("name").ok() == Some(name("fk_named_children_parent_id").as_str()))
            .cloned()
            .unwrap_or_else(|| panic!("{kind:?} : the key is there : {now}"));
        assert_eq!(key.get_str("onDelete").ok(), Some("NO ACTION"), "{kind:?} : {key}");

        for table in [name("named_children"), name("named_parents")] {
            let gone = am_ddl::alter::drop_table(kind, kind.default_schema(), &table, false, false);
            let statements: Vec<Statement> = gone.statements.into_iter().map(Statement::Sql).collect();
            let report = run_all(session, &statements, RunOptions::default()).await.expect("a report");
            assert_eq!(report.first_error(), None, "{kind:?}");
        }
    }

    /// In one transaction a script makes all of its tables or none (PostgreSQL).
    pub(crate) async fn all_or_nothing(session: &mut dyn Session, kind: Kind, exists: &str) {
        let atomic = RunOptions { stop_on_error: false, atomic: true };
        let separator = ";\n";
        let script = [
            "CREATE TABLE made_then_taken_back (x int)",
            "CREATE TABLE broken (x no_such_type)",
            "CREATE TABLE never_made (x int)",
        ]
        .join(separator);
        let report = run_all(session, &sql(kind, &script), atomic).await.expect("a report");
        assert_eq!(statuses(&report.ran), ["rolledBack", "failed", "skipped"], "{kind:?} : {:?}", report.ran);
        assert_eq!(report.transaction, Some(super::Transaction::RolledBack));
        let report = run_all(session, &sql(kind, exists), RunOptions::default()).await.expect("a report");
        let Some(Ran::Done { answer, .. }) = report.ran.first() else { panic!("{kind:?} : {:?}", report.ran) };
        let found = answer.rows[0].as_document().and_then(|row| row.values().next()).cloned();
        assert!(matches!(found, Some(bson::Bson::Null)), "{kind:?} : the table taken back is not there : {found:?}");
        let report = run_all(session, &sql(kind, "CREATE TABLE kept_one (x int)"), atomic).await.expect("a report");
        assert_eq!(statuses(&report.ran), ["done"]);
        assert_eq!(report.transaction, Some(super::Transaction::Committed));
    }
}
