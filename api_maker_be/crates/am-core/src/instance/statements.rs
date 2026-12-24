//! Statements and commands somebody wrote themself, which a database runs as they are (`executeQuery`, a script of the admin
//! panel, an import) : which kept answers are old once they ran ([`ran`]), and what an answer is made of which is made with
//! one ([`begins`]).
//!
//! What a statement does is read from its text ([`crate::links::sql`], [`crate::links::commands`]). An account which keeps
//! nothing has no work with its statements.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use am_ddl::Kind;
use am_value::js::value::as_number;
use bson::{Bson, Document};
use futures_util::future::BoxFuture;
use parking_lot::Mutex;

use super::written::{self, Known};
use crate::app::App;
use crate::cache::{self, MadeOf};
use crate::engine::script::{Listener, Statement};
use crate::error::Thrown;
use crate::links::NOWHERE;
use crate::links::sql::{self, Does};
use crate::request::{AmData, Common};

/// How many tables a statement reads which are noted one by one with its answer. One which reads more is taken to read any.
const MOST_TABLES: usize = 200;

/// A statement, as a database is sent it.
#[derive(Debug, Clone, Copy)]
enum Sent<'a> {
    Text(&'a str),
    Command(&'a Document),
}

impl<'a> Sent<'a> {
    /// `None` for what is no statement : nothing is sent then.
    fn of(kind: Kind, query: &'a Bson) -> Option<Self> {
        match query {
            Bson::Document(command) if kind == Kind::MongoDb => Some(Self::Command(command)),
            // `{ text, values }`, as the driver of PostgreSQL takes it.
            Bson::Document(statement) if kind == Kind::PostgreSql => statement.get_str("text").ok().map(Self::Text),
            Bson::String(text) if kind != Kind::MongoDb => Some(Self::Text(text)),
            _ => None,
        }
    }

    fn read(self, app: &App, kind: Kind) -> Arc<Known> {
        match self {
            Self::Text(text) => app.written.read(kind, text),
            Self::Command(command) => Known::of(crate::links::commands::read(command)),
        }
    }

    fn has(self, word: &str) -> bool {
        matches!(self, Self::Text(text) if has_word(text.as_bytes(), word.as_bytes()))
    }

    /// Whether its connection can be in another database afterwards (`USE two`) : where a later statement runs is to be known,
    /// whether anything is kept now or not.
    fn can_go(self, kind: Kind) -> bool {
        kind.is_mysql() && self.has("use")
    }

    /// Whether a transaction somebody wrote themself can be open after it.
    fn can_begin(self) -> bool {
        ["begin", "start", "autocommit"].iter().any(|word| self.has(word))
    }
}

/// Whether a transaction can end with a statement, whoever began it.
pub(crate) fn can_commit(statement: &Statement) -> bool {
    matches!(statement, Statement::Sql(text) if Sent::Text(text).has("commit") || Sent::Text(text).has("end"))
}

/// Whether a word is in a text, in small letters or in others. (It is given in small ones, and has three at least.)
pub(crate) fn has_word(text: &[u8], word: &[u8]) -> bool {
    let begins = |letters: [u8; 3]| (letters[0] == word[0]) & (letters[1] == word[1]) & (letters[2] == word[2]);
    is_anywhere(text, begins, |at| is_word_at(text, at, word))
}

/// Whether a word stands alone at a place of a text, in small letters or in others.
pub(crate) fn is_word_at(text: &[u8], at: usize, word: &[u8]) -> bool {
    let is_letter = |at: usize| text.get(at).is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_');
    text.get(at..at + word.len()).is_some_and(|found| found.eq_ignore_ascii_case(word))
        && !is_letter(at + word.len())
        && (at == 0 || !is_letter(at - 1))
}

/// Whether something is anywhere in a text. `can_be` says of three letters, which it is given as small ones, whether it can begin
/// with them. `is_there` looks at such a place.
pub(crate) fn is_anywhere(text: &[u8], can_be: impl Fn([u8; 3]) -> bool, is_there: impl Fn(usize) -> bool) -> bool {
    /// Most texts have nothing of what is looked for : so many places are looked at together.
    const TOGETHER: usize = 32;
    (0..text.len()).step_by(TOGETHER).any(|from| {
        let rest = &text[from..];
        let mut last;
        let letters: &[u8; TOGETHER + 2] = if let Some(letters) = rest.first_chunk() {
            letters
        } else {
            last = [0; TOGETHER + 2];
            last[..rest.len()].copy_from_slice(rest);
            &last
        };
        // (A capital letter becomes a small one by this bit.)
        let can_be_at = |at: usize| can_be([letters[at] | 0x20, letters[at + 1] | 0x20, letters[at + 2] | 0x20]);
        (0..TOGETHER).fold(false, |found, at| found | can_be_at(at))
            && (0..TOGETHER).any(|at| can_be_at(at) && is_there(from + at))
    })
}

/// A statement is run next on the database of a request. When it can make something old which is kept, who asks for which
/// tables is read meanwhile. Gives what its text says, for [`ran`]. (Nothing is waited for.)
pub(crate) fn runs_next(app: &App, am: &AmData, query: &Bson) -> Option<Arc<Known>> {
    let kind = Kind::of(am.engine.name())?;
    let sent = Sent::of(kind, query)?;
    if !written::keeps_answers(app, am) {
        return None;
    }
    let known = sent.read(app, kind);
    if !known.does.is_plain() {
        written::read_names(app, am);
    }
    Some(known)
}

/// A statement ran on the database of a request, or failed with this : what was kept and can be old now goes. `known` : what
/// [`runs_next`] gave for it.
pub(crate) async fn ran(
    app: &App,
    am: &AmData,
    database: &str,
    query: &Bson,
    known: Option<Arc<Known>>,
    failed: Option<&Thrown>,
) {
    let Some(kind) = Kind::of(am.engine.name()) else { return };
    let Some(sent) = Sent::of(kind, query) else { return };
    let nothing = Document::new();
    let failed = match failed {
        // (That is said before anything is sent.)
        Some(Thrown::NotDone(_)) => return,
        Some(Thrown::Exception(exception)) => Some(&exception.fields),
        Some(Thrown::Errors(errors)) => Some(errors.first().unwrap_or(&nothing)),
        None => None,
    };
    if !sent.can_go(kind) && !written::keeps_anything(app, am).await {
        return;
    }
    let known = known.unwrap_or_else(|| sent.read(app, kind));
    if !known.does.went.is_empty() {
        app.links.go(app, am, &known.does.went).await;
    }
    let does = &known.does;
    // (Most statements only read : it does not matter where.)
    if (does.is_plain() && does.maybe_calls.is_empty()) || is_refused(kind, does, failed) {
        return;
    }
    if !does.ends_earlier && written::is_told_later(app, am, database).await {
        return;
    }
    let homes = app.links.homes(app, am, database).await;
    written::tell_of_statements(app, am, &homes, &known).await;
}

/// Whether the database did nothing of a statement which failed.
fn is_refused(kind: Kind, does: &Does, failed: Option<&Document>) -> bool {
    let Some(error) = failed else { return false };
    let code = error.get_str("code").unwrap_or_default();
    // It was not sent.
    if matches!(code, "ECONNREFUSED" | "ENOTFOUND" | "ELOGIN" | "ER_ACCESS_DENIED_ERROR") {
        return true;
    }
    #[expect(clippy::cast_possible_truncation, reason = "a number of an error")]
    let number = |name: &str| error.get(name).and_then(as_number).map_or(0, |number| number as i64);
    if kind == Kind::MongoDb {
        // The user may not do it, or there is no such command.
        return matches!(number("code"), 13 | 59);
    }
    // One statement which writes is taken back as a whole. (Of what a batch did before, some stays.)
    does.is_one_write
        && match kind {
            Kind::PostgreSql => {
                let is_known = ["0A", "22", "23", "40", "42", "P0"].iter().any(|class| code.starts_with(class));
                code.len() == 5 && is_known && code != "40003"
            }
            // (A table can keep the rows which were written before the one which is refused : only what is refused before it
            // runs.)
            Kind::MySql | Kind::MariaDb => {
                matches!(number("errno"), 1044 | 1046 | 1049 | 1054 | 1064 | 1136 | 1142 | 1143 | 1146)
            }
            Kind::MongoDb => false,
        }
}

/// A statement is run next with which an answer is made that can be kept : what it reads is noted there, before it is read.
/// Whether the answer of the statement itself can be kept : one which does more than read is run each time it is asked for.
pub(crate) async fn begins(app: &App, made_of: &MadeOf, am: &AmData, database: &str, query: &Bson) -> bool {
    let Some(kind) = Kind::of(am.engine.name()) else { return false };
    if written::is_told_later(app, am, database).await {
        // (What is read in a transaction which is open is there for nobody else.)
        made_of.note_unknown();
        return false;
    }
    let Some(known) = Sent::of(kind, query).map(|sent| sent.read(app, kind)) else { return false };
    let does = &known.does;
    let homes = app.links.homes(app, am, database).await;
    let reached = app.links.followed(app, am, &homes, does, None).await.map(|(reached, _)| reached);
    let place = app.links.place(app, am);
    // Where a table can be which nobody can tell : in the database its connection is to, or in any of the server.
    let anywhere = match (kind, homes.first()) {
        (Kind::PostgreSql | Kind::MongoDb, Some(home)) => home.as_str(),
        _ => "",
    };
    let mut counters = BTreeSet::new();
    let mut is_known = false;
    if let Some(reached) = reached.as_ref().filter(|reached| reached.reads.len() <= MOST_TABLES) {
        let is_somewhere = |database: &str| database != NOWHERE;
        is_known = !reached.reads_unknown && reached.reads.iter().all(|(database, _)| is_somewhere(database));
        let tables = reached.reads.iter().filter(|(database, _)| is_somewhere(database));
        counters.extend(tables.flat_map(|(database, table)| place.counters(database, table)));
    }
    if !is_known || does.asks_catalog {
        counters.extend(place.any_table(anywhere));
    }
    if does.asks_catalog {
        counters.extend(place.made(anywhere));
    }
    let counters: Vec<_> = counters.into_iter().collect();
    app.answers.note(&counters, made_of).await;
    let does_more = does.defines() || does.changes_indexes || does.acts || does.writes_unknown || does.ends_earlier;
    !does_more
        && does.writes.is_empty()
        && does.writes_starting.is_empty()
        && match &reached {
            Some(reached) => reached.is_nothing() && reached.is_followed(),
            // (When it calls something somebody made with the name of a function of the database, this answer goes once that
            // is known : [`ran`] notes it.)
            None => does.calls.is_empty(),
        }
}

/// The rows of the table of a request are read next for an answer which can be kept, the one of `am`.
pub(crate) async fn reads_rows(app: &App, am: &Common, of_table: &AmData) {
    if let Some(made_of) = cache::noted_with(am) {
        app.answers.note(&cache::counters_of_table(app, of_table), made_of).await;
    }
}

/// What the tables of a database are made of (their columns, their indexes) is read next for an answer which can be kept, the
/// one of `am`.
pub(crate) async fn reads_structure(app: &App, am: &Common, of_table: &AmData, database: &str) {
    if let Some(made_of) = cache::noted_with(am) {
        let database = app.links.database(app, of_table, database);
        app.answers.note(&app.links.place(app, of_table).made(&database), made_of).await;
    }
}

/// Tells what the statements of a script change, one after the other.
pub(crate) struct Script<'a> {
    app: &'a App,
    am: &'a AmData,
    /// The database it works in.
    database: &'a str,
    /// The ones it went to (`USE two`) : its next statements can run there.
    went: Mutex<BTreeSet<String>>,
    /// Whether a transaction the script began itself can be open. What is written in it is seen by everybody once it is ended.
    is_open: AtomicBool,
}

