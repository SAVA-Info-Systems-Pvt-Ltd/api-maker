//! The rows of a request, as the schema of their table wants them (`ConvertObjectToSchema` for `SAVE` and
//! `UPDATE`).
//!
//! Before a row is written, every value gets the type of its column, the conversions of the column are applied
//! (`trim`, `toUpperCase`, ...), missing values get their defaults and the ids API Maker makes itself, and the
//! validations of the column are checked. What is wrong is collected and answered together.
//!
//! What it does to a value is what the Node.js backend does, oddities included : the order of the checks is the
//! order of the errors of an answer, and what a column ends up holding is what is stored.
//!
//! A schema can have functions for a column (`validatorFun`, `conversionFun`, `defaultFun`). They are code of the
//! account, which the conversion does not run itself : it says which function it needs called with what
//! ([`Functions`]). Such a function is handed the whole row and may change it, so the conversion reaches every
//! value from the row itself, by the place it is at.

use std::borrow::Cow;
use std::collections::VecDeque;
use std::sync::LazyLock;

use am_crypto::passphrase::{self, Cipher};
use am_value::js::number::is_js_white_space;
use am_value::js::object;
use am_value::js::value::{as_number, get_in, is_empty, is_truthy, strict_equals, to_text, type_of};
use am_value::json5::number_value;
use am_value::moment;
use bson::{Bson, Document, doc, oid::ObjectId};
use futures_util::future::BoxFuture;

use super::flat::is_operator;
use super::path::values_at;
use super::to_schema::{Table, lodash_to_string, to_boolean, to_number};
use crate::consts::status;
use crate::error::{Outcome, ResponseError, Thrown};
use crate::messages::message;

/// What the rows are for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// New rows : every column which must have a value is checked, defaults are set.
    Save,
    /// Columns of rows which are there : only what is given is checked.
    Update,
}

/// What runs the functions a schema has for its columns. They are code of the account : who runs that code
/// calls them, where it runs.
pub trait Functions: Send + Sync {
    /// Calls a function of a schema.
    ///
    /// # Errors
    ///
    /// When the function could not be called at all. What the function throws is no error here
    /// ([`Called::Threw`]).
    fn call<'a>(&'a self, call: Call<'a>) -> BoxFuture<'a, Outcome<Called>>;
}

/// The secret of the account a request is for, as the conversion of a column which is encrypted or hashed
/// needs it : the algorithms and the passphrases are named in its keys.
#[derive(Debug, Clone, Copy)]
pub enum Secret<'a> {
    /// The account has no secret.
    Missing,
    /// The keys of its secret. Nothing when they could not be read.
    Keys(Option<&'a Document>),
}

impl<'a> Secret<'a> {
    /// The secret of a request, from what was read of its keys : nothing was read for an account without a
    /// secret.
    #[must_use]
    pub fn of(read: Option<&'a Outcome<std::sync::Arc<Result<Document, String>>>>) -> Self {
        match read {
            None => Self::Missing,
            Some(read) => Self::Keys(read.as_ref().ok().and_then(|keys| keys.as_ref().as_ref().ok())),
        }
    }
}

/// What the conversion of rows is given besides the rows. Without one of them, a row which needs it needs what
/// is not done here ([`Thrown::NotDone`]).
#[derive(Clone, Copy, Default)]
pub struct With<'a> {
    /// What calls the functions the schema has for its columns.
    pub functions: Option<&'a dyn Functions>,
    /// The secret of the account, for the columns which are stored encrypted or hashed.
    pub secret: Option<Secret<'a>>,
    /// The columns of the table, of SQL, which hold JSON values : a list given to one whose schema says it holds
    /// one value is written as its JSON text, as an object is, where it is refused for other columns.
    pub json: &'a [String],
}

/// Functions whose calls can wait for each other and be made together : the rows of a request are converted
/// side by side then ([`rows_side_by_side`]), and what they ask for at the same time is asked at once.
pub trait Together: Functions {
    /// Whether calls wait to be made.
    fn has_waiting(&self) -> bool;

    /// Makes the calls which wait, in the order they were asked for, and gives each its answer.
    fn make(&self) -> BoxFuture<'_, ()>;

    /// The same functions, for a conversion.
    fn as_functions(&self) -> &dyn Functions;
}

/// A call of a function of a schema.
#[derive(Debug, Clone, Copy)]
pub struct Call<'a> {
    /// The function as the schema has it : its text, and the hash of that (`IFunctionJSON`).
    pub function: &'a Bson,
    /// What the function is for.
    pub kind: Kind,
    /// The value the function is called with, before the row. A function which makes a default takes the row
    /// only.
    pub value: Option<&'a Bson>,
    /// The row the value belongs to, as it is at that moment.
    pub row: &'a Bson,
}

/// What a function of a schema is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Says whether a value is valid (`validatorFun`).
    Validator,
    /// Makes what is stored of a value (`conversionFun`).
    Conversion,
    /// Makes what is stored for a column the row has no value for (`conversionFun`, called with nothing).
    ConversionOfNothing,
    /// Makes the default of a column (`defaultFun`).
    Default,
}

impl Kind {
    /// The name the function runs under : the one its stack traces have.
    #[must_use]
    pub const fn file(self) -> &'static str {
        match self {
            Self::Validator => "ValidationMain.ts",
            Self::Conversion | Self::ConversionOfNothing | Self::Default => "ConversionMain.ts",
        }
    }

    /// The name the Node.js backend calls the function by. What a schema has in place of a function is no
    /// function, and the error of calling it names it this way.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Validator => "validatorFunc",
            Self::Conversion => "conversionFunc",
            Self::ConversionOfNothing => "conversionFun",
            Self::Default => "defaultFun",
        }
    }
}

/// What a call of a function of a schema gave.
#[derive(Debug, Clone, PartialEq)]
pub enum Called {
    /// What the function returned, and what it did to the row it was handed.
    Returned {
        /// What it returned.
        output: Bson,
        /// The columns of the row it changed or added, as they are now.
        changed: Document,
        /// The columns of the row it removed.
        removed: Vec<String>,
    },
    /// The function threw : the message of what it threw (`e.message`), whatever that is.
    Threw(Bson),
}

/// The column of a table which says which version of a row somebody read (`isConcurrencyControlField` of a column
/// of its schema, kept as `calculated.concurrencyControlField`) : an update by id is only taken from who read the
/// row as it is now.
#[must_use]
pub fn version_column(schema: &Document) -> Option<&str> {
    schema
        .get_document("calculated")
        .ok()
        .and_then(|calculated| calculated.get_str("concurrencyControlField").ok())
        .filter(|column| !column.is_empty())
}

/// Whether the rows of a request for a table with this schema can be converted side by side
/// ([`rows_side_by_side`]) : the schema has functions for its columns, whose calls are made together then, and
/// nothing the conversion of a row asks its table for before the next row has its turn (a value which has to be
/// unique, a number API Maker counts).
#[must_use]
pub fn side_by_side(schema: &Document) -> bool {
    let (mut functions, mut table) = (false, false);
    if let Some(properties) = schema.get("properties") {
        asked_in(properties, &mut functions, &mut table);
    }
    functions && !table
}

/// Whether a schema has functions for its columns (`validatorFun`, `conversionFun`, `defaultFun`) : its account needs
/// a sandbox of JavaScript to call them ([`crate::functions`]).
#[must_use]
pub fn has_functions(schema: &Document) -> bool {
    let (mut functions, mut table) = (false, false);
    if let Some(properties) = schema.get("properties") {
        asked_in(properties, &mut functions, &mut table);
    }
    functions
}

/// Whether a write asks a table with this schema which values it has already : a column whose values have to be unique, or
/// several columns together (`schema.validations`).
#[must_use]
pub fn has_unique(schema: &Document) -> bool {
    let (mut functions, mut table) = (false, false);
    if let Some(properties) = schema.get("properties") {
        asked_in(properties, &mut functions, &mut table);
    }
    table || schema.get_array("validations").is_ok_and(|validations| !validations.is_empty())
}

/// Whether the columns below a part of a schema have functions, and whether they ask their table for something.
fn asked_in(node: &Bson, functions: &mut bool, table: &mut bool) {
    match node {
        Bson::Array(items) => {
            for item in items {
                asked_in(item, functions, table);
            }
        }
        Bson::Document(property) if property.get("__type").is_some_and(is_truthy) => {
            let has = |holder: Option<&Bson>, name: &str| {
                holder
                    .and_then(Bson::as_document)
                    .and_then(|holder| holder.get(name))
                    .is_some_and(|value| !is_blank(value))
            };
            let (validations, conversions) = (property.get("validations"), property.get("conversions"));
            let defaults = conversions.and_then(Bson::as_document).and_then(|conversions| conversions.get("defaults"));
            if has(validations, "validatorFun") || has(conversions, "conversionFun") || has(defaults, "defaultFun") {
                *functions = true;
            }
            if has(validations, "unique") || property.get("isAutoIncrementByAM").is_some_and(is_truthy) {
                *table = true;
            }
        }
        Bson::Document(nested) => {
            for value in nested.values() {
                asked_in(value, functions, table);
            }
        }
        _ => {}
    }
}

/// Whether one of these rows may hold a row of another table in place of its id, for a column which refers to
/// that table : such a row is saved there before the row it came with is checked, row after row.
#[must_use]
pub fn hold_rows(schema: &Document, rows: &[Bson]) -> bool {
    let mut references = Vec::new();
    if let Some(properties) = schema.get("properties") {
        references_in(properties, &mut Vec::new(), &mut references);
    }
    references.iter().any(|way| rows.iter().any(|row| object_at(row, way)))
}

/// The columns below a part of a schema which refer to rows of other tables, each by the names on the way to
/// it.
fn references_in(node: &Bson, way: &mut Vec<String>, found: &mut Vec<Vec<String>>) {
    match node {
        Bson::Array(items) => {
            if let Some(first) = items.first() {
                references_in(first, way, found);
            }
        }
        Bson::Document(property) if property.get("__type").is_some_and(is_truthy) => {
            if property.get("table").is_some_and(is_truthy) || property.get("collection").is_some_and(is_truthy) {
                found.push(way.clone());
            }
        }
        Bson::Document(nested) => {
            for (key, value) in nested {
                way.push(key.clone());
                references_in(value, way, found);
                way.pop();
            }
        }
        _ => {}
    }
}

/// Whether there is an object at the end of a way through a row. A list on the way stands for its items.
fn object_at(value: &Bson, way: &[String]) -> bool {
    match value {
        Bson::Array(items) => items.iter().any(|item| object_at(item, way)),
        Bson::Document(object) => match way.split_first() {
            Some((key, rest)) => object.get(key).is_some_and(|value| object_at(value, rest)),
            None => true,
        },
        // An id is no row. Anything else which is an object may be taken for one.
        Bson::Null | Bson::ObjectId(_) => false,
        other => way.is_empty() && is_object(other),
    }
}

/// How many rows are converted side by side at most : what is wrong with one row is answered before the next
/// one is looked at, so the rows which follow a row which is refused were converted for nothing.
const SIDE_BY_SIDE: usize = 128;

/// Converts and checks the rows of a request side by side, for a table whose schema allows it
/// ([`side_by_side`]). Each row is converted as [`rows`] converts it, one step after the other; the functions
/// the rows ask for at the same time are called together, in the order of the rows.
///
/// What is wrong with the first row which is refused is the answer, as when the rows are converted one after
/// the other. The functions of the rows next to it were called all the same.
///
/// # Errors
///
/// See [`rows`].
pub async fn rows_side_by_side(
    table: Table<'_>,
    mode: Mode,
    rows: &mut [Bson],
    functions: &dyn Together,
    secret: Option<Secret<'_>>,
    json: &[String],
) -> Outcome<()> {
    let mut first = 0;
    for chunk in rows.chunks_mut(SIDE_BY_SIDE) {
        let count = chunk.len();
        let mut converting: Vec<Option<BoxFuture<'_, Outcome<()>>>> = chunk
            .iter_mut()
            .enumerate()
            .map(|(position, row)| {
                let one = async move {
                    let with = With { functions: Some(functions.as_functions()), secret, json };
                    let mut conversion = Conversion::new(table, mode, with)?;
                    conversion.row(row, first + position).await?;
                    conversion.finish()
                };
                // The rows are driven from here, all of them between two ways to the runner : the scheduler
                // has no say in when one of them goes on (it would hold some back once many went on in a row).
                Some(Box::pin(tokio::task::unconstrained(one)) as BoxFuture<'_, Outcome<()>>)
            })
            .collect();
        let mut outcomes: Vec<Option<Outcome<()>>> = (0..count).map(|_| None).collect();
        loop {
            // Every row goes on as far as it gets : to its end, or to the next function it needs called.
            let left = std::future::poll_fn(|context| {
                let mut left = 0_usize;
                for (slot, outcome) in converting.iter_mut().zip(outcomes.iter_mut()) {
                    let Some(row) = slot else { continue };
                    match row.as_mut().poll(context) {
                        std::task::Poll::Ready(done) => {
                            *outcome = Some(done);
                            *slot = None;
                        }
                        std::task::Poll::Pending => left += 1,
                    }
                }
                std::task::Poll::Ready(left)
            })
            .await;
            if left == 0 {
                break;
            }
            if !functions.has_waiting() {
                return Err(Thrown::exception("The rows wait for functions nobody was asked to call."));
            }
            functions.make().await;
        }
        drop(converting);
        for outcome in outcomes.into_iter().flatten() {
            outcome?;
        }
        first += count;
    }
    Ok(())
}

/// Converts and checks rows in place, one row or a list of them (`main` with `ESendingTo.SAVE` or `UPDATE`).
///
/// # Errors
///
/// Errors for the client : what is wrong with the rows. [`Thrown::NotDone`] when a row needs what is not done
/// here yet (a row for another table given in place of its id).
pub async fn rows<'a>(table: Table<'a>, mode: Mode, data: &mut Bson, with: With<'a>) -> Outcome<()> {
    let properties = table.schema.get("properties");
    if properties.is_none_or(is_empty) {
        let text = message("AM_00058", &[]);
        return Err(Thrown::Errors(vec![doc! { "type": "max", "message": text }]));
    }
    let mut run = Run::new(mode, with);
    match data {
        Bson::Array(rows) => {
            for (index, row) in rows.iter_mut().enumerate() {
                // What is wrong with one row is answered before the next one is looked at.
                if !run.errors.is_empty() {
                    return Err(Thrown::Errors(run.errors));
                }
                run.process(properties, row, index).await?;
            }
        }
        row => run.process(properties, row, 0).await?,
    }
    if run.errors.is_empty() { Ok(()) } else { Err(Thrown::Errors(run.errors)) }
}

