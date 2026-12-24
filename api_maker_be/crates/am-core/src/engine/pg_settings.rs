//! The settings a statement somebody wrote leaves on its connection to PostgreSQL ([`super::places`]) : where a table without
//! a schema is looked for (`SET search_path TO two`), the role the statements run as (`SET ROLE`), what the policies of the
//! tables ask for (`SELECT set_config('app.tenant', '7', false)`).
//!
//! The text says which settings it can change ([`named_in`]). What they are once it ran, the server is asked in the same round
//! trip ([`ASKS`]), and a connection carries it ([`Left`]). Whoever gets the connection next runs with the settings a new one
//! begins with : they are given back before the next statement, in its round trip ([`TAKES_BACK`]). Whoever left them finds
//! them again on any connection of the pool ([`GIVES`]), also for the statements API Maker makes for them (`g.sys.db.find` of
//! the same request).
//!
//! In a transaction somebody opened only their own statements run ([`super::held`]). So the server is asked once that is over :
//! `ROLLBACK` takes a setting back which was made in it.
//!
//! (A function can change a setting, and the text which calls it does not say so : [`super::pg_functions`].)

use std::collections::BTreeSet;
use std::sync::Arc;

use am_ddl::Kind;
use bson::Bson;

use super::places::{OfCaller, Place, Places};
use crate::instance::statements::{has_word, is_anywhere, is_word_at};
use crate::links::sql::{Token, tokens};
use crate::request::Sender;

/// The settings with these names (a list in JSON), as they are. One nobody set is `NULL`.
pub(super) const ASKS: &str = "SELECT asked.name, pg_catalog.current_setting(asked.name, true) FROM pg_catalog.json_array_elements_text($1::pg_catalog.json) AS asked(name)";

/// Gives settings their values (a list of names with them, in JSON), one after the other.
pub(super) const GIVES: &str = "SELECT pg_catalog.set_config(given.pair->>0, given.pair->>1, false) FROM pg_catalog.json_array_elements($1::pg_catalog.json) AS given(pair)";

/// Gives every setting the value a new connection has.
pub(super) const TAKES_BACK: &str = "RESET SESSION AUTHORIZATION; RESET ROLE; RESET ALL";

/// Who the statements run as. They come last : with less rights the other settings could not be given.
const WHO: [&str; 2] = ["session_authorization", "role"];

/// The words of a body after which a statement can begin.
pub(super) const BEFORE_A_STATEMENT: [&str; 4] = ["BEGIN", "THEN", "ELSE", "LOOP"];

/// How deep a text is read which stands in another one (`DO $$ BEGIN EXECUTE 'SET …'; END $$`).
pub(super) const DEEPEST: u8 = 3;

/// The settings a text can change for the statements after it. (`RESET ALL` changes the ones which were changed before, and
/// names none.)
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Sets {
    pub(super) names: BTreeSet<String>,
    /// There can be others, whose names the text does not say : `set_config(name, value, false)`.
    pub(super) has_unknown: bool,
}

/// The settings a text can change. `None` : it changes none.
pub(super) fn named_in(text: &str, values: &[Bson]) -> Option<Sets> {
    // (Most texts have none of these words.)
    if holds_any(text) { found_in(text, Some(values), 0) } else { None }
}

/// [`named_in`] for the body of a function.
pub(super) fn named_in_a_body(text: &str) -> Option<Sets> {
    found_in(text, None, 1)
}

fn found_in(text: &str, values: Option<&[Bson]>, depth: u8) -> Option<Sets> {
    let executes = has_word(text.as_bytes(), b"execute");
    let mut found = Found { values, executes, changes: false, sets: Sets::default() };
    found.read(text, depth, true);
    found.changes.then_some(found.sets)
}

