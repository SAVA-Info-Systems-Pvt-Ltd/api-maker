//! Reading and writing the tables of SQL databases.
//!
//! The query of a request becomes a query object of the SQL builder (`CommonSqlUtils.generate...`), the builder
//! gives the statement for the dialect of the instance, and the driver of that kind of database runs it. What
//! differs between the databases is asked of the driver ([`SqlDriver`]) : how a table is named, how a part of
//! the rows is asked for, and what a statement which writes is given on its way. Nothing here names a database.

use std::sync::Arc;

use am_sql::Built;
use am_value::js::value::is_empty;
use bson::{Bson, Document, doc};

use super::join::is_valid;
use super::schema;
use crate::app::App;
use crate::consts::status;
use crate::engine::Engine;
use crate::engine::columns::{Doubts, asks_for_columns};
pub use crate::engine::sql::{Insert, Inserted};
use crate::engine::sql::{OPTIONS, SqlDriver, Write, built, lists_and_objects_as_json, table};
use crate::error::{Outcome, Thrown};
use crate::request::AmData;
use crate::rows::Bunches;

/// The engine of the request, held on its own : the request can be changed while its driver is used.
fn engine_of(am: &AmData) -> Arc<dyn Engine> {
    Arc::clone(&am.engine)
}

/// The driver of an engine whose database is asked in SQL.
fn driver_of(engine: &Arc<dyn Engine>) -> Outcome<&dyn SqlDriver> {
    engine
        .sql()
        .ok_or_else(|| Thrown::exception(format!("A database of kind '{}' is not asked in SQL.", engine.name())))
}

/// Only the columns of the schema can be selected : others are left out of a selection given as an object
/// (`setValidSelectColumns`).
fn keep_columns_of_schema(am: &AmData, query: &mut Document) {
    let (Some(Bson::Document(select)), Some(schema)) = (query.get("select"), am.schema.as_deref()) else { return };
    let Ok(properties) = schema.get_document("properties") else { return };
    let kept: Document =
        properties.keys().filter_map(|name| select.get(name).map(|value| (name.clone(), value.clone()))).collect();
    if !kept.is_empty() {
        query.insert("select", kept);
    }
}

/// The rows a query asks for (`getAll` and `query` of the SQL kinds). `select` is the projection which was made
/// of the selection of the query.
///
/// # Errors
///
/// What the builder refuses, and what the database answers.
pub async fn find_rows(
    app: &App,
    am: &AmData,
    query: &mut Document,
    select: Option<Document>,
    from_body: bool,
) -> Outcome<Vec<Bson>> {
    let engine = engine_of(am);
    let driver = driver_of(&engine)?;
    let mut object = find_object(driver, am, query, select, from_body)?;
    run(driver, app, am, &mut object).await
}

/// [`find_rows`], written as a JSON list ([`SqlDriver::rendered_rows`]).
///
/// # Errors
///
/// See [`find_rows`].
pub async fn rendered_rows(
    app: &App,
    am: &AmData,
    query: &mut Document,
    select: Option<Document>,
    from_body: bool,
    form: am_value::json::raw::Form,
) -> Outcome<crate::response::Rendered> {
    let engine = engine_of(am);
    let driver = driver_of(&engine)?;
    let mut object = find_object(driver, am, query, select, from_body)?;
    fit(driver, app, am, &mut object).await?;
    let statement = select_statement(driver, &object)?;
    let texts = json_texts(driver, app, am).await?;
    if texts.is_empty() {
        return driver.rendered_rows(app, am, &statement, form).await;
    }
    let mut rows = driver.rows(app, am, &statement).await?;
    read_json(&mut rows, &texts);
    Ok(crate::engine::sql::rendered(rows, form))
}

