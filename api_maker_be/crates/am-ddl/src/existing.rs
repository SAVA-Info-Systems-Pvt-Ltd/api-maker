//! A table a database has already, read back into the design the panel edits : the statements which ask the catalog
//! of each kind of database, and the design made of the rows they give.
//!
//! The design is the one [`crate::design`] reads, so the panel opens a table it did not make as it opens a new one,
//! with every field filled. Each column, index, foreign key and check carries the name it has on the server
//! (`originalName`), and the table its name and its schema (`originalName`, `originalSchema`) : the statements which
//! change a table into its new design ([`crate::alter`]) know what each item of the design was. A column also carries
//! what the server calls the things which belong to it (`uniqueName`, `uniqueKind`).
//!
//! What the designer can not show (an index of expressions, a check the server does not enforce, a validator of
//! MongoDB written by hand) is left out and said in the notes : what is left out of a design stays on the server as it
//! is, since the statements change only what the design holds.

use std::collections::HashMap;

use am_value::js::value::to_text;
use bson::{Bson, Document, doc};

use crate::Kind;
use crate::names::text;
use crate::types::{self, DataType, Group, Params};

/// A statement which asks the catalog of the database, and the name its rows are known by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    /// What it asks for : `columns`, `table`, `indexes`, `keys`, `checks` or `constraints`.
    pub name: &'static str,
    /// The statement, the names it asks about written into it as texts.
    pub sql: String,
}

/// The rows each query gave, by the name of the query. A query which failed is not there : what it asks for is
/// missing from the design, and said in its notes.
pub type Rows = HashMap<String, Vec<Document>>;

/// What was read of a table.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Read {
    /// Whether the server has the table.
    pub found: bool,
    /// The table as the panel edits it.
    pub design: Document,
    /// What of the table the design does not hold, in words for the person.
    pub notes: Vec<String>,
}

const COLUMNS: &str = "columns";
const TABLE: &str = "table";
const INDEXES: &str = "indexes";
const KEYS: &str = "keys";
const CHECKS: &str = "checks";
const CONSTRAINTS: &str = "constraints";
/// The foreign keys of other tables which refer to the table : `{ schema, table_name, name, column_name }`, one row
/// per column of the table they refer to (PostgreSQL : `columns`, a list).
const REFERRED: &str = "referred";

/// The statements which read a table of a database asked in SQL. `owner` is what holds the table : the database of
/// MySQL and MariaDB, the schema of PostgreSQL (its default one when it is empty). MongoDB is read by its commands
/// ([`collection`]).
#[must_use]
pub fn queries(kind: Kind, owner: &str, table: &str) -> Vec<Query> {
    let owner = if owner.is_empty() { kind.default_schema().unwrap_or_default() } else { owner };
    let (o, t) = (text(kind, owner), text(kind, table));
    let query = |name: &'static str, sql: String| Query { name, sql };
    match kind {
        Kind::MySql | Kind::MariaDb => {
            let checks = if kind == Kind::MariaDb {
                format!(
                    "SELECT CONSTRAINT_NAME AS name, CHECK_CLAUSE AS expression, LEVEL AS level \
                     FROM information_schema.CHECK_CONSTRAINTS WHERE CONSTRAINT_SCHEMA = {o} AND TABLE_NAME = {t} \
                     ORDER BY CONSTRAINT_NAME"
                )
            } else {
                format!(
                    "SELECT c.CONSTRAINT_NAME AS name, c.CHECK_CLAUSE AS expression, t.ENFORCED AS enforced \
                     FROM information_schema.CHECK_CONSTRAINTS c JOIN information_schema.TABLE_CONSTRAINTS t \
                     ON t.CONSTRAINT_SCHEMA = c.CONSTRAINT_SCHEMA AND t.CONSTRAINT_NAME = c.CONSTRAINT_NAME \
                     WHERE t.TABLE_SCHEMA = {o} AND t.TABLE_NAME = {t} AND t.CONSTRAINT_TYPE = 'CHECK' \
                     ORDER BY c.CONSTRAINT_NAME"
                )
            };
            vec![
                query(
                    TABLE,
                    format!(
                        "SELECT ENGINE AS engine, TABLE_COLLATION AS collation, TABLE_COMMENT AS comment, \
                         AUTO_INCREMENT AS auto_increment, TABLE_TYPE AS table_type \
                         FROM information_schema.TABLES WHERE TABLE_SCHEMA = {o} AND TABLE_NAME = {t}"
                    ),
                ),
                query(
                    COLUMNS,
                    format!(
                        "SELECT COLUMN_NAME AS name, DATA_TYPE AS data_type, COLUMN_TYPE AS column_type, \
                         IS_NULLABLE AS is_nullable, COLUMN_DEFAULT AS column_default, EXTRA AS extra, \
                         CHARACTER_SET_NAME AS charset, COLLATION_NAME AS collation, COLUMN_COMMENT AS comment, \
                         GENERATION_EXPRESSION AS generation \
                         FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = {o} AND TABLE_NAME = {t} \
                         ORDER BY ORDINAL_POSITION"
                    ),
                ),
                query(
                    INDEXES,
                    format!(
                        "SELECT INDEX_NAME AS name, NON_UNIQUE AS non_unique, COLUMN_NAME AS column_name, \
                         SUB_PART AS sub_part, COLLATION AS collation, INDEX_TYPE AS index_type \
                         FROM information_schema.STATISTICS WHERE TABLE_SCHEMA = {o} AND TABLE_NAME = {t} \
                         ORDER BY INDEX_NAME, SEQ_IN_INDEX"
                    ),
                ),
                query(
                    KEYS,
                    format!(
                        "SELECT k.CONSTRAINT_NAME AS name, k.COLUMN_NAME AS column_name, \
                         k.REFERENCED_TABLE_SCHEMA AS ref_schema, k.REFERENCED_TABLE_NAME AS ref_table, \
                         k.REFERENCED_COLUMN_NAME AS ref_column, r.UPDATE_RULE AS on_update, r.DELETE_RULE AS on_delete \
                         FROM information_schema.KEY_COLUMN_USAGE k JOIN information_schema.REFERENTIAL_CONSTRAINTS r \
                         ON r.CONSTRAINT_SCHEMA = k.CONSTRAINT_SCHEMA AND r.CONSTRAINT_NAME = k.CONSTRAINT_NAME \
                         AND r.TABLE_NAME = k.TABLE_NAME \
                         WHERE k.TABLE_SCHEMA = {o} AND k.TABLE_NAME = {t} AND k.REFERENCED_TABLE_NAME IS NOT NULL \
                         ORDER BY k.CONSTRAINT_NAME, k.ORDINAL_POSITION"
                    ),
                ),
                query(CHECKS, checks),
                query(
                    REFERRED,
                    format!(
                        "SELECT TABLE_SCHEMA AS `schema`, TABLE_NAME AS table_name, CONSTRAINT_NAME AS name, \
                         REFERENCED_COLUMN_NAME AS column_name FROM information_schema.KEY_COLUMN_USAGE \
                         WHERE REFERENCED_TABLE_SCHEMA = {o} AND REFERENCED_TABLE_NAME = {t} \
                         AND NOT (TABLE_SCHEMA = {o} AND TABLE_NAME = {t}) \
                         ORDER BY TABLE_SCHEMA, TABLE_NAME, CONSTRAINT_NAME, ORDINAL_POSITION"
                    ),
                ),
            ]
        }
        Kind::PostgreSql => {
            let place = format!("n.nspname = {o} AND c.relname = {t}");
            vec![
                query(
                    TABLE,
                    format!(
                        "SELECT obj_description(c.oid, 'pg_class') AS comment, c.relpersistence::text AS persistence, \
                         ts.spcname AS tablespace FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
                         LEFT JOIN pg_tablespace ts ON ts.oid = c.reltablespace \
                         WHERE {place} AND c.relkind IN ('r', 'p')"
                    ),
                ),
                query(
                    COLUMNS,
                    format!(
                        "SELECT a.attname AS name, format_type(a.atttypid, a.atttypmod) AS formatted, \
                         a.attnotnull AS not_null, pg_get_expr(d.adbin, d.adrelid) AS default_expr, \
                         a.attidentity::text AS identity, a.attgenerated::text AS generated, \
                         col_description(c.oid, a.attnum) AS comment, \
                         CASE WHEN a.attcollation <> 0 AND a.attcollation <> t.typcollation THEN co.collname::text END AS collation, \
                         s.seqstart::text AS identity_start, s.seqincrement::text AS identity_increment \
                         FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid \
                         JOIN pg_namespace n ON n.oid = c.relnamespace JOIN pg_type t ON t.oid = a.atttypid \
                         LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum \
                         LEFT JOIN pg_collation co ON co.oid = a.attcollation \
                         LEFT JOIN pg_depend dep ON dep.refobjid = c.oid AND dep.refobjsubid = a.attnum \
                         AND dep.classid = 'pg_class'::regclass AND dep.deptype = 'i' \
                         LEFT JOIN pg_sequence s ON s.seqrelid = dep.objid \
                         WHERE {place} AND a.attnum > 0 AND NOT a.attisdropped ORDER BY a.attnum"
                    ),
                ),
                query(
                    CONSTRAINTS,
                    format!(
                        "SELECT con.conname AS name, con.contype::text AS type, pg_get_constraintdef(con.oid) AS definition, \
                         (SELECT json_agg(a.attname ORDER BY k.o) FROM unnest(con.conkey) WITH ORDINALITY AS k(n, o) \
                         JOIN pg_attribute a ON a.attrelid = con.conrelid AND a.attnum = k.n)::text AS columns, \
                         fn.nspname AS ref_schema, fc.relname AS ref_table, \
                         (SELECT json_agg(a.attname ORDER BY k.o) FROM unnest(con.confkey) WITH ORDINALITY AS k(n, o) \
                         JOIN pg_attribute a ON a.attrelid = con.confrelid AND a.attnum = k.n)::text AS ref_columns, \
                         con.confupdtype::text AS on_update, con.confdeltype::text AS on_delete, \
                         con.convalidated AS validated \
                         FROM pg_constraint con JOIN pg_class c ON c.oid = con.conrelid \
                         JOIN pg_namespace n ON n.oid = c.relnamespace \
                         LEFT JOIN pg_class fc ON fc.oid = con.confrelid LEFT JOIN pg_namespace fn ON fn.oid = fc.relnamespace \
                         WHERE {place} ORDER BY con.contype, con.conname"
                    ),
                ),
                query(
                    INDEXES,
                    format!(
                        "SELECT i.relname AS name, ix.indisunique AS is_unique, am.amname AS method, \
                         pg_get_expr(ix.indpred, ix.indrelid) AS predicate, ix.indexprs IS NOT NULL AS expressions, \
                         ix.indnatts > ix.indnkeyatts AS includes, \
                         (SELECT json_agg(json_build_object('name', a.attname, 'desc', (k.opt & 1) = 1) ORDER BY k.o) \
                         FROM unnest(ix.indkey::int2[], ix.indoption::int2[]) WITH ORDINALITY AS k(n, opt, o) \
                         LEFT JOIN pg_attribute a ON a.attrelid = ix.indrelid AND a.attnum = k.n \
                         WHERE k.o <= ix.indnkeyatts)::text AS columns \
                         FROM pg_index ix JOIN pg_class c ON c.oid = ix.indrelid \
                         JOIN pg_namespace n ON n.oid = c.relnamespace JOIN pg_class i ON i.oid = ix.indexrelid \
                         JOIN pg_am am ON am.oid = i.relam \
                         WHERE {place} AND NOT EXISTS (SELECT 1 FROM pg_constraint con \
                         WHERE con.conindid = ix.indexrelid AND con.contype IN ('p', 'u', 'x')) \
                         ORDER BY i.relname"
                    ),
                ),
                query(
                    REFERRED,
                    format!(
                        "SELECT fn.nspname AS schema, fc.relname AS table_name, con.conname AS name, \
                         (SELECT json_agg(a.attname ORDER BY k.o) FROM unnest(con.confkey) WITH ORDINALITY AS k(n, o) \
                         JOIN pg_attribute a ON a.attrelid = con.confrelid AND a.attnum = k.n)::text AS columns \
                         FROM pg_constraint con JOIN pg_class c ON c.oid = con.confrelid \
                         JOIN pg_namespace n ON n.oid = c.relnamespace JOIN pg_class fc ON fc.oid = con.conrelid \
                         JOIN pg_namespace fn ON fn.oid = fc.relnamespace \
                         WHERE {place} AND con.contype = 'f' AND con.conrelid <> con.confrelid \
                         ORDER BY fn.nspname, fc.relname, con.conname"
                    ),
                ),
            ]
        }
        Kind::MongoDb => Vec::new(),
    }
}