struct Run<'a> {
    mode: Mode,
    /// What calls the functions of the schema.
    functions: Option<&'a dyn Functions>,
    /// The secret of the account, for the columns which are encrypted or hashed.
    secret: Option<Secret<'a>>,
    /// The columns of the table which hold JSON values ([`With::json`]).
    json: &'a [String],
    errors: Vec<ResponseError>,
    /// The values which have to be the only ones of their columns, found in the row which is looked at.
    unique: Vec<Unique>,
    /// The numbers which were counted for the row which is looked at, in the order they are asked for.
    counted: VecDeque<Counted>,
    /// The rows of other tables found in the row which is looked at, in the order they were found.
    others: Vec<OtherRow>,
    /// Where the conversion is in the row : the names and the positions on the way. What it works on is reached
    /// from the row by them.
    place: Vec<Step>,
}

/// A step on the way to a value of a row : the name of a column, or a position in a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// The name of a column, or of a property of an object.
    Key(String),
    /// A position in a list.
    Index(usize),
}

/// A row of another table, given in place of its id for a column which refers to that table
/// (`saveOrUpdateObjToDbAndGetPrimaryKeyApiCall`). The conversion itself does not save it : it leaves the place
/// of the id empty and says what belongs there.
#[derive(Debug, Clone, PartialEq)]
pub struct OtherRow {
    /// Where the id belongs in the row.
    pub path: Vec<Step>,
    /// What the schema says about the column : the table it refers to, and how.
    pub property: Document,
    /// The row to save.
    pub row: Bson,
    /// How many errors the conversion had found when it came to the row : a save which fails is answered with
    /// those and its own.
    pub errors_before: usize,
    /// The column is worked out from another table (`isVirtualField`) : the row is saved there once the row it
    /// came with is, and the column itself is no column of the table.
    pub is_virtual: bool,
    /// The function the schema has for the column (`conversionFun`) : it makes what is stored of the id, once the
    /// row is saved ([`Conversion::saved_other`]).
    pub then: Option<Bson>,
    /// The column by its path, for what is wrong with it.
    pub field: String,
}

impl OtherRow {
    /// The column by the path of its names in the row, the positions in lists left out : `items` for each object of
    /// the list of `items`, `address.items` below an object.
    #[must_use]
    pub fn column(&self) -> String {
        let names: Vec<&str> = self
            .path
            .iter()
            .filter_map(|step| match step {
                Step::Key(name) => Some(name.as_str()),
                Step::Index(_) => None,
            })
            .collect();
        names.join(".")
    }
}

/// What stands for a value which is not there.
static UNDEFINED: Bson = Bson::Undefined;

/// The part of a row at a place, when the places on the way exist.
fn at<'r>(root: &'r Bson, path: &[Step]) -> Option<&'r Bson> {
    let mut current = root;
    for step in path {
        current = match (step, current) {
            (Step::Key(key), Bson::Document(object)) => object.get(key)?,
            (Step::Index(index), Bson::Array(items)) => items.get(*index)?,
            _ => return None,
        };
    }
    Some(current)
}

/// The part of a row at a place, to change it.
fn at_mut<'r>(root: &'r mut Bson, path: &[Step]) -> Option<&'r mut Bson> {
    let mut current = root;
    for step in path {
        current = match (step, current) {
            (Step::Key(key), Bson::Document(object)) => object.get_mut(key)?,
            (Step::Index(index), Bson::Array(items)) => items.get_mut(*index)?,
            _ => return None,
        };
    }
    Some(current)
}

/// Puts a value at a place of a row, where the places on the way exist.
pub fn set_at(row: &mut Bson, path: &[Step], value: Bson) {
    let Some((last, way)) = path.split_last() else { return };
    match (last, at_mut(row, way)) {
        (Step::Key(key), Some(Bson::Document(object))) => {
            object.insert(key.clone(), value);
        }
        (Step::Index(index), Some(Bson::Array(items))) => {
            if let Some(item) = items.get_mut(*index) {
                *item = value;
            }
        }
        _ => {}
    }
}

/// A number API Maker counts for a column of a new row which has none (`isAutoIncrementByAM`) : the count is
/// kept outside the conversion, which only says that it needs the next number.
#[derive(Debug, Clone, PartialEq)]
pub struct Counter {
    /// The column, by the names on the way to it in the schema.
    pub path: Vec<String>,
    /// The first number of the column.
    pub start: f64,
    /// How much is added from one row to the next.
    pub step: f64,
}

/// The next number of a [`Counter`], and what went wrong while it was found.
#[derive(Debug, Clone, PartialEq)]
pub struct Counted {
    /// The number.
    pub number: f64,
    /// Errors of looking up the highest number the table has.
    pub errors: Vec<ResponseError>,
}

/// A value which has to be the only one of its column (`validations.unique`) : whether it is can only be asked
/// of the table, which the conversion itself does not do.
#[derive(Debug, Clone, PartialEq)]
pub struct Unique {
    /// Where its error belongs among the errors of the conversion, if the value is there already.
    pub at: usize,
    /// The column, by its path.
    pub field: String,
    /// The value, converted.
    pub value: Bson,
    /// The position of its row in the request.
    pub index: usize,
}

/// The conversion of the rows of one request, row by row : between two rows the caller asks the table whether
/// the unique values of the row are there already, and says what it found.
pub struct Conversion<'a> {
    run: Run<'a>,
    properties: Option<&'a Bson>,
    /// Whether the row which was converted last is checked : a row which could not be read is not.
    validates: bool,
}

impl<'a> Conversion<'a> {
    /// The conversion for a table.
    ///
    /// # Errors
    ///
    /// An error for the client when the schema of the table has no columns.
    pub fn new(table: Table<'a>, mode: Mode, with: With<'a>) -> Outcome<Self> {
        let properties = table.schema.get("properties");
        if properties.is_none_or(is_empty) {
            let text = message("AM_00058", &[]);
            return Err(Thrown::Errors(vec![doc! { "type": "max", "message": text }]));
        }
        let run = Run::new(mode, with);
        Ok(Self { run, properties, validates: true })
    }

    /// Converts and checks one row in place, and gives the values of it which have to be unique.
    ///
    /// # Errors
    ///
    /// What JavaScript throws for the row, and [`Thrown::NotDone`] for what is not done here yet. What is
    /// wrong with the row is kept, see [`Conversion::finish`].
    pub async fn row(&mut self, row: &mut Bson, index: usize) -> Outcome<Vec<Unique>> {
        self.convert(row).await?;
        if !self.other_rows().is_empty() {
            return Err(Thrown::NotDone("row saved into the table a column refers to"));
        }
        self.validate(row, index, Vec::new()).await
    }

    /// The rows of other tables [`Conversion::convert`] found in the row, in the order they were found : they
    /// are saved, and their ids put in their places ([`Conversion::saved_other`]), before the row is checked.
    pub fn other_rows(&mut self) -> Vec<OtherRow> {
        std::mem::take(&mut self.run.others)
    }

    /// Puts the id of a row of another table which was saved in its place in the row : as the function of the
    /// column makes it, when the column has one.
    ///
    /// # Errors
    ///
    /// When the function could not be called.
    pub async fn saved_other(&mut self, row: &mut Bson, other: &OtherRow, id: Bson) -> Outcome<()> {
        let id = match &other.then {
            Some(function) => self.run.called_conversion(function, id, row, &other.field).await?,
            None => id,
        };
        set_at(row, &other.path, id);
        Ok(())
    }

    /// The errors of a row of another table which could not be saved : they follow what was wrong with the row
    /// up to the place of that row, and nothing after it is said.
    pub fn refuse_from(&mut self, errors_before: usize, errors: Vec<ResponseError>) {
        self.run.errors.truncate(errors_before);
        self.run.errors.extend(errors);
    }

    /// The first half of [`Conversion::row`] : the values of the row get the types of their columns. Gives the
    /// numbers which have to be counted for the row before it is checked.
    ///
    /// # Errors
    ///
    /// See [`Conversion::row`].
    pub async fn convert(&mut self, row: &mut Bson) -> Outcome<Vec<Counter>> {
        self.run.remove_keys(self.properties, row, &mut Vec::new())?;
        self.validates = self.run.errors.is_empty();
        if !self.validates {
            return Ok(Vec::new());
        }
        self.run.place.clear();
        self.run.convert_keys(self.properties, row, &mut Vec::new()).await?;
        let mut counters = Vec::new();
        if self.run.mode == Mode::Save
            && let Some(properties) = self.properties
        {
            counters_in(properties, row, &mut Vec::new(), &mut counters);
        }
        Ok(counters)
    }

    /// The second half of [`Conversion::row`] : the row gets what it lacks and is checked. `counted` holds the
    /// numbers [`Conversion::convert`] asked for, in its order.
    ///
    /// # Errors
    ///
    /// See [`Conversion::row`].
    pub async fn validate(&mut self, row: &mut Bson, index: usize, counted: Vec<Counted>) -> Outcome<Vec<Unique>> {
        if !self.validates {
            return Ok(Vec::new());
        }
        self.run.counted = counted.into();
        self.run.place.clear();
        self.run.validate_values(self.properties, index, row, &mut Vec::new()).await?;
        Ok(std::mem::take(&mut self.run.unique))
    }

    /// Whether something was wrong with the rows so far.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        !self.run.errors.is_empty()
    }

    /// The error of a value which is in its column already (`uniqueValidation`).
    #[must_use]
    pub fn unique_error(&self, unique: &Unique) -> ResponseError {
        #[expect(clippy::cast_precision_loss, reason = "the position of a row")]
        let index = number_value(unique.index as f64);
        let field = Bson::String(unique.field.clone());
        let data = [("field", &field), ("value", &unique.value), ("dataIndex", &index)];
        let text = message("AM_00006", &data);
        let mut error = doc! { "type": "unique", "field": unique.field.clone() };
        error.insert("dataIndex", index.clone());
        error.insert("message", text);
        error.insert("code", status::BAD_REQUEST);
        error
    }

    /// Puts errors among the ones of the conversion, at a place a [`Unique`] named.
    pub fn refuse_at(&mut self, at: usize, errors: Vec<ResponseError>) {
        let at = at.min(self.run.errors.len());
        self.run.errors.splice(at..at, errors);
    }

    /// What was wrong with the rows.
    ///
    /// # Errors
    ///
    /// The errors of the rows, when there are some.
    pub fn finish(self) -> Outcome<()> {
        if self.run.errors.is_empty() { Ok(()) } else { Err(Thrown::Errors(self.run.errors)) }
    }
}

/// What a column is, as the conversion of a value is told : the description of the schema, `null` for a column
/// the schema describes by the name of its type only, and nothing for the items of a list of such a type.
#[derive(Clone, Copy)]
enum Prop<'s> {
    Described(&'s Bson),
    Null,
    Undefined,
}

impl<'s> Prop<'s> {
    fn get(self, name: &str) -> Option<&'s Bson> {
        match self {
            Self::Described(Bson::Document(property)) => property.get(name),
            _ => None,
        }
    }

    /// `typeof prop === 'object'`.
    fn is_object(self) -> bool {
        match self {
            Self::Described(property) => is_object(property),
            Self::Null => true,
            Self::Undefined => false,
        }
    }

    /// Whether the column refers to a row of another table.
    fn refers(self) -> bool {
        self.get("table").is_some_and(is_truthy) || self.get("collection").is_some_and(is_truthy)
    }
}

/// What JavaScript throws when a property of nothing is read.
fn type_error(of: &str, reading: &str) -> Thrown {
    Thrown::exception(format!("Cannot read properties of {of} (reading '{reading}')"))
}

/// `node[key]` of a part of the schema.
fn child<'s>(node: Option<&'s Bson>, key: &str) -> Outcome<Option<Cow<'s, Bson>>> {
    match node {
        None | Some(Bson::Undefined) => Err(type_error("undefined", key)),
        Some(Bson::Null) => Err(type_error("null", key)),
        Some(node) => Ok(object::get(node, key)),
    }
}

/// Whether a part of the schema describes a virtual field : a column which is not in the table, filled from the
/// rows of another table (`isVirtualField`).
fn is_virtual_field(node: &Bson) -> bool {
    matches!(node, Bson::Document(property) if property.get("isVirtualField").is_some_and(is_truthy))
}