/// The columns of free data of the table (`EType.json`) which come from this database as the text of their JSON
/// ([`SqlDriver::json_texts`]). A table without such a column asks nothing.
async fn json_texts(driver: &dyn SqlDriver, app: &App, am: &AmData) -> Outcome<Vec<String>> {
    let calculated = am.schema.as_deref().and_then(|schema| schema.get_document("calculated").ok());
    let Some(columns) = calculated.and_then(|calculated| calculated.get_array("jsonColumns").ok()) else {
        return Ok(Vec::new());
    };
    driver.json_texts(app, am, columns.iter().filter_map(Bson::as_str).map(str::to_owned).collect()).await
}

/// The values of the columns of free data out of their texts. A text which is no object and no list stays as it is.
fn read_json(rows: &mut [Bson], columns: &[String]) {
    for row in rows.iter_mut().filter_map(Bson::as_document_mut) {
        for column in columns {
            let Some(value) = row.get_mut(column) else { continue };
            let read = value.as_str().and_then(|text| am_value::json::parse(text).ok());
            if let Some(read @ (Bson::Document(_) | Bson::Array(_))) = read {
                *value = read;
            }
        }
    }
}

/// [`read_json`] of what a statement which writes gave back : the row, or the rows. The write is done : a catalog which can
/// not be asked now leaves the texts.
async fn read_json_of_answer(driver: &dyn SqlDriver, app: &App, am: &AmData, answer: &mut Bson) {
    let texts = json_texts(driver, app, am).await.unwrap_or_default();
    if texts.is_empty() {
        return;
    }
    match answer {
        Bson::Array(rows) => read_json(rows, &texts),
        row => read_json(std::slice::from_mut(row), &texts),
    }
}

/// The conditions of a query object as its database can be asked them ([`SqlDriver::fit_values`]).
async fn fit(driver: &dyn SqlDriver, app: &App, am: &AmData, object: &mut Document) -> Outcome<()> {
    // (With a schema a date is one already.)
    let doubts = Doubts { numbers: driver.dialect().reads_types, moments: am.schema.is_none() };
    match object.get_mut("$where") {
        Some(Bson::Document(find)) if asks_for_columns(find, doubts) => driver.fit_values(app, am, find).await,
        _ => Ok(()),
    }
}

/// The rows a query asks for, handed over as they arrive (`getAllStream` and `queryStream` of the SQL kinds) :
/// the statement of [`find_rows`], read a bunch at a time.
///
/// # Errors
///
/// What the builder refuses, and when no connection can be made. What the database answers the statement with
/// comes with the rows.
pub async fn stream_rows(
    app: &App,
    am: &AmData,
    query: &mut Document,
    select: Option<Document>,
    from_body: bool,
) -> Outcome<Bunches> {
    let engine = engine_of(am);
    let driver = driver_of(&engine)?;
    let mut object = find_object(driver, am, query, select, from_body)?;
    fit(driver, app, am, &mut object).await?;
    let statement = select_statement(driver, &object)?;
    let texts = json_texts(driver, app, am).await?;
    let rows = driver.stream(app, am, statement).await?;
    Ok(if texts.is_empty() { rows } else { rows.each(Box::new(move |rows| read_json(rows, &texts))) })
}

/// The query object of the builder for the rows a query asks for (`generateSelectQuery`,
/// `generateQueryFromBody`).
fn find_object(
    driver: &dyn SqlDriver,
    am: &AmData,
    query: &mut Document,
    select: Option<Document>,
    from_body: bool,
) -> Outcome<Document> {
    let mut object = Document::new();
    object.insert("$columns", select.map_or(Bson::Undefined, Bson::Document));
    object.insert("$where", query.get("find").cloned().unwrap_or(Bson::Undefined));
    object.insert("$orderBy", query.get("sort").cloned().unwrap_or(Bson::Undefined));
    object.insert("$groupBy", query.get("groupBy").cloned().unwrap_or(Bson::Undefined));
    if from_body {
        driver.order_of_body_query(am, query, &mut object);
    }
    object.insert("$from", table(driver, am)?);
    driver.page(am, query, &mut object);
    Ok(object)
}

