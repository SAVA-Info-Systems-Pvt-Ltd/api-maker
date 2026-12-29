//! The APIs which write rows.
//!
//! Until every API is done here, a request which needs something that is not can be handed to the Node.js
//! backend, but only as long as nothing was written : everything which can say "not here" is asked first, and
//! once a statement which writes was sent ([`AmData::wrote`]) the request is answered here.

use std::sync::Arc;

use std::collections::HashSet;

use am_value::js::object;
use am_value::js::value::{get_in, get_path, is_empty, is_nullish, is_truthy, path_steps, to_text};
use am_value::json5::number_value;
use bson::{Bson, Document, doc, oid::ObjectId};
use futures_util::TryStreamExt as _;

use super::columns::{self, Sending};
use super::convert::ids_dates_and_regexes;
use super::deep::Target;
use super::fills::Fills;
use super::hooks::{self, Part, Query};
use super::join::{self, Joined};
use super::nested::{self, Saving, Wanted};
use super::path::values_at;
use super::read::{
    aqp_context, body_object, client_of, collection_of, find_rows, finish, prepare_find, selection, sql_selection,
};
use super::to_row::{self, Conversion, Counted, Counter, Mode};
use super::to_schema::{Table, to_boolean};
use super::{Api, Failure, deep, flat, now_millis, read, schema, sql};
use crate::app::App;
use crate::aqp;
use crate::cache;
use crate::consts::{header, status, text};
use crate::engine::mongo;
use crate::error::{Exception, Outcome, ResponseError, Thrown};
use crate::locks;
use crate::messages::message;
use crate::request::{AmData, ApiRequest, Internals};
use crate::response::{Envelope, Slot};
use crate::saving::{SavedRows, Transactions};
use crate::validation;

/// `POST .../save-single-or-multiple` : inserts one row or a list of rows, and answers them as the table has
/// them now. With `returnData=false` in the query it answers how many rows it saved (`savedRowsCount`), and does not
/// read them back.
///
/// # Errors
///
/// What the Node.js backend throws for the same request.
pub async fn insert(app: &Arc<App>, request: &mut ApiRequest, am: &mut AmData) -> Api<Envelope> {
    let with_rows = return_data(request.query.as_document().and_then(|query| query.get(text::RETURN_DATA)));
    // A save of a row which another row carries (`masterSave`) is never asked for no rows : its keys are taken back.
    let with_rows = with_rows.unwrap_or(true) || am.common.internals.saved.is_some();
    let mut query = aqp::read_select_and_deep(&request.query, aqp_context(am))?;
    request.headers.insert(header::REQUEST_ID, am.common.request_id.clone());
    // What the groups of the API user do not let it write is refused before anything else happens.
    columns::check(am, Sending::Save, &mut request.body)?;
    if let Some(answer) = hooks::before(app, request, &mut am.common, Query::Read(&mut query)).await? {
        let mut envelope = finish(app, request, am, answer, Slot::Absent)?;
        envelope.insert("statusCode", status::CREATED);
        return Ok(envelope);
    }
    // `req.body || {}` : a body which is no row goes the way of rows, and fails where JavaScript fails with it.
    let mut body = if is_truthy(&request.body) { request.body.clone() } else { Bson::Document(Document::new()) };
    // An answer without rows has no references to fill.
    let with_deep = with_rows && asks_deep(am, &query);
    if with_deep {
        references_are_done_here(app, request, am, &query, &body).await?;
    }

    // What this request saves in other tables on its way : a call made for a request which saves several rows
    // adds to what that request did.
    let transactions = am.common.internals.transactions.clone().unwrap_or_default();
    let saved_before = am.common.internals.saved.clone();
    let asked = query.clone();
    // A table with unique values is written by one request at a time, on every process of the installation.
    let lock = table_lock(app, am).await;
    let saved = async {
        validation::validate("CrudGenAqp", &Bson::Document(query.clone()), true).map_err(Thrown::validation)?;
        let started = now_millis();
        let mut counted = Vec::new();
        let nested = Nested { query: &asked, transactions: &transactions, saved: saved_before.as_ref() };
        let mut found = Vec::new();
        let saved =
            saved_rows(app, &request.headers, am, &mut query, &mut body, &mut counted, nested, with_rows, &mut found)
                .await;
        hooks::note_rows(&mut am.common, &body);
        am.common.db_query_execution_time_ms = now_millis() - started;
        am.common.wrote |= transactions.wrote();
        // The request is not done : the numbers which were counted for it are given back.
        if matches!(saved, Err(Thrown::NotDone(_))) && !am.common.wrote {
            give_back(app, &counted).await;
        }
        let saved = match saved {
            Ok(saved) => saved,
            Err(thrown) => return Err(Box::<Failure>::from(taken_back(app, am, &transactions, thrown).await)),
        };
        // A row of a master save is noted for the rows which belong to it.
        let primary_key = am.schema.as_deref().and_then(schema::primary_key);
        if let (Bson::Document(_), Some(rows)) = (&saved, &saved_before) {
            rows.set(nested::saved_key(am), saved.clone(), primary_key);
        }
        // The rows of virtual fields are saved now that the rows they came with are, each linked to its own. What goes
        // wrong with them is answered with the rows which were saved.
        let parents = if transactions.has_virtual(&am.common.request_id) {
            // An answer of how many rows were saved holds none of them.
            let read = if with_rows { &saved } else { &Bson::Undefined };
            let key = am.schema.as_deref().map(schema::key_columns).unwrap_or_default();
            nested::parents_of_inserted(&body, &found, read, &key)
        } else {
            Vec::new()
        };
        let saving = Saving {
            app,
            am,
            headers: &request.headers,
            query: &asked,
            transactions: &transactions,
            saved: saved_before.as_ref(),
        };
        let virtual_rows = nested::save_virtual(saving, &parents).await;
        am.common.wrote |= transactions.wrote();
        match virtual_rows {
            Ok(()) => Ok(saved),
            Err(thrown) => Err(with_what_was_written(am, thrown, saved)),
        }
    }
    .await;
    if let Some(held) = lock {
        locks::release(&app.events, held).await;
    }
    // What is kept for the table is stale once a write went to it, also when the write failed.
    drop_kept_answers(app, request, am).await;
    let mut saved = saved?;
    // A number of rows holds no column the API user may not read.
    if with_rows {
        columns::check(am, Sending::User, &mut saved)?;
    }
    let mut saved = if with_deep { with_references(app, request, am, &mut query, saved).await? } else { saved };
    hooks::after(app, request, &mut am.common, Query::Read(&mut query), &mut saved, &mut Slot::Absent).await?;
    let mut envelope = finish(app, request, am, saved, Slot::Absent)?;
    envelope.insert("statusCode", status::CREATED);
    Ok(envelope)
}

/// What goes wrong once rows were written is answered with them, as the groups of the API user let it read them.
fn with_what_was_written(am: &AmData, thrown: Thrown, mut rows: Bson) -> Box<Failure> {
    let data = columns::check(am, Sending::User, &mut rows).map_or(Slot::Absent, |()| Slot::Value(rows));
    Box::new(Failure { thrown, data, warnings: Slot::Absent, total_count: Slot::Absent })
}

/// Whether a request asks for the rows its rows refer to (`deep`). A call made inside the process never gets
/// them.
fn asks_deep(am: &AmData, query: &Document) -> bool {
    deep::is_asked(query.get("deep")) && !am.common.internals.is_internal_api_call
}

/// Asks, before anything is written, whether filling the references of the rows needs what is not done here :
/// the references of the rows as they were sent are filled, and thrown away. Afterwards the request could not be
/// given back untouched any more.
///
/// # Errors
///
/// [`Thrown::NotDone`] only.
async fn references_are_done_here(
    app: &Arc<App>,
    request: &ApiRequest,
    am: &mut AmData,
    query: &Document,
    rows: &Bson,
) -> Outcome<()> {
    let mut asked = query.get("deep").cloned().unwrap_or(Bson::Undefined);
    let mut stand_in = rows.clone();
    let mut errors = Vec::new();
    let tried =
        deep::populate(app, am, &request.headers, &mut asked, &mut stand_in, &mut errors, &mut Fills::default()).await;
    match tried {
        Err(Thrown::NotDone(what)) => Err(Thrown::NotDone(what)),
        _ => Ok(()),
    }
}

/// Fills the references of the rows which were written (`getDeep` after a write). What is wrong with single
/// references is not said : the Node.js backend loses those errors under the answer of the write.
///
/// # Errors
///
/// What filling the references throws : it is answered with the rows.
async fn with_references(
    app: &Arc<App>,
    request: &ApiRequest,
    am: &mut AmData,
    query: &mut Document,
    mut rows: Bson,
) -> Api<Bson> {
    let mut errors = Vec::new();
    let mut fills = std::mem::take(&mut am.fills);
    let filled = match query.get_mut("deep") {
        Some(asked) => deep::populate(app, am, &request.headers, asked, &mut rows, &mut errors, &mut fills).await,
        None => Ok(()),
    };
    am.fills = fills;
    match filled {
        Ok(()) => Ok(rows),
        Err(thrown) => Err(Box::new(Failure {
            thrown,
            data: Slot::Value(rows),
            warnings: Slot::Absent,
            total_count: Slot::Absent,
        })),
    }
}

/// What a request which failed answers, once what it saved and changed in other tables on its way was taken
/// back (`revertTransactions`) : what was thrown, and what went wrong while taking back. A call made for
/// another request leaves that to the request it was made for.
async fn taken_back(app: &Arc<App>, am: &AmData, transactions: &Transactions, thrown: Thrown) -> Thrown {
    if am.common.internals.is_internal_api_call || transactions.is_empty() {
        return thrown;
    }
    let failed = nested::revert(app, &am.common, transactions).await;
    match thrown {
        Thrown::Errors(mut errors) => {
            errors.extend(failed);
            Thrown::Errors(errors)
        }
        other => other,
    }
}

/// `POST .../master-save` : saves rows which may carry the rows of other tables, at any depth. A row which
/// carries the key of a row which is there changes that row, any other row is inserted. When one of the rows
/// can not be saved, what was saved and changed before it is taken back. With `returnData=false` in the query the
/// answer is how many rows were saved (`savedRowsCount`) : the rows of other tables are read back all the same, their
/// keys go into the rows which refer to them.
///
/// # Errors
///
/// What the Node.js backend throws for the same request.
pub async fn master_save(app: &Arc<App>, request: &mut ApiRequest, am: &mut AmData) -> Api<Envelope> {
    // Without a schema nothing says which rows belong to other tables : the rows are inserted.
    if am.schema.is_none() {
        return insert(app, request, am).await;
    }
    let with_rows =
        return_data(request.query.as_document().and_then(|query| query.get(text::RETURN_DATA))).unwrap_or(true);
    let mut query = aqp::read_select_and_deep(&request.query, aqp_context(am))?;
    request.headers.insert(header::REQUEST_ID, am.common.request_id.clone());
    // What the groups of the API user do not let it write is refused before anything else happens.
    columns::check(am, Sending::Save, &mut request.body)?;
    if let Some(answer) = hooks::before(app, request, &mut am.common, Query::Read(&mut query)).await? {
        let mut envelope = finish(app, request, am, answer, Slot::Absent)?;
        envelope.insert("statusCode", status::CREATED);
        return Ok(envelope);
    }
    let body = match &request.body {
        other if !is_truthy(other) => Bson::Document(Document::new()),
        body => body.clone(),
    };
    let with_deep = with_rows && asks_deep(am, &query);
    if with_deep {
        references_are_done_here(app, request, am, &query, &body).await?;
    }

    let transactions = am.common.internals.transactions.clone().unwrap_or_default();
    let saved_before = am.common.internals.saved.clone();
    let asked = query.clone();
    let lock = table_lock(app, am).await;
    let saved = async {
        validation::validate("CrudGenAqp", &Bson::Document(query.clone()), true).map_err(Thrown::validation)?;
        // Each row is an object (`validateSingleItemMasterSave`).
        let is_row = |row: &Bson| am_value::js::value::type_of(row) == "object";
        let all_rows = match &body {
            Bson::Array(rows) => rows.iter().all(is_row),
            row => is_row(row),
        };
        if !all_rows {
            let message = message("AM_00061", &[]);
            return Err(Box::<Failure>::from(Thrown::Errors(vec![
                doc! { "code": status::BAD_REQUEST, "message": message },
            ])));
        }
        let started = now_millis();
        let rows = master_rows(app, request, am, &asked, &transactions, body).await;
        am.common.db_query_execution_time_ms = now_millis() - started;
        am.common.wrote |= transactions.wrote();
        let rows = match rows {
            Ok(rows) => rows,
            Err(thrown) => return Err(Box::<Failure>::from(taken_back(app, am, &transactions, thrown).await)),
        };
        let saving = Saving {
            app,
            am,
            headers: &request.headers,
            query: &asked,
            transactions: &transactions,
            saved: saved_before.as_ref(),
        };
        // The rows of the request are saved by calls of their own, which save the rows of their virtual fields : none is
        // left to this request.
        let virtual_rows = nested::save_virtual(saving, &[]).await;
        am.common.wrote |= transactions.wrote();
        match virtual_rows {
            Ok(()) => Ok(rows),
            // A row of a virtual field which can not be saved takes back every row the call saved before it :
            // the row it came with included, in whatever database it went to. (api_maker_be answers the rows
            // which were saved, and keeps them.)
            Err(thrown) => Err(Box::<Failure>::from(taken_back(app, am, &transactions, thrown).await)),
        }
    }
    .await;
    if let Some(held) = lock {
        locks::release(&app.events, held).await;
    }
    // What is kept for the table is stale once a write went to it, also when the write failed.
    drop_kept_answers(app, request, am).await;
    let mut saved = saved?;
    if with_rows {
        columns::check(am, Sending::User, &mut saved)?;
    } else {
        saved = count_only(SAVED_ROWS_COUNT, rows_given(&saved));
    }
    let mut saved = if with_deep { with_references(app, request, am, &mut query, saved).await? } else { saved };
    hooks::after(app, request, &mut am.common, Query::Read(&mut query), &mut saved, &mut Slot::Absent).await?;
    let mut envelope = finish(app, request, am, saved, Slot::Absent)?;
    envelope.insert("statusCode", status::CREATED);
    Ok(envelope)
}

/// Saves the rows of a master save (`DBOpsController.masterSave`) : each one with the rows it carries, which
/// get the ids of the rows saved before them on its way.
async fn master_rows(
    app: &Arc<App>,
    request: &ApiRequest,
    am: &AmData,
    asked: &Document,
    transactions: &Arc<Transactions>,
    body: Bson,
) -> Outcome<Bson> {
    // What is thrown is answered as a list of errors, like for an insert.
    let as_list = |thrown: Thrown| match thrown {
        Thrown::Exception(mut exception) => {
            if exception.stack.is_none() {
                exception.stack = Some(format!("TypeError: {}", exception.message));
            }
            Thrown::Errors(vec![raw_error(*exception)])
        }
        other => other,
    };
    let key = am.schema.as_deref().and_then(schema::primary_key).unwrap_or_else(|| "undefined".to_owned());
    let save = |row: Bson| async move {
        if matches!(row, Bson::Null) {
            // What JavaScript throws when the key of nothing is read.
            return Err(Thrown::exception(format!("Cannot read properties of null (reading '{key}')")));
        }
        let saved = Arc::new(SavedRows::default());
        let saving = Saving { app, am, headers: &request.headers, query: asked, transactions, saved: Some(&saved) };
        nested::save_or_update(saving, None, row, Wanted::Row).await
    };
    match body {
        Bson::Array(rows) => {
            let mut saved = Vec::with_capacity(rows.len());
            for row in rows {
                saved.push(save.clone()(row).await.map_err(as_list)?);
            }
            Ok(Bson::Array(saved))
        }
        row => save(row).await.map_err(as_list),
    }
}