/// Whether a part of the schema describes one column : an object, no list, with `__type`.
fn has_type(node: &Bson) -> bool {
    matches!(node, Bson::Document(property) if property.get("__type").is_some_and(is_truthy))
}

/// `typeof value === 'object'`.
fn is_object(value: &Bson) -> bool {
    type_of(value) == "object"
}

/// `isEmptyOrNullOrUndefined` : nothing, `null`, or an empty text.
fn is_blank(value: &Bson) -> bool {
    matches!(value, Bson::Undefined | Bson::Null) || matches!(value, Bson::String(text) if text.is_empty())
}

/// What is asked of a text which is kept secret (`handleEncryptionDecryptionHashing`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Work {
    /// Encrypted, to be stored.
    Encrypt,
    /// What was stored encrypted, read back.
    Decrypt,
    /// Hashed, to be stored or compared.
    Hash,
}

/// Why a text was not encrypted, decrypted or hashed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum NotSecured {
    /// What is wrong with the secret of the account : the id of each message, and the algorithm it names.
    Wrong(Vec<(&'static str, Option<String>)>),
    /// It could not be done at all.
    Thrown(Thrown),
}

/// Encrypts, decrypts or hashes a text with the algorithm and the passphrase the secret of the account has for
/// that, or with the ones `conversion` (what the schema says about the column) names in the keys of that secret.
/// `to_user` says which way the value goes : a column is secured on its way to the table unless it says
/// otherwise, and read back on its way to the caller; on the other way it is left with an empty text.
pub(crate) fn crypt(
    work: Work,
    to_user: bool,
    conversion: Option<&Bson>,
    secret: Option<Secret<'_>>,
    value: Bson,
) -> Result<Bson, NotSecured> {
    // Nothing is kept as it is.
    if matches!(value, Bson::Null | Bson::Undefined) {
        return Ok(value);
    }
    let towards = conversion.and_then(Bson::as_document).and_then(|conversion| conversion.get("sendingTo"));
    let towards = towards.filter(|towards| is_truthy(towards)).map(to_text);
    let towards = towards.as_deref().unwrap_or(if work == Work::Decrypt { "USER" } else { "DB" });
    if towards != if to_user { "USER" } else { "DB" } {
        return Ok(Bson::String(String::new()));
    }
    let Some(secret) = secret else {
        return Err(NotSecured::Thrown(Thrown::NotDone("encrypted or hashed columns")));
    };
    let Secret::Keys(keys) = secret else { return Err(NotSecured::Wrong(vec![("AM_00025", None)])) };

    let hashes = work == Work::Hash;
    let common = keys.and_then(|keys| keys.get_document("common").ok());
    let of = |name: &str| common.and_then(|common| common.get(name)).filter(|value| is_truthy(value));
    let (mut algorithm, mut pass) = if hashes {
        (of("hashingAlgorithm"), of("nonce").or_else(|| of("secret")))
    } else {
        (of("encryptionAlgorithm"), of("secret"))
    };
    // A column can name other keys of the secret : each name is a path into its keys.
    if let Some(conversion) = conversion.filter(|conversion| is_object(conversion)) {
        let named = |name: &str| {
            let path = conversion.as_document().and_then(|conversion| conversion.get(name))?;
            let path = if matches!(path, Bson::Undefined) { return None } else { to_text(path) };
            keys.and_then(|keys| get_in(keys, &path)).filter(|value| is_truthy(value))
        };
        if hashes {
            algorithm = named("hashingAlgorithm").or(algorithm);
            // The passphrase of a column which names its own keys is one of those, or none.
            pass = named("nonce").or_else(|| named("secret"));
        } else {
            algorithm = named("encryptionAlgorithm").or(algorithm);
            pass = named("secret").or(pass);
        }
    }
    let algorithm = algorithm.map(to_text).unwrap_or_default().to_uppercase();
    let pass = pass.map(to_text).unwrap_or_default();
    if algorithm.is_empty() || pass.is_empty() {
        let (no_algorithm, no_pass) = if hashes { ("AM_00028", "AM_00030") } else { ("AM_00027", "AM_00029") };
        let mut wrong = Vec::new();
        if algorithm.is_empty() {
            wrong.push((no_algorithm, None));
        }
        if pass.is_empty() {
            wrong.push((no_pass, None));
        }
        return Err(NotSecured::Wrong(wrong));
    }
    let cipher = match algorithm.as_str() {
        "AES" => Some(Cipher::Aes),
        "RC4" => Some(Cipher::Rc4),
        "TRIPLEDES" => Some(Cipher::TripleDes),
        "SHA256" => None,
        _ => return Err(NotSecured::Wrong(vec![("AM_00026", Some(algorithm))])),
    };
    // What is no text (a function of the schema made it, or the table holds it) is not what the algorithms take.
    let Bson::String(text) = &value else {
        return Err(NotSecured::Thrown(Thrown::NotDone("encrypted or hashed column whose value is no text")));
    };
    let failed = |operation: &str| {
        NotSecured::Thrown(Thrown::Errors(vec![doc! {
            "message": format!("Unable to perform '{operation}' operation."), "systemMessage": "Malformed UTF-8 data",
        }]))
    };
    Ok(match (work, cipher) {
        (Work::Encrypt, Some(cipher)) => {
            Bson::String(passphrase::encrypt(cipher, text, &pass).map_err(|_| failed("encryption"))?)
        }
        (Work::Decrypt, Some(cipher)) => {
            Bson::String(passphrase::decrypt(cipher, text, &pass).map_err(|_| failed("decryption"))?)
        }
        (Work::Hash, None) => Bson::String(am_crypto::hash::hmac_sha256_hex(pass.as_bytes(), text.as_bytes())),
        // A hash is not taken back : the text is given as it came.
        (Work::Decrypt, None) => value,
        // An algorithm which is known and does not do what is asked gives nothing.
        _ => Bson::Undefined,
    })
}

/// The function a schema has to make what is stored of a value of a column (`conversionFun`), as it is looked
/// for when the column has a value.
fn conversion_fun(prop: Prop<'_>) -> Option<&Bson> {
    let conversions = prop.get("conversions").filter(|conversions| is_truthy(conversions))?;
    conversions.as_document()?.get("conversionFun").filter(|function| is_truthy(function))
}

/// The same function, as it is looked for when the row has no value for the column.
fn conversion_fun_of_nothing(property: &Bson) -> Option<&Bson> {
    let conversions = property.as_document()?.get("conversions").filter(|conversions| is_truthy(conversions))?;
    conversions.as_document()?.get("conversionFun").filter(|function| !is_blank(function))
}

/// The function a schema has to make the default of a column (`defaultFun`) : a default value comes before it.
fn default_fun(property: &Bson) -> Option<&Bson> {
    let conversions = property.as_document()?.get("conversions").filter(|conversions| is_truthy(conversions))?;
    let defaults = conversions.as_document()?.get("defaults")?.as_document()?;
    if defaults.get("defaultValue").is_some_and(|default| !matches!(default, Bson::Undefined)) {
        return None;
    }
    defaults.get("defaultFun").filter(|function| !is_blank(function))
}

/// What a row has for a column which holds a list.
enum Listed {
    /// Nothing : a list is never asked for.
    Nothing,
    /// Something which is no list.
    NoList,
    /// `0`, `false` : no list, and nothing to walk through either.
    NotIterable,
    /// The values of a list of values.
    Values(Vec<Bson>),
    /// A list of objects, this many.
    Objects(usize),
}

impl<'a> Run<'a> {
    fn new(mode: Mode, with: With<'a>) -> Self {
        Self {
            mode,
            functions: with.functions,
            secret: with.secret,
            json: with.json,
            errors: Vec::new(),
            unique: Vec::new(),
            counted: VecDeque::new(),
            others: Vec::new(),
            place: Vec::new(),
        }
    }
}

impl Run<'_> {
    /// Notes a row of another table found in place of its id, and gives what stands in its place meanwhile.
    fn other_row(&mut self, prop: Prop<'_>, row: Bson) -> Bson {
        let property = match prop {
            Prop::Described(Bson::Document(property)) => property.clone(),
            _ => Document::new(),
        };
        let is_virtual = property.get("isVirtualField").is_some_and(is_truthy);
        self.others.push(OtherRow {
            path: self.place.clone(),
            property,
            row,
            errors_before: self.errors.len(),
            is_virtual,
            then: None,
            field: String::new(),
        });
        Bson::Undefined
    }

    fn error(&mut self, kind: &str, field: &str, id: &str, data: &[(&str, &Bson)]) {
        let text = message(id, data);
        self.errors.push(doc! { "type": kind, "field": field, "message": text, "code": status::BAD_REQUEST });
    }

    fn invalid(&mut self, field: &str, id: &str, data: &[(&str, &Bson)]) {
        self.error("invalidValue", field, id, data);
    }

    fn invalid_field(&mut self, nested: &[String], id: &str) {
        let field = nested.join(".");
        let value = Bson::String(field.clone());
        self.invalid(&field, id, &[("field", &value)]);
    }

    /// What a function of the schema threw is what is wrong with its column : the message of what it threw.
    fn threw(&mut self, field: &str, message: &Bson) {
        let value = Bson::String(field.to_owned());
        self.invalid(field, "AM_00101", &[("field", &value), ("message", message)]);
    }

    /// Calls a function of the schema with a value and the row, and does to the row what the function did to
    /// it. Gives what the function returned, or the message of what it threw.
    async fn call(
        &mut self,
        kind: Kind,
        function: &Bson,
        value: Option<&Bson>,
        root: &mut Bson,
    ) -> Outcome<Result<Bson, Bson>> {
        let Some(functions) = self.functions else { return Err(Thrown::NotDone("functions of a schema")) };
        Ok(match functions.call(Call { function, kind, value, row: root }).await? {
            Called::Returned { output, changed, removed } => {
                if let Bson::Document(row) = root {
                    for (column, value) in changed {
                        row.insert(column, value);
                    }
                    for column in &removed {
                        row.remove(column);
                    }
                }
                Ok(output)
            }
            Called::Threw(message) => Err(message),
        })
    }

    /// What the function of a column makes of a value (`conversionFun`). A function which throws leaves the
    /// value as it is, and what it threw is what is wrong with the column.
    async fn called_conversion(&mut self, function: &Bson, value: Bson, root: &mut Bson, field: &str) -> Outcome<Bson> {
        Ok(match self.call(Kind::Conversion, function, Some(&value), root).await? {
            Ok(made) => made,
            Err(message) => {
                self.threw(field, &message);
                value
            }
        })
    }

    async fn process(&mut self, properties: Option<&Bson>, row: &mut Bson, index: usize) -> Outcome<()> {
        self.remove_keys(properties, row, &mut Vec::new())?;
        if !self.errors.is_empty() {
            return Ok(());
        }
        self.place.clear();
        self.convert_keys(properties, row, &mut Vec::new()).await?;
        // Nothing here saves a row of another table.
        if !self.others.is_empty() {
            return Err(Thrown::NotDone("row saved into the table a column refers to"));
        }
        self.validate_values(properties, index, row, &mut Vec::new()).await
    }

    /// The columns the schema does not have lose their values (`removeKeys`) : they are refused when their turn
    /// to be converted comes.
    fn remove_keys(&mut self, properties: Option<&Bson>, data: &mut Bson, nested: &mut Vec<String>) -> Outcome<()> {
        if !self.errors.is_empty() || matches!(data, Bson::ObjectId(_)) {
            return Ok(());
        }
        match properties {
            Some(Bson::String(_)) => return Ok(()),
            Some(node) if has_type(node) => return Ok(()),
            _ => {}
        }
        for key in object::keys(data) {
            nested.push(key.clone());
            // A row is no query : `$and` and `$or` alone are read as the Node.js backend reads them here.
            if key == "$and" || key == "$or" {
                match data {
                    Bson::Document(object) => match object.get_mut(&key) {
                        Some(Bson::Array(items)) => {
                            for item in items.iter_mut() {
                                self.remove_keys(properties, item, nested)?;
                            }
                        }
                        _ => self.invalid_field(nested, "AM_00020"),
                    },
                    _ => self.invalid_field(nested, "AM_00020"),
                }
            } else if !is_operator(&key) {
                let found =
                    properties.is_some_and(|node| values_at(node, &key).first().is_some_and(|first| is_truthy(first)));
                if !found {
                    match data {
                        Bson::Document(object) => {
                            object.insert(key.clone(), Bson::Undefined);
                        }
                        Bson::Array(items) => {
                            if let Some(item) = key.parse::<usize>().ok().and_then(|index| items.get_mut(index)) {
                                *item = Bson::Undefined;
                            }
                        }
                        // A text can not lose one of its letters.
                        Bson::String(text) => {
                            return Err(Thrown::exception(format!(
                                "Cannot assign to read only property '{key}' of string '{text}'"
                            )));
                        }
                        _ => {}
                    }
                    nested.pop();
                    continue;
                }
                let property = properties.and_then(|node| object::get(node, &key));
                let value = match data {
                    Bson::Document(object) => object.get_mut(&key),
                    Bson::Array(items) => key.parse::<usize>().ok().and_then(|index| items.get_mut(index)),
                    _ => None,
                };
                match (value, property.as_deref()) {
                    (Some(Bson::Array(items)), Some(Bson::Array(of_items))) => {
                        for item in items.iter_mut() {
                            self.remove_keys(of_items.first(), item, nested)?;
                        }
                    }
                    (Some(Bson::Array(_)), _) => {}
                    (Some(value), Some(property)) if is_object(value) && is_object(property) => {
                        if matches!(property, Bson::Null) {
                            return Err(type_error("null", "__type"));
                        }
                        if !has_type(property) {
                            self.remove_keys(Some(property), value, nested)?;
                        }
                    }
                    _ => {}
                }
            }
            nested.pop();
        }
        Ok(())
    }

    /// Converts the values of the object of a row the conversion is at (`convertKeys`). The object is reached
    /// from the row for every value : a function of the schema is handed the whole row, and may change it.
    fn convert_keys<'s>(
        &'s mut self,
        properties: Option<&'s Bson>,
        root: &'s mut Bson,
        nested: &'s mut Vec<String>,
    ) -> BoxFuture<'s, Outcome<()>> {
        Box::pin(async move {
            let Some(Bson::Document(object)) = at(root, &self.place) else { return Ok(()) };
            let keys: Vec<String> = object.keys().cloned().collect();
            let depth = self.place.len();
            for key in keys {
                let Some(Bson::Document(object)) = at_mut(root, &self.place) else { return Ok(()) };
                // A column a function of the schema took out of the row meanwhile : its turn comes all the same,
                // and what is made of nothing is what the row has for it from then on.
                if !object.contains_key(&key) {
                    object.insert(key.clone(), Bson::Undefined);
                }
                let Some(value) = object.get_mut(&key) else { continue };
                nested.push(key.clone());
                self.place.push(Step::Key(key.clone()));

                // What the schema says about the column is read for a list and for an object only : a plain
                // value is looked up by its path below.
                let property = if is_object(value) { child(properties, &key)? } else { None };
                if let Bson::Array(items) = value {
                    if let Some(Bson::Array(of_items)) = property.as_deref() {
                        let first = of_items.first();
                        let plain = first.is_some_and(|first| {
                            matches!(first, Bson::String(_))
                                || matches!(first, Bson::Document(property) if property.contains_key("__type"))
                        });
                        if plain {
                            // A list of values : each one is of the type of the list.
                            let (kind, prop) = match first {
                                Some(described @ Bson::Document(property)) => {
                                    let kind = match property.get("__type") {
                                        Some(Bson::Array(kinds)) if !kinds.is_empty() => kinds.first(),
                                        other => other,
                                    };
                                    (kind.unwrap_or(&UNDEFINED), Prop::Described(described))
                                }
                                other => (other.unwrap_or(&UNDEFINED), Prop::Undefined),
                            };
                            let is_virtual = prop.get("isVirtualField").is_some_and(is_truthy);
                            if let Some(function) = conversion_fun(prop) {
                                // The list stays as it was sent while its values are converted : a function
                                // of the schema sees the row so.
                                let sent = items.clone();
                                let mut converted = Vec::with_capacity(sent.len());
                                for (position, item) in sent.into_iter().enumerate() {
                                    self.place.push(Step::Index(position));
                                    let made = self.converted(kind, prop, function, item, root, nested).await;
                                    self.place.pop();
                                    converted.push(made?);
                                }
                                if let Some(Bson::Document(object)) = at_mut(root, &self.place[..depth]) {
                                    if is_virtual {
                                        object.remove(&key);
                                    } else {
                                        object.insert(key.clone(), Bson::Array(converted));
                                    }
                                }
                            } else {
                                for (position, item) in items.iter_mut().enumerate() {
                                    self.place.push(Step::Index(position));
                                    let converted = self.typed(kind, prop, std::mem::take(item), nested);
                                    self.place.pop();
                                    *item = self.secured(kind, prop, converted?, &key)?;
                                }
                                if is_virtual {
                                    object.remove(&key);
                                }
                            }
                        } else {
                            // A list of objects : each one is converted with what the schema says about the
                            // items.
                            let wanted = first.map_or("undefined", type_of);
                            for position in 0..items.len() {
                                let Some(Bson::Array(items)) = at(root, &self.place) else { break };
                                let Some(item) = items.get(position) else { break };
                                if type_of(item) == wanted {
                                    self.place.push(Step::Index(position));
                                    let converted = self.convert_keys(first, root, nested).await;
                                    self.place.pop();
                                    converted?;
                                } else if !matches!(item, Bson::Undefined) {
                                    self.invalid_field(nested, "AM_00087");
                                }
                            }
                        }
                    } else if let Some(described) = property.as_deref().filter(|property| is_virtual_field(property)) {
                        // A virtual field links a row to many rows of the other table : each object of a list is
                        // one of them, saved there with the value which links it to this row.
                        let kind = described.as_document().and_then(|field| field.get("__type")).unwrap_or(&UNDEFINED);
                        for (position, item) in items.iter_mut().enumerate() {
                            self.place.push(Step::Index(position));
                            let converted = self.typed(kind, Prop::Described(described), std::mem::take(item), nested);
                            self.place.pop();
                            *item = converted?;
                        }
                        object.remove(&key);
                    } else if property.as_deref().is_some_and(super::schema::is_json) {
                        // A column of free data holds a list as it holds an object : as it was sent.
                        self.convert_at_path(properties, root, &key, nested).await?;
                    } else if depth == 0 && self.json.contains(&key) {
                        // A column of the table which holds JSON values holds a list as well : as its JSON text,
                        // as it holds an object.
                        self.convert_at_path(properties, root, &key, nested).await?;
                    } else {
                        // Many values for a column which holds one.
                        self.invalid_field(nested, "AM_00010");
                    }
                } else if is_object(value)
                    && let Some(property) = property.as_deref().filter(|property| is_object(property))
                {
                    if matches!(property, Bson::Null) {
                        return Err(type_error("null", "__type"));
                    }
                    if has_type(property) {
                        self.convert_at_path(properties, root, &key, nested).await?;
                    } else {
                        self.convert_keys(Some(property), root, nested).await?;
                    }
                } else {
                    self.convert_at_path(properties, root, &key, nested).await?;
                }
                nested.pop();
                self.place.pop();
            }
            Ok(())
        })
    }

    /// Converts the value of a column which is found in the schema by its path. The conversion is at the value.
    async fn convert_at_path(
        &mut self,
        properties: Option<&Bson>,
        root: &mut Bson,
        key: &str,
        nested: &[String],
    ) -> Outcome<()> {
        let found = properties.map(|node| values_at(node, key)).unwrap_or_default();
        let property = found.first().map(AsRef::as_ref);
        let parent = self.place.len().saturating_sub(1);
        let Some(Bson::Document(object)) = at_mut(root, &self.place[..parent]) else { return Ok(()) };
        let Some(value) = object.get_mut(key) else { return Ok(()) };
        let Some(property) = property.filter(|property| is_truthy(property)) else {
            self.errors.push(doc! {
                "type": "schemaKeyNotFound", "field": key,
                "message": format!("Property not found in schema for key '{key}'."), "code": status::BAD_REQUEST,
            });
            *value = Bson::Undefined;
            return Ok(());
        };
        let (kind, prop) = match property {
            Bson::String(_) => (property, Prop::Null),
            Bson::Document(described) => (described.get("__type").unwrap_or(&UNDEFINED), Prop::Described(property)),
            // A list, a number : what has no type leaves the value as it is.
            other => (&UNDEFINED, Prop::Described(other)),
        };
        // A column which is worked out is no column of the table.
        let is_virtual =
            matches!(property, Bson::Document(property) if property.get("isVirtualField").is_some_and(is_truthy));
        if let Some(function) = conversion_fun(prop) {
            // The value stays in its place as it was sent while it is converted : a function of the schema sees
            // the row so.
            let sent = value.clone();
            let made = self.converted(kind, prop, function, sent, root, nested).await?;
            if let Some(Bson::Document(object)) = at_mut(root, &self.place[..parent]) {
                if is_virtual {
                    object.remove(key);
                } else {
                    object.insert(key, made);
                }
            }
        } else {
            let typed = self.typed(kind, prop, std::mem::take(value), nested)?;
            *value = self.secured(kind, prop, typed, key)?;
            if is_virtual {
                object.remove(key);
            }
        }
        Ok(())
    }

    /// The value as the type of its column, and then as the function of the column makes it
    /// (`getConvertedValueHelperWrapper`).
    async fn converted(
        &mut self,
        kind: &Bson,
        prop: Prop<'_>,
        function: &Bson,
        value: Bson,
        root: &mut Bson,
        nested: &[String],
    ) -> Outcome<Bson> {
        let others = self.others.len();
        let typed = self.typed(kind, prop, value, nested)?;
        let field = nested.join(".");
        // A row of another table in place of its id : the function is called with the id, once the row is saved.
        if let Some(other) = self.others.get_mut(others).filter(|other| !other.is_virtual) {
            other.then = Some(function.clone());
            other.field = field;
            return Ok(typed);
        }
        let made = self.called_conversion(function, typed, root, &field).await?;
        self.secured(kind, prop, made, nested.last().map_or("", String::as_str))
    }

    /// What is stored of the text of a column which is encrypted, hashed, or both (the last part of
    /// `getConvertedValueHelperWrapper`). `key` is the name of the column : what is wrong is said for it.
    fn secured(&mut self, kind: &Bson, prop: Prop<'_>, value: Bson, key: &str) -> Outcome<Bson> {
        if kind.as_str() != Some("string") {
            return Ok(value);
        }
        let Some(Bson::Document(conversions)) = prop.get("conversions") else { return Ok(value) };
        let mut value = value;
        for (hashes, name) in [(false, "encryption"), (true, "hashing")] {
            if let Some(conversion) = conversions.get(name).filter(|conversion| is_truthy(conversion)) {
                value = self.secured_as(hashes, conversion, value, key)?;
            }
        }
        Ok(value)
    }

    /// A text encrypted, or hashed, as its column is stored ([`crypt`]) : what is wrong with the secret is what
    /// is wrong with the column, which gets nothing then.
    fn secured_as(&mut self, hashes: bool, conversion: &Bson, value: Bson, key: &str) -> Outcome<Bson> {
        let work = if hashes { Work::Hash } else { Work::Encrypt };
        match crypt(work, false, Some(conversion), self.secret, value) {
            Ok(secured) => Ok(secured),
            Err(NotSecured::Wrong(wrong)) => {
                let field = Bson::String(key.to_owned());
                for (id, algorithm) in wrong {
                    let algorithm = algorithm.map_or(Bson::Undefined, Bson::String);
                    self.invalid(key, id, &[("field", &field), ("algorithm", &algorithm)]);
                }
                Ok(Bson::Undefined)
            }
            Err(NotSecured::Thrown(thrown)) => Err(thrown),
        }
    }

    /// The value as a type, with the conversions of its column (`getConvertedValueHelper`).
    fn typed(&mut self, kind: &Bson, prop: Prop<'_>, value: Bson, nested: &[String]) -> Outcome<Bson> {
        if matches!(value, Bson::Null | Bson::Undefined) {
            return Ok(value);
        }
        // A row of another table in place of its id is saved there first : the caller does that.
        let is_row = !matches!(value, Bson::Array(_)) && is_object(&value);
        match kind.as_str() {
            Some("string") => {
                if matches!(value, Bson::ObjectId(_) | Bson::RegularExpression(_)) {
                    return Ok(value);
                }
                if is_row && prop.refers() {
                    return Ok(self.other_row(prop, value));
                }
                let mut text =
                    if is_object(&value) { am_value::json::to_string(&value) } else { lodash_to_string(&value) };
                if let Some(Bson::Document(conversions)) = prop.get("conversions") {
                    let asks = |name: &str| conversions.get(name).is_some_and(is_truthy);
                    if asks("trim") {
                        text = text.trim_matches(is_js_white_space).to_owned();
                    } else {
                        if asks("trimStart") {
                            text = text.trim_start_matches(is_js_white_space).to_owned();
                        }
                        if asks("trimEnd") {
                            text = text.trim_end_matches(is_js_white_space).to_owned();
                        }
                    }
                    if asks("toUpperCase") {
                        text = text.to_uppercase();
                    } else if asks("toLowerCase") {
                        text = text.to_lowercase();
                    }
                }
                Ok(Bson::String(text))
            }
            Some("number") => {
                let number = to_number(&value);
                if !number.is_nan() {
                    return Ok(number_value(number));
                }
                if is_row && prop.is_object() && prop.refers() {
                    return Ok(self.other_row(prop, value));
                }
                let field = Bson::String(nested.join("."));
                self.invalid(&nested.join("."), "AM_00011", &[("field", &field), ("value", &value)]);
                Ok(value)
            }
            Some("boolean") => Ok(Bson::Boolean(to_boolean(&value))),
            Some("date") => {
                if !is_truthy(&value) || matches!(value, Bson::DateTime(_)) {
                    return Ok(value);
                }
                Ok(match moment::parse_iso(&value) {
                    Some(millis) => Bson::DateTime(bson::DateTime::from_millis(millis)),
                    None => {
                        self.invalid_field(nested, "AM_00015");
                        value
                    }
                })
            }
            Some("objectId") => {
                if !is_truthy(&value) || matches!(value, Bson::ObjectId(_)) {
                    return Ok(value);
                }
                if is_row && prop.is_object() {
                    if matches!(prop, Prop::Null) {
                        return Err(type_error("null", "table"));
                    }
                    if prop.refers() {
                        return Ok(self.other_row(prop, value));
                    }
                    self.invalid_field(nested, "AM_00017");
                    return Ok(value);
                }
                if matches!(value, Bson::Array(_)) {
                    self.invalid_field(nested, "AM_00018");
                    return Ok(value);
                }
                // The text of an id : 24 letters which are hexadecimal digits.
                let id = match &value {
                    Bson::String(text) => super::schema::object_id(text),
                    _ => None,
                };
                Ok(match id {
                    Some(id) => Bson::ObjectId(id),
                    None => {
                        self.invalid_field(nested, "AM_00019");
                        value
                    }
                })
            }
            // Free data : an object or a list, whatever is in it. A form sends its JSON text.
            Some("json") => {
                let read = match &value {
                    Bson::Document(_) | Bson::Array(_) => None,
                    Bson::String(text) => am_value::json::parse(text).ok(),
                    _ => Some(Bson::Null),
                };
                Ok(match read {
                    None if matches!(value, Bson::Document(_) | Bson::Array(_)) => value,
                    Some(read @ (Bson::Document(_) | Bson::Array(_))) => read,
                    _ => {
                        let field = nested.join(".");
                        self.errors.push(doc! {
                            "type": "invalidValue", "field": &field, "code": status::BAD_REQUEST,
                            "message": format!("'{field}' holds free data : an object or a list."),
                        });
                        value
                    }
                })
            }
            _ => Ok(value),
        }
    }

    /// Sets what a row lacks and checks what it has, column by column of the schema (`validateValues`). What is
    /// checked is the object of the row the conversion is at.
    fn validate_values<'s>(
        &'s mut self,
        properties: Option<&'s Bson>,
        index: usize,
        root: &'s mut Bson,
        nested: &'s mut Vec<String>,
    ) -> BoxFuture<'s, Outcome<()>> {
        Box::pin(async move {
            let Some(properties) = properties else { return Ok(()) };
            for key in object::keys(properties) {
                let Some(property) = object::get(properties, &key) else { continue };
                nested.push(key.clone());
                match property.as_ref() {
                    Bson::Array(of_items) => {
                        let Some(first) = of_items.first().filter(|first| is_truthy(first) && is_object(first)) else {
                            nested.pop();
                            continue;
                        };
                        let described = matches!(first, Bson::Document(property) if property.contains_key("__type"));
                        let listed = {
                            let data = at(root, &self.place).unwrap_or(&UNDEFINED);
                            let holds = is_truthy(data) && is_object(data);
                            let given = if holds { object::get(data, &key) } else { None };
                            match given.as_deref() {
                                None => Listed::Nothing,
                                Some(given) if is_blank(given) => Listed::Nothing,
                                Some(Bson::Array(items)) if described => Listed::Values(items.clone()),
                                // The objects of a list are checked where they are, in a row which is an object.
                                Some(Bson::Array(items)) if matches!(data, Bson::Document(_)) => {
                                    Listed::Objects(items.len())
                                }
                                Some(Bson::Array(_)) => Listed::Objects(0),
                                Some(given) if is_truthy(given) => Listed::NoList,
                                Some(_) => Listed::NotIterable,
                            }
                        };
                        match listed {
                            // A list is never asked for.
                            Listed::Nothing => {}
                            Listed::NoList => self.invalid_field(nested, "AM_00023"),
                            Listed::NotIterable => return Err(Thrown::exception("valueObj is not iterable")),
                            Listed::Values(items) => {
                                let required = first
                                    .as_document()
                                    .and_then(|property| property.get_document("validations").ok())
                                    .and_then(|validations| validations.get("required"))
                                    .is_some_and(is_truthy);
                                if required && items.is_empty() {
                                    self.invalid_field(nested, "AM_00024");
                                }
                                for item in &items {
                                    self.validate_one(first, index, item, root, nested).await?;
                                }
                            }
                            Listed::Objects(count) => {
                                self.place.push(Step::Key(key.clone()));
                                for position in 0..count {
                                    self.place.push(Step::Index(position));
                                    // An object a function of the schema took out of the row meanwhile is gone.
                                    let checked = match at(root, &self.place) {
                                        Some(_) => self.validate_values(Some(first), index, root, nested).await,
                                        None => Ok(()),
                                    };
                                    self.place.pop();
                                    checked?;
                                }
                                self.place.pop();
                            }
                        }
                    }
                    Bson::Null => return Err(type_error("null", "__type")),
                    described if has_type(described) => {
                        if self.mode == Mode::Save
                            && let Some(data) = at_mut(root, &self.place)
                        {
                            if counter_of(described, data, &key).is_some() {
                                // The number which was counted for the column, with what its count ran into.
                                if let (Some(counted), Bson::Document(row)) = (self.counted.pop_front(), &mut *data) {
                                    self.errors.extend(counted.errors);
                                    row.insert(key.clone(), number_value(counted.number));
                                }
                            } else {
                                set_generated(&key, described, data);
                            }
                            set_default(&key, described, data);
                            // A default a function makes is made for every new row, whatever the row has for
                            // the column.
                            if is_truthy(data)
                                && is_object(data)
                                && let Some(function) = default_fun(described)
                            {
                                match self.call(Kind::Default, function, None, root).await? {
                                    Ok(made) => {
                                        if let Some(Bson::Document(row)) = at_mut(root, &self.place) {
                                            row.insert(key.clone(), made);
                                        }
                                    }
                                    Err(message) => self.threw(&nested.join("."), &message),
                                }
                            }
                        }
                        // A column the row has no value for gets what the function of the column makes of
                        // nothing (`generateValueForConversionFunWhenPropertyIsNotPresent`).
                        if let Some(function) = conversion_fun_of_nothing(described) {
                            let data = at(root, &self.place).unwrap_or(&UNDEFINED);
                            let lacks = is_truthy(data)
                                && object::get(data, &key).is_none_or(|value| matches!(*value, Bson::Undefined));
                            if lacks {
                                match self.call(Kind::ConversionOfNothing, function, Some(&UNDEFINED), root).await? {
                                    Ok(Bson::Undefined) => {}
                                    Ok(made) => match at_mut(root, &self.place) {
                                        Some(Bson::Document(row)) => {
                                            row.insert(key.clone(), made);
                                        }
                                        // What is no object can not be given a property : JavaScript throws
                                        // there, and that is what is wrong with the column.
                                        Some(
                                            plain @ (Bson::String(_)
                                            | Bson::Int32(_)
                                            | Bson::Int64(_)
                                            | Bson::Double(_)
                                            | Bson::Boolean(_)),
                                        ) => {
                                            let said = format!(
                                                "Cannot create property '{key}' on {} '{}'",
                                                type_of(plain),
                                                to_text(plain)
                                            );
                                            self.threw(&nested.join("."), &Bson::String(said));
                                        }
                                        _ => {}
                                    },
                                    Err(message) => self.threw(&nested.join("."), &message),
                                }
                            }
                        }
                        let data = at(root, &self.place).unwrap_or(&UNDEFINED);
                        let given = if is_blank(data) { None } else { object::get(data, &key).map(Cow::into_owned) };
                        let given = given.filter(|value| !is_blank(value)).unwrap_or(Bson::Undefined);
                        self.validate_one(described, index, &given, root, nested).await?;
                    }
                    nested_schema if is_object(nested_schema) => {
                        // Nothing given for a group of columns : its columns are not asked for.
                        let given = matches!(
                            at(root, &self.place),
                            Some(Bson::Document(object))
                                if object.get(&key).is_some_and(|value| !matches!(value, Bson::Undefined))
                        );
                        if given {
                            self.place.push(Step::Key(key.clone()));
                            let checked = self.validate_values(Some(nested_schema), index, root, nested).await;
                            self.place.pop();
                            checked?;
                        }
                    }
                    _ => {}
                }
                nested.pop();
            }
            Ok(())
        })
    }

    /// The validations of one column for one value (`validateValueOfOneProperty`).
    async fn validate_one(
        &mut self,
        property: &Bson,
        index: usize,
        value: &Bson,
        root: &mut Bson,
        nested: &[String],
    ) -> Outcome<()> {
        let Some(property) = property.as_document() else { return Ok(()) };
        let Some(Bson::Document(validations)) =
            property.get("validations").filter(|validations| is_truthy(validations))
        else {
            return Ok(());
        };
        let field = nested.join(".");
        let field_value = Bson::String(field.clone());
        let kind = property.get("__type").unwrap_or(&UNDEFINED);
        let rule = |name: &str| validations.get(name).filter(|rule| !is_blank(rule));

        if validations.get("required").is_some_and(is_truthy) && is_blank(value) && self.mode == Mode::Save {
            self.error("required", &field, "AM_00001", &[("field", &field_value), ("type", kind)]);
            return Ok(());
        }
        if is_blank(value) {
            return Ok(());
        }

        for (name, kind_of_error, id, id_of_bad_rule, below) in
            [("min", "min", "AM_00002", "AM_00021", true), ("max", "max", "AM_00003", "AM_00022", false)]
        {
            let Some(limit) = rule(name) else { continue };
            match kind.as_str() {
                Some("number") => {
                    let outside = if below { js_less_than(value, limit) } else { js_less_than(limit, value) };
                    if outside {
                        self.error(kind_of_error, &field, id, &[("field", &field_value), ("value", limit)]);
                    }
                }
                Some("date") => {
                    // A value which is no date was refused when it was converted.
                    let Some(limit_millis) = moment::parse_iso(limit) else {
                        self.invalid(&field, id_of_bad_rule, &[("field", &field_value)]);
                        return Ok(());
                    };
                    let outside = moment::parse_iso(value)
                        .is_some_and(|millis| if below { millis < limit_millis } else { millis > limit_millis });
                    if outside {
                        self.error(kind_of_error, &field, id, &[("field", &field_value), ("value", limit)]);
                    }
                }
                _ => {}
            }
        }

        if let (Some("string"), Bson::String(text)) = (kind.as_str(), value) {
            #[expect(clippy::cast_precision_loss, reason = "the length of a text")]
            let length = text.encode_utf16().count() as f64;
            let length = number_value(length);
            if let Some(least) = rule("minLength")
                && js_less_than(&length, least)
            {
                self.error("minLength", &field, "AM_00004", &[("field", &field_value), ("value", least)]);
            }
            if let Some(most) = rule("maxLength")
                && js_less_than(most, &length)
            {
                self.error("maxLength", &field, "AM_00005", &[("field", &field_value), ("value", most)]);
            }
            if let Some(email) = rule("email")
                && !is_email(text)
            {
                self.error("emailNotValid", &field, "AM_00111", &[("field", &field_value), ("value", email)]);
            }
        }

        if let Some(Bson::Array(allowed)) = validations.get("enum")
            && !allowed.is_empty()
            && !allowed.iter().any(|item| strict_equals(item, value))
        {
            let names: Vec<String> = allowed
                .iter()
                .map(|item| match item {
                    Bson::Null => "null".to_owned(),
                    Bson::Undefined => String::new(),
                    other => to_text(other),
                })
                .collect();
            let shown = Bson::String(format!("[{}]", names.join(", ")));
            self.error("enumValidation", &field, "AM_00116", &[("field", &field_value), ("value", &shown)]);
        }

        // The function of the schema has its say after the other validations : nothing it returns is fine, a
        // text is what is wrong, anything else says whether the value is valid.
        if let Some(function) = rule("validatorFun") {
            match self.call(Kind::Validator, function, Some(value), root).await? {
                Ok(Bson::Undefined) => {}
                Ok(Bson::String(said)) if !said.is_empty() => self.threw(&field, &Bson::String(said)),
                Ok(valid) => {
                    if !is_truthy(&valid) {
                        self.invalid(&field, "AM_00087", &[("field", &field_value)]);
                    }
                }
                Err(message) => self.threw(&field, &message),
            }
        }

        // Whether the value is in its column already is asked of the table, by who runs the conversion.
        if rule("unique").is_some() {
            self.unique.push(Unique { at: self.errors.len(), field, value: value.clone(), index });
        }
        Ok(())
    }
}

