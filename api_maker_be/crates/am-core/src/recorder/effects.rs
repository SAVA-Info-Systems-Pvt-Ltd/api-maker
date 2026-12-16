//! What a statement of a recorded change does to what a server holds : the tables (collections), their columns, their
//! indexes, the schemas and the databases it makes, renames or removes. A run of a migration script asks the server
//! whether each of them is there ([`super::state`]) before the statement runs, so the script is safe to run again and
//! again : what is there already is left as it is, what is missing is made.
//!
//! Only the start of a statement is read : what it makes, renames or removes, and the name of it. A name is read the
//! way the database reads it : PostgreSQL keeps a name which is not quoted in small letters, the others as it is
//! written. What a statement does which is not one of these (it changes the type of a column, adds a
//! key, writes rows) is [`Effect::Changes`] of its table when the table can be told, [`Effect::Unknown`] else : such a
//! statement runs once on a server, as the notes of the server say.
//!
//! An `ALTER TABLE` of MySQL, MariaDB or PostgreSQL may do several things, its parts separated by commas ([`Parts`]) :
//! each part says what it does, and a statement which has to run for some of its parts only is written again with
//! them.

use am_ddl::Kind;
use bson::{Bson, Document};

/// A table, a collection, a schema or a database as a statement names it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Name {
    /// What is written before the name : the schema (PostgreSQL), the database (MySQL, MariaDB).
    pub qualifier: Option<String>,
    /// The name, as the database keeps it.
    pub name: String,
}

impl Name {
    /// A name with nothing before it.
    #[must_use]
    pub fn plain(name: impl Into<String>) -> Self {
        Self { qualifier: None, name: name.into() }
    }

    /// A name with its schema, its database or its owner before it.
    #[must_use]
    pub fn qualified(qualifier: impl Into<String>, name: impl Into<String>) -> Self {
        Self { qualifier: Some(qualifier.into()), name: name.into() }
    }

    /// As people read it : `sales.orders`.
    #[must_use]
    pub fn shown(&self) -> String {
        match &self.qualifier {
            Some(qualifier) => format!("{qualifier}.{}", self.name),
            None => self.name.clone(),
        }
    }
}

/// What a statement does to what a server holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Makes a table or a collection.
    MakesTable(Name),
    /// Removes a table or a collection.
    RemovesTable(Name),
    /// Renames a table (or moves it to another schema).
    RenamesTable {
        /// Its name before.
        from: Name,
        /// Its name after.
        to: Name,
    },
    /// Adds a column to a table.
    AddsColumn {
        /// The table.
        table: Name,
        /// The column.
        column: String,
    },
    /// Removes a column of a table.
    RemovesColumn {
        /// The table.
        table: Name,
        /// The column.
        column: String,
    },
    /// Renames a column of a table.
    RenamesColumn {
        /// The table.
        table: Name,
        /// The name of the column before.
        from: String,
        /// Its name after.
        to: String,
    },
    /// Makes an index of a table.
    MakesIndex {
        /// The table.
        table: Name,
        /// The index.
        index: String,
    },
    /// Removes an index. Its table is not always named (`DROP INDEX sales.ix_state` of PostgreSQL).
    RemovesIndex {
        /// The table, when the statement names it.
        table: Option<Name>,
        /// The index.
        index: String,
    },
    /// Renames an index. Its table is not always named (`ALTER INDEX sales.ix_state RENAME TO ix_status`).
    RenamesIndex {
        /// The table, when the statement names it.
        table: Option<Name>,
        /// The name of the index before.
        from: String,
        /// Its name after.
        to: String,
    },
    /// Makes a schema (PostgreSQL).
    MakesSchema(String),
    /// Removes a schema.
    RemovesSchema(String),
    /// Makes a database (a schema of MySQL is one).
    MakesDatabase(String),
    /// Removes a database.
    RemovesDatabase(String),
    /// Changes a table some other way : the type of a column, a key, a comment, its rows.
    Changes(Name),
    /// Nothing the recorder can name : it runs once on a server.
    Unknown,
}

impl Effect {
    /// The table the effect is about, when it is about one (the one it has after, for a rename).
    #[must_use]
    pub fn table(&self) -> Option<&Name> {
        match self {
            Self::MakesTable(table) | Self::RemovesTable(table) | Self::Changes(table) => Some(table),
            Self::RenamesTable { to, .. } => Some(to),
            Self::AddsColumn { table, .. }
            | Self::RemovesColumn { table, .. }
            | Self::RenamesColumn { table, .. }
            | Self::MakesIndex { table, .. } => Some(table),
            Self::RemovesIndex { table, .. } | Self::RenamesIndex { table, .. } => table.as_ref(),
            _ => None,
        }
    }
}

/// The parts of an `ALTER TABLE` which does several things : a statement which runs only some of them is written
/// again with those.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parts {
    /// The text before the first part : `ALTER TABLE orders `.
    pub head: String,
    /// The text of each part, without the comma after it.
    pub items: Vec<String>,
}

impl Parts {
    /// The statement with these parts only, in their order.
    #[must_use]
    pub fn written(&self, kept: &[usize]) -> String {
        let items: Vec<&str> = kept.iter().filter_map(|at| self.items.get(*at)).map(String::as_str).collect();
        format!("{}{}", self.head, items.join(",\n    "))
    }
}

/// What a statement does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    /// What it does : one effect, or one per part ([`Self::parts`]).
    pub effects: Vec<Effect>,
    /// The parts of an `ALTER TABLE` which does several things, one per effect.
    pub parts: Option<Parts>,
}

impl Read {
    fn one(effect: Effect) -> Self {
        Self { effects: vec![effect], parts: None }
    }

    fn unknown() -> Self {
        Self::one(Effect::Unknown)
    }
}

// ── The pieces of a statement ─────────────────────────────────────────────────────────────────────────────────────