/// Whether a text can hold what [`Found::read`] looks for. Most texts are read no further : they have none of its words, or have
/// them where they change no setting (`UPDATE here SET name = 'two'`).
fn holds_any(text: &str) -> bool {
    let letters = text.as_bytes();
    let can_be = |found: [u8; 3]| {
        let begins = |word: &[u8; 3]| (found[0] == word[0]) & (found[1] == word[1]) & (found[2] == word[2]);
        begins(b"set") | begins(b"res") | begins(b"dis")
    };
    is_anywhere(letters, can_be, |at| {
        // (The letter of `\n` in `E'BEGIN\nSET ROLE two'` is none of the word after it.)
        let is_after_an_escape = at > 1 && letters[at - 2] == b'\\';
        let from = if is_after_an_escape { at } else { 0 };
        let is = |word: &str| is_word_at(&letters[from..], at - from, word.as_bytes());
        is("set_config") || is("set_limit") || (is("set") || is("reset") || is("discard")) && can_begin(&text[..at])
    })
}

/// Whether a statement can begin after this part of a text. (It can where that is not sure : after an escape, or a comment.)
fn can_begin(before: &str) -> bool {
    let before = before.trim_end();
    let ends_with = |word: &&str| {
        let from = before.len().checked_sub(word.len());
        from.is_some_and(|from| is_word_at(before.as_bytes(), from, word.as_bytes()))
    };
    let is_in_a_comment = || before.rsplit('\n').next().is_some_and(|line| line.contains("--"));
    // (It follows another statement, the quote of a text it is in, or a comment.)
    before.is_empty()
        || before.ends_with([';', '\'', '$', '/'])
        || BEFORE_A_STATEMENT.iter().any(ends_with)
        || before.contains('\\')
        || is_in_a_comment()
}

struct Found<'a> {
    /// The ones of the parameters of the statement. `None` : nobody knows them.
    values: Option<&'a [Bson]>,
    /// The text can put others together, and run them.
    executes: bool,
    changes: bool,
    sets: Sets,
}