/// `left < right` of JavaScript : texts are compared as texts, anything else as numbers.
fn js_less_than(left: &Bson, right: &Bson) -> bool {
    let primitive = |value: &Bson| match value {
        Bson::DateTime(date) => {
            #[expect(clippy::cast_precision_loss, reason = "milliseconds since 1970 fit a double exactly")]
            let millis = date.timestamp_millis() as f64;
            Bson::Double(millis)
        }
        other if is_object(other) && !matches!(other, Bson::Null) => Bson::String(to_text(other)),
        other => other.clone(),
    };
    match (primitive(left), primitive(right)) {
        (Bson::String(left), Bson::String(right)) => left.encode_utf16().lt(right.encode_utf16()),
        (left, right) => {
            let number = |value: &Bson| as_number(value).unwrap_or_else(|| am_value::js::value::to_number(value));
            number(&left) < number(&right)
        }
    }
}

/// `isValidEmail`.
fn is_email(text: &str) -> bool {
    static PATTERN: LazyLock<Option<regress::Regex>> = LazyLock::new(|| {
        regress::Regex::new(
            r#"^(([^<>()[\]\\.,;:\s@"]+(\.[^<>()[\]\\.,;:\s@"]+)*)|.(".+"))@((\[[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}\])|(([a-zA-Z\-0-9]+\.)+[a-zA-Z]{2,}))$"#,
        )
        .ok()
    });
    PATTERN.as_ref().is_some_and(|pattern| pattern.find(&text.to_lowercase()).is_some())
}