/// `PUT .../update-many` : changes columns (`updateData`) of the rows the `find` of the body matches, and
/// answers how many were changed. With `returnData: true` in the body it answers those rows too, as they are after
/// the update (`updatedRows`).
///
/// # Errors
///
/// What the Node.js backend throws for the same request.
pub async fn update_many(app: &Arc<App>, request: &mut ApiRequest, am: &mut AmData) -> Api<Envelope> {
    request.headers.insert(header::REQUEST_ID, am.common.request_id.clone());
    if is_truthy(&request.body) && !matches!(request.body, Bson::Document(_)) {
        return update_many_of_no_object(app, request, am).await;
    }
    let mut body = body_object(request);
    // The flag is taken out of the body before anything looks at it : it is no column to check or to write.
    let with_rows = return_data(body.remove(text::RETURN_DATA).as_ref()).unwrap_or(false);
    // What is written has to be columns the caller may write. (What it asks by was looked at before : [`super::asked`].)
    if let (true, Some(changes)) = (columns::are_set(am.common.api_user.as_ref()), body.get("updateData")) {
        columns::check_changes(am, &mut changes.clone())?;
    }
    if let Some(answer) = hooks::before_on_body(app, request, &mut am.common, &mut body).await? {
        return finish(app, request, am, answer, Slot::Absent);
    }

    let lock = table_lock(app, am).await;
    let changed = changed_rows(app, request, am, &mut body, with_rows).await;
    if let Some(held) = lock {
        locks::release(&app.events, held).await;
    }
    // An update which is refused is in the logs with its body as it was by then.
    if changed.is_err() {
        hooks::note_body(&mut am.common, &body);
    }
    // Nothing was changed : what is kept is still true. A write which failed may have changed rows.
    if matches!(changed, Ok((0, _))) {
        super::written::tell_of_none(app, am).await;
    } else {
        drop_kept_answers(app, request, am).await;
    }
    let (count, rows) = changed?;
    let mut answer = count_only(UPDATED_ROWS_COUNT, count);
    if let (Bson::Document(answer), Some(rows)) = (&mut answer, rows) {
        let mut rows = Bson::Array(rows);
        self::columns::check(am, Sending::User, &mut rows)?;
        answer.insert("updatedRows", rows);
    }
    hooks::after_on_body(app, request, &mut am.common, &mut body, &mut answer, &mut Slot::Absent).await?;
    finish(app, request, am, answer, Slot::Absent)
}

/// [`update_many`] of a body which is no object, as JavaScript goes with it : the hooks see it as it was sent,
/// then the query is looked for in it. A plain value can not be given one (`body.find = …`). A list has the
/// `find` of every list, a function : the validation looks at its items, and what takes the query refuses the
/// function (the builder of SQL; for MongoDB the columns to set are nothing, `Object.keys(undefined)`).
///
/// # Errors
///
/// Always : what the Node.js backend throws for such a body.
async fn update_many_of_no_object(app: &Arc<App>, request: &mut ApiRequest, am: &mut AmData) -> Api<Envelope> {
    if columns::are_set(am.common.api_user.as_ref()) {
        columns::check(am, Sending::Save, &mut request.body.clone())?;
    }
    hooks::note_rows(&mut am.common, &request.body);
    if let Some(answer) = hooks::before(app, request, &mut am.common, Query::Sent).await? {
        return finish(app, request, am, answer, Slot::Absent);
    }
    let thrown = match &request.body {
        Bson::Array(_) => {
            validation::validate("CrudGenUpdateManyApi", &request.body, true).map_err(Thrown::validation)?;
            if am.is_documents() {
                Thrown::exception("Cannot convert undefined or null to object")
            } else {
                // What the builder throws, as any message of it (`engine::sql::built`).
                let message =
                    "Using Helper '$where' must be type of 'Object', but got Type 'Function' with value 'undefined'";
                Thrown::Exception(Box::new(Exception {
                    stack: Some(format!("Error: {message}")),
                    message: message.to_owned(),
                    fields: Document::new(),
                }))
            }
        }
        other => {
            let kind = match other {
                Bson::String(_) => "string",
                Bson::Boolean(_) => "boolean",
                Bson::Document(_) => "object",
                _ => "number",
            };
            let message = format!("Cannot create property 'find' on {kind} '{}'", to_text(other));
            Thrown::Exception(Box::new(Exception {
                stack: Some(format!("TypeError: {message}")),
                message,
                fields: Document::new(),
            }))
        }
    };
    Err(thrown.into())
}

/// Converts, checks and writes the columns of an update of many rows, and counts the rows. With `with_rows`
/// (`returnData: true`) it gives the rows too, as they are after the update.
async fn changed_rows(
    app: &Arc<App>,
    request: &ApiRequest,
    am: &mut AmData,
    body: &mut Document,
    with_rows: bool,
) -> Outcome<(u64, Option<Vec<Bson>>)> {
    let is_mongo = am.is_documents();
    // The columns of other tables the query names are followed, as for a query which reads.
    let mut joined = Joined::Filled;
    // No query is a query for every row.
    if !body.get("find").is_some_and(is_truthy) {
        body.insert("find", Document::new());
    }
    if am.schema.is_some() {
        join::create(app, am, body).await?;
        let mut deep_errors = std::mem::take(&mut am.deep_errors);
        let filled = join::fill(app, am, &request.headers, body, &mut deep_errors).await;
        am.deep_errors = deep_errors;
        joined = filled?;
    }
    validation::validate("CrudGenUpdateManyApi", &Bson::Document(body.clone()), true).map_err(Thrown::validation)?;

    // The columns and the query are converted where they are : the body has them as they are written, for the
    // code which runs after the update and for the logs, also when one of them is refused.
    let mut columns = body.get_mut("updateData").map_or(Bson::Undefined, std::mem::take);
    let mut find = body.get_mut("find").map_or(Bson::Undefined, std::mem::take);
    let mut counted = Vec::new();
    let converted = match am.schema.clone() {
        Some(schema) => {
            let rows = Rows { schema: &schema, mode: Mode::Update, existing: None, nested: None, only_checked: false };
            match converted_rows(app, &request.headers, am, rows, &mut columns, &mut counted).await {
                Ok(()) => {
                    let table = Table { schema: &schema, family: am.family() };
                    super::to_schema::query(table, &mut find)
                }
                Err(thrown) => Err(thrown),
            }
        }
        None if is_mongo => {
            ids_dates_and_regexes(&mut columns);
            ids_dates_and_regexes(&mut find);
            Ok(())
        }
        None => Ok(()),
    };
    if let Some(place) = body.get_mut("updateData") {
        *place = columns;
    }
    if let Some(place) = body.get_mut("find") {
        *place = find;
    }
    converted?;
    if joined == Joined::MatchesNothing {
        return Ok((0, with_rows.then(Vec::new)));
    }
    let nothing = Bson::Undefined;
    let (columns, find) = (body.get("updateData").unwrap_or(&nothing), body.get("find").unwrap_or(&nothing));

    // The rows the answer holds are the ones `find` matches before the update : the update can change the very
    // columns they are found by. Their keys are read first, the rows once they are changed.
    let keys = match with_rows {
        true => Some(keys_of_rows(app, am, find).await?),
        false => None,
    };
    let started = now_millis();
    let count = if is_mongo {
        changed_documents(app, am, columns, find).await
    } else {
        sql::update_many(app, am, columns, find).await
    };
    am.common.db_query_execution_time_ms = now_millis() - started;
    let count = count?;
    let rows = match keys {
        Some(keys) => Some(rows_of_keys(app, am, keys, find).await?),
        None => None,
    };
    Ok((count, rows))
}

/// What finds again the rows an update of many rows changed.
enum Keys {
    /// The key of each row (`_id` for MongoDB, every column of the key for an SQL table).
    Of(Vec<Option<Document>>),
    /// Nothing says it for certain : a table of SQL without a schema, whose key API Maker does not know, and keys which are
    /// larger numbers than JavaScript holds. The rows are the ones `find` matches after the update.
    Unknown,
}

/// The keys of the rows a `find` of an update of many rows matches, before the update ([`Keys`]).
async fn keys_of_rows(app: &Arc<App>, am: &mut AmData, find: &Bson) -> Outcome<Keys> {
    let key = match am.schema.as_deref().map(schema::key_columns).filter(|key| !key.is_empty()) {
        Some(key) => key,
        None if am.is_documents() => vec![text::MONGO_ID.to_owned()],
        None => return Ok(Keys::Unknown),
    };
    let selected: Document = key.iter().map(|column| (column.clone(), Bson::Int32(1))).collect();
    let mut asked = doc! { "find": find.clone(), "select": selected };
    let rows = if am.is_documents() {
        let collection = collection_of(app, am).await?;
        find_rows(app, am, &collection, &mut asked, crate::consts::MAX_ROWS_RETURN).await?
    } else if sql::prepare(am, &mut asked)? {
        let select = sql_selection(app, am, &mut asked, false).await?;
        sql::find_rows(app, am, &mut asked, select, true).await?
    } else {
        Vec::new()
    };
    let keys: Option<Vec<Option<Document>>> = rows.iter().map(|row| key_of_row(&key, row).map(Some)).collect();
    Ok(keys.map_or(Keys::Unknown, Keys::Of))
}

/// The key of a row which was read, by every column of it. `None` when the row lacks one, or when one is a number which can be
/// the rounded one of another row.
fn key_of_row(key: &[String], row: &Bson) -> Option<Document> {
    let row = row.as_document()?;
    let value = |column: &String| {
        let value = row.get(column).or_else(|| get_in(row, column)).filter(|value| !is_nullish(value))?;
        // (MongoDB tells a large one as it is.)
        let is_exact = |number: f64| number.abs() <= 9_007_199_254_740_992.0 || matches!(value, Bson::Int64(_));
        am_value::js::value::as_number(value).is_none_or(is_exact).then(|| (column.clone(), value.clone()))
    };
    key.iter().map(value).collect()
}

/// The rows an update of many rows changed, as they are now : the rows with the keys read before the update, or the
/// rows `find` matches now when nothing else says which they are. All of them are the person's, whose rows the request may
/// reach only.
async fn rows_of_keys(app: &Arc<App>, am: &mut AmData, keys: Keys, find: &Bson) -> Outcome<Vec<Bson>> {
    let own = read::own_rows(am);
    let keys = match keys {
        Keys::Of(keys) if keys.is_empty() => return Ok(Vec::new()),
        Keys::Of(keys) => keys,
        Keys::Unknown => return rows_of_find(app, am, find.clone()).await,
    };
    let Some(of_keys) = sql::any_of(&keys.iter().flatten().collect::<Vec<_>>()) else { return Ok(Vec::new()) };
    let of_keys = flat::both(of_keys, own.as_ref());
    let rows = rows_of_find(app, am, Bson::Document(of_keys.clone())).await?;
    if rows.len() <= keys.len() {
        return Ok(rows);
    }
    // The schema calls a column the key which several rows have the value of : the ones which `find` still matches.
    rows_of_find(app, am, Bson::Document(flat::both(of_keys, find.as_document()))).await
}

/// The rows a condition matches, whole.
async fn rows_of_find(app: &Arc<App>, am: &mut AmData, find: Bson) -> Outcome<Vec<Bson>> {
    let mut asked = doc! { "find": find };
    if am.is_documents() {
        let collection = collection_of(app, am).await?;
        return find_rows(app, am, &collection, &mut asked, crate::consts::MAX_ROWS_RETURN).await;
    }
    if !sql::prepare(am, &mut asked)? {
        return Ok(Vec::new());
    }
    let select = sql_selection(app, am, &mut asked, false).await?;
    sql::find_rows(app, am, &mut asked, select, true).await
}

/// Changes the documents of MongoDB a `find` matches (`MongodbOps.updateMany`), and gives how many are others
/// now. The answer of the server itself is read : it names the value which is there already when a unique
/// one is set twice.
async fn changed_documents(app: &Arc<App>, am: &mut AmData, columns: &Bson, find: &Bson) -> Outcome<u64> {
    let update = match columns {
        // A list is a pipeline, sent as it is (`getUpdateDataObject`). The driver asks a stage of it to start
        // with an operator (`hasAtomicOperators`) : it looks at the stages until one does.
        Bson::Array(stages) => {
            let mut atomic = false;
            for stage in stages {
                match stage {
                    Bson::Document(stage) if stage.keys().next().is_some_and(|first| first.starts_with('$')) => {
                        atomic = true;
                        break;
                    }
                    // `Object.keys(null)`, said in the words API Maker has for errors of MongoDB.
                    Bson::Null | Bson::Undefined => {
                        return Err(Thrown::exception("Cannot convert undefined or null to object"));
                    }
                    _ => {}
                }
            }
            if !atomic {
                return Err(Thrown::exception("Update document requires atomic operators"));
            }
            let mut stages = stages.clone();
            for stage in &mut stages {
                if let Bson::Document(stage) = stage {
                    mongo::as_the_driver_sends(stage);
                }
            }
            Bson::Array(stages)
        }
        Bson::Document(columns) => {
            let has_operator = columns.keys().any(|key| key.starts_with('$'));
            if has_operator && !columns.keys().next().is_some_and(|first| first.starts_with('$')) {
                return Err(Thrown::exception("Update document requires atomic operators"));
            }
            let mut update = if has_operator {
                columns.clone()
            } else {
                doc! { "$set": columns.clone() }
            };
            mongo::as_the_driver_sends(&mut update);
            Bson::Document(update)
        }
        // What the driver of Node.js says when it is given nothing to do.
        _ => return Err(Thrown::exception("Cannot convert undefined or null to object")),
    };
    let mut filter = find.as_document().cloned().unwrap_or_default();
    mongo::as_the_driver_sends(&mut filter);

    let collection = collection_of(app, am).await?;
    let client = client_of(app, am).await?;
    let mut command = doc! {
        "update": am.common.base_param("collection"),
        "updates": [{ "q": filter, "u": update, "multi": true }],
        "ordered": true,
    };
    let concern = collection.write_concern().and_then(|concern| serde_json::to_value(concern).ok());
    if let Some(concern) = concern.map(am_value::json5::from_json).filter(|concern| !is_empty(concern)) {
        command.insert("writeConcern", concern);
    }
    am.common.wrote = true;
    let reply = client.database(am.common.base_param("dbUser")).run_command(command).await.map_err(mongo::exception)?;
    let refused = reply.get_array("writeErrors").ok().and_then(|errors| errors.first()).and_then(Bson::as_document);
    if let Some(refused) = refused.or_else(|| reply.get_document("writeConcernError").ok()) {
        let text = refused.get_str("errmsg").unwrap_or_default();
        let mut exception = Exception::new(text);
        exception.fields.insert("code", refused.get("code").cloned().unwrap_or(Bson::Undefined));
        exception.fields.insert("errmsg", text);
        if let Some(value) = refused.get("keyValue") {
            exception.fields.insert("keyValue", value.clone());
        }
        // The error is answered with the words API Maker has for it.
        let words = mongo_error(&exception);
        return Err(Thrown::exception(words.get_str("message").unwrap_or(text)));
    }
    let changed = reply.get("nModified").and_then(am_value::js::value::as_number).unwrap_or(0.0);
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a number of documents")]
    Ok(changed.max(0.0) as u64)
}

/// `PUT .../array-operations` : changes lists inside the documents of MongoDB the `find` of the body matches
/// (`push`, `addToSet`, `pull`, `pullAll`, `pop`, `set`), one operation after the other, and answers the
/// documents after each of them.
///
/// # Errors
///
/// What the Node.js backend throws for the same request.
pub async fn array_operations(app: &Arc<App>, request: &mut ApiRequest, am: &mut AmData) -> Api<Envelope> {
    request.headers.insert(header::REQUEST_ID, am.common.request_id.clone());
    // The lists of documents only : another kind of database is refused before the API begins.
    if !am.is_documents() {
        let message = message("AM_00042", &[]);
        return Err(Thrown::Errors(vec![doc! { "message": message, "code": status::BAD_REQUEST }]).into());
    }
    let mut body = match &request.body {
        Bson::Document(body) => body.clone(),
        other if !is_truthy(other) => Document::new(),
        // A body which is no object has no conditions : the hooks see it as it was sent, and the validation
        // refuses what they leave of it.
        _ => {
            hooks::note_rows(&mut am.common, &request.body);
            if let Some(answer) = hooks::before(app, request, &mut am.common, Query::Sent).await? {
                return finish(app, request, am, answer, Slot::Absent);
            }
            validation::validate("CrudGenArrayOperations", &request.body, true).map_err(Thrown::validation)?;
            // A list passes when its items do, and has no operations to go through (`for … of body.operations`).
            let Bson::Document(body) = &request.body else {
                let message = "body.operations is not iterable".to_owned();
                return Err(Thrown::Exception(Box::new(Exception {
                    stack: Some(format!("TypeError: {message}")),
                    message,
                    fields: Document::new(),
                }))
                .into());
            };
            // The hooks made an object of it : the API goes on with that, its hooks had their turn.
            let body = body.clone();
            return array_operations_on(app, request, am, body).await;
        }
    };
    // The lists it changes have to be ones the caller may write. (What it asks by was looked at before : [`super::asked`].)
    if columns::are_set(am.common.api_user.as_ref()) {
        for operation in body.get_array("operations").into_iter().flatten().filter_map(Bson::as_document) {
            columns::check_operation(am, operation)?;
        }
    }
    if let Some(answer) = hooks::before_on_body(app, request, &mut am.common, &mut body).await? {
        return finish(app, request, am, answer, Slot::Absent);
    }
    array_operations_on(app, request, am, body).await
}