/// What a query needs before it is built (`executeCommonSqlTasks`), and whether it can match rows at all.
///
/// # Errors
///
/// Errors for the client, see [`is_valid`].
pub fn prepare(am: &AmData, query: &mut Document) -> Outcome<bool> {
    keep_columns_of_schema(am, query);
    is_valid(&Bson::Document(query.clone()))
}

/// The row with an id (`findOneById` of the SQL kinds). `null` when there is none.
///
/// # Errors
///
/// An error for the client when nothing says which column the id is of.
pub async fn find_one(
    app: &App,
    am: &AmData,
    primary_key: Option<&str>,
    id: Bson,
    query: &mut Document,
    select: Option<Document>,
) -> Outcome<Bson> {
    let engine = engine_of(am);
    let driver = driver_of(&engine)?;
    let key = key_of_by_id_api(am, primary_key)?;
    let mut filter = Document::new();
    filter.insert(key, the_id(id));
    if let Some(Bson::Document(find)) = query.get("find") {
        filter.extend(find.clone());
    }
    let mut object = Document::new();
    object.insert("$columns", select.map_or(Bson::Undefined, Bson::Document));
    object.insert("$from", table(driver, am)?);
    object.insert("$where", filter);
    driver.page(am, query, &mut object);
    let mut rows = run(driver, app, am, &mut object).await?;
    Ok(if rows.is_empty() { Bson::Null } else { rows.swap_remove(0) })
}

/// The id a row is found by, as the condition on its column. `null` is the id of no row : the builder writes
/// `IS NULL` for a column which is compared with `null`, which is what a `find` means by it and never what an
/// API which reads, changes or removes one row by its id does. Such an id is one of no values.
fn the_id(id: Bson) -> Bson {
    match id {
        Bson::Null => Bson::Document(doc! { "$in": [] }),
        id => id,
    }
}

/// The column the row of a by id API is found with (`getPrimaryKeyOfByIdApi`) : the one the call names, or else
/// the primary key of the schema.
fn key_of_by_id_api(am: &AmData, primary_key: Option<&str>) -> Outcome<String> {
    let key = primary_key
        .map(str::to_owned)
        .filter(|key| !key.is_empty())
        .or_else(|| am.schema.as_deref().and_then(schema::primary_key));
    key.ok_or_else(|| {
        Thrown::Errors(vec![doc! {
            "code": status::BAD_REQUEST,
            "message": format!(
                "Unable to find the primary key of '{}'. Please provide it after the id, ex : /get-by-id/1/customer_id.",
                am.common.base_param("collection")
            ),
        }])
    })
}

/// Removes the row with an id (`generateDeleteQuery`) : one row at most, also when the column is not a key and
/// several rows have the value.
///
/// # Errors
///
/// What the builder refuses, and what the database answers. [`Thrown::NotDone`] only before anything is sent.
pub async fn delete_one(
    app: &App,
    am: &mut AmData,
    primary_key: Option<&str>,
    id: Bson,
    find: Option<&Bson>,
) -> Outcome<u64> {
    let engine = engine_of(am);
    let driver = driver_of(&engine)?;
    let key = key_of_by_id_api(am, primary_key)?;
    let mut filter = Document::new();
    filter.insert(key.clone(), the_id(id));
    if let Some(Bson::Document(find)) = find {
        filter.extend(find.clone());
    }
    let mut object = Document::new();
    object.insert("$where", filter);
    object.insert("$from", table(driver, am)?);
    // "One row at most" is said by each database in its own words : in the query, or in the statement.
    driver.shape(Write::DeleteOne, &mut object);
    fit(driver, app, am, &mut object).await?;
    let mut statement = built(am_sql::delete(driver.dialect(), &object, OPTIONS))?;
    driver.finish(Write::DeleteOne, &mut statement, Some(&key));
    am.common.rows.delete();
    Ok(driver.write(app, am, &statement, false).await?.affected)
}

