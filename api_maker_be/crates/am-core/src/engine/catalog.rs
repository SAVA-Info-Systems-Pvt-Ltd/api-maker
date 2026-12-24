//! What a database itself knows about its tables, and what it is told about their indexes ([`Catalog`]).
//!
//! **The fields of a table** (`getTableMeta`) : a database which is asked in SQL has a catalog. Each engine asks
//! its own, and puts the fields together with [`SqlField`], whose kinds of value come from the names of the
//! types ([`Types`]). A database of documents has none : some of its documents are read, and [`of_documents`]
//! says what they hold (`mongodb-schema`). A field is an object, as the Node.js backend hands it on
//! (`IMongoSchemaRes`) : the system API which gives table meta answers with it, and the text of a schema is
//! written from it.
//!
//! **The indexes of a table** : what a table has, and how one is made and removed. An index is asked for in
//! words every database understands ([`super::indexes`]); an engine says what its database calls an order and a
//! kind of index, writes the statement, and reads the list of the indexes a table has.

use std::collections::HashMap;

use am_value::js::value::is_truthy;
use am_value::json::array_index;
use am_value::json5::number_value;
use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;

use super::indexes::{Column, Index, Wanted};
use super::script::{Listener, Report, RunOptions, Statement};
use crate::app::App;
use crate::error::{Outcome, Thrown};
use crate::links;
use crate::request::AmData;

/// What a kind of database knows about its tables, and how their indexes are made. The instance is the one of
/// `am`; `database` and `table` are the names the database has for them.
///
/// What an engine does to a database (`make_index`, `remove_index`, `remove_indexes`, `remove_database`,
/// `run_statements`) is asked for by the names `create_index`, `drop_index`, `drop_indexes`, `drop_database` and
/// `run_script` : these tell what was changed.
pub trait Catalog: Send + Sync {
    /// A field for each column of a table, as this module describes them (`getTableMeta`). A table the database
    /// does not know has no fields.
    fn fields<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        table: &'a str,
    ) -> BoxFuture<'a, Outcome<Vec<Document>>>;

    /// The indexes of a table (`getIndexes`, in the form every database shares).
    fn indexes<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        table: &'a str,
    ) -> BoxFuture<'a, Outcome<Vec<Index>>>;

    /// Makes the index a request asks for ([`super::indexes::request`], `createIndexes`). Gives what the driver
    /// of the Node.js backend answers the statement with (the admin panel shows it).
    fn make_index<'a>(&'a self, app: &'a App, am: &'a AmData, request: &'a Document) -> BoxFuture<'a, Outcome<Bson>>;

    /// Removes the index of a table with this name (`dropIndexes`). Gives what the driver of the Node.js backend
    /// answers the statement with.
    fn remove_index<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        table: &'a str,
        name: &'a str,
    ) -> BoxFuture<'a, Outcome<Bson>>;

    /// Removes indexes of a table, one after the other (`dropIndexes` of the admin panel) : the answers of the
    /// driver, one per index. The first which can not be removed ends it.
    fn remove_indexes<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        table: &'a str,
        names: &'a [String],
    ) -> BoxFuture<'a, Outcome<Bson>> {
        Box::pin(async move {
            let mut answers = Vec::with_capacity(names.len());
            for name in names {
                answers.push(self.remove_index(app, am, database, table, name).await?);
            }
            Ok(Bson::Array(answers))
        })
    }

    /// The longest name an index can have.
    fn longest_index_name(&self) -> usize;

    /// Whether an index can hold the hash of a field, or its words (the orders `HASHED` and `TEXT`).
    fn indexes_words(&self) -> bool {
        false
    }

    /// Says in the words of this database how a field of an index is ordered. `order` is one of
    /// [`super::indexes::ORDERS`] this database knows; `field` is the field of the request.
    fn index_field(&self, order: &str, nulls_first: bool, field: &mut Document);

    /// Says in the words of this database what kind of index is asked for : whether it is unique, its kind and
    /// how it is kept.
    ///
    /// # Errors
    ///
    /// When the definition names a kind this database does not have, in words for the caller.
    fn index_kind(&self, wanted: &Wanted, request: &mut Document) -> Result<(), String>;

    /// Whether an index which is not unique can hold a part of the rows of its table (`where`) : not in the databases which
    /// keep the condition as a part of the key.
    fn keeps_part_of_the_rows(&self) -> bool {
        true
    }

    /// Why a plain index can not hold a column of this database, when it can not. The primary key is refused
    /// before this is asked.
    fn unindexable(&self, column: &Column) -> Option<String>;

    /// The databases of the server of `am` as the Node.js backend lists them (`getDatabasesWithStats`) : what
    /// MongoDB says of each (`dbStats`), the size the others give (`storageSize`), the name as `db`. The
    /// instance, its name and the id of each are the caller's to add.
    fn databases_with_stats<'a>(&'a self, app: &'a App, am: &'a AmData) -> BoxFuture<'a, Outcome<Vec<Document>>>;

    /// The names of the databases of the server of `am` (`getDatabasesWithStats`), in the order the Node.js
    /// backend lists them.
    fn databases<'a>(&'a self, app: &'a App, am: &'a AmData) -> BoxFuture<'a, Outcome<Vec<String>>> {
        Box::pin(async move {
            let found = self.databases_with_stats(app, am).await?;
            Ok(found
                .iter()
                .map(|stats| stats.get("db").map(am_value::js::value::to_text).unwrap_or_default())
                .collect())
        })
    }

    /// The tables of a database as the Node.js backend lists them (`getCollections`) : what MongoDB says of each
    /// collection, `{ name }` for the others, `schema.table` where the database keeps its tables in schemas.
    /// `am` names the database too, for a server whose connections are to one database.
    fn collections<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
    ) -> BoxFuture<'a, Outcome<Vec<Document>>>;

    /// The names of the tables of a database ([`Catalog::collections`]).
    fn tables<'a>(&'a self, app: &'a App, am: &'a AmData, database: &'a str) -> BoxFuture<'a, Outcome<Vec<String>>> {
        Box::pin(async move {
            let found = self.collections(app, am, database).await?;
            Ok(found
                .iter()
                .filter_map(|collection| {
                    collection.get("name").filter(|name| is_truthy(name)).map(am_value::js::value::to_text)
                })
                .collect())
        })
    }

    /// Whether the database says when its tables were made and last changed ([`Self::table_changes`]). One which does
    /// not answers nothing, without asking its server : what is known of its kind says so ([`super::Kind`]), and its
    /// driver is not loaded for it.
    fn tells_table_changes(&self) -> bool {
        false
    }

    /// When the tables of a database were made and last changed (`getTableChangeDetails`), of one table when it
    /// is named : `tableUpdateTime`, `tableCreateTime` (ISO texts or `null`), `database`, `collection`. Nothing
    /// for a database which does not say ([`Self::tells_table_changes`]).
    fn table_changes<'a>(
        &'a self,
        _app: &'a App,
        _am: &'a AmData,
        _database: &'a str,
        _table: Option<&'a str>,
    ) -> BoxFuture<'a, Outcome<Vec<Document>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    /// Removes a database (`dropDatabase`) : what the Node.js backend answers with, `true` when it is gone.
    fn remove_database<'a>(&'a self, app: &'a App, am: &'a AmData, database: &'a str) -> BoxFuture<'a, Outcome<Bson>>;

    /// Runs the statements of a script a person wrote, one after the other, on a connection of their own which
    /// works in `database` (the one the connection string names, when it is empty), and says what became of each
    /// ([`super::script`]). `listener` is told of each which ran.
    ///
    /// # Errors
    ///
    /// When no connection can be made, or the database can not be used : nothing ran then.
    fn run_statements<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        statements: &'a [Statement],
        options: RunOptions,
        listener: &'a dyn Listener,
    ) -> BoxFuture<'a, Outcome<Report>>;

    /// The cheap numbers of a table (`getTableStats`) : what the catalog of the database keeps, never a scan.
    fn stats<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        table: &'a str,
    ) -> BoxFuture<'a, Outcome<Stats>>;

    /// How many rows a table has, counted up to `limit` (`countRowsUpTo`) : whether it reaches a size, without
    /// reading past it.
    fn rows_up_to<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        table: &'a str,
        limit: u64,
    ) -> BoxFuture<'a, Outcome<f64>>;
}

