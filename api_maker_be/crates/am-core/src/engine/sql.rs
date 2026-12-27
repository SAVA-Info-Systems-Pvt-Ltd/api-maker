//! What a database which is asked in SQL has to say for itself.
//!
//! The APIs make a query object of a request, the builder ([`am_sql`]) gives the statement for the
//! [`Dialect`] of the database, and the [`SqlDriver`] of the database runs it (`instance/sql.rs`). A driver
//! must say how a table is named and how a statement is run. Everything else has a provided method which does
//! what most SQL databases do : a driver overrides the ones its database does in its own way.

use am_sql::{Built, Dialect, Options};
use am_value::js::value::is_truthy;
use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;

use crate::app::App;
use crate::error::{Exception, Outcome, ResponseError, Thrown};
use crate::instance::schema;
use crate::request::AmData;
use crate::response::Rendered;
use crate::rows::Bunches;
use crate::written::Written;

/// A statement which writes, for the methods of a driver which shape it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Write {
    /// Rows are inserted. `of_insert_api` : by the API which inserts, whose answer is the rows as they are in
    /// the table afterwards. Not so for the row an update inserts because it was not there (`upsert`).
    Insert {
        #[allow(missing_docs, reason = "see the variant")]
        of_insert_api: bool,
    },
    /// The row with an id is changed.
    UpdateOne,
    /// The rows a query matches are changed.
    UpdateMany,
    /// The row with an id is removed : one row at most, also when several have the value.
    DeleteOne,
    /// The rows a query matches are removed.
    DeleteMany,
}

/// A statement which inserts rows, ready to be sent.
pub struct Insert {
    /// The statement.
    pub statement: Built,
    /// Whether it is the one of the API which inserts, see [`Write::Insert`].
    pub of_insert_api: bool,
    /// What the driver which made the statement needs to send it, when the statement alone is not all of it
    /// (the rows of a batch).
    pub plan: Option<Box<dyn std::any::Any + Send + Sync>>,
}

impl std::fmt::Debug for Insert {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Insert")
            .field("statement", &self.statement)
            .field("of_insert_api", &self.of_insert_api)
            .field("plan", &self.plan.is_some())
            .finish()
    }
}

/// What an insert gave : the rows for the answer when the database told them, else what finds them.
#[derive(Debug, Clone, PartialEq)]
pub enum Inserted {
    /// The answer : rows the statement gave back, or what the driver says about it.
    Answer(Bson),
    /// The values of the primary key of the rows which were inserted : the rows are read by them.
    Ids(Vec<Bson>),
}

/// Rows written as a JSON list of this form.
#[must_use]
pub fn rendered(rows: Vec<Bson>, form: am_value::json::raw::Form) -> Rendered {
    let mut json = Vec::with_capacity(1024);
    let count = rows.len();
    match form {
        am_value::json::raw::Form::Json => am_value::json::write_array(&mut json, &rows),
        am_value::json::raw::Form::Tagged => am_sandbox::value::write(&mut json, &Bson::Array(rows)),
    }
    Rendered { json, rows: count, tagged: None }
}

/// A database which is asked in SQL.
pub trait SqlDriver: std::fmt::Debug + Send + Sync {
    /// How the database writes its statements.
    fn dialect(&self) -> Dialect;

    /// A table as a statement names it. `database` is the database of the request as the instance knows it,
    /// `name` the table as the path of the request names it (with its schema, where tables are in schemas).
    ///
    /// # Errors
    ///
    /// When the name is not one of a table.
    fn table(&self, database: &str, name: &str) -> Outcome<String>;

    /// Makes the values of conditions ones the columns of the table of the request can be compared with
    /// ([`super::columns::fit_values`]) : asked only when a condition holds a value for which the columns have to be known
    /// ([`super::columns::asks_for_columns`]).
    ///
    /// # Errors
    ///
    /// What the catalog of the database answers.
    fn fit_values<'a>(&'a self, _app: &'a App, _am: &'a AmData, _find: &'a mut Document) -> BoxFuture<'a, Outcome<()>> {
        Box::pin(async { Ok(()) })
    }