/// The statement which inserts rows (`generateInsertQuery`), built before anything is written. For an insert
/// of the insert API (`of_insert_api`) the answer is the rows as they are in the table afterwards : the row an
/// update inserts because it did not find it goes without that.
///
/// # Errors
///
/// What the builder refuses. [`Thrown::NotDone`] for what is not done here yet.
pub async fn insert_statement(app: &App, am: &AmData, rows: &Bson, of_insert_api: bool) -> Outcome<Insert> {
    let engine = engine_of(am);
    let driver = driver_of(&engine)?;
    let rows = adapted(driver, app, am, rows).await?;
    driver.insert_statement(am, &rows, of_insert_api)
}

/// The rows a statement writes, with their values in the forms their columns take ([`SqlDriver::adapt`]) : the
/// rows as they are when none of their values needs it.
async fn adapted<'r>(
    driver: &dyn SqlDriver,
    app: &App,
    am: &AmData,
    rows: &'r Bson,
) -> Outcome<std::borrow::Cow<'r, Bson>> {
    let needs = |row: &Document| row.values().any(|value| driver.adapts(value));
    let any = match rows {
        Bson::Array(list) => list.iter().filter_map(Bson::as_document).any(needs),
        Bson::Document(row) => needs(row),
        _ => false,
    };
    if !any {
        return Ok(std::borrow::Cow::Borrowed(rows));
    }
    let mut rows = rows.clone();
    let documents: Vec<&mut Document> = match &mut rows {
        Bson::Array(list) => list.iter_mut().filter_map(Bson::as_document_mut).filter(|row| needs(row)).collect(),
        Bson::Document(row) => vec![row],
        _ => Vec::new(),
    };
    driver.adapt(app, am, documents).await?;
    Ok(std::borrow::Cow::Owned(rows))
}

/// Inserts rows with a statement made by [`insert_statement`] (`post` of the SQL kinds, with what
/// `getSavedRowsFromResultObj` reads of the answer of the driver).
///
/// # Errors
///
/// What the database answers.
pub async fn insert_rows(app: &App, am: &mut AmData, insert: &Insert, rows: &Bson) -> Outcome<Inserted> {
    let engine = engine_of(am);
    let driver = driver_of(&engine)?;
    am.common.rows.insert();
    let mut inserted = driver.insert_rows(app, am, insert, rows).await?;
    if let Inserted::Answer(answer) = &mut inserted {
        read_json_of_answer(driver, app, am, answer).await;
    }
    Ok(inserted)
}

/// The rows with one of the values of the primary key (`generateSelectQuery` after an insert), with what the
/// request selects.
///
/// # Errors
///
/// What the builder refuses, and what the database answers.
pub async fn rows_with_ids(app: &App, am: &AmData, mut ids: Vec<Bson>, select: Option<Document>) -> Outcome<Vec<Bson>> {
    let key = am.schema.as_deref().and_then(schema::primary_key).unwrap_or_default();
    // A row which was inserted without a value for its key is found by none : `null` is the id of no row.
    ids.retain(|id| !matches!(id, Bson::Null));
    let mut query = doc! { "find": { key: { "$in": ids } } };
    find_rows(app, am, &mut query, select, false).await
}

/// The statement which changes the row with an id (`generateUpdateQuery`), built before anything is written.
/// Gives the column the row is found with next to it.
///
/// # Errors
///
/// What the builder refuses. [`Thrown::NotDone`] for what is not done here yet.
pub async fn update_statement(
    app: &App,
    am: &AmData,
    primary_key: Option<&str>,
    id: &Bson,
    columns: &Document,
    find: Option<&Bson>,
) -> Outcome<(Built, String)> {
    let engine = engine_of(am);
    let driver = driver_of(&engine)?;
    if let Some(what) = driver.not_done(Write::UpdateOne, am) {
        return Err(Thrown::NotDone(what));
    }
    let key = key_of_by_id_api(am, primary_key)?;
    let mut filter = Document::new();
    filter.insert(key.clone(), the_id(id.clone()));
    if let Some(Bson::Document(find)) = find {
        filter.extend(find.clone());
    }
    let adapted = adapted(driver, app, am, &Bson::Document(columns.clone())).await?.into_owned();
    let mut set = match adapted {
        Bson::Document(set) => set,
        _ => columns.clone(),
    };
    if driver.json_as_text() {
        lists_and_objects_as_json(&mut set);
    }
    let mut object = Document::new();
    object.insert("$set", set);
    object.insert("$where", filter);
    object.insert("$table", table(driver, am)?);
    driver.shape(Write::UpdateOne, &mut object);
    fit(driver, app, am, &mut object).await?;
    let mut statement = built(am_sql::update(driver.dialect(), &object, OPTIONS))?;
    driver.finish(Write::UpdateOne, &mut statement, Some(&key));
    Ok((statement, key))
}