impl dyn Catalog + '_ {
    /// [`Catalog::make_index`].
    ///
    /// # Errors
    ///
    /// What the driver of the Node.js backend throws for the statement.
    pub async fn create_index(&self, app: &App, am: &AmData, request: &Document) -> Outcome<Bson> {
        let made = self.make_index(app, am, request).await;
        links::indexes_changed(app, am, request.get_str("databaseNameEnv").unwrap_or_default()).await;
        made
    }

    /// [`Catalog::remove_index`].
    ///
    /// # Errors
    ///
    /// What the driver of the Node.js backend throws for the statement.
    pub async fn drop_index(&self, app: &App, am: &AmData, database: &str, table: &str, name: &str) -> Outcome<Bson> {
        let removed = self.remove_index(app, am, database, table, name).await;
        links::indexes_changed(app, am, database).await;
        removed
    }

    /// [`Catalog::remove_indexes`].
    ///
    /// # Errors
    ///
    /// What the driver of the Node.js backend throws for the first which can not be removed.
    pub async fn drop_indexes(
        &self,
        app: &App,
        am: &AmData,
        database: &str,
        table: &str,
        names: &[String],
    ) -> Outcome<Bson> {
        let removed = self.remove_indexes(app, am, database, table, names).await;
        links::indexes_changed(app, am, database).await;
        removed
    }

    /// [`Catalog::remove_database`]. What was kept of its tables is no answer any more.
    ///
    /// # Errors
    ///
    /// When the server can not be reached.
    pub async fn drop_database(&self, app: &App, am: &AmData, database: &str) -> Outcome<Bson> {
        let removed = self.remove_database(app, am, database).await;
        links::changed(app, am, Some(database)).await;
        removed
    }

    /// [`Catalog::run_statements`]. What was kept of the rows a statement changed is no answer any more once it ran.
    ///
    /// # Errors
    ///
    /// When no connection can be made, or the database can not be used : nothing ran then.
    pub async fn run_script(
        &self,
        app: &App,
        am: &AmData,
        database: &str,
        statements: &[Statement],
        options: RunOptions,
    ) -> Outcome<Report> {
        let listener = crate::instance::statements::Script::begins(app, am, database).await;
        self.run_statements(app, am, database, statements, options, &listener).await
    }
}

