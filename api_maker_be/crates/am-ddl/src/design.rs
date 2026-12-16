//! A table as the panel describes it, read from its object and checked against what the database takes.
//!
//! The object is the one the designer of the panel keeps (`ITableDesign`) :
//!
//! ```json
//! { "name": "orders", "schema": "sales", "comment": "…", "ifNotExists": true,
//!   "columns": [{ "name": "id", "type": "bigint", "primaryKey": true, "autoIncrement": true, "nullable": false },
//!               { "name": "total", "type": "numeric", "precision": 12, "scale": 2, "default": { "kind": "value", "value": "0" } }],
//!   "indexes": [{ "name": "ix_orders_at", "columns": [{ "name": "at", "order": "DESC" }], "unique": false }],
//!   "foreignKeys": [{ "columns": ["customer_id"], "refTable": "customers", "refColumns": ["id"], "onDelete": "CASCADE" }],
//!   "checks": [{ "name": "ck_total", "expression": "total >= 0" }],
//!   "options": { "engine": "InnoDB" } }
//! ```
//!
//! [`read`] takes what it can of it and says what has the wrong form; [`check`] says what the database would refuse,
//! and what it would take in another way than the person may think. Each issue names the place of the object it is
//! about, so the panel shows it at its field.

use am_value::js::value::as_number;
use bson::{Bson, Document};

use crate::types::{self, DataType, Group, Keyed, Params};
use crate::{Issue, Kind, names};

/// A table to make.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Table {
    /// Its name.
    pub name: String,
    /// The schema it is made in, when not the default one.
    pub schema: Option<String>,
    /// What it is for.
    pub comment: Option<String>,
    /// Nothing is made, and nothing fails, when there is a table of its name already.
    pub if_not_exists: bool,
    /// Its columns, in order : the fields of a collection of MongoDB.
    pub columns: Vec<Column>,
    /// The name of its primary key, when not the one the database gives.
    pub primary_key_name: Option<String>,
    /// Its indexes.
    pub indexes: Vec<Index>,
    /// Its foreign keys.
    pub foreign_keys: Vec<ForeignKey>,
    /// Its check constraints.
    pub checks: Vec<Check>,
    /// What else the database is told about it.
    pub options: Options,
}

/// A column of a table, or a field of a collection.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    /// Its name.
    pub name: String,
    /// Its type, as the person named it.
    pub type_name: String,
    /// Its length.
    pub length: Option<i64>,
    /// Its precision.
    pub precision: Option<i64>,
    /// Its scale.
    pub scale: Option<i64>,
    /// The values of an `ENUM` or a `SET`; the only values a field of MongoDB takes.
    pub values: Vec<String>,
    /// It holds no negative numbers (MySQL).
    pub unsigned: bool,
    /// It holds a list of values of its type (PostgreSQL).
    pub array: bool,
    /// It can be `NULL`.
    pub nullable: bool,
    /// It is a part of the primary key.
    pub primary_key: bool,
    /// No two rows have the same value.
    pub unique: bool,
    /// The database gives its values : `AUTO_INCREMENT`, an identity.
    pub auto_increment: bool,
    /// An identity which takes no value of an insert (`GENERATED ALWAYS`).
    pub identity_always: bool,
    /// The first value of an identity.
    pub identity_start: Option<i64>,
    /// The step of an identity.
    pub identity_increment: Option<i64>,
    /// The value a row gets without one.
    pub default: DefaultValue,
    /// It is set to the time of every change of its row (`ON UPDATE CURRENT_TIMESTAMP` of MySQL).
    pub on_update_now: bool,
    /// The database computes its values.
    pub computed: Option<Computed>,
    /// What it is for.
    pub comment: Option<String>,
    /// The character set of its texts (MySQL).
    pub charset: Option<String>,
    /// The collation of its texts.
    pub collation: Option<String>,
    /// A condition its values meet.
    pub check: Option<String>,
    /// The smallest number a field of MongoDB takes.
    pub minimum: Option<f64>,
    /// The largest number a field of MongoDB takes.
    pub maximum: Option<f64>,
    /// The shortest text a field of MongoDB takes.
    pub min_length: Option<i64>,
    /// The regular expression the texts of a field of MongoDB match.
    pub pattern: Option<String>,
    /// The type of the items of a list of MongoDB.
    pub items: Option<String>,
}

impl Default for Column {
    fn default() -> Self {
        Self {
            name: String::new(),
            type_name: String::new(),
            length: None,
            precision: None,
            scale: None,
            values: Vec::new(),
            unsigned: false,
            array: false,
            nullable: true,
            primary_key: false,
            unique: false,
            auto_increment: false,
            identity_always: false,
            identity_start: None,
            identity_increment: None,
            default: DefaultValue::None,
            on_update_now: false,
            computed: None,
            comment: None,
            charset: None,
            collation: None,
            check: None,
            minimum: None,
            maximum: None,
            min_length: None,
            pattern: None,
            items: None,
        }
    }
}

impl Column {
    /// Whether the column can not be `NULL` : it said so, or it is a part of the primary key, or the database gives
    /// its values.
    #[must_use]
    pub fn not_null(&self) -> bool {
        !self.nullable || self.primary_key || self.auto_increment
    }
}

/// The value a row gets for a column without one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum DefaultValue {
    /// None : `NULL`, or an error for a column which can not be `NULL`.
    #[default]
    None,
    /// `NULL`, said.
    Null,
    /// A value, written as the type of the column writes one (`0`, `'new'`, `TRUE`).
    Value(String),
    /// An expression of the database, written as it is (`CURRENT_TIMESTAMP`, `gen_random_uuid()`).
    Expression(String),
}

/// A column the database computes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Computed {
    /// How : an expression of the database.
    pub expression: String,
    /// Its values are kept, not computed when they are read.
    pub stored: bool,
}

/// An index of a table.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Index {
    /// Its name, else one is made.
    pub name: Option<String>,
    /// The columns it holds, in order.
    pub columns: Vec<IndexColumn>,
    /// No two rows have the same values.
    pub unique: bool,
    /// How the database keeps it : `BTREE`, `gin`, `FULLTEXT` ...
    pub method: Option<String>,
    /// The condition of the rows it holds (PostgreSQL).
    pub filter: Option<String>,
    /// A unique key the server keeps as a constraint (PostgreSQL) : its name is the name of a constraint too.
    pub constraint: bool,
}

/// A column of an index.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IndexColumn {
    /// The name of the column.
    pub name: String,
    /// The index holds its values from the largest.
    pub descending: bool,
    /// The length of the start of its values the index holds (MySQL).
    pub length: Option<i64>,
}

/// A foreign key of a table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForeignKey {
    /// Its name, else one is made.
    pub name: Option<String>,
    /// The columns of the table.
    pub columns: Vec<String>,
    /// The schema of the table it refers to (a database of MySQL), when not the one of this table.
    pub ref_schema: Option<String>,
    /// The table it refers to.
    pub ref_table: String,
    /// The columns of that table, one for each column.
    pub ref_columns: Vec<String>,
    /// What a row of this table becomes when its row of the other table is removed.
    pub on_delete: Option<String>,
    /// What a row of this table becomes when the key of its row of the other table changes.
    pub on_update: Option<String>,
}

/// A check constraint of a table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Check {
    /// Its name, else one is made.
    pub name: Option<String>,
    /// The condition every row meets.
    pub expression: String,
}

/// What else the database is told about a table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    /// The storage engine (MySQL).
    pub engine: Option<String>,
    /// The character set of its texts (MySQL).
    pub charset: Option<String>,
    /// The collation of its texts (MySQL).
    pub collation: Option<String>,
    /// The tablespace it is kept in (PostgreSQL).
    pub tablespace: Option<String>,
    /// It is written to no log : quicker, and empty after a crash (PostgreSQL).
    pub unlogged: bool,
    /// A collection of a fixed size, which drops its oldest documents (MongoDB).
    pub capped: bool,
    /// The bytes of a capped collection.
    pub size: Option<i64>,
    /// The documents a capped collection keeps at most.
    pub max: Option<i64>,
    /// How strictly documents are checked : `off`, `strict`, `moderate`.
    pub validation_level: Option<String>,
    /// What a document which fails its check gets : `error`, `warn`, `errorAndLog`.
    pub validation_action: Option<String>,
    /// Only the fields of the design : no others (`additionalProperties: false`).
    pub strict: bool,
    /// The field of the time of a time series collection.
    pub time_field: Option<String>,
    /// The field of what a time series measures.
    pub meta_field: Option<String>,
    /// How far apart the measures of a time series are : `seconds`, `minutes`, `hours`.
    pub granularity: Option<String>,
    /// The seconds after which documents are removed.
    pub expire_after_seconds: Option<i64>,
    /// The documents are kept in the order of their `_id`.
    pub clustered: bool,
    /// The language texts are compared in.
    pub locale: Option<String>,
    /// How much of a letter counts when texts are compared (1 to 5).
    pub strength: Option<i64>,
}

/// Reads a design from its object : what has the wrong form is left out, with an error at its place.
#[must_use]
pub fn read(kind: Kind, design: &Document) -> (Table, Vec<Issue>) {
    let mut reader = Reader { issues: Vec::new() };
    let table = reader.table(kind, design);
    (table, reader.issues)
}

/// Reads the fields of an object, and notes what has the wrong form.
struct Reader {
    issues: Vec<Issue>,
}

/// `columns[2].length`
fn at(path: &str, key: &str) -> String {
    if path.is_empty() { key.to_owned() } else { format!("{path}.{key}") }
}

/// A trimmed text, `None` for nothing, `null` and an empty text.
fn trimmed(value: Option<&Bson>) -> Option<Option<String>> {
    match value {
        None | Some(Bson::Null | Bson::Undefined) => Some(None),
        Some(Bson::String(text)) => Some(Some(text.trim().to_owned()).filter(|text| !text.is_empty())),
        Some(_) => None,
    }
}

impl Reader {
    fn wrong(&mut self, path: String, message: &str) {
        self.issues.push(Issue::error(path, message));
    }

    fn text(&mut self, object: &Document, path: &str, key: &str) -> Option<String> {
        match trimmed(object.get(key)) {
            Some(text) => text,
            None => {
                self.wrong(at(path, key), "has to be a text.");
                None
            }
        }
    }