// ── Reading the rows ──────────────────────────────────────────────────────────────────────────────────────────────

/// A value of a row, whatever the case its catalog gave the name of its column in; `None` for `NULL`.
fn field<'a>(row: &'a Document, key: &str) -> Option<&'a Bson> {
    row.get(key)
        .or_else(|| row.iter().find(|(name, _)| name.eq_ignore_ascii_case(key)).map(|(_, value)| value))
        .filter(|value| !matches!(value, Bson::Null | Bson::Undefined))
}

/// A value of a row as a text : what a driver gives as a number or a decimal too.
fn text_of(row: &Document, key: &str) -> Option<String> {
    field(row, key).map(|value| match value {
        Bson::String(text) => text.clone(),
        Bson::Decimal128(number) => number.to_string(),
        other => to_text(other),
    })
}

/// A value of a row as a text which says something : not empty once trimmed.
fn said(row: &Document, key: &str) -> Option<String> {
    text_of(row, key).filter(|text| !text.trim().is_empty())
}

/// A value of a row as a whole number : a driver gives numbers of a catalog as numbers, texts or decimals.
fn whole_of(row: &Document, key: &str) -> Option<i64> {
    match field(row, key)? {
        Bson::Int32(number) => Some(i64::from(*number)),
        Bson::Int64(number) => Some(*number),
        #[expect(clippy::cast_possible_truncation, reason = "a whole number of a catalog")]
        Bson::Double(number) if number.fract() == 0.0 && number.is_finite() => Some(*number as i64),
        Bson::Boolean(flag) => Some(i64::from(*flag)),
        other => {
            let written = match other {
                Bson::Decimal128(number) => number.to_string(),
                other => to_text(other),
            };
            let written = written.trim();
            written.parse::<i64>().ok().or_else(|| {
                let number = written.parse::<f64>().ok().filter(|number| number.fract() == 0.0)?;
                #[expect(clippy::cast_possible_truncation, reason = "a whole number of a catalog")]
                Some(number as i64)
            })
        }
    }
}

/// A flag of a row : `true`, a number which is not 0, `YES`, `Y`, `t`.
fn flag_of(row: &Document, key: &str) -> bool {
    match field(row, key) {
        Some(Bson::Boolean(flag)) => *flag,
        Some(Bson::String(text)) => {
            matches!(text.trim().to_ascii_lowercase().as_str(), "yes" | "y" | "t" | "true" | "1" | "on")
        }
        Some(_) => whole_of(row, key).is_some_and(|number| number != 0),
        None => false,
    }
}

/// The names a catalog gives as a list of JSON (`json_agg` of PostgreSQL), or as one name.
fn names_of(row: &Document, key: &str) -> Vec<String> {
    match field(row, key) {
        Some(Bson::Array(items)) => items.iter().map(to_text).collect(),
        Some(Bson::String(written)) => match serde_json::from_str::<serde_json::Value>(written) {
            Ok(serde_json::Value::Array(items)) => {
                items.iter().map(|item| item.as_str().map_or_else(|| item.to_string(), str::to_owned)).collect()
            }
            _ => vec![written.clone()],
        },
        _ => Vec::new(),
    }
}

/// A type as a catalog writes it (`numeric(12,2)`, `timestamp(3) with time zone`, `INTERVAL DAY(2) TO SECOND(6)`,
/// `integer[]`, `enum('a','b')`) : its name without what is in parentheses, the parameters in them, and whether it
/// is a list.
fn parse_type(written: &str) -> (String, Vec<String>, bool) {
    let mut rest = written.trim();
    let mut array = false;
    while let Some(inner) = rest.strip_suffix("[]") {
        array = true;
        rest = inner.trim_end();
    }
    let mut name = String::with_capacity(rest.len());
    let mut args: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut depth = 0_usize;
    let mut quoted = false;
    let mut characters = rest.chars().peekable();
    while let Some(character) = characters.next() {
        if quoted {
            current.push(character);
            if character == '\'' {
                if characters.peek() == Some(&'\'') {
                    current.push('\'');
                    characters.next();
                } else {
                    quoted = false;
                }
            } else if character == '\\'
                && let Some(next) = characters.next()
            {
                current.push(next);
            }
            continue;
        }
        match character {
            '(' => {
                if depth > 0 {
                    current.push(character);
                }
                depth += 1;
            }
            ')' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    args.push(current.trim().to_owned());
                    current.clear();
                } else {
                    current.push(character);
                }
            }
            ',' if depth == 1 => {
                args.push(current.trim().to_owned());
                current.clear();
            }
            '\'' if depth > 0 => {
                quoted = true;
                current.push(character);
            }
            _ if depth > 0 => current.push(character),
            _ => name.push(character),
        }
    }
    let name = name.split_whitespace().collect::<Vec<&str>>().join(" ");
    (name, args.into_iter().filter(|arg| !arg.is_empty()).collect(), array)
}

/// A text written between `'` the way SQL writes it, as it is : `''` is one `'`; MySQL and MariaDB escape with `\`
/// too. `None` when it is no such text.
fn unquoted(kind: Kind, written: &str) -> Option<String> {
    let inner = written.strip_prefix('\'')?.strip_suffix('\'')?;
    let mut value = String::with_capacity(inner.len());
    let mut characters = inner.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\'' => {
                // A quote inside is written twice : one alone ends the text before its end.
                if characters.next() != Some('\'') {
                    return None;
                }
                value.push('\'');
            }
            '\\' if kind.is_mysql() => match characters.next() {
                Some('0') => value.push('\0'),
                Some('n') => value.push('\n'),
                Some('t') => value.push('\t'),
                Some('r') => value.push('\r'),
                Some(other) => value.push(other),
                None => value.push('\\'),
            },
            other => value.push(other),
        }
    }
    Some(value)
}

/// An expression without the parentheses around the whole of it : `((0))` is `0`, `(a) + (b)` stays.
fn without_parentheses(expression: &str) -> &str {
    let mut expression = expression.trim();
    loop {
        let Some(inner) = expression.strip_prefix('(').and_then(|inner| inner.strip_suffix(')')) else {
            return expression;
        };
        // The first parenthesis closes at the end only : `(a) + (b)` is two.
        let mut depth = 0_i32;
        let mut quoted = false;
        for character in inner.chars() {
            match character {
                '\'' => quoted = !quoted,
                '(' if !quoted => depth += 1,
                ')' if !quoted => {
                    depth -= 1;
                    if depth < 0 {
                        return expression;
                    }
                }
                _ => {}
            }
        }
        if depth != 0 {
            return expression;
        }
        expression = inner.trim();
    }
}

/// Whether a text is a number as SQL writes one.
fn is_number(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty() && text.parse::<f64>().is_ok() && !text.contains(['i', 'I', 'n', 'N'])
}

/// A default as the design holds it : `{ kind, value }`.
fn default_doc(kind: &str, value: Option<String>) -> Document {
    let mut made = doc! { "kind": kind };
    if let Some(value) = value {
        made.insert("value", value);
    }
    made
}

/// The parameters of a type, put where its column keeps them.
fn put_params(column: &mut Document, data_type: &DataType, args: &[String]) {
    let number = |at: usize| args.get(at).and_then(|arg| arg.trim().parse::<i64>().ok());
    match data_type.params {
        Params::Length { .. } => {
            if args.first().is_some_and(|arg| arg.eq_ignore_ascii_case("max")) {
                column.insert("lengthMax", true);
            } else if let Some(length) = number(0) {
                column.insert("length", length);
            }
        }
        Params::Precision { bounds, .. } => {
            if let Some(precision) = number(0).filter(|precision| Some(*precision) != bounds.default.map(i64::from)) {
                column.insert("precision", precision);
            }
        }
        Params::Decimal { .. } => {
            if let Some(precision) = number(0) {
                column.insert("precision", precision);
            }
            if let Some(scale) = number(1).filter(|scale| *scale != 0 || data_type.template.is_some()) {
                column.insert("scale", scale);
            }
        }
        Params::Values { .. } => {
            let values: Vec<String> = args.iter().filter_map(|arg| unquoted(Kind::MySql, arg.trim())).collect();
            column.insert("values", values);
        }
        Params::None => {}
    }
}

// ── What every kind finds ─────────────────────────────────────────────────────────────────────────────────────────

/// A key of unique values the catalog found : a constraint, or a unique index.
#[derive(Debug, Clone)]
struct Unique {
    name: String,
    columns: Vec<String>,
    /// A constraint (removed by `DROP CONSTRAINT`), else an index.
    constraint: bool,
}

/// What the rows of a table say, before it is put together as a design.
#[derive(Debug, Default)]
struct Found {
    table: Document,
    columns: Vec<Document>,
    primary: Option<(Option<String>, Vec<String>)>,
    uniques: Vec<Unique>,
    indexes: Vec<Document>,
    keys: Vec<Document>,
    checks: Vec<Document>,
    notes: Vec<String>,
}

impl Found {
    /// The design of what was found : the keys marked on their columns, a unique key of one column as a flag of it.
    fn into_design(mut self, kind: Kind, schema: Option<&str>, name: &str) -> Read {
        let same = |left: &str, right: &str| match kind {
            Kind::MySql | Kind::MariaDb => left.eq_ignore_ascii_case(right),
            _ => left == right,
        };
        if let Some((key_name, keyed)) = &self.primary {
            for column in &mut self.columns {
                let column_name = column.get_str("name").unwrap_or_default().to_owned();
                if keyed.iter().any(|keyed| same(keyed, &column_name)) {
                    column.insert("primaryKey", true);
                    column.insert("nullable", false);
                }
            }
            if let Some(key_name) = key_name.as_ref().filter(|_| !kind.is_mysql()) {
                self.table.insert("primaryKeyName", key_name);
            }
        }
        for unique in self.uniques {
            let single = unique.columns.len() == 1;
            let column = single
                .then(|| {
                    self.columns
                        .iter_mut()
                        .find(|column| same(column.get_str("name").unwrap_or_default(), &unique.columns[0]))
                })
                .flatten()
                .filter(|column| !column.contains_key("uniqueName"));
            match column {
                Some(column) => {
                    column.insert("unique", true);
                    column.insert("uniqueName", &unique.name);
                    column.insert("uniqueKind", if unique.constraint { "constraint" } else { "index" });
                }
                None => {
                    let columns: Vec<Document> =
                        unique.columns.iter().map(|column| doc! { "name": column, "order": "ASC" }).collect();
                    let mut index =
                        doc! { "name": &unique.name, "columns": columns, "unique": true, "originalName": &unique.name };
                    if unique.constraint {
                        index.insert("constraint", true);
                    }
                    self.indexes.push(index);
                }
            }
        }
        self.indexes.sort_by(|left, right| left.get_str("name").ok().cmp(&right.get_str("name").ok()));
        let mut design = doc! { "name": name };
        if let Some(schema) = schema {
            design.insert("schema", schema);
            design.insert("originalSchema", schema);
        }
        design.insert("originalName", name);
        design.insert("ifNotExists", false);
        design.extend(self.table);
        design.insert("columns", self.columns);
        design.insert("indexes", self.indexes);
        design.insert("foreignKeys", self.keys);
        design.insert("checks", self.checks);
        if !design.contains_key("options") {
            design.insert("options", Document::new());
        }
        Read { found: true, design, notes: self.notes }
    }
}