/// The keys of an object of JavaScript in the order `for … in` gives them : the keys which are indexes of an
/// array (`0` to `2^32 - 2`, written without a leading zero) first, from the smallest, then the others in the
/// order they were added. Names which repeat are kept once.
#[must_use]
pub fn in_key_order(names: Vec<String>) -> Vec<String> {
    let mut seen: Vec<String> = Vec::with_capacity(names.len());
    let mut known: crate::FastSet<String> = crate::FastSet::default();
    for name in names {
        if known.insert(name.clone()) {
            seen.push(name);
        }
    }
    let index = |name: &str| -> Option<u64> {
        if name.is_empty()
            || (name.len() > 1 && name.starts_with('0'))
            || !name.bytes().all(|byte| byte.is_ascii_digit())
        {
            return None;
        }
        name.parse::<u64>().ok().filter(|number| *number < 4_294_967_295)
    };
    let (mut indexes, others): (Vec<String>, Vec<String>) = seen.into_iter().partition(|name| index(name).is_some());
    indexes.sort_by_key(|name| index(name));
    indexes.extend(others);
    indexes
}

/// The cheap numbers of a table (`ITableStats`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stats {
    /// The rows, as the catalog estimates them.
    pub row_count_estimate: Option<f64>,
    /// The bytes of the rows.
    pub data_bytes: Option<f64>,
    /// The bytes of the indexes.
    pub index_bytes: Option<f64>,
    /// How many indexes the table has.
    pub index_count: Option<f64>,
}

impl Stats {
    /// The numbers as the panel is given them.
    #[must_use]
    pub fn to_document(&self) -> Document {
        let number = |value: Option<f64>| value.map_or(Bson::Null, number_value);
        let mut out = Document::new();
        out.insert("rowCountEstimate", number(self.row_count_estimate));
        out.insert("dataBytes", number(self.data_bytes));
        out.insert("indexBytes", number(self.index_bytes));
        out.insert("indexCount", number(self.index_count));
        out
    }
}

/// A number of a catalog (`statNumber`) : what JavaScript makes a number of, when it is a finite one.
#[must_use]
pub fn stat_number(value: Option<&Bson>) -> Option<f64> {
    let value = value.filter(|value| !matches!(value, Bson::Null | Bson::Undefined))?;
    let number = am_value::js::value::to_number(value);
    number.is_finite().then_some(number)
}

/// The limit of a bounded count : a whole number of rows, one at least (`boundedLimit`).
#[must_use]
pub fn bounded_limit(limit: u64) -> u64 {
    limit.max(1)
}

/// A name as a statement of the Node.js backend writes it : as it is when it is a plain name (letters, digits,
/// `_` and `$`, not starting with a digit), so a database folds and compares it the same way; else between the
/// quotes `quote` makes, so that no name can end the statement (the Node.js backend writes those as they are).
#[must_use]
pub fn plain_or(name: &str, quote: impl Fn(&str) -> String) -> String {
    let mut characters = name.chars();
    let plain = characters.next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_' || character == '$');
    if plain { name.to_owned() } else { quote(name) }
}

/// A date of a catalog as `toISOString()` writes it, `null` when there is none (`date?.toISOString() || null`).
#[must_use]
pub fn iso_or_null(value: Option<&Bson>) -> Bson {
    match value {
        Some(Bson::DateTime(date)) => {
            am_value::js::date::iso_string(date.timestamp_millis()).map_or(Bson::Null, Bson::String)
        }
        _ => Bson::Null,
    }
}

/// The sum lodash makes of values (`_.sumBy`) : what is `undefined` is left out, the others are added the way
/// JavaScript adds them (`null` counts as 0); nothing at all is `undefined`, one value is that value.
#[must_use]
pub fn sum_by<'a>(values: impl IntoIterator<Item = &'a Bson>) -> Bson {
    let mut sum: Option<Bson> = None;
    for value in values {
        if matches!(value, Bson::Undefined) {
            continue;
        }
        sum = Some(match sum {
            None => value.clone(),
            Some(previous) => {
                let number = |value: &Bson| match value {
                    Bson::Null => 0.0,
                    other => am_value::js::value::to_number(other),
                };
                number_value(number(&previous) + number(value))
            }
        });
    }
    sum.unwrap_or(Bson::Undefined)
}

/// The kinds of value a field holds (`EBsonType`).
pub mod kind {
    #![allow(missing_docs, reason = "the names say what they are")]
    pub const ARRAY: &str = "Array";
    pub const BOOLEAN: &str = "Boolean";
    pub const DATE: &str = "Date";
    pub const DOCUMENT: &str = "Document";
    pub const NULL: &str = "Null";
    pub const NUMBER: &str = "Number";
    pub const STRING: &str = "String";
    pub const UNDEFINED: &str = "Undefined";
}

/// What of a field is its own business : the system API which gives table meta leaves it out.
pub const NOT_ANSWERED: [&str; 8] =
    ["bsonType", "fields", "fieldsString", "types", "instance", "database", "collection", "table"];

/// The kind of value a column of this type holds (`getBsonTypeFromMysqlType`). A type nobody knows holds texts.
#[must_use]
pub fn kind_of_type(db_type: &str) -> &'static str {
    const DATES: [&str; 7] = [
        "date",
        "datetime",
        "timestamp",
        "timestamp with time zone",
        "timestamp without time zone",
        "time with time zone",
        "time without time zone",
    ];
    const NUMBERS: [&str; 15] = [
        "bigint",
        "bit",
        "decimal",
        "double",
        "float",
        "int",
        "mediumint",
        "smallint",
        "year",
        "tinyint",
        "money",
        "real",
        "double precision",
        "integer",
        "numeric",
    ];
    if DATES.contains(&db_type) {
        kind::DATE
    } else if db_type == "boolean" {
        kind::BOOLEAN
    } else if db_type == "anyarray" || db_type == "ARRAY" || is_vector(db_type) {
        kind::ARRAY
    } else if NUMBERS.contains(&db_type) {
        kind::NUMBER
    } else {
        kind::STRING
    }
}