    /// A text as it was typed, spaces included : the value of a default.
    fn raw_text(&mut self, object: &Document, path: &str, key: &str) -> Option<String> {
        match object.get(key) {
            None | Some(Bson::Null | Bson::Undefined) => None,
            Some(Bson::String(text)) => Some(text.clone()),
            Some(Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_) | Bson::Boolean(_)) => {
                object.get(key).map(am_value::js::value::to_text)
            }
            Some(_) => {
                self.wrong(at(path, key), "has to be a text.");
                None
            }
        }
    }

    fn flag(&mut self, object: &Document, path: &str, key: &str, default: bool) -> bool {
        match object.get(key) {
            None | Some(Bson::Null | Bson::Undefined) => default,
            Some(Bson::Boolean(flag)) => *flag,
            Some(_) => {
                self.wrong(at(path, key), "has to be true or false.");
                default
            }
        }
    }

    fn whole(&mut self, object: &Document, path: &str, key: &str) -> Option<i64> {
        let value = object.get(key)?;
        if matches!(value, Bson::Null | Bson::Undefined) || value.as_str().is_some_and(|text| text.trim().is_empty()) {
            return None;
        }
        let number = match value {
            Bson::String(text) => text.trim().parse::<f64>().ok(),
            other => as_number(other),
        };
        match number {
            #[expect(clippy::cast_possible_truncation, reason = "a whole number within the range of the type")]
            Some(number) if number.fract() == 0.0 && number.abs() < 9_007_199_254_740_992.0 => Some(number as i64),
            _ => {
                self.wrong(at(path, key), "has to be a whole number.");
                None
            }
        }
    }

    fn number(&mut self, object: &Document, path: &str, key: &str) -> Option<f64> {
        let value = object.get(key)?;
        if matches!(value, Bson::Null | Bson::Undefined) || value.as_str().is_some_and(|text| text.trim().is_empty()) {
            return None;
        }
        let number = match value {
            Bson::String(text) => text.trim().parse::<f64>().ok(),
            other => as_number(other),
        };
        if let Some(number) = number.filter(|number| number.is_finite()) {
            return Some(number);
        }
        self.wrong(at(path, key), "has to be a number.");
        None
    }

    fn objects<'a>(&mut self, object: &'a Document, path: &str, key: &str) -> Vec<(String, &'a Document)> {
        match object.get(key) {
            None | Some(Bson::Null | Bson::Undefined) => Vec::new(),
            Some(Bson::Array(items)) => {
                let mut found = Vec::with_capacity(items.len());
                for (index, item) in items.iter().enumerate() {
                    let place = format!("{}[{index}]", at(path, key));
                    match item {
                        Bson::Document(item) => found.push((place, item)),
                        _ => self.wrong(place, "has to be an object."),
                    }
                }
                found
            }
            Some(_) => {
                self.wrong(at(path, key), "has to be a list.");
                Vec::new()
            }
        }
    }

    fn texts(&mut self, object: &Document, path: &str, key: &str, trim: bool) -> Vec<String> {
        match object.get(key) {
            None | Some(Bson::Null | Bson::Undefined) => Vec::new(),
            Some(Bson::Array(items)) => {
                let mut found = Vec::with_capacity(items.len());
                for (index, item) in items.iter().enumerate() {
                    match item {
                        Bson::String(text) => found.push(if trim { text.trim().to_owned() } else { text.clone() }),
                        Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_) => {
                            found.push(am_value::js::value::to_text(item));
                        }
                        _ => self.wrong(format!("{}[{index}]", at(path, key)), "has to be a text."),
                    }
                }
                found
            }
            Some(_) => {
                self.wrong(at(path, key), "has to be a list.");
                Vec::new()
            }
        }
    }

    fn table(&mut self, kind: Kind, design: &Document) -> Table {
        let mut table = Table {
            name: self.text(design, "", "name").unwrap_or_default(),
            schema: self.text(design, "", "schema"),
            comment: self.text(design, "", "comment"),
            if_not_exists: self.flag(design, "", "ifNotExists", false),
            primary_key_name: self.text(design, "", "primaryKeyName"),
            ..Table::default()
        };
        for (path, column) in self.objects(design, "", "columns") {
            let column = self.column(kind, &path, column);
            table.columns.push(column);
        }
        for (path, index) in self.objects(design, "", "indexes") {
            let index = self.index(&path, index);
            table.indexes.push(index);
        }
        for (path, key) in self.objects(design, "", "foreignKeys") {
            let key = ForeignKey {
                name: self.text(key, &path, "name"),
                columns: self.texts(key, &path, "columns", true),
                ref_schema: self.text(key, &path, "refSchema"),
                ref_table: self.text(key, &path, "refTable").unwrap_or_default(),
                ref_columns: self.texts(key, &path, "refColumns", true),
                on_delete: self.text(key, &path, "onDelete").map(|action| action.to_uppercase()),
                on_update: self.text(key, &path, "onUpdate").map(|action| action.to_uppercase()),
            };
            table.foreign_keys.push(key);
        }
        for (path, check) in self.objects(design, "", "checks") {
            let check = Check {
                name: self.text(check, &path, "name"),
                expression: self.text(check, &path, "expression").unwrap_or_default(),
            };
            table.checks.push(check);
        }
        match design.get("options") {
            None | Some(Bson::Null | Bson::Undefined) => {}
            Some(Bson::Document(options)) => table.options = self.options(options),
            Some(_) => self.wrong("options".to_owned(), "has to be an object."),
        }
        table
    }

    fn column(&mut self, kind: Kind, path: &str, column: &Document) -> Column {
        let default = match column.get("default") {
            None | Some(Bson::Null | Bson::Undefined) => DefaultValue::None,
            Some(Bson::Document(default)) => {
                let place = at(path, "default");
                let value = self.raw_text(default, &place, "value");
                match self.text(default, &place, "kind").as_deref() {
                    None | Some("none") => DefaultValue::None,
                    Some("null") => DefaultValue::Null,
                    Some("value") => DefaultValue::Value(value.unwrap_or_default()),
                    Some("expression") => {
                        DefaultValue::Expression(value.map(|value| value.trim().to_owned()).unwrap_or_default())
                    }
                    Some(_) => {
                        self.wrong(at(&place, "kind"), "has to be none, null, value or expression.");
                        DefaultValue::None
                    }
                }
            }
            Some(_) => {
                self.wrong(at(path, "default"), "has to be an object : { kind, value }.");
                DefaultValue::None
            }
        };
        let computed = match column.get("computed") {
            None | Some(Bson::Null | Bson::Undefined) => None,
            Some(Bson::Document(computed)) => {
                let place = at(path, "computed");
                let expression = self.text(computed, &place, "expression");
                let stored = self.flag(computed, &place, "stored", false);
                expression.map(|expression| Computed { expression, stored })
            }
            Some(_) => {
                self.wrong(at(path, "computed"), "has to be an object : { expression, stored }.");
                None
            }
        };
        let identity = match column.get("identity") {
            Some(Bson::Document(identity)) => Some(identity),
            None | Some(Bson::Null | Bson::Undefined) => None,
            Some(_) => {
                self.wrong(at(path, "identity"), "has to be an object : { always, start, increment }.");
                None
            }
        };
        let place = at(path, "identity");
        let (identity_always, identity_start, identity_increment) = match identity {
            Some(identity) => (
                self.flag(identity, &place, "always", false),
                self.whole(identity, &place, "start"),
                self.whole(identity, &place, "increment"),
            ),
            None => (false, None, None),
        };
        // A value of a field of MongoDB is one of its type : numbers stay numbers.
        let values = self.texts(column, path, "values", kind != Kind::MongoDb);
        Column {
            name: self.text(column, path, "name").unwrap_or_default(),
            type_name: self.text(column, path, "type").unwrap_or_default(),
            length: self.whole(column, path, "length"),
            precision: self.whole(column, path, "precision"),
            scale: self.whole(column, path, "scale"),
            values,
            unsigned: self.flag(column, path, "unsigned", false),
            array: self.flag(column, path, "array", false),
            nullable: self.flag(column, path, "nullable", true),
            primary_key: self.flag(column, path, "primaryKey", false),
            unique: self.flag(column, path, "unique", false),
            auto_increment: self.flag(column, path, "autoIncrement", false),
            identity_always,
            identity_start,
            identity_increment,
            default,
            on_update_now: self.flag(column, path, "onUpdateCurrentTimestamp", false),
            computed,
            comment: self.text(column, path, "comment"),
            charset: self.text(column, path, "charset"),
            collation: self.text(column, path, "collation"),
            check: self.text(column, path, "check"),
            minimum: self.number(column, path, "minimum"),
            maximum: self.number(column, path, "maximum"),
            min_length: self.whole(column, path, "minLength"),
            pattern: self.raw_text(column, path, "pattern").filter(|pattern| !pattern.is_empty()),
            items: self.text(column, path, "items"),
        }
    }

    fn index(&mut self, path: &str, index: &Document) -> Index {
        let mut columns = Vec::new();
        for (place, column) in self.objects(index, path, "columns") {
            let order = self.text(column, &place, "order").map(|order| order.to_uppercase());
            if order.as_deref().is_some_and(|order| order != "ASC" && order != "DESC") {
                self.wrong(at(&place, "order"), "has to be ASC or DESC.");
            }
            columns.push(IndexColumn {
                name: self.text(column, &place, "name").unwrap_or_default(),
                descending: order.as_deref() == Some("DESC"),
                length: self.whole(column, &place, "length"),
            });
        }
        Index {
            name: self.text(index, path, "name"),
            columns,
            unique: self.flag(index, path, "unique", false),
            method: self.text(index, path, "method"),
            filter: self.text(index, path, "where"),
            constraint: self.flag(index, path, "constraint", false),
        }
    }

    fn options(&mut self, options: &Document) -> Options {
        let path = "options";
        Options {
            engine: self.text(options, path, "engine"),
            charset: self.text(options, path, "charset"),
            collation: self.text(options, path, "collation"),
            tablespace: self.text(options, path, "tablespace"),
            unlogged: self.flag(options, path, "unlogged", false),
            capped: self.flag(options, path, "capped", false),
            size: self.whole(options, path, "size"),
            max: self.whole(options, path, "max"),
            validation_level: self.text(options, path, "validationLevel"),
            validation_action: self.text(options, path, "validationAction"),
            strict: self.flag(options, path, "strict", false),
            time_field: self.text(options, path, "timeField"),
            meta_field: self.text(options, path, "metaField"),
            granularity: self.text(options, path, "granularity"),
            expire_after_seconds: self.whole(options, path, "expireAfterSeconds"),
            clustered: self.flag(options, path, "clustered", false),
            locale: self.text(options, path, "locale"),
            strength: self.whole(options, path, "strength"),
        }
    }
}

/// The ways an index can be kept, by kind of database. The first is the one without a word.
#[must_use]
pub fn index_methods(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::MySql | Kind::MariaDb => &["BTREE", "HASH", "FULLTEXT", "SPATIAL"],
        Kind::PostgreSql => &["btree", "hash", "gist", "spgist", "gin", "brin"],
        Kind::MongoDb => &["1", "text", "hashed", "2dsphere", "2d"],
    }
}

/// What a row of a foreign key can become when its row of the other table changes, by kind of database.
#[must_use]
pub fn key_actions(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::MySql | Kind::MariaDb => &["NO ACTION", "RESTRICT", "CASCADE", "SET NULL"],
        Kind::PostgreSql => &["NO ACTION", "RESTRICT", "CASCADE", "SET NULL", "SET DEFAULT"],
        Kind::MongoDb => &[],
    }
}

/// Whether a name of an engine, a character set, a collation or a tablespace is one word : letters, digits and `_`.
fn is_word(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|character| character.is_ascii_alphanumeric() || character == '_')
}

/// An expression which would end the statement it is written into, or leave a comment open.
fn ends_the_statement(expression: &str) -> bool {
    expression.contains(';') || expression.contains("--") || expression.contains("/*") || expression.contains("*/")
}

/// Whether two names are the same name for the database : MySQL and MariaDB compare them without the case of their
/// letters.
fn same_name(kind: Kind, left: &str, right: &str) -> bool {
    match kind {
        Kind::MySql | Kind::MariaDb => left.eq_ignore_ascii_case(right),
        _ => left == right,
    }
}

/// What is wrong with a value of a default for a column of this type : `None` when the column takes it.
fn default_problem(data_type: &DataType, value: &str) -> Option<String> {
    let trimmed = value.trim();
    match data_type.group {
        Group::Integer if data_type.name.eq_ignore_ascii_case("BIT") => trimmed
            .parse::<u64>()
            .is_err()
            .then(|| format!("'{value}' is not a number of bits : write it as a whole number (5 for b'101').")),
        Group::Integer => trimmed.parse::<i128>().is_err().then(|| format!("'{value}' is not a whole number.")),
        Group::Decimal | Group::Float => {
            let number = trimmed.parse::<f64>();
            (number.is_err() || trimmed.contains(['i', 'I', 'n', 'N'])).then(|| format!("'{value}' is not a number."))
        }
        Group::Boolean => {
            let known = ["true", "false", "1", "0"];
            (!known.iter().any(|known| known.eq_ignore_ascii_case(trimmed)))
                .then(|| format!("'{value}' is no value of true or false : write true, false, 1 or 0."))
        }
        _ => None,
    }
}

/// What the database would refuse in a design, and what it would take in another way than the person may think.
#[must_use]
pub fn check(kind: Kind, table: &Table) -> Vec<Issue> {
    let mut issues = Vec::new();
    let what = if kind == Kind::MongoDb { "The collection" } else { "The table" };
    if let Some(problem) = names::problem(kind, what, &table.name) {
        issues.push(Issue::error("name", problem));
    }
    if let Some(schema) = &table.schema {
        if kind.default_schema().is_none() {
            issues.push(Issue::error(
                "schema",
                format!("{} keeps no tables in schemas : leave the schema out.", kind.label()),
            ));
        } else if let Some(problem) = names::problem(kind, "The schema", schema) {
            issues.push(Issue::error("schema", problem));
        }
    }
    if kind.is_sql() && table.columns.is_empty() {
        issues.push(Issue::error("columns", "A table needs at least one column."));
    }
    if kind == Kind::MongoDb && table.if_not_exists {
        issues.push(Issue::warning(
            "ifNotExists",
            "MongoDB says when the collection is there already : it is not made twice.",
        ));
    }
    columns(kind, table, &mut issues);
    keys(kind, table, &mut issues);
    indexes(kind, table, &mut issues);
    foreign_keys(kind, table, &mut issues);
    checks(kind, table, &mut issues);
    options(kind, table, &mut issues);
    names_of_constraints(kind, table, &mut issues);
    issues
}