impl<'a> Script<'a> {
    pub(crate) async fn begins(app: &'a App, am: &'a AmData, database: &'a str) -> Self {
        if written::keeps_answers(app, am) {
            written::read_names(app, am);
        }
        // (Its connection goes back to the others afterwards, and stays in its database.)
        if !database.is_empty() && Kind::of(am.engine.name()).is_some_and(Kind::is_mysql) {
            app.links.go(app, am, &BTreeSet::from([database.to_owned()])).await;
        }
        Self { app, am, database, went: Mutex::default(), is_open: AtomicBool::default() }
    }

    async fn homes(&self, kind: Kind) -> Vec<String> {
        let mut homes = if self.database.is_empty() || matches!(kind, Kind::PostgreSql | Kind::MongoDb) {
            self.app.links.homes(self.app, self.am, self.database).await
        } else {
            vec![self.database.to_owned()]
        };
        let went = self.went.lock();
        homes.extend(went.iter().filter(|went| !homes[0].eq_ignore_ascii_case(went)).cloned().collect::<Vec<_>>());
        homes
    }
}

impl Listener for Script<'_> {
    fn ran<'a>(&'a self, statement: &'a Statement, failed: Option<&'a Document>) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let Some(kind) = Kind::of(self.am.engine.name()) else { return };
            let sent = match statement {
                Statement::Sql(text) => Sent::Text(text),
                Statement::Command(command) => Sent::Command(command),
            };
            let was_open = self.is_open.fetch_or(kind.is_mysql() && sent.can_begin(), Ordering::Relaxed);
            if !sent.can_go(kind) && !written::keeps_anything(self.app, self.am).await {
                return;
            }
            let mut known = sent.read(self.app, kind);
            if was_open && matches!(sent, Sent::Text(text) if !sql::leaves_open(text)) {
                // (That is said by what ran before it, not by its text.)
                known = Known::of(Does { ends_earlier: true, ..known.does.clone() });
            }
            let does = &known.does;
            if !does.went.is_empty() {
                self.went.lock().extend(does.went.iter().cloned());
                self.app.links.go(self.app, self.am, &does.went).await;
            }
            if !is_refused(kind, does, failed) {
                written::tell_of_statements(self.app, self.am, &self.homes(kind).await, &known).await;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    #[test]
    fn a_statement_is_what_the_driver_of_its_database_takes_for_one() {
        let text = |kind: Kind, query: Bson| match Sent::of(kind, &query) {
            Some(Sent::Text(text)) => Some(text.to_owned()),
            Some(Sent::Command(command)) => Some(command.to_string()),
            None => None,
        };
        let sql = || Bson::from("SELECT 1");
        let both = || Bson::Document(doc! { "text": "SELECT $1", "values": [1] });
        for kind in [Kind::MySql, Kind::MariaDb, Kind::PostgreSql] {
            assert_eq!(text(kind, sql()).as_deref(), Some("SELECT 1"), "{kind:?}");
            assert_eq!(text(kind, Bson::Null), None, "{kind:?}");
            assert_eq!(text(kind, Bson::Array(vec![sql()])), None, "{kind:?}");
        }
        assert_eq!(text(Kind::PostgreSql, both()).as_deref(), Some("SELECT $1"));
        assert_eq!(text(Kind::MySql, both()), None);
        assert_eq!(text(Kind::MongoDb, sql()), None);
        assert_eq!(text(Kind::MongoDb, Bson::Document(doc! { "ping": 1 })).as_deref(), Some("{ \"ping\": 1 }"));
    }

    #[test]
    fn a_word_is_found_wherever_it_stands_alone() {
        for (text, is_there) in [
            ("USE two", true),
            ("select 1; Use `two`", true),
            ("PREPARE s FROM 'use`two`'", true),
            ("SELECT * FROM users", false),
            ("SELECT because, re_use FROM a", false),
            ("SELECT user", false),
            ("us", false),
            ("", false),
        ] {
            assert_eq!(has_word(text.as_bytes(), b"use"), is_there, "{text}");
        }
        // Many places are looked at together : it is found at each of them, whatever stands around it.
        for before in 0..100 {
            for after in [0, 1, 30, 31, 32, 33, 64] {
                let around = |word: &str| format!("{}{word}{}", "-".repeat(before), "-".repeat(after));
                for (word, is_there) in [("use", true), ("USE", true), ("us", false), ("se", false), ("uSe1", false)] {
                    let text = around(word);
                    assert_eq!(has_word(text.as_bytes(), b"use"), is_there, "{text}");
                }
                assert!(!has_word(around("reuse").as_bytes(), b"use"));
                assert!(has_word(around("Autocommit").as_bytes(), b"autocommit"));
                assert!(has_word(around("us use").as_bytes(), b"use"));
            }
        }
        let can_commit = |text: &str| can_commit(&Statement::Sql(text.to_owned()));
        assert!(can_commit("COMMIT") && can_commit("commit work") && can_commit("End;"));
        assert!(!can_commit("SELECT committed, sender FROM a") && !can_commit(""));
        assert!(!super::can_commit(&Statement::Command(Document::new())));
        assert!(Sent::Text("USE two").can_go(Kind::MySql) && !Sent::Text("USE two").can_go(Kind::PostgreSql));
    }

    #[test]
    fn a_write_which_is_refused_wrote_nothing() {
        let refused =
            |kind: Kind, text: &str, error: Document| is_refused(kind, &sql::read_any(kind, text), Some(&error));
        let write = "INSERT INTO a VALUES (1)";
        assert!(refused(Kind::PostgreSql, write, doc! { "code": "23505" }));
        assert!(!refused(Kind::PostgreSql, write, doc! { "code": "08006" }), "the connection broke");
        assert!(!refused(Kind::PostgreSql, write, doc! { "code": "40003" }), "nobody knows");
        assert!(!refused(
            Kind::PostgreSql,
            "INSERT INTO a VALUES (1); INSERT INTO a VALUES (1)",
            doc! { "code": "23505" }
        ));
        assert!(refused(Kind::MySql, write, doc! { "errno": 1064, "code": "ER_PARSE_ERROR" }));
        assert!(
            !refused(Kind::MySql, write, doc! { "errno": 1062, "code": "ER_DUP_ENTRY" }),
            "the rows before it stay"
        );
        for kind in [Kind::MySql, Kind::PostgreSql] {
            assert!(refused(kind, "CALL everything()", doc! { "code": "ECONNREFUSED" }), "{kind:?} : it was not sent");
            assert!(!refused(kind, write, Document::new()), "{kind:?}");
        }
        let command = |command: Document, code: i32| {
            is_refused(Kind::MongoDb, &crate::links::commands::read(&command), Some(&doc! { "code": code }))
        };
        assert!(command(doc! { "nothing": 1 }, 59));
        assert!(command(doc! { "drop": "a" }, 13));
        assert!(!command(doc! { "insert": "a" }, 11000));
        assert!(!is_refused(Kind::MongoDb, &Does::default(), None));
    }
}
