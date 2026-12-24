//! What a text of SQL does to the rows of tables, and which tables it reads ([`read`]) : a statement somebody wrote, the text
//! of a view, the body of a trigger or of a procedure.
//!
//! The text is not understood as a database understands it. It is gone through once, and every word is looked for which begins
//! something that writes rows (`INSERT`, `UPDATE`, `DELETE`, `MERGE`, …), reads them (`FROM`, `JOIN`) or runs something else
//! (`CALL`, a name before a `(`, a text which is run as a statement). What such a word says is taken, wherever it
//! stands : in a batch, between `BEGIN` and `END`, inside a `WITH`. So what is found can be more than what happens (a branch
//! which is not taken), never less : where a text does not say what it writes, [`Does::writes_unknown`] says that.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::LazyLock;

use am_ddl::Kind;

/// What stands for a part of a text nobody knows before it runs (the value of a variable). A name can hold it.
const UNKNOWN: char = '\0';
/// How many texts which are run as statements are inside each other at most, for them to be read.
const DEEPEST: u8 = 5;

/// A name as a text writes it, its parts in small letters, the table (the routine) last : `orders`, `crm.orders`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Name(pub(crate) Vec<String>);

impl Name {
    #[cfg(test)]
    fn of(name: &str) -> Self {
        Self(name.split('.').map(str::to_owned).collect())
    }

    fn last(&self) -> &str {
        self.0.last().map_or("", String::as_str)
    }

    fn is_unknown(&self) -> bool {
        self.0.iter().any(|part| part.contains(UNKNOWN))
    }
}

/// Columns which are written.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Columns {
    All,
    /// By their names, in small letters.
    Some(BTreeSet<String>),
}

/// What happens to rows of a table.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Event {
    Insert,
    Update(Columns),
    Delete,
    /// Every row goes. `cascade` : the ones of the tables which refer to it too.
    Truncate {
        cascade: bool,
    },
    /// A materialized view is made anew : the tables it reads stay as they are.
    Refresh,
}

/// Rows of a table which are written.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Write {
    pub(crate) table: Name,
    pub(crate) event: Event,
}

/// What a text does, as far as it says so itself : what it calls does more.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct Does {
    pub(crate) writes: BTreeSet<Write>,
    /// Tables which are written whose names are put together when it runs : what they start with.
    pub(crate) writes_starting: BTreeSet<Name>,
    /// It writes tables nobody can tell.
    pub(crate) writes_unknown: bool,
    pub(crate) reads: BTreeSet<Name>,
    /// It reads tables nobody can tell.
    pub(crate) reads_unknown: bool,
    /// What it calls : a routine somebody made, or a function every database has.
    pub(crate) calls: BTreeSet<Name>,
    /// What it calls by the name of a function every database has. Somebody can have made one of that name, too : only who
    /// knows what is there can tell.
    pub(crate) maybe_calls: BTreeSet<Name>,
    /// The columns a trigger gives values in the row it runs for (`NEW.slug := …`), besides the ones the statement writes.
    pub(crate) own: Option<Columns>,
    /// The tables and views it makes, changes, renames or removes.
    pub(crate) changed: BTreeMap<Name, Defined>,
    /// It makes, changes or removes something else tables hang together by (a trigger, a routine, a schema), or tables whose
    /// names nobody can tell.
    pub(crate) changes_tables: bool,
    /// It removes, renames or changes a whole database.
    pub(crate) changes_databases: bool,
    /// It makes, changes or removes indexes.
    pub(crate) changes_indexes: bool,
    /// It does something no row of a table shows : whoever leaves it out because it was done before gets something else.
    pub(crate) acts: bool,
    /// It asks what tables are made of (`SHOW`, `DESCRIBE`, `EXPLAIN`, a view of the catalog).
    pub(crate) asks_catalog: bool,
    /// The databases it goes to (`USE shop`), where the next statements of its sender run.
    pub(crate) went: BTreeSet<String>,
    /// It is one statement which writes, and nothing else : when it is refused, no row was written.
    pub(crate) is_one_write: bool,
    /// It ends a transaction which was begun before it ([`commits_earlier`]) : nobody can tell what was written in it.
    pub(crate) ends_earlier: bool,
    /// Nobody knows what it is : it can do anything, in any database.
    pub(crate) is_unknown: bool,
}

/// What becomes of a table or a view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Defined {
    /// It is made, unless it is there.
    MadeIfMissing,
    Removed,
    /// It is made, changed or gets another name.
    Changed,
}

impl Does {
    /// Whether it makes, changes or removes tables, or what they hang together by.
    pub(crate) fn defines(&self) -> bool {
        self.changes_tables || !self.changed.is_empty()
    }

    /// Whether it reads rows and does nothing besides, unless somebody made one of the functions it calls
    /// ([`Self::maybe_calls`]).
    pub(crate) fn is_plain(&self) -> bool {
        self.writes.is_empty()
            && self.writes_starting.is_empty()
            && !self.writes_unknown
            && self.calls.is_empty()
            && !self.defines()
            && !self.changes_indexes
            && !self.ends_earlier
    }
}

/// The table a trigger is on, for the code which asks for its name (`TG_TABLE_NAME`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct On<'a> {
    pub(crate) schema: &'a str,
    pub(crate) table: &'a str,
}

/// Reads statements, one or many.
#[cfg(test)]
pub(crate) fn read(kind: Kind, text: &str, on: Option<On<'_>>) -> Does {
    read_inside(kind, text, on, 0, false)
}

/// Reads statements somebody wrote, one or many, which can be anything a database takes : of a text with a statement nobody
/// knows, nobody can tell what it does.
pub(crate) fn read_any(kind: Kind, text: &str) -> Does {
    let tokens = tokens(kind, text);
    let there = Lists::of_all(&tokens);
    let is_known = are_known(&tokens);
    let ends_earlier = there.has(Lists::COMMITS) && commits_earlier(kind, &tokens);
    let mut does = read_tokens(kind, tokens, there, None, 0, false);
    does.ends_earlier = ends_earlier;
    if !is_known {
        does.is_unknown = true;
        (does.writes_unknown, does.reads_unknown, does.changes_tables, does.acts) = (true, true, true, true);
    }
    does
}