/// Whether a new row gets a number API Maker counts for a column (`generateValueForAutoIncrement`) : the
/// column asks for one and the row has no value for it. Gives the first number and the step of the column.
fn counter_of(property: &Bson, parent: &Bson, key: &str) -> Option<(f64, f64)> {
    let (Bson::Document(row), Some(property)) = (parent, property.as_document()) else { return None };
    let truthy = |name: &str| property.get(name).is_some_and(is_truthy);
    if truthy("isAutoIncrementByDB") || row.get(key).is_some_and(is_truthy) || truthy("isAutoGenerateByAM") {
        return None;
    }
    let counter = property.get("isAutoIncrementByAM").filter(|counter| is_truthy(counter))?;
    // `_.toNumber(value || 1) || 1`
    let number = |name: &str| {
        let given = counter.as_document().and_then(|counter| counter.get(name)).filter(|given| is_truthy(given));
        given.map(am_value::js::value::to_number).filter(|number| *number != 0.0 && !number.is_nan()).unwrap_or(1.0)
    };
    Some((number("start"), number("step")))
}

/// The numbers a row needs counted, in the order its check asks for them : the walk of `validate_values`,
/// without changing anything.
fn counters_in(properties: &Bson, data: &Bson, nested: &mut Vec<String>, counters: &mut Vec<Counter>) {
    for key in object::keys(properties) {
        let Some(property) = object::get(properties, &key) else { continue };
        nested.push(key.clone());
        match property.as_ref() {
            Bson::Array(of_items) => {
                let first = of_items.first().filter(|first| is_truthy(first) && is_object(first));
                let given = if is_truthy(data) && is_object(data) { object::get(data, &key) } else { None };
                if let (Some(first), Some(Bson::Array(items))) = (first, given.as_deref())
                    && !matches!(first, Bson::Document(property) if property.contains_key("__type"))
                {
                    for item in items {
                        counters_in(first, item, nested, counters);
                    }
                }
            }
            // The check of the row fails here.
            Bson::Null => return,
            described if has_type(described) => {
                if let Some((start, step)) = counter_of(described, data, &key) {
                    counters.push(Counter { path: nested.clone(), start, step });
                }
            }
            nested_schema if is_object(nested_schema) => {
                if is_truthy(data)
                    && let Bson::Document(object) = data
                    && let Some(value) = object.get(&key).filter(|value| !matches!(value, Bson::Undefined))
                {
                    counters_in(nested_schema, value, nested, counters);
                }
            }
            _ => {}
        }
        nested.pop();
    }
}

