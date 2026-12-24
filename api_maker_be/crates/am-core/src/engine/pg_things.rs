//! What a text does with the things of its connection to PostgreSQL ([`super::things`]) : tables of the session (`CREATE TEMP
//! TABLE a`, `pg_temp.a`), locks nobody gave back (`SELECT pg_advisory_lock(7)`), statements which are prepared by a name
//! (`PREPARE a AS …`), cursors which stay open (`DECLARE a CURSOR WITH HOLD FOR …`), and what it listens to (`LISTEN a`).
//!
//! The words of the text say it ([`done_by`]). What ends with the transaction of the text is none of these : `CREATE TEMP TABLE a
//! ON COMMIT DROP …`, `pg_advisory_xact_lock(7)`, a cursor without `WITH HOLD`.

use am_ddl::Kind;

use super::pg_settings::{BEFORE_A_STATEMENT, DEEPEST, TAKES_BACK, is, name_at};
use super::things::{Book, CONTEXT, CURSORS, Does, LOCKS, OTHERS, STATEMENTS, TABLES};
use crate::instance::statements::{is_anywhere, is_word_at};
use crate::links::sql::{Token, tokens};

/// Takes what was left off a connection, by its kind. (`DISCARD ALL` does all of it, and forgets the statements the connection
/// keeps prepared for API Maker with the rest.)
pub(super) const TAKE_OFF: [(u8, &str); 6] = [
    (CONTEXT, TAKES_BACK),
    (TABLES, "DISCARD TEMP"),
    (LOCKS, "SELECT pg_catalog.pg_advisory_unlock_all()"),
    (STATEMENTS, "DEALLOCATE ALL"),
    (CURSORS, "CLOSE ALL"),
    (OTHERS, "UNLISTEN *"),
];

/// The functions which take a lock for the session.
const TAKES_A_LOCK: [&str; 4] =
    ["PG_ADVISORY_LOCK", "PG_ADVISORY_LOCK_SHARED", "PG_TRY_ADVISORY_LOCK", "PG_TRY_ADVISORY_LOCK_SHARED"];
/// The ones which give it back.
const GIVES_IT_BACK: [&str; 2] = ["PG_ADVISORY_UNLOCK", "PG_ADVISORY_UNLOCK_SHARED"];
const GIVES_ALL_BACK: &str = "PG_ADVISORY_UNLOCK_ALL";
/// The words which can stand between `TEMP` (`DROP`) and a name.
const BEFORE_THE_NAME: [&str; 9] =
    ["TABLE", "VIEW", "SEQUENCE", "FUNCTION", "TYPE", "RECURSIVE", "IF", "NOT", "EXISTS"];
/// The words after `INSERT INTO temp`, where `temp` is the name of a table.
const AFTER_A_TABLE: [&str; 8] = ["VALUES", "SELECT", "DEFAULT", "OVERRIDING", "FROM", "AS", "WITH", "WHERE"];

/// What a text makes on its connection, and what of it is left. `None` : it makes nothing.
pub(super) fn done_by(text: &str) -> Option<Does> {
    // (Most texts have none of these words.)
    if holds_any(text) { Found::of(text, 0).book.does() } else { None }
}

/// The kinds of things a text needs which were left before it.
pub(super) fn needed_by(text: &str) -> u8 {
    Found::of(text, 0).needs
}

/// [`done_by`] and [`needed_by`] for the body of a function.
pub(super) fn done_by_a_body(text: &str) -> (Option<Does>, u8) {
    let Found { book, needs } = Found::of(text, 1);
    (book.does(), needs)
}