/// Whether the length a catalog gives for a column of this type is a count of characters. It is not for bytes
/// (`BLOB`, `VARBINARY(16)`), JSON and intervals : it counts what a row keeps of them. What is given for such a column (a `Buffer`, a list, an object, a long text) is not
/// held to it : the database checks what it stores.
#[must_use]
pub fn counts_characters(db_type: &str) -> bool {
    let kind = db_type.trim().to_ascii_lowercase();
    let base = kind.split('(').next().unwrap_or_default().trim();
    let other = matches!(base, "binary" | "varbinary" | "tinyblob" | "blob" | "mediumblob" | "longblob" | "json")
        || base.starts_with("interval");
    !other
}

/// Whether a type is the one a database keeps JSON in (`json`, `jsonb`) : free data of a schema (`EType.json`).
#[must_use]
pub fn is_json(db_type: &str) -> bool {
    ["json", "jsonb"].iter().any(|name| db_type.trim().eq_ignore_ascii_case(name))
}

/// Whether a type is the one of vectors (`VECTOR` of MySQL 9, MariaDB 11.7) : a list of numbers.
fn is_vector(db_type: &str) -> bool {
    db_type.eq_ignore_ascii_case("vector")
}

/// The field of a column of an SQL table while it is put together. What is said about the column is kept in the
/// order it is said in, as the Node.js backend does : an answer lists it in that order.
#[derive(Debug)]
pub struct SqlField {
    field: Document,
}

impl SqlField {
    /// The field of a column named `name` whose type the database calls `db_type`.
    #[must_use]
    pub fn new(name: Bson, db_type: &Bson) -> Self {
        let type_name = db_type.as_str().unwrap_or_default();
        let kind = kind_of_type(type_name);
        let mut field = Document::new();
        field.insert("bsonType", kind);
        field.insert("type", kind);
        field.insert("name", name);
        field.insert("fields", Bson::Array(Vec::new()));
        field.insert("types", Bson::Array(Vec::new()));
        field.insert("isDBTypeSupportedByAM", true);
        field.insert("originalDBType", db_type.clone());
        let mut field = Self { field };
        if is_vector(type_name) {
            field.vector();
        }
        field
    }

    /// The column holds vectors : lists of numbers (a schema made of the field says `[EType.number]`).
    pub fn vector(&mut self) {
        self.field.insert("bsonType", kind::ARRAY);
        self.field.insert("type", kind::ARRAY);
        self.field.insert("types", vec![Bson::Document(doc! { "types": [{ "bsonType": kind::NUMBER }] })]);
    }

    /// Says something more of the column, after what was said.
    pub fn set(&mut self, name: &str, value: Bson) {
        self.field.insert(name, value);
    }

    /// Whether the column holds texts.
    #[must_use]
    pub fn is_text(&self) -> bool {
        self.field.get_str("type").ok() == Some(kind::STRING)
    }

    /// Whether the column holds texts whose length the catalog gives in characters ([`counts_characters`]) : a
    /// schema made of the field checks that length.
    #[must_use]
    pub fn holds_counted_texts(&self) -> bool {
        self.is_text() && counts_characters(self.field.get_str("originalDBType").unwrap_or_default())
    }

    /// The column is the primary key of its table, or a part of it.
    pub fn primary_key(&mut self) {
        self.field.insert("isPrimaryKey", true);
    }

    /// Whether [`SqlField::primary_key`] was said.
    #[must_use]
    pub fn is_primary_key(&self) -> bool {
        self.field.get("isPrimaryKey").is_some_and(is_truthy)
    }

    /// The column refers to a column of another table, in another database when one is given.
    pub fn refers_to(&mut self, database: Option<Bson>, table: Bson, column: Bson) {
        if let Some(database) = database {
            self.field.insert("database", database);
        }
        // `obj.table = obj.collection = name` : JavaScript sets the collection first.
        self.field.insert("collection", table.clone());
        self.field.insert("table", table);
        self.field.insert("column", column);
    }

    /// The database gives the column its values itself.
    pub fn auto_increment(&mut self) {
        self.field.insert("isAutoIncrementByDB", true);
    }

    /// Whether [`SqlField::auto_increment`] was said.
    #[must_use]
    pub fn is_auto_increment(&self) -> bool {
        self.field.get("isAutoIncrementByDB").is_some_and(is_truthy)
    }

    /// A row has to have a value for the column.
    pub fn required(&mut self) {
        self.validation("required", Bson::Boolean(true));
        self.field.insert("probability", 1);
    }

    /// A text of the column is this long at most.
    pub fn max_length(&mut self, length: Bson) {
        self.validation("maxLength", length);
    }

    /// The length the catalog gives for the column, whatever it holds (`-1` : as long as it likes).
    pub fn db_max_length(&mut self, length: Bson) {
        self.field.insert("dbMaxLength", length);
    }

    /// The field.
    #[must_use]
    pub fn done(self) -> Document {
        self.field
    }

    fn validation(&mut self, name: &str, value: Bson) {
        if !matches!(self.field.get("validations"), Some(Bson::Document(_))) {
            self.field.insert("validations", Document::new());
        }
        if let Some(Bson::Document(validations)) = self.field.get_mut("validations") {
            validations.insert(name, value);
        }
    }
}

/// A value of a row of a catalog, `undefined` when the row has no such column.
#[must_use]
pub fn value(row: &Bson, name: &str) -> Bson {
    row.as_document().and_then(|row| row.get(name)).cloned().unwrap_or(Bson::Undefined)
}