/// Gives a new row the id API Maker makes for a column (`generateValueForAutoIncrement`, the part without a
/// counter).
fn set_generated(key: &str, property: &Bson, parent: &mut Bson) {
    let (Bson::Document(row), Some(property)) = (parent, property.as_document()) else { return };
    if property.get("isAutoIncrementByDB").is_some_and(is_truthy) || row.get(key).is_some_and(is_truthy) {
        return;
    }
    let Some(generator) = property.get("isAutoGenerateByAM").filter(|generator| is_truthy(generator)) else { return };
    let kind = property.get_str("__type").unwrap_or_default();
    let made = match generator.as_document().and_then(|generator| generator.get_str("valueGeneratorType").ok()) {
        Some("ObjectID") if kind == "string" => Bson::String(ObjectId::new().to_hex()),
        Some("ObjectID") if kind == "objectId" => Bson::ObjectId(ObjectId::new()),
        Some("GUID_UUID") => Bson::String(uuid::Uuid::new_v4().to_string()),
        Some("ULID") => Bson::String(ulid()),
        Some("ShortUUID") => Bson::String(short_id()),
        _ => Bson::Undefined,
    };
    row.insert(key, made);
}

/// Gives a new row the default of a column it has no value for (`generateValueForDefaults`, the part without a
/// function).
fn set_default(key: &str, property: &Bson, parent: &mut Bson) {
    let (Bson::Document(row), Some(property)) = (parent, property.as_document()) else { return };
    let Some(Bson::Document(defaults)) =
        property.get_document("conversions").ok().and_then(|conversions| conversions.get("defaults"))
    else {
        return;
    };
    let Some(default) = defaults.get("defaultValue").filter(|default| !matches!(default, Bson::Undefined)) else {
        return;
    };
    let asks = |name: &str| defaults.get(name).is_some_and(is_truthy);
    let replace = match row.get(key) {
        None | Some(Bson::Undefined) => true,
        Some(Bson::String(text)) => text.is_empty() && asks("shouldReplaceEmptyStringWithDefault"),
        Some(Bson::Null) => asks("shouldReplaceNullWithDefault"),
        Some(_) => false,
    };
    if replace {
        row.insert(key, default.clone());
    }
}

/// The letters of Crockford's base 32, which a ULID is written in.
const ULID_LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// The letters of a short id.
const SHORT_LETTERS: &[u8; 62] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// A ULID, as the `ulid` package makes one : ten letters for the time, sixteen at random.
pub(crate) fn ulid() -> String {
    let mut time = u64::try_from(bson::DateTime::now().timestamp_millis()).unwrap_or(0);
    let mut letters = [b'0'; 26];
    for letter in letters[..10].iter_mut().rev() {
        *letter = ULID_LETTERS[(time % 32) as usize];
        time /= 32;
    }
    let random = uuid::Uuid::new_v4();
    for (letter, byte) in letters[10..].iter_mut().zip(random.as_bytes()) {
        *letter = ULID_LETTERS[usize::from(*byte) % 32];
    }
    String::from_utf8_lossy(&letters).into_owned()
}

/// Twelve letters and digits at random (`generate_ShortLUID`).
pub(crate) fn short_id() -> String {
    let random = uuid::Uuid::new_v4();
    let letters: Vec<u8> =
        random.as_bytes().iter().take(12).map(|byte| SHORT_LETTERS[usize::from(*byte) % 62]).collect();
    String::from_utf8_lossy(&letters).into_owned()
}

#[cfg(test)]
mod tests {
    use bson::bson;
    use futures_util::FutureExt as _;

    use super::*;
    use crate::engine::Family;

    /// What a conversion gives when nothing it asked for had to be waited for.
    fn at_once<T>(conversion: impl Future<Output = T>) -> T {
        conversion.now_or_never().expect("nothing to wait for")
    }

    /// Functions of a schema as a test writes them : the text of a function names what it does.
    struct Written;

    impl Functions for Written {
        fn call<'a>(&'a self, call: Call<'a>) -> BoxFuture<'a, Outcome<Called>> {
            let returned = |output: Bson| Called::Returned { output, changed: Document::new(), removed: Vec::new() };
            let text = |value: Option<&Bson>| value.and_then(Bson::as_str).unwrap_or_default().to_owned();
            let column = |name: &str| call.row.as_document().and_then(|row| row.get(name)).cloned();
            let code = call.function.as_document().and_then(|function| function.get_str("code").ok());
            let called = match code.unwrap_or_default() {
                "upper" => returned(Bson::String(text(call.value).to_uppercase())),
                "no admin" if text(call.value) == "ADMIN" => Called::Threw(bson!("You can not save 'ADMIN'")),
                "no admin" => returned(bson!(true)),
                "says" => returned(bson!("not like this")),
                "refuses" => returned(bson!(false)),
                "nothing" => returned(Bson::Undefined),
                "throws a text" => Called::Threw(Bson::Undefined),
                "full name" => {
                    let both = [column("first"), column("last")].map(|part| text(part.as_ref()));
                    returned(Bson::String(both.join(" ")))
                }
                "sets seen" => Called::Returned {
                    output: call.value.cloned().unwrap_or(Bson::Undefined),
                    changed: doc! { "seen": text(column("name").as_ref()) },
                    removed: vec!["draft".to_owned()],
                },
                "kind" => returned(Bson::String(format!("{:?} {}", call.kind, call.kind.name()))),
                other => panic!("no such function : {other}"),
            };
            Box::pin(std::future::ready(Ok(called)))
        }
    }

    fn function(code: &str) -> Bson {
        bson!({ "code": code, "hash": "1" })
    }

    /// The answer of a call which waits, and who is told.
    type Answer = (Outcome<Called>, tokio::sync::oneshot::Sender<Outcome<Called>>);

    /// The same functions, called when the calls which wait are made together : how many each time is kept.
    #[derive(Default)]
    struct Waits {
        waiting: parking_lot::Mutex<Vec<Answer>>,
        made: parking_lot::Mutex<Vec<usize>>,
    }

    impl Functions for Waits {
        fn call<'a>(&'a self, call: Call<'a>) -> BoxFuture<'a, Outcome<Called>> {
            let (tell, told) = tokio::sync::oneshot::channel();
            self.waiting.lock().push((at_once(Written.call(call)), tell));
            Box::pin(async move { told.await.expect("the call is made") })
        }
    }

    impl Together for Waits {
        fn has_waiting(&self) -> bool {
            !self.waiting.lock().is_empty()
        }

        fn make(&self) -> BoxFuture<'_, ()> {
            let waiting = std::mem::take(&mut *self.waiting.lock());
            self.made.lock().push(waiting.len());
            for (answer, tell) in waiting {
                let _ = tell.send(answer);
            }
            Box::pin(std::future::ready(()))
        }