fn columns(kind: Kind, table: &Table, issues: &mut Vec<Issue>) {
    let what = if kind == Kind::MongoDb { "A field" } else { "A column" };
    let mut identities = 0;
    for (index, column) in table.columns.iter().enumerate() {
        let path = format!("columns[{index}]");
        let place = |key: &str| at(&path, key);
        let problem =
            if kind == Kind::MongoDb { field_problem(&column.name) } else { names::problem(kind, what, &column.name) };
        if let Some(problem) = problem {
            issues.push(Issue::error(place("name"), problem));
        } else if table.columns[..index].iter().any(|before| same_name(kind, &before.name, &column.name)) {
            issues.push(Issue::error(place("name"), format!("There is a column named '{}' already.", column.name)));
        }
        if column.auto_increment {
            identities += 1;
        }
        if column.type_name.is_empty() {
            issues.push(Issue::error(place("type"), format!("The column '{}' needs a type.", column.name)));
            continue;
        }
        let Some(data_type) = types::find(kind, &column.type_name) else {
            if kind == Kind::MongoDb {
                issues.push(Issue::error(place("type"), format!("'{}' is no type of MongoDB.", column.type_name)));
            } else if !types::is_writable(&column.type_name) {
                issues
                    .push(Issue::error(place("type"), format!("'{}' can not be written as a type.", column.type_name)));
            } else {
                issues.push(Issue::warning(
                    place("type"),
                    format!(
                        "'{}' is no type of the list of {} : it is written as it is.",
                        column.type_name,
                        kind.label()
                    ),
                ));
            }
            computed(kind, column, &path, issues);
            continue;
        };
        params(kind, column, data_type, &path, issues);
        flags(kind, column, data_type, &path, issues);
        default(kind, column, data_type, &path, issues);
        computed(kind, column, &path, issues);
        if kind == Kind::MongoDb {
            mongo_field(column, data_type, &path, issues);
        }
        if let Some(check) = &column.check {
            if kind == Kind::MongoDb {
                issues.push(Issue::error(place("check"), "A field of MongoDB is checked by its type and its limits."));
            } else if ends_the_statement(check) {
                issues.push(Issue::error(place("check"), "A check can not hold `;` or a comment."));
            }
        }
    }
    let most_identities = match kind {
        Kind::MySql | Kind::MariaDb => Some("MySQL and MariaDB number one column of a table at most (AUTO_INCREMENT)."),
        _ => None,
    };
    if identities > 1
        && let Some(message) = most_identities
    {
        let index = table.columns.iter().rposition(|column| column.auto_increment).unwrap_or_default();
        issues.push(Issue::error(format!("columns[{index}].autoIncrement"), message));
    }
}

/// What is wrong with the name of a field of MongoDB : a field can not be named by nothing, hold NUL, or start with
/// `$` (an operator of a query).
fn field_problem(name: &str) -> Option<String> {
    if name.trim().is_empty() {
        Some("A field needs a name.".to_owned())
    } else if name.contains('\0') {
        Some("A field can not have the character NUL in its name.".to_owned())
    } else if name.starts_with('$') {
        Some("A field can not have a name which starts with `$`.".to_owned())
    } else {
        None
    }
}

fn params(kind: Kind, column: &Column, data_type: &DataType, path: &str, issues: &mut Vec<Issue>) {
    let place = |key: &str| at(path, key);
    let name = data_type.name;
    match data_type.params {
        Params::Length { bounds, required } => {
            if let Some(length) = column.length {
                if !bounds.holds(length) {
                    issues.push(Issue::error(
                        place("length"),
                        format!("{name} takes a length from {} to {}.", bounds.min, bounds.max),
                    ));
                }
            } else if required {
                issues.push(Issue::error(place("length"), format!("{name} needs a length.")));
            }
        }
        Params::Precision { bounds, required } => match column.precision {
            Some(precision) if !bounds.holds(precision) => issues.push(Issue::error(
                place("precision"),
                format!("{name} takes a number from {} to {}.", bounds.min, bounds.max),
            )),
            None if required => issues.push(Issue::error(place("precision"), format!("{name} needs its number."))),
            _ => {}
        },
        Params::Decimal { precision, scale } => {
            if let Some(given) = column.precision
                && !precision.holds(given)
            {
                issues.push(Issue::error(
                    place("precision"),
                    format!("{name} takes a precision from {} to {}.", precision.min, precision.max),
                ));
            }
            if let Some(given) = column.scale {
                if !scale.holds(given) {
                    issues.push(Issue::error(
                        place("scale"),
                        format!("{name} takes a scale from {} to {}.", scale.min, scale.max),
                    ));
                } else if column.precision.is_none() && data_type.template.is_none() {
                    issues.push(Issue::error(place("scale"), "A scale needs a precision."));
                } else if column.precision.is_some_and(|precision| given > precision) {
                    issues.push(Issue::error(place("scale"), "The scale can not be larger than the precision."));
                }
            }
        }
        Params::Values { most } => {
            if column.values.is_empty() {
                issues.push(Issue::error(place("values"), format!("{name} needs its values.")));
            } else if column.values.len() > most {
                issues.push(Issue::error(place("values"), format!("{name} takes {most} values at most.")));
            }
            for (index, value) in column.values.iter().enumerate() {
                if column.values[..index].iter().any(|before| before.eq_ignore_ascii_case(value)) {
                    issues
                        .push(Issue::error(format!("{path}.values[{index}]"), format!("'{value}' is a value twice.")));
                }
            }
        }
        Params::None => {}
    }
    if kind != Kind::MongoDb && !matches!(data_type.params, Params::Values { .. }) && !column.values.is_empty() {
        issues.push(Issue::error(place("values"), format!("{name} takes no list of values.")));
    }
}

fn flags(kind: Kind, column: &Column, data_type: &DataType, path: &str, issues: &mut Vec<Issue>) {
    let place = |key: &str| at(path, key);
    let name = data_type.name;
    if column.unsigned && !data_type.unsigned {
        issues.push(Issue::error(place("unsigned"), format!("{name} can not be UNSIGNED.")));
    }
    if column.array {
        if kind != Kind::PostgreSql {
            issues.push(Issue::error(place("array"), format!("{} has no columns of lists : use JSON.", kind.label())));
        } else if data_type.serial {
            issues.push(Issue::error(place("array"), format!("{name} can not be a list.")));
        }
    }
    if column.charset.is_some() {
        if !kind.is_mysql() {
            issues.push(Issue::error(place("charset"), "Only MySQL and MariaDB give a column its character set."));
        } else if !data_type.collatable {
            issues.push(Issue::error(place("charset"), format!("{name} holds no text : it has no character set.")));
        } else if !column.charset.as_deref().is_some_and(is_word) {
            issues.push(Issue::error(place("charset"), "A character set is named by one word."));
        }
    }
    if let Some(collation) = &column.collation {
        if kind == Kind::MongoDb {
            issues.push(Issue::error(place("collation"), "MongoDB collates a whole collection : see its options."));
        } else if !data_type.collatable {
            issues.push(Issue::error(place("collation"), format!("{name} holds no text : it has no collation.")));
        } else if !is_word(collation) && !(kind == Kind::PostgreSql && types::is_writable(collation)) {
            issues.push(Issue::error(place("collation"), "A collation is named by one word."));
        }
    }
    if column.on_update_now {
        let dated = ["TIMESTAMP", "DATETIME"].iter().any(|dated| dated.eq_ignore_ascii_case(name));
        if !kind.is_mysql() {
            issues.push(Issue::error(
                place("onUpdateCurrentTimestamp"),
                "Only MySQL and MariaDB set a column on every change.",
            ));
        } else if !dated {
            issues.push(Issue::error(
                place("onUpdateCurrentTimestamp"),
                "Only a TIMESTAMP or a DATETIME is set on every change.",
            ));
        }
    }
    if column.auto_increment {
        if kind == Kind::MongoDb {
            issues.push(Issue::error(place("autoIncrement"), "MongoDB numbers no fields : _id is an ObjectId."));
        } else if data_type.serial {
            issues.push(Issue::warning(place("autoIncrement"), format!("{name} numbers its rows by itself.")));
        } else if !data_type.auto_increment {
            issues.push(Issue::error(
                place("autoIncrement"),
                format!("{} can not number a column of {name}.", kind.label()),
            ));
        } else if matches!(data_type.params, Params::Decimal { .. }) && column.scale.is_some_and(|scale| scale != 0) {
            issues.push(Issue::error(
                place("autoIncrement"),
                "A column which is numbered has no decimals : its scale is 0.",
            ));
        }
        if column.computed.is_some() {
            issues.push(Issue::error(place("autoIncrement"), "A computed column is not numbered as well."));
        }
        if column.identity_increment == Some(0) {
            issues.push(Issue::error(place("identity.increment"), "The step of the numbers can not be 0."));
        }
        if kind.is_mysql() && column.identity_increment.is_some_and(|step| step != 1) {
            issues.push(Issue::warning(
                place("identity.increment"),
                "MySQL and MariaDB number every table by the same step (auto_increment_increment) : the step is left out.",
            ));
        }
        if kind.is_mysql() && column.identity_start.is_some_and(|start| start < 1) {
            issues.push(Issue::error(place("identity.start"), "AUTO_INCREMENT starts at 1 or more."));
        }
    }
    if column.primary_key {
        if kind == Kind::MongoDb {
            issues.push(Issue::error(place("primaryKey"), "The key of a document of MongoDB is its field _id."));
        } else {
            keyable(kind, data_type, &place("primaryKey"), "the primary key", issues);
        }
    }
    if column.unique && !column.primary_key {
        keyable(kind, data_type, &place("unique"), "a unique key", issues);
    }
}

/// Whether a column of this type can be a part of a key.
fn keyable(kind: Kind, data_type: &DataType, path: &str, what: &str, issues: &mut Vec<Issue>) {
    let name = data_type.name;
    match data_type.keyed {
        Keyed::No => issues.push(Issue::error(path, format!("A column of {name} can not be a part of {what}."))),
        Keyed::Prefix if kind.is_mysql() => issues.push(Issue::error(
            path,
            format!("A column of {name} is a part of {what} only by the start of its values : use VARCHAR, or an index with a length."),
        )),
        _ => {}
    }
}

fn default(kind: Kind, column: &Column, data_type: &DataType, path: &str, issues: &mut Vec<Issue>) {
    let place = at(path, "default");
    if matches!(column.default, DefaultValue::None) {
        return;
    }
    if kind == Kind::MongoDb {
        issues
            .push(Issue::error(place, "MongoDB gives a field no default : the code which writes the documents does."));
        return;
    }
    if column.computed.is_some() {
        issues.push(Issue::error(place, "A computed column has no default."));
        return;
    }
    if column.auto_increment || data_type.serial {
        issues.push(Issue::error(place, "A column the database numbers has no default."));
        return;
    }
    match &column.default {
        DefaultValue::Null if column.not_null() => {
            issues.push(Issue::error(place, "A column which can not be NULL has no default of NULL."));
        }
        DefaultValue::Value(value) => {
            if let Some(problem) = default_problem(data_type, value) {
                issues.push(Issue::error(at(&place, "value"), problem));
            } else if let Params::Values { .. } = data_type.params
                && !column.values.iter().any(|known| known == value)
                && !(data_type.name.eq_ignore_ascii_case("SET") && value.is_empty())
            {
                issues
                    .push(Issue::error(at(&place, "value"), format!("'{value}' is none of the values of the column.")));
            }
        }
        DefaultValue::Expression(expression) => {
            if expression.is_empty() {
                issues.push(Issue::error(at(&place, "value"), "The expression of the default is empty."));
            } else if ends_the_statement(expression) {
                issues.push(Issue::error(at(&place, "value"), "An expression can not hold `;` or a comment."));
            }
        }
        DefaultValue::Null | DefaultValue::None => {}
    }
}

fn computed(kind: Kind, column: &Column, path: &str, issues: &mut Vec<Issue>) {
    let Some(computed) = &column.computed else { return };
    let place = at(path, "computed");
    if kind == Kind::MongoDb {
        issues.push(Issue::error(place, "MongoDB computes no fields : a view or the code which writes does."));
        return;
    }
    if computed.expression.is_empty() || ends_the_statement(&computed.expression) {
        issues.push(Issue::error(at(&place, "expression"), "The expression is empty, or holds `;` or a comment."));
    }
    match kind {
        Kind::PostgreSql if !computed.stored => issues.push(Issue::warning(
            at(&place, "stored"),
            "A computed column which is not stored (VIRTUAL) needs PostgreSQL 18 or later : the versions before keep the values of every computed column (STORED).",
        )),
        Kind::MariaDb if column.not_null() => issues.push(Issue::error(
            at(path, "nullable"),
            "MariaDB takes no NOT NULL for a computed column : its values are what its expression gives.",
        )),
        _ => {}
    }
}

