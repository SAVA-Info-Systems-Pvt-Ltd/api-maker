//! Reading and writing the tables of SQL databases.
//!
//! The query of a request becomes a query object of the SQL builder (`CommonSqlUtils.generate...`), the builder
//! gives the statement for the dialect of the instance, and the driver of that kind of database runs it. What
//! differs between the databases is asked of the driver ([`SqlDriver`]) : how a table is named, how a part of
//! the rows is asked for, and what a statement which writes is given on its way. Nothing here names a database.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use am_sql::Built;
use am_value::js::value::{is_empty, is_truthy};
use am_value::json::raw::Form;
use bson::{Bson, Document, doc};

use super::flat::both;
use super::join::is_valid;
use super::{path, schema};
use crate::app::App;
use crate::consts::status;
use crate::engine::Engine;
use crate::engine::columns::{Doubts, asks_for_columns};
pub use crate::engine::sql::{FoundBy, Insert, Inserted};
use crate::engine::sql::{Made, OPTIONS, SqlDriver, Write, built, lists_and_objects_as_json, table};
use crate::error::{Outcome, Thrown};
use crate::request::AmData;
use crate::rows::Arriving;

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
    find_rows_as(app, am, query, select, from_body, false).await
}

/// [`find_rows`]. `has_one_plan` : its rows are found the same way whatever its values are ([`Built::has_one_plan`]), as the
/// ones of a page are.
async fn find_rows_as(
    app: &App,
    am: &AmData,
    query: &mut Document,
    select: Option<Document>,
    from_body: bool,
    has_one_plan: bool,
) -> Outcome<Vec<Bson>> {
    let engine = engine_of(am);
    let driver = driver_of(&engine)?;
    let mut object = find_object(driver, am, query, select, from_body)?;
    let has_one_plan = has_one_plan || is_a_page(&object);
    run(driver, app, am, &mut object, has_one_plan).await
}

/// Whether a query object asks for a page of a table as it is : no condition, no order, no groups. A database finds its rows the
/// same way, however many are left out and asked for ([`Built::has_one_plan`]).
fn is_a_page(object: &Document) -> bool {
    ["$where", "$orderBy", "$groupBy"].iter().all(|part| object.get(*part).is_none_or(is_empty))
}