        fn as_functions(&self) -> &dyn Functions {
            self
        }
    }

    fn with_functions(schema: &Document, mode: Mode, row: Bson) -> Result<Bson, Vec<ResponseError>> {
        let table = Table { schema, family: Family::Documents };
        let mut row = row;
        match at_once(rows(table, mode, &mut row, With { functions: Some(&Written), secret: None, json: &[] })) {
            Ok(()) => Ok(row),
            Err(Thrown::Errors(errors)) => Err(errors),
            Err(other) => panic!("errors for the client, not {other:?}"),
        }
    }

    fn customers() -> Document {
        doc! {
            "collectionName": "customers",
            "properties": {
                "_id": "objectId",
                "customer_id": { "__type": "number", "validations": { "required": true, "min": 1 } },
                "first_name": { "__type": "string", "validations": { "required": true, "maxLength": 5 }, "conversions": { "trim": true } },
                "status": { "__type": "string", "validations": { "enum": ["new", "active"] }, "conversions": { "defaults": { "defaultValue": "new" } } },
                "guid": { "__type": "string", "isAutoGenerateByAM": { "valueGeneratorType": "ULID" } },
                "created": "date",
                "address": { "city": { "__type": "string", "validations": { "required": true } } },
                "tags": ["string"],
            },
        }
    }

    fn converted(mode: Mode, row: Bson) -> Result<Bson, Vec<ResponseError>> {
        let schema = customers();
        let table = Table { schema: &schema, family: Family::Documents };
        let mut row = row;
        match at_once(rows(table, mode, &mut row, With::default())) {
            Ok(()) => Ok(row),
            Err(Thrown::Errors(errors)) => Err(errors),
            Err(other) => panic!("errors for the client, not {other:?}"),
        }
    }

    #[test]
    fn a_new_row_gets_types_conversions_defaults_and_ids() {
        let row = bson!({ "customer_id": "12", "first_name": "  Tom ", "created": "2020-01-02T03:04:05.678Z", "tags": [1, "a"] });
        let Bson::Document(row) = converted(Mode::Save, row).expect("valid") else { panic!("a row") };
        assert_eq!(row.get("customer_id"), Some(&bson!(12)));
        assert_eq!(row.get_str("first_name").ok(), Some("Tom"));
        assert_eq!(row.get_str("status").ok(), Some("new"));
        assert_eq!(row.get("created"), Some(&Bson::DateTime(bson::DateTime::from_millis(1_577_934_245_678))));
        assert_eq!(row.get("tags"), Some(&bson!(["1", "a"])));
        assert_eq!(row.get_str("guid").map(str::len).ok(), Some(26));
    }

    #[test]
    fn what_is_wrong_with_a_row_is_answered_together() {
        let errors =
            converted(Mode::Save, bson!({ "customer_id": 0, "first_name": "Alexander", "status": "old", "nope": 1 }))
                .expect_err("refused");
        let kinds: Vec<&str> = errors.iter().filter_map(|error| error.get_str("type").ok()).collect();
        assert_eq!(kinds, ["schemaKeyNotFound", "min", "maxLength", "enumValidation"]);
        assert_eq!(errors[1].get_str("message").ok(), Some("Please provide minimum '1' for 'customer_id' field."));
        assert_eq!(
            errors[3].get_str("message").ok(),
            Some("Property 'status' should have any value from [new, active].")
        );
    }

    #[test]
    fn an_update_asks_for_nothing_which_is_not_given() {
        assert_eq!(
            converted(Mode::Update, bson!({ "first_name": " Li " })).expect("valid"),
            bson!({ "first_name": "Li" })
        );
        let errors = converted(Mode::Save, bson!({ "first_name": "Li" })).expect_err("refused");
        assert_eq!(errors[0].get_str("type").ok(), Some("required"));
        assert_eq!(errors[0].get_str("field").ok(), Some("customer_id"));
        // The columns of a group which is given are asked for.
        let errors =
            converted(Mode::Save, bson!({ "customer_id": 1, "first_name": "Li", "address": {} })).expect_err("refused");
        assert_eq!(errors[0].get_str("field").ok(), Some("address.city"));
    }

    #[test]
    fn a_schema_says_whether_values_have_to_be_unique() {
        let of = |property: Bson| doc! { "properties": { "of": { "email": property } } };
        assert!(has_unique(&of(bson!({ "__type": "string", "validations": { "unique": true } }))));
        assert!(!has_unique(&of(bson!({ "__type": "string", "validations": { "maxLength": 5 } }))));
        assert!(!has_unique(&doc! { "properties": { "email": "string" }, "validations": [] }));
        // Several columns together.
        let together = doc! { "properties": { "email": "string" }, "validations": [{ "paths": ["email", "of"] }] };
        assert!(has_unique(&together));
    }

    #[test]
    fn a_schema_names_its_version_column() {
        let unique = doc! { "properties": { "a": { "__type": "string", "validations": { "unique": true } } } };
        let controlled =
            doc! { "properties": { "a": "string" }, "calculated": { "concurrencyControlField": "version" } };
        // A table with a version column : an update by id checks the version itself.
        assert_eq!(version_column(&controlled), Some("version"));
        assert_eq!(version_column(&unique), None);
        assert_eq!(version_column(&doc! { "calculated": { "concurrencyControlField": "" } }), None);
    }

    #[test]
    fn unique_values_are_handed_to_who_asks_the_table() {
        let schema = doc! {
            "collectionName": "users",
            "properties": {
                "email": { "__type": "string", "validations": { "unique": true, "maxLength": 3 } },
                "name": { "__type": "string", "validations": { "required": true } },
            },
        };
        let table = Table { schema: &schema, family: Family::Documents };
        let mut conversion = Conversion::new(table, Mode::Save, With::default()).expect("a schema with columns");
        let mut row = bson!({ "email": "a@b.co" });
        let unique = at_once(conversion.row(&mut row, 2)).expect("looked at");
        // The error of the unique value belongs between the one of its own column and the one of the next.
        assert_eq!(unique, [Unique { at: 1, field: "email".to_owned(), value: bson!("a@b.co"), index: 2 }]);
        let error = conversion.unique_error(&unique[0]);
        assert_eq!(
            error.get_str("message").ok(),
            Some("Please provide unique value 'a@b.co' for key 'email' in data index '2'.")
        );
        conversion.refuse_at(unique[0].at, vec![error]);
        let Err(Thrown::Errors(errors)) = conversion.finish() else { panic!("refused") };
        let kinds: Vec<&str> = errors.iter().filter_map(|error| error.get_str("type").ok()).collect();
        assert_eq!(kinds, ["maxLength", "unique", "required"]);
    }

    #[test]
    fn numbers_are_counted_for_the_rows_which_have_none() {
        let schema = doc! {
            "collectionName": "orders",
            "properties": {
                "order_id": { "__type": "number", "isAutoIncrementByAM": { "start": 100, "step": "5" }, "validations": { "max": 110 } },
                "name": "string",
                "lines": [{ "line": { "__type": "number", "isAutoIncrementByAM": true } }],
            },
        };
        let table = Table { schema: &schema, family: Family::Documents };
        let mut conversion = Conversion::new(table, Mode::Save, With::default()).expect("a schema with columns");
        let mut row = bson!({ "name": "a", "lines": [{}, { "line": 7 }, { "line": "0" }] });
        let counters = at_once(conversion.convert(&mut row)).expect("converted");
        let line = || vec!["lines".to_owned(), "line".to_owned()];
        assert_eq!(
            counters,
            [
                Counter { path: vec!["order_id".to_owned()], start: 100.0, step: 5.0 },
                Counter { path: line(), start: 1.0, step: 1.0 },
                Counter { path: line(), start: 1.0, step: 1.0 },
            ]
        );
        let counted = [115.0, 1.0, 2.0].map(|number| Counted { number, errors: Vec::new() }).to_vec();
        assert!(at_once(conversion.validate(&mut row, 0, counted)).expect("checked").is_empty());
        assert_eq!(
            row,
            bson!({ "name": "a", "lines": [{ "line": 1 }, { "line": 7 }, { "line": 2 }], "order_id": 115 })
        );
        // The number which was counted is checked like one which was given.
        let Err(Thrown::Errors(errors)) = conversion.finish() else { panic!("refused") };
        assert_eq!(errors[0].get_str("type").ok(), Some("max"));

        // A row which is updated gets no number.
        let mut conversion = Conversion::new(table, Mode::Update, With::default()).expect("a schema with columns");
        assert!(at_once(conversion.convert(&mut bson!({ "name": "a" }))).expect("converted").is_empty());
    }

    #[test]
    fn a_function_makes_what_is_stored_of_a_value() {
        let schema = doc! {
            "collectionName": "countries",
            "properties": {
                "name": { "__type": "string", "conversions": { "trim": true, "conversionFun": function("upper") } },
                "codes": [{ "__type": "string", "conversions": { "conversionFun": function("upper") } }],
                "capital": { "name": { "__type": "string", "conversions": { "conversionFun": function("upper") } } },
                "cities": [{ "name": { "__type": "string", "conversions": { "conversionFun": function("upper") } } }],
                "plain": "string",
            },
        };
        let row = bson!({
            "name": " india ", "codes": ["in", "ind"], "capital": { "name": "delhi" },
            "cities": [{ "name": "surat" }, { "name": "pune" }], "plain": 5,
        });
        assert_eq!(
            with_functions(&schema, Mode::Update, row).expect("valid"),
            bson!({
                "name": "INDIA", "codes": ["IN", "IND"], "capital": { "name": "DELHI" },
                "cities": [{ "name": "SURAT" }, { "name": "PUNE" }], "plain": "5",
            })
        );
        // Without who calls the functions, the row needs what is not done here.
        let table = Table { schema: &schema, family: Family::Documents };
        let outcome = at_once(rows(table, Mode::Update, &mut bson!({ "name": "a" }), With::default()));
        assert_eq!(outcome, Err(Thrown::NotDone("functions of a schema")));
    }

    #[test]
    fn a_function_says_whether_a_value_is_valid() {
        let column = |code: &str| bson!({ "__type": "string", "validations": { "maxLength": 5, "validatorFun": function(code) } });
        let schema = doc! {
            "collectionName": "users",
            "properties": {
                "name": column("no admin"), "said": column("says"), "refused": column("refuses"),
                "fine": column("nothing"), "thrown": column("throws a text"), "tags": [column("no admin")],
            },
        };
        let row = bson!({
            "name": "ADMIN", "said": "a", "refused": "b", "fine": "c", "thrown": "d", "tags": ["x", "ADMIN"],
        });
        let errors = with_functions(&schema, Mode::Save, row).expect_err("refused");
        let said: Vec<(&str, &str)> = errors
            .iter()
            .map(|error| (error.get_str("field").unwrap_or_default(), error.get_str("message").unwrap_or_default()))
            .collect();
        assert_eq!(
            said,
            [
                ("name", "You can not save 'ADMIN'"),
                ("said", "not like this"),
                ("refused", "Please provide valid value in refused."),
                // What was thrown had no message.
                ("thrown", ""),
                ("tags", "You can not save 'ADMIN'"),
            ]
        );
        assert!(errors.iter().all(|error| error.get_str("type").ok() == Some("invalidValue")));
        // The function has its say after the other validations, and not for a column without a value.
        let errors = with_functions(&schema, Mode::Save, bson!({ "name": "ADMINISTRATOR" })).expect_err("refused");
        let kinds: Vec<&str> = errors.iter().filter_map(|error| error.get_str("type").ok()).collect();
        assert_eq!(kinds, ["maxLength"]);
        assert_eq!(with_functions(&schema, Mode::Save, bson!({ "fine": "c" })).expect("valid"), bson!({ "fine": "c" }));
    }

    #[test]
    fn functions_make_what_a_row_lacks_and_see_the_row() {
        let schema = doc! {
            "collectionName": "people",
            "properties": {
                "first": "string",
                "last": "string",
                "full": { "__type": "string", "conversions": { "conversionFun": function("full name") } },
                "label": { "__type": "string", "conversions": { "defaults": { "defaultFun": function("full name") } } },
                "kind": { "__type": "string", "conversions": { "conversionFun": function("kind") } },
                "none": { "__type": "string", "conversions": { "conversionFun": function("nothing") } },
            },
        };
        // The default is made for every new row, the conversion of nothing for a row without the column.
        assert_eq!(
            with_functions(&schema, Mode::Save, bson!({ "first": "Ada", "last": "Byron", "label": "x" }))
                .expect("valid"),
            bson!({ "first": "Ada", "last": "Byron", "label": "Ada Byron", "full": "Ada Byron", "kind": "ConversionOfNothing conversionFun" })
        );
        // A row which is updated gets no default.
        assert_eq!(
            with_functions(&schema, Mode::Update, bson!({ "first": "Ada", "kind": "a" })).expect("valid"),
            bson!({ "first": "Ada", "kind": "Conversion conversionFunc", "full": "Ada " })
        );
    }

    #[test]
    fn a_function_can_change_the_row_it_is_handed() {
        let schema = doc! {
            "collectionName": "notes",
            "properties": {
                "name": { "__type": "string", "conversions": { "conversionFun": function("sets seen") } },
                "draft": "boolean",
                "seen": { "__type": "string", "validations": { "maxLength": 2 } },
            },
        };
        // What the function put into the row is checked like what was sent, and what it removed is gone.
        let errors = with_functions(&schema, Mode::Save, bson!({ "name": "abc", "draft": true })).expect_err("refused");
        assert_eq!(errors[0].get_str("type").ok(), Some("maxLength"));
        assert_eq!(errors[0].get_str("field").ok(), Some("seen"));
        assert_eq!(
            with_functions(&schema, Mode::Save, bson!({ "draft": true, "name": "ab" })).expect("valid"),
            bson!({ "name": "ab", "seen": "ab" })
        );
        // A column which is removed before its turn came has its turn all the same : it is there, with nothing.
        assert_eq!(
            with_functions(&schema, Mode::Save, bson!({ "name": "ab", "draft": true })).expect("valid"),
            bson!({ "name": "ab", "seen": "ab", "draft": Bson::Undefined })
        );
    }

    #[test]
    fn a_column_is_stored_encrypted_or_hashed() {
        let keys = doc! {
            "common": { "encryptionAlgorithm": "aes", "secret": "s3cret", "hashingAlgorithm": "SHA256", "nonce": "n0nce" },
            "mine": { "algorithm": "RC4", "pass": "other", "odd": "ROT13" },
        };
        let schema = doc! { "collectionName": "users", "properties": {
            "id": "number",
            "password": { "__type": "string", "conversions": { "encryption": true } },
            "pin": { "__type": "string", "conversions": { "hashing": true } },
            "token": { "__type": "string", "conversions": { "encryption": { "encryptionAlgorithm": "mine.algorithm", "secret": "mine.pass" } } },
            "both": { "__type": "string", "conversions": { "trim": true, "encryption": true, "hashing": true } },
            "shown": { "__type": "string", "conversions": { "encryption": { "sendingTo": "USER" } } },
            "codes": [{ "__type": "string", "conversions": { "hashing": true } }],
            "count": { "__type": "number", "conversions": { "hashing": true } },
            "odd": { "__type": "string", "conversions": { "encryption": { "encryptionAlgorithm": "mine.odd" } } },
            "own": { "__type": "string", "conversions": { "hashing": { "hashingAlgorithm": "common.hashingAlgorithm" } } },
        } };
        let table = Table { schema: &schema, family: Family::Documents };
        let secured = |row: Bson, secret: Option<Secret<'_>>| {
            let mut row = row;
            match at_once(rows(table, Mode::Save, &mut row, With { functions: None, secret, json: &[] })) {
                Ok(()) => Ok(row),
                Err(thrown) => Err(thrown),
            }
        };
        let with_keys = Some(Secret::Keys(Some(&keys)));
        let hash = |text: &str| am_crypto::hash::hmac_sha256_hex(b"n0nce", text.as_bytes());

        let row = bson!({
            "id": 1, "password": "pw", "pin": "1234", "token": "t", "both": " b ", "shown": "x",
            "codes": ["a", "b"], "count": "5",
        });
        let Ok(Bson::Document(row)) = secured(row, with_keys) else { panic!("valid") };
        let text = |name: &str| row.get_str(name).unwrap_or_default();
        // What is stored is what the Node.js backend reads back : the format of CryptoJS with a passphrase.
        assert!(text("password").starts_with("U2FsdGVkX1"));
        assert_eq!(passphrase::decrypt(Cipher::Aes, text("password"), "s3cret").ok().as_deref(), Some("pw"));
        assert_eq!(passphrase::decrypt(Cipher::Rc4, text("token"), "other").ok().as_deref(), Some("t"));
        assert_eq!(text("pin"), hash("1234"));
        // Encrypted, and then the hash of that.
        assert_eq!(text("both").len(), 64);
        assert_ne!(text("both"), hash("b"));
        // A column which is secured on its way to the caller is emptied on its way to the table.
        assert_eq!(row.get("shown"), Some(&bson!("")));
        assert_eq!(row.get("codes"), Some(&bson!([hash("a"), hash("b")])));
        assert_eq!(row.get("count"), Some(&bson!(5)));

        // Nothing is stored as it is.
        assert_eq!(secured(bson!({ "id": 1, "password": null }), with_keys), Ok(bson!({ "id": 1, "password": null })));
        // What is wrong with the secret is what is wrong with the column, which gets nothing.
        let wrong = |row: Bson, secret: Option<Secret<'_>>| match secured(row, secret) {
            Err(Thrown::Errors(errors)) => errors
                .iter()
                .map(|error| {
                    (
                        error.get_str("field").unwrap_or_default().to_owned(),
                        error.get_str("message").unwrap_or_default().to_owned(),
                    )
                })
                .collect::<Vec<_>>(),
            other => panic!("errors, not {other:?}"),
        };
        assert_eq!(wrong(bson!({ "id": 1, "password": "pw" }), Some(Secret::Missing)).len(), 1);
        let nothing = doc! {};
        let said = wrong(bson!({ "id": 1, "password": "pw", "pin": "1" }), Some(Secret::Keys(Some(&nothing))));
        assert_eq!(
            said.iter().map(|(field, _)| field.as_str()).collect::<Vec<_>>(),
            ["password", "password", "pin", "pin"]
        );
        assert_eq!(wrong(bson!({ "id": 1, "odd": "x" }), with_keys).len(), 1);
        // A column which names its own keys for its hash has no passphrase without one of them.
        assert_eq!(wrong(bson!({ "id": 1, "own": "x" }), with_keys).len(), 1);
        // An algorithm which does not do what is asked gives nothing.
        let swapped = doc! { "common": { "encryptionAlgorithm": "SHA256", "secret": "s", "hashingAlgorithm": "AES" } };
        assert_eq!(
            secured(bson!({ "id": 1, "password": "pw", "pin": "1" }), Some(Secret::Keys(Some(&swapped)))),
            Ok(bson!({ "id": 1, "password": Bson::Undefined, "pin": Bson::Undefined }))
        );
        // Without the secret of the account the row needs what is not done here.
        assert_eq!(secured(bson!({ "id": 1, "pin": "1" }), None), Err(Thrown::NotDone("encrypted or hashed columns")));
        assert_eq!(secured(bson!({ "id": 1 }), None), Ok(bson!({ "id": 1 })));
    }

    #[test]
    fn rows_are_converted_side_by_side_and_their_functions_called_together() {
        let schema = doc! {
            "collectionName": "users",
            "properties": {
                "id": "number",
                "name": { "__type": "string", "validations": { "validatorFun": function("no admin") }, "conversions": { "conversionFun": function("upper") } },
                "tags": [{ "__type": "string", "conversions": { "conversionFun": function("upper") } }],
            },
        };
        assert!(side_by_side(&schema));
        let table = Table { schema: &schema, family: Family::Documents };
        let waits = Waits::default();
        let mut rows = vec![
            bson!({ "id": "1", "name": "ada" }),
            bson!({ "id": "2", "name": "bob", "tags": ["x", "y"] }),
            bson!({ "id": "3" }),
        ];
        at_once(rows_side_by_side(table, Mode::Save, &mut rows, &waits, None, &[])).expect("valid");
        assert_eq!(
            rows,
            [
                bson!({ "id": 1, "name": "ADA" }),
                bson!({ "id": 2, "name": "BOB", "tags": ["X", "Y"] }),
                // The row has no name : the function of the column is called with nothing for it.
                bson!({ "id": 3, "name": "" }),
            ]
        );
        // What the rows ask for at the same time is asked at once : 7 calls on 4 ways to the runner.
        assert_eq!(*waits.made.lock(), [3, 2, 1, 1]);

        // What is wrong with the first row which is refused is the answer.
        let waits = Waits::default();
        let mut rows = vec![
            bson!({ "id": 1, "name": "ok" }),
            bson!({ "id": "x", "name": "admin" }),
            bson!({ "id": 3, "name": "admin" }),
            bson!({ "nope": 1 }),
        ];
        let Err(Thrown::Errors(errors)) = at_once(rows_side_by_side(table, Mode::Save, &mut rows, &waits, None, &[]))
        else {
            panic!("refused")
        };
        let said: Vec<(&str, &str)> = errors
            .iter()
            .map(|error| (error.get_str("field").unwrap_or_default(), error.get_str("message").unwrap_or_default()))
            .collect();
        assert_eq!(said.len(), 2);
        assert_eq!(said[0].0, "id");
        assert_eq!(said[1], ("name", "You can not save 'ADMIN'"));

        // More rows than go side by side at once.
        let waits = Waits::default();
        let mut rows: Vec<Bson> = (0..300).map(|id| bson!({ "id": id, "name": "n" })).collect();
        at_once(rows_side_by_side(table, Mode::Save, &mut rows, &waits, None, &[])).expect("valid");
        assert!(rows.iter().all(|row| row.as_document().and_then(|row| row.get_str("name").ok()) == Some("N")));
        assert_eq!(*waits.made.lock(), [128, 128, 128, 128, 44, 44]);
    }

    #[test]
    fn only_rows_which_ask_nothing_of_their_table_go_side_by_side() {
        let with = |property: Bson| doc! { "properties": { "id": "number", "a": property } };
        let function = function("upper");
        assert!(!side_by_side(&with(bson!({ "__type": "string" }))));
        assert!(side_by_side(&with(
            bson!({ "__type": "string", "conversions": { "defaults": { "defaultFun": function.clone() } } })
        )));
        assert!(side_by_side(&with(
            bson!([{ "b": { "__type": "string", "validations": { "validatorFun": function.clone() } } }])
        )));
        let unique = bson!({ "__type": "string", "validations": { "validatorFun": function.clone(), "unique": true } });
        assert!(!side_by_side(&with(unique)));
        let counted = doc! { "properties": {
            "id": { "__type": "number", "isAutoIncrementByAM": true },
            "a": { "__type": "string", "validations": { "validatorFun": function } },
        } };
        assert!(!side_by_side(&counted));

        // A row of another table in place of its id is saved there, row after row.
        let refers = doc! { "properties": {
            "id": "number",
            "city": { "__type": "number", "collection": "cities" },
            "visits": [{ "place": { "__type": "objectId", "table": "places" }, "at": "date" }],
            "tags": [{ "__type": "string", "collection": "tags" }],
        } };
        let id = ObjectId::new();
        assert!(!hold_rows(
            &refers,
            &[bson!({ "id": 1, "city": 5, "visits": [{ "place": id }, { "place": "x" }], "tags": ["a"] })]
        ));
        assert!(!hold_rows(&refers, &[bson!({ "id": 1, "city": null, "visits": null }), bson!(5), bson!({})]));
        assert!(hold_rows(&refers, &[bson!({ "id": 1 }), bson!({ "city": { "name": "Surat" } })]));
        assert!(hold_rows(&refers, &[bson!({ "visits": [{ "place": id }, { "place": { "name": "Fort" } }] })]));
        assert!(hold_rows(&refers, &[bson!({ "tags": ["a", { "name": "b" }] })]));
        assert!(!hold_rows(&doc! { "properties": { "id": "number" } }, &[bson!({ "id": { "a": 1 } })]));
    }

    #[test]
    fn the_id_of_a_row_saved_elsewhere_goes_through_the_function_of_its_column() {
        let schema = doc! {
            "collectionName": "orders",
            "properties": {
                "customer": { "__type": "string", "collection": "customers", "conversions": { "conversionFun": function("upper") } },
            },
        };
        let table = Table { schema: &schema, family: Family::Documents };
        let with = With { functions: Some(&Written), secret: None, json: &[] };
        let mut conversion = Conversion::new(table, Mode::Save, with).expect("a schema with columns");
        let mut row = bson!({ "customer": { "name": "Ada" } });
        at_once(conversion.convert(&mut row)).expect("converted");
        let others = conversion.other_rows();
        assert_eq!(others.len(), 1);
        assert_eq!((others[0].field.as_str(), others[0].then.is_some()), ("customer", true));
        at_once(conversion.saved_other(&mut row, &others[0], bson!("abc"))).expect("put");
        assert_eq!(row, bson!({ "customer": "ABC" }));
    }

    #[test]
    fn a_list_on_a_virtual_field_is_a_row_of_the_other_table_for_each_object() {
        let schema = doc! {
            "collectionName": "customers",
            "properties": {
                "name": "string",
                "orders": {
                    "__type": "number", "isVirtualField": true, "instance": "mysql", "database": "sales", "table": "orders",
                    "s_columnVirtualLinker": "id", "t_columnVirtualLinker": "customer_id",
                },
            },
        };
        let table = Table { schema: &schema, family: Family::Sql };
        let mut conversion = Conversion::new(table, Mode::Save, With::default()).expect("a schema with columns");
        let mut row = bson!({ "name": "Meera", "orders": [{ "order_no": "A" }, { "order_no": "B" }] });
        at_once(conversion.convert(&mut row)).expect("converted");
        assert!(!conversion.has_errors());
        // The list is no column of the table : it goes, and each object waits to be saved in the other table.
        assert_eq!(row, bson!({ "name": "Meera" }));
        let others = conversion.other_rows();
        assert_eq!(others.len(), 2);
        assert!(others.iter().all(|other| other.is_virtual));
        assert_eq!(others[1].row, bson!({ "order_no": "B" }));

        // A list on a column which is not virtual is still refused.
        let plain = doc! { "collectionName": "customers", "properties": { "name": "string" } };
        let table = Table { schema: &plain, family: Family::Sql };
        let mut conversion = Conversion::new(table, Mode::Save, With::default()).expect("a schema with columns");
        let mut row = bson!({ "name": ["a", "b"] });
        at_once(conversion.convert(&mut row)).expect("converted");
        assert!(conversion.has_errors());
    }

    #[test]
    fn the_rows_of_virtual_fields_name_their_field_in_the_order_of_the_row() {
        // The virtual fields name no column to link by : the rows are linked once the row is saved (master save).
        let schema = doc! {
            "collectionName": "customers",
            "properties": {
                "name": "string",
                "orders": { "__type": "number", "isVirtualField": true, "table": "orders" },
                "notes": [{ "__type": "number", "isVirtualField": true, "table": "notes" }],
                "address": {
                    "city": "string",
                    "visits": { "__type": "number", "isVirtualField": true, "table": "visits" },
                },
                "agent_id": { "__type": "number", "table": "agents" },
            },
        };
        let table = Table { schema: &schema, family: Family::Sql };
        let mut conversion = Conversion::new(table, Mode::Save, With::default()).expect("a schema with columns");
        let mut row = bson!({
            "orders": { "order_no": "A" },
            "name": "Meera",
            "notes": [{ "text": "first" }, { "text": "second" }],
            "address": { "city": "Pune", "visits": [{ "day": 1 }] },
            "agent_id": { "name": "Ravi" },
        });
        at_once(conversion.convert(&mut row)).expect("converted");
        assert!(!conversion.has_errors());
        // The virtual fields are no columns of the table ; the place of the id of the agent waits for its row.
        let columns: Vec<&String> = row.as_document().map(|row| row.keys().collect()).unwrap_or_default();
        assert_eq!(columns, ["name", "address", "agent_id"]);
        assert_eq!(row.as_document().and_then(|row| row.get("address")), Some(&bson!({ "city": "Pune" })));
        let others = conversion.other_rows();
        let found: Vec<(String, bool, Bson)> =
            others.iter().map(|other| (other.column(), other.is_virtual, other.row.clone())).collect();
        assert_eq!(
            found,
            [
                ("orders".to_owned(), true, bson!({ "order_no": "A" })),
                ("notes".to_owned(), true, bson!({ "text": "first" })),
                ("notes".to_owned(), true, bson!({ "text": "second" })),
                ("address.visits".to_owned(), true, bson!({ "day": 1 })),
                ("agent_id".to_owned(), false, bson!({ "name": "Ravi" })),
            ]
        );
    }

    #[test]
    fn a_column_which_holds_json_takes_a_list_as_its_json_text() {
        let schema = doc! {
            "collectionName": "items",
            "properties": {
                "doc": "string",
                "settings": { "__type": "string", "validations": { "required": true } },
                "name": "string",
                "address": { "doc": "string" },
            },
        };
        let table = Table { schema: &schema, family: Family::Sql };
        let json = ["doc".to_owned(), "settings".to_owned()];
        let with = With { json: &json, ..With::default() };
        for mode in [Mode::Save, Mode::Update] {
            let mut row = bson!({ "doc": [1, "two", { "three": null }], "settings": [] });
            at_once(rows(table, mode, &mut row, with)).expect("converted");
            // As an object is : its JSON text, which the column reads.
            assert_eq!(row, bson!({ "doc": "[1,\"two\",{\"three\":null}]", "settings": "[]" }));
        }

        // A column which holds texts, and a property of an object of the same name, still refuse a list.
        for mut row in
            [bson!({ "settings": "{}", "name": ["a"] }), bson!({ "settings": "{}", "address": { "doc": [1] } })]
        {
            let Err(Thrown::Errors(errors)) = at_once(rows(table, Mode::Save, &mut row, with)) else {
                panic!("a list refused")
            };
            assert_eq!(errors.len(), 1);
            assert_eq!(errors[0].get_str("type").ok(), Some("invalidValue"));
            assert!(
                errors[0]
                    .get_str("message")
                    .is_ok_and(|said| said.ends_with("should be array in schema as data is in array."))
            );
        }
        // Without the columns of the table, a list is refused as the Node.js backend refuses it.
        let mut row = bson!({ "doc": [1], "settings": "{}" });
        assert!(matches!(at_once(rows(table, Mode::Save, &mut row, With::default())), Err(Thrown::Errors(_))));
    }

    #[test]
    fn ids_are_made_in_their_forms() {
        assert_eq!(ulid().len(), 26);
        assert!(ulid().bytes().all(|letter| ULID_LETTERS.contains(&letter)));
        assert_eq!(short_id().len(), 12);
        assert!(js_less_than(&bson!(1), &bson!("2")));
        assert!(!js_less_than(&bson!("abc"), &bson!(5)));
        assert!(js_less_than(&bson!("a"), &bson!("b")));
        assert!(is_email("a@b.co"));
        assert!(!is_email("not an email"));
    }
}