/// [`array_operations`] once the hooks before it ran : the operations on the documents `body` finds.
async fn array_operations_on(
    app: &Arc<App>,
    request: &mut ApiRequest,
    am: &mut AmData,
    mut body: Document,
) -> Api<Envelope> {
    // One request at a time changes the lists of the table : the lock of the table when it has unique values,
    // else the lock of the row, which this API has no id for.
    let lock = match table_lock(app, am).await {
        Some(held) => Some(held),
        None => {
            let user = am.common.user_id().map(|id| id.to_hex()).unwrap_or_default();
            let instance = am.instance.get_str("name").unwrap_or_default();
            let table = locks::table_key(
                &user,
                instance,
                am.common.base_param("dbEnvironment"),
                am.common.base_param("collection"),
            );
            let id = Some(am.common.base_param("id")).filter(|id| !id.is_empty()).unwrap_or("undefined");
            locks::take(&app.events, &format!("{table}:{id}")).await
        }
    };
    let changed = lists_changed(app, request, am, &mut body).await;
    if let Some(held) = lock {
        locks::release(&app.events, held).await;
    }
    // What is kept for the table is stale once a write went to it, also when the write failed.
    drop_kept_answers(app, request, am).await;
    let mut changed = changed?;
    match &mut changed {
        Bson::Array(items) => items.iter_mut().try_for_each(|item| columns::check(am, Sending::User, item))?,
        one => columns::check(am, Sending::User, one)?,
    }
    hooks::after_on_body(app, request, &mut am.common, &mut body, &mut changed, &mut Slot::Absent).await?;
    finish(app, request, am, changed, Slot::Absent)
}

/// Checks, converts and runs the operations of an array operations request.
async fn lists_changed(app: &Arc<App>, request: &ApiRequest, am: &mut AmData, body: &mut Document) -> Outcome<Bson> {
    validation::validate("CrudGenArrayOperations", &Bson::Document(body.clone()), true).map_err(Thrown::validation)?;

    // What an operation needs to be one (`validateArrayOperationsData`).
    let operations: Vec<Document> = body
        .get_array("operations")
        .map(|list| list.iter().filter_map(Bson::as_document).cloned().collect())
        .unwrap_or_default();
    for operation in &operations {
        let given = |name: &str| operation.get(name).is_some_and(is_truthy);
        let refused = |text: String| Err(Thrown::Errors(vec![doc! { "message": text }]));
        let path = operation.get_str("path").unwrap_or_default();
        let needs = match operation.get_str("operation").unwrap_or_default() {
            "push" | "addToSet" => (!given("dataToPush"))
                .then(|| format!("Please provide object or array of objects to push in array in path '{path}'")),
            "pull" => (!given("queryToRemove"))
                .then(|| "Please provide 'queryToRemove' to query array items and remove them.".to_owned()),
            "pop" => (!given("direction")).then(|| {
                "Field 'direction' is required for 'pop' operation. Please provide valid direction value [-1, 1]. -1 to remove first. 1 to remove last.".to_owned()
            }),
            "pullAll" => (!given("dataToPull")).then(|| {
                "Field 'dataToPull' is required for 'pullAll' operation. Please provide array of values to remove.".to_owned()
            }),
            "set" => {
                if operation.get("dataToSet").is_none_or(|data| matches!(data, Bson::Undefined)) {
                    return refused("Field 'dataToSet' is required for 'set' operation. Please provide value to set with matched array elements.".to_owned());
                }
                if operation.get("arrayFilters").is_none_or(is_empty) {
                    return refused("Field 'arrayFilters' is required for 'set' operation. Please provide filter conditions to filter array items to be updated by $set operator.".to_owned());
                }
                continue;
            }
            _ => continue,
        };
        if let Some(text) = needs {
            return refused(text);
        }
        if path.trim().is_empty() {
            let message = message("AM_00097", &[]);
            return Err(Thrown::Errors(vec![doc! { "code": status::BAD_REQUEST, "message": message }]));
        }
    }

    // The values of the operations get the types of their lists, the query the types of its columns.
    let mut operations = operations;
    let mut find = body.get("find").cloned().unwrap_or(Bson::Undefined);
    match am.schema.clone() {
        Some(schema) => {
            let mut counted = Vec::new();
            // A row of another table given in the place of its id in what is pushed is saved on the way, as a save of a
            // row saves it. It stays whatever the operations after it do : the Node.js backend notes these saves in a
            // list nobody takes back.
            let transactions = Arc::new(Transactions::default());
            let asked = Document::new();
            let mut converted = Ok(());
            for operation in &mut operations {
                let nested =
                    Nested { query: &asked, transactions: &transactions, saved: am.common.internals.saved.as_ref() };
                converted =
                    converted_operation(app, &request.headers, am, &schema, operation, &mut counted, nested).await;
                if converted.is_err() {
                    break;
                }
            }
            am.common.wrote |= transactions.wrote();
            converted?;
            let table = Table { schema: &schema, family: am.family() };
            super::to_schema::query(table, &mut find)?;
        }
        None => {
            let mut whole = Bson::Array(operations.into_iter().map(Bson::Document).collect());
            ids_dates_and_regexes(&mut whole);
            operations = match whole {
                Bson::Array(list) => list.into_iter().filter_map(|item| item.as_document().cloned()).collect(),
                _ => Vec::new(),
            };
            ids_dates_and_regexes(&mut find);
        }
    }

    // What is answered of the documents : what the body selects, else the list of each operation.
    let selected = if body.get("select").is_some_and(is_truthy) { selection(app, am, body).await? } else { None };
    let has_select = body.get("select").is_some_and(is_truthy);
    let collection = collection_of(app, am).await?;
    let mut filter = find.as_document().cloned().unwrap_or_default();
    mongo::as_the_driver_sends(&mut filter);
    let in_words = |thrown: Thrown| match thrown {
        Thrown::Exception(exception) => {
            let words = mongo_error(&exception);
            Thrown::exception(words.get_str("message").unwrap_or(&exception.message))
        }
        other => other,
    };

    let started = now_millis();
    let mut answers = Vec::with_capacity(operations.len());
    for operation in &operations {
        let name = operation.get_str("operation").unwrap_or_default();
        // An operation without a list (`set`) answers the list named `undefined` : the ids of the documents.
        let path = operation.get("path").map_or_else(|| "undefined".to_owned(), to_text);
        let mut update = doc! { format!("${name}"): data_of(operation) };
        mongo::as_the_driver_sends(&mut update);
        let projection = if has_select { selected.clone() } else { Some(doc! { path: 1 }) };

        am.common.wrote = true;
        let mut updating = collection.update_many(filter.clone(), update);
        if name == "set" {
            if let Some(Bson::Array(filters)) = operation.get("arrayFilters") {
                updating =
                    updating.array_filters(filters.iter().filter_map(Bson::as_document).cloned().collect::<Vec<_>>());
            }
            if let Some(upsert) = operation.get("upsert").filter(|upsert| !is_nullish(upsert)) {
                updating = updating.upsert(is_truthy(upsert));
            }
        }
        updating.await.map_err(mongo::exception).map_err(in_words)?;

        let mut reading = collection.find(filter.clone());
        if let Some(projection) = projection {
            reading = reading.projection(projection);
        }
        let rows: Vec<Document> =
            async { reading.await?.try_collect().await }.await.map_err(mongo::exception).map_err(in_words)?;
        answers.push(Bson::Array(rows.into_iter().map(Bson::Document).collect()));
    }
    am.common.db_query_execution_time_ms = now_millis() - started;
    Ok(Bson::Array(answers))
}

/// Converts the values of one array operation to the type of its list (`convertAndValidateArrayOperations`) :
/// what is pushed like the items of a new row, what is pulled like a query.
async fn converted_operation(
    app: &Arc<App>,
    headers: &Document,
    am: &AmData,
    schema: &Document,
    operation: &mut Document,
    counted: &mut Vec<(String, f64)>,
    nested: Nested<'_>,
) -> Outcome<()> {
    let name = operation.get_str("operation").unwrap_or_default().to_owned();
    let path = operation.get_str("path").unwrap_or_default().to_owned();
    // A schema with the list of the operation as its only column.
    let mut properties = Document::new();
    if matches!(name.as_str(), "push" | "addToSet" | "pull" | "pullAll" | "pop") {
        let list = schema.get("properties").and_then(|properties| get_path(properties, &path));
        let Some(list @ Bson::Array(_)) = list else {
            let field = Bson::String(path.clone());
            let message = message("AM_00062", &[("field", &field)]);
            return Err(Thrown::Errors(vec![doc! { "code": status::BAD_REQUEST, "message": message }]));
        };
        set_path(&mut properties, &path, list.clone());
    }
    let mut of_list = schema.clone();
    of_list.insert("properties", properties);

    match name.as_str() {
        "push" | "addToSet" => {
            let pushed = operation.get("dataToPush").cloned().unwrap_or(Bson::Undefined);
            let many = matches!(pushed, Bson::Array(_));
            let mut holder = Document::new();
            set_path(&mut holder, &path, if many { pushed } else { Bson::Array(vec![pushed]) });
            let mut holder = Bson::Document(holder);
            let rows =
                Rows { schema: &of_list, mode: Mode::Save, existing: None, nested: Some(nested), only_checked: false };
            converted_rows(app, headers, am, rows, &mut holder, counted).await?;
            let converted = get_path(&holder, &path).cloned().unwrap_or(Bson::Undefined);
            let converted = match converted {
                Bson::Array(mut items) if !many => {
                    if items.is_empty() {
                        Bson::Undefined
                    } else {
                        items.swap_remove(0)
                    }
                }
                other => other,
            };
            operation.insert("dataToPush", converted);
        }
        "pull" | "pullAll" => {
            let key = if name == "pull" { "queryToRemove" } else { "dataToPull" };
            let given = operation.get(key).cloned().unwrap_or(Bson::Undefined);
            let mut holder = Document::new();
            set_path(&mut holder, &path, if name == "pull" { Bson::Array(vec![given]) } else { given });
            let mut holder = Bson::Document(holder);
            let table = Table { schema: &of_list, family: am.family() };
            super::to_schema::query(table, &mut holder)?;
            let converted = get_path(&holder, &path).cloned().unwrap_or(Bson::Undefined);
            let converted = match converted {
                Bson::Array(mut items) if name == "pull" => {
                    if items.is_empty() {
                        Bson::Undefined
                    } else {
                        items.swap_remove(0)
                    }
                }
                other => other,
            };
            operation.insert(key, converted);
        }
        _ => {}
    }
    Ok(())
}

/// What an array operation hands to its operator of MongoDB (`getDataToSetForOperator`).
fn data_of(operation: &Document) -> Bson {
    let path = operation.get_str("path").unwrap_or_default();
    let of = |name: &str| operation.get(name).cloned().unwrap_or(Bson::Undefined);
    let given = |name: &str| operation.get(name).filter(|value| !matches!(value, Bson::Undefined)).cloned();
    match operation.get_str("operation").unwrap_or_default() {
        "push" => {
            let mut each = Document::new();
            each.insert(
                "$each",
                match of("dataToPush") {
                    list @ Bson::Array(_) => list,
                    one => Bson::Array(vec![one]),
                },
            );
            for (name, operator) in [("position", "$position"), ("slice", "$slice"), ("sort", "$sort")] {
                if let Some(value) = given(name) {
                    each.insert(operator, value);
                }
            }
            Bson::Document(doc! { path: each })
        }
        "addToSet" => match of("dataToPush") {
            list @ Bson::Array(_) => Bson::Document(doc! { path: { "$each": list } }),
            one => Bson::Document(doc! { path: one }),
        },
        "pull" => Bson::Document(doc! { path: of("queryToRemove") }),
        "pop" => Bson::Document(doc! { path: of("direction") }),
        "pullAll" => Bson::Document(doc! { path: of("dataToPull") }),
        "set" => of("dataToSet"),
        _ => Bson::Undefined,
    }
}

/// lodash `_.set(object, path, value)` for a path of names : the objects on the way are made.
fn set_path(object: &mut Document, path: &str, value: Bson) {
    let steps: Vec<&str> = path_steps(path).collect();
    let Some((last, parents)) = steps.split_last() else { return };
    let mut current = object;
    for step in parents {
        if !matches!(current.get(*step), Some(Bson::Document(_))) {
            current.insert(*step, Document::new());
        }
        let Some(Bson::Document(next)) = current.get_mut(*step) else { return };
        current = next;
    }
    current.insert(*last, value);
}

/// `PUT .../update-by-id/:id/:primaryKey` : changes columns of one row, found by its primary key or by another
/// column, and answers the row as it is now, or as it was (`returnDocument=before`).
///
/// # Errors
///
/// What the Node.js backend throws for the same request.
pub async fn update_by_id(app: &Arc<App>, request: &mut ApiRequest, am: &mut AmData) -> Api<Envelope> {
    change_by_id(app, request, am, false).await
}

/// `PUT .../replace-by-id/:id/:primaryKey` : puts a row in the place of the one with an id. Only MongoDB
/// replaces : the other kinds of database are told so, once the row was found to be a valid one.
///
/// # Errors
///
/// What the Node.js backend throws for the same request.
pub async fn replace_by_id(app: &Arc<App>, request: &mut ApiRequest, am: &mut AmData) -> Api<Envelope> {
    change_by_id(app, request, am, true).await
}

/// Update by id and replace by id : the same steps around what is done to the row.
async fn change_by_id(app: &Arc<App>, request: &mut ApiRequest, am: &mut AmData, replace: bool) -> Api<Envelope> {
    let sent = request.query.as_document();
    let of = |name: &str| sent.and_then(|sent| sent.get(name)).cloned().unwrap_or(Bson::Undefined);
    let upsert = to_boolean(&of("upsert"));
    let before = of("returnDocument").as_str() == Some("before");
    let mut only = Document::new();
    only.insert("select", Some(of("select")).filter(is_truthy).unwrap_or_else(|| Bson::String(String::new())));
    only.insert("deep", of("deep"));
    only.insert("deep[]", of("deep[]"));
    only.insert("upsert", upsert);
    only.insert("returnDocument", if before { "before" } else { "after" });
    only.insert("throwErrorIfRecordNotFound", to_boolean(&of("throwErrorIfRecordNotFound")));
    // The Node.js backend reads the query before it is ready to answer what is wrong with it.
    let kept = ["upsert", "returnDocument", "throwErrorIfRecordNotFound"];
    let Ok(mut query) = aqp::read(&mut only, &kept, aqp_context(am)) else {
        return Err(Thrown::NotDone("query of an update which is not valid").into());
    };
    request.headers.insert(header::REQUEST_ID, am.common.request_id.clone());

    columns::check_changes(am, &mut request.body)?;
    if let Some(answer) = hooks::before(app, request, &mut am.common, Query::Read(&mut query)).await? {
        return finish(app, request, am, answer, Slot::Absent);
    }
    let mut columns = match &request.body {
        Bson::Document(columns) => columns.clone(),
        other if !is_truthy(other) => Document::new(),
        other => {
            // What is no row is refused where a row is checked : once the id of the row was read.
            let id = request.param("id").map(str::to_owned);
            let key = request.param("primaryKey").map(|key| key.trim().to_owned()).filter(|key| !key.is_empty());
            schema::typed_id(id.as_deref(), am.schema.as_deref(), key.as_deref(), am.family())?;
            let mut asked = Document::new();
            asked.insert("query", query.clone());
            asked.insert("params", am.common.base_params.clone());
            asked.insert("body", other.clone());
            validation::validate("CrudGenPutAndReplaceApi", &Bson::Document(asked), true)
                .map_err(Thrown::validation)?;
            return Err(Thrown::NotDone("body which is no row").into());
        }
    };
    // The id of MongoDB is never changed.
    columns.remove("_id");
    let with_deep = asks_deep(am, &query);
    if with_deep {
        references_are_done_here(app, request, am, &query, &Bson::Document(columns.clone())).await?;
    }

    let transactions = am.common.internals.transactions.clone().unwrap_or_default();
    let saved_before = am.common.internals.saved.clone();
    let asked = query.clone();
    read::beside_the_id(am, &mut query);
    let lock = table_lock(app, am).await;
    let updated = async {
        let nested = Nested { query: &asked, transactions: &transactions, saved: saved_before.as_ref() };
        let change = Change { before, replace, upsert, with_children: false };
        let updated = updated_row(app, request, am, &mut query, columns, change, nested).await;
        am.common.wrote |= transactions.wrote();
        let updated = match updated {
            Ok(updated) => updated,
            Err(thrown) => return Err(Box::<Failure>::from(taken_back(app, am, &transactions, thrown).await)),
        };
        // A row of a master save is noted for the rows which belong to it, as an inserted one is : the rows of its
        // virtual fields are linked to it, and a row further down which refers to its table gets its key. (The Node.js
        // backend notes inserted rows only.)
        if let (Bson::Document(_), Some(rows)) = (&updated, &saved_before) {
            rows.set(nested::saved_key(am), updated.clone(), am.schema.as_deref().and_then(schema::primary_key));
        }
        // The rows of virtual fields are linked to the row as it is now : no row was found, nothing is linked.
        let parents = [nested::parent_of_changed(&updated, &request.body, before)];
        let saving = Saving {
            app,
            am,
            headers: &request.headers,
            query: &asked,
            transactions: &transactions,
            saved: saved_before.as_ref(),
        };
        let virtual_rows = nested::save_virtual(saving, &parents).await;
        am.common.wrote |= transactions.wrote();
        match virtual_rows {
            Ok(()) => Ok(updated),
            Err(thrown) => Err(with_what_was_written(am, thrown, updated)),
        }
    }
    .await;
    if let Some(held) = lock {
        locks::release(&app.events, held).await;
    }
    // What is kept for the table is stale once a write went to it, also when the write failed.
    drop_kept_answers(app, request, am).await;
    let mut updated = updated?;
    self::columns::check(am, Sending::User, &mut updated)?;
    let mut updated = if with_deep { with_references(app, request, am, &mut query, updated).await? } else { updated };
    hooks::after(app, request, &mut am.common, Query::Read(&mut query), &mut updated, &mut Slot::Absent).await?;
    finish(app, request, am, updated, Slot::Absent)
}