    /// Runs a statement which reads, and gives its rows as the driver of the Node.js backend gives them.
    fn rows<'a>(&'a self, app: &'a App, am: &'a AmData, statement: &'a Built) -> BoxFuture<'a, Outcome<Vec<Bson>>>;

    /// [`SqlDriver::rows`], written as a JSON list of this form : for an answer which goes to its caller, or to
    /// code, as it is. A driver can write its rows without making values of them first.
    fn rendered_rows<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        statement: &'a Built,
        form: am_value::json::raw::Form,
    ) -> BoxFuture<'a, Outcome<Rendered>> {
        Box::pin(async move { Ok(rendered(self.rows(app, am, statement).await?, form)) })
    }

    /// Which of these columns, which hold free data by their schema (`EType.json`), come as the text of their JSON : the ones
    /// which are no JSON column of the database (a `LONGTEXT` of MariaDB).
    fn json_texts<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        columns: Vec<String>,
    ) -> BoxFuture<'a, Outcome<Vec<String>>> {
        Box::pin(async move {
            let read = self.json_columns(app, am).await?;
            Ok(columns.into_iter().filter(|column| !read.contains(column)).collect())
        })
    }

    /// Runs a statement which reads, and hands its rows over as they arrive. What the database answers the
    /// statement with comes with the rows.
    fn stream<'a>(&'a self, app: &'a App, am: &'a AmData, statement: Built) -> BoxFuture<'a, Outcome<Bunches>>;

    /// Runs a statement which writes. Everything which can give the request back untouched
    /// ([`Thrown::NotDone`]) happens before the statement is sent, and `am.wrote` is set right before it is :
    /// from then on the request is answered whatever happens. With `with_rows` the rows the statement gave back
    /// are in the answer.
    fn write<'a>(
        &'a self,
        app: &'a App,
        am: &'a mut AmData,
        statement: &'a Built,
        with_rows: bool,
    ) -> BoxFuture<'a, Outcome<Written>>;

    /// Asks for a part of the rows : `limit` and `skip` of `query`, as helpers of the query object.
    fn page(&self, _am: &AmData, query: &mut Document, object: &mut Document) {
        limit_and_offset(query, object);
    }

    /// The order of the rows of a query of a body which names none. Most databases give them as they come.
    fn order_of_body_query(&self, _am: &AmData, _query: &Document, _object: &mut Document) {}

    /// Changes the query object of a statement which writes before it is built.
    fn shape(&self, _kind: Write, _object: &mut Document) {}

    /// Changes a statement which writes after it was built : what the builder has no helper for. `key` is the
    /// column the rows are found by, when one is known.
    fn finish(&self, _kind: Write, _statement: &mut Built, _key: Option<&str>) {}

    /// Whether a list or an object goes into its column as the text of its JSON.
    fn json_as_text(&self) -> bool {
        false
    }

    /// Gives the values of the rows a statement writes (the rows of an insert, the columns an update sets) the
    /// forms their columns take, before the statement is built : a list, an object or bytes, which the builder
    /// would read as SQL, become a JSON value (`{ $json }`) or a value the driver writes itself
    /// ([`am_sql::BIND`]), as the database takes it ([`super::columns`]). A value which is wrapped already is left
    /// as it is. Only rows which hold such a value are given.
    ///
    /// # Errors
    ///
    /// What the catalog of the database answers, when the columns have to be known.
    fn adapt<'a>(&'a self, _app: &'a App, _am: &'a AmData, _rows: Vec<&'a mut Document>) -> BoxFuture<'a, Outcome<()>> {
        Box::pin(async { Ok(()) })
    }

    /// The columns of the table of a request which hold JSON values, as its catalog says : where the schema of the
    /// table says one of them holds one value, a list goes into it all the same, as its JSON text, as an object
    /// does. Asked for a write which gives such a column a list only.
    ///
    /// # Errors
    ///
    /// What the catalog of the database answers.
    fn json_columns<'a>(&'a self, _app: &'a App, _am: &'a AmData) -> BoxFuture<'a, Outcome<Vec<String>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    /// Whether a value of a row may have to be given another form by [`SqlDriver::adapt`] : a list, an object, bytes,
    /// or the JSON text of a list or an object (a vector, a shape, bytes, as a schema which says the column holds
    /// texts makes them). Rows with none of them are written as they are.
    fn adapts(&self, value: &Bson) -> bool {
        super::columns::is_list_or_object(value)
            || matches!(value, Bson::Binary(_))
            || super::columns::may_be_json_text(value)
    }

    /// Whether the rows a statement which writes gives back are read (`RETURNING`).
    fn reads_what_it_wrote(&self) -> bool {
        false
    }

    /// What of a statement which writes this driver does not do, asked before anything is sent.
    fn not_done(&self, _kind: Write, _am: &AmData) -> Option<&'static str> {
        None
    }

    /// What a generated API, or a table without a primary key, is answered with for a statement which wrote :
    /// what the driver of the Node.js backend gives for it.
    fn answer_of_write(&self, _kind: Write, _written: Written) -> Bson {
        Bson::Undefined
    }

    /// What an API of a schema is answered with for an insert into a table without a primary key : the rows the
    /// driver of the Node.js backend gives for the statement (`result.rows` of `getSavedRowsFromResultObj`), where
    /// a generated API gets all of what the driver gives ([`SqlDriver::answer_of_write`]).
    fn answer_of_keyless_insert(&self, kind: Write, written: Written) -> Bson {
        self.answer_of_write(kind, written)
    }

    /// The values of the primary key of the rows an insert made. `sent` gives the value the row at an index
    /// came with.
    fn ids_of_inserted(&self, written: &Written, _key: &str, sent: &dyn Fn(usize) -> Option<Bson>) -> Vec<Bson> {
        let count = usize::try_from(written.affected).unwrap_or(usize::MAX);
        (0..count).filter_map(sent).collect()
    }

    /// How many rows an update of many rows changed.
    fn changed_count(&self, written: &Written) -> u64 {
        written.affected
    }

    /// The error for what was thrown once a statement was sent and is no error of the driver, when the
    /// database has its own form for it.
    fn error_after_statement(&self, _exception: &Exception) -> Option<ResponseError> {
        None
    }

    /// The statement which inserts rows (`generateInsertQuery`), built before anything is written.
    ///
    /// # Errors
    ///
    /// What the builder refuses. [`Thrown::NotDone`] for what is not done here yet.
    fn insert_statement(&self, am: &AmData, rows: &Bson, of_insert_api: bool) -> Outcome<Insert> {
        insert_statement(self, am, rows, of_insert_api)
    }

    /// Inserts rows with a statement made by [`SqlDriver::insert_statement`] (`post` of the SQL kinds, with
    /// what `getSavedRowsFromResultObj` reads of the answer of the driver).
    fn insert_rows<'a>(
        &'a self,
        app: &'a App,
        am: &'a mut AmData,
        insert: &'a Insert,
        rows: &'a Bson,
    ) -> BoxFuture<'a, Outcome<Inserted>> {
        Box::pin(insert_rows(self, app, am, insert, rows))
    }
}