/// A text of a row of a catalog. Empty when it is no text.
#[must_use]
pub fn text<'a>(row: &'a Bson, name: &str) -> &'a str {
    row.as_document().and_then(|row| row.get_str(name).ok()).unwrap_or_default()
}

/// The rows of a catalog by the text they have under `name` : of two rows with one text the later one counts
/// (lodash `keyBy`).
#[must_use]
pub fn keyed_by<'a>(rows: &'a [Bson], name: &str) -> HashMap<&'a str, &'a Bson> {
    rows.iter().filter_map(|row| Some((row.as_document()?.get_str(name).ok()?, row))).collect()
}

/// What was thrown while a catalog was asked, as an error of JavaScript : it says where it comes from.
#[must_use]
pub fn as_error(thrown: Thrown) -> Thrown {
    match thrown {
        Thrown::Exception(mut exception) => {
            if exception.stack.is_none() {
                exception.stack = Some(format!("Error: {}", exception.message));
            }
            Thrown::Exception(exception)
        }
        other => other,
    }
}

/// What a field of a table of documents says about the values found under its name, while the documents are
/// read.
#[derive(Debug, Default)]
struct Seen {
    name: String,
    path: Vec<String>,
    count: u32,
    kinds: Vec<SeenKind>,
}

/// The values of one kind found at a place.
#[derive(Debug, Default)]
struct SeenKind {
    name: &'static str,
    path: Vec<String>,
    count: u32,
    /// Of lists : the kinds of their items, and how long each list was.
    items: Vec<SeenKind>,
    lengths: Vec<usize>,
    /// Of objects : their fields.
    fields: SeenFields,
}

/// Fields in the order they were first seen in.
#[derive(Debug, Default)]
struct SeenFields {
    fields: Vec<Seen>,
    places: HashMap<String, usize>,
}

impl SeenFields {
    fn add(&mut self, name: &str, path: &[String], value: &Bson) {
        let place = match self.places.get(name) {
            Some(place) => *place,
            None => {
                self.places.insert(name.to_owned(), self.fields.len());
                self.fields.push(Seen { name: name.to_owned(), path: path.to_vec(), ..Seen::default() });
                self.fields.len() - 1
            }
        };
        let field = &mut self.fields[place];
        field.count += 1;
        add_kind(&mut field.kinds, path, value);
    }
}

/// The name `mongodb-schema` has for the kind of a value, as the driver of the Node.js backend hands the value
/// over : numbers of every size are numbers, as long as a number of JavaScript holds them.
fn kind_of(value: &Bson) -> &'static str {
    const SAFE: std::ops::RangeInclusive<i64> = -9_007_199_254_740_991..=9_007_199_254_740_991;
    match value {
        Bson::Double(_) | Bson::Int32(_) => kind::NUMBER,
        Bson::Int64(number) => {
            if SAFE.contains(number) {
                kind::NUMBER
            } else {
                "Long"
            }
        }
        Bson::String(_) | Bson::Symbol(_) => kind::STRING,
        Bson::Array(_) => kind::ARRAY,
        Bson::Document(_) => kind::DOCUMENT,
        Bson::Boolean(_) => kind::BOOLEAN,
        Bson::Null => kind::NULL,
        Bson::Undefined => kind::UNDEFINED,
        Bson::RegularExpression(_) => "RegExp",
        Bson::JavaScriptCode(_) => "Code",
        Bson::JavaScriptCodeWithScope(_) => "CodeWScope",
        Bson::Timestamp(_) => "Timestamp",
        Bson::Binary(_) => "Binary",
        Bson::ObjectId(_) => "ObjectId",
        Bson::DateTime(_) => kind::DATE,
        Bson::Decimal128(_) => "Decimal128",
        Bson::MaxKey => "MaxKey",
        Bson::MinKey => "MinKey",
        Bson::DbPointer(_) => "DBRef",
    }
}

/// The entries of an object in the order JavaScript lists them : the keys which are positions of a list first,
/// in ascending order, then the others as they are.
fn entries(object: &Document) -> Vec<(&String, &Bson)> {
    let mut entries: Vec<(&String, &Bson)> = object.iter().collect();
    if entries.iter().any(|(key, _)| array_index(key).is_some()) {
        entries.sort_by_key(|(key, _)| array_index(key).map_or((1, 0), |index| (0, index)));
    }
    entries
}

fn add_kind(kinds: &mut Vec<SeenKind>, path: &[String], value: &Bson) {
    let name = kind_of(value);
    let place = kinds.iter().position(|kind| kind.name == name).unwrap_or_else(|| {
        kinds.push(SeenKind { name, path: path.to_vec(), ..SeenKind::default() });
        kinds.len() - 1
    });
    let kind = &mut kinds[place];
    kind.count += 1;
    match value {
        Bson::Array(items) => {
            kind.lengths.push(items.len());
            for item in items {
                add_kind(&mut kind.items, path, item);
            }
        }
        Bson::Document(object) => {
            for (name, value) in entries(object) {
                let mut below = path.to_vec();
                below.push(name.clone());
                kind.fields.add(name, &below, value);
            }
        }
        _ => {}
    }
}

/// What documents hold : a field for each name found at their top, `_id` first and the others by their names
/// in small letters, each with the kinds of its values (`parseSchema` of `mongodb-schema`, which keeps no
/// values the way API Maker calls it).
#[must_use]
pub fn of_documents(documents: &[Document]) -> Vec<Document> {
    let mut fields = SeenFields::default();
    for document in documents {
        for (name, value) in entries(document) {
            fields.add(name, std::slice::from_ref(name), value);
        }
    }
    fields_of(fields, documents.len())
}