/// What is done to the row with an id.
#[derive(Clone, Copy)]
struct Change {
    /// The answer is the row as it was.
    before: bool,
    /// The row is replaced as a whole.
    replace: bool,
    /// A row which is not found is inserted.
    upsert: bool,
    /// The request brings rows of virtual fields : with no column left to change, the row is read for them, not
    /// written.
    with_children: bool,
}

/// Converts, checks and writes the columns of an update by id, and reads the row.
async fn updated_row(
    app: &Arc<App>,
    request: &ApiRequest,
    am: &mut AmData,
    query: &mut Document,
    columns: Document,
    change: Change,
    nested: Nested<'_>,
) -> Outcome<Bson> {
    let Change { replace, .. } = change;
    let id = request.param("id").map(str::to_owned);
    let primary_key = request.param("primaryKey").map(|key| key.trim().to_owned()).filter(|key| !key.is_empty());
    let id = schema::typed_id(id.as_deref(), am.schema.as_deref(), primary_key.as_deref(), am.family())?;
    let mut body = Bson::Document(columns);
    let mut asked = Document::new();
    asked.insert("query", query.clone());
    asked.insert("params", am.common.base_params.clone());
    asked.insert("body", body.clone());
    validation::validate("CrudGenPutAndReplaceApi", &Bson::Document(asked), true).map_err(Thrown::validation)?;
    version_is_the_one_read(app, am, primary_key.as_deref(), &id, query, &body).await?;
    // A row may keep the unique values it has. The ones of a row the caller may not reach are taken, as for a row which is
    // not there : the answer would tell which row has them otherwise.
    let is_there = match am.schema.as_deref() {
        Some(schema) if is_limited(query) && to_row::has_unique(schema) => {
            let key = primary_key.clone().or_else(|| schema::primary_key(schema)).unwrap_or_else(|| "_id".to_owned());
            is_truthy(&column_of_row(app, am, primary_key.as_deref(), &id, query, &key).await?)
        }
        _ => true,
    };

    let is_mongo = am.is_documents();
    // From here on, whatever is thrown is answered as a list of errors.
    let as_thrown = |thrown: Thrown| match thrown {
        Thrown::Exception(mut exception) => {
            if exception.stack.is_none() {
                exception.stack = Some(format!("TypeError: {}", exception.message));
            }
            Thrown::Errors(vec![raw_error(*exception)])
        }
        other => other,
    };
    let started = now_millis();
    let mut counted = Vec::new();
    let converted = match am.schema.clone() {
        Some(schema) => {
            // A row which replaces another one is a whole row, like a new one.
            let mode = if replace { Mode::Save } else { Mode::Update };
            let existing = is_there.then_some(&id);
            let rows = Rows { schema: &schema, mode, existing, nested: Some(nested), only_checked: false };
            let converted = converted_rows(app, &request.headers, am, rows, &mut body, &mut counted).await;
            if matches!(converted, Err(Thrown::NotDone(_))) {
                give_back(app, &counted).await;
            }
            converted.map_err(as_thrown)
        }
        None if is_mongo => {
            ids_dates_and_regexes(&mut body);
            Ok(())
        }
        None => Ok(()),
    };
    // The body is the columns as they were made from here on, also when one of them was refused.
    hooks::note_rows(&mut am.common, &body);
    converted?;
    let columns = body.as_document().cloned().unwrap_or_default();
    let change = Change { with_children: nested.transactions.has_virtual(&am.common.request_id), ..change };

    let row = if is_mongo {
        let primary_key = primary_key.as_deref().unwrap_or("_id");
        let changed = changed_document(app, request, am, primary_key, id, query, columns, change).await;
        changed.map_err(|thrown| match thrown {
            Thrown::Exception(exception) => Thrown::Errors(vec![mongo_error(&exception)]),
            other => other,
        })
    } else if replace {
        let kind = am.instance.get("type").cloned().unwrap_or(Bson::Undefined);
        let message = message("AM_00095", &[("type", &kind)]);
        Err(Thrown::Errors(vec![doc! { "code": status::BAD_REQUEST, "message": message }]))
    } else {
        changed_row(app, request, am, primary_key.as_deref(), id, query, &columns, change).await
    };
    am.common.db_query_execution_time_ms = now_millis() - started;
    let row = row?;

    if !is_truthy(&row) && query.get("throwErrorIfRecordNotFound").is_some_and(is_truthy) {
        let message = message("AM_00119", &[]);
        return Err(Thrown::Errors(vec![doc! { "code": status::NOT_FOUND, "message": message }]));
    }
    Ok(row)
}

/// `validateUpdateObjectForConcurrencyUpdate` : a table with a version column (`isConcurrencyControlField` of a
/// column of its schema) is only changed by who read the row as it is now. The version of the row is read : when
/// it has one, and the body does not carry that very value (`!==`, before any conversion), the change is refused
/// and nothing is written. The body gets its new version from the schema (a default, a conversion, a function of
/// the account) like any other column.
///
/// A call from the code of an account skips the check unless it asks for it (`skipConcurrencyControl: false`) :
/// the parameter comes with the call.
///
/// The version of a row the caller may not reach is told nobody ([`column_of_row`]) : for the caller there is no such row.
async fn version_is_the_one_read(
    app: &Arc<App>,
    am: &AmData,
    primary_key: Option<&str>,
    id: &Bson,
    query: &Document,
    body: &Bson,
) -> Outcome<()> {
    if am.common.base_params.get("skipConcurrencyControl").is_some_and(is_truthy) {
        return Ok(());
    }
    let Some(column) = am.schema.as_deref().and_then(to_row::version_column).map(str::to_owned) else { return Ok(()) };
    let row = column_of_row(app, am, primary_key, id, query, &column).await?;
    let of = |row: &Bson| row.as_document().and_then(|row| row.get(&column)).cloned().unwrap_or(Bson::Undefined);
    let (kept, sent) = (of(&row), of(body));
    if is_truthy(&kept) && !am_value::js::value::strict_equals(&kept, &sent) {
        let name = Bson::String(column.clone());
        let text = message("AM_00117", &[("field", &name)]);
        return Err(Thrown::Errors(vec![
            doc! { "type": "invalidValue", "field": column, "message": text, "code": status::BAD_REQUEST },
        ]));
    }
    Ok(())
}

/// Whether a request which reaches one row by its id is limited to some rows beside it : by a hook, or to the rows of the
/// person who calls (`find` of the query).
fn is_limited(query: &Document) -> bool {
    matches!(query.get("find"), Some(Bson::Document(find)) if !find.is_empty())
}

/// The row an update by id is about, with one column of it, before anything is changed. Nothing for a row the caller may not
/// reach ([`is_limited`]).
async fn column_of_row(
    app: &Arc<App>,
    am: &AmData,
    primary_key: Option<&str>,
    id: &Bson,
    query: &Document,
    column: &str,
) -> Outcome<Bson> {
    let select = doc! { column: 1 };
    if !am.is_documents() {
        return sql::find_one(app, am, primary_key, id.clone(), &mut query.clone(), Some(select)).await;
    }
    let mut filter = read::filter_by_id(am, primary_key.unwrap_or("_id"), id.clone(), query.get("find"), false);
    mongo::as_the_driver_sends(&mut filter);
    let row = collection_of(app, am).await?.find_one(filter).projection(select).await.map_err(mongo::exception)?;
    Ok(row.map_or(Bson::Null, Bson::Document))
}

/// Changes a document of MongoDB (`MongodbOps.put`) : the columns are set, unless the body says itself what
/// to do with them (`$inc`, `$push`, ...). A replacement takes the place of the whole document
/// (`MongodbOps.putReplace`).
#[expect(clippy::too_many_arguments, reason = "what an update by id is made of")]
async fn changed_document(
    app: &Arc<App>,
    request: &ApiRequest,
    am: &mut AmData,
    primary_key: &str,
    id: Bson,
    query: &mut Document,
    mut columns: Document,
    change: Change,
) -> Outcome<Bson> {
    use mongodb::options::ReturnDocument;
    let returned = if change.before { ReturnDocument::Before } else { ReturnDocument::After };
    let collection = collection_of(app, am).await?;
    if change.upsert && !change.replace {
        upserted_document_is_checked(app, request, am, &collection, primary_key, &id, query, &mut columns).await?;
    }
    let select = selection(app, am, query).await?;
    let mut filter = read::filter_by_id(am, primary_key, id, query.get("find"), change.upsert);
    mongo::as_the_driver_sends(&mut filter);

    // What the driver of Node.js refuses before it asks the server, in its words.
    let refused = |text: &str| {
        let mut exception = Exception::new(text);
        exception.fields.insert("errmsg", text);
        Thrown::from(exception)
    };
    let starts_with_operator = columns.keys().next().is_some_and(|first| first.starts_with('$'));
    if change.replace {
        if starts_with_operator {
            return Err(refused("Replacement document must not contain atomic operators"));
        }
        let mut row = columns;
        mongo::as_the_driver_sends(&mut row);
        am.common.wrote = true;
        let mut replacing =
            collection.find_one_and_replace(filter, row).upsert(change.upsert).return_document(returned);
        if let Some(projection) = select {
            replacing = replacing.projection(projection);
        }
        let replaced = replacing.await.map_err(mongo::exception)?;
        return Ok(replaced.map_or(Bson::Null, Bson::Document));
    }
    let has_operator = columns.keys().any(|key| key.starts_with('$'));
    if has_operator && !starts_with_operator {
        return Err(refused("Update document requires atomic operators"));
    }
    let mut update = if has_operator {
        columns
    } else {
        doc! { "$set": columns }
    };
    mongo::as_the_driver_sends(&mut update);
    am.common.wrote = true;
    let mut updating = collection.find_one_and_update(filter, update).upsert(change.upsert).return_document(returned);
    if let Some(projection) = select {
        updating = updating.projection(projection);
    }
    let changed = updating.await.map_err(mongo::exception)?;
    Ok(changed.map_or(Bson::Null, Bson::Document))
}

/// What an update of MongoDB which inserts the document it does not find does before it is sent
/// (`MongodbOps.put`) : when the document is not there, the columns are converted the way a new row is, with
/// the id of the request. What is wrong with the row is not said : only what the conversion does on its way
/// happens (numbers API Maker counts are taken).
///
/// The Node.js backend converts a copy of the columns which shares their nested values : what the conversion does
/// inside a nested value (its defaults, the ids of its documents, its converted values) is in the update too. The
/// nested values of the columns are taken back from the converted row so.
#[expect(clippy::too_many_arguments, reason = "what an update by id is made of")]
async fn upserted_document_is_checked(
    app: &Arc<App>,
    request: &ApiRequest,
    am: &AmData,
    collection: &mongodb::Collection<Document>,
    primary_key: &str,
    id: &Bson,
    query: &Document,
    columns: &mut Document,
) -> Outcome<()> {
    let Some(schema) = am.schema.clone() else { return Ok(()) };
    let mut filter = read::filter_by_id(am, primary_key, id.clone(), query.get("find"), true);
    mongo::as_the_driver_sends(&mut filter);
    // Whatever goes wrong here is left aside : the update itself says what is wrong.
    let Ok(None) = collection.find_one(filter).await else { return Ok(()) };
    let mut row = columns.clone();
    row.insert(primary_key, id.clone());
    let mut row = Bson::Document(row);
    let mut counted = Vec::new();
    let rows = Rows { schema: &schema, mode: Mode::Save, existing: None, nested: None, only_checked: false };
    if let Err(Thrown::NotDone(what)) = converted_rows(app, &request.headers, am, rows, &mut row, &mut counted).await {
        give_back(app, &counted).await;
        return Err(Thrown::NotDone(what));
    }
    shared_nested_values(columns, &row);
    Ok(())
}

/// The nested values of the columns as the conversion of the row left them : the ones the Node.js backend shares
/// between the columns and the copy it converts (objects and lists, changed in place).
fn shared_nested_values(columns: &mut Document, converted: &Bson) {
    let Some(converted) = converted.as_document() else { return };
    for (name, value) in columns.iter_mut() {
        let shared = matches!(value, Bson::Document(_) | Bson::Array(_));
        if let Some(changed) =
            converted.get(name).filter(|changed| shared && matches!(changed, Bson::Document(_) | Bson::Array(_)))
        {
            value.clone_from(changed);
        }
    }
}