/// Whether a text can hold what [`done_by`] looks for.
fn holds_any(text: &str) -> bool {
    let letters = text.as_bytes();
    let can_be = |found: [u8; 3]| {
        let begins = |word: &[u8; 3]| (found[0] == word[0]) & (found[1] == word[1]) & (found[2] == word[2]);
        // (What makes a capital letter a small one makes `_` this one.)
        begins(b"pg\x7f") | begins(b"tem") | begins(b"pre") | begins(b"dec") | begins(b"lis")
    };
    is_anywhere(letters, can_be, |at| {
        // (The letter of `\n` in `E'BEGIN\nCREATE TEMP TABLE a'` is none of the word after it.)
        let is_after_an_escape = at > 1 && letters[at - 2] == b'\\';
        let from = if is_after_an_escape { at } else { 0 };
        let is = |word: &str| is_word_at(&letters[from..], at - from, word.as_bytes());
        ["temp", "temporary", "pg_temp", "prepare", "declare", "listen"].into_iter().any(is)
            || TAKES_A_LOCK.into_iter().any(is)
    })
}

#[derive(Default)]
struct Found {
    book: Book,
    needs: u8,
}

impl Found {
    fn of(text: &str, depth: u8) -> Self {
        let mut found = Self::default();
        found.read(text, depth);
        found
    }

    fn read(&mut self, text: &str, depth: u8) {
        let tokens = tokens(Kind::PostgreSql, text);
        for (at, token) in tokens.iter().enumerate() {
            let begins = at == 0
                || matches!(tokens[at - 1], Token::Sign(';'))
                || depth > 0 && is(&tokens, at - 1, &BEFORE_A_STATEMENT);
            match token {
                Token::Word(..) if begins => self.statement(&tokens[at..], depth),
                Token::Text(inside) if depth < DEEPEST => self.read(inside, depth + 1),
                _ => {}
            }
            if is(&tokens, at, &["TEMP", "TEMPORARY"]) {
                self.table(&tokens, at);
            } else if is(&tokens, at, &["PG_TEMP"]) {
                self.table_of_the_session(&tokens, at);
            } else if tokens.get(at + 1) == Some(&Token::Sign('(')) {
                self.called(&tokens, at, depth);
            }
        }
    }