/// The name of a type of the list of a kind, or the type as the catalog wrote it.
fn type_of(kind: Kind, name: &str) -> Option<&'static DataType> {
    types::find(kind, name)
}

/// What a row of the foreign keys of a table says : the rows of one key follow each other.
fn foreign_keys(rows: &[Document], owner: &str, actions: impl Fn(&str) -> String) -> Vec<Document> {
    let mut keys: Vec<Document> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for row in rows {
        let Some(name) = text_of(row, "name") else { continue };
        let column = text_of(row, "column_name").unwrap_or_default();
        let ref_column = text_of(row, "ref_column").unwrap_or_default();
        if let Some(at) = names.iter().position(|known| *known == name) {
            for (list, value) in [("columns", &column), ("refColumns", &ref_column)] {
                if let Ok(items) = keys[at].get_array_mut(list) {
                    items.push(Bson::String(value.clone()));
                }
            }
            continue;
        }
        let mut key = doc! {
            "name": &name,
            "columns": [&column],
            "refTable": text_of(row, "ref_table").unwrap_or_default(),
            "refColumns": [&ref_column],
            "onDelete": actions(&text_of(row, "on_delete").unwrap_or_default()),
            "onUpdate": actions(&text_of(row, "on_update").unwrap_or_default()),
            "originalName": &name,
        };
        if let Some(schema) = said(row, "ref_schema").filter(|schema| schema != owner) {
            key.insert("refSchema", schema);
        }
        names.push(name);
        keys.push(key);
    }
    keys
}

/// What a referential action is called in the design : `NO ACTION`, `CASCADE`, `SET NULL` ...
fn action_words(written: &str) -> String {
    match written.trim() {
        "" => "NO ACTION".to_owned(),
        // PostgreSQL : a letter.
        "a" => "NO ACTION".to_owned(),
        "r" => "RESTRICT".to_owned(),
        "c" => "CASCADE".to_owned(),
        "n" => "SET NULL".to_owned(),
        "d" => "SET DEFAULT".to_owned(),
        // MySQL and MariaDB : the words of the action.
        other => other.replace('_', " ").to_uppercase(),
    }
}

/// Indexes whose rows follow each other, one row per column : `{ name, columns, unique, method, where }`.
#[derive(Debug, Default)]
struct IndexRows {
    order: Vec<String>,
    by_name: HashMap<String, (Document, Vec<Document>, Option<&'static str>)>,
}

/// Why an index is left out of a design.
const AN_EXPRESSION: &str = "holds an expression";

impl IndexRows {
    /// A column of an index, or why the index can not be shown (it is then left out).
    fn add(&mut self, name: &str, head: impl FnOnce() -> Document, column: Result<Document, &'static str>) {
        let entry = self.by_name.entry(name.to_owned()).or_insert_with(|| {
            self.order.push(name.to_owned());
            (head(), Vec::new(), None)
        });
        match column {
            Ok(column) => entry.1.push(column),
            Err(why) => entry.2 = entry.2.or(Some(why)),
        }
    }