/// A piece of a statement.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    /// A word : a key word of SQL, or a name which is not quoted, as it is written.
    Word(String),
    /// A name between quotes, as the quotes hold it.
    Quoted(String),
    /// A text between single quotes.
    Text(String),
    /// Any other sign.
    Symbol(char),
}

/// A piece, with where it is in the statement (in bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Token {
    piece: Piece,
    start: usize,
    end: usize,
}

/// Whether a character goes on a word.
fn in_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_' || character == '$'
}

/// The pieces of a statement : what is between quotes is one piece, comments are no piece.
fn tokens(kind: Kind, text: &str) -> Vec<Token> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let at = |index: usize| chars.get(index).map_or(text.len(), |(at, _)| *at);
    let character = |index: usize| chars.get(index).map(|(_, character)| *character);
    let mut found = Vec::new();
    let mut index = 0;
    while let Some(current) = character(index) {
        let next = character(index + 1);
        let start = at(index);
        if current.is_whitespace() {
            index += 1;
            continue;
        }
        // Comments : `--` to the end of the line (and `#` of MySQL), `/* … */`.
        if (current == '-' && next == Some('-')) || (current == '#' && kind.is_mysql()) {
            while character(index).is_some_and(|character| character != '\n') {
                index += 1;
            }
            continue;
        }
        if current == '/' && next == Some('*') {
            index += 2;
            while character(index).is_some() && !(character(index) == Some('*') && character(index + 1) == Some('/')) {
                index += 1;
            }
            index += 2;
            continue;
        }
        // A text : `'…'`, `E'…'` of PostgreSQL. `''` is a quote, and a backslash of MySQL takes the character after
        // it.
        let prefixed = matches!(current, 'E' | 'e') && next == Some('\'');
        if current == '\'' || prefixed {
            index += if prefixed { 2 } else { 1 };
            let mut said = String::new();
            while let Some(inside) = character(index) {
                if inside == '\\' && kind.is_mysql() {
                    if let Some(escaped) = character(index + 1) {
                        said.push(escaped);
                    }
                    index += 2;
                    continue;
                }
                if inside == '\'' {
                    if character(index + 1) == Some('\'') {
                        said.push('\'');
                        index += 2;
                        continue;
                    }
                    break;
                }
                said.push(inside);
                index += 1;
            }
            index += 1;
            found.push(Token { piece: Piece::Text(said), start, end: at(index) });
            continue;
        }
        // A text of PostgreSQL between `$tag$` : the body of a function.
        if current == '$' && kind == Kind::PostgreSql {
            let mut end = index + 1;
            while character(end).is_some_and(|character| character.is_alphanumeric() || character == '_') {
                end += 1;
            }
            if character(end) == Some('$') {
                let tag: String = chars[index..=end].iter().map(|(_, character)| *character).collect();
                let body_start = at(end + 1);
                let rest = &text[body_start..];
                let (said, after) = match rest.find(&tag) {
                    Some(found) => (rest[..found].to_owned(), body_start + found + tag.len()),
                    None => (rest.to_owned(), text.len()),
                };
                found.push(Token { piece: Piece::Text(said), start, end: after });
                index = chars.iter().position(|(offset, _)| *offset >= after).unwrap_or(chars.len());
                continue;
            }
        }
        // A name between quotes : `"…"`, `` `…` ``. The closing quote twice is one.
        let closing = match current {
            '"' => Some('"'),
            '`' => Some('`'),
            _ => None,
        };
        if let Some(closing) = closing {
            index += 1;
            let mut name = String::new();
            while let Some(inside) = character(index) {
                if inside == closing {
                    if character(index + 1) == Some(closing) {
                        name.push(closing);
                        index += 2;
                        continue;
                    }
                    break;
                }
                name.push(inside);
                index += 1;
            }
            index += 1;
            found.push(Token { piece: Piece::Quoted(name), start, end: at(index) });
            continue;
        }
        if in_word(current) {
            let mut word = String::new();
            while let Some(inside) = character(index).filter(|character| in_word(*character)) {
                word.push(inside);
                index += 1;
            }
            found.push(Token { piece: Piece::Word(word), start, end: at(index) });
            continue;
        }
        index += 1;
        found.push(Token { piece: Piece::Symbol(current), start, end: at(index) });
    }
    found
}

/// A name as the database keeps it : PostgreSQL keeps a name which is not quoted in small letters.
fn folded(kind: Kind, word: &str) -> String {
    match kind {
        Kind::PostgreSql => word.to_lowercase(),
        _ => word.to_owned(),
    }
}

/// The words which end a name of an object : never a name themselves where a name is read.
const NOT_A_NAME: [&str; 6] = ["ON", "TO", "AS", "IS", "SET", "USING"];