/// Whether a text ends a transaction which was begun before it : what was written in it is seen by everybody from then on.
fn commits_earlier(kind: Kind, tokens: &[Token<'_>]) -> bool {
    // Whether one of its own is open.
    let mut is_begun = false;
    for at in 0..tokens.len() {
        if begins(tokens, at) {
            is_begun = true;
        } else if ends(kind, tokens, at) {
            if !is_begun {
                return true;
            }
            is_begun = false;
        }
    }
    false
}

fn is_word(tokens: &[Token<'_>], at: usize, words: &[&str]) -> bool {
    matches!(tokens.get(at), Some(Token::Word(word, _)) if words.iter().any(|known| word.eq_ignore_ascii_case(known)))
}

/// Whether a transaction is opened here.
fn begins(tokens: &[Token<'_>], at: usize) -> bool {
    is_word(tokens, at, &["START"]) && is_word(tokens, at + 1, &["TRANSACTION"]) || is_word(tokens, at, &["BEGIN"])
}

/// Whether one is committed here. (`END` is the end of a block everywhere but in PostgreSQL.)
fn ends(kind: Kind, tokens: &[Token<'_>], at: usize) -> bool {
    let is_first = || at == 0 || matches!(tokens[at - 1], Token::Sign(';'));
    is_word(tokens, at, &["COMMIT"]) || kind == Kind::PostgreSql && is_word(tokens, at, &["END"]) && is_first()
}

/// Whether a text which opens a transaction would end it as well, had all of it run.
pub(crate) fn ends_its_own(kind: Kind, text: &str) -> bool {
    let tokens = tokens(kind, text);
    let is = |at: usize, words: &[&str]| is_word(&tokens, at, words);
    let mut is_ended = false;
    for at in 0..tokens.len() {
        // (`ROLLBACK TO a` goes back to a point of it.)
        let goes_back = is(at + 1, &["TO"]) || is(at + 1, &["WORK", "TRANSACTION"]) && is(at + 2, &["TO"]);
        if begins(&tokens, at) {
            is_ended = false;
        } else if ends(kind, &tokens, at) || is(at, &["ROLLBACK", "ABORT"]) && !goes_back {
            is_ended = true;
        }
    }
    is_ended
}

/// Whether a text opens a transaction and does nothing in it yet : more of it has to come.
pub(crate) fn only_opens(kind: Kind, text: &str) -> bool {
    let mut is_first = true;
    tokens(kind, text).iter().all(|token| {
        let begins = std::mem::replace(&mut is_first, matches!(token, Token::Sign(';')));
        match token {
            Token::Word(word, _) if begins => {
                ["BEGIN", "START", "SET", "SAVEPOINT"].iter().any(|known| word.eq_ignore_ascii_case(known))
            }
            token => !begins || matches!(token, Token::Sign(';')),
        }
    })
}

/// Whether a transaction of MySQL or MariaDB which is open is still open after a text : all but a few statements end it, as if
/// `COMMIT` stood before them.
pub(crate) fn leaves_open(text: &str) -> bool {
    const PLAIN: [&str; 14] = [
        "SELECT",
        "WITH",
        "VALUES",
        "TABLE",
        "INSERT",
        "UPDATE",
        "DELETE",
        "REPLACE",
        "SHOW",
        "EXPLAIN",
        "DESCRIBE",
        "DESC",
        "SAVEPOINT",
        "RELEASE",
    ];
    let tokens = tokens(Kind::MySql, text);
    let is_any = |word: &str, words: &[&str]| words.iter().any(|known| word.eq_ignore_ascii_case(known));
    let is_autocommit =
        |token: &Token<'_>| matches!(token, Token::Word(word, _) if word.to_ascii_lowercase().ends_with("autocommit"));
    let is_set = |word: &str| is_any(word, &["SET"]) && !tokens.iter().any(is_autocommit);
    let mut is_first = true;
    tokens.iter().all(|token| {
        let begins = std::mem::replace(&mut is_first, matches!(token, Token::Sign(';')));
        match token {
            Token::Word(word, _) if begins => is_any(word, &PLAIN) || is_set(word),
            _ => true,
        }
    })
}

/// Reads what a view, a trigger or a routine does : its body, or the statement which made it (`CREATE …`), as the database
/// keeps it.
pub(crate) fn read_made(kind: Kind, text: &str, on: Option<On<'_>>) -> Does {
    read_inside(kind, text, on, 0, true)
}

fn read_inside(kind: Kind, text: &str, on: Option<On<'_>>, depth: u8, is_made: bool) -> Does {
    let tokens = tokens(kind, text);
    let there = Lists::of_all(&tokens);
    read_tokens(kind, tokens, there, on, depth, is_made)
}

/// `there` : the lists the words of the text are in, all together.
fn read_tokens(kind: Kind, tokens: Vec<Token<'_>>, there: Lists, on: Option<On<'_>>, depth: u8, is_made: bool) -> Does {
    let mut reader = Reader {
        kind,
        on,
        depth,
        is_made,
        assigned: None,
        with: BTreeMap::new(),
        used: None,
        among: Lists::names_of(kind),
        does: Does::default(),
        tokens,
    };
    // (Most texts have neither word.)
    if there.has(Lists::NEW) {
        reader.own_columns();
    }
    if there.has(Lists::AS) {
        reader.names_of_with();
    }
    reader.acts();
    reader.go_through();
    reader.does
}

/// Whether each statement of a text is one which is known : a word which begins none says that nobody can tell what the text
/// does.
fn are_known(tokens: &[Token<'_>]) -> bool {
    let mut begins = true;
    let mut depth = 0_usize;
    for token in tokens {
        match token {
            Token::Sign(';') if depth == 0 => {
                begins = true;
                continue;
            }
            Token::Sign('(') if begins => continue,
            Token::Sign('(') => depth += 1,
            Token::Sign(')') => depth = depth.saturating_sub(1),
            _ => {}
        }
        if begins && !matches!(token, Token::Word(_, lists) if lists.has(Lists::STATEMENTS)) {
            return false;
        }
        begins = false;
    }
    true
}

// ── The pieces of a text ──────────────────────────────────────────────────────────────────────────────────────────

/// A piece of a text. (Comments are none.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Token<'a> {
    /// A key word, a name which is not between quotes, or a number, with the lists of words it is in.
    Word(&'a str, Lists),
    /// A name between quotes. MySQL takes `"…"` for a text, unless it is told otherwise : `is_text` then.
    Name { name: Cow<'a, str>, is_text: bool },
    /// A text between quotes, as the database takes it.
    Text(Cow<'a, str>),
    /// Any other sign.
    Sign(char),
}

/// Whether a character goes on a word.
fn in_word(kind: Kind, character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '_' | '$' | UNKNOWN) || (character == '@' && kind.is_mysql())
}

/// What a byte of a text is, for every database.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Byte {
    /// A letter, a digit or `_` : it goes on with a word.
    Letter,
    /// It can go on with a word, by the database ([`in_word`]) : another sign, or a part of any other letter.
    MaybeLetter,
    Blank,
    /// A sign which is nothing but itself.
    Sign,
    /// What it is depends on what follows it, or on the database.
    Other,
}

const BYTES: [Byte; 256] = {
    let mut bytes = [Byte::MaybeLetter; 256];
    let mut byte = 0_u8;
    while byte.is_ascii() {
        bytes[byte as usize] = match byte {
            b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'_' => Byte::Letter,
            b'$' | b'@' | b'#' | 0 => Byte::MaybeLetter,
            b' ' | b'\t'..=b'\r' => Byte::Blank,
            b'(' | b')' | b',' | b';' | b'.' | b'=' | b'*' | b'+' | b'<' | b'>' | b'|' | b':' | b'?' | b'!' | b'%' => {
                Byte::Sign
            }
            _ => Byte::Other,
        };
        byte += 1;
    }
    bytes
};

/// Where the word ends a text begins with.
fn end_of_word(kind: Kind, text: &str) -> usize {
    let mut end = 0;
    for byte in text.bytes() {
        match BYTES[usize::from(byte)] {
            Byte::Letter => end += 1,
            Byte::MaybeLetter => {
                let rest = &text[end..];
                return end + rest.find(|character| !in_word(kind, character)).unwrap_or(rest.len());
            }
            _ => break,
        }
    }
    end
}

/// The pieces of a text.
pub(crate) fn tokens(kind: Kind, text: &str) -> Vec<Token<'_>> {
    let mut found = Vec::with_capacity(text.len() / 3 + 4);
    let mut rest = text;
    // Inside `/*! … */` of MySQL and MariaDB, which is code.
    let mut in_code_comment = false;
    while let Some(current) = rest.chars().next() {
        // (Most of a text is one of these.)
        let byte = rest.as_bytes()[0];
        match BYTES[usize::from(byte)] {
            Byte::Letter => {
                let end = end_of_word(kind, rest);
                // (Unless it is the start of `N'…'`.)
                if rest.as_bytes().get(end) != Some(&b'\'') {
                    found.push(Token::Word(&rest[..end], Lists::of(rest, end)));
                    rest = &rest[end..];
                    continue;
                }
            }
            Byte::Blank => {
                rest = &rest[1..];
                continue;
            }
            Byte::Sign if !in_code_comment => {
                found.push(Token::Sign(current));
                rest = &rest[1..];
                continue;
            }
            _ => {}
        }
        let after = &rest[current.len_utf8()..];
        let next = after.chars().next();
        if current.is_whitespace() {
            rest = after;
            continue;
        }
        let begins_line_comment = match current {
            // (MySQL takes `5--1` for a number less another one.)
            '-' if next == Some('-') => {
                !kind.is_mysql()
                    || after[1..].chars().next().is_none_or(|next| next.is_whitespace() || next.is_control())
            }
            '#' => kind.is_mysql(),
            _ => false,
        };
        if begins_line_comment {
            rest = rest.find('\n').map_or("", |end| &rest[end..]);
            continue;
        }
        if in_code_comment && rest.starts_with("*/") {
            in_code_comment = false;
            rest = &rest[2..];
            continue;
        }
        if current == '/' && next == Some('*') {
            let inside = &rest[2..];
            let code = inside.strip_prefix('!').or_else(|| inside.strip_prefix("M!")).filter(|_| kind.is_mysql());
            match code {
                Some(code) => {
                    in_code_comment = true;
                    rest = code.trim_start_matches(|character: char| character.is_ascii_digit());
                }
                None => rest = after_comment(inside, kind == Kind::PostgreSql),
            }
            continue;
        }
        if let Some((token, left)) = between_quotes(kind, rest, current, after) {
            found.push(token);
            rest = left;
            continue;
        }
        if in_word(kind, current) {
            let end = end_of_word(kind, rest);
            found.push(Token::Word(&rest[..end], Lists::of(rest, end)));
            rest = &rest[end..];
            continue;
        }
        found.push(Token::Sign(current));
        rest = after;
    }
    found
}

/// What follows a comment, whose inside is given.
fn after_comment(inside: &str, can_hold_others: bool) -> &str {
    let (mut rest, mut open) = (inside, 1_u32);
    while let Some(at) = rest.find(['*', '/']) {
        if rest[at..].starts_with("*/") {
            open -= 1;
            rest = &rest[at + 2..];
            if open == 0 {
                return rest;
            }
        } else if can_hold_others && rest[at..].starts_with("/*") {
            open += 1;
            rest = &rest[at + 2..];
        } else {
            rest = &rest[at + 1..];
        }
    }
    ""
}

/// The text or the name between quotes which begins here (`rest`, whose first character is `current`), and what follows it.
fn between_quotes<'a>(kind: Kind, rest: &'a str, current: char, after: &'a str) -> Option<(Token<'a>, &'a str)> {
    let is_text = |(text, rest)| (Token::Text(text), rest);
    let next = after.chars().next();
    match current {
        '\'' => return Some(is_text(until(after, b'\'', kind.is_mysql()))),
        '"' => {
            let (name, rest) = until(after, b'"', kind.is_mysql());
            return Some((Token::Name { name, is_text: kind.is_mysql() }, rest));
        }
        '`' if kind.is_mysql() => {
            let (name, rest) = until(after, b'`', false);
            return Some((Token::Name { name, is_text: false }, rest));
        }
        '$' if kind == Kind::PostgreSql => {
            // `$tag$ … $tag$`
            let end = after.find('$')?;
            let is_tag = after[..end].chars().all(|character| character.is_alphanumeric() || character == '_')
                && !after.starts_with(|character: char| character.is_ascii_digit());
            let (tag, inside) = (&rest[..end + 2], &after[end + 1..]);
            let close = is_tag.then(|| inside.find(tag))?;
            return Some(match close {
                Some(close) => (Token::Text(Cow::Borrowed(&inside[..close])), &inside[close + tag.len()..]),
                None => (Token::Text(Cow::Borrowed(inside)), ""),
            });
        }
        _ => {}
    }
    // `N'…'`, `E'…'` of PostgreSQL, whose backslashes take the character after them.
    if next != Some('\'') {
        return None;
    }
    match current {
        'e' | 'E' if kind == Kind::PostgreSql => Some(is_text(until(&after[1..], b'\'', true))),
        'n' | 'N' | 'b' | 'B' | 'x' | 'X' => Some(is_text(until(&after[1..], b'\'', kind.is_mysql()))),
        _ => None,
    }
}

/// The text up to the closing quote, which is a part of the text when it is written twice, and what follows it.
fn until(inside: &str, closing: u8, escapes: bool) -> (Cow<'_, str>, &str) {
    let mut said: Option<String> = None;
    let (mut from, mut at) = (0, 0);
    let escape = if escapes { b'\\' } else { closing };
    while let Some(found) = first_of(&inside.as_bytes()[at..], closing, escape) {
        let place = at + found;
        let after = &inside[place + 1..];
        let next = after.chars().next();
        if inside.as_bytes()[place] == b'\\' && escapes && closing != b'\\' {
            let said = said.get_or_insert_with(String::new);
            said.push_str(&inside[from..place]);
            said.push(match next {
                Some('n' | 't' | 'r') => ' ',
                Some(other) => other,
                None => return (Cow::Owned(std::mem::take(said)), ""),
            });
            at = place + 1 + next.map_or(0, char::len_utf8);
            from = at;
        } else if inside.as_bytes().get(place + 1) == Some(&closing) {
            said.get_or_insert_with(String::new).push_str(&inside[from..=place]);
            at = place + 2;
            from = at;
        } else {
            return match said {
                Some(mut said) => {
                    said.push_str(&inside[from..place]);
                    (Cow::Owned(said), after)
                }
                None => (Cow::Borrowed(&inside[..place]), after),
            };
        }
    }
    (Cow::Borrowed(inside), "")
}

/// Where one of two signs stands first, which are one byte each. (That is a part of no other letter.)
fn first_of(text: &[u8], one: u8, other: u8) -> Option<usize> {
    const TOGETHER: usize = 16;
    let is_one = |byte: &u8| *byte == one || *byte == other;
    // (A text can be long : many of its bytes are looked at together.)
    let is_without = |bytes: &&[u8; TOGETHER]| !bytes.iter().fold(false, |found, byte| found | is_one(byte));
    let without = text.as_chunks::<TOGETHER>().0.iter().take_while(is_without).count() * TOGETHER;
    text[without..].iter().position(is_one).map(|at| without + at)
}

// ── What they say ─────────────────────────────────────────────────────────────────────────────────────────────────

/// Words which are the name of no table : most databases keep them for themselves ([`names_among_words`]).
#[rustfmt::skip]
const NO_NAME: [&str; 46] = [
    "SET", "WHERE", "FROM", "ON", "USING", "JOIN", "INNER", "LEFT", "RIGHT", "FULL", "CROSS", "NATURAL",
    "STRAIGHT_JOIN", "VALUES", "SELECT", "DEFAULT", "RETURNING", "WITH", "ORDER", "GROUP", "HAVING", "FOR", "UNION",
    "EXCEPT", "INTERSECT", "WHEN", "THEN", "BEGIN", "END", "IF", "ELSE", "AS", "INTO", "INSERT", "UPDATE", "DELETE",
    "EXECUTE", "RETURN", "DECLARE", "IS", "AND", "OR", "NOT", "BY", "WHILE", "CASE",
];
/// Words which can follow a table and do not say what it is called there ([`NO_NAME`] are none either), unless the database takes
/// them for a name ([`names_among_words`]).
#[rustfmt::skip]
const NO_ALIAS: [&str; 18] = [
    "OUTER", "VALUE", "LIMIT", "OFFSET", "FETCH", "WINDOW", "PARTITION", "USE", "FORCE", "TABLESAMPLE", "MERGE",
    "LOOP", "OVERRIDING", "RESTART", "CONTINUE", "CASCADE", "RESTRICT", "IGNORE",
];
/// The ones of [`NO_NAME`] and [`NO_ALIAS`] a table can be called all the same, or be called so in a statement, without quotes :
/// `SELECT * FROM values` of PostgreSQL, `UPDATE orders log … SET log.state = 1` of MySQL. (The servers were asked for each :
/// `words_tests`.)
#[rustfmt::skip]
fn names_among_words(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::MySql => &[
            "VALUE", "OFFSET", "MERGE", "OVERRIDING", "RESTART", "FULL", "RETURNING", "BEGIN", "END", "EXECUTE",
        ],
        Kind::MariaDb => &[
            "VALUE", "TABLESAMPLE", "MERGE", "OVERRIDING", "RESTART", "FULL", "BEGIN", "END", "EXECUTE",
        ],
        Kind::PostgreSql => &[
            "VALUE", "PARTITION", "USE", "FORCE", "MERGE", "LOOP", "OVERRIDING", "RESTART", "CONTINUE", "CASCADE",
            "RESTRICT", "IGNORE", "SET", "STRAIGHT_JOIN", "VALUES", "BEGIN", "IF", "INSERT", "UPDATE", "DELETE",
            "EXECUTE", "RETURN", "DECLARE", "BY", "WHILE",
        ],
        Kind::MongoDb => &[],
    }
}

/// Words which end what is given to a column.
#[rustfmt::skip]
const AFTER_VALUES: [&str; 22] = [
    "WHERE", "FROM", "RETURNING", "ORDER", "LIMIT", "WHEN", "SELECT", "INSERT", "UPDATE", "DELETE", "MERGE",
    "EXECUTE", "SET", "IF", "ELSE", "END", "BEGIN", "RETURN", "WHILE", "ON", "LOOP", "THEN",
];
/// Words before `INSERT`, `UPDATE` and `DELETE` which say that it is named, not done : when a trigger runs, what a reference
/// does, what somebody may do, or a column which is called so (of a table of PostgreSQL which says who may do what).
#[rustfmt::skip]
const NAMED_AFTER: [&str; 20] = [
    "ON", "AFTER", "BEFORE", "OR", "OF", "FOR", "KEY", "GRANT", "REVOKE", "SELECT", "DISTINCT", "WHERE", "AND", "NOT",
    "BY", "SET", "WHEN", "FROM", "JOIN", "INTO",
];
/// Words before a `(` which call nothing.
#[rustfmt::skip]
const NOT_CALLED: [&str; 34] = [
    "IN", "AND", "OR", "NOT", "EXISTS", "ANY", "ALL", "AS", "ON", "WHERE", "HAVING", "UNION", "INTERSECT", "WHEN",
    "THEN", "ELSE", "CASE", "UNIQUE", "CHECK", "DEFAULT", "BETWEEN", "SELECT", "DISTINCT", "VALUES", "FETCH", "CAST",
    "VARCHAR", "CHAR", "DECIMAL", "NUMERIC", "INT", "WITH", "INTO", "FROM",
];
/// Words before a `(` which call nothing either as a rule. A function somebody made can be called so where the server takes the
/// word for a name. (The servers were asked for each : `words_tests`.)
#[rustfmt::skip]
const RARELY_CALLED: [&str; 41] = [
    "IF", "WHILE", "RETURN", "RETURNS", "OVER", "FILTER", "WITHIN", "KEY", "VALUE", "PARTITION", "ROW", "EXECUTE",
    "FULL", "BEGIN", "BY", "CROSS", "DECLARE", "INSERT", "UPDATE", "DELETE", "INNER", "IS", "JOIN", "LEFT", "RIGHT",
    "LIKE", "NATURAL", "OPEN", "SET", "STRAIGHT_JOIN", "EXCEPT", "INTERVAL", "LIMIT", "OFFSET", "PRIMARY",
    "REFERENCES", "RETURNING", "SOME", "USING", "END", "MERGE",
];

/// Words which end a list of tables.
#[rustfmt::skip]
const AFTER_A_LIST: [&str; 20] = [
    "SET", "WHERE", "GROUP", "ORDER", "HAVING", "LIMIT", "UNION", "EXCEPT", "INTERSECT", "RETURNING", "WINDOW",
    "SELECT", "INSERT", "UPDATE", "DELETE", "MERGE", "WHEN", "FETCH", "BEGIN", "FROM",
];
/// Words a statement can follow without a `;`.
#[rustfmt::skip]
const BEFORE_A_STATEMENT: [&str; 13] = [
    "BEGIN", "THEN", "ELSE", "LOOP", "DO", "AS", "IS", "END", "EXPLAIN", "ANALYZE", "ATOMIC", "DECLARE", "VERBOSE",
];
/// The words [`Reader::go_through`] looks for : what each begins reads rows, writes them, or runs something else.
#[rustfmt::skip]
const LOOKED_FOR: [&str; 25] = [
    "INSERT", "REPLACE", "UPDATE", "DELETE", "MERGE", "TRUNCATE", "COPY", "LOAD", "REFRESH", "INTO", "FROM", "JOIN",
    "STRAIGHT_JOIN", "USING", "TABLE", "CREATE", "ALTER", "DROP", "RENAME", "USE", "CALL", "EXECUTE", "PREPARE", "DO",
    "OPEN",
];

/// The texts something can be, with [`UNKNOWN`] for each part nobody knows.
type Texts = Vec<String>;

/// A table of a list of tables, and what it is called there.
type Reference = (Name, Option<String>);

/// Whether a table of a list goes by a name there : `UPDATE orders SET … FROM sales.orders`.
fn is_called((table, alias): &Reference, name: &str) -> bool {
    alias.as_deref().unwrap_or_else(|| table.last()) == name
}

/// Words which begin a statement whose answer is all it gives.
#[rustfmt::skip]
const ONLY_ANSWERS: [&str; 38] = [
    "SELECT", "WITH", "VALUES", "TABLE", "SHOW", "DESCRIBE", "DESC", "EXPLAIN", "HELP", "DECLARE", "SET", "USE",
    "BEGIN", "START", "COMMIT", "ROLLBACK", "SAVEPOINT", "RELEASE", "END", "ABORT", "IF", "ELSE", "ELSIF", "ELSEIF",
    "WHILE", "LOOP", "FOR", "CASE", "RETURN", "FETCH", "OPEN", "CLOSE", "DEALLOCATE", "CALL", "EXECUTE", "DO",
    "CHECKSUM", "PREPARE",
];
/// Words a statement begins with, of any of the databases.
#[rustfmt::skip]
const STATEMENTS: [&str; 74] = [
    "SELECT", "WITH", "INSERT", "UPDATE", "DELETE", "MERGE", "REPLACE", "TRUNCATE", "COPY", "LOAD", "CALL", "EXECUTE",
    "DO", "BEGIN", "DECLARE", "CREATE", "ALTER", "DROP", "RENAME", "REFRESH", "TABLE", "VALUES", "SET", "SHOW",
    "DESCRIBE", "DESC", "EXPLAIN", "USE", "COMMIT", "ROLLBACK", "START", "SAVEPOINT", "RELEASE", "END", "ABORT",
    "VACUUM", "ANALYZE", "ANALYSE", "REINDEX", "CLUSTER", "CHECKPOINT", "GRANT", "REVOKE", "LOCK", "UNLOCK",
    "COMMENT", "RESET", "DISCARD", "LISTEN", "UNLISTEN", "NOTIFY", "PREPARE", "DEALLOCATE", "FETCH", "MOVE", "CLOSE",
    "OPEN", "OPTIMIZE", "CHECK", "CHECKSUM", "REPAIR", "FLUSH", "KILL", "HANDLER", "HELP", "IF", "ELSE", "WHILE",
    "RETURN", "ELSIF", "ELSEIF", "CASE", "LOOP", "FOR",
];
/// Words which can say in the middle of a statement that it does something no row shows : the ones of a sequence of MariaDB
/// (`NEXT VALUE FOR numbers`) and of a file (`INTO OUTFILE`).
const CAN_ACT: [&str; 2] = ["VALUE", "INTO"];
/// What the names of functions start with every database has which do something besides what they answer : they count on, they
/// lock, they tell somebody, another server runs what they are given, or the answer is about the statement before.
#[rustfmt::skip]
const ACTING: [&str; 39] = [
    // PostgreSQL.
    "nextval", "setval", "currval", "lastval", "set_config", "pg_advisory", "pg_try_advisory", "pg_notify", "pg_terminate_backend",
    "pg_cancel_backend", "pg_reload_conf", "pg_rotate_logfile", "pg_switch_wal", "pg_create_", "pg_drop_", "pg_replication_",
    "pg_logical_", "pg_stat_reset", "pg_file_", "pg_promote", "pg_backup_", "pg_start_backup", "pg_stop_backup", "lo_import",
    "lo_export", "lo_create", "lo_unlink", "lo_put", "lo_from_bytea", "dblink", "cron.",
    // MySQL and MariaDB.
    "get_lock", "release_lock", "release_all_locks", "is_free_lock", "is_used_lock", "last_insert_id", "found_rows", "row_count",
];

/// Functions every database has (or none has under that name), in order : they write nothing, and nobody has to look for one
/// somebody made.
#[rustfmt::skip]
const OF_THE_DATABASE: [&str; 180] = [
    "abs", "acos", "ascii", "asin", "atan", "atan2", "avg", "bit_length", "bool_and", "bool_or", "btrim", "cast",
    "ceil", "ceiling", "char_length", "character_length", "chr", "coalesce", "concat", "concat_ws", "convert", "cos",
    "cot", "count", "curdate", "current_date", "current_schema", "current_setting", "current_time",
    "current_timestamp", "current_user", "curtime", "database", "date", "date_add", "date_diff", "date_format",
    "date_part", "date_sub", "date_trunc", "datediff", "day", "dayname", "dayofmonth", "dayofweek", "dayofyear",
    "decode", "degrees", "dense_rank", "elt", "encode", "exp", "extract", "field", "find_in_set", "first_value",
    "floor", "format", "from_unixtime", "gen_random_uuid", "generate_series", "greatest", "group_concat", "hex",
    "hour", "ifnull", "initcap", "instr", "isnull", "json_agg", "json_array", "json_arrayagg", "json_build_object",
    "json_contains", "json_extract", "json_object", "json_object_agg", "json_objectagg", "json_query", "json_set",
    "json_table", "json_unquote", "json_value", "jsonb_agg", "jsonb_array_elements", "jsonb_build_object",
    "jsonb_object_agg", "jsonb_set", "lag", "last_day", "last_value", "lead", "least", "left", "length", "ln",
    "locate", "log", "log10", "lower", "lpad", "ltrim", "make_date", "make_interval", "max", "md5", "min", "minute",
    "mod", "month", "monthname", "now", "nth_value", "ntile", "nullif", "numrange", "nvl", "nvl2", "octet_length",
    "percent_rank", "percentile_cont", "pi", "position", "pow", "power", "quarter", "radians", "rand", "random",
    "rank", "regexp_matches", "regexp_replace", "regexp_substr", "repeat", "replace", "reverse", "right", "round",
    "row_number", "row_to_json", "rpad", "rtrim", "schema", "second", "sha1", "sha2", "sign", "sin", "split_part",
    "sqrt", "str_to_date", "string_agg", "substr", "substring", "substring_index", "sum", "sysdate", "tan", "time",
    "timestampdiff", "to_char", "to_date", "to_json", "to_jsonb", "to_number", "to_timestamp", "trim", "trunc",
    "ucase", "unhex", "unix_timestamp", "unnest", "upper", "user", "utc_timestamp", "uuid", "version", "week",
    "weekday", "year",
];

/// The lists of words a word is in, a bit for each of them. Every word of a text is looked up once : the text of a statement is
/// read with the request which sends it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Lists(u32);

impl Lists {
    const NONE: Self = Self(0);
    const NO_NAME: Self = Self(1);
    const NO_ALIAS: Self = Self(1 << 1);
    const AFTER_VALUES: Self = Self(1 << 2);
    const AFTER_A_LIST: Self = Self(1 << 3);
    const NAMED_AFTER: Self = Self(1 << 4);
    const NOT_CALLED: Self = Self(1 << 5);
    const RARELY_CALLED: Self = Self(1 << 6);
    const ONLY_ANSWERS: Self = Self(1 << 7);
    const STATEMENTS: Self = Self(1 << 8);
    const BEFORE_A_STATEMENT: Self = Self(1 << 9);
    const LOOKED_FOR: Self = Self(1 << 10);
    const CAN_ACT: Self = Self(1 << 11);
    const AS: Self = Self(1 << 12);
    const NEW: Self = Self(1 << 13);
    const COMMITS: Self = Self(1 << 14);

    /// The one of [`names_among_words`].
    const fn names_of(kind: Kind) -> Self {
        match kind {
            Kind::MySql => Self(1 << 15),
            Kind::MariaDb => Self(1 << 16),
            Kind::PostgreSql => Self(1 << 17),
            Kind::MongoDb => Self::NONE,
        }
    }

    /// Every list with its words.
    fn all() -> impl Iterator<Item = (Self, &'static [&'static str])> {
        let lists: [(Self, &[&str]); 15] = [
            (Self::NO_NAME, &NO_NAME),
            (Self::NO_ALIAS, &NO_ALIAS),
            (Self::AFTER_VALUES, &AFTER_VALUES),
            (Self::AFTER_A_LIST, &AFTER_A_LIST),
            (Self::NAMED_AFTER, &NAMED_AFTER),
            (Self::NOT_CALLED, &NOT_CALLED),
            (Self::RARELY_CALLED, &RARELY_CALLED),
            (Self::ONLY_ANSWERS, &ONLY_ANSWERS),
            (Self::STATEMENTS, &STATEMENTS),
            (Self::BEFORE_A_STATEMENT, &BEFORE_A_STATEMENT),
            (Self::LOOKED_FOR, &LOOKED_FOR),
            (Self::CAN_ACT, &CAN_ACT),
            (Self::AS, &["AS"]),
            (Self::NEW, &["NEW"]),
            (Self::COMMITS, &["COMMIT", "END"]),
        ];
        let kinds = [Kind::MySql, Kind::MariaDb, Kind::PostgreSql];
        lists.into_iter().chain(kinds.map(|kind| (Self::names_of(kind), names_among_words(kind))))
    }

    /// The ones the word is in a text begins with, which has so many bytes : in small letters or in others.
    fn of(text: &str, length: usize) -> Self {
        /// Four times as many as there are words, so that most have the one they fall on for themselves.
        const PLACES: usize = 1 << 10;
        type Places = [(u128, Lists); PLACES];
        /// The place of a word : the one it falls on, or the next one which is free.
        fn place_of(places: &Places, word: u128) -> usize {
            #[expect(clippy::cast_possible_truncation, reason = "both halves are taken, then the highest bits")]
            let falls_on = {
                let halves = word as u64 ^ ((word >> 64) as u64).rotate_left(29);
                (halves.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (u64::BITS - PLACES.ilog2())) as usize
            };
            let is_its_own = |place: &usize| matches!(places[*place].0, there if there == word || there == 0);
            (falls_on..PLACES).chain(0..falls_on).find(is_its_own).unwrap_or_default()
        }
        static WORDS: LazyLock<Box<Places>> = LazyLock::new(|| {
            let mut places = Box::new([(0, Lists::NONE); PLACES]);
            for (list, words) in Lists::all() {
                for word in words.iter().filter_map(|word| as_number(word, word.len())) {
                    let place = &mut places[place_of(&places, word)];
                    *place = (word, Lists(place.1.0 | list.0));
                }
            }
            places
        });
        as_number(text, length).map_or(Self::NONE, |word| WORDS[place_of(&WORDS, word)].1)
    }

    /// The ones the words of a text are in, all together.
    fn of_all(tokens: &[Token<'_>]) -> Self {
        tokens.iter().fold(Self::NONE, |all, token| match token {
            Token::Word(_, lists) => Self(all.0 | lists.0),
            _ => all,
        })
    }

    /// Whether the word is in one of these.
    const fn has(self, lists: Self) -> bool {
        self.0 & lists.0 != 0
    }
}

/// The word a text begins with, which has so many bytes, in small letters as a number. `None` for one which is longer than every
/// word of the lists.
///
/// (The bit which makes a small letter of a capital one is set in every byte. No two signs a word can have differ in it alone.)
fn as_number(text: &str, length: usize) -> Option<u128> {
    const MOST: usize = size_of::<u128>();
    const SMALL: u128 = u128::from_le_bytes([0x20; MOST]);
    if length == 0 || length > MOST {
        return None;
    }
    let word = if let Some(letters) = text.as_bytes().first_chunk::<MOST>() {
        // (Without what follows it.)
        u128::from_le_bytes(*letters) & (u128::MAX >> (8 * (MOST - length)))
    } else {
        let mut letters = [0; MOST];
        letters[..length].copy_from_slice(&text.as_bytes()[..length]);
        u128::from_le_bytes(letters)
    };
    Some(word | SMALL)
}

struct Reader<'a> {
    kind: Kind,
    on: Option<On<'a>>,
    depth: u8,
    /// It is the text something was made with ([`read_made`]).
    is_made: bool,
    tokens: Vec<Token<'a>>,
    /// The variables, each with where what is given to it begins : they are looked for once a text is run, which can be made of
    /// them.
    assigned: Option<Vec<(String, usize)>>,
    /// What the names of `WITH` stand for.
    with: BTreeMap<String, BTreeSet<Name>>,
    /// The database which is gone to (`USE shop`) : the names which follow are looked for there.
    used: Option<String>,
    /// The words which can be the name of a table here all the same ([`names_among_words`]).
    among: Lists,
    does: Does,
}

impl<'a> Reader<'a> {
    fn word(&self, at: usize) -> Option<&'a str> {
        match self.tokens.get(at) {
            Some(Token::Word(word, _)) => Some(word),
            _ => None,
        }
    }

    /// Whether the word at `at` is in one of these lists.
    fn is_in(&self, at: usize, lists: Lists) -> bool {
        matches!(self.tokens.get(at), Some(Token::Word(_, found)) if found.has(lists))
    }

    fn follows_in(&self, at: usize, lists: Lists) -> bool {
        at.checked_sub(1).is_some_and(|before| self.is_in(before, lists))
    }

    fn is(&self, at: usize, word: &str) -> bool {
        self.word(at).is_some_and(|found| found.eq_ignore_ascii_case(word))
    }

    fn is_any(&self, at: usize, words: &[&str]) -> bool {
        self.word(at).is_some_and(|found| words.iter().any(|word| found.eq_ignore_ascii_case(word)))
    }

    fn sign(&self, at: usize) -> Option<char> {
        match self.tokens.get(at) {
            Some(Token::Sign(sign)) => Some(*sign),
            _ => None,
        }
    }

    fn follows_any(&self, at: usize, words: &[&str]) -> bool {
        at.checked_sub(1).is_some_and(|before| self.is_any(before, words))
    }

    fn follows_sign(&self, at: usize, sign: char) -> bool {
        at.checked_sub(1).is_some_and(|before| self.sign(before) == Some(sign))
    }

    /// Goes past these words, in any order.
    fn past(&self, mut at: usize, words: &[&str]) -> usize {
        while self.is_any(at, words) {
            at += 1;
        }
        at
    }

    /// Where what follows a parenthesis begins, which opens at `at`.
    fn after_parenthesis(&self, at: usize) -> usize {
        let mut open = 0_usize;
        for (place, token) in self.tokens.iter().enumerate().skip(at) {
            match token {
                Token::Sign('(') => open += 1,
                Token::Sign(')') => {
                    open = open.saturating_sub(1);
                    if open == 0 {
                        return place + 1;
                    }
                }
                _ => {}
            }
        }
        self.tokens.len()
    }

    /// The name which begins at `at`, and where what follows it begins.
    fn name(&self, at: usize) -> Option<(Name, usize)> {
        self.name_or(at, Lists::NONE)
    }

    /// The name of a table (or of something else a database has) which has to stand at `at` : a word is one there which is none
    /// elsewhere.
    fn named(&self, at: usize) -> Option<(Name, usize)> {
        self.name_or(at, self.among)
    }

    /// The name which begins at `at`, which can be one of these words too.
    fn name_or(&self, at: usize, words: Lists) -> Option<(Name, usize)> {
        let mut parts = Vec::new();
        let after = self.parts_of_name(at, words, |part| parts.push(part.to_lowercase()))?;
        Some((Name(parts), after))
    }

    /// Where what follows the name of a table begins which has to stand at `at` ([`Self::named`]).
    fn after_named(&self, at: usize) -> Option<usize> {
        self.parts_of_name(at, self.among, |_| {})
    }

    /// Gives each part of the name which begins at `at`, which can be one of these words too, and where what follows it begins.
    fn parts_of_name(&self, at: usize, words: Lists, mut give: impl FnMut(&str)) -> Option<usize> {
        let part = |at: usize| match self.tokens.get(at)? {
            // (`log.changes` : whatever stands before a point is a name.)
            Token::Word(_, lists)
                if lists.has(Lists::NO_NAME) && !lists.has(words) && self.sign(at + 1) != Some('.') =>
            {
                None
            }
            // (A number is no name, but MySQL has names which start as one.)
            Token::Word(word, _) if word.starts_with(|first: char| first.is_ascii_digit()) => {
                (self.kind.is_mysql() && word.contains(|character: char| !character.is_ascii_digit())).then_some(*word)
            }
            Token::Word(word, _) => Some(*word),
            Token::Name { name, .. } => Some(name.as_ref()),
            _ => None,
        };
        give(part(at)?);
        let mut at = at + 1;
        while self.sign(at) == Some('.') {
            // (`orders.*`)
            let Some(next) = part(at + 1).or_else(|| self.word(at + 1)) else { break };
            give(next);
            at += 2;
        }
        Some(at)
    }

    /// What the thing at `at` is called there (`orders AS o`), and where what follows begins.
    fn alias(&self, at: usize) -> (Option<String>, usize) {
        let from = if self.is(at, "AS") { at + 1 } else { at };
        // (`orders LEFT JOIN …` : such a word goes on with the statement. None does before a comma.)
        let is_name = self.sign(from + 1) == Some(',');
        let goes_on =
            (self.is_in(at, Lists::NO_ALIAS) || self.is_in(at, Lists::NO_NAME)) && !self.is_in(at, self.among);
        if goes_on && from == at && !is_name {
            return (None, at);
        }
        match if is_name { self.name_or(from, Lists::NO_NAME) } else { self.named(from) } {
            Some((Name(parts), after)) if parts.len() == 1 => (parts.into_iter().next(), after),
            _ => (None, at),
        }
    }

    /// Goes past what can stand before a table : `ONLY orders`, `LATERAL (SELECT …)`, `TABLE orders`,
    /// `{ OJ orders LEFT OUTER JOIN … }`.
    fn before_table(&self, mut at: usize) -> usize {
        loop {
            // (Only PostgreSQL keeps these two for itself : elsewhere a table can be called so.)
            let is_said = self.is(at, "TABLE")
                || self.is_any(at, &["ONLY", "LATERAL"])
                    && (self.kind == Kind::PostgreSql || self.sign(at + 1) == Some('('));
            at += match self.sign(at) {
                Some('{') if self.is(at + 1, "OJ") => 2,
                _ if is_said => 1,
                _ => return at,
            };
        }
    }

    /// The tables of a list which begins at `at` (what follows `FROM`, or `UPDATE` of MySQL), and where the list ends.
    fn references(&self, mut at: usize) -> (Vec<Reference>, usize) {
        let mut found = Vec::new();
        loop {
            at = self.before_table(at);
            if self.sign(at) == Some('(') {
                // Tables between parentheses, or a query : what it reads is found on its own.
                if !self.is_any(at + 1, &["SELECT", "WITH", "VALUES"]) {
                    found.extend(self.references(at + 1).0);
                }
                at = self.alias(self.after_parenthesis(at)).1;
            } else if let Some((name, after)) = self.named(at) {
                at = after;
                if self.sign(at) == Some('(') {
                    // A function which gives rows : it is called.
                    at = self.after_parenthesis(at);
                    at = self.alias(at).1;
                } else {
                    if self.sign(at) == Some('*') {
                        at += 1;
                    }
                    let (alias, after) = self.alias(at);
                    at = after;
                    found.push((name, alias));
                }
            }
            // The next one of the list, past what says how they are joined.
            let mut open = 0_usize;
            loop {
                match self.tokens.get(at) {
                    None | Some(Token::Sign(';')) => return (found, at),
                    Some(Token::Sign('(')) => open += 1,
                    Some(Token::Sign(')')) if open == 0 => return (found, at),
                    Some(Token::Sign(')')) => open -= 1,
                    Some(Token::Sign(',')) if open == 0 => break,
                    Some(Token::Word(word, lists)) if open == 0 => {
                        if ["JOIN", "STRAIGHT_JOIN"].iter().any(|join| word.eq_ignore_ascii_case(join)) {
                            break;
                        }
                        if lists.has(Lists::AFTER_A_LIST) {
                            return (found, at);
                        }
                    }
                    _ => {}
                }
                at += 1;
            }
            at += 1;
        }
    }

    /// The tables which are read between two places.
    fn read_between(&self, places: Range<usize>) -> BTreeSet<Name> {
        let begins = |at: &usize| self.is_any(*at, &["FROM", "JOIN", "STRAIGHT_JOIN"]);
        places.filter(begins).flat_map(|at| self.references(at + 1).0).map(|(name, _)| name).collect()
    }

    /// Where a word is, from `at` on, in the same statement and no deeper.
    fn next(&self, at: usize, word: &str) -> Option<usize> {
        let mut open = 0_usize;
        for (place, token) in self.tokens.iter().enumerate().skip(at) {
            match token {
                Token::Sign('(') => open += 1,
                Token::Sign(')') => open = open.checked_sub(1)?,
                Token::Sign(';') if open == 0 => return None,
                Token::Word(found, _) if open == 0 && found.eq_ignore_ascii_case(word) => return Some(place),
                _ => {}
            }
        }
        None
    }

    /// Notes what the names of `WITH` stand for : `WITH old AS (SELECT … FROM orders)`.
    fn names_of_with(&mut self) {
        let mut with = BTreeMap::new();
        for at in 1..self.tokens.len() {
            if !self.is(at, "AS") {
                continue;
            }
            let opens = self.past(at + 1, &["NOT", "MATERIALIZED"]);
            if self.sign(opens) != Some('(') {
                continue;
            }
            // `old`, `old (id, name)`
            let mut named = at - 1;
            if self.sign(named) == Some(')') {
                while named > 0 && self.sign(named) != Some('(') {
                    named -= 1;
                }
                named = named.saturating_sub(1);
            }
            if let Some((Name(parts), _)) = self.named(named)
                && let [name] = parts.as_slice()
            {
                with.insert(name.clone(), self.read_between(opens..self.after_parenthesis(opens)));
            }
        }
        self.with = with;
    }

    /// Notes rows which are written. `among` : the tables of the statement, by what they are called there.
    fn write(&mut self, name: &Name, among: &[Reference], event: &Event) {
        let named = match among.iter().find(|table| is_called(table, name.last())) {
            Some((table, _)) if name.0.len() == 1 => table,
            _ => name,
        };
        if named.0.len() == 1
            && let Some(tables) = self.with.get(named.last()).cloned()
        {
            // What a `WITH` names : the rows of its tables.
            for table in tables.iter().filter(|table| *table != named) {
                self.write(table, &[], event);
            }
            return;
        }
        let table = named.last();
        // A variable.
        if table.starts_with('@') || table.is_empty() {
            return;
        }
        if !named.is_unknown() {
            self.does.writes.insert(Write { table: self.placed(named.clone()), event: event.clone() });
            return;
        }
        let (start, before) = (table.split(UNKNOWN).next().unwrap_or_default(), &named.0[..named.0.len() - 1]);
        if before.iter().any(|part| part.contains(UNKNOWN)) || (before.is_empty() && start.is_empty()) {
            self.does.writes_unknown = true;
            return;
        }
        let mut parts = before.to_vec();
        parts.push(start.to_owned());
        self.does.writes_starting.insert(self.placed(Name(parts)));
    }

    /// A name with the database it is looked for in, once the text went to another one.
    fn placed(&self, Name(mut parts): Name) -> Name {
        if let Some(used) = self.used.as_ref().filter(|_| parts.len() < 2) {
            parts.insert(0, used.clone());
        }
        Name(parts)
    }

    /// Notes a table which is read.
    fn reads(&mut self, name: Name) {
        if name.is_unknown() {
            self.does.reads_unknown = true;
        } else if !name.last().starts_with('@') {
            self.does.asks_catalog |= is_of_catalog(self.kind, &name);
            // (What a `WITH` names stays without a database.)
            let name = if name.0.len() == 1 && self.with.contains_key(name.last()) { name } else { self.placed(name) };
            self.does.reads.insert(name);
        }
    }

    /// Whether one of [`CAN_ACT`] says there that something is done no row shows.
    fn does_act(&self, at: usize) -> bool {
        // `NEXT VALUE FOR numbers`, `SELECT … INTO OUTFILE`
        (self.is(at, "VALUE") && self.is(at + 1, "FOR") && self.follows_any(at, &["NEXT", "PREVIOUS"]))
            || (self.is(at, "INTO") && self.is_any(at + 1, &["OUTFILE", "DUMPFILE"]))
    }

    /// Notes whether it does something no row shows, and how many statements it is.
    fn acts(&mut self) {
        let mut begins = true;
        let (mut open, mut statements) = (0_usize, 0_usize);
        let mut writes = false;
        for at in 0..self.tokens.len() {
            match self.sign(at) {
                Some(';') if open == 0 => {
                    begins = true;
                    continue;
                }
                Some('(') if begins => continue,
                Some('(') => open += 1,
                Some(')') => open = open.saturating_sub(1),
                _ => {}
            }
            if begins {
                statements += 1;
                writes = self.is_any(at, &["INSERT", "UPDATE", "DELETE", "MERGE"]);
                self.does.asks_catalog |= self.is_any(at, &["SHOW", "DESCRIBE", "DESC", "EXPLAIN", "HELP"]);
            }
            // (What the body of a routine begins with says nothing : it is read for what it writes.)
            self.does.acts |= (begins && !self.is_made && !self.is_in(at, Lists::ONLY_ANSWERS))
                || (self.is_in(at, Lists::CAN_ACT) && self.does_act(at));
            begins = false;
        }
        self.does.is_one_write = statements == 1 && writes;
    }

    /// The tables or views which are made, changed or removed by what begins at `at` (`CREATE`, `ALTER`, `DROP`, `RENAME`), the
    /// first word after it which says of what being at `of`. `None` when it is something else, or nobody can tell.
    fn changed(&self, at: usize, of: usize) -> Option<Vec<(Name, Defined)>> {
        let whole = |at: usize| self.named(at).filter(|(name, _)| !name.is_unknown());
        let mut changed = Vec::new();
        // `RENAME TABLE a TO b, c TO d`
        if self.is(at, "RENAME") {
            let mut from = self.past(at + 1, &["TABLE", "TABLES"]);
            loop {
                let (name, after) = whole(from)?;
                changed.push((name, Defined::Changed));
                if self.sign(after) != Some(',') && !self.is(after, "TO") {
                    return Some(changed);
                }
                from = after + 1;
            }
        }
        let of = self.past(of, &["RECURSIVE", "UNLOGGED", "FOREIGN", "MATERIALIZED"]);
        if !self.is_any(of, &["TABLE", "VIEW"]) {
            return None;
        }
        let from = self.past(of + 1, &["IF", "NOT", "EXISTS", "ONLY", "CONCURRENTLY"]);
        let becomes = match () {
            () if self.is(at, "DROP") => Defined::Removed,
            () if self.is(at, "CREATE") && self.is(from - 1, "EXISTS") => Defined::MadeIfMissing,
            () => Defined::Changed,
        };
        let (first, mut after) = whole(from)?;
        changed.push((first.clone(), becomes));
        // `DROP TABLE a, b`
        while self.is(at, "DROP") && self.sign(after) == Some(',') {
            let (name, next) = whole(after + 1)?;
            changed.push((name, becomes));
            after = next;
        }
        if !self.is(at, "ALTER") {
            return Some(changed);
        }
        // `ALTER TABLE ALL IN TABLESPACE …`
        if self.is(from, "ALL") && self.is(from + 1, "IN") {
            return None;
        }
        // Another one gets its name, or its rows : `RENAME TO b`, `EXCHANGE PARTITION p WITH TABLE b`.
        let renamed = self.next(after, "RENAME").map(|at| at + 1).filter(|at| match self.kind {
            Kind::MySql | Kind::MariaDb => !self.is_any(*at, &["COLUMN", "INDEX", "KEY"]),
            _ => self.is(*at, "TO"),
        });
        let renamed = renamed.map(|at| self.past(at, &["TO", "AS"]));
        let exchanged = self.next(after, "EXCHANGE").map(|at| self.next(at, "TABLE").map_or(usize::MAX, |of| of + 1));
        for other in [renamed, exchanged].into_iter().flatten() {
            let (Name(mut other), _) = whole(other)?;
            if other.len() == 1 {
                // (It is where the first one is.)
                let mut parts = first.0.clone();
                parts.pop();
                parts.append(&mut other);
                other = parts;
            }
            changed.push((Name(other), Defined::Changed));
        }
        Some(changed)
    }

    /// Notes the columns of its own row a trigger gives values.
    fn own_columns(&mut self) {
        for at in 0..self.tokens.len() {
            if !self.is(at, "NEW") || self.follows_sign(at, '.') {
                continue;
            }
            let Some((Name(mut parts), after)) = self.name(at) else { continue };
            // (`IF NEW.state = 'sent'` is taken for one too.)
            let is_given = self.sign(after) == Some('=')
                || (self.sign(after) == Some(':') && self.sign(after + 1) == Some('='))
                || self.follows_any(at, &["INTO"]);
            match (is_given, parts.len(), &mut self.does.own) {
                (false, ..) => {}
                (true, 2, None) => self.does.own = Some(Columns::Some(parts.pop().into_iter().collect())),
                (true, 2, Some(Columns::Some(columns))) => columns.extend(parts.pop()),
                (true, 2, Some(Columns::All)) => {}
                // The whole row (`NEW := prepared`).
                _ => self.does.own = Some(Columns::All),
            }
        }
    }

    /// Whether a word which begins a statement is named here, not done ([`NAMED_AFTER`]).
    fn is_named(&self, at: usize) -> bool {
        self.follows_in(at, Lists::NAMED_AFTER) || self.follows_sign(at, ',') || self.follows_sign(at, '.')
    }

    fn go_through(&mut self) {
        let mut at = 0;
        // The table of the last `INSERT` : what follows can say that a row which is there is updated.
        let mut inserted: Option<Name> = None;
        while at < self.tokens.len() {
            let (word, lists) = match self.tokens[at] {
                Token::Word(word, lists) => (word, lists),
                Token::Name { .. } => {
                    at = self.called(at);
                    continue;
                }
                Token::Text(_) | Token::Sign(_) => {
                    at += 1;
                    continue;
                }
            };
            if lists.has(Lists::RARELY_CALLED) && self.sign(at + 1) == Some('(') && !self.follows_sign(at, '.') {
                self.does.maybe_calls.insert(Name(vec![word.to_lowercase()]));
            }
            if !lists.has(Lists::LOOKED_FOR) {
                at = self.called(at);
                continue;
            }
            let is_named = self.is_named(at);
            match word.to_ascii_uppercase().as_str() {
                "INSERT" if !is_named && self.sign(at + 1) != Some('(') => at = self.insert(at, &mut inserted),
                "REPLACE" if self.kind.is_mysql() && !is_named && self.sign(at + 1) != Some('(') => {
                    let from = self.past(at + 1, &["LOW_PRIORITY", "DELAYED", "INTO"]);
                    if let Some((name, after)) = self.named(from) {
                        self.write(&name, &[], &Event::Delete);
                        self.write(&name, &[], &Event::Insert);
                        inserted = None;
                        at = after;
                    } else {
                        self.does.writes_unknown |= self.begins(at);
                        at += 1;
                    }
                }
                "UPDATE" => at = self.update(at, is_named, inserted.as_ref()),
                "DELETE" if !is_named => at = self.delete(at),
                "MERGE" if !is_named && self.sign(at + 1) != Some('(') => {
                    let from = self.before_table(self.past_into(self.past(at + 1, self.before_target())));
                    match self.named(from) {
                        Some((name, after)) => {
                            for event in [Event::Insert, Event::Update(Columns::All), Event::Delete] {
                                self.write(&name, &[], &event);
                            }
                            at = after;
                        }
                        None => at = self.unknown_target(from),
                    }
                }
                "TRUNCATE" if !is_named && self.sign(at + 1) != Some('(') => at = self.truncate(at),
                "COPY" if self.kind == Kind::PostgreSql && self.begins(at) => {
                    if let Some((name, after)) = self.named(at + 1) {
                        let after = if self.sign(after) == Some('(') { self.after_parenthesis(after) } else { after };
                        if self.is(after, "FROM") {
                            self.write(&name, &[], &Event::Insert);
                            // (What follows is a file.)
                            at = after + 1;
                        } else {
                            self.reads(name);
                        }
                    }
                    at += 1;
                }
                "LOAD" if self.kind.is_mysql() && self.is_any(at + 1, &["DATA", "XML"]) => {
                    match self.next(at, "TABLE").and_then(|into| self.named(into + 1)) {
                        Some((name, _)) => self.write(&name, &[], &Event::Insert),
                        None => self.does.writes_unknown = true,
                    }
                    at += 1;
                }
                "REFRESH" if self.is(at + 1, "MATERIALIZED") => {
                    if let Some((name, after)) = self.named(self.past(at + 2, &["VIEW", "CONCURRENTLY"])) {
                        self.write(&name, &[], &Event::Refresh);
                        at = after;
                    } else {
                        at += 1;
                    }
                }
                // `SELECT … INTO made FROM …`
                "INTO" if !self.is_any(at + 1, self.no_table_after_into()) => {
                    let is_postgresql = self.kind == Kind::PostgreSql;
                    let before: &[&str] = if is_postgresql { &["TEMP", "TEMPORARY", "UNLOGGED", "TABLE"] } else { &[] };
                    // (A table of this connection alone.)
                    let is_own = is_postgresql && self.is_any(at + 1, &["TEMP", "TEMPORARY"]);
                    if let Some((name, after)) = self.named(self.past(at + 1, before)) {
                        // (`SELECT … INTO NEW.slug`)
                        if !is_own && (name.0.len() != 2 || name.0[0] != "new") {
                            self.write(&name, &[], &Event::Insert);
                        }
                        at = after;
                    } else {
                        at += 1;
                    }
                }
                "FROM" | "JOIN" | "STRAIGHT_JOIN" | "USING" => {
                    for (name, _) in self.references(at + 1).0 {
                        self.reads(name);
                    }
                    at += 1;
                }
                "TABLE" if self.begins(at) || self.follows_sign(at, '(') || self.follows_any(at, &["CHECKSUM"]) => {
                    at += 1;
                    // (`CHECKSUM TABLE a, b` of MySQL)
                    while let Some((name, after)) = self.named(at) {
                        self.reads(name);
                        if self.sign(after) != Some(',') {
                            break;
                        }
                        at = after + 1;
                    }
                }
                // (What made it is done.)
                "CREATE" | "ALTER" if self.is_made && at == 0 => at += 1,
                "CREATE" | "ALTER" | "DROP" | "RENAME" if self.begins(at) => {
                    let kept =
                        ["OR", "REPLACE", "UNIQUE", "ONLINE", "OFFLINE", "GLOBAL", "LOCAL", "FULLTEXT", "SPATIAL"];
                    let of = self.past(at + 1, &kept);
                    let is_of_its_own = self.is_any(of, &["TEMP", "TEMPORARY"]);
                    // (What follows the last ones is a part of a table which is named already.)
                    #[rustfmt::skip]
                    let is_apart = self.is_any(of, &[
                        "USER", "ROLE", "STATISTICS", "SYSTEM", "COLUMN", "CONSTRAINT", "PERIOD",
                    ]);
                    // (`ALTER INDEX sales.i …`, `CREATE INDEX i ON sales`)
                    let is_index = self.is(of, "INDEX");
                    self.does.changes_indexes |= is_index;
                    self.does.changes_databases |= self.is(of, "DATABASE") && !self.is(at, "CREATE");
                    if !is_of_its_own && !is_apart && !is_index {
                        match self.changed(at, of) {
                            Some(changed) => {
                                for (name, becomes) in changed {
                                    let name = self.placed(name);
                                    let noted = self.does.changed.entry(name).or_insert(becomes);
                                    *noted = becomes.max(*noted);
                                }
                            }
                            None => self.does.changes_tables = true,
                        }
                    }
                    at += 1;
                }
                "USE" if self.kind.is_mysql() && self.begins(at) => {
                    match self.named(at + 1).filter(|(name, _)| name.0.len() == 1) {
                        Some((Name(mut parts), after)) => {
                            self.does.went.extend(parts.last().cloned());
                            self.used = parts.pop();
                            at = after;
                        }
                        None => at += 1,
                    }
                }
                "CALL" if self.begins(at) => {
                    // (Whatever stands there is a name : `CALL left(1)` of PostgreSQL.)
                    if let Some((name, after)) = self.name_or(at + 1, Lists::NO_NAME) {
                        self.calls(name);
                        at = after;
                    } else {
                        at += 1;
                    }
                }
                "EXECUTE" if !is_named => at = self.execute(at),
                "PREPARE" if self.kind.is_mysql() && self.is(at + 2, "FROM") => {
                    self.run_text(at + 3);
                    at += 3;
                }
                "DO" if self.kind == Kind::PostgreSql && self.begins(at) => {
                    let block = self.tokens[at..].iter().take(5).find_map(|token| match token {
                        Token::Text(text) if text.len() > 12 => Some(text.clone().into_owned()),
                        _ => None,
                    });
                    if let Some(block) = block {
                        self.inside(&block);
                    }
                    at += 1;
                }
                "OPEN" if self.kind == Kind::PostgreSql => {
                    if let Some(of) = self.next(at, "FOR").filter(|of| *of <= at + 5) {
                        let of = self.past(of + 1, &["EXECUTE"]);
                        if !self.is_any(of, &["SELECT", "WITH"]) {
                            self.run_text(of);
                        }
                    }
                    at += 1;
                }
                _ => at = self.called(at),
            }
        }
    }

    /// Whether a statement begins at `at`.
    fn begins(&self, at: usize) -> bool {
        at == 0
            || self.follows_sign(at, ';')
            || self.follows_sign(at, ')')
            || self.follows_sign(at, '>')
            || self.follows_sign(at, ':')
            || self.follows_in(at, Lists::BEFORE_A_STATEMENT)
    }

    /// What can stand between `INSERT`, `UPDATE`, `DELETE`, `MERGE` and what is written. (Elsewhere a table can be called so.)
    fn before_target(&self) -> &'static [&'static str] {
        if self.kind.is_mysql() { &["IGNORE", "LOW_PRIORITY", "HIGH_PRIORITY", "DELAYED"] } else { &[] }
    }

    /// Goes past an `INTO`.
    fn past_into(&self, at: usize) -> usize {
        at + usize::from(self.is(at, "INTO"))
    }

    /// What can follow an `INTO` which no table follows.
    fn no_table_after_into(&self) -> &'static [&'static str] {
        match self.kind {
            // (`LOAD DATA … INTO TABLE a` is read where it begins.)
            Kind::MySql | Kind::MariaDb => &["OUTFILE", "DUMPFILE", "TABLE"],
            Kind::PostgreSql => &["STRICT"],
            _ => &[],
        }
    }

    /// Something is written whose name is not where it should be : it is a query (its tables are written), or nobody knows.
    fn unknown_target(&mut self, at: usize) -> usize {
        if self.sign(at) == Some('(') {
            let after = self.after_parenthesis(at);
            let tables = self.read_between(at..after);
            self.does.writes_unknown |= tables.is_empty();
            for table in tables {
                for event in [Event::Insert, Event::Update(Columns::All), Event::Delete] {
                    self.write(&table, &[], &event);
                }
                self.reads(table);
            }
            return after;
        }
        self.does.writes_unknown = true;
        at.max(1)
    }

    fn insert(&mut self, at: usize, inserted: &mut Option<Name>) -> usize {
        // The row of a `MERGE` (`WHEN NOT MATCHED THEN INSERT VALUES (…)`, `INSERT DEFAULT VALUES`).
        if self.follows_any(at, &["THEN"]) && self.is_any(at + 1, &["VALUES", "DEFAULT", "OVERRIDING"]) {
            return at + 1;
        }
        let from = self.before_table(self.past_into(self.past(at + 1, self.before_target())));
        let Some((name, after)) = self.named(from) else {
            // (A column can be called `insert`.)
            let is_statement = from > at + 1 || self.begins(at);
            return if is_statement { self.unknown_target(from).max(at + 1) } else { at + 1 };
        };
        self.write(&name, &[], &Event::Insert);
        *inserted = Some(name);
        // (A list of columns, no call.)
        if self.sign(after) == Some('(') { self.after_parenthesis(after) } else { after }
    }

    /// The columns which are given something from `at` on (what follows `SET`), each with the table it says it is of. `None`
    /// when it is not said as usual.
    fn columns(&self, mut at: usize) -> Option<Vec<(Option<String>, String)>> {
        let mut columns = Vec::new();
        loop {
            if self.sign(at) == Some('(') {
                let after = self.after_parenthesis(at);
                let mut inside = at + 1;
                while inside < after - 1 {
                    let (Name(mut parts), next) = self.named(inside)?;
                    columns.push((None, parts.pop()?));
                    inside = next + 1;
                }
                at = after;
            } else {
                let (Name(mut parts), after) = self.named(at)?;
                let column = parts.pop()?;
                if column.starts_with('@') || column.contains(UNKNOWN) {
                    return None;
                }
                columns.push((parts.pop(), column));
                at = after;
            }
            // Past what it is given.
            let (mut open, mut cases) = (0_usize, 0_usize);
            loop {
                match self.tokens.get(at) {
                    None | Some(Token::Sign(';')) => return Some(columns),
                    Some(Token::Sign('(' | '[')) => open += 1,
                    Some(Token::Sign(')')) if open == 0 => return Some(columns),
                    Some(Token::Sign(')' | ']')) => open = open.saturating_sub(1),
                    Some(Token::Sign(',')) if open == 0 => break,
                    Some(Token::Word(word, lists)) if open == 0 => {
                        if word.eq_ignore_ascii_case("CASE") {
                            cases += 1;
                        } else if cases > 0 {
                            cases -= usize::from(word.eq_ignore_ascii_case("END"));
                        } else if lists.has(Lists::AFTER_VALUES) && !self.follows_any(at, &["DISTINCT"]) {
                            return Some(columns);
                        }
                    }
                    _ => {}
                }
                at += 1;
            }
            at += 1;
        }
    }

    fn update(&mut self, at: usize, is_named: bool, inserted: Option<&Name>) -> usize {
        // `ON CONFLICT … DO UPDATE SET`, `ON DUPLICATE KEY UPDATE` : the row which was to be inserted is there.
        let of_insert = if self.follows_any(at, &["DO"]) && self.is(at + 1, "SET") {
            Some(at + 2)
        } else if self.follows_any(at, &["KEY"]) && at > 1 && self.is(at - 2, "DUPLICATE") {
            Some(at + 1)
        } else {
            None
        };
        if let (Some(from), Some(name)) = (of_insert, inserted) {
            let columns = self.columns(from).map(|columns| columns.into_iter().map(|(_, column)| column).collect());
            self.write(name, &[], &Event::Update(columns.map_or(Columns::All, Columns::Some)));
            return at + 1;
        }
        // `THEN UPDATE SET` of a `MERGE`. (`UPDATE set AS s SET …` : a table of PostgreSQL can be called so.)
        let is_no_statement =
            self.is(at + 1, "SET") && self.follows_any(at, &["THEN", "DO"]) && !self.is(at + 2, "SET");
        if is_named || is_no_statement {
            return at + 1;
        }
        let from = self.before_table(self.past(at + 1, self.before_target()));
        // (MySQL has a list there, which can begin with a query, or between parentheses.)
        let after = self.after_named(from);
        if after.is_none() && !self.kind.is_mysql() {
            // (A column can be called `update`.)
            let is_statement = from > at + 1 || self.sign(from) == Some('(') || self.begins(at);
            return if is_statement { self.unknown_target(from).max(at + 1) } else { at + 1 };
        }
        // (`UPDATE set AS set SET …` of PostgreSQL)
        let listed = after.map_or(from, |after| match self.is(after, "AS") {
            true => self.alias(after).1,
            false => after,
        });
        let Some(set) = self.next(listed, "SET") else {
            // (`UPDATE` is no statement here, or one nobody can read.)
            let is_statement = self.begins(at);
            self.does.writes_unknown |= is_statement;
            return at + 1;
        };
        let columns = self.columns(set + 1);
        let of = |table: Option<&Reference>| -> Columns {
            let Some(columns) = &columns else { return Columns::All };
            let is_of = |qualifier: &str| table.is_none_or(|table| is_called(table, qualifier));
            let own = columns.iter().filter(|(qualifier, _)| qualifier.as_deref().is_none_or(is_of));
            Columns::Some(own.map(|(_, column)| column.clone()).collect())
        };
        if self.kind.is_mysql() {
            // Any of the tables of the list can be written.
            let (tables, _) = self.references(from);
            self.does.writes_unknown |= tables.is_empty();
            let is_one = tables.len() == 1;
            // (A column of a table nobody finds in the list can be of each.)
            let is_found = |(qualifier, _): &(Option<String>, String)| {
                qualifier.as_deref().is_none_or(|named| tables.iter().any(|table| is_called(table, named)))
            };
            let all_found = is_one || columns.as_ref().is_none_or(|columns| columns.iter().all(is_found));
            for table in &tables {
                let columns = if all_found { of((!is_one).then_some(table)) } else { Columns::All };
                if columns != Columns::Some(BTreeSet::new()) {
                    self.write(&table.0, &[], &Event::Update(columns));
                }
            }
            // (What a query of the list reads is found on its own.)
            return at + 1;
        }
        if let Some((name, after)) = self.named(from) {
            self.write(&name, &[], &Event::Update(of(None)));
            return after;
        }
        at + 1
    }

    /// Notes what is written of the tables of a list. (Only MySQL looks for the target there.)
    fn write_among(&mut self, target: &Name, among: &[Reference], event: &Event) {
        if !self.kind.is_mysql() {
            return self.write(target, &[], event);
        }
        if among.is_empty() || among.iter().any(|table| is_called(table, target.last())) {
            return self.write(target, among, event);
        }
        // (One nobody finds there can be each of them.)
        for (table, _) in among {
            self.write(table, &[], event);
        }
    }

    fn delete(&mut self, at: usize) -> usize {
        let mut from = self.past(at + 1, self.before_target());
        // (MySQL has one word more there. A table can be called so.)
        while self.kind.is_mysql() && self.is(from, "QUICK") && !matches!(self.sign(from + 1), Some(',' | '.')) {
            from = self.past(from + 1, self.before_target());
        }
        let says_from = self.is(from, "FROM");
        let from = self.before_table(from + usize::from(says_from));
        if self.sign(from) == Some('(') {
            return self.unknown_target(from);
        }
        let mut targets = Vec::new();
        let mut after = from;
        while let Some((name, next)) = self.named(after) {
            targets.push(name);
            // `orders.*`
            after = if self.sign(next) == Some('.') { next + 2 } else { next };
            if self.sign(after) == Some('*') {
                after += 1;
            }
            if self.sign(after) != Some(',') {
                break;
            }
            after += 1;
        }
        if targets.is_empty() {
            // `WHEN MATCHED THEN DELETE` of a `MERGE`, or nothing anybody can read.
            self.does.writes_unknown |= says_from;
            return at + 1;
        }
        let list = self.next(after, if says_from { "USING" } else { "FROM" });
        let among = list.map(|list| self.references(list + 1).0).unwrap_or_default();
        for target in &targets {
            self.write_among(target, &among, &Event::Delete);
        }
        after
    }

    fn truncate(&mut self, at: usize) -> usize {
        // `ALTER TABLE … TRUNCATE PARTITION` : the table changes.
        if self.is(at + 1, "PARTITION") && self.kind.is_mysql() {
            self.does.changes_tables = true;
            return at + 2;
        }
        let mut from = self.before_table(at + 1);
        let cascade = self.next(from, "CASCADE").is_some();
        let mut is_read = false;
        while let Some((name, after)) = self.named(from) {
            is_read = true;
            self.write(&name, &[], &Event::Truncate { cascade });
            from = if self.sign(after) == Some('*') { after + 1 } else { after };
            if self.sign(from) != Some(',') {
                break;
            }
            from = self.before_table(from + 1);
        }
        self.does.writes_unknown |= !is_read;
        from.max(at + 1)
    }

    /// Notes what is called.
    fn calls(&mut self, name: Name) {
        let whole = name.0.join(".");
        self.does.acts |= ACTING
            .iter()
            .any(|start| if start.contains('.') { whole.starts_with(start) } else { name.last().starts_with(start) });
        self.does.asks_catalog |= ["pg_", "to_reg"].iter().any(|start| name.last().starts_with(start));
        let name = self.placed(name);
        self.does.calls.insert(name);
    }

    /// What stands at `at` is a name before a `(` : it is called. Gives where to go on.
    fn called(&mut self, at: usize) -> usize {
        // (Most of what stands in a text is neither : nothing is made for it.)
        let is_no_call = self.is_in(at, Lists::NOT_CALLED) || self.is_in(at, Lists::RARELY_CALLED);
        let Some(after) = self.parts_of_name(at, Lists::NONE, |_| {}).filter(|_| !is_no_call) else { return at + 1 };
        if self.sign(after) != Some('(') {
            return after;
        }
        let Some((name, after)) = self.name(at) else { return at + 1 };
        if name.is_unknown() {
            self.runs_anything();
        } else if name.0.len() == 1 && OF_THE_DATABASE.binary_search(&name.last()).is_ok() {
            self.does.maybe_calls.insert(name);
        } else {
            self.calls(name);
        }
        after
    }

    fn execute(&mut self, at: usize) -> usize {
        // `CREATE TRIGGER … EXECUTE FUNCTION note_change()`
        if self.is_any(at + 1, &["FUNCTION", "PROCEDURE"]) {
            if let Some((name, after)) = self.name(at + 2) {
                self.calls(name);
                return after;
            }
            return at + 1;
        }
        // (What `PREPARE` of MySQL made was read there.)
        if self.kind == Kind::PostgreSql {
            self.run_text(at + 1);
        }
        at + 1
    }

    /// What is given to the variables, wherever it is.
    fn assignments(&self) -> Vec<(String, usize)> {
        let mut assigned = Vec::new();
        let variable = |at: usize| self.word(at).map(str::to_lowercase);
        for at in 0..self.tokens.len() {
            // `sql := …`, `sql text := …`
            if self.sign(at) == Some(':') && self.sign(at + 1) == Some('=') {
                let is_begin = |at: usize| {
                    matches!(self.sign(at), Some(';' | '>'))
                        || self.is_any(at, &["DECLARE", "BEGIN", "THEN", "ELSE", "LOOP", "IS", "AS", "SET", "SELECT"])
                };
                let begin = (0..at).rev().find(|at| is_begin(*at)).map_or(0, |begin| begin + 1);
                let is_mysql = self.kind.is_mysql() && at > 0;
                assigned.extend(variable(if is_mysql { at - 1 } else { begin }).map(|name| (name, at + 2)));
            } else if self.sign(at) == Some('=') && at > 0 {
                let is_local = self.word(at - 1).is_some_and(|word| word.starts_with('@'));
                let is_set = at > 1 && (self.is(at - 2, "SET") || self.sign(at - 2) == Some(','));
                let begins_there = at > 1 && self.kind == Kind::PostgreSql && self.begins(at - 1);
                if is_local || is_set || begins_there {
                    assigned.extend(variable(at - 1).map(|name| (name, at + 1)));
                }
            } else if self.is(at, "DEFAULT") && matches!(self.tokens.get(at + 1), Some(Token::Text(_))) {
                let begin = (0..at).rev().find(|at| self.sign(*at) == Some(';') || self.is_any(*at, &["DECLARE"]));
                assigned.extend(variable(begin.map_or(0, |begin| begin + 1)).map(|name| (name, at + 1)));
            } else if self.is(at, "INTO") {
                // `SELECT CONCAT(…) INTO @sql`
                let selected =
                    (0..at).rev().take_while(|at| self.sign(*at) != Some(';')).find(|at| self.is(*at, "SELECT"));
                if let (Some(selected), Some(name)) = (selected, variable(at + 1))
                    && self.texts(selected + 1).1 == at
                {
                    assigned.push((name, selected + 1));
                }
            }
        }
        assigned
    }

    /// The texts which what begins at `at` can be, which is run or named by what is called.
    fn said(&mut self, at: usize) -> Texts {
        if self.assigned.is_none() {
            self.assigned = Some(self.assignments());
        }
        self.texts(at).0
    }

    /// A text which begins at `at` is run as a statement.
    fn run_text(&mut self, at: usize) {
        let texts = self.said(at);
        if texts.is_empty() {
            self.runs_anything();
        }
        for text in texts {
            self.inside(&text);
        }
    }

    /// Something is run nobody can tell.
    fn runs_anything(&mut self) {
        (self.does.writes_unknown, self.does.reads_unknown) = (true, true);
    }

    /// Reads a text which is run by this one.
    fn inside(&mut self, text: &str) {
        let begins = text.trim_start();
        if begins.starts_with(UNKNOWN) || self.depth >= DEEPEST {
            return self.runs_anything();
        }
        #[rustfmt::skip]
        let Does {
            writes, writes_starting, writes_unknown, reads, reads_unknown, calls, maybe_calls, own: _, changed, changes_tables, changes_databases, changes_indexes, acts,
            asks_catalog, went, is_one_write: _, ends_earlier: _, is_unknown,
        } = read_inside(self.kind, text, self.on, self.depth + 1, false);
        self.does.writes.extend(writes);
        self.does.writes_starting.extend(writes_starting);
        self.does.writes_unknown |= writes_unknown;
        self.does.reads.extend(reads);
        self.does.reads_unknown |= reads_unknown;
        self.does.calls.extend(calls);
        self.does.maybe_calls.extend(maybe_calls);
        self.does.changed.extend(changed);
        self.does.changes_tables |= changes_tables;
        self.does.changes_indexes |= changes_indexes;
        self.does.changes_databases |= changes_databases;
        self.does.acts |= acts;
        self.does.asks_catalog |= asks_catalog;
        self.does.is_unknown |= is_unknown;
        self.does.went.extend(went);
    }

    /// The texts which what begins at `at` can be, and where what follows it begins. None when it is no text.
    fn texts(&self, at: usize) -> (Texts, usize) {
        self.texts_of(at, &mut Vec::new())
    }

    /// [`Self::texts`], for what is given to the variables of `of`.
    fn texts_of(&self, mut at: usize, of: &mut Vec<String>) -> (Texts, usize) {
        let mut said: Texts = vec![String::new()];
        loop {
            let (parts, after) = self.part_of_text(at, of);
            said = if parts.len() == 1 || said.iter().all(String::is_empty) {
                said.iter().flat_map(|said| parts.iter().map(move |part| format!("{said}{part}"))).collect()
            } else {
                // (More than one way to go on : nobody follows them all.)
                said.iter().map(|said| format!("{said}{UNKNOWN}")).collect()
            };
            at = after;
            // `'…'::text`
            while self.sign(at) == Some(':') && self.sign(at + 1) == Some(':') {
                at = self.name(at + 2).map_or(at + 3, |(_, after)| after);
                if self.sign(at) == Some('(') {
                    at = self.after_parenthesis(at);
                }
            }
            if self.sign(at) == Some('|') && self.sign(at + 1) == Some('|') {
                at += 2;
            } else {
                return (said, at);
            }
        }
    }

    /// What is between the commas of a parenthesis which opens at `at`.
    fn arguments(&self, at: usize) -> Vec<usize> {
        let end = self.after_parenthesis(at);
        let mut begins = vec![at + 1];
        let mut open = 0_usize;
        for place in at + 1..end.saturating_sub(1) {
            match self.sign(place) {
                Some('(') => open += 1,
                Some(')') => open = open.saturating_sub(1),
                Some(',') if open == 0 => begins.push(place + 1),
                _ => {}
            }
        }
        begins
    }

    /// One part of a text which is put together of several.
    fn part_of_text(&self, at: usize, of: &mut Vec<String>) -> (Texts, usize) {
        let unknown = || vec![UNKNOWN.to_string()];
        // (The only text it can be.)
        let one = |(texts, _): (Texts, usize)| -> String {
            match <[String; 1]>::try_from(texts) {
                Ok([text]) => text,
                Err(_) => UNKNOWN.to_string(),
            }
        };
        match self.tokens.get(at) {
            Some(Token::Text(text)) => (vec![text.clone().into_owned()], at + 1),
            Some(Token::Name { name, is_text: true }) => (vec![name.clone().into_owned()], at + 1),
            Some(Token::Sign('(')) => (self.texts_of(at + 1, of).0, self.after_parenthesis(at)),
            Some(Token::Word(number, _)) if number.starts_with(|first: char| first.is_ascii_digit()) => {
                (vec![(*number).to_owned()], at + 1)
            }
            Some(Token::Word(..) | Token::Name { .. }) => {
                let Some((name, after)) = self.name(at) else { return (unknown(), at + 1) };
                if self.sign(after) == Some('(') {
                    let arguments = self.arguments(after);
                    let end = self.after_parenthesis(after);
                    let mut argument = |place: usize| {
                        arguments.get(place).map_or_else(|| UNKNOWN.to_string(), |at| one(self.texts_of(*at, of)))
                    };
                    let text = match name.last() {
                        "concat" => (0..arguments.len()).map(argument).collect(),
                        "concat_ws" => {
                            let between = argument(0);
                            (1..arguments.len()).map(argument).collect::<Vec<_>>().join(&between)
                        }
                        "format" => {
                            let format = argument(0);
                            formatted(&format, &(1..arguments.len()).map(argument).collect::<Vec<_>>())
                        }
                        #[rustfmt::skip]
                        "quote_ident" | "quote_literal" | "cast" | "convert" | "to_char" | "lower" | "upper" | "trim" | "ltrim"
                        | "rtrim" | "coalesce" | "ifnull" => argument(0),
                        "chr" | "char" => " ".to_owned(),
                        _ => UNKNOWN.to_string(),
                    };
                    return (vec![text], end);
                }
                let of_trigger = match (name.last(), self.on) {
                    ("tg_table_name" | "tg_relname", Some(on)) => Some(on.table),
                    ("tg_table_schema", Some(on)) => Some(on.schema),
                    _ => None,
                };
                if let Some(text) = of_trigger {
                    return (vec![text.to_owned()], after);
                }
                let variable = name.last().to_owned();
                if name.0.len() > 1 || of.contains(&variable) {
                    return (unknown(), after);
                }
                let given: Vec<usize> =
                    self.assigned.iter().flatten().filter(|(name, _)| *name == variable).map(|(_, at)| *at).collect();
                of.push(variable);
                let mut texts: Texts = given.into_iter().flat_map(|at| self.texts_of(at, of).0).collect();
                of.pop();
                // What goes on with what it was says nothing by itself.
                if texts.len() > 1 {
                    texts.retain(|text| !text.trim_start().starts_with(UNKNOWN));
                }
                if texts.is_empty() { (unknown(), after) } else { (texts, after) }
            }
            _ => (unknown(), at + 1),
        }
    }
}