/// Changes a row of an SQL database (`put` of the SQL kinds) : the row is read first when the answer is the
/// row as it was, changed, and read again. A row which is not there is inserted when the request asks for it
/// (`handleUpsertInUpdateQuery`).
///
/// A request which is limited to some rows (`find` of the query : the owner of the rows, a hook) answers for the others
/// what it answers for a row which is not there : what it reads is asked for with the same conditions as what it changes.
#[expect(clippy::too_many_arguments, reason = "what an update by id is made of")]
async fn changed_row(
    app: &Arc<App>,
    request: &ApiRequest,
    am: &mut AmData,
    primary_key: Option<&str>,
    id: Bson,
    query: &mut Document,
    columns: &Document,
    change: Change,
) -> Outcome<Bson> {
    let Change { before, upsert, .. } = change;
    // What is thrown is answered as a list of errors : as it is before a statement is sent, and once one was
    // sent, the way the database answers its errors when it has its own form.
    let as_raw = |thrown: Thrown| match thrown {
        Thrown::Exception(exception) => Thrown::Errors(vec![raw_error(*exception)]),
        other => other,
    };
    let engine = Arc::clone(&am.engine);
    let of_a_statement = |thrown: Thrown| match thrown {
        Thrown::Exception(exception) => {
            match engine.sql().and_then(|driver| driver.error_after_statement(&exception)) {
                Some(error) => Thrown::Errors(vec![error]),
                None => as_raw(Thrown::Exception(exception)),
            }
        }
        other => as_raw(other),
    };

    let select = sql_selection(app, am, query, false).await.map_err(as_raw)?;
    let (statement, key) =
        sql::update_statement(app, am, primary_key, &id, columns, query.get("find")).await.map_err(as_raw)?;
    let of_schema = am.schema.as_deref().map(schema::key_columns).unwrap_or_default();
    let limited = is_limited(query);
    // The update can change what the row is found by : it is read by its key then, which is read before when the id of the
    // request is not all of it.
    let own = match of_schema.as_slice() {
        _ if !limited => None,
        [] => None,
        [column] if *column == key => Some(doc! { column: id.clone() }),
        several => {
            let selected: Document = several.iter().map(|column| (column.clone(), Bson::Int32(1))).collect();
            let there = sql::find_one(app, am, primary_key, id.clone(), query, Some(selected)).await;
            key_of_row(several, &there.map_err(of_a_statement)?)
        }
    };
    let mut existing = if before || upsert {
        sql::find_one(app, am, primary_key, id.clone(), query, select.clone()).await.map_err(of_a_statement)?
    } else {
        Bson::Undefined
    };
    if upsert && !is_truthy(&existing) {
        // The row is not there : it is inserted, as a new row with the id of the request.
        existing = Bson::Null;
        let mut row = columns.clone();
        row.insert(key.clone(), id.clone());
        let mut row = Bson::Document(row);
        if let Some(schema) = am.schema.clone() {
            let mut counted = Vec::new();
            let rows = Rows { schema: &schema, mode: Mode::Save, existing: None, nested: None, only_checked: false };
            let converted = converted_rows(app, &request.headers, am, rows, &mut row, &mut counted).await;
            if matches!(converted, Err(Thrown::NotDone(_))) {
                give_back(app, &counted).await;
            }
            converted.map_err(as_raw)?;
        }
        // A new row need not be one the hooks ask for : it is read by the key it comes with then. (Not when a row the caller may
        // not reach has that key : a trigger of the table can give the new one another.)
        let mut new = if limited { key_of_row(&of_schema, &row) } else { None };
        if new.is_some() {
            let there = sql::rows_found_by(app, am, std::slice::from_ref(&new), None, None).await;
            new = new.filter(|_| there.is_ok_and(|there| there.is_empty()));
        }
        let insert = sql::insert_statement(app, am, &row, false).await.map_err(as_raw)?;
        let inserted = sql::insert_rows(app, am, &insert, &row).await.map_err(of_a_statement)?;
        let saved = match inserted {
            // A generated API, and a table without a primary key, answer what the driver gave : nothing, where
            // the statement gives no rows.
            sql::Inserted::Answer(answer) => answer,
            // The row is read by what the request asks for, which is there now.
            sql::Inserted::Found(_) => {
                let row = row_written(app, am, (primary_key, &id), query, select.clone(), new).await;
                row.map_err(of_a_statement)?
            }
        };
        // Without anything to answer for the insert, the update goes on as for a row which was there.
        if is_truthy(&saved) {
            return Ok(if before { Bson::Null } else { saved });
        }
    }

    // A row which brings no column to change, only rows of its virtual fields (the items added to an order which is
    // there), or only its key on the way of a master save, is not written : `UPDATE … WHERE …` without a column is no
    // statement. It is read, as after an update, for the rows which belong to it.
    let unchanged =
        columns.is_empty() && am.kind.schema && (change.with_children || am.common.internals.saved.is_some());
    let (answer, changed) = if unchanged {
        (Bson::Undefined, false)
    } else {
        // An upsert which inserted the row noted nothing it saved : the columns are noted when they are updated.
        am.common.rows.update(columns.keys());
        sql::update_row(app, am, &statement).await.map_err(of_a_statement)?
    };
    if before {
        return Ok(existing);
    }
    if !am.kind.schema {
        // A generated API answers what the driver gave.
        return Ok(answer);
    }
    if limited {
        let own = own.filter(|_| changed);
        return row_written(app, am, (primary_key, &id), query, select, own).await.map_err(of_a_statement);
    }
    // The row is read again by the id as the request wrote it.
    let sent = request.param("id").map_or(Bson::Undefined, |id| Bson::String(id.to_owned()));
    let rows = sql::rows_with(app, am, &key, sent, select).await.map_err(of_a_statement)?;
    Ok(rows.into_iter().next().unwrap_or(Bson::Undefined))
}

/// The row a request wrote in an SQL database, as it is now : by the id the request names, and by what the request is limited
/// to beside it (`find` of the query). By the id alone, a row the caller may not reach would be the answer of an update
/// which changed nothing.
///
/// What was written can be a row the request no longer asks for : the update of an order which is `new` makes it `paid`, and a
/// new row need not be one a hook asks for. It is read by its key then (`own`), which is given only when it is known to be the
/// one of the row the request wrote. When several rows have that key, nothing says which of them it is.
async fn row_written(
    app: &App,
    am: &AmData,
    (primary_key, id): (Option<&str>, &Bson),
    query: &mut Document,
    select: Option<Document>,
    own: Option<Document>,
) -> Outcome<Bson> {
    let row = sql::find_one(app, am, primary_key, id.clone(), query, select.clone()).await?;
    if is_truthy(&row) || own.is_none() {
        return Ok(if is_truthy(&row) { row } else { Bson::Undefined });
    }
    let within = read::own_rows(am);
    let mut rows = sql::rows_found_by(app, am, &[own], within.as_ref(), select).await?;
    Ok(if rows.len() == 1 { rows.remove(0) } else { Bson::Undefined })
}

/// Converts, checks and inserts the rows of a request, and reads them back. Without `with_rows` (`returnData=false`)
/// they are not read back : the answer is how many were saved. Whatever is thrown on the way is answered as a list
/// of errors : an exception as it is, an error of MongoDB in the words API Maker has for it.
#[expect(clippy::too_many_arguments, reason = "a save, and what its answer holds")]
async fn saved_rows(
    app: &Arc<App>,
    headers: &Document,
    am: &mut AmData,
    query: &mut Document,
    body: &mut Bson,
    counted: &mut Vec<(String, f64)>,
    nested: Nested<'_>,
    with_rows: bool,
    found: &mut Vec<Option<Document>>,
) -> Outcome<Bson> {
    let is_mongo = am.is_documents();
    let many = matches!(body, Bson::Array(_));
    // An exception is answered with the name of its kind before its message, like the stack of JavaScript.
    let as_thrown = |thrown: Thrown| match thrown {
        Thrown::Exception(mut exception) => {
            if exception.stack.is_none() {
                exception.stack = Some(format!("TypeError: {}", exception.message));
            }
            Thrown::Errors(vec![raw_error(*exception)])
        }
        other => other,
    };

    if !is_mongo {
        set_missing_fields(am.schema.as_deref(), body, true).map_err(as_thrown)?;
    }
    match am.schema.clone() {
        Some(schema) => {
            let rows =
                Rows { schema: &schema, mode: Mode::Save, existing: None, nested: Some(nested), only_checked: false };
            converted_rows(app, headers, am, rows, body, counted).await.map_err(as_thrown)?;
        }
        None if is_mongo => ids_dates_and_regexes(body),
        None => {}
    }
    if !is_mongo {
        set_missing_fields(am.schema.as_deref(), body, false).map_err(as_thrown)?;
    }
    if is_empty(body) {
        let message = message("AM_00098", &[]);
        return Err(Thrown::Errors(vec![doc! { "code": status::BAD_REQUEST, "message": message }]));
    }

    if is_mongo {
        return inserted_documents(app, am, query, body, with_rows, found).await.map_err(|thrown| match thrown {
            Thrown::Exception(exception) => Thrown::Errors(vec![mongo_error(&exception)]),
            other => other,
        });
    }

    let as_raw = |thrown: Thrown| match thrown {
        Thrown::Exception(exception) => Thrown::Errors(vec![raw_error(*exception)]),
        other => other,
    };
    // What is thrown once the statement ran is answered the way the database answers its errors, when it has
    // its own form.
    let engine = Arc::clone(&am.engine);
    let after_the_statement = |thrown: Thrown| match thrown {
        Thrown::Exception(exception) => {
            match engine.sql().and_then(|driver| driver.error_after_statement(&exception)) {
                Some(error) => Thrown::Errors(vec![error]),
                None => as_raw(Thrown::Exception(exception)),
            }
        }
        other => as_raw(other),
    };
    let insert = sql::insert_statement(app, am, body, true).await.map_err(as_raw)?;
    // Somebody whose requests can be limited to some rows is told of no other one.
    let hooks = &am.common.hooks;
    let reaches_some = am.common.internals.serves_a_caller() && (hooks.own_rows.is_some() || hooks.any());
    let taken = if reaches_some { sql::keys_taken(app, am, body).await.map_err(as_raw)? } else { HashSet::new() };
    let known = |mut by: sql::FoundBy| {
        let is_taken = |key: &Document| sql::text_of_key(key, key.keys()).is_some_and(|key| taken.contains(&key));
        by.rows.iter_mut().filter(|key| key.as_ref().is_some_and(is_taken)).for_each(|key| *key = None);
        by
    };
    // The rows of virtual fields are linked to their rows by the order of these.
    let in_order = |by: &sql::FoundBy| if by.in_order { by.rows.clone() } else { Vec::new() };
    if !with_rows {
        // An insert which worked saved every row it was given : what fails is thrown.
        if let sql::Inserted::Found(by) = sql::insert_rows(app, am, &insert, body).await.map_err(as_raw)? {
            *found = in_order(&known(by));
        }
        return Ok(count_only(SAVED_ROWS_COUNT, rows_given(body)));
    }
    // What the request selects is worked out before the insert, so that what is not done here is known in time.
    // What is wrong with it is said after the insert, where the Node.js backend finds it.
    let select = sql_selection(app, am, query, false).await;
    if let Err(Thrown::NotDone(what)) = select {
        return Err(Thrown::NotDone(what));
    }
    Ok(match sql::insert_rows(app, am, &insert, body).await.map_err(as_raw)? {
        sql::Inserted::Answer(answer) => answer,
        sql::Inserted::Found(by) if by.rows.is_empty() => Bson::Array(Vec::new()),
        sql::Inserted::Found(by) => {
            let by = known(by);
            *found = in_order(&by);
            let select = select.map_err(after_the_statement)?;
            let rows = rows_saved(app, am, &by, body, select).await.map_err(after_the_statement)?;
            if many { Bson::Array(rows) } else { rows.into_iter().next().unwrap_or(Bson::Undefined) }
        }
    })
}

/// The rows a save inserted into an SQL database, as they are now : by what finds each of them for certain, and only rows of the
/// person, whose rows the request may reach only. By a number too far, the answer would hold a row of somebody else.
async fn rows_saved(
    app: &App,
    am: &AmData,
    by: &sql::FoundBy,
    sent: &Bson,
    select: Option<Document>,
) -> Outcome<Vec<Bson>> {
    let within = read::own_rows(am);
    let rows = sql::rows_found_by(app, am, &by.rows, within.as_ref(), select.clone()).await?;
    if rows.len() <= by.rows.iter().flatten().count() {
        return Ok(rows);
    }
    // The schema calls a column the key which several rows have the value of (a list of versions) : the ones which hold what was
    // written. A column whose values can not be compared leaves them unknown.
    let written = written_exactly(&by.rows, sent);
    Ok(sql::rows_found_by(app, am, &written, within.as_ref(), select).await.unwrap_or_default())
}

/// What finds each saved row by its key and by what was written into its other columns, as far as a database keeps it as it is :
/// texts, whole numbers, flags and ids.
fn written_exactly(found: &[Option<Document>], sent: &Bson) -> Vec<Option<Document>> {
    /// A longer text can be in a column whose values are not compared.
    const LONGEST: usize = 255;
    let is_kept = |value: &Bson| match value {
        Bson::String(text) => !text.is_empty() && text.len() <= LONGEST,
        Bson::Double(number) => number.fract() == 0.0,
        Bson::Int32(_) | Bson::Int64(_) | Bson::Boolean(_) | Bson::ObjectId(_) => true,
        _ => false,
    };
    let rows = match sent {
        Bson::Array(rows) => rows.as_slice(),
        row => std::slice::from_ref(row),
    };
    let exactly = |(found, row): (&Option<Document>, &Bson)| {
        let mut exactly = found.clone()?;
        for (column, value) in row.as_document()?.iter().filter(|(_, value)| is_kept(value)) {
            if !exactly.contains_key(column) {
                exactly.insert(column.clone(), value.clone());
            }
        }
        Some(exactly)
    };
    found.iter().zip(rows).map(exactly).collect()
}

/// The lock of the table of a request, when its schema asks for unique values (`getLockSchemaApisForTable`) :
/// waited for until it is free.
async fn table_lock(app: &App, am: &AmData) -> Option<locks::Held> {
    let calculated = am.schema.as_deref()?.get_document("calculated").ok()?;
    if !calculated.get("hasSuperKey").is_some_and(is_truthy) {
        return None;
    }
    let user = am.common.user_id().map(|id| id.to_hex()).unwrap_or_default();
    let instance = am.instance.get_str("name").unwrap_or_default();
    let key =
        locks::table_key(&user, instance, am.common.base_param("dbEnvironment"), am.common.base_param("collection"));
    locks::take(&app.events, &key).await
}

/// The columns of the table of SQL a write is for which hold JSON values, as its database says
/// ([`crate::engine::SqlDriver::json_columns`]) : they take a list where their schema says they hold one value
/// ([`to_row::With::json`]). They are asked for only when a row gives a list to such a column : nothing is asked
/// otherwise. A catalog which can not be read leaves the list refused, as it is for other columns.
async fn json_columns(app: &App, am: &AmData, schema: &Document, body: &Bson) -> Vec<String> {
    let Some(driver) = am.engine.sql() else { return Vec::new() };
    let Ok(properties) = schema.get_document("properties") else { return Vec::new() };
    // A list of a virtual field is rows of another table : no value of a column.
    let holds_one = |property: &Bson| match property {
        Bson::Array(_) => false,
        // A column of free data takes a list by what its schema says.
        property if schema::is_json(property) => false,
        Bson::Document(property) => !property.get("isVirtualField").is_some_and(is_truthy),
        _ => true,
    };
    let gives_list = |row: &Bson| {
        row.as_document().is_some_and(|row| {
            row.iter()
                .any(|(name, value)| matches!(value, Bson::Array(_)) && properties.get(name).is_some_and(holds_one))
        })
    };
    let asks = match body {
        Bson::Array(rows) => rows.iter().any(gives_list),
        row => gives_list(row),
    };
    if !asks {
        return Vec::new();
    }
    match driver.json_columns(app, am).await {
        Ok(columns) => columns,
        Err(thrown) => {
            tracing::debug!(?thrown, "the JSON columns of a table could not be asked for");
            Vec::new()
        }
    }
}

/// Converts and checks the rows of a request for a table with a schema (`convertAndValidate`), asking the table
/// for the values which have to be unique. `existing` is the id of the row which is updated : that row may
/// keep its own values.
async fn converted_rows(
    app: &Arc<App>,
    headers: &Document,
    am: &AmData,
    rows: Rows<'_>,
    body: &mut Bson,
    counted: &mut Vec<(String, f64)>,
) -> Outcome<()> {
    let Rows { schema, mode, existing, nested, only_checked } = rows;
    let table = Table { schema, family: am.family() };
    // The columns which are stored encrypted or hashed are secured with what the secret of the account says.
    let keys = am.common.secret.as_ref().map(|secret| app.keys_of_secret(secret));
    let secret = Some(to_row::Secret::of(keys.as_ref()));
    let json = json_columns(app, am, schema, body).await;
    // The functions the schema has for its columns are code of the account : they run where that code runs.
    let of_request = || crate::functions::OfRequest { app, am: &am.common, headers };
    // Many rows whose conversion asks nothing of their table, and saves nothing elsewhere on the way, are
    // converted side by side : the functions they need called at the same time are called together.
    if nested.is_none_or(|nested| nested.saved.is_none())
        && let Bson::Array(many) = &mut *body
        && many.len() > 1
        && to_row::side_by_side(schema)
        && !to_row::hold_rows(schema, many)
    {
        let calls = crate::functions::Calls::new(of_request());
        to_row::rows_side_by_side(table, mode, many, &calls, secret, &json).await?;
        return unique_combinations(app, headers, am, schema, body, existing).await;
    }
    let functions = of_request();
    let functions = Some(&functions as &dyn to_row::Functions);
    let mut conversion = Conversion::new(table, mode, to_row::With { functions, secret, json: &json })?;
    let saving = nested.map(|nested| Saving {
        app,
        am,
        headers,
        query: nested.query,
        transactions: nested.transactions,
        saved: nested.saved,
    });
    let many = matches!(body, Bson::Array(_));
    let count = match &*body {
        Bson::Array(rows) => rows.len(),
        _ => 1,
    };
    for index in 0..count {
        // What is wrong with one row is answered before the next one is looked at.
        if many && conversion.has_errors() {
            return conversion.finish();
        }
        let row = match &mut *body {
            Bson::Array(rows) => &mut rows[index],
            row => row,
        };
        // A row of a master save gets the ids of the rows which were saved before it.
        if let (Some(saved), Some(properties)) = (saving.and_then(|saving| saving.saved), schema.get("properties")) {
            nested::keys_from_saved(properties, row, &am.common.base_params, saved);
        }
        let counters = conversion.convert(row).await?;
        // The rows of other tables given in place of their ids are saved, in their order, and their ids take
        // their places. A save which fails ends the conversion : with what was wrong up to that row.
        for mut other in conversion.other_rows() {
            let Some(saving) = saving else {
                return Err(Thrown::NotDone("row saved into the table a column refers to"));
            };
            if other.is_virtual {
                nested::note_virtual(&saving, index, other.column(), other.property, other.row);
                continue;
            }
            let given = std::mem::take(&mut other.row);
            match nested::save_or_update(saving, Some(&other.property), given, Wanted::Id).await {
                Ok(id) => conversion.saved_other(row, &other, id).await?,
                Err(Thrown::Errors(errors)) => {
                    conversion.refuse_from(other.errors_before, errors);
                    return conversion.finish();
                }
                Err(thrown) => return Err(thrown),
            }
        }
        let mut numbers = Vec::with_capacity(counters.len());
        if only_checked && !counters.is_empty() {
            // The Node.js backend reads the name of the instance of the request there, and a request which
            // only checks rows has none.
            return Err(Thrown::exception("Cannot read properties of undefined (reading 'name')"));
        }
        for counter in &counters {
            numbers.push(next_number(app, headers, am, counter, counted).await?);
        }
        let pending = conversion.validate(row, index, numbers).await?;
        let mut added = 0;
        for unique in pending {
            let find = doc! { unique.field.clone(): unique.value.clone() };
            let errors = match rows_with(app, headers, am, find, doc! { unique.field.clone(): 1 }, existing).await {
                Ok(found) if !found.is_empty() => vec![conversion.unique_error(&unique)],
                Ok(_) => {
                    // Not in the table : another row of the request may have the value.
                    let twice = match &*body {
                        Bson::Array(rows) => {
                            let others: Vec<Bson> = rows
                                .iter()
                                .enumerate()
                                .filter(|(other, _)| *other != index)
                                .map(|(_, row)| row.clone())
                                .collect();
                            values_at(&Bson::Array(others), &unique.field)
                                .iter()
                                .any(|value| am_value::js::value::strict_equals(value, &unique.value))
                        }
                        _ => false,
                    };
                    if twice { vec![conversion.unique_error(&unique)] } else { Vec::new() }
                }
                Err(Thrown::Errors(errors)) => errors,
                Err(other) => return Err(other),
            };
            let at = unique.at + added;
            added += errors.len();
            conversion.refuse_at(at, errors);
        }
    }
    conversion.finish()?;
    // The rows of virtual fields are linked to their rows once these are written : a field whose rows can not be
    // linked refuses the request before anything is.
    if let Some(saving) = &saving {
        nested::check_links(saving).await?;
    }
    unique_combinations(app, headers, am, schema, body, existing).await
}