/// Runs a statement made by [`update_statement`], and gives what the driver answers a generated API with :
/// the rows the statement gave back where the database tells them, nothing for the others.
///
/// # Errors
///
/// What the database answers.
pub async fn update_row(app: &App, am: &mut AmData, statement: &Built) -> Outcome<Bson> {
    let engine = engine_of(am);
    let driver = driver_of(&engine)?;
    let written = driver.write(app, am, statement, driver.reads_what_it_wrote()).await?;
    let mut answer = driver.answer_of_write(Write::UpdateOne, written);
    read_json_of_answer(driver, app, am, &mut answer).await;
    Ok(answer)
}

/// The rows whose column `key` has a value (`generateSelectQuery` after an update), with what the request
/// selects.
///
/// # Errors
///
/// What the builder refuses, and what the database answers.
pub async fn rows_with(app: &App, am: &AmData, key: &str, value: Bson, select: Option<Document>) -> Outcome<Vec<Bson>> {
    let mut query = Document::new();
    query.insert("find", doc! { key: the_id(value) });
    find_rows(app, am, &mut query, select, false).await
}

/// Changes the rows a `find` matches (`generateUpdateManyQuery`), and gives how many were changed : what the
/// database counts as changed (the rows whose values are others now for MySQL and MariaDB, the rows which
/// matched for the others).
///
/// # Errors
///
/// What the builder refuses, and what the database answers. [`Thrown::NotDone`] only before anything is sent.
pub async fn update_many(app: &App, am: &mut AmData, columns: &Bson, find: &Bson) -> Outcome<u64> {
    let engine = engine_of(am);
    let driver = driver_of(&engine)?;
    let mut set = adapted(driver, app, am, columns).await?.into_owned();
    if driver.json_as_text() {
        match &mut set {
            Bson::Document(set) => lists_and_objects_as_json(set),
            // A list is read as rows : each one gets its lists and objects as JSON, before the builder refuses
            // the list.
            Bson::Array(rows) => rows.iter_mut().filter_map(Bson::as_document_mut).for_each(lists_and_objects_as_json),
            _ => {}
        }
    }
    let mut object = Document::new();
    object.insert("$set", set);
    object.insert("$where", find.clone());
    object.insert("$table", table(driver, am)?);
    driver.shape(Write::UpdateMany, &mut object);
    fit(driver, app, am, &mut object).await?;
    let mut statement = built(am_sql::update(driver.dialect(), &object, OPTIONS))?;
    let key = am.schema.as_deref().and_then(schema::primary_key);
    driver.finish(Write::UpdateMany, &mut statement, key.as_deref());
    match columns {
        Bson::Document(columns) => am.common.rows.update(columns.keys()),
        // (What is no object is refused.)
        _ => am.common.rows.update(std::iter::empty()),
    }
    let written = driver.write(app, am, &statement, false).await?;
    Ok(driver.changed_count(&written))
}