/// `format` of PostgreSQL : `%I`, `%L`, `%s`, `%2$I`, `%%`.
fn formatted(format: &str, arguments: &[String]) -> String {
    let mut said = String::with_capacity(format.len());
    let mut rest = format;
    let mut next = 0;
    while let Some(at) = rest.find('%') {
        said.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let end =
            rest.find(|character: char| character.is_ascii_alphabetic() || character == '%').unwrap_or(rest.len());
        let how = &rest[..end];
        let kind = rest[end..].chars().next();
        rest = rest.get(end + 1..).unwrap_or_default();
        if kind == Some('%') {
            said.push('%');
            continue;
        }
        let place = how.split_once('$').and_then(|(place, _)| place.parse::<usize>().ok());
        let argument = arguments.get(place.map_or(next, |place| place.saturating_sub(1)));
        next = place.unwrap_or(next + 1);
        match argument {
            // A text between quotes is no name.
            Some(argument) if kind == Some('L') => {
                said.push('\'');
                said.push_str(&argument.replace('\'', "''"));
                said.push('\'');
            }
            Some(argument) => said.push_str(argument),
            None => said.push(UNKNOWN),
        }
    }
    said.push_str(rest);
    said
}

/// Whether a name is one of what a database says of itself.
fn is_of_catalog(kind: Kind, name: &Name) -> bool {
    const SCHEMAS: [&str; 5] = ["information_schema", "pg_catalog", "performance_schema", "sys", "mysql"];
    name.0.iter().rev().skip(1).any(|part| SCHEMAS.contains(&part.as_str()))
        || (kind == Kind::PostgreSql && name.last().starts_with("pg_"))
}