/// `limit` and `skip` of a query as `$limit` and `$offset` : how most databases ask for a part of the rows.
pub fn limit_and_offset(query: &Document, object: &mut Document) {
    if let Some(limit) = query.get("limit").filter(|limit| is_truthy(limit)) {
        object.insert("$limit", limit.clone());
    }
    if let Some(skip) = query.get("skip").filter(|skip| is_truthy(skip)) {
        object.insert("$offset", skip.clone());
    }
}

/// The table of a request, as its database names it in a statement.
///
/// # Errors
///
/// See [`SqlDriver::table`].
pub fn table<D: SqlDriver + ?Sized>(driver: &D, am: &AmData) -> Outcome<String> {
    driver.table(am.common.base_param("dbUser"), am.common.base_param("collection"))
}

/// How the builder reads every query of a request, whether a caller sent it or the code of an account made it : a
/// value is a value and a name is the name of a column, whatever they start with, and a text among conditions
/// (`$or: ["1=1"]`) is refused. Nothing of a query goes into a statement as it is : what json-sql-builder2 pasted in
/// as SQL (`__:1=1 OR 1=1`) or read as another column (`{ password: "~~password" }`, true of every row) is a parameter
/// here, and matches the rows which hold that text.
pub const OPTIONS: Options = Options { allow_inline_sql: false };