/// Removes the rows a `find` matches (`generateDeleteAllQuery`), and gives how many there were.
///
/// # Errors
///
/// What the builder refuses, and what the database answers. [`Thrown::NotDone`] only before anything is sent.
pub async fn delete_many(app: &App, am: &mut AmData, find: &Bson) -> Outcome<u64> {
    let engine = engine_of(am);
    let driver = driver_of(&engine)?;
    let mut object = Document::new();
    object.insert("$where", find.clone());
    object.insert("$from", table(driver, am)?);
    driver.shape(Write::DeleteMany, &mut object);
    fit(driver, app, am, &mut object).await?;
    let mut statement = built(am_sql::delete(driver.dialect(), &object, OPTIONS))?;
    let key = am.schema.as_deref().and_then(schema::primary_key);
    driver.finish(Write::DeleteMany, &mut statement, key.as_deref());
    am.common.rows.delete();
    Ok(driver.write(app, am, &statement, false).await?.affected)
}

/// How many rows match (`getCount` of the SQL kinds).
///
/// # Errors
///
/// What the builder refuses, and what the database answers.
pub async fn count_rows(app: &App, am: &AmData, find: &Bson) -> Outcome<Bson> {
    let engine = engine_of(am);
    let driver = driver_of(&engine)?;
    if !is_valid(find)? {
        return Ok(Bson::Int32(0));
    }
    let mut object = doc! { "count": { "$count": "*" } };
    object.insert("$where", find.clone());
    object.insert("$from", table(driver, am)?);
    let rows = run(driver, app, am, &mut object).await?;
    let count = rows.first().and_then(Bson::as_document).and_then(|row| row.get("count").or_else(|| row.get("COUNT")));
    Ok(count.cloned().unwrap_or(Bson::Undefined))
}

/// The different values of columns (`distinct` and `distinctPost` of the SQL kinds), each column in its order.
///
/// # Errors
///
/// What the builder refuses, and what the database answers.
pub async fn distinct_rows(
    app: &App,
    am: &AmData,
    find: Option<&Bson>,
    fields: &[String],
    order: Option<&str>,
    from_body: bool,
) -> Outcome<Vec<Bson>> {
    let engine = engine_of(am);
    let driver = driver_of(&engine)?;
    let descending: Vec<bool> = order
        .filter(|order| !order.is_empty())
        .map(|order| {
            order
                .split(',')
                .map(|item| matches!(item.trim().to_lowercase().as_str(), "-1" | "desc" | "0" | "dsc" | "false"))
                .collect()
        })
        .unwrap_or_default();
    let (mut columns, mut ordered) = (Document::new(), Document::new());
    for (index, field) in fields.iter().enumerate() {
        columns.insert(field.clone(), 1);
        ordered.insert(field.clone(), !descending.get(index).copied().unwrap_or(false));
    }
    let mut object = doc! { "$distinct": true, "$columns": columns };
    match find {
        Some(find) if from_body || !is_empty(find) => {
            object.insert("$where", find.clone());
        }
        _ => {}
    }
    object.insert("$orderBy", ordered);
    object.insert("$from", table(driver, am)?);
    run(driver, app, am, &mut object).await
}

/// The statement of a query object which reads rows. A form of query the builder does not build yet is
/// written to the log (`AM_LOG=am_core=debug`), so that it can be told which forms are still missing.
fn select_statement(driver: &dyn SqlDriver, object: &Document) -> Outcome<Built> {
    let result = am_sql::select(driver.dialect(), object, OPTIONS);
    if matches!(result, Err(am_sql::Error::Unsupported)) {
        tracing::debug!(dialect = driver.dialect().name, query = ?object, "a query which is not built here yet");
    }
    built(result)
}

/// Builds the statement of a query object and runs it on the database of the request.
async fn run(driver: &dyn SqlDriver, app: &App, am: &AmData, object: &mut Document) -> Outcome<Vec<Bson>> {
    fit(driver, app, am, object).await?;
    let statement = select_statement(driver, object)?;
    let texts = json_texts(driver, app, am).await?;
    let mut rows = driver.rows(app, am, &statement).await?;
    if !texts.is_empty() {
        read_json(&mut rows, &texts);
    }
    Ok(rows)
}