    /// The indexes, each with its columns; one the designer can not show is said in the notes instead.
    fn done(mut self, notes: &mut Vec<String>) -> Vec<(Document, Vec<Document>)> {
        let mut made = Vec::with_capacity(self.order.len());
        for name in self.order {
            let Some((head, columns, why)) = self.by_name.remove(&name) else { continue };
            if why.is_some() || columns.is_empty() {
                let why = why.unwrap_or(AN_EXPRESSION);
                notes.push(format!("The index {name} {why} : the designer does not show it, and leaves it as it is."));
                continue;
            }
            made.push((head, columns));
        }
        made
    }
}

// ── MySQL and MariaDB ─────────────────────────────────────────────────────────────────────────────────────────────

/// A default of MySQL or MariaDB, from what `information_schema.COLUMNS` says.
fn mysql_default(
    kind: Kind,
    written: Option<&str>,
    extra: &str,
    data_type: Option<&DataType>,
    nullable: bool,
) -> Document {
    let Some(written) = written else { return default_doc("none", None) };
    let trimmed = written.trim();
    // MariaDB says `NULL` for a default of NULL, which is what a column which can be NULL has anyway.
    if kind == Kind::MariaDb && trimmed.eq_ignore_ascii_case("NULL") {
        return default_doc(if nullable { "none" } else { "null" }, None);
    }
    if let Some(bits) = trimmed.strip_prefix("b'").and_then(|bits| bits.strip_suffix('\'')) {
        let value = u64::from_str_radix(bits, 2).map_or_else(|_| trimmed.to_owned(), |value| value.to_string());
        return default_doc("value", Some(value));
    }
    let is_time = {
        let word: String =
            trimmed.chars().take_while(|character| character.is_ascii_alphabetic() || *character == '_').collect();
        ["CURRENT_TIMESTAMP", "NOW", "LOCALTIME", "LOCALTIMESTAMP", "CURRENT_DATE", "CURDATE"]
            .iter()
            .any(|known| known.eq_ignore_ascii_case(&word))
    };
    if kind == Kind::MariaDb {
        if let Some(value) = unquoted(kind, trimmed) {
            return default_doc("value", Some(value));
        }
        if is_number(trimmed) {
            return default_doc("value", Some(trimmed.to_owned()));
        }
        return default_doc("expression", Some(trimmed.to_owned()));
    }
    if extra.contains("default_generated") || is_time {
        // MySQL writes an expression without the parentheses it was given in, but the time of a change.
        let expression = if is_time { trimmed.to_owned() } else { format!("({trimmed})") };
        return default_doc("expression", Some(expression));
    }
    // A boolean of MySQL is a number : its value stays a number.
    if data_type.is_some_and(|data_type| data_type.group == Group::Boolean) && is_number(trimmed) {
        return default_doc("value", Some(trimmed.to_owned()));
    }
    default_doc("value", Some(written.to_owned()))
}

/// The charset a collation of MySQL belongs to : the start of its name.
fn charset_of(collation: &str) -> &str {
    collation.split('_').next().unwrap_or(collation)
}

fn mysql(kind: Kind, owner: &str, rows: &Rows) -> Found {
    let mut found = Found::default();
    let table_row = rows.get(TABLE).and_then(|rows| rows.first());
    let table_collation = table_row.and_then(|row| said(row, "collation")).unwrap_or_default();
    let mut options = Document::new();
    let mut next_number = None;
    if let Some(row) = table_row {
        if let Some(engine) = said(row, "engine") {
            options.insert("engine", engine);
        }
        if !table_collation.is_empty() {
            options.insert("charset", charset_of(&table_collation));
            options.insert("collation", &table_collation);
        }
        if let Some(comment) = said(row, "comment") {
            found.table.insert("comment", comment);
        }
        next_number = whole_of(row, "auto_increment").filter(|number| *number > 1);
    }
    found.table.insert("options", options);

    for row in rows.get(COLUMNS).map(Vec::as_slice).unwrap_or_default() {
        let name = text_of(row, "name").unwrap_or_default();
        let data_type = text_of(row, "data_type").unwrap_or_default().to_lowercase();
        let column_type = text_of(row, "column_type").unwrap_or_default();
        let lowered = column_type.to_lowercase();
        let extra = text_of(row, "extra").unwrap_or_default().to_lowercase();
        let nullable = text_of(row, "is_nullable").is_some_and(|nullable| nullable.eq_ignore_ascii_case("YES"));
        let mut column = doc! { "name": &name };
        let (_, args, _) = parse_type(&column_type);
        let listed = if data_type == "tinyint" && lowered.starts_with("tinyint(1)") {
            type_of(kind, "BOOLEAN")
        } else {
            type_of(kind, &data_type)
        };
        match listed {
            Some(listed) => {
                column.insert("type", listed.name);
                put_params(&mut column, listed, &args);
            }
            None => {
                column.insert("type", &column_type);
            }
        }
        if lowered.contains(" unsigned") {
            column.insert("unsigned", true);
        }
        column.insert("nullable", nullable);
        let auto = extra.contains("auto_increment");
        if auto {
            column.insert("autoIncrement", true);
            if let Some(start) = next_number {
                column.insert("identity", doc! { "start": start });
            }
        }
        if extra.contains("on update current_timestamp") {
            column.insert("onUpdateCurrentTimestamp", true);
        }
        let generated = extra.contains("virtual generated") || extra.contains("stored generated");
        if generated {
            column.insert(
                "computed",
                doc! {
                    "expression": without_parentheses(&text_of(row, "generation").unwrap_or_default()),
                    "stored": extra.contains("stored generated"),
                },
            );
        }
        let default = if generated || auto {
            default_doc("none", None)
        } else {
            mysql_default(kind, text_of(row, "column_default").as_deref(), &extra, listed, nullable)
        };
        column.insert("default", default);
        if let Some(collation) = said(row, "collation").filter(|collation| *collation != table_collation) {
            if let Some(charset) = said(row, "charset") {
                column.insert("charset", charset);
            }
            column.insert("collation", collation);
        }
        if let Some(comment) = said(row, "comment") {
            column.insert("comment", comment);
        }
        column.insert("originalName", &name);
        found.columns.push(column);
    }

    let mut indexes = IndexRows::default();
    for row in rows.get(INDEXES).map(Vec::as_slice).unwrap_or_default() {
        let Some(name) = text_of(row, "name") else { continue };
        let unique = !flag_of(row, "non_unique");
        let index_type = text_of(row, "index_type").unwrap_or_default().to_uppercase();
        let column = text_of(row, "column_name").ok_or(AN_EXPRESSION).map(|column_name| {
            let mut part = doc! {
                "name": column_name,
                "order": if text_of(row, "collation").as_deref() == Some("D") { "DESC" } else { "ASC" },
            };
            if let Some(length) = whole_of(row, "sub_part") {
                part.insert("length", length);
            }
            part
        });
        indexes.add(
            &name,
            || {
                let mut head = doc! { "name": &name, "unique": unique };
                if matches!(index_type.as_str(), "HASH" | "FULLTEXT" | "SPATIAL") {
                    head.insert("method", &index_type);
                }
                head
            },
            column,
        );
    }
    for (head, columns) in indexes.done(&mut found.notes) {
        let name = head.get_str("name").unwrap_or_default().to_owned();
        let names: Vec<String> =
            columns.iter().map(|part| part.get_str("name").unwrap_or_default().to_owned()).collect();
        if name == "PRIMARY" {
            found.primary = Some((None, names));
            continue;
        }
        let unique = head.get_bool("unique").unwrap_or(false);
        let plain = !head.contains_key("method")
            && columns.iter().all(|part| part.get_str("order").ok() == Some("ASC") && !part.contains_key("length"));
        if unique && plain {
            found.uniques.push(Unique { name, columns: names, constraint: false });
            continue;
        }
        let mut index = head;
        index.insert("columns", columns);
        index.insert("originalName", &name);
        found.indexes.push(index);
    }

    // InnoDB checks a key the moment a row changes either way : MariaDB calls what it does without a word RESTRICT,
    // which is NO ACTION.
    let mysql_action = |written: &str| match action_words(written).as_str() {
        "RESTRICT" => "NO ACTION".to_owned(),
        other => other.to_owned(),
    };
    found.keys = foreign_keys(rows.get(KEYS).map(Vec::as_slice).unwrap_or_default(), owner, mysql_action);

    for row in rows.get(CHECKS).map(Vec::as_slice).unwrap_or_default() {
        let Some(name) = text_of(row, "name") else { continue };
        let expression = text_of(row, "expression").unwrap_or_default();
        if field(row, "enforced").is_some() && !flag_of(row, "enforced") {
            found.notes.push(format!("The check {name} is not enforced : the designer leaves it as it is."));
            continue;
        }
        // MariaDB keeps a column of JSON as a LONGTEXT the value of which has to be JSON.
        let json_of = |column: &Document| {
            let column_name = column.get_str("name").unwrap_or_default();
            let lowered = expression.replace(['`', ' '], "").to_lowercase();
            kind == Kind::MariaDb
                && lowered == format!("json_valid({})", column_name.to_lowercase())
                && column.get_str("type").is_ok_and(|kind| kind.eq_ignore_ascii_case("LONGTEXT"))
        };
        if let Some(column) = found.columns.iter_mut().find(|column| json_of(column)) {
            column.insert("type", "JSON");
            // The LONGTEXT under it is utf8mb4_bin : a JSON column has no character set nor collation of its own.
            column.remove("charset");
            column.remove("collation");
            continue;
        }
        found
            .checks
            .push(doc! { "name": &name, "expression": without_parentheses(&expression), "originalName": &name });
    }
    found
}

// ── PostgreSQL ────────────────────────────────────────────────────────────────────────────────────────────────────

/// A default of PostgreSQL (`pg_get_expr`) : `'new'::character varying` is a value, `now()` an expression.
fn postgresql_default(written: &str) -> Document {
    let trimmed = written.trim();
    let bare = trimmed.strip_prefix('(').and_then(|inner| inner.strip_suffix(')')).unwrap_or(trimmed);
    let without_cast = |text: &str| -> String {
        // `'a'::text`, `'{}'::jsonb`, `NULL::character varying` : the value before its cast.
        let mut quoted = false;
        let bytes = text.as_bytes();
        for (at, byte) in bytes.iter().enumerate() {
            match byte {
                b'\'' => quoted = !quoted,
                b':' if !quoted && bytes.get(at + 1) == Some(&b':') => return text[..at].trim().to_owned(),
                _ => {}
            }
        }
        text.to_owned()
    };
    let value = without_cast(bare);
    if value.eq_ignore_ascii_case("NULL") {
        return default_doc("null", None);
    }
    if let Some(text) = unquoted(Kind::PostgreSql, &value) {
        return default_doc("value", Some(text));
    }
    if is_number(&value) || value.eq_ignore_ascii_case("true") || value.eq_ignore_ascii_case("false") {
        return default_doc("value", Some(value));
    }
    default_doc("expression", Some(trimmed.to_owned()))
}

/// Whether a constraint of PostgreSQL holds less than it says : not validated on the rows there are (`NOT VALID`), or
/// not checked at all (`NOT ENFORCED`, PostgreSQL 18 on). Made again, it would hold : the designer leaves it out.
fn loose(row: &Document) -> bool {
    let definition = text_of(row, "definition").unwrap_or_default();
    definition.contains("NOT VALID")
        || definition.trim_end().ends_with("NOT ENFORCED")
        || field(row, "validated").is_some() && !flag_of(row, "validated")
}

fn postgresql(owner: &str, rows: &Rows, notes: &mut Vec<String>) -> Found {
    let kind = Kind::PostgreSql;
    let mut found = Found::default();
    let mut options = Document::new();
    if let Some(row) = rows.get(TABLE).and_then(|rows| rows.first()) {
        if let Some(comment) = said(row, "comment") {
            found.table.insert("comment", comment);
        }
        if text_of(row, "persistence").as_deref() == Some("u") {
            options.insert("unlogged", true);
        }
        if let Some(tablespace) = said(row, "tablespace") {
            options.insert("tablespace", tablespace);
        }
    }
    found.table.insert("options", options);

    for row in rows.get(COLUMNS).map(Vec::as_slice).unwrap_or_default() {
        let name = text_of(row, "name").unwrap_or_default();
        let formatted = text_of(row, "formatted").unwrap_or_default();
        let (base, args, array) = parse_type(&formatted);
        let identity = text_of(row, "identity").unwrap_or_default();
        let generated = text_of(row, "generated").unwrap_or_default();
        let default = text_of(row, "default_expr");
        let serial = identity.is_empty()
            && !array
            && default.as_deref().is_some_and(|default| default.trim_start().starts_with("nextval("));
        let mut column = doc! { "name": &name };
        let serial_type = match base.as_str() {
            "integer" if serial => Some("serial"),
            "bigint" if serial => Some("bigserial"),
            "smallint" if serial => Some("smallserial"),
            _ => None,
        };
        if let Some(serial_type) = serial_type {
            column.insert("type", serial_type);
        } else if let Some(listed) = type_of(kind, &base) {
            column.insert("type", listed.name);
            put_params(&mut column, listed, &args);
        } else {
            let written = formatted.trim().trim_end_matches("[]").trim_end().to_owned();
            column.insert("type", written);
        }
        if array {
            column.insert("array", true);
        }
        column.insert("nullable", !flag_of(row, "not_null"));
        if identity == "a" || identity == "d" {
            column.insert("autoIncrement", true);
            let mut made = doc! { "always": identity == "a" };
            if let Some(start) = whole_of(row, "identity_start").filter(|start| *start != 1) {
                made.insert("start", start);
            }
            if let Some(step) = whole_of(row, "identity_increment").filter(|step| *step != 1) {
                made.insert("increment", step);
            }
            column.insert("identity", made);
        }
        // `s` : kept (STORED); `v` : computed when it is read (VIRTUAL, PostgreSQL 18 on).
        if generated == "s" || generated == "v" {
            column.insert(
                "computed",
                doc! {
                    "expression": without_parentheses(default.as_deref().unwrap_or_default()),
                    "stored": generated == "s",
                },
            );
            column.insert("default", default_doc("none", None));
        } else if serial || identity == "a" || identity == "d" {
            column.insert("default", default_doc("none", None));
        } else {
            column.insert("default", default.as_deref().map_or_else(|| default_doc("none", None), postgresql_default));
        }
        if let Some(collation) = said(row, "collation") {
            column.insert("collation", collation);
        }
        if let Some(comment) = said(row, "comment") {
            column.insert("comment", comment);
        }
        column.insert("originalName", &name);
        found.columns.push(column);
    }

    for row in rows.get(CONSTRAINTS).map(Vec::as_slice).unwrap_or_default() {
        let Some(name) = text_of(row, "name") else { continue };
        let columns = names_of(row, "columns");
        match text_of(row, "type").as_deref() {
            Some("p") => found.primary = Some((Some(name), columns)),
            Some("u") => found.uniques.push(Unique { name, columns, constraint: true }),
            Some("f") if loose(row) => notes.push(format!(
                "The foreign key {name} is not validated or not enforced : the designer leaves it as it is."
            )),
            Some("f") => {
                let mut key = doc! {
                    "name": &name,
                    "columns": columns,
                    "refTable": text_of(row, "ref_table").unwrap_or_default(),
                    "refColumns": names_of(row, "ref_columns"),
                    "onDelete": action_words(&text_of(row, "on_delete").unwrap_or_default()),
                    "onUpdate": action_words(&text_of(row, "on_update").unwrap_or_default()),
                    "originalName": &name,
                };
                if let Some(schema) = said(row, "ref_schema").filter(|schema| schema != owner) {
                    key.insert("refSchema", schema);
                }
                found.keys.push(key);
            }
            Some("c") => {
                let definition = text_of(row, "definition").unwrap_or_default();
                if loose(row) {
                    notes.push(format!(
                        "The check {name} is not validated or not enforced : the designer leaves it as it is."
                    ));
                    continue;
                }
                let expression = definition.trim().strip_prefix("CHECK").unwrap_or(&definition).trim();
                let expression = expression.strip_suffix("NO INHERIT").unwrap_or(expression).trim();
                found.checks.push(doc! {
                    "name": &name, "expression": without_parentheses(expression), "originalName": &name,
                });
            }
            Some("x") => notes
                .push(format!("The exclusion constraint {name} is not shown by the designer : it is left as it is.")),
            _ => {}
        }
    }

    for row in rows.get(INDEXES).map(Vec::as_slice).unwrap_or_default() {
        let Some(name) = text_of(row, "name") else { continue };
        let parts: Vec<serde_json::Value> =
            text_of(row, "columns").and_then(|written| serde_json::from_str(&written).ok()).unwrap_or_default();
        let expression = flag_of(row, "expressions") || parts.iter().any(|part| !part["name"].is_string());
        if expression || flag_of(row, "includes") {
            let what = if expression { "holds an expression" } else { "includes columns (INCLUDE)" };
            notes.push(format!("The index {name} {what} : the designer does not show it, and leaves it as it is."));
            continue;
        }
        let columns: Vec<Document> = parts
            .iter()
            .map(|part| {
                doc! {
                    "name": part["name"].as_str().unwrap_or_default(),
                    "order": if part["desc"].as_bool() == Some(true) { "DESC" } else { "ASC" },
                }
            })
            .collect();
        let mut index = doc! { "name": &name, "columns": columns, "unique": flag_of(row, "is_unique") };
        if let Some(method) = said(row, "method").filter(|method| method != "btree") {
            index.insert("method", method);
        }
        if let Some(predicate) = said(row, "predicate") {
            index.insert("where", without_parentheses(&predicate));
        }
        index.insert("originalName", &name);
        found.indexes.push(index);
    }
    found
}

/// The design of a table of a database asked in SQL, from the rows of its [`queries`]. `owner` is the one they were
/// asked with.
#[must_use]
pub fn design_of(kind: Kind, owner: &str, table: &str, rows: &Rows) -> Read {
    let owner = if owner.is_empty() { kind.default_schema().unwrap_or_default() } else { owner };
    let found_table = rows.get(TABLE).is_some_and(|rows| !rows.is_empty());
    let found_columns = rows.get(COLUMNS).is_some_and(|rows| !rows.is_empty());
    if !found_table && !found_columns {
        return Read { found: false, design: Document::new(), notes: Vec::new() };
    }
    let mut notes = Vec::new();
    for (name, what) in [
        (COLUMNS, "the columns"),
        (INDEXES, "the indexes"),
        (KEYS, "the foreign keys"),
        (CHECKS, "the checks"),
        (CONSTRAINTS, "the keys and the checks"),
    ] {
        let asked = queries(kind, owner, table).iter().any(|query| query.name == name);
        if asked && !rows.contains_key(name) {
            notes.push(format!(
                "The catalog of the server did not say {what} of the table : the designer does not show them, and leaves them as they are."
            ));
        }
    }
    let mut found = match kind {
        Kind::MySql | Kind::MariaDb => mysql(kind, owner, rows),
        Kind::PostgreSql => postgresql(owner, rows, &mut notes),
        Kind::MongoDb => Found::default(),
    };
    found.notes.splice(0..0, notes);
    referred_by(kind, owner, rows.get(REFERRED).map(Vec::as_slice).unwrap_or_default(), &mut found);
    let schema = kind.default_schema().map(|_| owner);
    found.into_design(kind, schema, table)
}

/// The columns other tables refer to, marked with the foreign keys which do (`referredBy` : `{ table, name }`), and
/// said in one note : no database removes such a column, nor the key it refers to, and some change little of it
/// ([`crate::alter`] says so before anything runs).
fn referred_by(kind: Kind, owner: &str, rows: &[Document], found: &mut Found) {
    let mut keys: Vec<String> = Vec::new();
    for row in rows {
        let (Some(table), Some(name)) = (text_of(row, "table_name"), text_of(row, "name")) else { continue };
        let table = match said(row, "schema").filter(|schema| !schema.is_empty() && schema != owner) {
            Some(schema) => format!("{schema}.{table}"),
            None => table,
        };
        let columns = match text_of(row, "column_name") {
            Some(column) => vec![column],
            None => names_of(row, "columns"),
        };
        for column in &columns {
            let Some(column) = found.columns.iter_mut().find(|known| {
                known.get_str("name").is_ok_and(|known| match kind {
                    Kind::MySql | Kind::MariaDb => known.eq_ignore_ascii_case(column),
                    _ => known == column,
                })
            }) else {
                continue;
            };
            let by = Bson::Document(doc! { "table": &table, "name": &name });
            match column.get_array_mut("referredBy") {
                Ok(list) if list.contains(&by) => {}
                Ok(list) => list.push(by),
                Err(_) => {
                    column.insert("referredBy", vec![by]);
                }
            }
        }
        let said = format!("{name} of {table}");
        if !keys.contains(&said) {
            keys.push(said);
        }
    }
    if !keys.is_empty() {
        found.notes.push(format!("Other tables refer to this one : {}.", keys.join(", ")));
    }
}

// ── MongoDB ───────────────────────────────────────────────────────────────────────────────────────────────────────

/// The keywords of a field of `$jsonSchema` the designer shows.
const FIELD_KEYWORDS: [&str; 9] =
    ["bsonType", "description", "enum", "minimum", "maximum", "minLength", "maxLength", "pattern", "items"];

/// The keywords of the root of `$jsonSchema` the designer shows.
const ROOT_KEYWORDS: [&str; 5] = ["bsonType", "required", "properties", "additionalProperties", "description"];

/// A whole number of a document of MongoDB.
fn whole(value: Option<&Bson>) -> Option<i64> {
    match value? {
        Bson::Int32(number) => Some(i64::from(*number)),
        Bson::Int64(number) => Some(*number),
        #[expect(clippy::cast_possible_truncation, reason = "a whole number")]
        Bson::Double(number) if number.fract() == 0.0 => Some(*number as i64),
        _ => None,
    }
}

/// The type of the designer `bsonType` names. A field which can be left out takes `null` too : the designer writes it so.
fn type_of_kinds(kinds: &Bson) -> Option<String> {
    let kinds: Vec<&str> = match kinds {
        Bson::String(kind) => vec![kind.as_str()],
        Bson::Array(kinds) => kinds.iter().filter_map(Bson::as_str).filter(|kind| *kind != "null").collect(),
        _ => return None,
    };
    match kinds.as_slice() {
        [kind] => Some((*kind).to_owned()),
        ["object", "array"] | ["array", "object"] => Some(crate::types::MIXED.to_owned()),
        _ => None,
    }
}

/// The field of a design for a property of `$jsonSchema`, or why it can not be one.
fn field_of(name: &str, property: &Document, required: bool) -> Result<Document, String> {
    if let Some(unknown) = property.keys().find(|key| !FIELD_KEYWORDS.contains(&key.as_str())) {
        return Err(format!("the field {name} is checked with {unknown}"));
    }
    let type_name = match property.get("bsonType") {
        Some(kinds @ (Bson::String(_) | Bson::Array(_))) => {
            type_of_kinds(kinds).ok_or_else(|| format!("the field {name} takes values of several types"))?
        }
        _ => return Err(format!("the field {name} has no bsonType")),
    };
    let Some(listed) = type_of(Kind::MongoDb, &type_name) else {
        return Err(format!("the field {name} is of the type {type_name}"));
    };
    let mut column = doc! { "name": name, "type": listed.name, "nullable": !required };
    if let Some(description) = property.get_str("description").ok().filter(|text| !text.is_empty()) {
        column.insert("comment", description);
    }
    if let Some(Bson::Array(values)) = property.get("enum") {
        let values: Vec<String> = values.iter().filter(|value| !matches!(value, Bson::Null)).map(to_text).collect();
        column.insert("values", values);
    }
    for (keyword, key) in [("minimum", "minimum"), ("maximum", "maximum")] {
        if let Some(number) = property.get(keyword).and_then(am_value::js::value::as_number) {
            column.insert(key, number);
        }
    }
    if let Some(length) = whole(property.get("minLength")) {
        column.insert("minLength", length);
    }
    if let Some(length) = whole(property.get("maxLength")) {
        column.insert("length", length);
    }
    if let Ok(pattern) = property.get_str("pattern") {
        column.insert("pattern", pattern);
    }
    match property.get("items") {
        None => {}
        Some(Bson::Document(items)) if items.keys().all(|key| key == "bsonType") => {
            match items.get("bsonType").map(type_of_kinds) {
                Some(Some(kind)) => _ = column.insert("items", kind),
                Some(None) => return Err(format!("the items of the field {name} are of several types")),
                None => {}
            }
        }
        Some(_) => return Err(format!("the items of the field {name} are checked further")),
    }
    column.insert("originalName", name);
    Ok(column)
}

/// The design of a collection of MongoDB, from what `listCollections` says of it (`info`) and `listIndexes` gives.
#[must_use]
pub fn collection(name: &str, info: &Document, indexes: &[Document]) -> Read {
    let mut notes = Vec::new();
    let options = info.get_document("options").cloned().unwrap_or_default();
    let mut design = doc! { "name": name, "originalName": name, "ifNotExists": false };
    let mut columns: Vec<Document> = Vec::new();
    let mut table_options = Document::new();
    let mut kept_validator = false;
    match options.get_document("validator") {
        Ok(validator) if validator.is_empty() => {}
        Ok(validator) => match validator.get_document("$jsonSchema") {
            Ok(schema) if validator.len() == 1 => {
                let required: Vec<String> = schema
                    .get_array("required")
                    .map(|required| required.iter().filter_map(|name| name.as_str().map(str::to_owned)).collect())
                    .unwrap_or_default();
                if let Some(unknown) = schema.keys().find(|key| !ROOT_KEYWORDS.contains(&key.as_str())) {
                    kept_validator = true;
                    notes.push(format!("The validator checks {unknown} : the designer keeps the validator as it is."));
                }
                if let Ok(description) = schema.get_str("description") {
                    design.insert("comment", description);
                }
                if schema.get("additionalProperties") == Some(&Bson::Boolean(false)) {
                    table_options.insert("strict", true);
                }
                let strict = table_options.get_bool("strict").unwrap_or(false);
                for (field, property) in schema.get_document("properties").map(Document::iter).into_iter().flatten() {
                    let Bson::Document(property) = property else {
                        kept_validator = true;
                        continue;
                    };
                    // The designer adds `_id : {}` to a collection which takes only its fields.
                    if field == "_id" && property.is_empty() && strict {
                        continue;
                    }
                    match field_of(field, property, required.contains(field)) {
                        Ok(column) => columns.push(column),
                        Err(why) => {
                            kept_validator = true;
                            notes.push(format!("The designer does not show all of the validator : {why}."));
                        }
                    }
                }
            }
            _ => {
                kept_validator = true;
                notes.push(
                    "The validator of the collection is a query, not a $jsonSchema : the designer keeps it as it is."
                        .to_owned(),
                );
            }
        },
        Err(_) => {}
    }
    if kept_validator {
        design.insert("validatorKept", true);
    }
    if let Ok(level) = options.get_str("validationLevel").map(str::to_owned)
        && level != "strict"
    {
        table_options.insert("validationLevel", level);
    }
    if let Ok(action) = options.get_str("validationAction").map(str::to_owned)
        && action != "error"
    {
        table_options.insert("validationAction", action);
    }
    if options.get_bool("capped").unwrap_or(false) {
        table_options.insert("capped", true);
        if let Some(size) = whole(options.get("size")) {
            table_options.insert("size", size);
        }
        if let Some(max) = whole(options.get("max")) {
            table_options.insert("max", max);
        }
    }
    if let Ok(series) = options.get_document("timeseries") {
        if let Ok(time) = series.get_str("timeField") {
            table_options.insert("timeField", time);
        }
        if let Ok(meta) = series.get_str("metaField") {
            table_options.insert("metaField", meta);
        }
        if let Some(granularity) = series.get_str("granularity").ok().filter(|granularity| *granularity != "seconds") {
            table_options.insert("granularity", granularity);
        }
    }
    if options.contains_key("clusteredIndex") && !options.contains_key("timeseries") {
        table_options.insert("clustered", true);
    }
    if let Some(seconds) = whole(options.get("expireAfterSeconds")) {
        table_options.insert("expireAfterSeconds", seconds);
    }
    if let Ok(collation) = options.get_document("collation") {
        if let Ok(locale) = collation.get_str("locale") {
            table_options.insert("locale", locale);
        }
        if let Some(strength) = whole(collation.get("strength")).filter(|strength| *strength != 3) {
            table_options.insert("strength", strength);
        }
    }

    let mut design_indexes: Vec<Document> = Vec::new();
    for index in indexes {
        let Ok(index_name) = index.get_str("name") else { continue };
        if index_name == "_id_" {
            continue;
        }
        let key = index.get_document("key").cloned().unwrap_or_default();
        let known = [
            "v",
            "key",
            "name",
            "unique",
            "ns",
            "weights",
            "default_language",
            "language_override",
            "textIndexVersion",
        ];
        if let Some(option) = index.keys().find(|option| !known.contains(&option.as_str())) {
            notes.push(format!(
                "The index {index_name} has the option {option} : the designer does not show it, and leaves it as it is."
            ));
            continue;
        }
        let unique = index.get_bool("unique").unwrap_or(false);
        let mut parts: Vec<Document> = Vec::new();
        let mut method: Option<String> = None;
        if key.contains_key("_fts") {
            method = Some("text".to_owned());
            for (field, _) in index.get_document("weights").map(Document::iter).into_iter().flatten() {
                parts.push(doc! { "name": field, "order": "ASC" });
            }
        } else {
            for (field, order) in &key {
                match order {
                    Bson::String(kind) => method = Some(kind.clone()),
                    other => {
                        let descending = am_value::js::value::as_number(other).is_some_and(|order| order < 0.0);
                        parts.push(doc! { "name": field, "order": if descending { "DESC" } else { "ASC" } });
                        continue;
                    }
                }
                parts.push(doc! { "name": field, "order": "ASC" });
            }
        }
        // A unique index of one field, with the name MongoDB gives it, is the unique flag of the field.
        let single = parts.len() == 1 && method.is_none() && parts[0].get_str("order").ok() == Some("ASC");
        if unique && single {
            let field = parts[0].get_str("name").unwrap_or_default().to_owned();
            if let Some(column) = columns.iter_mut().find(|column| column.get_str("name").ok() == Some(field.as_str()))
                && !column.contains_key("uniqueName")
            {
                column.insert("unique", true);
                column.insert("uniqueName", index_name);
                column.insert("uniqueKind", "index");
                continue;
            }
        }
        let mut made = doc! { "name": index_name, "columns": parts, "unique": unique, "originalName": index_name };
        if let Some(method) = method {
            made.insert("method", method);
        }
        design_indexes.push(made);
    }
    design.insert("columns", columns);
    design.insert("indexes", design_indexes);
    design.insert("foreignKeys", Vec::<Document>::new());
    design.insert("checks", Vec::<Document>::new());
    design.insert("options", table_options);
    if info.get_str("type").ok() == Some("view") {
        notes.insert(0, format!("{name} is a view : it has no fields or indexes of its own."));
    }
    Read { found: true, design, notes }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design;

    fn rows(pairs: Vec<(&str, Vec<Document>)>) -> Rows {
        pairs.into_iter().map(|(name, rows)| (name.to_owned(), rows)).collect()
    }

    fn columns_of(read: &Read) -> Vec<Document> {
        read.design
            .get_array("columns")
            .expect("columns")
            .iter()
            .filter_map(|column| column.as_document().cloned())
            .collect()
    }

    /// The design read back holds no error : the designer opens it as it opens a design of its own.
    fn without_errors(kind: Kind, read: &Read) {
        let (table, mut issues) = design::read(kind, &read.design);
        issues.extend(design::check(kind, &table));
        let errors: Vec<_> = issues.iter().filter(|issue| issue.is_error()).collect();
        assert!(errors.is_empty(), "{errors:?}\n{}", read.design);
    }

    #[test]
    fn a_type_of_a_catalog_is_its_name_its_parameters_and_whether_it_is_a_list() {
        assert_eq!(parse_type("numeric(12,2)"), ("numeric".to_owned(), vec!["12".to_owned(), "2".to_owned()], false));
        assert_eq!(parse_type("timestamp(3) with time zone").0, "timestamp with time zone");
        assert_eq!(parse_type("timestamp(3) with time zone").1, ["3"]);
        assert_eq!(
            parse_type("character varying(30)[]"),
            ("character varying".to_owned(), vec!["30".to_owned()], true)
        );
        assert_eq!(parse_type("enum('a','it''s','x,y')").1, ["'a'", "'it''s'", "'x,y'"]);
        assert_eq!(parse_type("bigint unsigned"), ("bigint unsigned".to_owned(), vec![], false));
        assert_eq!(without_parentheses("((0))"), "0");
        assert_eq!(without_parentheses("(a) + (b)"), "(a) + (b)");
        assert_eq!(unquoted(Kind::MySql, "'it''s a \\\\ b'"), Some("it's a \\ b".to_owned()));
        assert_eq!(unquoted(Kind::PostgreSql, "'a'::text"), None);
    }

    #[test]
    fn a_table_of_mysql_is_read_with_its_keys_indexes_and_defaults() {
        let read = design_of(
            Kind::MySql,
            "shop",
            "orders",
            &rows(vec![
                (
                    TABLE,
                    vec![
                        doc! { "engine": "InnoDB", "collation": "utf8mb4_0900_ai_ci", "comment": "All orders", "auto_increment": 58_i64 },
                    ],
                ),
                (
                    COLUMNS,
                    vec![
                        doc! { "name": "id", "data_type": "bigint", "column_type": "bigint unsigned", "is_nullable": "NO", "column_default": Bson::Null, "extra": "auto_increment", "collation": Bson::Null, "comment": "" },
                        doc! { "name": "email", "data_type": "varchar", "column_type": "varchar(255)", "is_nullable": "NO", "column_default": Bson::Null, "extra": "", "charset": "utf8mb4", "collation": "utf8mb4_bin", "comment": "" },
                        doc! { "name": "state", "data_type": "enum", "column_type": "enum('new','paid','it''s')", "is_nullable": "YES", "column_default": "new", "extra": "", "collation": "utf8mb4_0900_ai_ci", "comment": "" },
                        doc! { "name": "total", "data_type": "decimal", "column_type": "decimal(12,2)", "is_nullable": "YES", "column_default": "0.00", "extra": "", "comment": "money" },
                        doc! { "name": "paid", "data_type": "tinyint", "column_type": "tinyint(1)", "is_nullable": "YES", "column_default": "1", "extra": "" },
                        doc! { "name": "at", "data_type": "datetime", "column_type": "datetime(3)", "is_nullable": "NO", "column_default": "CURRENT_TIMESTAMP(3)", "extra": "DEFAULT_GENERATED on update CURRENT_TIMESTAMP(3)" },
                        doc! { "name": "code", "data_type": "char", "column_type": "char(36)", "is_nullable": "YES", "column_default": "uuid()", "extra": "DEFAULT_GENERATED" },
                        doc! { "name": "twice", "data_type": "decimal", "column_type": "decimal(13,2)", "is_nullable": "YES", "column_default": Bson::Null, "extra": "STORED GENERATED", "generation": "(`total` * 2)" },
                        doc! { "name": "customer_id", "data_type": "int", "column_type": "int", "is_nullable": "NO", "extra": "" },
                    ],
                ),
                (
                    INDEXES,
                    vec![
                        doc! { "name": "PRIMARY", "non_unique": 0, "column_name": "id", "collation": "A", "index_type": "BTREE" },
                        doc! { "name": "email", "non_unique": 0, "column_name": "email", "collation": "A", "index_type": "BTREE" },
                        doc! { "name": "ix_at", "non_unique": 1, "column_name": "at", "collation": "D", "index_type": "BTREE" },
                        doc! { "name": "ft", "non_unique": 1, "column_name": "state", "collation": Bson::Null, "index_type": "FULLTEXT" },
                        doc! { "name": "fn", "non_unique": 1, "column_name": Bson::Null, "collation": "A", "index_type": "BTREE" },
                    ],
                ),
                (
                    KEYS,
                    vec![
                        doc! { "name": "fk_customer", "column_name": "customer_id", "ref_schema": "shop", "ref_table": "customers", "ref_column": "id", "on_update": "NO ACTION", "on_delete": "CASCADE" },
                    ],
                ),
                (CHECKS, vec![doc! { "name": "orders_chk_1", "expression": "(`total` >= 0)", "enforced": "YES" }]),
            ]),
        );
        assert!(read.found);
        without_errors(Kind::MySql, &read);
        let columns = columns_of(&read);
        assert_eq!(
            columns[0],
            doc! {
                "name": "id", "type": "BIGINT", "unsigned": true, "nullable": false, "autoIncrement": true,
                "identity": { "start": 58_i64 }, "default": { "kind": "none" }, "originalName": "id", "primaryKey": true,
            }
        );
        assert_eq!(columns[1].get_str("collation").ok(), Some("utf8mb4_bin"));
        assert_eq!(columns[1].get_str("uniqueName").ok(), Some("email"));
        assert_eq!(columns[1].get_bool("unique").ok(), Some(true));
        assert_eq!(columns[2].get_array("values").expect("values").len(), 3);
        assert_eq!(columns[2].get_document("default").expect("default"), &doc! { "kind": "value", "value": "new" });
        assert!(!columns[2].contains_key("collation"));
        assert_eq!(columns[3].get_i64("precision").ok(), Some(12));
        assert_eq!(columns[4].get_str("type").ok(), Some("BOOLEAN"));
        assert_eq!(columns[5].get_i64("precision").ok(), Some(3));
        assert_eq!(columns[5].get_bool("onUpdateCurrentTimestamp").ok(), Some(true));
        assert_eq!(
            columns[5].get_document("default").expect("default"),
            &doc! { "kind": "expression", "value": "CURRENT_TIMESTAMP(3)" }
        );
        assert_eq!(
            columns[6].get_document("default").expect("default"),
            &doc! { "kind": "expression", "value": "(uuid())" }
        );
        assert_eq!(
            columns[7].get_document("computed").expect("computed"),
            &doc! { "expression": "`total` * 2", "stored": true }
        );
        let indexes = read.design.get_array("indexes").expect("indexes");
        assert_eq!(indexes.len(), 2, "{indexes:?}");
        assert!(read.notes.iter().any(|note| note.contains("fn")), "{:?}", read.notes);
        let keys = read.design.get_array("foreignKeys").expect("keys");
        assert_eq!(keys[0].as_document().and_then(|key| key.get_str("onDelete").ok()), Some("CASCADE"));
        assert!(!keys[0].as_document().expect("key").contains_key("refSchema"));
        let checks = read.design.get_array("checks").expect("checks");
        assert_eq!(checks[0].as_document().and_then(|check| check.get_str("expression").ok()), Some("`total` >= 0"));
        let options = read.design.get_document("options").expect("options");
        assert_eq!(options.get_str("charset").ok(), Some("utf8mb4"));
    }

    #[test]
    fn mariadb_says_its_defaults_quoted_and_keeps_json_as_a_checked_text() {
        let read = design_of(
            Kind::MariaDb,
            "shop",
            "t",
            &rows(vec![
                (TABLE, vec![doc! { "engine": "InnoDB", "collation": "utf8mb4_general_ci" }]),
                (
                    COLUMNS,
                    vec![
                        doc! { "name": "a", "data_type": "varchar", "column_type": "varchar(10)", "is_nullable": "YES", "column_default": "'it''s'", "extra": "" },
                        doc! { "name": "b", "data_type": "int", "column_type": "int(11)", "is_nullable": "YES", "column_default": "NULL", "extra": "" },
                        doc! { "name": "c", "data_type": "datetime", "column_type": "datetime", "is_nullable": "NO", "column_default": "current_timestamp()", "extra": "" },
                        doc! { "name": "data", "data_type": "longtext", "column_type": "longtext", "is_nullable": "YES", "column_default": Bson::Null, "extra": "", "charset": "utf8mb4", "collation": "utf8mb4_bin" },
                    ],
                ),
                (CHECKS, vec![doc! { "name": "data", "expression": "json_valid(`data`)", "level": "Column" }]),
            ]),
        );
        without_errors(Kind::MariaDb, &read);
        let columns = columns_of(&read);
        assert_eq!(columns[0].get_document("default").expect("default"), &doc! { "kind": "value", "value": "it's" });
        assert_eq!(columns[1].get_document("default").expect("default"), &doc! { "kind": "none" });
        assert!(!columns[1].contains_key("length"));
        assert_eq!(
            columns[2].get_document("default").expect("default"),
            &doc! { "kind": "expression", "value": "current_timestamp()" }
        );
        assert_eq!(columns[3].get_str("type").ok(), Some("JSON"));
        assert!(!columns[3].contains_key("charset") && !columns[3].contains_key("collation"));
        assert!(read.design.get_array("checks").expect("checks").is_empty());
    }

    #[test]
    fn a_table_of_postgresql_is_read_with_its_identities_serials_and_constraints() {
        let read = design_of(
            Kind::PostgreSql,
            "sales",
            "Orders",
            &rows(vec![
                (TABLE, vec![doc! { "comment": "All", "persistence": "u", "tablespace": Bson::Null }]),
                (
                    COLUMNS,
                    vec![
                        doc! { "name": "id", "formatted": "bigint", "not_null": true, "default_expr": Bson::Null, "identity": "a", "generated": "", "identity_start": "10", "identity_increment": "2" },
                        doc! { "name": "number", "formatted": "integer", "not_null": true, "default_expr": "nextval('\"Orders_number_seq\"'::regclass)", "identity": "", "generated": "" },
                        doc! { "name": "tags", "formatted": "character varying(30)[]", "not_null": false, "identity": "", "generated": "", "collation": "C" },
                        doc! { "name": "at", "formatted": "timestamp(3) with time zone", "not_null": false, "default_expr": "now()", "identity": "", "generated": "", "comment": "When" },
                        doc! { "name": "state", "formatted": "character varying(10)", "not_null": false, "default_expr": "'new'::character varying", "identity": "", "generated": "" },
                        doc! { "name": "total", "formatted": "numeric(12,2)", "not_null": false, "default_expr": "0", "identity": "", "generated": "" },
                        doc! { "name": "total_x2", "formatted": "numeric", "not_null": false, "default_expr": "(total * (2)::numeric)", "identity": "", "generated": "s" },
                        doc! { "name": "zone", "formatted": "geometry(Point,4326)", "not_null": false, "identity": "", "generated": "" },
                        doc! { "name": "customer_id", "formatted": "integer", "not_null": false, "identity": "", "generated": "" },
                        doc! { "name": "doc", "formatted": "jsonb", "not_null": false, "default_expr": "'{}'::jsonb", "identity": "", "generated": "" },
                    ],
                ),
                (
                    CONSTRAINTS,
                    vec![
                        doc! { "name": "ck_total", "type": "c", "definition": "CHECK ((total >= (0)::numeric))", "columns": "[\"total\"]", "validated": true },
                        doc! { "name": "fk_c", "type": "f", "definition": "", "columns": "[\"customer_id\"]", "ref_schema": "sales", "ref_table": "customers", "ref_columns": "[\"id\"]", "on_update": "a", "on_delete": "c" },
                        doc! { "name": "Orders_pkey", "type": "p", "definition": "PRIMARY KEY (id)", "columns": "[\"id\"]" },
                        doc! { "name": "uq_pair", "type": "u", "definition": "", "columns": "[\"state\", \"at\"]" },
                        doc! { "name": "uq_number", "type": "u", "definition": "", "columns": "[\"number\"]" },
                    ],
                ),
                (
                    INDEXES,
                    vec![
                        doc! { "name": "ix_doc", "is_unique": false, "method": "gin", "expressions": false, "includes": false, "columns": "[{\"name\": \"doc\", \"desc\": false}]" },
                        doc! { "name": "ix_at", "is_unique": false, "method": "btree", "predicate": "(total > (0)::numeric)", "expressions": false, "includes": false, "columns": "[{\"name\": \"at\", \"desc\": true}]" },
                        doc! { "name": "ix_lower", "is_unique": false, "method": "btree", "expressions": true, "includes": false, "columns": "[{\"name\": null, \"desc\": false}]" },
                    ],
                ),
            ]),
        );
        without_errors(Kind::PostgreSql, &read);
        assert_eq!(read.design.get_str("schema").ok(), Some("sales"));
        assert_eq!(read.design.get_str("primaryKeyName").ok(), Some("Orders_pkey"));
        let columns = columns_of(&read);
        assert_eq!(
            columns[0].get_document("identity").expect("identity"),
            &doc! { "always": true, "start": 10_i64, "increment": 2_i64 }
        );
        assert_eq!(columns[1].get_str("type").ok(), Some("serial"));
        assert_eq!(columns[1].get_str("uniqueKind").ok(), Some("constraint"));
        assert_eq!(columns[2].get_bool("array").ok(), Some(true));
        assert_eq!(columns[2].get_i64("length").ok(), Some(30));
        assert_eq!(columns[3].get_i64("precision").ok(), Some(3));
        assert_eq!(columns[4].get_document("default").expect("default"), &doc! { "kind": "value", "value": "new" });
        assert_eq!(
            columns[6].get_document("computed").expect("computed").get_str("expression").ok(),
            Some("total * (2)::numeric")
        );
        assert_eq!(columns[7].get_str("type").ok(), Some("geometry(Point,4326)"));
        assert_eq!(columns[9].get_document("default").expect("default"), &doc! { "kind": "value", "value": "{}" });
        let indexes = read.design.get_array("indexes").expect("indexes");
        let names: Vec<&str> = indexes.iter().filter_map(|index| index.as_document()?.get_str("name").ok()).collect();
        assert_eq!(names, ["ix_at", "ix_doc", "uq_pair"]);
        assert!(read.notes.iter().any(|note| note.contains("ix_lower")));
        let keys = read.design.get_array("foreignKeys").expect("keys");
        let key = keys[0].as_document().expect("a key");
        assert!(!key.contains_key("refSchema"), "{key}");
        assert_eq!(key.get_str("onDelete").ok(), Some("CASCADE"));
        let checks = read.design.get_array("checks").expect("checks");
        assert_eq!(
            checks[0].as_document().and_then(|check| check.get_str("expression").ok()),
            Some("total >= (0)::numeric")
        );
    }

    /// PostgreSQL 18 : a computed column which is not stored (`v`) is one, not a column with a default; a check and
    /// a foreign key which are not enforced stay out of the design, said in its notes.
    #[test]
    fn postgresql_18_says_what_it_computes_when_it_is_read_and_what_it_does_not_enforce() {
        let read = design_of(
            Kind::PostgreSql,
            "public",
            "things",
            &rows(vec![
                (TABLE, vec![doc! { "comment": Bson::Null, "persistence": "p" }]),
                (
                    COLUMNS,
                    vec![
                        doc! { "name": "id", "formatted": "integer", "not_null": true, "identity": "", "generated": "" },
                        doc! { "name": "qty", "formatted": "integer", "not_null": false, "identity": "", "generated": "" },
                        doc! { "name": "kept", "formatted": "integer", "not_null": false, "default_expr": "(qty * 2)", "identity": "", "generated": "s" },
                        doc! { "name": "twice", "formatted": "integer", "not_null": false, "default_expr": "(qty * 2)", "identity": "", "generated": "v" },
                    ],
                ),
                (
                    CONSTRAINTS,
                    vec![
                        doc! { "name": "things_pkey", "type": "p", "definition": "PRIMARY KEY (id)", "columns": "[\"id\"]" },
                        doc! { "name": "ck_soft", "type": "c", "definition": "CHECK ((qty > 0)) NOT ENFORCED", "columns": "[\"qty\"]", "validated": true },
                        doc! { "name": "ck_late", "type": "c", "definition": "CHECK ((qty < 9)) NOT VALID", "columns": "[\"qty\"]", "validated": false },
                        doc! { "name": "fk_soft", "type": "f", "definition": "FOREIGN KEY (qty) REFERENCES things(id) NOT ENFORCED", "columns": "[\"qty\"]", "ref_table": "things", "ref_columns": "[\"id\"]", "on_update": "a", "on_delete": "a", "validated": false },
                        doc! { "name": "things_qty_not_null", "type": "n", "definition": "NOT NULL qty", "columns": "[\"qty\"]", "validated": true },
                    ],
                ),
                (INDEXES, Vec::new()),
            ]),
        );
        without_errors(Kind::PostgreSql, &read);
        let columns = columns_of(&read);
        assert_eq!(columns[2].get_document("computed").ok(), Some(&doc! { "expression": "qty * 2", "stored": true }));
        assert_eq!(columns[3].get_document("computed").ok(), Some(&doc! { "expression": "qty * 2", "stored": false }));
        assert_eq!(columns[3].get_document("default").ok(), Some(&doc! { "kind": "none" }));
        assert!(read.design.get_array("checks").is_ok_and(Vec::is_empty), "{}", read.design);
        assert!(read.design.get_array("foreignKeys").is_ok_and(Vec::is_empty), "{}", read.design);
        for name in ["ck_soft", "ck_late", "fk_soft"] {
            assert!(read.notes.iter().any(|note| note.contains(name)), "{name} : {:?}", read.notes);
        }
        let same = crate::alter::table(Kind::PostgreSql, &read.design, &read.design, "db");
        assert!(same.generated.statements.is_empty(), "{:?}", same.generated.statements);
    }

    /// The foreign keys of other tables mark the columns they refer to (`referredBy`), and are said in one note.
    #[test]
    fn the_columns_other_tables_refer_to_say_which_keys_do() {
        let columns = |kind: Kind| -> Vec<Document> {
            match kind {
                Kind::MySql => vec![
                    doc! { "name": "id", "data_type": "int", "column_type": "int", "is_nullable": "NO", "extra": "" },
                    doc! { "name": "code", "data_type": "varchar", "column_type": "varchar(10)", "is_nullable": "YES", "extra": "" },
                ],
                _ => vec![
                    doc! { "name": "id", "formatted": "integer", "not_null": true, "identity": "", "generated": "" },
                    doc! { "name": "code", "formatted": "character varying(10)", "not_null": false, "identity": "", "generated": "" },
                ],
            }
        };
        for kind in [Kind::MySql, Kind::PostgreSql] {
            let name = |name: &str| name.to_owned();
            let owner = kind.default_schema().map_or_else(|| name("shop"), str::to_owned);
            let referred = if kind == Kind::PostgreSql {
                vec![
                    doc! { "schema": &owner, "table_name": "players", "name": "fk_players_team", "columns": "[\"id\"]" },
                    doc! { "schema": "other", "table_name": "games", "name": "fk_games_team", "columns": "[\"id\", \"code\"]" },
                ]
            } else {
                vec![
                    doc! { "schema": &owner, "table_name": name("players"), "name": name("fk_players_team"), "column_name": name("id") },
                    doc! { "schema": name("other"), "table_name": name("games"), "name": name("fk_games_team"), "column_name": name("id") },
                    doc! { "schema": name("other"), "table_name": name("games"), "name": name("fk_games_team"), "column_name": name("code") },
                ]
            };
            let read = design_of(
                kind,
                &owner,
                &name("teams"),
                &rows(vec![(TABLE, vec![doc! {}]), (COLUMNS, columns(kind)), (REFERRED, referred)]),
            );
            without_errors(kind, &read);
            let columns = columns_of(&read);
            let by = |at: usize| -> Vec<Document> {
                columns[at]
                    .get_array("referredBy")
                    .map(|keys| keys.iter().filter_map(|key| key.as_document().cloned()).collect())
                    .unwrap_or_default()
            };
            let other = format!("{}.{}", name("other"), name("games"));
            assert_eq!(
                by(0),
                [
                    doc! { "table": name("players"), "name": name("fk_players_team") },
                    doc! { "table": &other, "name": name("fk_games_team") }
                ],
                "{kind:?}"
            );
            assert_eq!(by(1), [doc! { "table": &other, "name": name("fk_games_team") }], "{kind:?}");
            let notes = read.notes.join("\n");
            assert!(notes.contains(&name("fk_players_team")) && notes.contains(&other), "{kind:?} : {notes}");
            assert!(queries(kind, &owner, &name("teams")).iter().any(|query| query.name == REFERRED), "{kind:?}");
        }
    }

    fn opens_as_it_is(kind: Kind, read: &Read) {
        without_errors(kind, read);
        let same = crate::alter::table(kind, &read.design, &read.design, "shop");
        assert!(!crate::has_errors(&same.generated.issues), "{kind:?} : {:?}", same.generated.issues);
        assert!(same.generated.statements.is_empty(), "{kind:?} : {:?}", same.generated.statements);
    }

    fn names_in(read: &Read, list: &str) -> Vec<String> {
        read.design
            .get_array(list)
            .expect("a list")
            .iter()
            .filter_map(|item| item.as_document()?.get_str("name").ok().map(str::to_owned))
            .collect()
    }

    /// The paths of the warnings of the design read back.
    fn warned(kind: Kind, read: &Read) -> Vec<String> {
        let (table, _) = design::read(kind, &read.design);
        design::check(kind, &table).into_iter().filter(|issue| !issue.is_error()).map(|issue| issue.path).collect()
    }

    /// MySQL and MariaDB make an index for a foreign key which no index begins with, and give it the name of the key;
    /// MariaDB names a check of a column, and an index without a name, after the column. The rows are the ones the
    /// catalog of MariaDB 12.1 gives for such a table made by the designer : it opens as it is.
    #[test]
    fn a_key_of_mysql_and_the_index_the_server_made_for_it_share_their_name() {
        for kind in [Kind::MySql, Kind::MariaDb] {
            let read = design_of(
                kind,
                "shop",
                "orders",
                &rows(vec![
                    (
                        TABLE,
                        vec![
                            doc! { "engine": "InnoDB", "collation": "utf8mb4_uca1400_ai_ci", "comment": "", "auto_increment": 1_i64 },
                        ],
                    ),
                    (
                        COLUMNS,
                        vec![
                            doc! { "name": "id", "data_type": "bigint", "column_type": "bigint(20) unsigned", "is_nullable": "NO", "column_default": Bson::Null, "extra": "auto_increment" },
                            doc! { "name": "customer_id", "data_type": "bigint", "column_type": "bigint(20) unsigned", "is_nullable": "NO", "column_default": Bson::Null, "extra": "" },
                            doc! { "name": "total", "data_type": "decimal", "column_type": "decimal(12,2)", "is_nullable": "NO", "column_default": "0.00", "extra": "" },
                            doc! { "name": "status", "data_type": "varchar", "column_type": "varchar(10)", "is_nullable": "NO", "column_default": Bson::Null, "extra": "" },
                        ],
                    ),
                    (
                        INDEXES,
                        vec![
                            doc! { "name": "fk_orders_customer_id", "non_unique": 1, "column_name": "customer_id", "sub_part": Bson::Null, "collation": "A", "index_type": "BTREE" },
                            doc! { "name": "ix_orders_total", "non_unique": 1, "column_name": "total", "sub_part": Bson::Null, "collation": "A", "index_type": "BTREE" },
                            doc! { "name": "PRIMARY", "non_unique": 0, "column_name": "id", "sub_part": Bson::Null, "collation": "A", "index_type": "BTREE" },
                            doc! { "name": "status", "non_unique": 1, "column_name": "status", "sub_part": Bson::Null, "collation": "A", "index_type": "BTREE" },
                        ],
                    ),
                    (
                        KEYS,
                        vec![
                            doc! { "name": "fk_orders_customer_id", "column_name": "customer_id", "ref_schema": "shop", "ref_table": "customers", "ref_column": "id", "on_update": "RESTRICT", "on_delete": "CASCADE" },
                        ],
                    ),
                    (
                        CHECKS,
                        vec![doc! { "name": "status", "expression": "`status` in ('new','paid')", "level": "Column" }],
                    ),
                ]),
            );
            opens_as_it_is(kind, &read);
            assert_eq!(names_in(&read, "indexes"), ["fk_orders_customer_id", "ix_orders_total", "status"], "{kind:?}");
            assert_eq!(names_in(&read, "foreignKeys"), ["fk_orders_customer_id"], "{kind:?}");
            assert_eq!(names_in(&read, "checks"), ["status"], "{kind:?}");
        }
    }

    /// PostgreSQL keeps the names of its indexes apart from the names of its constraints : an index named as a key,
    /// one named as a check and a unique index (no constraint) named as another key are taken, and so is SET NULL on
    /// a column which can not be NULL. The table opens as it is, SET NULL with a warning.
    #[test]
    fn a_table_of_postgresql_with_indexes_named_as_its_constraints_opens_as_it_is() {
        let read = design_of(
            Kind::PostgreSql,
            "public",
            "orders",
            &rows(vec![
                (TABLE, vec![doc! { "comment": Bson::Null, "persistence": "p", "tablespace": Bson::Null }]),
                (
                    COLUMNS,
                    vec![
                        doc! { "name": "id", "formatted": "bigint", "not_null": true, "identity": "", "generated": "" },
                        doc! { "name": "customer_id", "formatted": "bigint", "not_null": true, "identity": "", "generated": "" },
                        doc! { "name": "parent_id", "formatted": "bigint", "not_null": false, "identity": "", "generated": "" },
                        doc! { "name": "total", "formatted": "integer", "not_null": true, "identity": "", "generated": "" },
                    ],
                ),
                (
                    CONSTRAINTS,
                    vec![
                        doc! { "name": "ck_orders_total", "type": "c", "definition": "CHECK ((total >= 0))", "columns": "[\"total\"]", "validated": true },
                        doc! { "name": "fk_orders_customer_id", "type": "f", "definition": "", "columns": "[\"customer_id\"]", "ref_schema": "public", "ref_table": "customers", "ref_columns": "[\"id\"]", "on_update": "a", "on_delete": "n" },
                        doc! { "name": "fk_orders_parent_id", "type": "f", "definition": "", "columns": "[\"parent_id\"]", "ref_schema": "public", "ref_table": "orders", "ref_columns": "[\"id\"]", "on_update": "a", "on_delete": "a" },
                        doc! { "name": "orders_pkey", "type": "p", "definition": "PRIMARY KEY (id)", "columns": "[\"id\"]" },
                    ],
                ),
                (
                    INDEXES,
                    vec![
                        doc! { "name": "ck_orders_total", "is_unique": false, "method": "btree", "expressions": false, "includes": false, "columns": "[{\"name\": \"total\", \"desc\": false}]" },
                        doc! { "name": "fk_orders_customer_id", "is_unique": false, "method": "btree", "expressions": false, "includes": false, "columns": "[{\"name\": \"customer_id\", \"desc\": false}]" },
                        doc! { "name": "fk_orders_parent_id", "is_unique": true, "method": "btree", "expressions": false, "includes": false, "columns": "[{\"name\": \"parent_id\", \"desc\": false}, {\"name\": \"total\", \"desc\": false}]" },
                    ],
                ),
            ]),
        );
        opens_as_it_is(Kind::PostgreSql, &read);
        assert_eq!(names_in(&read, "indexes"), ["ck_orders_total", "fk_orders_customer_id", "fk_orders_parent_id"]);
        assert_eq!(names_in(&read, "foreignKeys"), ["fk_orders_customer_id", "fk_orders_parent_id"]);
        assert_eq!(warned(Kind::PostgreSql, &read), ["foreignKeys[0].onDelete"]);
    }

    #[test]
    fn a_field_of_several_types_is_one_of_the_designer_or_none() {
        let read = |kinds: Bson| type_of_kinds(&kinds);
        assert_eq!(read(Bson::from("int")).as_deref(), Some("int"));
        assert_eq!(read(bson::bson!(["null", "int"])).as_deref(), Some("int"));
        assert_eq!(read(bson::bson!(["array", "null", "object"])).as_deref(), Some("mixed"));
        for kinds in [bson::bson!(["object", "string"]), bson::bson!(["null"]), bson::bson!([]), bson::bson!(1)] {
            assert_eq!(read(kinds.clone()), None, "{kinds}");
        }
    }

    #[test]
    fn a_table_which_is_not_there_is_not_found() {
        let read = design_of(Kind::MySql, "shop", "nothing", &rows(vec![(TABLE, vec![]), (COLUMNS, vec![])]));
        assert!(!read.found);
    }

    #[test]
    fn a_collection_is_read_from_its_validator_and_its_indexes() {
        let made = crate::table(
            Kind::MongoDb,
            &doc! {
                "name": "users", "comment": "People",
                "columns": [
                    { "name": "email", "type": "string", "nullable": false, "unique": true, "pattern": "^.+@.+$", "length": 200 },
                    { "name": "age", "type": "int", "minimum": 0, "maximum": 150 },
                    { "name": "role", "type": "string", "nullable": false, "values": ["admin", "user"] },
                    { "name": "tags", "type": "array", "items": "string" },
                    { "name": "meta", "type": "mixed" },
                    { "name": "parts", "type": "array", "items": "mixed", "nullable": false },
                ],
                "indexes": [{ "name": "ix_age", "columns": [{ "name": "age", "order": "DESC" }] }],
                "options": { "strict": true, "validationLevel": "moderate" },
            },
        );
        assert!(made.issues.is_empty(), "{:?}", made.issues);
        let commands: Vec<Document> = crate::mongo::parse(&made.script)
            .expect("the script")
            .into_iter()
            .map(|statement| statement.command)
            .collect();
        let mut options = commands[0].clone();
        options.remove("create");
        let info = doc! { "name": "users", "type": "collection", "options": options };
        let indexes = vec![
            doc! { "v": 2, "key": { "_id": 1 }, "name": "_id_" },
            doc! { "v": 2, "key": { "age": -1 }, "name": "ix_age" },
            doc! { "v": 2, "key": { "email": 1 }, "name": "email_1", "unique": true },
            doc! { "v": 2, "key": { "at": 1 }, "name": "ttl", "expireAfterSeconds": 60 },
        ];
        let read = collection("users", &info, &indexes);
        assert!(!read.design.contains_key("validatorKept"), "{:?}", read.notes);
        without_errors(Kind::MongoDb, &read);
        let columns = columns_of(&read);
        assert_eq!(columns.len(), 6);
        assert_eq!(columns[0].get_str("uniqueName").ok(), Some("email_1"));
        assert_eq!(columns[0].get_i64("length").ok(), Some(200));
        assert_eq!(columns[0].get_bool("nullable").ok(), Some(false));
        assert_eq!(columns[1].get_f64("maximum").ok(), Some(150.0));
        assert_eq!(columns[2].get_array("values").expect("values").len(), 2);
        assert_eq!(columns[3].get_str("items").ok(), Some("string"));
        // Free data : an object or a list, as a field and as the items of a list.
        assert_eq!(
            (columns[4].get_str("type").ok(), columns[4].get_bool("nullable").ok()),
            (Some("mixed"), Some(true))
        );
        assert_eq!((columns[5].get_str("type").ok(), columns[5].get_str("items").ok()), (Some("array"), Some("mixed")));
        assert_eq!(read.design.get_str("comment").ok(), Some("People"));
        let options = read.design.get_document("options").expect("options");
        assert_eq!(options.get_bool("strict").ok(), Some(true));
        assert_eq!(options.get_str("validationLevel").ok(), Some("moderate"));
        assert_eq!(read.design.get_array("indexes").expect("indexes").len(), 1);
        assert!(read.notes.iter().any(|note| note.contains("ttl")));

        let kept = collection("logs", &doc! { "options": { "validator": { "level": { "$gte": 1 } } } }, &[]);
        assert_eq!(kept.design.get_bool("validatorKept").ok(), Some(true));
    }
}