/// What the rows of a request are converted for.
#[derive(Clone, Copy)]
struct Rows<'a> {
    /// The schema of their table.
    schema: &'a Document,
    /// New rows, or columns of rows which are there.
    mode: Mode,
    /// The id of the row which is updated.
    existing: Option<&'a Bson>,
    /// What saving the rows of other tables found in the rows needs. Without it such a row is not saved here.
    nested: Option<Nested<'a>>,
    /// The rows are only checked, for a caller which is no API of their table : a number API Maker counts
    /// for a column can not be given then.
    only_checked: bool,
}

/// What is wrong with rows for a table, found as a write of the table finds it (`ConvertObjectToSchema.main`
/// with the schema of the table) : nothing is written. `am` is made for the table by who asks.
///
/// # Errors
///
/// What is thrown besides what is wrong with the rows, and [`Thrown::NotDone`] for what is not done here
/// yet.
pub(crate) async fn errors_of_rows(
    app: &Arc<App>,
    headers: &Document,
    am: &AmData,
    mode: Mode,
    data: &mut Bson,
) -> Outcome<Vec<ResponseError>> {
    let Some(schema) = am.schema.as_deref() else { return Ok(Vec::new()) };
    let rows = Rows { schema, mode, existing: None, nested: None, only_checked: true };
    match converted_rows(app, headers, am, rows, data, &mut Vec::new()).await {
        Ok(()) => Ok(Vec::new()),
        Err(Thrown::Errors(errors)) => Ok(errors),
        Err(thrown) => Err(thrown),
    }
}

/// What a request which may save rows of other tables on its way shares with the calls it makes for them.
#[derive(Clone, Copy)]
struct Nested<'a> {
    /// What the request selects and which references it asks for.
    query: &'a Document,
    /// What the request saved and changed so far.
    transactions: &'a Arc<Transactions>,
    /// The row each table got last, on the way of one row of a master save.
    saved: Option<&'a Arc<SavedRows>>,
}

/// The next number of a column API Maker counts for (`generateValueForAutoIncrement`) : the count is kept in the
/// Redis of the installation, and starts over above the highest number the table has when it is behind.
/// `counted` gets what was added to which count.
async fn next_number(
    app: &Arc<App>,
    headers: &Document,
    am: &AmData,
    counter: &Counter,
    counted: &mut Vec<(String, f64)>,
) -> Outcome<Counted> {
    use am_value::js::number::{number_to_string, string_to_number};
    let key = format!(
        "AM:important:auto-increment:{}:{}:{}:{}:{}",
        am.common.user.get_str("apiPath").unwrap_or_default(),
        am.instance.get_str("name").unwrap_or_default(),
        am.common.base_param("dbEnvironment"),
        am.common.base_param("collection"),
        counter.path.join(".")
    );
    let Some(mut connection) = app.events.connection().await else {
        return Err(Thrown::exception(format!(
            "The Redis of the installation can not be reached : the next number of '{}' can not be counted.",
            counter.path.join(".")
        )));
    };
    let failed = |error: redis::RedisError| Thrown::exception(error.to_string());
    let text: String = redis::cmd("INCRBYFLOAT")
        .arg(&key)
        .arg(number_to_string(counter.step))
        .query_async(&mut connection)
        .await
        .map_err(failed)?;
    counted.push((key.clone(), counter.step));
    let mut number = string_to_number(&text);
    let mut errors = Vec::new();
    let mut keep = false;

    if number <= counter.start {
        // The count is new, or behind : the highest number of the table says where it goes on.
        let column = counter.path.last().cloned().unwrap_or_default();
        let mut asked = Document::new();
        asked.insert("find", Document::new());
        asked.insert("select", doc! { column.clone(): 1 });
        asked.insert("sort", doc! { column.clone(): -1 });
        asked.insert("limit", 1);
        let mut headers = headers.clone();
        headers.insert(header::GET_ENCRYPTED_DATA, Bson::Undefined);
        headers.insert(header::ENCRYPTED_PAYLOAD, Bson::Undefined);
        let internals = Internals { is_internal_api_call: true, skip_hook_execution: true, ..Internals::default() };
        let internals = am.common.within(internals);
        match deep::query(app, headers, asked, &own_table(am), am.schema.is_some(), internals).await {
            Ok(rows) => {
                let highest = rows.first().and_then(Bson::as_document).and_then(|row| row.get(&column));
                let highest = highest.filter(|highest| is_truthy(highest)).map_or(0.0, am_value::js::value::to_number);
                if highest >= number {
                    number = highest + counter.step;
                    keep = true;
                }
            }
            Err(Thrown::Errors(found)) => errors = found,
            Err(other) => return Err(other),
        }
    }
    if number < counter.start {
        number = counter.start;
        keep = true;
    }
    if keep {
        let _: () = redis::cmd("SET")
            .arg(&key)
            .arg(number_to_string(number))
            .query_async(&mut connection)
            .await
            .map_err(failed)?;
    }
    Ok(Counted { number, errors })
}

/// Takes back what was added to the counts of a request which is not done here.
async fn give_back(app: &App, counted: &[(String, f64)]) {
    let Some(mut connection) = app.events.connection().await else { return };
    for (key, step) in counted {
        let taken: redis::RedisResult<String> = redis::cmd("INCRBYFLOAT")
            .arg(key)
            .arg(am_value::js::number::number_to_string(-step))
            .query_async(&mut connection)
            .await;
        if let Err(error) = taken {
            tracing::warn!(%error, key, "a counted number could not be given back");
        }
    }
}

/// The rows of the table of a request which match a `find`, read by its query API inside the process
/// (`getDataForUnique`). A row which is updated is not counted as another one with its values.
async fn rows_with(
    app: &Arc<App>,
    headers: &Document,
    am: &AmData,
    mut find: Document,
    select: Document,
    existing: Option<&Bson>,
) -> Outcome<Vec<Bson>> {
    if let Some(existing) = existing.filter(|existing| is_truthy(existing)) {
        let key = Some(am.common.base_param("primaryKey")).filter(|key| !key.is_empty()).map(str::to_owned);
        let key = key.or_else(|| am.schema.as_deref().and_then(schema::primary_key)).or_else(|| {
            let properties = am.schema.as_deref()?.get_document("properties").ok()?;
            ["_id", "id"].into_iter().find(|name| properties.get(*name).is_some_and(is_truthy)).map(str::to_owned)
        });
        if let Some(key) = key {
            find.insert(key, doc! { "$ne": existing.clone() });
        }
    }
    let mut asked = Document::new();
    asked.insert("find", find);
    asked.insert("select", select);
    let mut headers = headers.clone();
    headers.insert(header::GET_ENCRYPTED_DATA, Bson::Undefined);
    headers.insert(header::ENCRYPTED_PAYLOAD, Bson::Undefined);
    let internals = Internals { is_internal_api_call: true, skip_hook_execution: true, ..Internals::default() };
    let internals = am.common.within(internals);
    deep::query(app, headers, asked, &own_table(am), am.schema.is_some(), internals).await
}

/// The table of a request, as the target of a query made inside the process.
fn own_table(am: &AmData) -> Target {
    Target {
        api_path: am.common.api_path().to_owned(),
        instance: am.common.base_param("instanceName").to_owned(),
        database: am.common.base_param("dbEnvironment").to_owned(),
        collection: am.common.base_param("collection").to_owned(),
        column: None,
        schema: am.schema.clone(),
        property: None,
        source: None,
    }
}