    /// `pg_advisory_lock(7)`, `set_config('search_path', 'pg_temp', false)`
    fn called(&mut self, tokens: &[Token<'_>], at: usize, depth: u8) {
        let goes_there = |at: usize, name: &str| matches!(&tokens.get(at), Some(Token::Text(text)) if text.to_ascii_lowercase().contains(name));
        if is(tokens, at, &["SET_CONFIG"]) {
            if goes_there(at + 2, "search_path") && goes_there(at + 4, "pg_temp") {
                self.named(None);
            }
        } else if is(tokens, at, &TAKES_A_LOCK) {
            self.book.makes(LOCKS, &said_in(&tokens[at + 1..]).unwrap_or_default());
        } else if is(tokens, at, &GIVES_IT_BACK) {
            self.needs |= LOCKS;
            if let Some(lock) = said_in(&tokens[at + 1..]).filter(|_| depth == 0) {
                self.book.takes_off(LOCKS, &lock);
            }
        } else if is(tokens, at, &[GIVES_ALL_BACK]) {
            self.needs |= LOCKS;
            self.takes_all_off(LOCKS, depth);
        }
    }

    /// (Whether all of a body runs, nobody knows.)
    fn takes_all_off(&mut self, kinds: u8, depth: u8) {
        if depth == 0 {
            self.book.takes_all_off(kinds);
        }
    }

    /// A statement, from its first word on.
    fn statement(&mut self, tokens: &[Token<'_>], depth: u8) {
        let end = tokens.iter().position(|token| *token == Token::Sign(';')).unwrap_or(tokens.len());
        let tokens = &tokens[..end];
        let name = |at: usize| name_at(&tokens[at.min(end)..]).unwrap_or_default().to_lowercase();
        if is(tokens, 0, &["PREPARE"]) && end > 1 && !is(tokens, 1, &["TRANSACTION"]) {
            self.book.makes(STATEMENTS, &name(1));
        } else if is(tokens, 0, &["EXECUTE"]) {
            self.needs |= STATEMENTS;
        } else if is(tokens, 0, &["DEALLOCATE"]) {
            self.needs |= STATEMENTS;
            self.closed(STATEMENTS, &name(if is(tokens, 1, &["PREPARE"]) { 2 } else { 1 }), depth);
        } else if is(tokens, 0, &["FETCH", "MOVE"]) {
            self.needs |= CURSORS;
        } else if is(tokens, 0, &["CLOSE"]) {
            self.needs |= CURSORS;
            self.closed(CURSORS, &name(1), depth);
        } else if is(tokens, 0, &["LISTEN"]) && end > 1 {
            self.book.makes(OTHERS, &name(1));
        } else if is(tokens, 0, &["UNLISTEN"]) {
            let is_every = tokens.get(1) == Some(&Token::Sign('*'));
            self.closed(OTHERS, &if is_every { "all".to_owned() } else { name(1) }, depth);
        } else if is(tokens, 0, &["DECLARE"]) {
            let holds = |at: usize| {
                is(tokens, at, &["CURSOR"]) && is(tokens, at + 1, &["WITH"]) && is(tokens, at + 2, &["HOLD"])
            };
            if (1..end).any(holds) {
                self.book.makes(CURSORS, &name(1));
            }
        } else if is(tokens, 0, &["DISCARD"]) {
            let kinds = if is(tokens, 1, &["ALL"]) { u8::MAX } else { TABLES };
            if is(tokens, 1, &["ALL", "TEMP", "TEMPORARY"]) {
                self.takes_all_off(kinds, depth);
            }
        } else if is(tokens, 0, &["DROP"]) && depth == 0 {
            self.dropped(tokens);
        } else if is(tokens, 0, &["SET"]) {
            // (`SET search_path TO pg_temp` : what is made next is there.)
            let at = if is(tokens, 1, &["SESSION"]) { 2 } else { 1 };
            if is(tokens, at, &["SEARCH_PATH"]) && (at..end).any(|at| is(tokens, at, &["PG_TEMP"])) {
                self.named(None);
            }
        }
    }

    fn closed(&mut self, kind: u8, name: &str, depth: u8) {
        if name == "all" {
            self.takes_all_off(kind, depth);
        } else if depth == 0 {
            self.book.takes_off(kind, name);
        }
    }

    /// `DROP TABLE IF EXISTS a, pg_temp.b`
    fn dropped(&mut self, tokens: &[Token<'_>]) {
        if !is(tokens, 1, &["TABLE", "VIEW", "SEQUENCE", "FUNCTION", "TYPE"]) {
            return;
        }
        let first = (1..tokens.len()).find(|at| !is(tokens, *at, &BEFORE_THE_NAME)).unwrap_or(tokens.len());
        for named in tokens[first..].split(|token| *token == Token::Sign(',')) {
            // (`one.a` is another table.)
            let name = name_at(named).unwrap_or_default().to_lowercase();
            self.book.takes_off(TABLES, name.strip_prefix("pg_temp.").unwrap_or(&name));
        }
    }

    /// `CREATE TEMP TABLE a …`, `SELECT … INTO TEMP a FROM …`, from the word `TEMP` on.
    fn table(&mut self, tokens: &[Token<'_>], at: usize) {
        let follows = |words: &[&str]| at > 0 && is(tokens, at - 1, words);
        let is_name = matches!(tokens.get(at + 1), Some(Token::Word(..) | Token::Name { .. }));
        let is_into = follows(&["INTO"]) && is_name && !is(tokens, at + 1, &AFTER_A_TABLE);
        // (A column can be called so.)
        if !is_into && !follows(&["CREATE", "REPLACE", "LOCAL", "GLOBAL"]) {
            return;
        }
        let rest = &tokens[at + 1..];
        let end = rest.iter().position(|token| *token == Token::Sign(';')).unwrap_or(rest.len());
        let rest = &rest[..end];
        if (0..end).any(|at| is(rest, at, &["COMMIT"]) && is(rest, at + 1, &["DROP"])) {
            return;
        }
        let first = (0..end).find(|at| !is(rest, *at, &BEFORE_THE_NAME)).unwrap_or(end);
        self.named(name_at(&rest[first..]));
    }

    /// `pg_temp.a`, from the name of the schema on.
    fn table_of_the_session(&mut self, tokens: &[Token<'_>], at: usize) {
        // (Where it is only read, it was there before.)
        let is_made = || (at.saturating_sub(5)..at).any(|before| is(tokens, before, &["CREATE", "INTO"]));
        if tokens.get(at + 1) == Some(&Token::Sign('.')) && is_made() {
            self.named(name_at(&tokens[at + 2..]));
        }
    }

    /// A table of the session, by its name when the text says it.
    fn named(&mut self, name: Option<String>) {
        match name {
            Some(name) => self.book.makes(TABLES, &name.rsplit('.').next().unwrap_or_default().to_lowercase()),
            None => self.book.makes_some_tables(),
        }
    }
}

/// What stands between the parentheses which begin here, when it is nothing but numbers and texts : the same each time it is said.
fn said_in(tokens: &[Token<'_>]) -> Option<String> {
    let mut said = String::new();
    for token in tokens.iter().skip(1) {
        match token {
            Token::Word(word, _) if word.starts_with(|first: char| first.is_ascii_digit() || first == '$') => {
                said.push_str(word);
            }
            Token::Text(text) => said.push_str(text),
            Token::Sign(')') => return Some(said),
            Token::Sign(',') => said.push(','),
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::things::Things;
    use super::*;

    /// What a text makes, and what it leaves.
    fn done(text: &str) -> (Things, Things) {
        let Does { makes, leaves } = done_by(text).unwrap_or_default();
        (makes, leaves)
    }

    fn tables(names: &[&str], has_unknown: bool) -> Things {
        Things { kinds: TABLES, names: names.iter().map(|name| (*name).to_owned()).collect(), has_unknown }
    }

    #[test]
    fn a_text_says_which_tables_it_leaves() {
        for (text, names, has_unknown) in [
            ("CREATE TEMP TABLE a (id int)", &["a"][..], false),
            ("create temporary table \"A b\" (id int)", &["a b"], false),
            ("CREATE LOCAL TEMP TABLE IF NOT EXISTS a AS SELECT 1", &["a"], false),
            ("CREATE TEMP TABLE pg_temp.a (id int)", &["a"], false),
            ("CREATE TABLE pg_temp.a (id int); CREATE TEMP VIEW b AS SELECT 1", &["a", "b"], false),
            ("CREATE TABLE IF NOT EXISTS pg_temp.a (id int)", &["a"], false),
            ("CREATE OR REPLACE TEMP VIEW a AS SELECT 1", &["a"], false),
            ("CREATE TEMP RECURSIVE VIEW a (n) AS SELECT 1", &["a"], false),
            ("CREATE TEMPORARY SEQUENCE a", &["a"], false),
            ("SELECT * INTO TEMP a FROM b", &["a"], false),
            ("SELECT * INTO TEMPORARY TABLE a FROM b", &["a"], false),
            ("CREATE FUNCTION pg_temp.a() RETURNS int LANGUAGE sql AS 'SELECT 1'", &["a"], false),
            ("CREATE TEMP TABLE a (id int) ON COMMIT DROP; CREATE TEMP TABLE b (id int)", &["b"], false),
            ("CREATE TEMP TABLE a (id int) ON COMMIT DELETE ROWS", &["a"], false),
            ("DO $$ BEGIN CREATE TEMP TABLE a (id int); END $$", &["a"], false),
            ("DO $$ BEGIN IF true THEN CREATE TEMP TABLE a (id int); END IF; END $$", &["a"], false),
            ("DO $$ BEGIN CREATE TEMP TABLE a (id int); IF true THEN DROP TABLE a; END IF; END $$", &["a"], false),
            ("DO $$ BEGIN EXECUTE 'CREATE TEMP TABLE a (id int)'; END $$", &["a"], false),
            ("DO E'BEGIN\\nCREATE\\nTEMP TABLE a (id int); END'", &["a"], false),
            ("DROP TABLE IF EXISTS a; CREATE TEMP TABLE a (id int)", &["a"], false),
            ("CREATE TEMP TABLE a (id int); DROP TABLE one.a", &["a"], false),
            ("DO $$ BEGIN EXECUTE format('CREATE TEMP TABLE %I (id int)', 'a'); END $$", &[], true),
            ("DO $$ BEGIN EXECUTE 'CREATE TEMP TABLE ' || a || ' (id int)'; END $$", &[], true),
            ("SET search_path TO pg_temp, public", &[], true),
            ("SET search_path = pg_temp; CREATE TABLE a (id int)", &[], true),
            ("SET SESSION search_path = 'pg_catalog', pg_temp", &[], true),
            ("SELECT set_config('search_path', 'pg_temp, public', false)", &[], true),
            (
                "DO $$ BEGIN PERFORM set_config('search_path', 'pg_temp', false); CREATE TABLE a (id int); END $$",
                &[],
                true,
            ),
        ] {
            let there = tables(names, has_unknown);
            assert_eq!(done(text), (there.clone(), there), "{text}");
        }
    }

    #[test]
    fn a_text_says_what_else_it_leaves() {
        for (text, kinds) in [
            ("SELECT pg_advisory_lock(7)", LOCKS),
            ("SELECT pg_catalog.pg_try_advisory_lock ( 1, 2 ) AS has", LOCKS),
            ("select PG_ADVISORY_LOCK_SHARED(7), pg_try_advisory_lock_shared(8)", LOCKS),
            ("SELECT pg_advisory_lock(id) FROM a; SELECT pg_advisory_unlock(id) FROM a", LOCKS),
            ("SELECT pg_advisory_lock(7), pg_advisory_lock(8); SELECT pg_advisory_unlock(7)", LOCKS),
            ("DO $$ BEGIN PERFORM pg_advisory_lock(7); PERFORM pg_advisory_unlock(7); END $$", LOCKS),
            ("PREPARE a AS SELECT 1", STATEMENTS),
            ("SELECT 1; prepare a (int) AS SELECT $1", STATEMENTS),
            ("DECLARE a CURSOR WITH HOLD FOR SELECT 1", CURSORS),
            ("BEGIN; DECLARE a NO SCROLL CURSOR WITH HOLD FOR SELECT 1; COMMIT", CURSORS),
            ("LISTEN a", OTHERS),
            ("LISTEN a; SELECT pg_advisory_lock(7)", OTHERS | LOCKS),
        ] {
            let there = Things { kinds, ..Things::default() };
            assert_eq!(done(text), (there.clone(), there), "{text}");
        }
    }

    /// What a text makes and takes off again is only left when something fails in it.
    #[test]
    fn a_text_can_clean_up_itself() {
        for (text, kinds) in [
            ("CREATE TEMP TABLE a (id int); SELECT * FROM a; DROP TABLE a", TABLES),
            (
                "CREATE TEMP TABLE a (id int); CREATE TEMP TABLE b (id int); DROP TABLE IF EXISTS pg_temp.b, \"a\" CASCADE;",
                TABLES,
            ),
            ("CREATE TEMP TABLE a (id int); DISCARD TEMP", TABLES),
            ("SELECT pg_advisory_lock(7, $1); SELECT 1; SELECT pg_advisory_unlock(7, $1)", LOCKS),
            ("SELECT pg_advisory_lock(id) FROM a; SELECT pg_advisory_unlock_all()", LOCKS),
            ("PREPARE a AS SELECT 1; EXECUTE a; DEALLOCATE a", STATEMENTS),
            ("PREPARE a AS SELECT 1; PREPARE b AS SELECT 1; DEALLOCATE PREPARE ALL", STATEMENTS),
            ("DECLARE A CURSOR WITH HOLD FOR SELECT 1; FETCH ALL FROM a; CLOSE a", CURSORS),
            ("LISTEN a; UNLISTEN *", OTHERS),
        ] {
            let (makes, leaves) = done(text);
            assert_eq!((makes.kinds, leaves), (kinds, Things::default()), "{text}");
        }
    }

    #[test]
    fn a_text_which_makes_nothing_is_known() {
        for text in [
            "",
            "SELECT 1",
            "SELECT temp, temporary FROM weather WHERE temp > 20",
            "INSERT INTO temp VALUES (1)",
            "INSERT INTO temp (id) SELECT 1",
            "INSERT INTO temp SELECT 1",
            "SELECT id INTO temp FROM here",
            "SELECT * FROM pg_temp.a",
            "UPDATE temp SET prepare = 1, listen = 2",
            "CREATE TEMP TABLE a (id int) ON COMMIT DROP",
            "CREATE TEMP TABLE a ON COMMIT DROP AS SELECT 1",
            "BEGIN; CREATE TEMP TABLE a (id int) ON COMMIT DROP; COMMIT",
            "SELECT pg_advisory_xact_lock(7), pg_try_advisory_xact_lock(8)",
            "SELECT pg_advisory_unlock(7)",
            "PREPARE TRANSACTION 'a'",
            "PREPARE",
            "LISTEN",
            "BEGIN; DECLARE a CURSOR FOR SELECT 1; FETCH ALL FROM a; COMMIT",
            "DO $$ DECLARE a int; BEGIN a := 1; END $$",
            "ALTER FUNCTION a() SET search_path = public, pg_temp",
            "ALTER ROLE one SET search_path TO pg_temp",
            "SET LOCAL search_path TO pg_temp",
            "SELECT set_config('app.name', 'pg_temp', false)",
            "CREATE FUNCTION a() RETURNS int LANGUAGE sql SET search_path = public, pg_temp AS 'SELECT 1'",
            "SELECT declared, listener, prepared, tempo FROM here",
            "-- CREATE TEMP TABLE a (id int)\nSELECT 1",
        ] {
            assert_eq!(done_by(text), None, "{text}");
        }
    }

    #[test]
    fn a_text_says_what_it_needs() {
        for (text, kinds) in [
            ("SELECT pg_advisory_unlock(7)", LOCKS),
            ("SELECT pg_advisory_unlock_all()", LOCKS),
            ("EXECUTE a(1)", STATEMENTS),
            ("DEALLOCATE a", STATEMENTS),
            ("FETCH 10 FROM a", CURSORS),
            ("CLOSE a", CURSORS),
            ("SELECT pg_try_advisory_lock(7)", 0),
            ("SELECT * FROM a", 0),
        ] {
            assert_eq!(needed_by(text), kinds, "{text}");
        }
    }

    /// Most texts are looked over once, and not read : what a statement costs hangs on it.
    #[test]
    fn a_text_which_can_make_nothing_is_not_read() {
        for text in [
            "",
            "SELECT DISTINCT result, decision, listing FROM template WHERE preset = 1 LIMIT 10 OFFSET 20",
            "SELECT pg_catalog.now(), pg_size_pretty(1), pg_sleep(0), previous, december FROM offsets",
            "UPDATE here SET name = 'two', temperature = 7, declared = true",
            "INSERT INTO here (id, name) VALUES (1, 'a') ON CONFLICT (id) DO UPDATE SET name = 'two'",
        ] {
            assert!(!holds_any(text), "{text}");
        }
    }
}