/// A reader of the pieces of a statement.
struct Cursor<'a> {
    kind: Kind,
    tokens: &'a [Token],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn new(kind: Kind, tokens: &'a [Token]) -> Self {
        Self { kind, tokens, at: 0 }
    }

    fn piece(&self) -> Option<&'a Piece> {
        self.tokens.get(self.at).map(|token| &token.piece)
    }

    /// Whether the next piece is this key word.
    fn is(&self, word: &str) -> bool {
        matches!(self.piece(), Some(Piece::Word(found)) if found.eq_ignore_ascii_case(word))
    }

    /// Whether the next piece is one of these key words.
    fn is_any(&self, words: &[&str]) -> bool {
        words.iter().any(|word| self.is(word))
    }

    /// Takes the next piece when it is this key word.
    fn eat(&mut self, word: &str) -> bool {
        let found = self.is(word);
        if found {
            self.at += 1;
        }
        found
    }

    /// Takes the next piece when it is one of these key words.
    fn eat_any(&mut self, words: &[&str]) -> bool {
        words.iter().any(|word| self.eat(word))
    }

    /// Takes the next pieces when they are these key words, in this order ; else takes none.
    fn eat_all(&mut self, words: &[&str]) -> bool {
        let before = self.at;
        for word in words {
            if !self.eat(word) {
                self.at = before;
                return false;
            }
        }
        true
    }

    fn is_symbol(&self, symbol: char) -> bool {
        matches!(self.piece(), Some(Piece::Symbol(found)) if *found == symbol)
    }

    fn symbol(&mut self, symbol: char) -> bool {
        let found = self.is_symbol(symbol);
        if found {
            self.at += 1;
        }
        found
    }

    /// One part of a name : a word (folded the way the database folds it) or a name between quotes.
    fn part(&mut self) -> Option<String> {
        let found = match self.piece()? {
            Piece::Word(word) if !NOT_A_NAME.iter().any(|not| word.eq_ignore_ascii_case(not)) => {
                folded(self.kind, word)
            }
            Piece::Quoted(name) => name.clone(),
            _ => return None,
        };
        self.at += 1;
        Some(found)
    }

    /// A name of several parts : `sales.orders`, `` `shop`.`orders` ``. Of three parts, the first (the database of a
    /// schema of PostgreSQL) is left out.
    fn name(&mut self) -> Option<Name> {
        let mut parts = vec![self.part()?];
        while self.is_symbol('.') {
            self.at += 1;
            parts.push(self.part()?);
        }
        let name = parts.pop()?;
        Some(Name { qualifier: parts.pop(), name })
    }

    /// Whether the statement ends here : nothing more, or a `;` with nothing after it.
    fn ends(&self) -> bool {
        self.tokens[self.at.min(self.tokens.len())..].iter().all(|token| token.piece == Piece::Symbol(';'))
    }
}

/// Whether a statement holds another one after a `;` : a batch of several statements is read as nothing the recorder
/// can name (what its first statement does is not all it does).
fn holds_more(tokens: &[Token]) -> bool {
    let mut depth = 0_i32;
    let mut ended = false;
    for token in tokens {
        match &token.piece {
            Piece::Symbol('(') => depth += 1,
            Piece::Symbol(')') => depth -= 1,
            Piece::Symbol(';') if depth == 0 => ended = true,
            Piece::Symbol(';') => {}
            _ if ended => return true,
            _ => {}
        }
    }
    false
}

// ── Statements of SQL ─────────────────────────────────────────────────────────────────────────────────────────────

/// What a statement of SQL does on a database of this kind.
#[must_use]
pub fn of_sql(kind: Kind, text: &str) -> Read {
    if kind == Kind::MongoDb {
        return Read::unknown();
    }
    let found = tokens(kind, text);
    let mut cursor = Cursor::new(kind, &found);
    if holds_more(&found) {
        return Read::unknown();
    }
    let read = if cursor.eat("CREATE") {
        create(&mut cursor)
    } else if cursor.eat("DROP") {
        drop(&mut cursor)
    } else if cursor.eat("ALTER") {
        return alter(&mut cursor, text);
    } else if cursor.eat("RENAME") {
        rename(&mut cursor)
    } else if cursor.eat_all(&["COMMENT", "ON"]) {
        comment(&mut cursor)
    } else {
        rows(&mut cursor)
    };
    Read::one(read.unwrap_or(Effect::Unknown))
}

/// Takes `IF NOT EXISTS` when it is there.
fn if_not_exists(cursor: &mut Cursor<'_>) {
    cursor.eat_all(&["IF", "NOT", "EXISTS"]);
}

/// Takes `IF EXISTS` when it is there.
fn if_exists(cursor: &mut Cursor<'_>) {
    cursor.eat_all(&["IF", "EXISTS"]);
}

/// `CREATE TABLE`, `CREATE INDEX`, `CREATE SCHEMA`, `CREATE DATABASE`.
fn create(cursor: &mut Cursor<'_>) -> Option<Effect> {
    cursor.eat_all(&["OR", "REPLACE"]);
    // A temporary table is gone with its connection : nothing to look for.
    if cursor.is_any(&["TEMPORARY", "TEMP", "GLOBAL", "LOCAL", "PRIVATE"]) {
        return None;
    }
    cursor.eat("UNLOGGED");
    if cursor.eat("TABLE") {
        if_not_exists(cursor);
        return Some(Effect::MakesTable(cursor.name()?));
    }
    while cursor.eat_any(&["UNIQUE", "FULLTEXT", "SPATIAL"]) {}
    if cursor.eat("INDEX") {
        cursor.eat("CONCURRENTLY");
        if_not_exists(cursor);
        // `CREATE INDEX ON orders (…)` of PostgreSQL : the database names the index.
        if cursor.eat("ON") {
            cursor.eat("ONLY");
            return Some(Effect::Changes(cursor.name()?));
        }
        let index = cursor.name()?;
        // `USING BTREE` of MySQL comes before the table.
        if cursor.eat("USING") {
            cursor.part();
        }
        if !cursor.eat("ON") {
            return None;
        }
        cursor.eat("ONLY");
        let table = cursor.name()?;
        return Some(Effect::MakesIndex { table, index: index.name });
    }
    if cursor.eat("SCHEMA") {
        if_not_exists(cursor);
        if cursor.is("AUTHORIZATION") {
            return None;
        }
        let name = cursor.part()?;
        return Some(if cursor.kind.is_mysql() { Effect::MakesDatabase(name) } else { Effect::MakesSchema(name) });
    }
    if cursor.eat("DATABASE") {
        if_not_exists(cursor);
        return Some(Effect::MakesDatabase(cursor.part()?));
    }
    None
}