/// The combinations of columns a schema asks to be unique (`schema.validations`, `processDataValidation`) : no
/// row of the table and no other row of the request may have the values a row has for them.
async fn unique_combinations(
    app: &Arc<App>,
    headers: &Document,
    am: &AmData,
    schema: &Document,
    body: &Bson,
    existing: Option<&Bson>,
) -> Outcome<()> {
    let Ok(validations) = schema.get_array("validations") else { return Ok(()) };
    let rows: Vec<&Bson> = match body {
        Bson::Array(rows) => rows.iter().collect(),
        row => vec![row],
    };
    let many = matches!(body, Bson::Array(_));
    let mut errors: Vec<ResponseError> = Vec::new();
    for validation in validations {
        if !errors.is_empty() {
            break;
        }
        let Some(paths) = validation.as_document().and_then(|validation| validation.get_array("paths").ok()) else {
            continue;
        };
        let paths: Vec<&str> = paths.iter().filter_map(Bson::as_str).collect();
        if paths.is_empty() {
            continue;
        }
        for (index, row) in rows.iter().enumerate() {
            if many && !errors.is_empty() {
                break;
            }
            // What the row has for the columns : a row with none of them is not checked.
            let (mut find, mut select) = (Document::new(), Document::new());
            for path in &paths {
                if let Some(first) = values_at(row, path).first() {
                    find.insert(
                        *path,
                        match first.as_ref() {
                            Bson::ObjectId(id) => Bson::String(id.to_hex()),
                            other => other.clone(),
                        },
                    );
                }
                select.insert(*path, 1);
            }
            if find.is_empty() {
                continue;
            }
            let refused = match rows_with(app, headers, am, find.clone(), select, existing).await {
                Ok(found) if !found.is_empty() => true,
                Ok(_) => {
                    many && rows.iter().enumerate().any(|(other, row)| {
                        other != index
                            && paths.iter().all(|path| {
                                let of_row = values_at(row, path).first().filter(|value| is_truthy(value)).cloned();
                                let of_this = find.get(*path).filter(|value| is_truthy(value));
                                match (of_row.as_deref(), of_this) {
                                    (Some(left), Some(right)) => is_equal(left, right),
                                    (None, None) => true,
                                    _ => false,
                                }
                            })
                    })
                }
                Err(Thrown::Errors(found)) => {
                    errors.extend(found);
                    false
                }
                Err(other) => return Err(other),
            };
            if refused {
                errors.push(combination_error(validation.as_document(), &paths, index)?);
            }
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(Thrown::Errors(errors)) }
}

/// lodash `_.isEqual` of two values of rows : numbers by their value, anything else as it is.
fn is_equal(left: &Bson, right: &Bson) -> bool {
    match (am_value::js::value::as_number(left), am_value::js::value::as_number(right)) {
        (Some(left), Some(right)) => left == right || (left.is_nan() && right.is_nan()),
        (None, None) => left == right,
        _ => false,
    }
}

/// The error of a combination of values which is there already (`uniqueCombination`).
fn combination_error(validation: Option<&Document>, paths: &[&str], index: usize) -> Outcome<ResponseError> {
    #[expect(clippy::cast_precision_loss, reason = "the position of a row")]
    let index = number_value(index as f64);
    let of = |name: &str| validation.and_then(|validation| validation.get(name)).cloned().unwrap_or(Bson::Undefined);
    let (kind, name) = (of("type"), of("name"));
    let joined = Bson::String(paths.join("', '"));
    let data =
        [("validationType", &kind), ("validationName", &name), ("validationPath", &joined), ("dataIndex", &index)];
    let product_words = || {
        let id = if is_truthy(&name) { "AM_00007" } else { "AM_00008" };
        Bson::String(message(id, &data))
    };
    let text = match validation.and_then(|validation| validation.get("errorMessage")).filter(|text| is_truthy(text)) {
        None => product_words(),
        Some(Bson::String(text)) => Bson::String(text.clone()),
        // An object of words : the product's.
        Some(Bson::Document(texts)) if !texts.is_empty() => product_words(),
        // An empty object, a list, a number : no words (the Node.js backend leaves the message out).
        Some(_) => Bson::Undefined,
    };
    let mut error = doc! { "type": "uniqueCombination" };
    error.insert("dataIndex", index);
    error.insert("message", text);
    error.insert("code", status::BAD_REQUEST);
    Ok(error)
}

/// Inserts documents into MongoDB and reads them back with what the request selects (`MongodbOps.post`).
/// The documents `insertMany` of the driver of Node.js sends for rows, which it looks at one after the other
/// before it sends anything (`BulkOperationBase.raw`) : a row which is nothing makes it take the operation itself
/// for the document (`{ document: null }`), a list is no operation, and a row which is a plain value can not be
/// given its id.
fn documents_of_insert_many(rows: &[Bson]) -> Outcome<Vec<Document>> {
    let mut documents = Vec::with_capacity(rows.len());
    for row in rows {
        documents.push(match row {
            Bson::Document(document) => document.clone(),
            Bson::Null | Bson::Undefined => doc! { "document": Bson::Null },
            Bson::Array(_) => {
                let text = "Operation passed in cannot be an Array";
                let mut exception = Exception::new(text);
                exception.fields.insert("errmsg", text);
                return Err(Thrown::from(exception));
            }
            other => {
                let kind = match other {
                    Bson::String(_) => "string",
                    Bson::Boolean(_) => "boolean",
                    _ => "number",
                };
                return Err(Thrown::exception(format!("Cannot create property '_id' on {kind} '{}'", to_text(other))));
            }
        });
    }
    Ok(documents)
}

/// Inserts the documents of a save, and reads them back : the answer is the row, or the rows. Without `with_rows`
/// (`returnData=false`) it is how many were inserted, and nothing is read.
async fn inserted_documents(
    app: &Arc<App>,
    am: &mut AmData,
    query: &mut Document,
    body: &Bson,
    with_rows: bool,
    found: &mut Vec<Option<Document>>,
) -> Outcome<Bson> {
    let collection = collection_of(app, am).await?;
    let ids: Vec<Bson> = match body {
        Bson::Array(rows) => {
            let mut documents = documents_of_insert_many(rows)?;
            documents.iter_mut().for_each(mongo::as_the_driver_sends);
            am.common.wrote = true;
            let inserted = collection.insert_many(documents).await.map_err(mongo::exception)?;
            (0..inserted.inserted_ids.len()).filter_map(|index| inserted.inserted_ids.get(&index).cloned()).collect()
        }
        row => {
            let mut document = row.as_document().cloned().unwrap_or_default();
            mongo::as_the_driver_sends(&mut document);
            if document.get("_id").is_none_or(is_nullish) {
                document.insert("_id", ObjectId::new());
            }
            let id = document.get("_id").cloned().unwrap_or(Bson::Null);
            // The answer of the server itself is read : it names the value which is there already.
            let client = client_of(app, am).await?;
            let mut command =
                doc! { "insert": am.common.base_param("collection"), "documents": [document], "ordered": true };
            // How sure the write has to be is what the connection of the instance asks for.
            let concern = collection.write_concern().and_then(|concern| serde_json::to_value(concern).ok());
            if let Some(concern) = concern.map(am_value::json5::from_json).filter(|concern| !is_empty(concern)) {
                command.insert("writeConcern", concern);
            }
            am.common.wrote = true;
            let reply =
                client.database(am.common.base_param("dbUser")).run_command(command).await.map_err(mongo::exception)?;
            let refused =
                reply.get_array("writeErrors").ok().and_then(|errors| errors.first()).and_then(Bson::as_document);
            let refused = refused.or_else(|| reply.get_document("writeConcernError").ok());
            if let Some(refused) = refused {
                let text = refused.get_str("errmsg").unwrap_or_default();
                let mut exception = Exception::new(text);
                exception.fields.insert("code", refused.get("code").cloned().unwrap_or(Bson::Undefined));
                exception.fields.insert("errmsg", text);
                if let Some(value) = refused.get("keyValue") {
                    exception.fields.insert("keyValue", value.clone());
                }
                return Err(Thrown::from(exception));
            }
            vec![id]
        }
    };
    *found = ids.iter().map(|id| Some(doc! { "_id": id.clone() })).collect();

    if !with_rows {
        return Ok(count_only(SAVED_ROWS_COUNT, u64::try_from(ids.len()).unwrap_or(u64::MAX)));
    }
    let select = selection(app, am, query).await?;
    let own = read::own_rows(am);
    let count = ids.len();
    let mut asked = doc! { "find": flat::both(doc! { "_id": { "$in": ids } }, own.as_ref()) };
    asked.insert("select", select.map_or(Bson::Undefined, Bson::Document));
    // `MongodbOps.query` makes the selection of what it is given once more (`getSelect`), in the very object the
    // advisor noted : the columns come out in the order of the schema.
    if asked.get("select").is_some_and(is_truthy) {
        selection(app, am, &mut asked).await?;
    }
    let mut rows = find_rows(app, am, &collection, &mut asked, crate::consts::MAX_ROWS_RETURN).await?;
    if rows.len() > count {
        // Several rows of a time series can have one id : the ones which hold what was written.
        let written: Vec<Document> = written_exactly(found, body).into_iter().flatten().collect();
        asked.insert("find", flat::both(doc! { "$or": written }, own.as_ref()));
        rows = find_rows(app, am, &collection, &mut asked, crate::consts::MAX_ROWS_RETURN).await?;
    }
    Ok(if matches!(body, Bson::Array(_)) {
        Bson::Array(rows)
    } else {
        rows.into_iter().next().unwrap_or(Bson::Undefined)
    })
}

/// An exception as the object it is, answered in a list of errors : its stack, its message, and what else it
/// carries.
fn raw_error(exception: Exception) -> ResponseError {
    let mut error = Document::new();
    error.insert("stack", exception.stack.map_or(Bson::Undefined, Bson::String));
    error.insert("message", exception.message);
    error.extend(exception.fields);
    error
}

/// The code of an error of the server of MongoDB : a whole number. Nothing for an error the server did not
/// make.
pub(super) fn mongo_code(exception: &Exception) -> Option<i64> {
    #[expect(clippy::cast_possible_truncation, reason = "a code of an error")]
    let code = exception
        .fields
        .get("code")
        .and_then(am_value::js::value::as_number)
        .filter(|code| code.fract() == 0.0)
        .map(|code| code as i64);
    code
}

/// The words API Maker has for an error of MongoDB which is not about a value which is there already
/// (`MongoErrorCodeUtils.getErrorMessage`) : its own for a few codes, the ones of the server for the others.
pub(super) fn mongo_words(code: Option<i64>, exception: &Exception) -> String {
    match code {
        Some(0) => "OK".to_owned(),
        Some(26) => "Collection is not present in database.".to_owned(),
        Some(121) => "Document failed validation.".to_owned(),
        _ => exception.message.clone(),
    }
}

/// An error of MongoDB in the words API Maker has for it (`getCustomErrorObjectForMongo`).
pub(crate) fn mongo_error(exception: &Exception) -> ResponseError {
    let code = mongo_code(exception);
    let system_message = exception.errmsg().cloned().unwrap_or(Bson::Undefined);
    let mut error = Document::new();
    if code == Some(11000) {
        // The value which is there already, when the server named it : the columns in their order.
        let mut pairs: Vec<(&String, &Bson)> =
            exception.fields.get_document("keyValue").map(|value| value.iter().collect()).unwrap_or_default();
        pairs.sort_by(|left, right| left.0.encode_utf16().cmp(right.0.encode_utf16()));
        let names = pairs.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ");
        let values = pairs
            .iter()
            .map(|(_, value)| match value {
                Bson::Null | Bson::Undefined => String::new(),
                Bson::DateTime(date) => {
                    am_value::js::date::to_string(date.timestamp_millis()).unwrap_or_else(|| "Invalid Date".to_owned())
                }
                other => to_text(other),
            })
            .collect::<Vec<_>>()
            .join(", ");
        let (names, values) = (Bson::String(names), Bson::String(values));
        error.insert("message", message("AM_00114", &[("field", &names), ("value", &values)]));
        error.insert("systemMessage", system_message);
        error.insert("field", pairs.first().map_or(Bson::Undefined, |(name, _)| Bson::String((*name).clone())));
    } else {
        error.insert("message", mongo_words(code, exception));
        error.insert("systemMessage", system_message);
        error.insert("field", Bson::Undefined);
    }
    error.insert("code", status::INTERNAL_SERVER_ERROR);
    error
}

/// The rows of one insert need the same columns : a column one row has and another has not gets an empty text
/// or `null` (`SetMissingFieldsToNullOrEmptyStringInArray`). Before the conversion (`keep_what_the_schema_fills`)
/// a column the schema gives a value to stays without one, so that the schema fills it.
///
/// # Errors
///
/// What JavaScript throws for a row which is no object : the columns of `null` can not be read, and a plain
/// value can not be given a column (the module runs in strict mode).
pub(crate) fn set_missing_fields(
    schema: Option<&Document>,
    rows: &mut Bson,
    keep_what_the_schema_fills: bool,
) -> Outcome<()> {
    let (Bson::Array(rows), Some(schema)) = (rows, schema) else { return Ok(()) };
    let Ok(properties) = schema.get_document("properties") else { return Ok(()) };
    if rows.is_empty() {
        return Ok(());
    }
    let given: HashSet<String> = rows.iter().flat_map(object::keys).collect();
    let is_filled_by_schema = |property: &Bson| {
        let Bson::Document(property) = property else { return false };
        let truthy = |name: &str| property.get(name).is_some_and(is_truthy);
        let defaults = property.get_document("conversions").ok().and_then(|conversions| conversions.get("defaults"));
        let has_default =
            defaults.filter(|defaults| is_truthy(defaults)).and_then(Bson::as_document).is_some_and(|defaults| {
                defaults.get("defaultValue").is_some_and(|value| !matches!(value, Bson::Undefined))
                    || defaults.get("defaultFun").is_some_and(is_truthy)
            });
        truthy("isAutoIncrementByAM") || truthy("isAutoGenerateByAM") || has_default
    };
    // The columns with a type, in the order of the schema.
    let typed: Vec<(&String, &Bson, &Bson)> = properties
        .iter()
        .filter_map(|(field, property)| {
            let kind = match property {
                Bson::Document(described) => described.get("__type").filter(|kind| is_truthy(kind)),
                Bson::String(_) => Some(property),
                _ => None,
            };
            kind.map(|kind| (field, property, kind))
        })
        .collect();
    for row in rows.iter_mut() {
        match row {
            Bson::Document(row) => {
                for &(field, property, kind) in &typed {
                    if row.get(field).is_some_and(|value| !matches!(value, Bson::Undefined)) || !given.contains(field) {
                        continue;
                    }
                    if keep_what_the_schema_fills && is_filled_by_schema(property) {
                        continue;
                    }
                    row.insert(
                        field.clone(),
                        if kind.as_str() == Some("string") { Bson::String(String::new()) } else { Bson::Null },
                    );
                }
            }
            Bson::Null | Bson::Undefined => {
                if let Some((field, _, _)) = typed.first() {
                    let nothing = if matches!(row, Bson::Null) { "null" } else { "undefined" };
                    return Err(Thrown::exception(format!("Cannot read properties of {nothing} (reading '{field}')")));
                }
            }
            // A list takes the column as a property of its own : nothing of it is kept.
            Bson::Array(_) => {}
            value => {
                for &(field, property, _) in &typed {
                    if object::get(value, field).is_some() || !given.contains(field) {
                        continue;
                    }
                    if keep_what_the_schema_fills && is_filled_by_schema(property) {
                        continue;
                    }
                    let kind = match value {
                        Bson::String(_) => "string",
                        Bson::Boolean(_) => "boolean",
                        _ => "number",
                    };
                    return Err(Thrown::exception(format!(
                        "Cannot create property '{field}' on {kind} '{}'",
                        to_text(value)
                    )));
                }
            }
        }
    }
    Ok(())
}

/// `DELETE .../:id/:primaryKey` : removes one row, by its primary key or by another column, and answers the
/// row as it was.
///
/// # Errors
///
/// What the Node.js backend throws for the same request.
pub async fn delete_by_id(app: &Arc<App>, request: &mut ApiRequest, am: &mut AmData) -> Api<Envelope> {
    let mut query = aqp::read_select_and_deep(&request.query, aqp_context(am))?;
    request.headers.insert(header::REQUEST_ID, am.common.request_id.clone());

    // The id is read after the hooks : a hook can change it.
    if let Some(answer) = hooks::before(app, request, &mut am.common, Query::Read(&mut query)).await? {
        return finish(app, request, am, answer, Slot::Absent);
    }
    read::beside_the_id(am, &mut query);

    let Some(id) = request.params.get("id").filter(|id| !matches!(id, Bson::Undefined)) else {
        let message = message("AM_00012", &[]);
        return Err(Thrown::Errors(vec![doc! { "message": message, "code": status::BAD_REQUEST }]).into());
    };
    let id = id.as_str().map(str::to_owned);
    let primary_key = request.param("primaryKey").map(|key| key.trim().to_owned()).filter(|key| !key.is_empty());
    let id = schema::typed_id(id.as_deref(), am.schema.as_deref(), primary_key.as_deref(), am.family())?;
    validation::validate("CrudGenAqp", &Bson::Document(query.clone()), true).map_err(Thrown::validation)?;

    // One row : the one which is read is the one which is removed.
    query.insert("limit", 1);
    hooks::note_read(&mut am.common, &query);
    let started = now_millis();
    let removed = if am.is_documents() {
        removed_document(app, am, primary_key.as_deref(), id, &mut query).await.map(|row| (is_truthy(&row), row))
    } else {
        removed_row(app, am, primary_key.as_deref(), id, &mut query).await
    };
    am.common.db_query_execution_time_ms = now_millis() - started;
    // No row was removed : what is kept is still true. A removal which failed may have removed it.
    if matches!(removed, Ok((false, _))) {
        super::written::tell_of_none(app, am).await;
    } else {
        drop_kept_answers(app, request, am).await;
    }
    let (_, mut row) = removed?;

    if !is_truthy(&row) && query.get("throwErrorIfRecordNotFound").is_some_and(is_truthy) {
        let message = message("AM_00119", &[]);
        return Err(Thrown::Errors(vec![doc! { "code": status::NOT_FOUND, "message": message }]).into());
    }
    columns::check(am, Sending::User, &mut row)?;
    // The references of the removed row are filled once it is gone (`getDeep`). What is wrong with single
    // references is lost under the answer, as in the Node.js backend; what is not done here is an error of the
    // request by then : the row is gone.
    if asks_deep(am, &query) {
        row = match with_references(app, request, am, &mut query, row).await {
            Ok(row) => row,
            Err(failure) if matches!(failure.thrown, Thrown::NotDone(_)) => {
                let Thrown::NotDone(what) = failure.thrown else { unreachable!("matched above") };
                return Err(Box::new(Failure {
                    thrown: Thrown::exception(format!("This request needs what this server does not do yet : {what}.")),
                    ..*failure
                }));
            }
            Err(failure) => return Err(failure),
        };
    }
    hooks::after(app, request, &mut am.common, Query::Read(&mut query), &mut row, &mut Slot::Absent).await?;
    finish(app, request, am, row, Slot::Absent)
}

/// What the answer of a removal by query, of an update of many rows and of a save holds when it holds no rows : how many
/// rows the write took.
const DELETED_ROWS_COUNT: &str = "deletedRowsCount";
const UPDATED_ROWS_COUNT: &str = "updatedRowsCount";
const SAVED_ROWS_COUNT: &str = "savedRowsCount";

/// What `returnData` of a write asks : `None` when it says nothing, and the API answers what it answers by default
/// (the rows of a save, the number of rows of a removal by query or of an update of many rows). A text is read as a
/// flag of a query string is : `false`, `no` and `0` are false.
fn return_data(value: Option<&Bson>) -> Option<bool> {
    value.filter(|value| !is_nullish(value)).map(crate::aqp::to_boolean)
}

/// The answer of a write which holds how many rows it took, and no row : `{ "deletedRowsCount": 3 }`.
fn count_only(name: &str, count: u64) -> Bson {
    #[expect(clippy::cast_precision_loss, reason = "a number of rows")]
    let count = number_value(count as f64);
    let mut answer = Document::new();
    answer.insert(name, count);
    Bson::Document(answer)
}

/// How many rows a save was given : one for a row, the length of a list.
fn rows_given(body: &Bson) -> u64 {
    match body {
        Bson::Array(rows) => u64::try_from(rows.len()).unwrap_or(u64::MAX),
        _ => 1,
    }
}

/// `POST .../query/delete` : removes the rows the `find` of the body matches, and answers how many went
/// (`deletedRowsCount`). With `returnData: true` in the body it answers them as they were too, and their ids.
///
/// # Errors
///
/// What the Node.js backend throws for the same request.
pub async fn query_delete(app: &Arc<App>, request: &mut ApiRequest, am: &mut AmData) -> Api<Envelope> {
    let mut body = body_object(request);
    // Whether the answer holds the rows which go (`returnData: true`) : it holds how many by default. The flag is taken
    // out of the body, which the hooks and the logs see as it was before there was one.
    let with_rows = return_data(body.remove(text::RETURN_DATA).as_ref()).unwrap_or(false);
    request.headers.insert(header::REQUEST_ID, am.common.request_id.clone());
    let answered = hooks::before_on_body(app, request, &mut am.common, &mut body).await?;

    if body.get("find").is_none_or(super::flat::is_for_every_row) {
        // Everything is not removed by leaving the query out, nor by one which says nothing (`{ "$and": [{}] }`), or which
        // says so among others (`{ "$or": [{}, { "a": 1 }] }`).
        let sent = if is_truthy(&request.body) { request.body.clone() } else { Bson::Document(Document::new()) };
        let message = message("AM_00049", &[]);
        return Err(Thrown::Errors(vec![
            doc! { "message": message, "field": Bson::Null, "type": Bson::Null, "value": sent },
        ])
        .into());
    }
    if let Some(answer) = answered {
        return finish(app, request, am, answer, Slot::Absent);
    }
    let mut find_only = Document::new();
    find_only.insert("find", body.get("find").cloned().unwrap_or(Bson::Undefined));
    validation::validate("CrudGenQuery", &Bson::Document(find_only), true).map_err(Thrown::validation)?;

    let joined = prepare_find(app, request, am, &mut body, Part::Body).await?;
    let removed = if joined == Joined::MatchesNothing {
        Ok(if with_rows { Bson::Array(Vec::new()) } else { count_only(DELETED_ROWS_COUNT, 0) })
    } else {
        let started = now_millis();
        let removed = removed_rows(app, request, am, &mut body, with_rows).await;
        am.common.db_query_execution_time_ms = now_millis() - started;
        removed
    };
    // What is kept for the table is stale once a removal went to it, also when the removal failed.
    drop_kept_answers(app, request, am).await;
    let mut removed = removed?;
    hooks::after_on_body(app, request, &mut am.common, &mut body, &mut removed, &mut Slot::Absent).await?;
    finish(app, request, am, removed, Slot::Absent)
}

/// Removes the rows of a query (`deleteAll` of every kind of database), and answers how many went. With `with_rows`
/// (`returnData: true`) they are read first by the query API of the table, with what the body selects and the
/// references it asks for, and the answer holds them and their keys too.
///
/// They are not read otherwise : read whole, the rows of a removal of many take several times the room they take in
/// the database, in the process which runs the call (the agent of the sandbox, for code), for an answer nobody reads
/// (2026-11-04 : the 331,000 bills of one branch took 6.7 GB, and the sandbox was stopped by the system).
async fn removed_rows(
    app: &Arc<App>,
    request: &ApiRequest,
    am: &mut AmData,
    body: &mut Document,
    with_rows: bool,
) -> Outcome<Bson> {
    let is_mongo = am.is_documents();
    let mut primary_key = am.schema.as_deref().and_then(schema::primary_key);
    if is_mongo {
        primary_key = primary_key.or_else(|| Some(text::MONGO_ID.to_owned()));
    } else if !join::is_valid(&Bson::Document(body.clone()))? {
        // A query which can match nothing removes nothing.
        if !with_rows {
            return Ok(count_only(DELETED_ROWS_COUNT, 0));
        }
        return Ok(Bson::Document(doc! { "deletedRows": [], "deletedRowsCount": 0, "ids": [] }));
    }

    let rows = match with_rows {
        true => Some(rows_to_remove(app, request, am, body, primary_key.as_deref()).await?),
        false => None,
    };
    let find = body.get("find").cloned().unwrap_or(Bson::Undefined);
    let count = if is_mongo {
        let collection = collection_of(app, am).await?;
        let mut filter = find.as_document().cloned().unwrap_or_default();
        mongo::as_the_driver_sends(&mut filter);
        am.common.wrote = true;
        collection.delete_many(filter).await.map_err(mongo::exception)?.deleted_count
    } else {
        sql::delete_many(app, am, &find).await?
    };
    let Some(rows) = rows else { return Ok(count_only(DELETED_ROWS_COUNT, count)) };

    // Without a primary key the rows themselves stand for their ids.
    let ids: Vec<Bson> = match primary_key.as_deref() {
        None => rows.clone(),
        Some(key) => rows
            .iter()
            .map(|row| row.as_document().and_then(|row| row.get(key).or_else(|| get_in(row, key))).cloned())
            .map(|id| id.unwrap_or(Bson::Undefined))
            .collect(),
    };
    let mut removed = Document::new();
    removed.insert("deletedRows", rows);
    #[expect(clippy::cast_precision_loss, reason = "a number of rows")]
    removed.insert("deletedRowsCount", number_value(count as f64));
    removed.insert("ids", ids);
    Ok(Bson::Document(removed))
}

/// The rows a query is about to remove (`getDataForDeleteQueryAPI`) : what the query API of the table gives
/// for it, the primary key always among the columns.
async fn rows_to_remove(
    app: &Arc<App>,
    request: &ApiRequest,
    am: &AmData,
    body: &mut Document,
    primary_key: Option<&str>,
) -> Outcome<Vec<Bson>> {
    let select = deep::select_of(app, am, body, am.schema.as_deref(), None, primary_key).await?;
    let mut asked = Document::new();
    asked.insert("find", body.get("find").cloned().unwrap_or(Bson::Undefined));
    asked.insert("select", select);
    for name in ["deep", "skip", "limit"] {
        if let Some(value) = body.get(name).filter(|value| !matches!(value, Bson::Undefined)) {
            asked.insert(name, value.clone());
        }
    }
    if let Some(sort) = body.get("sort").filter(|sort| is_truthy(sort)) {
        asked.insert("sort", sort.clone());
    }

    let mut headers = request.headers.clone();
    headers.insert(header::GET_ENCRYPTED_DATA, Bson::Undefined);
    headers.insert(header::ENCRYPTED_PAYLOAD, Bson::Undefined);
    let internals = am.common.within(Internals {
        is_internal_api_call: true,
        skip_hook_execution: true,
        skip_api_access_check: am.common.internals.skip_api_access_check,
        ..Internals::default()
    });
    deep::query(app, headers, asked, &own_table(am), am.schema.is_some(), internals).await
}

/// Removes a document of MongoDB and gives it as it was (`MongodbOps.delete`).
async fn removed_document(
    app: &App,
    am: &mut AmData,
    primary_key: Option<&str>,
    id: Bson,
    query: &mut Document,
) -> Result<Bson, Thrown> {
    let collection = collection_of(app, am).await?;
    let select = selection(app, am, query).await?;
    let mut filter = read::filter_by_id(am, primary_key.unwrap_or("_id"), id, query.get("find"), false);
    mongo::as_the_driver_sends(&mut filter);

    am.common.wrote = true;
    let mut remove = collection.find_one_and_delete(filter);
    if let Some(projection) = select {
        remove = remove.projection(projection);
    }
    let removed = remove.await.map_err(mongo::exception)?;
    Ok(removed.map_or(Bson::Null, Bson::Document))
}

/// Removes a row of an SQL database (`delete` of the SQL kinds) : the row is read, then removed, and what was
/// read is the answer. Whether one was removed comes with it (it can be there by then when none was read).
async fn removed_row(
    app: &App,
    am: &mut AmData,
    primary_key: Option<&str>,
    id: Bson,
    query: &mut Document,
) -> Result<(bool, Bson), Thrown> {
    let select = sql_selection(app, am, query, false).await?;
    let row = sql::find_one(app, am, primary_key, id.clone(), query, select).await?;
    let removed = sql::delete_one(app, am, primary_key, id, query.get("find")).await?;
    Ok((removed > 0 || is_truthy(&row), row))
}

/// The answers kept for the table are stale once a write went to it : they are dropped at once, whatever follows
/// can fail. A call which sent no write changed nothing ([`crate::request::Common::wrote`]).
///
/// The answers of other tables which hold rows of this one go with them ([`cache::MadeOf`]) : also when nothing is kept of
/// this one itself.
///
/// (What else goes by the rows of the table is told with them : [`super::written::tell`].)
async fn drop_kept_answers(app: &App, request: &ApiRequest, am: &mut AmData) {
    if am.common.wrote && cache::resets(request, true) {
        super::written::tell(app, am).await;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_inserting_update_writes_what_the_conversion_did_inside_nested_values() {
        let mut columns = doc! { "name": "Ann", "address": { "city": "Pune" }, "tags": ["a"], "age": 7 };
        // The conversion converted the copy : a default inside the address, an id in the list, a top level default.
        let converted = Bson::Document(doc! {
            "_id": 1, "name": "ANN", "address": { "city": "Pune", "country": "India" }, "tags": ["a", "b"], "age": 7, "active": true,
        });
        super::shared_nested_values(&mut columns, &converted);
        assert_eq!(
            columns,
            doc! { "name": "Ann", "address": { "city": "Pune", "country": "India" }, "tags": ["a", "b"], "age": 7 }
        );
    }

    use bson::bson;

    use super::*;

    #[test]
    fn the_rows_of_one_insert_get_the_same_columns() {
        let schema = doc! {
            "properties": {
                "id": { "__type": "number" },
                "name": "string",
                "status": { "__type": "string", "conversions": { "defaults": { "defaultValue": "new" } } },
                "serial": { "__type": "number", "isAutoIncrementByAM": true },
                "tags": ["string"],
            },
        };
        let mut rows = bson!([{ "id": 1, "name": "a" }, { "status": "old", "serial": 5, "tags": ["x"], "other": 1 }]);
        // Before the conversion : what the schema fills stays missing.
        set_missing_fields(Some(&schema), &mut rows, true).expect("filled");
        assert_eq!(
            rows,
            bson!([
                { "id": 1, "name": "a" },
                { "status": "old", "serial": 5, "tags": ["x"], "other": 1, "id": null, "name": "" },
            ])
        );
        // After it : what is still missing is filled, a text with an empty one.
        set_missing_fields(Some(&schema), &mut rows, false).expect("filled");
        assert_eq!(
            rows,
            bson!([
                { "id": 1, "name": "a", "status": "", "serial": null },
                { "status": "old", "serial": 5, "tags": ["x"], "other": 1, "id": null, "name": "" },
            ])
        );
        // One row, and a table without a schema, are left as they are.
        let mut row = bson!({ "id": 1 });
        set_missing_fields(Some(&schema), &mut row, false).expect("filled");
        assert_eq!(row, bson!({ "id": 1 }));
        let mut rows = bson!([{ "a": 1 }, { "b": 2 }]);
        set_missing_fields(None, &mut rows, false).expect("filled");
        assert_eq!(rows, bson!([{ "a": 1 }, { "b": 2 }]));
    }

    /// The rows an update of many rows answers are found by keys which are known for certain, or not by keys.
    #[test]
    fn the_key_of_a_row_is_all_of_it_and_exact() {
        let key = ["team_id".to_owned(), "user_id".to_owned()];
        let of = |row: Bson| key_of_row(&key, &row);
        assert_eq!(of(bson!({ "team_id": 5, "user_id": 1, "role": "x" })), Some(doc! { "team_id": 5, "user_id": 1 }));
        assert_eq!(of(bson!({ "team_id": 5 })), None);
        assert_eq!(of(bson!({ "team_id": 5, "user_id": null })), None);
        assert_eq!(of(Bson::Null), None);
        // A number JavaScript does not hold can be the rounded one of another row ; MongoDB tells it as it is.
        assert_eq!(of(bson!({ "team_id": 5, "user_id": 288_230_376_151_711_744.0 })), None);
        let large = doc! { "team_id": 5, "user_id": Bson::Int64(288_230_376_151_711_747) };
        assert_eq!(of(Bson::Document(large.clone())), Some(large));
    }

    /// A row whose key several rows have is found by what was written into it, as far as a database keeps that as it is.
    #[test]
    fn a_saved_row_is_the_one_which_holds_what_was_written() {
        let sent = bson!([
            { "id": 7, "words": "hers", "at": (bson::DateTime::from_millis(5)), "price": 1.5, "count": 2, "open": true, "note": "", "tags": ["a"] },
            { "id": 8, "words": ("x".repeat(300)) },
        ]);
        let found = [Some(doc! { "id": 7 }), Some(doc! { "id": 8 })];
        let exactly = [Some(doc! { "id": 7, "words": "hers", "count": 2, "open": true }), Some(doc! { "id": 8 })];
        assert_eq!(written_exactly(&found, &sent), exactly);
        assert_eq!(written_exactly(&[None, None], &sent), [None, None]);
        let one = sent.as_array().map(|rows| rows[0].clone()).expect("a row");
        assert_eq!(written_exactly(&found[..1], &one), exactly[..1]);
    }

    #[test]
    fn rows_which_are_no_objects_fail_as_in_javascript() {
        let schema = doc! { "properties": { "id": { "__type": "number" }, "name": "string" } };
        let message = |mut rows: Bson| match set_missing_fields(Some(&schema), &mut rows, true) {
            Err(Thrown::Exception(exception)) => exception.message,
            other => format!("{other:?}"),
        };
        // The first column of the schema is read of `null`.
        assert_eq!(message(bson!([{ "id": 1 }, null])), "Cannot read properties of null (reading 'id')");
        // A plain value is given a column another row has; one no row has is not looked at.
        assert_eq!(message(bson!([{ "name": "a" }, 5])), "Cannot create property 'name' on number '5'");
        assert_eq!(message(bson!([{ "name": "a" }, "ab"])), "Cannot create property 'name' on string 'ab'");
        assert_eq!(message(bson!([{ "name": "a" }, true])), "Cannot create property 'name' on boolean 'true'");
        let mut rows = bson!([{ "x": "a" }, 5, [1]]);
        set_missing_fields(Some(&schema), &mut rows, true).expect("nothing to give");
        assert_eq!(rows, bson!([{ "x": "a" }, 5, [1]]));
    }

    #[test]
    fn the_driver_of_node_js_looks_at_every_row_of_an_insert_before_it_sends_one() {
        let message = |rows: Bson| {
            let Bson::Array(rows) = rows else { unreachable!("a list") };
            match documents_of_insert_many(&rows) {
                Ok(documents) => format!("{documents:?}"),
                Err(Thrown::Exception(exception)) => format!("{} {:?}", exception.message, exception.errmsg()),
                Err(other) => format!("{other:?}"),
            }
        };
        assert_eq!(message(bson!([{ "a": 1 }, null])), r#"[Document({"a": Int32(1)}), Document({"document": Null})]"#);
        assert_eq!(message(bson!([null, 0.5])), "Cannot create property '_id' on number '0.5' None");
        assert_eq!(message(bson!([{}, "a"])), "Cannot create property '_id' on string 'a' None");
        assert_eq!(
            message(bson!([[1], 5])),
            r#"Operation passed in cannot be an Array Some(String("Operation passed in cannot be an Array"))"#
        );
    }

    #[test]
    fn errors_of_mongodb_are_answered_in_the_words_of_api_maker() {
        let text = "E11000 duplicate key error collection: shop.users index: email_1";
        let mut duplicate = Exception::new(text);
        duplicate.fields.insert("code", 11000);
        duplicate.fields.insert("errmsg", text);
        duplicate.fields.insert("keyValue", doc! { "tenant": 7, "email": "a@b.co" });
        assert_eq!(
            mongo_error(&duplicate),
            doc! {
                "message": "[email, tenant] is duplicate having value [a@b.co, 7].",
                "systemMessage": text,
                "field": "email",
                "code": 500,
            }
        );
        // Many documents : the driver of Node.js does not say which value was there already.
        duplicate.fields.remove("keyValue");
        let error = mongo_error(&duplicate);
        assert_eq!(error.get_str("message").ok(), Some("[] is duplicate having value []."));
        assert_eq!(error.get("field"), Some(&Bson::Undefined));

        let mut missing = Exception::new("ns not found");
        missing.fields.insert("code", 26);
        assert_eq!(mongo_error(&missing).get_str("message").ok(), Some("Collection is not present in database."));
        let error = mongo_error(&Exception::new("something else"));
        assert_eq!(error.get_str("message").ok(), Some("something else"));
        assert_eq!(error.get_i32("code").ok(), Some(500));
    }

    #[test]
    fn an_exception_is_answered_as_the_object_it_is() {
        let mut exception = Exception::new("Duplicate entry '1' for key 'PRIMARY'");
        exception.stack = Some("Error: Duplicate entry '1' for key 'PRIMARY'".to_owned());
        exception.fields.insert("code", "ER_DUP_ENTRY");
        exception.fields.insert("errno", 1062);
        let error = raw_error(exception);
        let keys: Vec<&str> = error.keys().map(String::as_str).collect();
        assert_eq!(keys, ["stack", "message", "code", "errno"]);

        // Without a stack there is none in the answer.
        let error = raw_error(Exception::new("plain"));
        assert_eq!(error.get("stack"), Some(&Bson::Undefined));
        assert_eq!(am_value::json::document_to_string(&error), r#"{"message":"plain"}"#);
    }

    #[test]
    fn an_array_operation_becomes_the_operand_of_its_operator() {
        assert_eq!(
            data_of(&doc! { "operation": "push", "path": "tags", "dataToPush": "a", "position": 0, "slice": 5 }),
            bson!({ "tags": { "$each": ["a"], "$position": 0, "$slice": 5 } })
        );
        assert_eq!(
            data_of(&doc! { "operation": "addToSet", "path": "tags", "dataToPush": ["a", "b"] }),
            bson!({ "tags": { "$each": ["a", "b"] } })
        );
        assert_eq!(
            data_of(&doc! { "operation": "addToSet", "path": "tags", "dataToPush": "a" }),
            bson!({ "tags": "a" })
        );
        assert_eq!(
            data_of(&doc! { "operation": "pull", "path": "lines", "queryToRemove": { "qty": 0 } }),
            bson!({ "lines": { "qty": 0 } })
        );
        assert_eq!(data_of(&doc! { "operation": "pop", "path": "tags", "direction": -1 }), bson!({ "tags": -1 }));
        assert_eq!(
            data_of(&doc! { "operation": "set", "dataToSet": { "lines.$[line].qty": 2 } }),
            bson!({ "lines.$[line].qty": 2 })
        );

        let mut holder = Document::new();
        set_path(&mut holder, "address.tags", bson!(["a"]));
        set_path(&mut holder, "name", bson!("x"));
        assert_eq!(holder, doc! { "address": { "tags": ["a"] }, "name": "x" });
    }

    #[test]
    fn values_of_rows_are_compared_as_javascript_compares_them() {
        assert!(is_equal(&bson!(1), &bson!(1.0)));
        assert!(is_equal(&bson!("a"), &bson!("a")));
        assert!(!is_equal(&bson!("1"), &bson!(1)));
        assert!(!is_equal(&bson!(null), &bson!(0)));
    }
}