/// Whether a condition asks for the row with one value of the primary key of the schema, and for nothing beside it : there is one
/// way to that row, whichever it is. (A value of a key of several columns can have any number of rows.)
fn is_of_the_key(schema: Option<&Document>, key: &str, filter: &Document) -> bool {
    let is_a_value = |value: &Bson| !matches!(value, Bson::Document(_) | Bson::Array(_) | Bson::Null | Bson::Undefined);
    let is_one = |schema: &Document| {
        let is_marked = |column: &Bson| column.as_document()?.get("isPrimaryKey").map(is_truthy);
        let are_others =
            |columns: &Document| columns.iter().any(|(name, it)| name != key && is_marked(it) == Some(true));
        schema::primary_key(schema).is_some_and(|primary| primary == key)
            && !schema.get_document("properties").is_ok_and(are_others)
    };
    filter.len() == 1 && filter.get(key).is_some_and(is_a_value) && schema.is_some_and(is_one)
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
    form: Form,
) -> Outcome<crate::response::Rendered> {
    let engine = engine_of(am);
    let driver = driver_of(&engine)?;
    let mut object = find_object(driver, am, query, select, from_body)?;
    fit(driver, app, am, &mut object).await?;
    let mut statement = select_statement(driver, &object)?;
    statement.has_one_plan = is_a_page(&object);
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
/// the statement of [`find_rows`], read a bunch at a time. `form` : the form of JSON they go on in as they are, when nothing
/// changes them ([`SqlDriver::stream_as`]).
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
    form: Option<Form>,
) -> Outcome<Arriving> {
    let engine = engine_of(am);
    let driver = driver_of(&engine)?;
    let mut object = find_object(driver, am, query, select, from_body)?;
    fit(driver, app, am, &mut object).await?;
    let mut statement = select_statement(driver, &object)?;
    statement.has_one_plan = is_a_page(&object);
    let texts = json_texts(driver, app, am).await?;
    if texts.is_empty() {
        return driver.stream_as(app, am, statement, form).await;
    }
    let rows = driver.stream(app, am, statement).await?;
    Ok(Arriving::Values(rows.each(Box::new(move |rows| read_json(rows, &texts)))))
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
    let filter = filter_by_id(&key, the_id(id), query.get("find"));
    let has_one_plan = is_of_the_key(am.schema.as_deref(), &key, &filter);
    let mut object = Document::new();
    object.insert("$columns", select.map_or(Bson::Undefined, Bson::Document));
    object.insert("$from", table(driver, am)?);
    object.insert("$where", filter);
    driver.page(am, query, &mut object);
    let mut rows = run(driver, app, am, &mut object, has_one_plan).await?;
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

/// The conditions of an API which reaches one row by its id : the id, and what a hook (or the owner of the rows) limits the
/// request to beside it ([`both`]), as for MongoDB ([`super::read::filter_by_id`]).
fn filter_by_id(key: &str, id: Bson, find: Option<&Bson>) -> Document {
    both(doc! { key: id }, find.and_then(Bson::as_document))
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
    let filter = filter_by_id(&key, the_id(id), find);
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

/// The rows each of these conditions finds (`generateSelectQuery` after a write), with what the request selects : the rows a
/// request wrote, by every column of their keys ([`FoundBy`]). `within` : what a row has to meet beside them (the person whose
/// rows the request may reach).
///
/// # Errors
///
/// What the builder refuses, and what the database answers.
pub async fn rows_found_by(
    app: &App,
    am: &AmData,
    found: &[Option<Document>],
    within: Option<&Document>,
    select: Option<Document>,
) -> Outcome<Vec<Bson>> {
    // Nothing says which rows they are.
    let found: Vec<&Document> = found.iter().flatten().collect();
    let Some(find) = any_of(&found) else { return Ok(Vec::new()) };
    // (One row, by every column of its key : there is one way to it.)
    let has_one_plan = found.len() == 1 && within.is_none();
    let mut query = doc! { "find": both(find, within) };
    find_rows_as(app, am, &mut query, select, false, has_one_plan).await
}

/// The rows of a save which came with the key of a row which is there, by their keys ([`text_of_key`]) : looked for only in a table
/// whose triggers can give its rows other keys, and before they are inserted. Such a row can be saved all the same, with a key
/// nobody tells : the row with the one it came with is somebody else's.
///
/// # Errors
///
/// What the database answers.
pub async fn keys_taken(app: &App, am: &AmData, rows: &Bson) -> Outcome<HashSet<String>> {
    let engine = engine_of(am);
    let driver = driver_of(&engine)?;
    let key = am.schema.as_deref().map(schema::key_columns).unwrap_or_default();
    let made = Made::of(rows, am.schema.as_deref(), &key);
    let sent: Vec<Option<Document>> = (0..made.len()).map(|at| made.key_sent(at)).collect();
    if key.is_empty() || sent.iter().all(Option::is_none) || !driver.may_change_keys(app, am).await {
        return Ok(HashSet::new());
    }
    let select: Document = key.iter().map(|column| (column.clone(), Bson::Int32(1))).collect();
    let there = rows_found_by(app, am, &sent, None, Some(select)).await?;
    Ok(there.iter().filter_map(|row| text_of_key(row.as_document()?, key.iter())).collect())
}

/// The values a row has in columns, as one text : the key of a row as it was sent, and as its database tells it (which writes an id
/// in capitals). `None` for a row without one of the columns.
#[must_use]
pub fn text_of_key<'a>(row: &Document, mut columns: impl Iterator<Item = &'a String>) -> Option<String> {
    let text = |column: &String| row.get(column).map(|value| path::key_of(value).trim_end().to_lowercase());
    columns.try_fold(String::new(), |joined, column| Some(joined + &text(column)? + "\u{0}"))
}

/// The rows any of these conditions finds : each names values of the same columns. The values of the column which has the most of
/// them are one list, for each set of values of the others : `{ team_id: 5, user_id: { $in: [1, 2] } }`.
#[must_use]
pub fn any_of(found: &[&Document]) -> Option<Document> {
    let names: Vec<&String> = found.first()?.keys().collect();
    let text = |row: &Document, name: &str| row.get(name).map(am_value::json::to_string).unwrap_or_default();
    let count = |name: &str| found.iter().map(|row| text(row, name)).collect::<HashSet<String>>().len();
    let listed = names.iter().rev().max_by_key(|name| count(name))?;
    let mut groups: Vec<(String, Document, Vec<Bson>)> = Vec::new();
    let mut known: HashMap<String, usize> = HashMap::new();
    for row in found {
        let others: Document =
            row.iter().filter(|(name, _)| name != listed).map(|(name, value)| (name.clone(), value.clone())).collect();
        let key = am_value::json::document_to_string(&others);
        let at = *known.entry(key.clone()).or_insert_with(|| {
            groups.push((key, others, Vec::new()));
            groups.len() - 1
        });
        groups[at].2.extend(row.get(listed.as_str()).cloned());
    }
    let mut each: Vec<Document> = groups
        .into_iter()
        .map(|(_, mut others, mut values)| {
            if !others.is_empty() && values.len() == 1 {
                others.insert(listed.as_str(), values.remove(0));
            } else {
                others.insert(listed.as_str(), doc! { "$in": values });
            }
            others
        })
        .collect();
    Some(if each.len() == 1 {
        each.remove(0)
    } else {
        doc! { "$or": each }
    })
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
    let filter = filter_by_id(&key, the_id(id.clone()), find);
    let adapted = adapted(driver, app, am, &Bson::Document(columns.clone())).await?.into_owned();
    let mut set = match adapted {
        Bson::Document(set) => set,
        _ => columns.clone(),
    };
    if driver.json_as_text() {
        lists_and_objects_as_json(&mut set);
    }
    if super::spelling::are_many(&am.instance) {
        super::spelling::each_once(&set)?;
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
/// the rows the statement gave back where the database tells them, nothing for the others. Whether it changed a row
/// comes with it.
///
/// # Errors
///
/// What the database answers.
pub async fn update_row(app: &App, am: &mut AmData, statement: &Built) -> Outcome<(Bson, bool)> {
    let engine = engine_of(am);
    let driver = driver_of(&engine)?;
    let written = driver.write(app, am, statement, driver.reads_what_it_wrote()).await?;
    let changed = written.affected > 0;
    let mut answer = driver.answer_of_write(Write::UpdateOne, written);
    read_json_of_answer(driver, app, am, &mut answer).await;
    Ok((answer, changed))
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
    if let Bson::Document(set) = &set
        && super::spelling::are_many(&am.instance)
    {
        super::spelling::each_once(set)?;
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
    let rows = run(driver, app, am, &mut object, false).await?;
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
    run(driver, app, am, &mut object, false).await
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

/// Builds the statement of a query object and runs it on the database of the request. `has_one_plan` : see
/// [`Built::has_one_plan`].
async fn run(
    driver: &dyn SqlDriver,
    app: &App,
    am: &AmData,
    object: &mut Document,
    has_one_plan: bool,
) -> Outcome<Vec<Bson>> {
    fit(driver, app, am, object).await?;
    let mut statement = select_statement(driver, object)?;
    statement.has_one_plan = has_one_plan;
    let texts = json_texts(driver, app, am).await?;
    let mut rows = driver.rows(app, am, &statement).await?;
    if !texts.is_empty() {
        read_json(&mut rows, &texts);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    /// Which statements a database may keep with their plan : the ones whose rows are found the same way whatever is asked.
    #[test]
    fn a_page_and_the_row_of_a_key_have_one_plan() {
        for (object, is_so) in [
            (doc! { "$from": "t", "$limit": 10, "$where": Bson::Undefined, "$orderBy": Bson::Undefined }, true),
            (doc! { "$from": "t", "$where": {}, "$orderBy": {}, "$groupBy": [] }, true),
            (doc! { "$from": "t", "$where": { "a": 1 } }, false),
            (doc! { "$from": "t", "$orderBy": { "a": 1 } }, false),
            (doc! { "$from": "t", "$groupBy": ["a"] }, false),
        ] {
            assert_eq!(is_a_page(&object), is_so, "{object}");
        }
        let one_key = doc! { "properties": { "id": { "isPrimaryKey": true }, "name": {} } };
        let two_keys = doc! { "properties": { "id": { "isPrimaryKey": true }, "team": { "isPrimaryKey": true } } };
        let calculated = doc! { "calculated": { "primaryKey": "id" }, "properties": { "id": {}, "name": {} } };
        for (key, filter, is_so) in [
            ("id", doc! { "id": 7 }, true),
            ("id", doc! { "id": "7" }, true),
            ("id", doc! { "id": { "$in": [] } }, false),
            ("id", doc! { "id": { "$gt": 7 } }, false),
            ("id", doc! { "id": [7] }, false),
            ("id", doc! { "id": 7, "owner": 1 }, false),
            ("id", doc! { "$and": [{ "id": 7 }, { "owner": 1 }] }, false),
            ("name", doc! { "name": "a" }, false),
        ] {
            assert_eq!(is_of_the_key(Some(&one_key), key, &filter), is_so, "{key}, {filter}");
        }
        assert!(is_of_the_key(Some(&calculated), "id", &doc! { "id": 7 }));
        assert!(!is_of_the_key(Some(&two_keys), "id", &doc! { "id": 7 }), "one of the columns of the key");
        assert!(!is_of_the_key(None, "id", &doc! { "id": 7 }), "nobody says that it is a key");
    }

    /// The rows a request wrote are asked for by every column of their keys, in as few conditions as say it.
    #[test]
    fn rows_are_asked_for_by_their_whole_keys() {
        let of = |rows: &[Document]| any_of(&rows.iter().collect::<Vec<_>>());
        assert_eq!(of(&[]), None);
        assert_eq!(of(&[doc! { "id": 7 }]), Some(doc! { "id": { "$in": [7] } }));
        assert_eq!(of(&[doc! { "id": 7 }, doc! { "id": 9 }]), Some(doc! { "id": { "$in": [7, 9] } }));
        let member = |team: i32, user: i32| doc! { "team_id": team, "user_id": user };
        assert_eq!(of(&[member(5, 1)]), Some(member(5, 1)));
        // The members of one team, and the teams of one member.
        let team = doc! { "team_id": 5, "user_id": { "$in": [1, 2, 3] } };
        assert_eq!(of(&[member(5, 1), member(5, 2), member(5, 3)]), Some(team));
        let teams = doc! { "user_id": 1, "team_id": { "$in": [5, 6] } };
        assert_eq!(of(&[member(5, 1), member(6, 1)]), Some(teams));
        // Both differ : no row of another member, as `team_id in (5, 6) and user_id in (1, 2)` would give one.
        let each = doc! { "$or": [{ "user_id": 1, "team_id": { "$in": [5, 7] } }, { "user_id": 2, "team_id": 6 }] };
        assert_eq!(of(&[member(5, 1), member(6, 2), member(7, 1)]), Some(each));
        // A text and a number are two values.
        let mixed = of(&[doc! { "a": 1, "b": "1" }, doc! { "a": 1, "b": 1 }]);
        assert_eq!(mixed, Some(doc! { "a": 1, "b": { "$in": ["1", 1] } }));
    }

    #[test]
    fn a_key_has_one_text_as_it_was_sent_and_as_it_is_told() {
        let key = ["team_id".to_owned(), "code".to_owned()];
        let text = |row: Document| text_of_key(&row, key.iter());
        assert_eq!(text(doc! { "team_id": 5, "code": "aB  " }), text(doc! { "code": "AB", "team_id": "5", "more": 1 }));
        assert_ne!(text(doc! { "team_id": 5, "code": "1" }), text(doc! { "team_id": 51, "code": "" }));
        assert_eq!(text(doc! { "team_id": 5 }), None);
    }

    /// What limits a request stands beside the id of the row, also a condition on the key itself : it never takes the place of
    /// the id, or a person who may reach the row of their own id would change it by the id of anybody.
    #[test]
    fn what_limits_a_request_stands_beside_the_id_of_its_row() {
        let of = |find: Bson| filter_by_id("id", Bson::Int32(3), Some(&find));
        assert_eq!(filter_by_id("id", Bson::Int32(3), None), doc! { "id": 3 });
        assert_eq!(of(bson!({})), doc! { "id": 3 });
        assert_eq!(of(bson!({ "owner_id": 1 })), doc! { "id": 3, "owner_id": 1 });
        assert_eq!(of(bson!({ "$and": [{ "id": 1 }] })), doc! { "id": 3, "$and": [{ "id": 1 }] });
        assert_eq!(of(bson!({ "id": 1 })), doc! { "$and": [{ "id": 3 }, { "id": 1 }] });
        let both = doc! { "$and": [{ "id": 3 }, { "id": { "$gt": 1 }, "status": "open" }] };
        assert_eq!(of(bson!({ "id": { "$gt": 1 }, "status": "open" })), both);
    }
}