/// `DROP TABLE`, `DROP INDEX`, `DROP SCHEMA`, `DROP DATABASE`.
fn drop(cursor: &mut Cursor<'_>) -> Option<Effect> {
    if cursor.is_any(&["TEMPORARY", "TEMP"]) {
        return None;
    }
    if cursor.eat("TABLE") {
        if_exists(cursor);
        let name = cursor.name()?;
        // Several tables at once : what each is is not followed.
        if cursor.is_symbol(',') {
            return None;
        }
        return Some(Effect::RemovesTable(name));
    }
    if cursor.eat("INDEX") {
        cursor.eat("CONCURRENTLY");
        if_exists(cursor);
        let index = cursor.name()?;
        if cursor.is_symbol(',') {
            return None;
        }
        if cursor.eat("ON") {
            return Some(Effect::RemovesIndex { table: Some(cursor.name()?), index: index.name });
        }
        // `DROP INDEX sales.ix_code` of PostgreSQL names its schema.
        return Some(Effect::RemovesIndex { table: None, index: index.name });
    }
    if cursor.eat("SCHEMA") {
        if_exists(cursor);
        let name = cursor.part()?;
        return Some(if cursor.kind.is_mysql() { Effect::RemovesDatabase(name) } else { Effect::RemovesSchema(name) });
    }
    if cursor.eat("DATABASE") {
        if_exists(cursor);
        return Some(Effect::RemovesDatabase(cursor.part()?));
    }
    None
}