fn ratio(count: u32, of: usize) -> Bson {
    #[expect(clippy::cast_precision_loss, reason = "a count of documents")]
    let of = of as f64;
    number_value(f64::from(count) / of)
}

fn path_of(path: Vec<String>) -> Bson {
    Bson::Array(path.into_iter().map(Bson::String).collect())
}

fn fields_of(fields: SeenFields, parents: usize) -> Vec<Document> {
    let mut found: Vec<Document> = fields.fields.into_iter().map(|field| field_of(field, parents)).collect();
    // `_id` first, the others by their names in small letters. Names which only differ by their letters being
    // small or big stay in the order they were found in.
    found.sort_by(|left, right| {
        let (left, right) = (left.get_str("name").unwrap_or_default(), right.get_str("name").unwrap_or_default());
        match (left == "_id", right == "_id") {
            (true, _) => std::cmp::Ordering::Less,
            (_, true) => std::cmp::Ordering::Greater,
            _ => left.to_lowercase().encode_utf16().cmp(right.to_lowercase().encode_utf16()),
        }
    });
    found
}

fn field_of(field: Seen, parents: usize) -> Document {
    let mut kinds = kinds_of(field.kinds, parents);
    let present = usize::try_from(field.count).unwrap_or(usize::MAX);
    let missing = parents.saturating_sub(present);
    if missing > 0 {
        let mut undefined = Document::new();
        undefined.insert("name", kind::UNDEFINED);
        undefined.insert("bsonType", kind::UNDEFINED);
        undefined.insert("unique", i32::from(missing <= 1));
        undefined.insert("hasDuplicates", missing > 1);
        undefined.insert("path", path_of(field.path.clone()));
        undefined.insert("count", number_of(missing));
        undefined.insert("probability", ratio(u32::try_from(missing).unwrap_or(u32::MAX), parents));
        kinds.push(undefined);
    }
    let names: Vec<Bson> = kinds.iter().filter_map(|kind| kind.get("name").cloned()).collect();
    let duplicates = kinds.iter().any(|kind| kind.get("hasDuplicates").is_some_and(is_truthy));
    let mut found = Document::new();
    found.insert("name", field.name);
    found.insert("path", path_of(field.path));
    found.insert("count", number_of(present));
    found.insert(
        "type",
        if names.len() == 1 { names.into_iter().next().unwrap_or(Bson::Null) } else { Bson::Array(names) },
    );
    found.insert("probability", ratio(field.count, parents));
    found.insert("hasDuplicates", duplicates);
    found.insert("types", Bson::Array(kinds.into_iter().map(Bson::Document).collect()));
    found
}

fn number_of(count: usize) -> Bson {
    #[expect(clippy::cast_precision_loss, reason = "a count of documents")]
    let count = count as f64;
    number_value(count)
}

/// The kinds found at a place, the most frequent first.
fn kinds_of(kinds: Vec<SeenKind>, parents: usize) -> Vec<Document> {
    let mut found: Vec<(u32, Document)> = kinds
        .into_iter()
        .map(|kind| {
            let is_null = kind.name == kind::NULL;
            let mut of = Document::new();
            of.insert("name", kind.name);
            of.insert("path", path_of(kind.path));
            of.insert("count", number_of(usize::try_from(kind.count).unwrap_or(usize::MAX)));
            of.insert("probability", ratio(kind.count, parents));
            // No values are kept : only of `null` it is known how many different ones there are.
            of.insert("unique", if is_null { Bson::Int32(i32::from(kind.count != 0)) } else { Bson::Undefined });
            of.insert("hasDuplicates", if is_null { Bson::Boolean(kind.count > 0) } else { Bson::Undefined });
            of.insert("values", Bson::Undefined);
            of.insert("bsonType", kind.name);
            if kind.name == kind::ARRAY {
                let total: u32 = kind.items.iter().map(|item| item.count).sum();
                let total_of = usize::try_from(total).unwrap_or(usize::MAX);
                let items = kinds_of(kind.items, total_of);
                of.insert("types", Bson::Array(items.into_iter().map(Bson::Document).collect()));
                of.insert("totalCount", number_of(total_of));
                #[expect(clippy::cast_precision_loss, reason = "a count of lists")]
                let lists = kind.lengths.len() as f64;
                of.insert("lengths", Bson::Array(kind.lengths.into_iter().map(number_of).collect()));
                of.insert("averageLength", number_value(f64::from(total) / lists));
            }
            if kind.name == kind::DOCUMENT {
                let below = usize::try_from(kind.count).unwrap_or(usize::MAX);
                let fields = fields_of(kind.fields, below);
                of.insert("fields", Bson::Array(fields.into_iter().map(Bson::Document).collect()));
            }
            (kind.count, of)
        })
        .collect();
    // By how often : the kinds of one place are counted against the same number, so the count orders them.
    found.sort_by_key(|(count, _)| std::cmp::Reverse(*count));
    found.into_iter().map(|(_, kind)| kind).collect()
}

#[cfg(test)]
mod tests {
    use bson::{bson, doc};

    use super::*;

    #[test]
    fn keys_of_an_object_come_as_for_in_gives_them() {
        let names = ["shop", "10", "2", "shop", "a", "01", "4294967295"].map(str::to_owned).to_vec();
        assert_eq!(in_key_order(names), ["2", "10", "shop", "a", "01", "4294967295"]);
    }