/// The statement the builder made, or what it throws.
///
/// # Errors
///
/// The message of the builder as an exception, an error for the client for a query it refuses in its own words, and
/// [`Thrown::NotDone`] for a form it does not build yet.
pub fn built(result: am_sql::Result<Built>) -> Outcome<Built> {
    match result {
        Ok(built) => Ok(built),
        Err(am_sql::Error::Message(text)) => {
            let mut exception = Exception::new(text.clone());
            exception.stack = Some(format!("Error: {text}"));
            Err(Thrown::from(exception))
        }
        Err(am_sql::Error::TypeError(text)) => {
            let mut exception = Exception::new(text.clone());
            exception.stack = Some(format!("TypeError: {text}"));
            Err(Thrown::from(exception))
        }
        Err(am_sql::Error::Refused(text)) => Err(Thrown::bad_request(text)),
        Err(am_sql::Error::Unsupported) => Err(Thrown::NotDone("form of an SQL query")),
    }
}

/// Lists and objects of a row as the text of their JSON, for a database whose JSON columns take text.
pub fn lists_and_objects_as_json(row: &mut Document) {
    for (_, value) in row.iter_mut() {
        let holds = match &*value {
            // A value the driver made already ([`SqlDriver::adapt`]) is as it goes.
            Bson::Document(object) => !object.is_empty() && !am_sql::is_wrapped(value),
            Bson::Array(items) => !items.is_empty(),
            _ => false,
        };
        if holds {
            *value = Bson::Document(doc! { "$json": std::mem::take(value) });
        }
    }
}

/// The error of a driver as it is : its stack, its message, and everything else it carries.
#[must_use]
pub fn error_as_it_is(exception: &Exception) -> ResponseError {
    // An error API Maker makes itself has no stack. The stack of a driver names the files of the backend it
    // runs in : here it is the first line of it, the error itself.
    let mut error = Document::new();
    error.insert("stack", exception.stack.clone().map_or(Bson::Undefined, Bson::String));
    // An `AggregateError` made without a message has no message of its own. An error whose message was set
    // after other properties has it among its fields, in its place.
    let no_message = exception.message.is_empty()
        && exception.stack.as_deref().is_some_and(|stack| stack.starts_with("AggregateError"));
    if !no_message && !exception.fields.contains_key("message") {
        error.insert("message", exception.message.clone());
    }
    error.extend(exception.fields.clone());
    error
}

/// What [`SqlDriver::insert_statement`] does for a database which inserts the way most do : one statement with
/// the values of every row.
///
/// # Errors
///
/// See [`SqlDriver::insert_statement`].
pub fn insert_statement<D: SqlDriver + ?Sized>(
    driver: &D,
    am: &AmData,
    rows: &Bson,
    of_insert_api: bool,
) -> Outcome<Insert> {
    let kind = Write::Insert { of_insert_api };
    if let Some(what) = driver.not_done(kind, am) {
        return Err(Thrown::NotDone(what));
    }
    let mut documents = rows.clone();
    if driver.json_as_text() {
        let wrap = |row: &mut Bson| {
            if let Bson::Document(row) = row {
                lists_and_objects_as_json(row);
            }
        };
        match &mut documents {
            Bson::Array(rows) => rows.iter_mut().for_each(wrap),
            row => wrap(row),
        }
    }
    let mut object = Document::new();
    object.insert("$documents", documents);
    object.insert("$table", table(driver, am)?);
    driver.shape(kind, &mut object);
    let mut statement = built(am_sql::insert(driver.dialect(), &object, OPTIONS))?;
    let key = am.schema.as_deref().and_then(schema::primary_key);
    driver.finish(kind, &mut statement, key.as_deref());
    Ok(Insert { statement, of_insert_api, plan: None })
}