fn mongo_field(column: &Column, data_type: &DataType, path: &str, issues: &mut Vec<Issue>) {
    let place = |key: &str| at(path, key);
    let is_text = data_type.group == Group::Text;
    let is_number = data_type.group.is_number();
    if (column.minimum.is_some() || column.maximum.is_some()) && !is_number {
        issues.push(Issue::error(place("minimum"), "Only a number has a smallest and a largest value."));
    }
    if let (Some(minimum), Some(maximum)) = (column.minimum, column.maximum)
        && minimum > maximum
    {
        issues.push(Issue::error(place("maximum"), "The largest value is smaller than the smallest."));
    }
    if (column.length.is_some() || column.min_length.is_some() || column.pattern.is_some()) && !is_text {
        issues.push(Issue::error(place("length"), "Only a text has a length and a pattern."));
    }
    if column.length.is_some_and(|length| length < 0) || column.min_length.is_some_and(|length| length < 0) {
        issues.push(Issue::error(place("length"), "A length is 0 or more."));
    }
    if let (Some(shortest), Some(longest)) = (column.min_length, column.length)
        && shortest > longest
    {
        issues.push(Issue::error(place("minLength"), "The shortest length is longer than the longest."));
    }
    if let Some(pattern) = &column.pattern
        && let Err(error) = regress::Regex::new(pattern)
    {
        issues.push(Issue::error(place("pattern"), format!("The pattern is no regular expression : {error}.")));
    }
    if let Some(items) = &column.items {
        if data_type.name != "array" {
            issues.push(Issue::error(place("items"), "Only a list has a type of its items."));
        } else if types::find(Kind::MongoDb, items).is_none() {
            issues.push(Issue::error(place("items"), format!("'{items}' is no type of MongoDB.")));
        }
    }
    if is_number {
        for (index, value) in column.values.iter().enumerate() {
            if value.trim().parse::<f64>().is_err() {
                issues.push(Issue::error(format!("{path}.values[{index}]"), format!("'{value}' is not a number.")));
            }
        }
    } else if !column.values.is_empty() && !matches!(data_type.group, Group::Text | Group::Other) {
        issues.push(Issue::error(place("values"), "Only texts and numbers are listed as the values a field takes."));
    }
}

/// The primary key : its name, and that its columns can be one.
fn keys(kind: Kind, table: &Table, issues: &mut Vec<Issue>) {
    if let Some(name) = &table.primary_key_name {
        if !table.columns.iter().any(|column| column.primary_key) {
            issues.push(Issue::warning(
                "primaryKeyName",
                "No column is a part of the primary key : its name is left out.",
            ));
        } else if kind.is_mysql() {
            issues.push(Issue::warning(
                "primaryKeyName",
                "MySQL and MariaDB call every primary key PRIMARY : the name is left out.",
            ));
        } else if let Some(problem) = names::problem(kind, "The primary key", name) {
            issues.push(Issue::error("primaryKeyName", problem));
        }
    }
    if kind.is_mysql()
        && let Some(index) = table.columns.iter().position(|column| column.auto_increment)
    {
        let column = &table.columns[index];
        let first_of_an_index = table
            .indexes
            .iter()
            .any(|index| index.columns.first().is_some_and(|first| same_name(kind, &first.name, &column.name)));
        if !column.primary_key && !column.unique && !first_of_an_index {
            issues.push(Issue::error(
                format!("columns[{index}].autoIncrement"),
                "MySQL and MariaDB number a column only when it is a key : make it the primary key, or unique.",
            ));
        }
    }
}

fn indexes(kind: Kind, table: &Table, issues: &mut Vec<Issue>) {
    let methods = index_methods(kind);
    for (number, index) in table.indexes.iter().enumerate() {
        let path = format!("indexes[{number}]");
        let place = |key: &str| at(&path, key);
        if let Some(name) = &index.name
            && let Some(problem) = names::problem(kind, "An index", name)
        {
            issues.push(Issue::error(place("name"), problem));
        }
        if index.columns.is_empty() {
            issues.push(Issue::error(place("columns"), "An index needs at least one column."));
        }
        let method = index
            .method
            .as_deref()
            .map(|method| methods.iter().find(|known| known.eq_ignore_ascii_case(method)).copied().ok_or(method));
        let method = match method {
            Some(Ok(method)) => Some(method),
            Some(Err(unknown)) => {
                issues.push(Issue::error(
                    place("method"),
                    format!("'{unknown}' is no kind of index of {} : {}.", kind.label(), methods.join(", ")),
                ));
                None
            }
            None => None,
        };
        let plain = method.is_none_or(|method| method == methods[0]);
        match method {
            Some("FULLTEXT" | "SPATIAL" | "hashed" | "text" | "2dsphere" | "2d") if index.unique => {
                issues.push(Issue::error(
                    place("unique"),
                    format!("A {} index can not be unique.", method.unwrap_or_default()),
                ));
            }
            Some("gin" | "gist" | "spgist" | "brin" | "hash") if index.unique => {
                issues.push(Issue::error(place("unique"), "PostgreSQL makes unique indexes with btree only."));
            }
            _ => {}
        }
        if let Some(filter) = &index.filter {
            if !matches!(kind, Kind::PostgreSql) {
                issues.push(Issue::error(
                    place("where"),
                    format!("{} has no indexes of a part of the rows.", kind.label()),
                ));
            } else if ends_the_statement(filter) {
                issues.push(Issue::error(place("where"), "A condition can not hold `;` or a comment."));
            }
        }
        for (at_column, part) in index.columns.iter().enumerate() {
            let column_path = format!("{path}.columns[{at_column}]");
            if part.name.is_empty() {
                issues.push(Issue::error(at(&column_path, "name"), "Name the column."));
                continue;
            }
            if index.columns[..at_column].iter().any(|before| same_name(kind, &before.name, &part.name)) {
                issues.push(Issue::error(at(&column_path, "name"), format!("'{}' is in the index twice.", part.name)));
            }
            let Some(column) = table.columns.iter().find(|column| same_name(kind, &column.name, &part.name)) else {
                if kind != Kind::MongoDb {
                    issues.push(Issue::error(
                        at(&column_path, "name"),
                        format!("There is no column named '{}'.", part.name),
                    ));
                }
                continue;
            };
            if let Some(length) = part.length {
                if !kind.is_mysql() {
                    issues.push(Issue::error(
                        at(&column_path, "length"),
                        "Only MySQL and MariaDB index the start of values.",
                    ));
                } else if length < 1 {
                    issues.push(Issue::error(at(&column_path, "length"), "The length is 1 or more."));
                }
            }
            let Some(data_type) = types::find(kind, &column.type_name) else { continue };
            match method {
                Some("FULLTEXT") if data_type.group != Group::Text => issues.push(Issue::error(
                    at(&column_path, "name"),
                    format!("A FULLTEXT index holds texts : '{}' is a {}.", column.name, data_type.name),
                )),
                Some("SPATIAL") if data_type.group != Group::Spatial => issues.push(Issue::error(
                    at(&column_path, "name"),
                    format!("A SPATIAL index holds shapes : '{}' is a {}.", column.name, data_type.name),
                )),
                Some("SPATIAL") if !column.not_null() => issues.push(Issue::error(
                    at(&column_path, "name"),
                    format!("A SPATIAL index holds columns which can not be NULL : '{}' can.", column.name),
                )),
                _ if plain && kind != Kind::MongoDb => match data_type.keyed {
                    Keyed::No => issues.push(Issue::error(
                        at(&column_path, "name"),
                        format!("A column of {} can not be indexed this way.", data_type.name),
                    )),
                    Keyed::Prefix if kind.is_mysql() && part.length.is_none() => issues.push(Issue::error(
                        at(&column_path, "length"),
                        format!(
                            "A column of {} is indexed by the start of its values : give its length.",
                            data_type.name
                        ),
                    )),
                    _ => {}
                },
                _ => {}
            }
        }
    }
}

fn foreign_keys(kind: Kind, table: &Table, issues: &mut Vec<Issue>) {
    for (number, key) in table.foreign_keys.iter().enumerate() {
        let path = format!("foreignKeys[{number}]");
        let place = |key: &str| at(&path, key);
        if kind == Kind::MongoDb {
            issues
                .push(Issue::error(path.clone(), "MongoDB has no foreign keys : a document names the _id of another."));
            continue;
        }
        if let Some(name) = &key.name
            && let Some(problem) = names::problem(kind, "A foreign key", name)
        {
            issues.push(Issue::error(place("name"), problem));
        }
        if key.columns.is_empty() {
            issues.push(Issue::error(place("columns"), "A foreign key needs at least one column."));
        }
        for (index, name) in key.columns.iter().enumerate() {
            if !table.columns.iter().any(|column| same_name(kind, &column.name, name)) {
                issues.push(Issue::error(
                    format!("{path}.columns[{index}]"),
                    format!("There is no column named '{name}'."),
                ));
            }
        }
        if let Some(problem) = names::problem(kind, "The table it refers to", &key.ref_table) {
            issues.push(Issue::error(place("refTable"), problem));
        }
        if key.ref_columns.len() != key.columns.len() {
            issues.push(Issue::error(
                place("refColumns"),
                "Name one column of the other table for each column of the key.",
            ));
        }
        let to_itself = same_name(kind, &key.ref_table, &table.name)
            && key.ref_schema.as_deref().is_none_or(|schema| Some(schema) == table.schema.as_deref());
        for (index, name) in key.ref_columns.iter().enumerate() {
            if name.is_empty() {
                issues.push(Issue::error(format!("{path}.refColumns[{index}]"), "Name the column of the other table."));
            } else if to_itself && !table.columns.iter().any(|column| same_name(kind, &column.name, name)) {
                issues.push(Issue::error(
                    format!("{path}.refColumns[{index}]"),
                    format!("There is no column named '{name}'."),
                ));
            }
        }
        for (action, on_update) in [(&key.on_delete, false), (&key.on_update, true)] {
            let Some(action) = action else { continue };
            let known = key_actions(kind);
            let key_place = place(if on_update { "onUpdate" } else { "onDelete" });
            if !known.contains(&action.as_str()) {
                let when = if on_update { "ON UPDATE" } else { "ON DELETE" };
                issues.push(Issue::error(key_place, format!("{} takes {when} {}.", kind.label(), known.join(", "))));
            } else if action == "SET NULL" {
                for name in &key.columns {
                    if table.columns.iter().any(|column| same_name(kind, &column.name, name) && column.not_null()) {
                        let said = format!("SET NULL needs columns which can be NULL : '{name}' can not.");
                        // PostgreSQL takes the key, and refuses the change of a row of the other table it would
                        // make : a table of its which has such a key opens without an error.
                        issues.push(if kind == Kind::PostgreSql {
                            let then = if on_update { "change the key of" } else { "remove" };
                            Issue::warning(
                                key_place.clone(),
                                format!(
                                    "{said} {} takes the key, and refuses then to {then} a row it refers to.",
                                    kind.label()
                                ),
                            )
                        } else {
                            Issue::error(key_place.clone(), said)
                        });
                    }
                }
            }
        }
    }
    if kind.is_mysql()
        && !table.foreign_keys.is_empty()
        && table.options.engine.as_deref().is_some_and(|engine| !engine.eq_ignore_ascii_case("InnoDB"))
    {
        issues.push(Issue::warning("options.engine", "Only InnoDB keeps foreign keys : other engines leave them out."));
    }
}

fn checks(kind: Kind, table: &Table, issues: &mut Vec<Issue>) {
    for (number, check) in table.checks.iter().enumerate() {
        let path = format!("checks[{number}]");
        if kind == Kind::MongoDb {
            issues.push(Issue::error(
                path,
                "A collection of MongoDB is checked by the types and the limits of its fields.",
            ));
            continue;
        }
        if let Some(name) = &check.name
            && let Some(problem) = names::problem(kind, "A check", name)
        {
            issues.push(Issue::error(at(&path, "name"), problem));
        }
        if check.expression.is_empty() {
            issues.push(Issue::error(at(&path, "expression"), "A check needs its condition."));
        } else if ends_the_statement(&check.expression) {
            issues.push(Issue::error(at(&path, "expression"), "A condition can not hold `;` or a comment."));
        }
    }
}