/// Every word which means something here, for the test which asks the servers what they take each for.
#[cfg(test)]
pub(super) fn words() -> BTreeSet<&'static str> {
    #[rustfmt::skip]
    let others = [
        "LATERAL", "ONLY", "TABLE", "OUTFILE", "DUMPFILE", "STRICT", "TEMP", "TEMPORARY", "UNLOGGED", "LOW_PRIORITY",
        "HIGH_PRIORITY", "DELAYED", "QUICK", "STATISTICS", "RECURSIVE", "MATERIALIZED", "INDEX", "LOCK", "ROWS", "EXCLUDE",
        "NOWAIT", "SKIP", "SYSTEM", "NEW", "OLD", "OUTPUT", "MINUS", "OPTION", "APPLY", "PIVOT", "UNPIVOT", "CONNECT", "START",
        "QUALIFY", "LOG", "PRINT", "EXEC",
    ];
    let lists: [&[&'static str]; 8] =
        [&NO_NAME, &NO_ALIAS, &AFTER_VALUES, &NAMED_AFTER, &NOT_CALLED, &RARELY_CALLED, &ONLY_ANSWERS, &others];
    lists.into_iter().flatten().copied().collect()
}

#[cfg(test)]
pub(super) fn functions_of_the_database() -> impl Iterator<Item = &'static str> {
    OF_THE_DATABASE.into_iter()
}

#[cfg(test)]
#[path = "sql_tests.rs"]
mod tests;