    #[test]
    fn the_name_of_a_type_says_what_a_column_holds() {
        for (db_type, kind) in [
            ("int", kind::NUMBER),
            ("bigint", kind::NUMBER),
            ("decimal", kind::NUMBER),
            ("double precision", kind::NUMBER),
            ("datetime", kind::DATE),
            ("timestamp without time zone", kind::DATE),
            ("boolean", kind::BOOLEAN),
            ("ARRAY", kind::ARRAY),
            ("varchar", kind::STRING),
            ("jsonb", kind::STRING),
            ("time", kind::STRING),
            ("interval", kind::STRING),
            ("something new", kind::STRING),
            ("", kind::STRING),
        ] {
            assert_eq!(kind_of_type(db_type), kind, "{db_type}");
        }
        // Vectors are lists of numbers.
        for db_type in ["vector", "VECTOR"] {
            assert_eq!(kind_of_type(db_type), kind::ARRAY, "{db_type}");
        }
    }

    #[test]
    fn only_the_length_of_a_text_counts_characters() {
        for db_type in ["varchar", "char", "longtext", "character varying", "VARCHAR(20)"] {
            assert!(counts_characters(db_type), "{db_type}");
        }
        for db_type in
            ["binary", "varbinary", "blob", "LONGBLOB", "BLOB", "json", "JSON", "interval", "interval day to second"]
        {
            assert!(!counts_characters(db_type), "{db_type}");
        }
        let bytes = SqlField::new(bson!("photo"), &bson!("varbinary"));
        assert!(bytes.is_text() && !bytes.holds_counted_texts());
        assert!(SqlField::new(bson!("name"), &bson!("varchar")).holds_counted_texts());
        assert!(!SqlField::new(bson!("n"), &bson!("int")).holds_counted_texts());
    }

    #[test]
    fn a_field_of_a_column_lists_what_was_said_in_the_order_it_was_said() {
        let mut field = SqlField::new(bson!("first_name"), &bson!("varchar"));
        assert!(field.is_text());
        field.required();
        field.max_length(bson!(45));
        field.db_max_length(bson!(45));
        assert_eq!(
            field.done(),
            doc! {
                "bsonType": "String", "type": "String", "name": "first_name", "fields": [], "types": [],
                "isDBTypeSupportedByAM": true, "originalDBType": "varchar",
                "validations": { "required": true, "maxLength": 45 }, "probability": 1, "dbMaxLength": 45,
            }
        );

        let mut key = SqlField::new(bson!("id"), &bson!("int"));
        key.primary_key();
        key.auto_increment();
        assert!(key.is_primary_key() && key.is_auto_increment() && !key.is_text());
        let key = key.done();
        assert_eq!(
            key.keys().skip(5).collect::<Vec<_>>(),
            ["isDBTypeSupportedByAM", "originalDBType", "isPrimaryKey", "isAutoIncrementByDB"]
        );

        let vector = SqlField::new(bson!("embedding"), &bson!("vector")).done();
        assert_eq!(
            vector,
            doc! {
                "bsonType": "Array", "type": "Array", "name": "embedding", "fields": [],
                "types": [{ "types": [{ "bsonType": "Number" }] }], "isDBTypeSupportedByAM": true,
                "originalDBType": "vector",
            }
        );

        let mut other = SqlField::new(bson!("shop"), &bson!("point"));
        other.refers_to(Some(bson!("stock")), bson!("shops"), bson!("id"));
        other.max_length(bson!(10));
        assert_eq!(
            other.done(),
            doc! {
                "bsonType": "String", "type": "String", "name": "shop", "fields": [], "types": [],
                "isDBTypeSupportedByAM": true, "originalDBType": "point",
                "database": "stock", "collection": "shops", "table": "shops", "column": "id",
                "validations": { "maxLength": 10 },
            }
        );
    }

    #[test]
    fn rows_of_a_catalog_are_found_by_a_text_and_the_later_one_counts() {
        let rows = vec![
            bson!({ "COLUMN_NAME": "a", "n": 1 }),
            bson!({ "COLUMN_NAME": "b" }),
            bson!({ "COLUMN_NAME": "a", "n": 2 }),
            bson!({ "n": 3 }),
        ];
        let keyed = keyed_by(&rows, "COLUMN_NAME");
        assert_eq!(keyed.len(), 2);
        assert_eq!(value(keyed["a"], "n"), bson!(2));
        assert_eq!(value(keyed["b"], "n"), Bson::Undefined);
        assert_eq!(text(&rows[0], "COLUMN_NAME"), "a");
        assert_eq!(text(&rows[3], "COLUMN_NAME"), "");
    }

    /// A name is written as it is only when it is one word of letters, digits, `_` and `$` : whatever else it
    /// holds, it stands between the quotes of its database.
    #[test]
    fn a_name_is_written_without_quotes_only_when_it_is_one_plain_word() {
        let quote = |name: &str| format!("\"{}\"", name.replace('"', "\"\""));
        assert_eq!(plain_or("shop_2$", quote), "shop_2$");
        assert_eq!(plain_or("_shop", quote), "_shop");
        for name in ["", "2shop", "my shop", "shop;", "shop--", "a.b", "a\"b", "$shop", "shöp", "shop\n"] {
            assert_eq!(plain_or(name, quote), quote(name), "{name:?}");
        }
    }