fn options(kind: Kind, table: &Table, issues: &mut Vec<Issue>) {
    let options = &table.options;
    let only = |issues: &mut Vec<Issue>, set: bool, key: &str, allowed: bool, who: &str| {
        if set && !allowed {
            issues.push(Issue::error(at("options", key), format!("Only {who} take this option.")));
        }
    };
    only(issues, options.engine.is_some(), "engine", kind.is_mysql(), "MySQL and MariaDB");
    only(issues, options.charset.is_some(), "charset", kind.is_mysql(), "MySQL and MariaDB");
    only(issues, options.collation.is_some(), "collation", kind.is_mysql(), "MySQL and MariaDB");
    only(issues, options.unlogged, "unlogged", kind == Kind::PostgreSql, "PostgreSQL");
    only(issues, options.tablespace.is_some(), "tablespace", kind == Kind::PostgreSql, "PostgreSQL");
    for (key, value) in [
        ("engine", &options.engine),
        ("charset", &options.charset),
        ("collation", &options.collation),
        ("tablespace", &options.tablespace),
    ] {
        if value.as_deref().is_some_and(|value| !is_word(value)) {
            issues.push(Issue::error(at("options", key), "It is named by one word : letters, digits and _."));
        }
    }
    let mongo = kind == Kind::MongoDb;
    let mongo_only = [
        ("capped", options.capped),
        ("size", options.size.is_some()),
        ("max", options.max.is_some()),
        ("validationLevel", options.validation_level.is_some()),
        ("validationAction", options.validation_action.is_some()),
        ("strict", options.strict),
        ("timeField", options.time_field.is_some()),
        ("metaField", options.meta_field.is_some()),
        ("granularity", options.granularity.is_some()),
        ("expireAfterSeconds", options.expire_after_seconds.is_some()),
        ("clustered", options.clustered),
        ("locale", options.locale.is_some()),
        ("strength", options.strength.is_some()),
    ];
    for (key, set) in mongo_only {
        only(issues, set, key, mongo, "collections of MongoDB");
    }
    if !mongo {
        return;
    }
    if options.capped {
        if options.size.is_none_or(|size| size < 1) {
            issues.push(Issue::error("options.size", "A capped collection needs its size in bytes."));
        }
        if options.time_field.is_some() || options.clustered {
            issues.push(Issue::error(
                "options.capped",
                "A capped collection is no time series and no clustered collection.",
            ));
        }
    } else if options.size.is_some() || options.max.is_some() {
        issues.push(Issue::error("options.size", "Only a capped collection has a size and a most of documents."));
    }
    if options.max.is_some_and(|max| max < 1) {
        issues.push(Issue::error("options.max", "The most of documents is 1 or more."));
    }
    let one_of = |issues: &mut Vec<Issue>, key: &str, value: &Option<String>, known: &[&str]| {
        if let Some(value) = value
            && !known.contains(&value.as_str())
        {
            issues.push(Issue::error(at("options", key), format!("It is one of {}.", known.join(", "))));
        }
    };
    one_of(issues, "validationLevel", &options.validation_level, &["off", "strict", "moderate"]);
    one_of(issues, "validationAction", &options.validation_action, &["error", "warn", "errorAndLog"]);
    one_of(issues, "granularity", &options.granularity, &["seconds", "minutes", "hours"]);
    match &options.time_field {
        Some(time) => {
            if options.clustered {
                issues.push(Issue::error("options.clustered", "A time series collection is clustered by itself."));
            }
            if let Some(field) = table.columns.iter().find(|column| &column.name == time)
                && field.type_name != "date"
            {
                issues.push(Issue::error(
                    "options.timeField",
                    format!("The time field '{time}' is a {} : it has to be a date.", field.type_name),
                ));
            }
            if options.meta_field.as_ref() == Some(time) {
                issues.push(Issue::error("options.metaField", "The field of what is measured is not the time field."));
            }
        }
        None if options.meta_field.is_some() || options.granularity.is_some() => {
            issues.push(Issue::error("options.timeField", "A time series collection needs its time field."));
        }
        None => {}
    }
    if let Some(seconds) = options.expire_after_seconds {
        if seconds < 1 {
            issues.push(Issue::error("options.expireAfterSeconds", "Documents expire after 1 second or more."));
        } else if options.time_field.is_none() && !options.clustered {
            issues.push(Issue::error(
                "options.expireAfterSeconds",
                "Only a time series or a clustered collection removes its documents by itself : else use a TTL index.",
            ));
        }
    }
    if options.strength.is_some_and(|strength| !(1..=5).contains(&strength)) {
        issues.push(Issue::error("options.strength", "The strength is from 1 to 5."));
    }
    if options.strength.is_some() && options.locale.is_none() {
        issues.push(Issue::error("options.locale", "A collation needs its locale (en, fr, simple ...)."));
    }
    if options.locale.as_deref().is_some_and(|locale| {
        !locale.chars().all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '@' | '=' | '-'))
    }) {
        issues.push(Issue::error("options.locale", "A locale is a word like en, en_US or simple."));
    }
}

/// What a name of a table is given to, for the lists of names the database keeps ([`Named::one_list_with`]).
#[derive(Debug, Clone, Copy)]
enum Named {
    /// The primary key : a constraint, whose index the server gives its name.
    Primary,
    /// An index; `constraint` when it is a unique constraint, whose index the server gives its name.
    Index { constraint: bool },
    /// A foreign key; `own_index` when MySQL or MariaDB make an index for it, which they give its name : no index of
    /// the table begins with its columns.
    Key { own_index: bool },
    /// A check.
    Check,
}

impl Named {
    /// Its name is in the list of the names of the indexes of the table.
    fn is_index(self) -> bool {
        matches!(self, Self::Primary | Self::Index { .. })
    }

    /// Its name is in the list of the names of the constraints of the table.
    fn is_constraint(self) -> bool {
        matches!(self, Self::Primary | Self::Index { constraint: true } | Self::Key { .. } | Self::Check)
    }

    /// Whether the database keeps its name and the name of `other` in one list, where a name is given once. Every
    /// database keeps the names of the indexes of a table apart from the names of its foreign keys and checks, but
    /// MySQL and MariaDB give the index they make for a key the name of the key, and MySQL keeps the names of the keys
    /// apart from the names of the checks.
    fn one_list_with(self, other: Self, kind: Kind) -> bool {
        match (self, other) {
            (Self::Key { own_index }, Self::Index { .. }) | (Self::Index { .. }, Self::Key { own_index })
                if kind.is_mysql() =>
            {
                own_index
            }
            (Self::Key { .. }, Self::Check) | (Self::Check, Self::Key { .. }) if kind == Kind::MySql => false,
            _ => (self.is_index() && other.is_index()) || (self.is_constraint() && other.is_constraint()),
        }
    }
}

/// Whether a key of MySQL or MariaDB has an index of the table to use : the primary key, a unique column or an index
/// begins with its columns. Else the server makes one.
fn has_an_index(kind: Kind, table: &Table, key: &ForeignKey) -> bool {
    let begins = |columns: &[&str]| {
        !key.columns.is_empty()
            && columns.len() >= key.columns.len()
            && key.columns.iter().zip(columns).all(|(keyed, column)| same_name(kind, keyed, column))
    };
    let primary: Vec<&str> =
        table.columns.iter().filter(|column| column.primary_key).map(|column| column.name.as_str()).collect();
    let usable = |index: &Index| begins(&index.columns.iter().map(|part| part.name.as_str()).collect::<Vec<&str>>());
    begins(&primary)
        || table.columns.iter().any(|column| column.unique && begins(&[column.name.as_str()]))
        || table.indexes.iter().any(usable)
}