/// The pieces of the parts of an `ALTER TABLE`, split at the commas which are not between parentheses.
fn split_parts(tokens: &[Token]) -> Vec<&[Token]> {
    let mut parts = Vec::new();
    let mut depth = 0_i32;
    let mut start = 0;
    for (at, token) in tokens.iter().enumerate() {
        match token.piece {
            Piece::Symbol('(') => depth += 1,
            Piece::Symbol(')') => depth -= 1,
            Piece::Symbol(',') if depth == 0 => {
                parts.push(&tokens[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&tokens[start..]);
    parts
}

/// `ALTER TABLE` : what each of its parts does. A part which can not be read alone makes the whole statement a change
/// of its table.
fn alter(cursor: &mut Cursor<'_>, text: &str) -> Read {
    // `ALTER INDEX sales.ix_state RENAME TO ix_status` of PostgreSQL.
    if cursor.eat("INDEX") {
        if_exists(cursor);
        let renamed = cursor.name().and_then(|from| {
            (cursor.eat_all(&["RENAME", "TO"])).then_some(())?;
            let to = cursor.part()?;
            cursor.ends().then_some(Effect::RenamesIndex { table: None, from: from.name, to })
        });
        return Read::one(renamed.unwrap_or(Effect::Unknown));
    }
    if !cursor.eat("TABLE") {
        return Read::unknown();
    }
    if_exists(cursor);
    cursor.eat("ONLY");
    let Some(table) = cursor.name() else { return Read::unknown() };
    let rest = &cursor.tokens[cursor.at..];
    let rest = match rest.iter().rposition(|token| token.piece != Piece::Symbol(';')) {
        Some(last) => &rest[..=last],
        None => return Read::one(Effect::Changes(table)),
    };
    let parts = split_parts(rest);
    let mut effects = Vec::with_capacity(parts.len());
    for part in &parts {
        match alter_part(cursor.kind, &table, part) {
            Some(effect) => effects.push(effect),
            None => return Read::one(Effect::Changes(table)),
        }
    }
    if effects.len() == 1 {
        return Read { effects, parts: None };
    }
    let first = parts.first().and_then(|part| part.first()).map_or(text.len(), |token| token.start);
    let items = parts
        .iter()
        .map(|part| match (part.first(), part.last()) {
            (Some(first), Some(last)) => text[first.start..last.end].to_owned(),
            _ => String::new(),
        })
        .collect();
    Read { effects, parts: Some(Parts { head: text[..first].to_owned(), items }) }
}

/// What one part of an `ALTER TABLE` does : `None` when it can not be read alone.
fn alter_part(kind: Kind, table: &Name, tokens: &[Token]) -> Option<Effect> {
    let mut cursor = Cursor::new(kind, tokens);
    let changes = Some(Effect::Changes(table.clone()));
    if cursor.eat("ADD") {
        if cursor.is_any(&["CONSTRAINT", "PRIMARY", "FOREIGN", "CHECK", "PERIOD", "PARTITION", "SYSTEM"]) {
            return changes;
        }
        // An index of MySQL and MariaDB : `ADD INDEX ix (…)`, `ADD UNIQUE KEY uq (…)`. A unique key of another
        // database is a constraint.
        if cursor.is_any(&["UNIQUE", "FULLTEXT", "SPATIAL", "INDEX", "KEY"]) {
            if !kind.is_mysql() {
                return changes;
            }
            cursor.eat_any(&["UNIQUE", "FULLTEXT", "SPATIAL"]);
            cursor.eat_any(&["INDEX", "KEY"]);
            if cursor.is_symbol('(') {
                return changes;
            }
            let index = cursor.part()?;
            return Some(Effect::MakesIndex { table: table.clone(), index });
        }
        cursor.eat("COLUMN");
        if_not_exists(&mut cursor);
        // `ADD COLUMN (a INT, b INT)` of MySQL.
        if cursor.is_symbol('(') {
            return changes;
        }
        let column = cursor.part()?;
        return Some(Effect::AddsColumn { table: table.clone(), column });
    }
    if cursor.eat("DROP") {
        if cursor.is_any(&[
            "CONSTRAINT",
            "PRIMARY",
            "FOREIGN",
            "CHECK",
            "DEFAULT",
            "PARTITION",
            "IDENTITY",
            "PERIOD",
            "SYSTEM",
            "EXPRESSION",
            "NOT",
            "UNUSED",
        ]) || cursor.is_symbol('(')
        {
            return changes;
        }
        if kind.is_mysql() && cursor.eat_any(&["INDEX", "KEY"]) {
            let index = cursor.part()?;
            return Some(Effect::RemovesIndex { table: Some(table.clone()), index });
        }
        if cursor.is_any(&["INDEX", "KEY"]) {
            return changes;
        }
        cursor.eat("COLUMN");
        if_exists(&mut cursor);
        let column = cursor.part()?;
        return Some(Effect::RemovesColumn { table: table.clone(), column });
    }
    if cursor.eat("RENAME") {
        if cursor.eat("TO") || cursor.eat("AS") {
            let to = cursor.name()?;
            return Some(Effect::RenamesTable { from: table.clone(), to: in_place_of(table, to) });
        }
        // `RENAME INDEX ix_a TO ix_b` of MySQL and MariaDB.
        if cursor.eat_any(&["INDEX", "KEY"]) {
            let from = cursor.part()?;
            if !cursor.eat("TO") {
                return changes;
            }
            let to = cursor.part()?;
            return Some(Effect::RenamesIndex { table: Some(table.clone()), from, to });
        }
        if cursor.is("CONSTRAINT") {
            return changes;
        }
        let column = cursor.eat("COLUMN");
        let from = cursor.part()?;
        if !cursor.eat("TO") {
            // `RENAME new_name` of MySQL renames the table.
            return (!column && cursor.ends())
                .then(|| Effect::RenamesTable { from: table.clone(), to: in_place_of(table, Name::plain(from)) });
        }
        let to = cursor.part()?;
        return Some(Effect::RenamesColumn { table: table.clone(), from, to });
    }
    // `CHANGE COLUMN qty quantity INT` of MySQL : a rename when the names differ.
    if cursor.eat("CHANGE") {
        cursor.eat("COLUMN");
        let from = cursor.part()?;
        let to = cursor.part()?;
        if same(kind, &from, &to) {
            return changes;
        }
        return Some(Effect::RenamesColumn { table: table.clone(), from, to });
    }
    // `SET SCHEMA shop` of PostgreSQL moves the table to another schema.
    if kind == Kind::PostgreSql && cursor.eat_all(&["SET", "SCHEMA"]) {
        let schema = cursor.part()?;
        return Some(Effect::RenamesTable {
            from: table.clone(),
            to: Name { qualifier: Some(schema), name: table.name.clone() },
        });
    }
    // Any other part starts with its key word : `MODIFY`, `ALTER COLUMN`, `ENGINE = InnoDB`.
    matches!(cursor.piece(), Some(Piece::Word(_))).then_some(Effect::Changes(table.clone()))
}

/// A new name of a table, in the schema of the old one when it names none.
fn in_place_of(table: &Name, to: Name) -> Name {
    if to.qualifier.is_some() { to } else { Name { qualifier: table.qualifier.clone(), name: to.name } }
}

/// Whether two names are one name for a database of this kind.
#[must_use]
pub fn same(kind: Kind, left: &str, right: &str) -> bool {
    match kind {
        Kind::MySql | Kind::MariaDb => left.eq_ignore_ascii_case(right),
        _ => left == right,
    }
}

/// `RENAME TABLE a TO b` of MySQL.
fn rename(cursor: &mut Cursor<'_>) -> Option<Effect> {
    cursor.eat("TABLE");
    let from = cursor.name()?;
    if !cursor.eat("TO") {
        return None;
    }
    let to = cursor.name()?;
    if !cursor.ends() {
        return None;
    }
    Some(Effect::RenamesTable { to: if cursor.kind.is_mysql() { to } else { in_place_of(&from, to) }, from })
}

/// `COMMENT ON TABLE orders IS …`, `COMMENT ON COLUMN orders.at IS …`.
fn comment(cursor: &mut Cursor<'_>) -> Option<Effect> {
    if cursor.eat("TABLE") {
        return Some(Effect::Changes(cursor.name()?));
    }
    if cursor.eat("COLUMN") {
        let mut parts = vec![cursor.part()?];
        while cursor.symbol('.') {
            parts.push(cursor.part()?);
        }
        parts.pop();
        let table = parts.pop()?;
        return Some(Effect::Changes(Name { qualifier: parts.pop(), name: table }));
    }
    None
}

/// A statement which writes rows : `INSERT INTO orders`, `UPDATE orders`, `DELETE FROM orders`, `TRUNCATE TABLE
/// orders`. Its table is changed.
fn rows(cursor: &mut Cursor<'_>) -> Option<Effect> {
    if cursor.eat("INSERT") || cursor.eat("REPLACE") || cursor.eat("UPSERT") {
        cursor.eat("IGNORE");
        cursor.eat("INTO");
    } else if cursor.eat("UPDATE") {
        cursor.eat("ONLY");
    } else if cursor.eat("DELETE") {
        cursor.eat("FROM");
        cursor.eat("ONLY");
    } else if cursor.eat("MERGE") {
        cursor.eat("INTO");
    } else if cursor.eat("TRUNCATE") {
        cursor.eat("TABLE");
        cursor.eat("ONLY");
    } else {
        return None;
    }
    let name = cursor.name()?;
    // `INSERT INTO orders (…)` names the table, `INSERT INTO orders.` is no statement.
    (!name.name.is_empty()).then_some(Effect::Changes(name))
}

// ── Commands of MongoDB ───────────────────────────────────────────────────────────────────────────────────────────

/// What a command of MongoDB does. `createIndexes` makes one index per item of its list, each an effect of its own :
/// a command which has to make some of them only is written again with those ([`indexes_of`]).
#[must_use]
pub fn of_command(command: &Document) -> Read {
    let Some(first) = command.keys().next() else { return Read::unknown() };
    let collection = || command.get_str(first).ok().filter(|name| !name.is_empty()).map(Name::plain);
    let effect = match first.as_str() {
        "create" if !command.contains_key("viewOn") => collection().map(Effect::MakesTable),
        "drop" => collection().map(Effect::RemovesTable),
        "renameCollection" => {
            let without_database =
                |key: &str| command.get_str(key).ok().map(|name| name.split_once('.').map_or(name, |(_, name)| name));
            match (without_database("renameCollection"), without_database("to")) {
                (Some(from), Some(to)) => Some(Effect::RenamesTable { from: Name::plain(from), to: Name::plain(to) }),
                _ => None,
            }
        }
        "createIndexes" => {
            let Some(table) = collection() else { return Read::unknown() };
            let names = indexes_of(command);
            if names.is_empty() || names.iter().any(Option::is_none) {
                return Read::one(Effect::Changes(table));
            }
            let effects =
                names.into_iter().flatten().map(|index| Effect::MakesIndex { table: table.clone(), index }).collect();
            return Read { effects, parts: None };
        }
        "dropIndexes" => match (collection(), command.get_str("index")) {
            (Some(table), Ok(index)) if index != "*" => {
                Some(Effect::RemovesIndex { table: Some(table), index: index.to_owned() })
            }
            (Some(table), _) => Some(Effect::Changes(table)),
            _ => None,
        },
        "dropDatabase" => None,
        "collMod" | "insert" | "update" | "delete" | "findAndModify" => collection().map(Effect::Changes),
        _ => None,
    };
    Read::one(effect.unwrap_or(Effect::Unknown))
}

/// The names of the indexes a `createIndexes` makes, in its order : `None` for an item which names none.
#[must_use]
pub fn indexes_of(command: &Document) -> Vec<Option<String>> {
    command
        .get_array("indexes")
        .map(|indexes| {
            indexes
                .iter()
                .map(|index| index.as_document().and_then(|index| index.get_str("name").ok()).map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// A `createIndexes` with these of its indexes only.
#[must_use]
pub fn with_indexes(command: &Document, kept: &[usize]) -> Document {
    let mut written = command.clone();
    let indexes: Vec<Bson> = command
        .get_array("indexes")
        .map(|indexes| kept.iter().filter_map(|at| indexes.get(*at).cloned()).collect())
        .unwrap_or_default();
    written.insert("indexes", indexes);
    written
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    fn one(kind: Kind, text: &str) -> Effect {
        let read = of_sql(kind, text);
        assert_eq!(read.effects.len(), 1, "{text} : {read:?}");
        read.effects.into_iter().next().unwrap_or(Effect::Unknown)
    }

    fn table(name: &str) -> Name {
        Name::plain(name)
    }

    fn in_schema(schema: &str, name: &str) -> Name {
        Name::qualified(schema, name)
    }

    #[test]
    fn a_table_made_is_named_as_its_database_keeps_the_name() {
        let made = |kind, text| one(kind, text);
        assert_eq!(
            made(Kind::PostgreSql, "CREATE TABLE IF NOT EXISTS public.employees_create (\n    id bigint NOT NULL\n)"),
            Effect::MakesTable(in_schema("public", "employees_create"))
        );
        // PostgreSQL keeps a name which is not quoted in small letters.
        assert_eq!(
            made(Kind::PostgreSql, "create table Sales.\"Orders\" (id int)"),
            Effect::MakesTable(in_schema("sales", "Orders"))
        );
        assert_eq!(
            made(Kind::MySql, "CREATE TABLE IF NOT EXISTS `Order Lines` (`id` INT)"),
            Effect::MakesTable(table("Order Lines"))
        );
        assert_eq!(
            made(Kind::MariaDb, "create table `shop`.`orders` (id int)"),
            Effect::MakesTable(in_schema("shop", "orders"))
        );
        assert_eq!(
            made(Kind::PostgreSql, "CREATE UNLOGGED TABLE logs (at timestamp)"),
            Effect::MakesTable(table("logs"))
        );
        // Comments before it are no part of it ; a temporary table is gone with its connection.
        assert_eq!(
            made(Kind::MySql, "-- the orders\n/* made */ # here\nCREATE TABLE a (id INT)"),
            Effect::MakesTable(table("a"))
        );
        assert_eq!(made(Kind::PostgreSql, "CREATE TEMPORARY TABLE t (id int)"), Effect::Unknown);
        // A batch of several statements is not one thing.
        assert_eq!(made(Kind::PostgreSql, "CREATE TABLE a (id int);"), Effect::MakesTable(table("a")));
    }

    #[test]
    fn a_table_removed_and_renamed_is_named() {
        assert_eq!(
            one(Kind::PostgreSql, "DROP TABLE IF EXISTS sales.\"Orders\" CASCADE"),
            Effect::RemovesTable(in_schema("sales", "Orders"))
        );
        assert_eq!(one(Kind::MySql, "DROP TABLE a, b"), Effect::Unknown);
        let renamed = |from: Name, to: Name| Effect::RenamesTable { from, to };
        assert_eq!(
            one(Kind::MySql, "RENAME TABLE `orders` TO `purchases`"),
            renamed(table("orders"), table("purchases"))
        );
        assert_eq!(
            one(Kind::PostgreSql, "ALTER TABLE sales.orders RENAME TO purchases"),
            renamed(in_schema("sales", "orders"), in_schema("sales", "purchases"))
        );
        assert_eq!(
            one(Kind::PostgreSql, "ALTER TABLE sales.orders SET SCHEMA shop"),
            renamed(in_schema("sales", "orders"), in_schema("shop", "orders"))
        );
        assert_eq!(one(Kind::MySql, "ALTER TABLE `a` RENAME `b`"), renamed(table("a"), table("b")));
    }

    #[test]
    fn a_column_added_removed_or_renamed_is_named() {
        let added = |table: Name, column: &str| Effect::AddsColumn { table, column: column.to_owned() };
        assert_eq!(
            one(Kind::PostgreSql, "ALTER TABLE shop.orders ADD COLUMN at timestamp with time zone"),
            added(in_schema("shop", "orders"), "at")
        );
        assert_eq!(
            one(Kind::PostgreSql, "ALTER TABLE t ADD COLUMN IF NOT EXISTS \"Note\" text"),
            added(table("t"), "Note")
        );
        assert_eq!(
            one(Kind::MySql, "ALTER TABLE `orders`\n    ADD COLUMN `note` VARCHAR(20) NULL AFTER `id`"),
            added(table("orders"), "note")
        );
        assert_eq!(one(Kind::PostgreSql, "ALTER TABLE t ADD CONSTRAINT uq UNIQUE (a)"), Effect::Changes(table("t")));
        let removed = |table: Name, column: &str| Effect::RemovesColumn { table, column: column.to_owned() };
        assert_eq!(
            one(Kind::PostgreSql, "ALTER TABLE public.orders DROP COLUMN twice"),
            removed(in_schema("public", "orders"), "twice")
        );
        assert_eq!(one(Kind::PostgreSql, "ALTER TABLE t DROP CONSTRAINT orders_pkey"), Effect::Changes(table("t")));
        let renamed = |table: Name, from: &str, to: &str| Effect::RenamesColumn {
            table,
            from: from.to_owned(),
            to: to.to_owned(),
        };
        assert_eq!(
            one(Kind::PostgreSql, "ALTER TABLE shop.orders RENAME COLUMN state TO status"),
            renamed(in_schema("shop", "orders"), "state", "status")
        );
        assert_eq!(
            one(Kind::MySql, "ALTER TABLE `items` CHANGE COLUMN `qty` `quantity` INT NULL"),
            renamed(table("items"), "qty", "quantity")
        );
        assert_eq!(
            one(Kind::MySql, "ALTER TABLE `items` CHANGE COLUMN `qty` `QTY` INT NULL"),
            Effect::Changes(table("items"))
        );
        // What changes the type of a column, or anything else of the table, changes the table.
        assert_eq!(
            one(Kind::PostgreSql, "ALTER TABLE sales.orders ALTER COLUMN total SET NOT NULL"),
            Effect::Changes(in_schema("sales", "orders"))
        );
    }

    #[test]
    fn an_alter_of_several_parts_says_what_each_part_does_and_is_written_again_with_some_of_them() {
        let text = "ALTER TABLE `orders`\n    ADD COLUMN `a` INT NULL AFTER `id`,\n    ADD COLUMN `b` DECIMAL(10, 2) NULL DEFAULT 0 AFTER `a`,\n    MODIFY COLUMN `c` VARCHAR(10) NULL";
        let read = of_sql(Kind::MySql, text);
        assert_eq!(
            read.effects,
            [
                Effect::AddsColumn { table: table("orders"), column: "a".to_owned() },
                Effect::AddsColumn { table: table("orders"), column: "b".to_owned() },
                Effect::Changes(table("orders")),
            ]
        );
        let parts = read.parts.expect("parts");
        assert_eq!(parts.head, "ALTER TABLE `orders`\n    ");
        assert_eq!(parts.items[1], "ADD COLUMN `b` DECIMAL(10, 2) NULL DEFAULT 0 AFTER `a`");
        assert_eq!(
            parts.written(&[1]),
            "ALTER TABLE `orders`\n    ADD COLUMN `b` DECIMAL(10, 2) NULL DEFAULT 0 AFTER `a`"
        );
        assert_eq!(
            parts.written(&[0, 2]),
            "ALTER TABLE `orders`\n    ADD COLUMN `a` INT NULL AFTER `id`,\n    MODIFY COLUMN `c` VARCHAR(10) NULL"
        );
        // MySQL names its indexes in parts too.
        let read = of_sql(
            Kind::MySql,
            "ALTER TABLE `orders`\n    DROP INDEX `ix_total`,\n    ADD UNIQUE KEY `uq_code` (`code`)",
        );
        assert_eq!(
            read.effects,
            [
                Effect::RemovesIndex { table: Some(table("orders")), index: "ix_total".to_owned() },
                Effect::MakesIndex { table: table("orders"), index: "uq_code".to_owned() },
            ]
        );
        // A part which can not be read alone makes the whole a change of the table.
        assert_eq!(
            of_sql(Kind::PostgreSql, "ALTER TABLE t ADD COLUMN a int, \"b\" int").effects,
            [Effect::Changes(table("t"))]
        );
    }

    #[test]
    fn an_index_made_or_removed_is_named_with_its_table() {
        let made = |table: Name, index: &str| Effect::MakesIndex { table, index: index.to_owned() };
        assert_eq!(
            one(Kind::PostgreSql, "CREATE INDEX IF NOT EXISTS \"ix_Orders_doc\" ON sales.\"Orders\" USING gin (doc)"),
            made(in_schema("sales", "Orders"), "ix_Orders_doc")
        );
        assert_eq!(one(Kind::PostgreSql, "CREATE UNIQUE INDEX CONCURRENTLY ix ON ONLY t (a)"), made(table("t"), "ix"));
        assert_eq!(one(Kind::MySql, "CREATE INDEX `ix` USING BTREE ON `t` (`a`)"), made(table("t"), "ix"));
        assert_eq!(one(Kind::PostgreSql, "CREATE INDEX ON t (a)"), Effect::Changes(table("t")));
        let removed = |table: Option<Name>, index: &str| Effect::RemovesIndex { table, index: index.to_owned() };
        assert_eq!(one(Kind::MySql, "DROP INDEX `ix` ON `t`"), removed(Some(table("t")), "ix"));
        assert_eq!(one(Kind::PostgreSql, "DROP INDEX sales.ix_state"), removed(None, "ix_state"));
        let renamed = |table: Option<Name>, from: &str, to: &str| Effect::RenamesIndex {
            table,
            from: from.to_owned(),
            to: to.to_owned(),
        };
        assert_eq!(
            one(Kind::PostgreSql, "ALTER INDEX shop.ix_state RENAME TO ix_status"),
            renamed(None, "ix_state", "ix_status")
        );
        assert_eq!(
            one(Kind::MySql, "ALTER TABLE `orders`\n    RENAME INDEX `ix_a` TO `ix_b`"),
            renamed(Some(table("orders")), "ix_a", "ix_b")
        );
    }

    #[test]
    fn schemas_databases_comments_and_rows_are_read_too() {
        assert_eq!(
            one(Kind::PostgreSql, "CREATE SCHEMA IF NOT EXISTS am_recorder_1"),
            Effect::MakesSchema("am_recorder_1".to_owned())
        );
        assert_eq!(one(Kind::MySql, "CREATE SCHEMA `shop`"), Effect::MakesDatabase("shop".to_owned()));
        assert_eq!(one(Kind::PostgreSql, "DROP SCHEMA IF EXISTS s CASCADE"), Effect::RemovesSchema("s".to_owned()));
        assert_eq!(one(Kind::MySql, "CREATE DATABASE IF NOT EXISTS `shop`"), Effect::MakesDatabase("shop".to_owned()));
        assert_eq!(one(Kind::PostgreSql, "CREATE SCHEMA AUTHORIZATION bob"), Effect::Unknown);
        assert_eq!(
            one(Kind::PostgreSql, "COMMENT ON TABLE sales.\"Orders\" IS 'All orders'"),
            Effect::Changes(in_schema("sales", "Orders"))
        );
        assert_eq!(
            one(Kind::PostgreSql, "INSERT INTO s.items (id, name) VALUES (1, 'pen')"),
            Effect::Changes(in_schema("s", "items"))
        );
        assert_eq!(one(Kind::MySql, "INSERT IGNORE INTO `b` VALUES (1)"), Effect::Changes(table("b")));
        assert_eq!(one(Kind::PostgreSql, "DELETE FROM ONLY t WHERE a = 1"), Effect::Changes(table("t")));
        for unknown in [
            "SELECT 1",
            "GRANT SELECT ON t TO bob",
            "CREATE VIEW v AS SELECT 1",
            "WITH x AS (SELECT 1) DELETE FROM a",
            "",
            "  ;  ",
        ] {
            assert_eq!(of_sql(Kind::PostgreSql, unknown).effects, [Effect::Unknown], "{unknown}");
        }
        // A text which holds what looks like a statement is a text.
        assert_eq!(
            one(Kind::MySql, "INSERT INTO `notes` (`body`) VALUES ('DROP TABLE x; it''s \\' fine')"),
            Effect::Changes(table("notes"))
        );
        assert_eq!(
            one(Kind::PostgreSql, "CREATE TABLE f (body text DEFAULT $$a ; DROP TABLE b$$)"),
            Effect::MakesTable(table("f"))
        );
    }

    #[test]
    fn a_command_of_mongodb_says_what_it_does() {
        assert_eq!(
            of_command(&doc! { "create": "users", "validator": {} }).effects,
            [Effect::MakesTable(table("users"))]
        );
        assert_eq!(of_command(&doc! { "create": "v", "viewOn": "users", "pipeline": [] }).effects, [Effect::Unknown]);
        assert_eq!(of_command(&doc! { "drop": "users" }).effects, [Effect::RemovesTable(table("users"))]);
        assert_eq!(
            of_command(&doc! { "renameCollection": "shop.orders", "to": "shop.sales", "dropTarget": false }).effects,
            [Effect::RenamesTable { from: table("orders"), to: table("sales") }]
        );
        let indexes = doc! {
            "createIndexes": "users",
            "indexes": [{ "key": { "email": 1 }, "name": "email_1" }, { "key": { "at": -1 }, "name": "at_-1" }],
        };
        assert_eq!(
            of_command(&indexes).effects,
            [
                Effect::MakesIndex { table: table("users"), index: "email_1".to_owned() },
                Effect::MakesIndex { table: table("users"), index: "at_-1".to_owned() },
            ]
        );
        assert_eq!(with_indexes(&indexes, &[1]).get_array("indexes").map(Vec::len).ok(), Some(1));
        assert_eq!(
            of_command(&doc! { "dropIndexes": "users", "index": "email_1" }).effects,
            [Effect::RemovesIndex { table: Some(table("users")), index: "email_1".to_owned() }]
        );
        assert_eq!(
            of_command(&doc! { "collMod": "users", "validator": {} }).effects,
            [Effect::Changes(table("users"))]
        );
        assert_eq!(of_command(&doc! { "dropDatabase": 1 }).effects, [Effect::Unknown]);
        assert_eq!(of_command(&doc! {}).effects, [Effect::Unknown]);
    }

    #[test]
    fn what_a_statement_of_the_designer_does_is_read_on_every_database() {
        // The statements the designer writes for a table, a column and an index, as the recorder keeps them.
        for (kind, statements) in [
            (
                Kind::MySql,
                [
                    "CREATE TABLE IF NOT EXISTS `t` (\n    `id` INT NOT NULL\n)",
                    "ALTER TABLE `t`\n    ADD COLUMN `c` INT NULL",
                    "CREATE INDEX `ix` ON `t` (`c`)",
                ],
            ),
            (
                Kind::MariaDb,
                [
                    "CREATE TABLE `t` (\n    `id` INT NOT NULL\n) ENGINE = InnoDB",
                    "ALTER TABLE `t`\n    ADD COLUMN `c` INT NULL",
                    "CREATE INDEX `ix` ON `t` (`c`)",
                ],
            ),
            (
                Kind::PostgreSql,
                [
                    "CREATE TABLE IF NOT EXISTS public.t (\n    id integer NOT NULL\n)",
                    "ALTER TABLE public.t ADD COLUMN c integer",
                    "CREATE INDEX IF NOT EXISTS ix ON public.t (c)",
                ],
            ),
        ] {
            let effects: Vec<Effect> = statements.iter().map(|text| one(kind, text)).collect();
            let t = match kind {
                Kind::PostgreSql => in_schema("public", "t"),
                _ => table("t"),
            };
            assert_eq!(
                effects,
                [
                    Effect::MakesTable(t.clone()),
                    Effect::AddsColumn { table: t.clone(), column: "c".to_owned() },
                    Effect::MakesIndex { table: t, index: "ix".to_owned() },
                ],
                "{kind:?}"
            );
        }
    }
}