    proptest::proptest! {
        #![proptest_config(crate::engine::quotes::cases())]

        /// A name by chance is one plain word of the statement it is written into, or stands between quotes.
        #[test]
        fn a_name_by_chance_is_one_plain_word_or_stands_between_quotes(name in crate::engine::quotes::name()) {
            use crate::engine::quotes::{self, POSTGRESQL};

            let quote = |name: &str| format!("\"{}\"", name.replace('"', "\"\""));
            let made = format!("create database {}", plain_or(&name, quote));
            let Some(read) = quotes::read(&made, POSTGRESQL) else { panic!("a quote is left open : {made}") };
            if read.quoted.is_empty() {
                assert_eq!(read.sql, ["create", "database", name.as_str()], "{made}");
                assert!(name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'));
            } else {
                assert_eq!(read.sql, ["create", "database", "\""], "{made}");
                assert_eq!(read.quoted, [name], "{made}");
            }
        }
    }

    /// What the system API answers of a field : everything but its own business.
    fn answered(mut field: Document) -> Document {
        for name in NOT_ANSWERED {
            field.remove(name);
        }
        field
    }

    #[test]
    fn documents_say_what_their_fields_hold() {
        let id = bson::oid::ObjectId::new;
        let documents = vec![
            doc! { "_id": id(), "name": "a", "Zip": 1, "tags": ["x", 1], "at": bson::DateTime::from_millis(0) },
            doc! { "_id": id(), "name": Bson::Null, "Zip": 2.5, "apple": true },
            doc! { "_id": id(), "name": "c", "Zip": "none", "tags": [], "apple": false },
            doc! { "_id": id(), "name": Bson::Null, "Zip": 4_i64 },
        ];
        let fields: Vec<Document> = of_documents(&documents).into_iter().map(answered).collect();
        assert_eq!(
            fields,
            vec![
                doc! { "name": "_id", "path": ["_id"], "count": 4, "type": "ObjectId", "probability": 1, "hasDuplicates": false },
                doc! { "name": "apple", "path": ["apple"], "count": 2, "type": ["Boolean", "Undefined"], "probability": 0.5, "hasDuplicates": true },
                doc! { "name": "at", "path": ["at"], "count": 1, "type": ["Date", "Undefined"], "probability": 0.25, "hasDuplicates": true },
                doc! { "name": "name", "path": ["name"], "count": 4, "type": ["String", "Null"], "probability": 1, "hasDuplicates": true },
                doc! { "name": "tags", "path": ["tags"], "count": 2, "type": ["Array", "Undefined"], "probability": 0.5, "hasDuplicates": true },
                doc! { "name": "Zip", "path": ["Zip"], "count": 4, "type": ["Number", "String"], "probability": 1, "hasDuplicates": false },
            ]
        );
    }

    #[test]
    fn the_kinds_of_a_field_know_what_is_below_them() {
        let documents = vec![
            doc! { "a": { "x": 1, "y": [{ "z": "t" }, { "z": 5 }, 7] } },
            doc! { "a": { "x": Bson::Null } },
            doc! { "a": [1, 2] },
        ];
        let fields = of_documents(&documents);
        assert_eq!(fields.len(), 1);
        let kinds = fields[0].get_array("types").expect("kinds");
        // Two objects and one list : the object first.
        assert_eq!(fields[0].get("type"), Some(&bson!(["Document", "Array"])));
        let object = kinds[0].as_document().expect("an object");
        assert_eq!(object.get_str("bsonType").ok(), Some("Document"));
        assert_eq!(object.get("unique"), Some(&Bson::Undefined));
        let below = object.get_array("fields").expect("fields");
        let x = below[0].as_document().expect("x");
        assert_eq!(x.get("type"), Some(&bson!(["Number", "Null"])));
        assert_eq!(x.get("path"), Some(&bson!(["a", "x"])));
        assert_eq!(x.get("hasDuplicates"), Some(&bson!(true)));
        let y = below[1].as_document().expect("y");
        assert_eq!(y.get("type"), Some(&bson!(["Array", "Undefined"])));
        assert_eq!(y.get("probability"), Some(&bson!(0.5)));
        let list = y.get_array("types").expect("kinds")[0].as_document().expect("a list");
        assert_eq!(list.get("totalCount"), Some(&bson!(3)));
        assert_eq!(list.get("lengths"), Some(&bson!([3])));
        assert_eq!(list.get("averageLength"), Some(&bson!(3)));
        let items = list.get_array("types").expect("kinds of items");
        assert_eq!(items[0].as_document().and_then(|item| item.get_str("name").ok()), Some("Document"));
        assert_eq!(items[1].as_document().and_then(|item| item.get_str("name").ok()), Some("Number"));
        // The list of the third document.
        let list = kinds[1].as_document().expect("a list");
        assert_eq!(list.get("averageLength"), Some(&bson!(2)));
        assert_eq!(list.get("path"), Some(&bson!(["a"])));
    }

    #[test]
    fn numbers_of_every_size_are_numbers_while_javascript_holds_them() {
        assert_eq!(kind_of(&bson!(1)), "Number");
        assert_eq!(kind_of(&bson!(1.5)), "Number");
        assert_eq!(kind_of(&Bson::Int64(9_007_199_254_740_991)), "Number");
        assert_eq!(kind_of(&Bson::Int64(9_007_199_254_740_992)), "Long");
        assert_eq!(kind_of(&Bson::Undefined), "Undefined");
        assert_eq!(kind_of(&Bson::Symbol("s".to_owned())), "String");
    }

    #[test]
    fn no_documents_have_no_fields() {
        assert!(of_documents(&[]).is_empty());
    }
}