/// The names the constraints and the indexes are given are names of one table : none twice in a list of names the
/// database keeps. A table with the index MySQL or MariaDB made for a key (named as the key), or an index of
/// PostgreSQL named as a key or a check, opens without an error.
fn names_of_constraints(kind: Kind, table: &Table, issues: &mut Vec<Issue>) {
    let mut named: Vec<(&str, Named, String)> = Vec::new();
    if let Some(name) = &table.primary_key_name
        && !kind.is_mysql()
    {
        named.push((name, Named::Primary, "primaryKeyName".to_owned()));
    }
    for (index, item) in table.indexes.iter().enumerate() {
        if let Some(name) = &item.name {
            named.push((name, Named::Index { constraint: item.constraint }, format!("indexes[{index}].name")));
        }
    }
    for (index, item) in table.foreign_keys.iter().enumerate() {
        if let Some(name) = &item.name {
            let own_index = kind.is_mysql() && !has_an_index(kind, table, item);
            named.push((name, Named::Key { own_index }, format!("foreignKeys[{index}].name")));
        }
    }
    for (index, item) in table.checks.iter().enumerate() {
        if let Some(name) = &item.name {
            named.push((name, Named::Check, format!("checks[{index}].name")));
        }
    }
    for (at_name, (name, what, path)) in named.iter().enumerate() {
        if named[..at_name]
            .iter()
            .any(|(before, other, _)| other.one_list_with(*what, kind) && same_name(kind, before, name))
        {
            issues.push(Issue::error(path.clone(), format!("The name '{name}' is given twice.")));
        }
    }
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    fn issues_of(kind: Kind, design: &Document) -> Vec<Issue> {
        let (table, mut issues) = read(kind, design);
        issues.extend(check(kind, &table));
        issues
    }

    /// The paths of the errors, and of the warnings apart.
    fn paths(issues: &[Issue]) -> (Vec<&str>, Vec<&str>) {
        let errors = issues.iter().filter(|issue| issue.is_error()).map(|issue| issue.path.as_str()).collect();
        let warnings = issues.iter().filter(|issue| !issue.is_error()).map(|issue| issue.path.as_str()).collect();
        (errors, warnings)
    }

    fn errors(kind: Kind, design: &Document) -> Vec<String> {
        issues_of(kind, design).into_iter().filter(Issue::is_error).map(|issue| issue.path).collect()
    }

    fn table(columns: Vec<Document>) -> Document {
        doc! { "name": "orders", "columns": columns }
    }

    #[test]
    fn a_design_is_read_with_what_it_says_and_the_defaults_of_what_it_leaves_out() {
        let design = doc! {
            "name": " orders ", "schema": "sales", "comment": "All orders", "ifNotExists": true,
            "primaryKeyName": "pk_orders",
            "columns": [
                { "name": "id", "type": "bigint", "primaryKey": true, "autoIncrement": true, "identity": { "always": true, "start": 100, "increment": 5 } },
                { "name": "total", "type": "numeric", "precision": 12, "scale": "2", "nullable": false, "default": { "kind": "value", "value": " 0 " } },
                { "name": "at", "type": "timestamp", "default": { "kind": "expression", "value": " now() " }, "comment": "When" },
                { "name": "state", "type": "text", "values": [" a ", "b"], "collation": "C", "check": "state <> ''" },
                { "name": "total_x2", "type": "numeric", "computed": { "expression": "total * 2", "stored": true } },
            ],
            "indexes": [{ "name": "ix", "columns": [{ "name": "at", "order": "desc" }, { "name": "total" }], "unique": true, "method": "btree", "where": "total > 0" }],
            "foreignKeys": [{ "columns": ["id"], "refSchema": "crm", "refTable": "customers", "refColumns": ["id"], "onDelete": "cascade" }],
            "checks": [{ "name": "ck", "expression": "total >= 0" }],
            "options": { "unlogged": true, "tablespace": "fast" },
        };
        let (table, issues) = read(Kind::PostgreSql, &design);
        assert_eq!(issues, Vec::<Issue>::new());
        assert_eq!(table.name, "orders");
        assert_eq!(table.schema.as_deref(), Some("sales"));
        assert!(table.if_not_exists);
        assert_eq!(table.columns.len(), 5);
        let id = &table.columns[0];
        assert!(id.primary_key && id.auto_increment && id.identity_always && id.not_null());
        assert_eq!((id.identity_start, id.identity_increment), (Some(100), Some(5)));
        let total = &table.columns[1];
        assert_eq!((total.precision, total.scale, total.nullable), (Some(12), Some(2), false));
        assert_eq!(total.default, DefaultValue::Value(" 0 ".to_owned()), "a value is kept as it was typed");
        assert_eq!(table.columns[2].default, DefaultValue::Expression("now()".to_owned()));
        assert!(table.columns[2].nullable && !table.columns[2].not_null());
        assert_eq!(table.columns[3].values, ["a", "b"]);
        assert_eq!(table.columns[4].computed, Some(Computed { expression: "total * 2".to_owned(), stored: true }));
        let index = &table.indexes[0];
        assert!(index.unique && index.columns[0].descending && !index.columns[1].descending);
        assert_eq!(index.filter.as_deref(), Some("total > 0"));
        assert_eq!(table.foreign_keys[0].on_delete.as_deref(), Some("CASCADE"));
        assert!(table.options.unlogged);
        // A text of PostgreSQL takes no list of values : the only thing wrong with the design.
        let found = check(Kind::PostgreSql, &table);
        assert_eq!(paths(&found), (vec!["columns[3].values"], vec![]));
    }

    #[test]
    fn what_has_the_wrong_form_is_said_at_its_place() {
        let design = doc! {
            "name": 5, "ifNotExists": "yes",
            "columns": [{ "name": "a", "type": "INT", "length": "x", "nullable": 1, "default": "now()" }, 7],
            "indexes": { "a": 1 },
            "options": [],
        };
        let (_, issues) = read(Kind::MySql, &design);
        let found: Vec<&str> = issues.iter().map(|issue| issue.path.as_str()).collect();
        assert_eq!(
            found,
            [
                "name",
                "ifNotExists",
                "columns[1]",
                "columns[0].default",
                "columns[0].length",
                "columns[0].nullable",
                "indexes",
                "options"
            ]
        );
        let (_, issues) = read(Kind::MySql, &doc! { "columns": [{ "name": "a", "length": 2.5, "precision": 1e300 }] });
        let found: Vec<&str> = issues.iter().map(|issue| issue.path.as_str()).collect();
        assert_eq!(found, ["columns[0].length", "columns[0].precision"]);
    }

    #[test]
    fn a_table_needs_a_name_columns_and_a_schema_only_where_there_are_schemas() {
        assert_eq!(errors(Kind::MySql, &doc! { "name": "", "columns": [] }), ["name", "columns"]);
        assert_eq!(errors(Kind::MongoDb, &doc! { "name": "orders" }), Vec::<String>::new());
        let schema = doc! { "name": "t", "schema": "s", "columns": [{ "name": "a", "type": "INT" }] };
        assert_eq!(errors(Kind::MySql, &schema), ["schema"]);
        assert_eq!(
            errors(Kind::PostgreSql, &doc! { "name": "t", "schema": "s", "columns": [{ "name": "a", "type": "int" }] }),
            Vec::<String>::new()
        );
        let found = issues_of(Kind::MongoDb, &doc! { "name": "c", "ifNotExists": true });
        assert_eq!(paths(&found).1, ["ifNotExists"]);
    }

    #[test]
    fn columns_need_names_once_and_types_of_their_database() {
        let design = table(vec![
            doc! { "name": "id", "type": "INT" },
            doc! { "name": "ID", "type": "INT" },
            doc! { "name": "", "type": "INT" },
            doc! { "name": "x" },
            doc! { "name": "y", "type": "citext" },
            doc! { "name": "z", "type": "int; drop" },
        ]);
        let found = issues_of(Kind::MySql, &design);
        assert_eq!(paths(&found).0, ["columns[1].name", "columns[2].name", "columns[3].type", "columns[5].type"]);
        assert_eq!(paths(&found).1, ["columns[4].type"]);
        // PostgreSQL tells `id` from `ID`.
        let found = issues_of(
            Kind::PostgreSql,
            &table(vec![doc! { "name": "id", "type": "int" }, doc! { "name": "ID", "type": "int" }]),
        );
        assert!(paths(&found).0.is_empty(), "{found:?}");
        let mongo =
            doc! { "name": "c", "columns": [{ "name": "a", "type": "citext" }, { "name": "$b", "type": "string" }] };
        assert_eq!(errors(Kind::MongoDb, &mongo), ["columns[0].type", "columns[1].name"]);
        // A field may have a `.` or a `$` inside its name, and be named `system.x`.
        let fields = doc! { "name": "c", "columns": [{ "name": "a.b", "type": "string" }, { "name": "pri$ce", "type": "int" }, { "name": "system.x", "type": "int" }] };
        assert_eq!(errors(Kind::MongoDb, &fields), Vec::<String>::new());
    }

    #[test]
    fn the_parameters_of_a_type_are_the_ones_it_takes() {
        let one = |column: Document| errors(Kind::MySql, &table(vec![column]));
        assert_eq!(one(doc! { "name": "a", "type": "VARCHAR" }), ["columns[0].length"]);
        assert_eq!(one(doc! { "name": "a", "type": "VARCHAR", "length": 255 }), Vec::<String>::new());
        assert_eq!(one(doc! { "name": "a", "type": "VARCHAR", "length": 70_000 }), ["columns[0].length"]);
        assert_eq!(one(doc! { "name": "a", "type": "CHAR" }), Vec::<String>::new(), "CHAR is CHAR(1)");
        assert_eq!(one(doc! { "name": "a", "type": "DECIMAL", "precision": 10, "scale": 12 }), ["columns[0].scale"]);
        assert_eq!(one(doc! { "name": "a", "type": "DECIMAL", "scale": 2 }), ["columns[0].scale"]);
        assert_eq!(one(doc! { "name": "a", "type": "DECIMAL", "precision": 66 }), ["columns[0].precision"]);
        assert_eq!(one(doc! { "name": "a", "type": "DATETIME", "precision": 7 }), ["columns[0].precision"]);
        assert_eq!(one(doc! { "name": "a", "type": "ENUM" }), ["columns[0].values"]);
        assert_eq!(one(doc! { "name": "a", "type": "ENUM", "values": ["x", "X"] }), ["columns[0].values[1]"]);
        assert_eq!(one(doc! { "name": "a", "type": "INT", "values": ["x"] }), ["columns[0].values"]);
        let set: Vec<String> = (0..65).map(|value| value.to_string()).collect();
        assert_eq!(one(doc! { "name": "a", "type": "SET", "values": set }), ["columns[0].values"]);
        assert_eq!(one(doc! { "name": "a", "type": "VECTOR" }), ["columns[0].precision"]);
    }

    #[test]
    fn a_column_is_unsigned_a_list_or_collated_only_where_its_database_has_it() {
        let my = |column: Document| errors(Kind::MySql, &table(vec![column]));
        assert_eq!(my(doc! { "name": "a", "type": "INT", "unsigned": true }), Vec::<String>::new());
        assert_eq!(my(doc! { "name": "a", "type": "VARCHAR", "length": 5, "unsigned": true }), ["columns[0].unsigned"]);
        assert_eq!(my(doc! { "name": "a", "type": "INT", "array": true }), ["columns[0].array"]);
        assert_eq!(
            my(doc! { "name": "a", "type": "VARCHAR", "length": 5, "charset": "utf8mb4", "collation": "utf8mb4_bin" }),
            Vec::<String>::new()
        );
        assert_eq!(my(doc! { "name": "a", "type": "INT", "charset": "utf8mb4" }), ["columns[0].charset"]);
        assert_eq!(my(doc! { "name": "a", "type": "TEXT", "collation": "a b" }), ["columns[0].collation"]);
        assert_eq!(
            my(doc! { "name": "a", "type": "DATETIME", "onUpdateCurrentTimestamp": true }),
            Vec::<String>::new()
        );
        assert_eq!(
            my(doc! { "name": "a", "type": "DATE", "onUpdateCurrentTimestamp": true }),
            ["columns[0].onUpdateCurrentTimestamp"]
        );
        let pg = |column: Document| errors(Kind::PostgreSql, &table(vec![column]));
        assert_eq!(pg(doc! { "name": "a", "type": "integer", "array": true }), Vec::<String>::new());
        assert_eq!(pg(doc! { "name": "a", "type": "serial", "array": true }), ["columns[0].array"]);
        assert_eq!(pg(doc! { "name": "a", "type": "text", "collation": "\"en_US\"" }), Vec::<String>::new());
        assert_eq!(pg(doc! { "name": "a", "type": "text", "charset": "utf8" }), ["columns[0].charset"]);
        assert_eq!(
            pg(doc! { "name": "a", "type": "timestamp", "onUpdateCurrentTimestamp": true }),
            ["columns[0].onUpdateCurrentTimestamp"]
        );
    }

    #[test]
    fn the_database_numbers_a_column_of_a_type_it_numbers_once_per_table_where_it_says_so() {
        let my = |columns: Vec<Document>| errors(Kind::MySql, &table(columns));
        assert_eq!(
            my(vec![doc! { "name": "id", "type": "INT", "autoIncrement": true, "primaryKey": true }]),
            Vec::<String>::new()
        );
        assert_eq!(my(vec![doc! { "name": "id", "type": "INT", "autoIncrement": true }]), ["columns[0].autoIncrement"]);
        assert_eq!(
            my(vec![doc! { "name": "id", "type": "INT", "autoIncrement": true, "unique": true }]),
            Vec::<String>::new()
        );
        assert_eq!(
            my(vec![
                doc! { "name": "a", "type": "INT", "autoIncrement": true, "primaryKey": true },
                doc! { "name": "b", "type": "INT", "autoIncrement": true, "unique": true },
            ]),
            ["columns[1].autoIncrement"]
        );
        assert_eq!(
            my(vec![doc! { "name": "a", "type": "VARCHAR", "length": 5, "autoIncrement": true, "primaryKey": true }]),
            ["columns[0].autoIncrement"]
        );
        assert_eq!(
            my(vec![
                doc! { "name": "a", "type": "INT", "autoIncrement": true, "primaryKey": true, "identity": { "start": 0 } }
            ]),
            ["columns[0].identity.start"]
        );
        let issues = issues_of(
            Kind::MySql,
            &table(vec![
                doc! { "name": "a", "type": "INT", "autoIncrement": true, "primaryKey": true, "identity": { "increment": 2 } },
            ]),
        );
        assert_eq!(paths(&issues).1, ["columns[0].identity.increment"]);
        // An index which starts with the column makes it a key of MySQL.
        let indexed = doc! { "name": "t", "columns": [{ "name": "a", "type": "INT", "autoIncrement": true }], "indexes": [{ "columns": [{ "name": "a" }] }] };
        assert_eq!(errors(Kind::MySql, &indexed), Vec::<String>::new());
        // PostgreSQL has as many identities as it likes.
        let pg = table(vec![
            doc! { "name": "a", "type": "bigint", "autoIncrement": true },
            doc! { "name": "b", "type": "integer", "autoIncrement": true },
        ]);
        assert_eq!(errors(Kind::PostgreSql, &pg), Vec::<String>::new());
        let serial =
            issues_of(Kind::PostgreSql, &table(vec![doc! { "name": "a", "type": "serial", "autoIncrement": true }]));
        assert_eq!(paths(&serial), (vec![], vec!["columns[0].autoIncrement"]));
        assert_eq!(
            errors(
                Kind::MongoDb,
                &doc! { "name": "c", "columns": [{ "name": "n", "type": "int", "autoIncrement": true }] }
            ),
            ["columns[0].autoIncrement"]
        );
    }

    #[test]
    fn a_key_holds_columns_a_key_can_hold() {
        let my = |column: Document| errors(Kind::MySql, &table(vec![column]));
        assert_eq!(my(doc! { "name": "a", "type": "TEXT", "primaryKey": true }), ["columns[0].primaryKey"]);
        assert_eq!(my(doc! { "name": "a", "type": "JSON", "unique": true }), ["columns[0].unique"]);
        assert_eq!(
            my(doc! { "name": "a", "type": "VARCHAR", "length": 9, "primaryKey": true, "unique": true }),
            Vec::<String>::new()
        );
        assert_eq!(
            errors(
                Kind::MongoDb,
                &doc! { "name": "c", "columns": [{ "name": "a", "type": "string", "primaryKey": true }] }
            ),
            ["columns[0].primaryKey"]
        );
        let named = doc! { "name": "t", "primaryKeyName": "pk", "columns": [{ "name": "a", "type": "INT", "primaryKey": true }] };
        assert_eq!(paths(&issues_of(Kind::MySql, &named)).1, ["primaryKeyName"]);
        assert!(issues_of(Kind::PostgreSql, &named).is_empty());
        let unnamed = doc! { "name": "t", "primaryKeyName": "pk", "columns": [{ "name": "a", "type": "integer" }] };
        assert_eq!(paths(&issues_of(Kind::PostgreSql, &unnamed)).1, ["primaryKeyName"]);
    }

    #[test]
    fn a_default_is_a_value_of_the_column_or_an_expression() {
        let my = |column: Document| errors(Kind::MySql, &table(vec![column]));
        let value = |value: &str| doc! { "kind": "value", "value": value };
        assert_eq!(my(doc! { "name": "a", "type": "INT", "default": value("12") }), Vec::<String>::new());
        assert_eq!(my(doc! { "name": "a", "type": "INT", "default": value("1.5") }), ["columns[0].default.value"]);
        assert_eq!(my(doc! { "name": "a", "type": "DOUBLE", "default": value("-1.5e3") }), Vec::<String>::new());
        assert_eq!(my(doc! { "name": "a", "type": "DOUBLE", "default": value("NaN") }), ["columns[0].default.value"]);
        assert_eq!(my(doc! { "name": "a", "type": "DOUBLE", "default": value("inf") }), ["columns[0].default.value"]);
        assert_eq!(my(doc! { "name": "a", "type": "BOOLEAN", "default": value("TRUE") }), Vec::<String>::new());
        assert_eq!(my(doc! { "name": "a", "type": "BOOLEAN", "default": value("yes") }), ["columns[0].default.value"]);
        assert_eq!(my(doc! { "name": "a", "type": "BIT", "default": value("5") }), Vec::<String>::new());
        assert_eq!(my(doc! { "name": "a", "type": "BIT", "default": value("b'101'") }), ["columns[0].default.value"]);
        assert_eq!(my(doc! { "name": "a", "type": "TEXT", "default": value("it's") }), Vec::<String>::new());
        assert_eq!(
            my(doc! { "name": "a", "type": "ENUM", "values": ["new", "old"], "default": value("new") }),
            Vec::<String>::new()
        );
        assert_eq!(
            my(doc! { "name": "a", "type": "ENUM", "values": ["new", "old"], "default": value("other") }),
            ["columns[0].default.value"]
        );
        assert_eq!(
            my(doc! { "name": "a", "type": "INT", "nullable": false, "default": { "kind": "null" } }),
            ["columns[0].default"]
        );
        assert_eq!(my(doc! { "name": "a", "type": "INT", "default": { "kind": "null" } }), Vec::<String>::new());
        assert_eq!(
            my(doc! { "name": "a", "type": "INT", "default": { "kind": "expression", "value": " " } }),
            ["columns[0].default.value"]
        );
        assert_eq!(
            my(doc! { "name": "a", "type": "INT", "default": { "kind": "expression", "value": "1; drop table x" } }),
            ["columns[0].default.value"]
        );
        assert_eq!(
            my(doc! { "name": "a", "type": "INT", "default": { "kind": "maybe" } }),
            ["columns[0].default.kind"]
        );
        assert_eq!(
            my(doc! { "name": "a", "type": "INT", "autoIncrement": true, "primaryKey": true, "default": value("1") }),
            ["columns[0].default"]
        );
        assert_eq!(
            errors(Kind::PostgreSql, &table(vec![doc! { "name": "a", "type": "serial", "default": value("1") }])),
            ["columns[0].default"]
        );
        assert_eq!(
            errors(
                Kind::MongoDb,
                &doc! { "name": "c", "columns": [{ "name": "a", "type": "int", "default": value("1") }] }
            ),
            ["columns[0].default"]
        );
    }

    #[test]
    fn a_computed_column_is_computed_the_way_its_database_computes() {
        let computed = |kind: Kind, stored: bool| {
            let column =
                doc! { "name": "B", "type": "INTEGER", "computed": { "expression": "A * 2", "stored": stored } };
            paths(&issues_of(kind, &doc! { "name": "T", "columns": [{ "name": "A", "type": "INTEGER" }, column] }))
                .1
                .len()
        };
        assert_eq!(computed(Kind::MySql, false), 0);
        assert_eq!(computed(Kind::MySql, true), 0);
        assert_eq!(computed(Kind::PostgreSql, false), 1, "written STORED");
        assert_eq!(computed(Kind::PostgreSql, true), 0);
        let not_null = table(vec![
            doc! { "name": "a", "type": "INT" },
            doc! { "name": "b", "type": "INT", "nullable": false, "computed": { "expression": "a * 2" } },
        ]);
        assert_eq!(errors(Kind::MariaDb, &not_null), ["columns[1].nullable"]);
        assert_eq!(errors(Kind::MySql, &not_null), Vec::<String>::new());
        let both = table(vec![
            doc! { "name": "a", "type": "INT", "computed": { "expression": "1" }, "default": { "kind": "value", "value": "1" } },
        ]);
        assert_eq!(errors(Kind::MySql, &both), ["columns[0].default"]);
        let ended = table(vec![doc! { "name": "a", "type": "INT", "computed": { "expression": "1;" } }]);
        assert_eq!(errors(Kind::MySql, &ended), ["columns[0].computed.expression"]);
        assert_eq!(
            errors(
                Kind::MongoDb,
                &doc! { "name": "c", "columns": [{ "name": "a", "type": "int", "computed": { "expression": "1" } }] }
            ),
            ["columns[0].computed"]
        );
    }

    #[test]
    fn a_field_of_mongodb_has_the_limits_of_its_type() {
        let field = |column: Document| errors(Kind::MongoDb, &doc! { "name": "c", "columns": [column] });
        assert_eq!(field(doc! { "name": "n", "type": "int", "minimum": 0, "maximum": 10 }), Vec::<String>::new());
        assert_eq!(field(doc! { "name": "n", "type": "int", "minimum": 10, "maximum": 0 }), ["columns[0].maximum"]);
        assert_eq!(field(doc! { "name": "n", "type": "string", "minimum": 0 }), ["columns[0].minimum"]);
        assert_eq!(
            field(doc! { "name": "s", "type": "string", "minLength": 2, "length": 5, "pattern": "^[a-z]+$" }),
            Vec::<String>::new()
        );
        assert_eq!(
            field(doc! { "name": "s", "type": "string", "minLength": 6, "length": 5 }),
            ["columns[0].minLength"]
        );
        assert_eq!(field(doc! { "name": "s", "type": "string", "pattern": "([a-z" }), ["columns[0].pattern"]);
        assert_eq!(field(doc! { "name": "s", "type": "int", "length": 5 }), ["columns[0].length"]);
        assert_eq!(field(doc! { "name": "l", "type": "array", "items": "string" }), Vec::<String>::new());
        assert_eq!(field(doc! { "name": "l", "type": "array", "items": "text" }), ["columns[0].items"]);
        assert_eq!(field(doc! { "name": "l", "type": "string", "items": "string" }), ["columns[0].items"]);
        assert_eq!(field(doc! { "name": "n", "type": "int", "values": [1, "2"] }), Vec::<String>::new());
        assert_eq!(field(doc! { "name": "n", "type": "double", "values": ["x"] }), ["columns[0].values[0]"]);
        assert_eq!(field(doc! { "name": "s", "type": "string", "values": ["a", "b"] }), Vec::<String>::new());
        assert_eq!(field(doc! { "name": "d", "type": "date", "values": ["a"] }), ["columns[0].values"]);
        assert_eq!(field(doc! { "name": "s", "type": "string", "check": "x" }), ["columns[0].check"]);
        assert_eq!(field(doc! { "name": "s", "type": "string", "collation": "en" }), ["columns[0].collation"]);
    }

    #[test]
    fn an_index_holds_columns_of_the_table_the_way_its_database_indexes_them() {
        let with = |kind: Kind, columns: Vec<Document>, index: Document| {
            errors(kind, &doc! { "name": "t", "columns": columns, "indexes": [index] })
        };
        let text = || {
            vec![
                doc! { "name": "a", "type": "TEXT" },
                doc! { "name": "b", "type": "INT" },
                doc! { "name": "g", "type": "POINT", "nullable": false },
            ]
        };
        assert_eq!(with(Kind::MySql, text(), doc! { "columns": [{ "name": "b" }] }), Vec::<String>::new());
        assert_eq!(with(Kind::MySql, text(), doc! { "columns": [] }), ["indexes[0].columns"]);
        assert_eq!(with(Kind::MySql, text(), doc! { "columns": [{ "name": "c" }] }), ["indexes[0].columns[0].name"]);
        assert_eq!(
            with(Kind::MySql, text(), doc! { "columns": [{ "name": "b" }, { "name": "B" }] }),
            ["indexes[0].columns[1].name"]
        );
        assert_eq!(with(Kind::MySql, text(), doc! { "columns": [{ "name": "a" }] }), ["indexes[0].columns[0].length"]);
        assert_eq!(
            with(Kind::MySql, text(), doc! { "columns": [{ "name": "a", "length": 20 }] }),
            Vec::<String>::new()
        );
        assert_eq!(
            with(Kind::MySql, text(), doc! { "columns": [{ "name": "a", "length": 0 }] }),
            ["indexes[0].columns[0].length"]
        );
        assert_eq!(
            with(Kind::MySql, text(), doc! { "columns": [{ "name": "a" }], "method": "fulltext" }),
            Vec::<String>::new()
        );
        assert_eq!(
            with(Kind::MySql, text(), doc! { "columns": [{ "name": "a" }], "method": "FULLTEXT", "unique": true }),
            ["indexes[0].unique"]
        );
        assert_eq!(
            with(Kind::MySql, text(), doc! { "columns": [{ "name": "b" }], "method": "FULLTEXT" }),
            ["indexes[0].columns[0].name"]
        );
        assert_eq!(
            with(Kind::MySql, text(), doc! { "columns": [{ "name": "g" }], "method": "SPATIAL" }),
            Vec::<String>::new()
        );
        assert_eq!(
            with(Kind::MySql, text(), doc! { "columns": [{ "name": "b" }], "method": "gin" }),
            ["indexes[0].method"]
        );
        assert_eq!(
            with(Kind::MySql, text(), doc! { "columns": [{ "name": "b" }], "where": "b > 0" }),
            ["indexes[0].where"]
        );
        assert_eq!(
            with(Kind::MySql, text(), doc! { "columns": [{ "name": "b", "order": "UP" }] }),
            ["indexes[0].columns[0].order"]
        );
        let pg = || {
            vec![
                doc! { "name": "doc", "type": "jsonb" },
                doc! { "name": "j", "type": "json" },
                doc! { "name": "n", "type": "integer" },
            ]
        };
        assert_eq!(
            with(Kind::PostgreSql, pg(), doc! { "columns": [{ "name": "doc" }], "method": "gin" }),
            Vec::<String>::new()
        );
        assert_eq!(
            with(Kind::PostgreSql, pg(), doc! { "columns": [{ "name": "doc" }], "method": "gin", "unique": true }),
            ["indexes[0].unique"]
        );
        assert_eq!(with(Kind::PostgreSql, pg(), doc! { "columns": [{ "name": "j" }] }), ["indexes[0].columns[0].name"]);
        assert_eq!(
            with(Kind::PostgreSql, pg(), doc! { "columns": [{ "name": "n", "length": 3 }] }),
            ["indexes[0].columns[0].length"]
        );
        assert_eq!(
            with(Kind::PostgreSql, pg(), doc! { "columns": [{ "name": "n" }], "where": "n > 0" }),
            Vec::<String>::new()
        );
        let mongo = doc! { "name": "c", "indexes": [{ "columns": [{ "name": "any.path" }], "method": "hashed", "unique": true }] };
        assert_eq!(errors(Kind::MongoDb, &mongo), ["indexes[0].unique"]);
        let named = doc! { "name": "t", "columns": [{ "name": "a", "type": "INT" }], "indexes": [{ "name": "", "columns": [{ "name": "a" }] }, { "name": "x y", "columns": [{ "name": "a" }] }] };
        assert_eq!(errors(Kind::MySql, &named), Vec::<String>::new(), "an empty name is no name");
    }

    #[test]
    fn a_foreign_key_names_columns_of_both_tables_and_actions_its_database_takes() {
        let keyed = |kind: Kind, key: Document| {
            errors(
                kind,
                &doc! { "name": "orders", "columns": [
                    { "name": "id", "type": "INT", "primaryKey": true },
                    { "name": "customer_id", "type": "INT", "nullable": false },
                    { "name": "parent_id", "type": "INT" },
                ], "foreignKeys": [key] },
            )
        };
        let key = |on_delete: &str| doc! { "columns": ["customer_id"], "refTable": "customers", "refColumns": ["id"], "onDelete": on_delete };
        assert_eq!(keyed(Kind::MySql, key("CASCADE")), Vec::<String>::new());
        assert_eq!(keyed(Kind::MySql, key("SET DEFAULT")), ["foreignKeys[0].onDelete"]);
        assert_eq!(keyed(Kind::PostgreSql, key("SET DEFAULT")), Vec::<String>::new());
        assert_eq!(keyed(Kind::MySql, key("SET NULL")), ["foreignKeys[0].onDelete"], "customer_id can not be NULL");
        let to_parent = doc! { "columns": ["parent_id"], "refTable": "orders", "refColumns": ["id"], "onDelete": "set null", "onUpdate": "cascade" };
        assert_eq!(keyed(Kind::MySql, to_parent), Vec::<String>::new());
        assert_eq!(
            keyed(Kind::MySql, doc! { "columns": ["parent_id"], "refTable": "orders", "refColumns": ["nope"] }),
            ["foreignKeys[0].refColumns[0]"]
        );
        assert_eq!(
            keyed(Kind::MySql, doc! { "columns": ["nope"], "refTable": "", "refColumns": [] }),
            ["foreignKeys[0].columns[0]", "foreignKeys[0].refTable", "foreignKeys[0].refColumns"]
        );
        assert_eq!(
            keyed(Kind::MySql, doc! { "columns": [], "refTable": "x", "refColumns": [""] }),
            ["foreignKeys[0].columns", "foreignKeys[0].refColumns", "foreignKeys[0].refColumns[0]"]
        );
        let engine = doc! { "name": "t", "columns": [{ "name": "a", "type": "INT" }], "options": { "engine": "MyISAM" },
        "foreignKeys": [{ "columns": ["a"], "refTable": "u", "refColumns": ["id"] }] };
        assert_eq!(paths(&issues_of(Kind::MySql, &engine)).1, ["options.engine"]);
        assert_eq!(
            errors(Kind::MongoDb, &doc! { "name": "c", "foreignKeys": [{ "columns": ["a"] }] }),
            ["foreignKeys[0]"]
        );
    }

    #[test]
    fn checks_and_the_names_of_constraints_are_said_once() {
        let design = doc! {
            "name": "t", "primaryKeyName": "k",
            "columns": [{ "name": "a", "type": "integer", "primaryKey": true }],
            "indexes": [{ "name": "K", "columns": [{ "name": "a" }] }, { "name": "k", "columns": [{ "name": "a" }] }],
            "checks": [{ "name": "c", "expression": "a > 0" }, { "expression": "" }, { "expression": "a > 0 -- x" }],
        };
        assert_eq!(
            errors(Kind::PostgreSql, &design),
            ["checks[1].expression", "checks[2].expression", "indexes[1].name"]
        );
        assert_eq!(errors(Kind::MongoDb, &doc! { "name": "c", "checks": [{ "expression": "x" }] }), ["checks[0]"]);
    }

    /// The errors of a table of orders with these indexes, foreign keys and checks, its primary key named so.
    fn named_errors(
        kind: Kind,
        primary: Option<&str>,
        indexes: Vec<Document>,
        keys: Vec<Document>,
        checks: Vec<Document>,
    ) -> Vec<String> {
        let int = match kind {
            Kind::PostgreSql => "integer",
            _ => "INT",
        };
        let mut design = doc! {
            "name": "orders",
            "columns": [
                { "name": "id", "type": int, "primaryKey": true },
                { "name": "customer_id", "type": int },
                { "name": "total", "type": int },
                { "name": "status", "type": int },
            ],
            "indexes": indexes, "foreignKeys": keys, "checks": checks,
        };
        if let Some(primary) = primary {
            design.insert("primaryKeyName", primary);
        }
        errors(kind, &design)
    }

    fn index_of(name: &str, columns: &[&str]) -> Document {
        let columns: Vec<Document> = columns.iter().map(|column| doc! { "name": *column }).collect();
        doc! { "name": name, "columns": columns }
    }

    fn key_of(name: &str, column: &str) -> Document {
        doc! { "name": name, "columns": [column], "refTable": "customers", "refColumns": ["id"] }
    }

    fn check_of(name: &str) -> Document {
        doc! { "name": name, "expression": "total >= 0" }
    }

    /// MySQL and MariaDB make an index for a foreign key no index begins with, and give it the name of the key : the
    /// table the designer made (`fk_orders_customer_id`) opens with that index and that key, and no error. An index of
    /// that name on other columns is refused (`Duplicate key name`), unless another index serves the key.
    #[test]
    fn mysql_and_mariadb_give_the_index_they_make_for_a_key_its_name() {
        for kind in [Kind::MySql, Kind::MariaDb] {
            let made = |indexes: Vec<Document>, keys: Vec<Document>, checks: Vec<Document>| {
                named_errors(kind, None, indexes, keys, checks)
            };
            let key = || vec![key_of("fk_orders_customer_id", "customer_id")];
            let its_index = index_of("fk_orders_customer_id", &["customer_id"]);
            assert_eq!(
                made(vec![its_index.clone(), index_of("ix_orders_total", &["total"])], key(), vec![]),
                Vec::<String>::new(),
                "{kind:?} : the key and the index the server made for it"
            );
            let elsewhere = index_of("fk_orders_customer_id", &["total"]);
            assert_eq!(made(vec![elsewhere.clone()], key(), vec![]), ["foreignKeys[0].name"], "{kind:?}");
            let served = index_of("ix_customer_total", &["customer_id", "total"]);
            assert_eq!(made(vec![elsewhere.clone(), served], key(), vec![]), Vec::<String>::new(), "{kind:?}");
            // The primary key begins with the column of the key : it serves it.
            let on_the_id = vec![key_of("fk_orders_customer_id", "id")];
            assert_eq!(made(vec![elsewhere], on_the_id, vec![]), Vec::<String>::new(), "{kind:?}");
            // A check of a column and an index without a name are named after the column by MariaDB.
            assert_eq!(
                made(vec![index_of("status", &["status"])], vec![], vec![check_of("status")]),
                Vec::<String>::new()
            );
            let twice = vec![its_index, index_of("FK_orders_customer_id", &["total"])];
            assert_eq!(made(twice, vec![], vec![]), ["indexes[1].name"], "{kind:?}");
            let keys_twice = vec![key_of("fk_x", "customer_id"), key_of("fk_x", "total")];
            assert_eq!(made(vec![], keys_twice, vec![]), ["foreignKeys[1].name"], "{kind:?}");
        }
        // MySQL keeps the names of the keys and of the checks apart, MariaDB does not.
        let key_and_check = |kind: Kind| {
            let index = vec![index_of("ix_customer", &["customer_id"])];
            named_errors(kind, None, index, vec![key_of("both", "customer_id")], vec![check_of("both")])
        };
        assert_eq!(key_and_check(Kind::MySql), Vec::<String>::new());
        assert_eq!(key_and_check(Kind::MariaDb), ["checks[0].name"]);
    }

    /// PostgreSQL keeps the names of the indexes apart from the names of the constraints : an index named as a key or a
    /// check is taken. A primary key and a unique constraint are both a constraint and an index of their name.
    #[test]
    fn postgresql_keeps_the_names_of_indexes_and_constraints_apart() {
        let kind = Kind::PostgreSql;
        let key = || vec![key_of("fk_x", "customer_id")];
        let on = |columns: &[&str]| index_of("fk_x", columns);
        assert_eq!(named_errors(kind, None, vec![on(&["customer_id"])], key(), vec![]), Vec::<String>::new());
        assert_eq!(named_errors(kind, None, vec![on(&["total"])], key(), vec![]), Vec::<String>::new());
        let ck = vec![index_of("ck_x", &["total"])];
        assert_eq!(named_errors(kind, None, ck, vec![], vec![check_of("ck_x")]), Vec::<String>::new(), "{kind:?}");
        let mut unique = on(&["customer_id", "total"]);
        unique.insert("unique", true);
        assert_eq!(
            named_errors(kind, None, vec![unique.clone()], key(), vec![]),
            Vec::<String>::new(),
            "{kind:?} : a unique index is no constraint"
        );
        unique.insert("constraint", true);
        assert_eq!(named_errors(kind, None, vec![unique], key(), vec![]), ["foreignKeys[0].name"], "{kind:?}");
        assert_eq!(named_errors(kind, None, vec![], key(), vec![check_of("fk_x")]), ["checks[0].name"]);
        assert_eq!(named_errors(kind, Some("fk_x"), vec![on(&["total"])], vec![], vec![]), ["indexes[0].name"]);
        assert_eq!(named_errors(kind, Some("fk_x"), vec![], key(), vec![]), ["foreignKeys[0].name"], "{kind:?}");
        let collection = doc! { "name": "c", "indexes": [
            { "name": "x", "columns": [{ "name": "a" }] }, { "name": "x", "columns": [{ "name": "b" }] },
        ] };
        assert_eq!(errors(Kind::MongoDb, &collection), ["indexes[1].name"]);
    }

    /// SET NULL on a column which can not be NULL : MySQL and MariaDB refuse the key, PostgreSQL takes it (a table of its
    /// which has one opens without an error) and refuses then the change it makes.
    #[test]
    fn set_null_on_a_column_which_can_not_be_null_is_refused_where_the_database_refuses_it() {
        for kind in [Kind::MySql, Kind::MariaDb, Kind::PostgreSql] {
            let int = "INT";
            let design = doc! {
                "name": "orders",
                "columns": [{ "name": "id", "type": int, "primaryKey": true }, { "name": "customer_id", "type": int, "nullable": false }],
                "foreignKeys": [{ "columns": ["customer_id"], "refTable": "customers", "refColumns": ["id"], "onDelete": "SET NULL" }],
            };
            let issues = issues_of(kind, &design);
            if kind == Kind::PostgreSql {
                assert_eq!(paths(&issues), (vec![], vec!["foreignKeys[0].onDelete"]), "{kind:?}");
            } else {
                assert_eq!(paths(&issues), (vec!["foreignKeys[0].onDelete"], vec![]), "{kind:?}");
            }
        }
        let on_update = doc! {
            "name": "orders",
            "columns": [{ "name": "id", "type": "integer", "primaryKey": true }, { "name": "customer_id", "type": "integer", "nullable": false }],
            "foreignKeys": [{ "columns": ["customer_id"], "refTable": "customers", "refColumns": ["id"], "onUpdate": "SET NULL" }],
        };
        let issues = issues_of(Kind::PostgreSql, &on_update);
        assert_eq!(paths(&issues), (vec![], vec!["foreignKeys[0].onUpdate"]));
        assert!(issues[0].message.contains("change the key of a row"), "{issues:?}");
    }

    #[test]
    fn the_options_of_a_table_are_the_ones_of_its_database() {
        let with = |kind: Kind, options: Document| {
            errors(kind, &doc! { "name": "t", "columns": [{ "name": "a", "type": "INT" }], "options": options })
        };
        assert_eq!(
            with(Kind::MySql, doc! { "engine": "InnoDB", "charset": "utf8mb4", "collation": "utf8mb4_0900_ai_ci" }),
            Vec::<String>::new()
        );
        assert_eq!(with(Kind::MySql, doc! { "engine": "Inno DB" }), ["options.engine"]);
        assert_eq!(
            with(Kind::MySql, doc! { "unlogged": true, "tablespace": "x" }),
            ["options.unlogged", "options.tablespace"]
        );
        assert_eq!(
            with(Kind::PostgreSql, doc! { "engine": "InnoDB", "capped": true }),
            ["options.engine", "options.capped"]
        );
        let mongo = |options: Document, columns: Vec<Document>| {
            errors(Kind::MongoDb, &doc! { "name": "c", "columns": columns, "options": options })
        };
        assert_eq!(mongo(doc! { "capped": true, "size": 4096, "max": 100 }, vec![]), Vec::<String>::new());
        assert_eq!(mongo(doc! { "capped": true }, vec![]), ["options.size"]);
        assert_eq!(mongo(doc! { "size": 4096 }, vec![]), ["options.size"]);
        assert_eq!(mongo(doc! { "capped": true, "size": 1, "max": 0 }, vec![]), ["options.max"]);
        assert_eq!(mongo(doc! { "capped": true, "size": 9, "clustered": true }, vec![]), ["options.capped"]);
        assert_eq!(
            mongo(doc! { "validationLevel": "strict", "validationAction": "warn", "strict": true }, vec![]),
            Vec::<String>::new()
        );
        assert_eq!(
            mongo(doc! { "validationLevel": "hard", "validationAction": "stop" }, vec![]),
            ["options.validationLevel", "options.validationAction"]
        );
        let at = vec![doc! { "name": "at", "type": "date" }, doc! { "name": "n", "type": "int" }];
        assert_eq!(
            mongo(
                doc! { "timeField": "at", "metaField": "sensor", "granularity": "minutes", "expireAfterSeconds": 60 },
                at.clone()
            ),
            Vec::<String>::new()
        );
        assert_eq!(mongo(doc! { "timeField": "n" }, at.clone()), ["options.timeField"]);
        assert_eq!(
            mongo(doc! { "timeField": "at", "metaField": "at", "granularity": "days" }, at.clone()),
            ["options.granularity", "options.metaField"]
        );
        assert_eq!(mongo(doc! { "metaField": "sensor" }, at.clone()), ["options.timeField"]);
        assert_eq!(mongo(doc! { "timeField": "at", "clustered": true }, at), ["options.clustered"]);
        assert_eq!(mongo(doc! { "expireAfterSeconds": 60 }, vec![]), ["options.expireAfterSeconds"]);
        assert_eq!(mongo(doc! { "clustered": true, "expireAfterSeconds": 0 }, vec![]), ["options.expireAfterSeconds"]);
        assert_eq!(mongo(doc! { "locale": "fr", "strength": 2 }, vec![]), Vec::<String>::new());
        assert_eq!(mongo(doc! { "strength": 6 }, vec![]), ["options.strength", "options.locale"]);
        assert_eq!(mongo(doc! { "locale": "fr fr" }, vec![]), ["options.locale"]);
    }

    #[test]
    fn the_lists_of_kinds_of_index_and_of_actions_start_with_the_one_without_a_word() {
        for kind in Kind::ALL {
            assert!(!index_methods(kind).is_empty());
            if kind.is_sql() {
                assert_eq!(key_actions(kind)[0], "NO ACTION");
            }
        }
        assert!(key_actions(Kind::MongoDb).is_empty());
        assert!(is_word("utf8mb4_0900_ai_ci") && !is_word("") && !is_word("a-b"));
        assert!(ends_the_statement("a; b") && ends_the_statement("a -- b") && !ends_the_statement("a - -b"));
    }
}