impl Found<'_> {
    fn add(&mut self, names: &[&str]) {
        self.changes = true;
        self.sets.names.extend(names.iter().map(|name| name.to_ascii_lowercase()));
    }

    /// One whose name the text does not say.
    fn adds_unknown(&mut self) {
        self.changes = true;
        self.sets.has_unknown = true;
    }

    /// `is_first` : the text is no later part of a longer one (`'UPDATE ' || name || ' SET a = 1'`).
    fn read(&mut self, text: &str, depth: u8, is_first: bool) {
        let tokens = tokens(Kind::PostgreSql, text);
        for at in 0..tokens.len() {
            // A statement of a body can follow one of these words as well. (`UPDATE … SET` begins none.)
            let begins = match at.checked_sub(1) {
                None => is_first,
                Some(before) => {
                    tokens[before] == Token::Sign(';') || depth > 0 && is(&tokens, before, &BEFORE_A_STATEMENT)
                }
            };
            match &tokens[at] {
                Token::Word(..) if begins && is(&tokens, at, &["SET", "RESET", "DISCARD"]) => {
                    // (`'SET ' || name || …`, `format('SET %I = …', name)`, and not the word `Reset`.)
                    let is_a_part = text.contains('%') || !text.ends_with(char::is_alphanumeric);
                    self.statement(&tokens[at..], self.executes && depth > 0 && is_a_part);
                }
                Token::Word(..) if is(&tokens, at, &["SET_CONFIG"]) => self.called(&tokens[at + 1..]),
                // (One of `pg_trgm`.)
                Token::Word(..) if is(&tokens, at, &["SET_LIMIT"]) && tokens.get(at + 1) == Some(&Token::Sign('(')) => {
                    self.add(&["pg_trgm.similarity_threshold"]);
                }
                Token::Text(inside) if depth < DEEPEST && holds_any(inside) => {
                    let is_first = at == 0 || tokens[at - 1] != Token::Sign('|');
                    self.read(inside, depth + 1, is_first);
                }
                _ => {}
            }
        }
    }

    /// `SET …`, `RESET …`, `DISCARD …`. `is_a_part` : of a text which is put together.
    fn statement(&mut self, tokens: &[Token<'_>], is_a_part: bool) {
        let is = |at: usize, words: &[&str]| is(tokens, at, words);
        if is(0, &["DISCARD"]) {
            self.changes |= is(1, &["ALL"]);
            return;
        }
        // (These hold as long as their transaction.)
        if is(1, &["LOCAL", "TRANSACTION", "CONSTRAINTS"]) {
            return;
        }
        let at = if is(1, &["SESSION"]) { 2 } else { 1 };
        if at == 2 && is(2, &["AUTHORIZATION"]) {
            self.add(&WHO);
        } else if at == 2 && is(2, &["CHARACTERISTICS"]) {
            self.add(&[
                "default_transaction_isolation",
                "default_transaction_read_only",
                "default_transaction_deferrable",
            ]);
        } else if is(at, &["TIME"]) && is(at + 1, &["ZONE"]) {
            self.add(&["timezone"]);
        } else if is(at, &["XML"]) && is(at + 1, &["OPTION"]) {
            self.add(&["xmloption"]);
        } else if is(at, &["NAMES"]) {
            self.add(&["client_encoding"]);
        } else if is(at, &["SCHEMA"]) {
            self.add(&["search_path"]);
        } else if is(0, &["RESET"]) && is(at, &["ALL"]) {
            self.changes = true;
        } else if let Some(name) = name_at(&tokens[at.min(tokens.len())..]) {
            self.add(&[&name]);
        } else if is_a_part {
            self.adds_unknown();
        }
    }

    /// `set_config('app.tenant', '7', false)`, from its parenthesis on.
    fn called(&mut self, tokens: &[Token<'_>]) {
        let mut depth = 0_usize;
        let end = tokens.iter().position(|token| {
            match token {
                Token::Sign('(') => depth += 1,
                Token::Sign(')') => depth = depth.saturating_sub(1),
                _ => {}
            }
            depth == 0
        });
        // (With `true` it holds as long as the transaction.)
        if end.is_none_or(|end| end < 2 || is(tokens, end - 1, &["TRUE"])) {
            return;
        }
        // (`'app.' || name` is another one than the text it begins with. `'app.tenant'::text` is the same.)
        let is_whole = matches!(tokens[2], Token::Sign(',' | ':'));
        let place = match &tokens[1] {
            Token::Text(name) if is_whole => return self.add(&[name]),
            Token::Word(parameter, _) if is_whole => parameter.strip_prefix('$'),
            _ => None,
        };
        let (Some(place), Some(values)) = (place, self.values) else { return self.adds_unknown() };
        let place = place.parse::<usize>().ok().and_then(|place| place.checked_sub(1));
        if let Some(Bson::String(name)) = place.and_then(|place| values.get(place)) {
            self.add(&[name]);
        }
    }
}

pub(super) fn is(tokens: &[Token<'_>], at: usize, words: &[&str]) -> bool {
    matches!(tokens.get(at), Some(Token::Word(word, _)) if words.iter().any(|known| word.eq_ignore_ascii_case(known)))
}

/// The name of a setting which stands here (`search_path`, `app.tenant`).
pub(super) fn name_at(tokens: &[Token<'_>]) -> Option<String> {
    let mut name = String::new();
    for pair in tokens.chunks(2) {
        match &pair[0] {
            Token::Word(part, _) => name.push_str(part),
            Token::Name { name: part, .. } => name.push_str(part),
            _ => return None,
        }
        if pair.get(1) != Some(&Token::Sign('.')) {
            return Some(name);
        }
        name.push('.');
    }
    None
}

/// For whom a connection is as it was noted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HoldsFor {
    All,
    /// For the request with this number, which left it so. For anybody else it is made sure of first.
    Request(u64),
    Nobody,
}

impl HoldsFor {
    fn only_for(sender: Option<Sender>) -> Self {
        sender.map_or(Self::Nobody, |sender| Self::Request(sender.request))
    }

    fn is_for(self, sender: Option<Sender>) -> bool {
        match self {
            Self::All => true,
            Self::Request(request) => sender.is_some_and(|sender| sender.request == request),
            Self::Nobody => false,
        }
    }
}

/// The settings a connection was left with. One which carries nothing has the ones it began with.
#[derive(Debug)]
pub(super) struct Left {
    /// The ones which can be others than at the start.
    names: BTreeSet<String>,
    /// [`Place::In`] : what they are, as [`GIVES`] takes them. [`Place::Nowhere`] : the server did not say it.
    now: Place,
    holds: HoldsFor,
    pub(super) of_caller: OfCaller,
}

impl Left {
    /// Whether a statement of `sender` which belongs at `place` finds a connection there which carries `left`.
    pub(super) fn is_at(left: Option<&Self>, place: &Place, sender: Option<Sender>) -> bool {
        left.map_or(*place == Place::Home, |left| left.now == *place && left.holds.is_for(sender))
    }

    /// Whether the settings are the ones the connection began with, for everybody.
    pub(super) fn is_home(&self) -> bool {
        self.now == Place::Home && self.holds == HoldsFor::All
    }

    /// Whether the settings are the ones which were noted.
    pub(super) fn is_sure(&self) -> bool {
        self.holds == HoldsFor::All
    }

    /// Whether who the statements run as can be somebody else than at the start.
    pub(super) fn is_somebody_else(&self) -> bool {
        WHO.iter().any(|name| self.names.contains(*name))
    }

    /// What a connection carries which gets its settings back.
    pub(super) fn taken_back(self) -> Option<Box<Self>> {
        let Self { of_caller, .. } = self;
        let is_known = of_caller.is_some();
        is_known.then(|| Box::new(Self { names: BTreeSet::new(), now: Place::Home, holds: HoldsFor::All, of_caller }))
    }

    /// What a connection carries which was given settings.
    pub(super) fn given(of_caller: OfCaller, settings: &Arc<str>) -> Box<Self> {
        let pairs: Vec<(String, String)> = serde_json::from_str(settings).unwrap_or_default();
        let names = pairs.into_iter().map(|(name, _)| name).collect();
        Box::new(Self { names, now: Place::In(Arc::clone(settings)), holds: HoldsFor::All, of_caller })
    }

    /// What a connection carries on which the settings with these names were changed in a transaction : the server is asked for
    /// them once it is over.
    pub(super) fn not_sure(names: BTreeSet<String>, left: Option<Box<Self>>) -> Box<Self> {
        let (now, of_caller) = left.map_or((Place::Home, None), |left| (left.now, left.of_caller));
        Box::new(Self { names, now, holds: HoldsFor::Nobody, of_caller })
    }

    /// What a connection carries on which `sender` changed settings the server does not say : only `sender` finds them there,
    /// and on no other connection.
    pub(super) fn unknown(names: BTreeSet<String>, places: &Places, sender: Option<Sender>) -> Box<Self> {
        if let Some(sender) = sender {
            places.went(sender.request, Place::Nowhere);
        }
        Box::new(Self { names, now: Place::Nowhere, holds: HoldsFor::only_for(sender), of_caller: None })
    }

    /// The names of the settings which are asked for once a text ran which can change `names`, on a connection which carries
    /// `left`.
    pub(super) fn asked(left: Option<&Self>, names: &BTreeSet<String>) -> BTreeSet<String> {
        names.iter().chain(left.iter().flat_map(|left| &left.names)).cloned().collect()
    }

    /// What a connection carries once a text of `sender` ran, which carried `left` before : `said` is what the server answered
    /// to [`ASKS`]. The next statements of `sender` run with the same settings.
    pub(super) fn of(
        said: Vec<Vec<Option<String>>>,
        left: Option<Box<Self>>,
        places: &Places,
        sender: Option<Sender>,
    ) -> Option<Box<Self>> {
        let mut pairs: Vec<(String, String)> = said
            .into_iter()
            .filter_map(|row| match <[Option<String>; 2]>::try_from(row) {
                Ok([Some(name), Some(value)]) => Some((name, value)),
                _ => None,
            })
            .collect();
        pairs.sort_by_cached_key(|(name, _)| (WHO.iter().position(|last| last == name), name.clone()));
        let settings = (!pairs.is_empty()).then(|| serde_json::to_string(&pairs).unwrap_or_default());
        let now = settings.map_or(Place::Home, |settings| Place::In(settings.into()));
        let mut of_caller = left.and_then(|left| left.of_caller);
        if let Some(sender) = sender {
            places.sent(&mut of_caller, sender, now.clone());
        }
        let names: BTreeSet<String> = pairs.into_iter().map(|(name, _)| name).collect();
        (now != Place::Home || of_caller.is_some())
            .then(|| Box::new(Self { names, now, holds: HoldsFor::All, of_caller }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_names_the_settings_it_leaves() {
        let who = ["role", "session_authorization"];
        for (text, names) in [
            ("SET search_path TO two", &["search_path"][..]),
            ("set Search_Path = two, public;", &["search_path"]),
            ("SET SESSION search_path TO two", &["search_path"]),
            ("SET SCHEMA 'two'", &["search_path"]),
            ("SET search_path TO two; SELECT * FROM here", &["search_path"]),
            ("SELECT 1; SET a.b TO 1; SET \"C\".d = '2'", &["a.b", "c.d"]),
            ("SET \"app.tenant\" = '7'", &["app.tenant"]),
            ("/* one */ -- two\nSET /* three */ statement_timeout /* four */ = 5", &["statement_timeout"]),
            ("SET TIME ZONE 'UTC'", &["timezone"]),
            ("SET SESSION TIME ZONE LOCAL", &["timezone"]),
            ("SET NAMES 'UTF8'", &["client_encoding"]),
            ("SET XML OPTION DOCUMENT", &["xmloption"]),
            ("SET ROLE two", &["role"]),
            ("SET SESSION ROLE two", &["role"]),
            ("RESET ROLE", &["role"]),
            ("SET SESSION AUTHORIZATION two", &who),
            ("RESET SESSION AUTHORIZATION", &who),
            ("RESET search_path", &["search_path"]),
            ("RESET app.tenant", &["app.tenant"]),
            ("RESET ALL", &[]),
            ("DISCARD ALL", &[]),
            (
                "SET SESSION CHARACTERISTICS AS TRANSACTION READ ONLY",
                &["default_transaction_deferrable", "default_transaction_isolation", "default_transaction_read_only"],
            ),
            ("SELECT set_config('app.tenant', '7', false)", &["app.tenant"]),
            ("SELECT pg_catalog.set_config ( 'App.Tenant' , f(1, 2)::text , false ), 1", &["app.tenant"]),
            ("SELECT set_config('app.tenant', $1, $2)", &["app.tenant"]),
            ("SELECT set_config($1, $2, false)", &["app.first"]),
            ("SELECT set_config('a.b', '1', true), set_config('a.c', '1', false)", &["a.c"]),
            ("SELECT set_config('a.b'::text, '1', false)", &["a.b"]),
            ("SELECT set_limit(0.8), name FROM here WHERE name % 'two'", &["pg_trgm.similarity_threshold"]),
            ("DO $$ BEGIN SET search_path TO two; END $$", &["search_path"]),
            ("DO $x$ BEGIN IF 1 = 1 THEN SET ROLE two; ELSE RESET a.b; END IF; END $x$", &["a.b", "role"]),
            ("DO $$ BEGIN PERFORM set_config('app.tenant', '7', false); END $$", &["app.tenant"]),
            ("DO $$ BEGIN EXECUTE 'SET search_path TO two'; END $$", &["search_path"]),
            ("DO $$ BEGIN EXECUTE format('SET search_path TO %I', 'two'); END $$", &["search_path"]),
            ("BEGIN; SET search_path TO two; COMMIT", &["search_path"]),
        ] {
            let found = named_in(text, &[Bson::String("app.first".to_owned()), Bson::Int32(1)]);
            let Sets { names: found, has_unknown } = found.unwrap_or_else(|| panic!("{text} : changes nothing"));
            assert_eq!(found.iter().map(String::as_str).collect::<Vec<_>>(), names, "{text}");
            assert!(!has_unknown, "{text}");
        }
    }

    /// A setting whose name is worked out while the text runs is one nobody can ask for by its name.
    #[test]
    fn a_text_can_change_a_setting_without_naming_it() {
        for (text, names) in [
            ("SELECT set_config(name, value, false) FROM of_tenants", &[][..]),
            ("SELECT set_config(lower('App.Tenant'), '7', false)", &[]),
            ("SELECT set_config('app.' || name, '7', false), set_config('a.b', '7', false) FROM here", &["a.b"]),
            ("SELECT set_config($1 || '.tenant', '7', false)", &[]),
            ("SELECT set_config((SELECT name FROM here), '7', false)", &[]),
            ("DO $$ DECLARE a text := 'app.tenant'; BEGIN PERFORM set_config(a, '7', false); END $$", &[]),
            ("DO $$ BEGIN EXECUTE 'SET ' || 'app.tenant' || ' = 7'; END $$", &[]),
            ("DO $$ BEGIN EXECUTE format('SET %I = %L', 'search_path', 'two'); END $$", &[]),
            ("DO $$ BEGIN EXECUTE format('SET app.%I TO %L', 'tenant', '7'); END $$", &[]),
            ("DO $$ BEGIN EXECUTE 'RESET app.' || 'tenant'; END $$", &[]),
            ("DO $$ BEGIN EXECUTE 'SET SESSION ' || a; SET a.b = 1; END $$", &["a.b"]),
        ] {
            let found = named_in(text, &[Bson::String("app".to_owned())]);
            let names = names.iter().map(|name| (*name).to_owned()).collect();
            assert_eq!(found, Some(Sets { names, has_unknown: true }), "{text}");
        }
    }

    /// The body of a function is read as one of a `DO`.
    #[test]
    fn the_body_of_a_function_says_which_settings_it_changes() {
        for (body, names, has_unknown) in [
            ("SELECT set_config('app.tenant', $1, false)", &["app.tenant"][..], false),
            ("SELECT set_config($1, $2, false)", &[], true),
            ("SELECT set_config('app.tenant', $1, false); SELECT 1", &["app.tenant"], false),
            ("SET search_path TO two", &["search_path"], false),
            ("\nBEGIN\n  PERFORM set_config('app.tenant', tenant::text, FALSE);\nEND", &["app.tenant"], false),
            ("BEGIN PERFORM set_config('app.tenant', tenant, is_local); END", &["app.tenant"], false),
            ("DECLARE a int; BEGIN IF a = 1 THEN SET ROLE two; ELSE RESET ROLE; END IF; END", &["role"], false),
            ("BEGIN EXECUTE format('SET ROLE %I', one); END", &["role"], false),
            ("BEGIN PERFORM set_config(name, value, false); END", &[], true),
            ("BEGIN EXECUTE format('SET %s = %L', name, value); END", &[], true),
        ] {
            let names = names.iter().map(|name| (*name).to_owned()).collect();
            assert_eq!(named_in_a_body(body), Some(Sets { names, has_unknown }), "{body}");
        }
        for body in [
            "SELECT 1",
            "BEGIN UPDATE here SET name = 'two'; RETURN 1; END",
            "BEGIN PERFORM set_config('app.tenant', tenant, true); END",
            "BEGIN SET LOCAL search_path TO two; END",
            "BEGIN EXECUTE 'UPDATE ' || a || ' SET b = 1'; INSERT INTO labels VALUES ('Reset'), ('Set'); END",
            "BEGIN EXECUTE 'SET LOCAL ' || a; END",
        ] {
            assert_eq!(named_in_a_body(body), None, "{body}");
        }
    }

    #[test]
    fn a_text_which_leaves_no_setting_is_known() {
        for text in [
            "",
            "SELECT 1",
            "UPDATE here SET name = 'two'",
            "UPDATE here SET (name, role) = ('a', 'b') WHERE id = 1",
            "INSERT INTO here (id) VALUES (1) ON CONFLICT (id) DO UPDATE SET name = 'two'",
            "ALTER ROLE one SET search_path TO two",
            "ALTER TABLE here ALTER COLUMN name SET DEFAULT 'a', SET SCHEMA two",
            "CREATE TABLE a (b int REFERENCES c ON DELETE SET NULL ON UPDATE SET DEFAULT)",
            "CREATE FUNCTION f() RETURNS int LANGUAGE sql SET search_path = '' AS 'SELECT 1'",
            "SET LOCAL search_path TO two",
            "BEGIN; SET LOCAL ROLE two; SELECT 1; COMMIT",
            "SET TRANSACTION READ ONLY",
            "SET CONSTRAINTS ALL DEFERRED",
            "SELECT set_config('app.tenant', '7', true)",
            "SELECT set_config('app.tenant', '7', TRUE), f(set)",
            "SELECT 'SET'",
            "SELECT \"set_config\" FROM here",
            "SELECT * FROM set",
            "-- SET search_path TO two\nSELECT 1",
            "DISCARD PLANS",
            "DISCARD TEMP",
            "SET",
            "SET ;",
            "RESET",
            "SELECT set_config",
            "SELECT set_config(",
            "SELECT set_config()",
            "SELECT set_config($1, 'a', false)",
            "SELECT set_config($0, 'a', false)",
            "INSERT INTO labels VALUES ('Reset'), ('Set ')",
            "SELECT set_limit FROM here",
        ] {
            assert_eq!(named_in(text, &[]), None, "{text}");
        }
    }

    /// Wherever such a statement stands, the look over the text ([`holds_any`]) lets it be read.
    #[test]
    fn a_setting_is_found_wherever_its_statement_stands() {
        let sets = [
            ("SET search_path TO two", "search_path"),
            ("set\tROLE two", "role"),
            ("Reset a.b", "a.b"),
            ("SELECT set_config('a.b', '7', false)", "a.b"),
            ("SELECT 1, pg_catalog.SET_CONFIG('a.b', '7', false)", "a.b"),
        ];
        let around = [
            ("", ""),
            (" \n\t", " ; "),
            (";", ""),
            ("SELECT 1;", "; SELECT 2"),
            ("SELECT \"a\" FROM b WHERE (c = 1) ; ", ""),
            ("/* one */", "/* two */"),
            ("SELECT 1; /* one */\n", ""),
            ("-- one\n", "-- two"),
            ("SELECT 1; -- it's one\r\n  ", ""),
        ];
        // (`{}` : the statement. What stands between quotes has them doubled.)
        let bodies = [
            "DO $${}$$",
            "DO $one$ {}; $one$",
            "DO $$BEGIN {}; END$$",
            "DO $$ DECLARE a int; BEGIN\n\t{};\nEND $$",
            "DO $$ BEGIN IF true THEN\n{}; ELSE {}; END IF; END $$",
            "DO $$ BEGIN LOOP {}; EXIT; END LOOP; END $$",
            "DO $$ BEGIN -- one two\n {}; END $$",
            "DO $$ BEGIN /* one two */ {}; END $$",
            "DO $$ BEGIN PERFORM 1;{}; END $$",
            "DO 'BEGIN {}; END'",
            "DO E'BEGIN\\n{}; END'",
            "DO E'\\nBEGIN\\r\\n\\t{}; END'",
            "DO e'BEGIN PERFORM 1;\\n\\n{}; END'",
            "DO $$ BEGIN EXECUTE '{}'; END $$",
            "DO $$ BEGIN EXECUTE $two$ BEGIN {}; END $two$; END $$",
        ];
        for (sets, name) in sets {
            let name = Some(Sets { names: BTreeSet::from([name.to_owned()]), has_unknown: false });
            for filled in [0, 1, 7, 31, 32, 33] {
                let filled = " ".repeat(filled);
                for (before, after) in around {
                    let text = format!("{filled}{before}{sets}{after}");
                    assert_eq!(named_in(&text, &[]), name, "{text}");
                }
                for body in bodies {
                    let sets = if body.contains('\'') { sets.replace('\'', "''") } else { sets.to_owned() };
                    let text = format!("{filled}{}", body.replace("{}", &sets));
                    assert_eq!(named_in(&text, &[]), name, "{text}");
                }
            }
        }
    }

    /// Most texts are looked over once, and not read : what a statement costs hangs on it.
    #[test]
    fn a_text_which_can_change_no_setting_is_not_read() {
        for text in [
            "",
            "SELECT DISTINCT result, response, discount FROM settings WHERE preset = 1 LIMIT 10 OFFSET 20",
            "SELECT CASE WHEN a THEN 'b' ELSE 'c' END, reset_at FROM offsets",
            "UPDATE here SET name = 'two'",
            "UPDATE \"here\"\n   SET name = 'two'",
            "UPDATE größe SET name = 'two', reset = true -- three",
            "INSERT INTO here (id, name) VALUES (1, 'a') ON CONFLICT (id) DO UPDATE SET name = 'two'",
            "MERGE INTO here USING there ON a = b WHEN MATCHED THEN UPDATE SET name = 'two'",
            "ALTER TABLE here ALTER COLUMN name SET DEFAULT 'a', ALTER COLUMN age SET NOT NULL",
            "CREATE TABLE a (b int REFERENCES c (d) ON DELETE SET NULL)",
            "ALTER FUNCTION f(int) SET search_path = ''",
        ] {
            assert!(!holds_any(text), "{text}");
        }
        // (Of the comments of a text only one in the line before the word matters.)
        assert!(!holds_any("SELECT 1 -- one\n; UPDATE here\nSET name = 'two'"));
        assert!(holds_any("UPDATE here -- one\nSET name = 'two'"));
    }

    /// Who the statements run as comes last, and a setting nobody set is none.
    #[test]
    fn the_settings_of_a_connection_are_noted_in_the_order_they_are_given() {
        let places = Places::new(std::time::Duration::from_secs(600));
        let row = |name: &str, value: Option<&str>| vec![Some(name.to_owned()), value.map(str::to_owned)];
        let said = vec![
            row("app.none", None),
            row("role", Some("two")),
            row("search_path", Some("a, \"B\"")),
            row("session_authorization", Some("one")),
            row("app.tenant", Some("")),
        ];
        let left = Left::of(said, None, &places, None).expect("noted");
        let settings =
            r#"[["app.tenant",""],["search_path","a, \"B\""],["session_authorization","one"],["role","two"]]"#;
        assert_eq!(left.now, Place::In(settings.into()));
        assert!(left.is_somebody_else());
        let given = Left::given(None, &settings.into());
        assert_eq!((given.names.len(), given.is_somebody_else()), (4, true));
        assert!(Left::is_at(Some(&given), &left.now, None));
        assert!(Left::of(vec![row("app.none", None)], None, &places, None).is_none());
        assert!(left.taken_back().is_none());
    }

    /// What was changed in a transaction is asked for once that is over, and what the server does not say is sure for nobody but the
    /// request which left it.
    #[test]
    fn what_is_not_sure_is_asked_for_again() {
        let places = Places::new(std::time::Duration::from_secs(600));
        let of = |request| Some(Sender { request, caller: None });
        let names = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<BTreeSet<_>>();
        let settings = r#"[["search_path","two"]]"#.into();
        let given = Left::given(None, &settings);
        assert!(given.is_sure() && [of(1), of(2), None].iter().all(|one| Left::is_at(Some(&given), &given.now, *one)));

        // (The ones which were known before are asked for as well.)
        let asked = Left::asked(Some(&given), &names(&["app.tenant"]));
        assert_eq!(asked, names(&["app.tenant", "search_path"]));
        let changed = Left::not_sure(asked, Some(given));
        assert!(!changed.is_sure() && !changed.is_home());
        assert!([of(1), None].iter().all(|one| !Left::is_at(Some(&changed), &Place::In(Arc::clone(&settings)), *one)));
        assert_eq!(Left::asked(Some(&changed), &names(&[])), names(&["app.tenant", "search_path"]));
        let row = vec![Some("search_path".to_owned()), Some("two".to_owned())];
        let noted = Left::of(vec![row], Some(changed), &places, of(1)).expect("noted");
        assert!(noted.is_sure() && noted.now == Place::In(Arc::clone(&settings)));
        assert_eq!((places.belongs(None, of(1)), places.belongs(None, of(2))), (Place::In(settings), Place::Home));

        let unknown = Left::unknown(names(&["role"]), &places, of(3));
        assert_eq!((places.belongs(None, of(3)), places.belongs(None, of(4))), (Place::Nowhere, Place::Home));
        assert!(Left::is_at(Some(&unknown), &Place::Nowhere, of(3)) && unknown.is_somebody_else());
        assert!(!Left::is_at(Some(&unknown), &Place::Home, of(4)));
    }
}