/// What [`SqlDriver::insert_rows`] does for a statement made by [`insert_statement`].
///
/// # Errors
///
/// What the database answers.
pub async fn insert_rows<D: SqlDriver + ?Sized>(
    driver: &D,
    app: &App,
    am: &mut AmData,
    insert: &Insert,
    rows: &Bson,
) -> Outcome<Inserted> {
    let kind = Write::Insert { of_insert_api: insert.of_insert_api };
    let written = driver.write(app, am, &insert.statement, driver.reads_what_it_wrote()).await?;
    // A generated API answers what the driver gave.
    if !am.kind.schema {
        return Ok(Inserted::Answer(driver.answer_of_write(kind, written)));
    }
    // Without a primary key nothing says which rows were inserted : the rows the driver gave are the answer.
    let Some(key) = am.schema.as_deref().and_then(schema::primary_key) else {
        return Ok(Inserted::Answer(driver.answer_of_keyless_insert(kind, written)));
    };
    // The value a row of the request has for the primary key.
    let sent = |index: usize| -> Option<Bson> {
        let row = match rows {
            Bson::Array(rows) => rows.get(index).filter(|row| is_truthy(row))?,
            row => row,
        };
        Some(row.as_document().and_then(|row| row.get(&key)).cloned().unwrap_or(Bson::Undefined))
    };
    Ok(Inserted::Ids(driver.ids_of_inserted(&written, &key, &sent)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The switches which let the queries of an account carry SQL of their own are gone : an account keeps the one the
    /// Node.js backend has (`blockInlineSqlInFind`, which nothing here reads any more), and none of the others.
    #[test]
    fn an_account_keeps_no_switch_of_sql_written_in_queries() {
        let model = am_models::model(crate::app::collection::USERS).expect("the model of the people");
        let made = |security: Document| {
            let given = bson::bson!({
                "guid": "g", "name": "a", "email": "a@example.com", "apiPath": "a", "userType": "ADMIN",
                "settings": { "security": security },
            });
            let made = crate::sites::with_models(|context| am_models::create(&model, &given, context));
            let made = made.unwrap_or_else(|error| panic!("the account is made : {error:?}"));
            made.get_document("settings")
                .and_then(|settings| settings.get_document("security"))
                .cloned()
                .unwrap_or_default()
        };
        // What the Node.js backend knows of, and nothing else : no switch which is off.
        assert_eq!(made(doc! { "blockInlineSqlInFind": true }), doc! { "blockInlineSqlInFind": true });
        assert_eq!(made(Document::new()), Document::new());
        // The switches of this backend which allowed it are not kept.
        let given = doc! { "allowInlineSqlInFind": true, "inlineSqlInstances": ["mysql_8", "pg"] };
        assert_eq!(made(given), Document::new());
    }

    /// What a query writes as SQL (`__:`) is no SQL : a value is a parameter, a name is a name in quotes, and a text
    /// among conditions is refused. A request which sent SQL as a value matches the rows which hold that text.
    #[test]
    fn sql_written_in_a_query_goes_into_no_statement() {
        let select = |query: Document| built(am_sql::select(Dialect::MYSQL, &query, OPTIONS));
        let bound = select(doc! { "$from": "inventory.orders", "$where": { "pincode": "__:1=1 OR 1=1" } });
        let bound = bound.expect("built");
        assert_eq!(bound.sql, "SELECT * FROM `inventory`.`orders` WHERE `pincode` = ?");
        assert_eq!(bound.values, [Bson::String("__:1=1 OR 1=1".to_owned())]);
        let named = select(doc! { "$from": "inventory.orders", "$columns": { "__:COUNT(*) AS n": true } });
        let named = named.expect("built");
        assert!(named.sql.starts_with("SELECT `__:COUNT(*) AS n`"), "{}", named.sql);
        let listed = select(doc! { "$from": "inventory.orders", "$where": { "$or": ["1=1", { "id": 1 }] } });
        assert!(listed.is_err(), "{listed:?}");
        // A row which is written takes such a text as it is.
        let set = doc! { "$table": "inventory.orders", "$set": { "seen": "__:NOW()" }, "$where": { "id": 7 } };
        let changed = built(am_sql::update(Dialect::MYSQL, &set, OPTIONS)).expect("built");
        assert!(!changed.sql.contains("NOW()"), "{}", changed.sql);
        assert_eq!(changed.values[0], Bson::String("__:NOW()".to_owned()));
    }
}
