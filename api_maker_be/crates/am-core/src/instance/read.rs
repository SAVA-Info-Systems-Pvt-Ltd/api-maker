//! The APIs which read rows.
//!
//! An API below `/api/gen` takes a query as MongoDB takes it. An API below `/api/schema` reads a table by its
//! schema : a nested object of its query names nested columns ([`flat`]), a column of another table the row
//! refers to is a join ([`join`]), and every value is converted to the type of its column ([`to_schema`]).
//! Both fill the references `deep` asks for ([`deep`]).

use std::sync::Arc;

use am_value::js::value::{as_number, is_empty, is_truthy, to_text};
use bson::{Bson, Document, doc};
use futures_util::TryStreamExt as _;
use mongodb::Collection;
use mongodb::options::{CollectionOptions, ReadPreference, SelectionCriteria};

use super::columns::{self, Sending};
use super::convert::{conditions_inside, ids_dates_and_regexes};
use super::fills::Fills;
use super::hooks::{self, Part, Query};
use super::join::{self, Joined};
use super::schema;
use super::shape::{self, Case};
use super::to_schema::{self, Table};
use super::{Api, Failure, after, deep, flat, now_millis, pipeline, set_execution_time, sql};
use crate::app::App;
use crate::aqp;
use crate::cache;
use crate::consts::{AccessType, InstanceApiKind, header, status};
use crate::engine::mongo;
use crate::error::{Outcome, ResponseError, Thrown};
use crate::messages::{message, message_with};
use crate::request::{AmData, ApiRequest};
use crate::response::{self, Envelope, Slot};
use crate::validation;

/// `GET .../get-by-id/:id/:primaryKey` : one row, by its primary key or by another column.
///
/// # Errors
///
/// What the Node.js backend throws for the same request.
pub async fn get_by_id(app: &Arc<App>, request: &mut ApiRequest, am: &mut AmData) -> Api<Envelope> {
    let mut query = aqp::read_select_and_deep(&request.query, aqp_context(am))?;
    request.headers.insert(header::REQUEST_ID, am.common.request_id.clone());
    // The id is read after the hooks : a hook can change it.
    if let Some(answer) = hooks::before(app, request, &mut am.common, Query::Read(&mut query)).await? {
        return finish(app, request, am, answer, Slot::Absent);
    }
    beside_the_id(am, &mut query);

    let Some(id) = request.params.get("id").filter(|id| !matches!(id, Bson::Undefined)) else {
        // This check writes its error the other way round than the one of the id itself.
        let message = message("AM_00012", &[]);
        return Err(Thrown::Errors(vec![doc! { "message": message, "code": status::BAD_REQUEST }]).into());
    };
    let id = id.as_str().map(str::to_owned);
    let primary_key = request.param("primaryKey").map(|key| key.trim().to_owned()).filter(|key| !key.is_empty());
    let id = schema::typed_id(id.as_deref(), am.schema.as_deref(), primary_key.as_deref(), am.family())?;
    validation::validate_owned("CrudGenAqp", Bson::Document(query.clone()), true).map_err(Thrown::validation)?;

    // The sort order of a query is an object from here on, also when there is none.
    let sort = sort_of(query.get("sort"));
    query.insert("sort", sort);
    hooks::note_read(&mut am.common, &query);

    if !am.is_documents() {
        let started = now_millis();
        let row = async {
            if !sql::prepare(am, &mut query)? {
                return Ok(Bson::Null);
            }
            let select = sql_selection(app, am, &mut query, false).await?;
            sql::find_one(app, am, primary_key.as_deref(), id, &mut query, select).await
        }
        .await;
        am.common.db_query_execution_time_ms = now_millis() - started;
        let mut row = row?;
        columns::check(am, Sending::User, &mut row)?;
        fill_references(app, request, am, &mut query, &mut row, &Slot::Absent).await?;
        hooks::after(app, request, &mut am.common, Query::Read(&mut query), &mut row, &mut Slot::Absent).await?;
        return finish(app, request, am, row, Slot::Absent);
    }

    let collection = collection_of(app, am).await?;
    let select = selection(app, am, &mut query).await?;
    let mut filter = filter_by_id(am, primary_key.as_deref().unwrap_or("_id"), id, query.get("find"), false);
    mongo::as_the_driver_sends(&mut filter);

    let started = now_millis();
    let mut find = collection.find_one(filter);
    if let Some(projection) = select {
        find = find.projection(projection);
    }
    let row = find.await.map_err(mongo::exception);
    am.common.db_query_execution_time_ms = now_millis() - started;

    let mut row = row?.map_or(Bson::Null, Bson::Document);
    columns::check(am, Sending::User, &mut row)?;
    fill_references(app, request, am, &mut query, &mut row, &Slot::Absent).await?;
    hooks::after(app, request, &mut am.common, Query::Read(&mut query), &mut row, &mut Slot::Absent).await?;
    finish(app, request, am, row, Slot::Absent)
}

/// `GET ...` : the rows the query string asks for.
///
/// # Errors
///
/// What the Node.js backend throws for the same request.
pub async fn get_all(app: &Arc<App>, request: &mut ApiRequest, am: &mut AmData) -> Api<Envelope> {
    let mut sent = request.query.as_document().cloned().unwrap_or_default();
    let read = aqp::read(&mut sent, &[], aqp_context(am));
    request.query = Bson::Document(sent);
    let mut query = read?;
    if !query.get("find").is_some_and(is_truthy) {
        query.insert("find", Document::new());
    }
    request.headers.insert(header::REQUEST_ID, am.common.request_id.clone());
    if let Some(answer) = hooks::before(app, request, &mut am.common, Query::Read(&mut query)).await? {
        return finish(app, request, am, answer, Slot::Absent);
    }
    validation::validate_owned("CrudGenAqp", Bson::Document(query.clone()), true).map_err(Thrown::validation)?;

    let joined = prepare_find(app, request, am, &mut query, Part::Query).await?;
    let sort = sort_of(query.get("sort"));
    query.insert("sort", sort);
    hooks::note_read(&mut am.common, &query);

    if joined != Joined::MatchesNothing && renders_rows(app, request, am, &query).await {
        return answer_rendered(app, request, am, &mut query, false).await;
    }
    let (mut rows, mut total) = rows_and_total(app, am, &mut query, false, joined).await?;

    // What the groups of the API user do not let it read is taken out, whoever the API is open to.
    columns::check_always(am, Sending::User, &mut rows)?;
    fill_references(app, request, am, &mut query, &mut rows, &total).await?;
    hooks::after(app, request, &mut am.common, Query::Read(&mut query), &mut rows, &mut total).await?;
    finish(app, request, am, rows, total)
}

/// `POST .../query` : the rows the query of the body asks for.
///
/// # Errors
///
/// What the Node.js backend throws for the same request.
pub async fn query(app: &Arc<App>, request: &mut ApiRequest, am: &mut AmData) -> Api<Envelope> {
    let mut body = query_body(request, am, Asks::Rows)?;
    if !body.get("find").is_some_and(is_truthy) {
        body.insert("find", Document::new());
    }
    request.headers.insert(header::REQUEST_ID, am.common.request_id.clone());
    if let Some(answer) = hooks::before_on_body(app, request, &mut am.common, &mut body).await? {
        return finish(app, request, am, answer, Slot::Absent);
    }
    validation::validate_owned("CrudGenQuery", Bson::Document(body.clone()), true).map_err(Thrown::validation)?;

    let joined = prepare_find(app, request, am, &mut body, Part::Body).await?;
    let sort = sort_of(body.get("sort"));
    body.insert("sort", sort);
    hooks::note_body(&mut am.common, &body);

    if joined != Joined::MatchesNothing && renders_rows(app, request, am, &body).await {
        return answer_rendered(app, request, am, &mut body, true).await;
    }
    let (mut rows, mut total) = rows_and_total(app, am, &mut body, true, joined).await?;

    columns::check(am, Sending::User, &mut rows)?;
    fill_references(app, request, am, &mut body, &mut rows, &total).await?;
    hooks::after_on_body(app, request, &mut am.common, &mut body, &mut rows, &mut total).await?;
    finish(app, request, am, rows, total)
}

/// `POST .../count` : how many rows match the `find` of the body.
///
/// # Errors
///
/// What the Node.js backend throws for the same request.
pub async fn count(app: &Arc<App>, request: &mut ApiRequest, am: &mut AmData) -> Api<Envelope> {
    let mut body = query_body(request, am, Asks::Find)?;
    request.headers.insert(header::REQUEST_ID, am.common.request_id.clone());
    if let Some(answer) = hooks::before_on_body(app, request, &mut am.common, &mut body).await? {
        return finish(app, request, am, answer, Slot::Absent);
    }
    let mut find_only = Document::new();
    find_only.insert("find", body.get("find").cloned().unwrap_or(Bson::Undefined));
    validation::validate("CrudGenQuery", &Bson::Document(find_only), true).map_err(Thrown::validation)?;

    let joined = prepare_find(app, request, am, &mut body, Part::Body).await?;
    let mut count = if joined == Joined::MatchesNothing {
        Bson::Int32(0)
    } else {
        let started = now_millis();
        let count = count_of(app, am, body.get("find")).await;
        am.common.db_query_execution_time_ms = now_millis() - started;
        count?
    };
    hooks::after_on_body(app, request, &mut am.common, &mut body, &mut count, &mut Slot::Absent).await?;
    finish(app, request, am, count, Slot::Absent)
}

/// `GET .../distinct/:field/:order` : the different values of columns, filtered by the query string.
///
/// # Errors
///
/// What the Node.js backend throws for the same request.
pub async fn distinct(app: &Arc<App>, request: &mut ApiRequest, am: &mut AmData) -> Api<Envelope> {
    let mut sent = request.query.as_document().cloned().unwrap_or_default();
    let read = aqp::read(&mut sent, &[], aqp_context(am));
    request.query = Bson::Document(sent);
    let mut query = read?;
    request.headers.insert(header::REQUEST_ID, am.common.request_id.clone());
    if let Some(answer) = hooks::before(app, request, &mut am.common, Query::Read(&mut query)).await? {
        return finish(app, request, am, answer, Slot::Absent);
    }
    validation::validate_owned("CrudGenAqp", Bson::Document(query.clone()), true).map_err(Thrown::validation)?;

    let fields = fields_of(request.param("field").unwrap_or_default());
    if fields.is_empty() {
        return Err(Thrown::bad_request(message("AM_00045", &[])).into());
    }
    check_fields(am, &fields, "AM_00046")?;
    fields_are_read(am, &fields)?;

    let joined = prepare_find(app, request, am, &mut query, Part::Query).await?;
    let rows = if joined == Joined::MatchesNothing {
        Vec::new()
    } else {
        let order = request.param("order").map(str::to_owned);
        if am.is_documents() {
            let find = query.get_document("find").cloned().unwrap_or_default();
            distinct_rows(app, am, find, &fields, order.as_deref()).await?
        } else {
            sql::distinct_rows(app, am, query.get("find"), &fields, order.as_deref(), false).await?
        }
    };
    let mut rows = Bson::Array(rows);
    hooks::after(app, request, &mut am.common, Query::Read(&mut query), &mut rows, &mut Slot::Absent).await?;
    columns::check(am, Sending::User, &mut rows)?;
    finish(app, request, am, rows, Slot::Absent)
}

/// The error for a column the groups of the API user do not let it see (`AM_00050`).
fn not_seen(am: &AmData, field: &str, code: i32) -> Thrown {
    let name = am.common.api_user.as_ref().and_then(|api_user| api_user.document.get("name"));
    let name = name.map(am_value::js::value::to_text).unwrap_or_default();
    let text = message_with("AM_00050", &[("name", &name), ("field", field)]);
    Thrown::Errors(vec![doc! { "code": code, "message": text }])
}

/// The columns a request names have to be ones the groups of its API user let it read
/// (`checkFieldAccessFromFieldsArray`).
fn fields_are_read(am: &AmData, fields: &[String]) -> Outcome<()> {
    if !columns::are_set(am.common.api_user.as_ref()) {
        return Ok(());
    }
    let mut asked = doc! { "__dummyField": 1 };
    for field in fields {
        asked.insert(field.clone(), 1);
    }
    let mut asked = Bson::Array(vec![Bson::Document(asked)]);
    columns::check(am, Sending::User, &mut asked)?;
    let read = asked.as_array().and_then(|asked| asked.first()).and_then(Bson::as_document);
    for field in fields {
        if !read.is_some_and(|read| read.get(field).is_some_and(|value| !matches!(value, Bson::Undefined))) {
            return Err(not_seen(am, field, status::BAD_REQUEST));
        }
    }
    Ok(())
}

/// `POST .../distinct/:field/:order` : the different values of columns, filtered by the `find` of the body.
///
/// # Errors
///
/// What the Node.js backend throws for the same request.
pub async fn distinct_query(app: &Arc<App>, request: &mut ApiRequest, am: &mut AmData) -> Api<Envelope> {
    let mut body = query_body(request, am, Asks::Find)?;
    request.headers.insert(header::REQUEST_ID, am.common.request_id.clone());
    // The column whose values are asked for has to be one the groups of the API user let it read.
    if am.common.api_access_type != AccessType::Public && columns::are_set(am.common.api_user.as_ref()) {
        // An empty part of the path (`distinct//`) is an empty name, as the router of api_maker_be hands it on.
        let field = request.param("field").unwrap_or_default().to_owned();
        let mut asked = Bson::Array(vec![Bson::Document(doc! { field.clone(): 1, "__dummyField": 1 })]);
        columns::check(am, Sending::User, &mut asked)?;
        let read = asked.as_array().and_then(|asked| asked.first()).and_then(Bson::as_document);
        if !read.is_some_and(|read| read.get(&field).is_some_and(is_truthy)) {
            return Err(not_seen(am, &field, status::NOT_FOUND).into());
        }
    }
    if let Some(answer) = hooks::before_on_body(app, request, &mut am.common, &mut body).await? {
        return finish(app, request, am, answer, Slot::Absent);
    }

    let fields = fields_of(request.param("field").unwrap_or_default());
    if fields.is_empty() {
        return Err(Thrown::bad_request(message("AM_00047", &[])).into());
    }
    check_fields(am, &fields, "AM_00048")?;
    fields_are_read(am, &fields)?;

    let mut find_only = Document::new();
    find_only.insert("find", body.get("find").cloned().unwrap_or(Bson::Undefined));
    validation::validate("CrudGenQuery", &Bson::Document(find_only), true).map_err(Thrown::validation)?;

    let joined = prepare_find(app, request, am, &mut body, Part::Body).await?;
    let order = request.param("order").map(str::to_owned);
    let rows = if joined == Joined::MatchesNothing {
        Vec::new()
    } else if am.is_documents() {
        let find = body.get_document("find").cloned().unwrap_or_default();
        distinct_rows(app, am, find, &fields, order.as_deref()).await?
    } else if join::is_valid(&Bson::Document(body.clone()))? {
        sql::distinct_rows(app, am, body.get("find"), &fields, order.as_deref(), true).await?
    } else {
        Vec::new()
    };
    let mut rows = Bson::Array(rows);
    columns::check(am, Sending::User, &mut rows)?;
    hooks::after_on_body(app, request, &mut am.common, &mut body, &mut rows, &mut Slot::Absent).await?;
    finish(app, request, am, rows, Slot::Absent)
}

/// `POST .../aggregate` : an aggregation pipeline of MongoDB.
///
/// # Errors
///
/// What the Node.js backend throws for the same request.
pub async fn aggregate(app: &Arc<App>, request: &mut ApiRequest, am: &mut AmData) -> Api<Envelope> {
    if !am.is_documents() {
        let message = message("AM_00042", &[]);
        return Err(Thrown::Errors(vec![doc! { "message": message, "code": status::BAD_REQUEST }]).into());
    }
    request.headers.insert(header::REQUEST_ID, am.common.request_id.clone());
    let answered = hooks::before(app, request, &mut am.common, Query::Sent).await?;
    // The pipeline is the body as the hooks left it.
    let Bson::Array(mut stages) = std::mem::take(&mut request.body) else {
        return Err(Thrown::bad_request(message("AM_00044", &[])).into());
    };
    hooks::note_list(&mut am.common, &stages);
    if let Some(answer) = answered {
        return finish(app, request, am, answer, Slot::Absent);
    }

    for (index, stage) in stages.iter_mut().enumerate() {
        let Bson::Document(stage) = stage else { continue };
        if let Some(matching) = stage.get_mut("$match").filter(|matching| is_truthy(matching)) {
            let mut find_only = Document::new();
            find_only.insert("find", matching.clone());
            validation::validate("CrudGenQuery", &Bson::Document(find_only), true).map_err(Thrown::validation)?;
            // The columns of a pipeline can be anything : values are taken for what they look like, and a column
            // the schema does not have is no error.
            ids_dates_and_regexes(matching);

            if am.kind.schema {
                let flat = flat::flatten(matching, true)?;
                let mut of_stage = doc! { "find": flat };
                // Only the first stage reads the table itself : later ones can match columns made on the way.
                if index == 0 && of_stage.get_document("find").is_ok_and(|find| !find.is_empty()) {
                    join::create(app, am, &mut of_stage).await?;
                }
                let mut deep_errors = std::mem::take(&mut am.deep_errors);
                let joined = join::fill(app, am, &request.headers, &mut of_stage, &mut deep_errors).await;
                am.deep_errors = deep_errors;
                // (A condition which can match nothing says so to MongoDB : the stages behind it can give rows all the same.)
                joined?;
                // The ids the rows of another table gave are texts : the column can hold them as ids, or as texts.
                let mut find = of_stage.remove("find").unwrap_or(Bson::Undefined);
                if let Bson::Document(find) = &mut find {
                    ids_as_both(find);
                }
                stage.insert("$match", find);
            }
        }
        // A sort order can be written as `-age,name`.
        if let Some(sort) = stage.get("$sort").filter(|sort| is_truthy(sort)) {
            let sort = sort_of(Some(sort));
            if !sort.is_empty() {
                stage.insert("$sort", sort);
            }
        }
        conditions_inside(stage);
    }
    let mut pipeline: Vec<Document> = Vec::with_capacity(stages.len());
    for stage in stages {
        match stage {
            Bson::Document(mut stage) => {
                mongo::as_the_driver_sends(&mut stage);
                pipeline.push(stage);
            }
            other => {
                // The driver of Node.js sends whatever the list holds, and the server refuses what is no stage.
                let kind = am_value::js::value::type_of(&other);
                return Err(Thrown::exception(format!(
                    "Each element of the 'pipeline' array must be an object, but found a {kind}"
                ))
                .into());
            }
        }
    }

    let written = pipeline::written_by(&pipeline);
    if written.is_some() {
        // It has no answer to keep : the next call writes too.
        am.common.making = None;
    }
    note_collections(app, am, &pipeline).await;

    let collection = collection_of(app, am).await?;
    let started = now_millis();
    let rows = async {
        let cursor = collection.aggregate(pipeline).allow_disk_use(true).await.map_err(mongo::exception)?;
        cursor.try_collect::<Vec<Document>>().await.map_err(mongo::exception)
    }
    .await;
    am.common.db_query_execution_time_ms = now_millis() - started;
    if let Some(written) = written {
        // Also when it failed : it can have written a part of its rows by then.
        after::collection_written(app, am, &written).await;
    }
    let mut rows = Bson::Array(rows?.into_iter().map(Bson::Document).collect());
    hooks::after(app, request, &mut am.common, Query::Sent, &mut rows, &mut Slot::Absent).await?;
    finish(app, request, am, rows, Slot::Absent)
}

/// Notes the collections the stages of a pipeline read with the answer which is made of their rows, before the database reads
/// them ([`cache::MadeOf`]) : no call of API Maker is made for these rows.
async fn note_collections(app: &App, am: &AmData, pipeline: &[Document]) {
    let Some(made_of) = cache::noted_with(&am.common) else { return };
    let place = app.links.place(app, am);
    let counters: Vec<_> = pipeline::read_by(pipeline).iter().flat_map(|named| named.counters(am, &place)).collect();
    app.answers.note(&counters, made_of).await;
}

/// Makes the `find` of a query ready for the database. With a schema : nested objects become paths, columns of
/// other tables become joins, and the values get the types of their columns. Without one : values are taken for
/// what they look like.
///
/// `part` says where the query is from : a query which is refused on the way is in the logs as it was by then.
pub(super) async fn prepare_find(
    app: &Arc<App>,
    request: &ApiRequest,
    am: &mut AmData,
    query: &mut Document,
    part: Part,
) -> Outcome<Joined> {
    let prepared = async {
        let joined = join_find(app, request, am, query).await?;
        convert_find(am, query)?;
        Ok(joined)
    }
    .await;
    if prepared.is_err() {
        hooks::note(&mut am.common, part, query);
    }
    prepared
}

/// The first part of [`prepare_find`] : the nested objects of the `find` of a query become paths, and its
/// columns of other tables become joins, which are followed. Says whether the query can still match rows.
pub(super) async fn join_find(
    app: &Arc<App>,
    request: &ApiRequest,
    am: &mut AmData,
    query: &mut Document,
) -> Outcome<Joined> {
    if !am.kind.schema {
        return Ok(Joined::Filled);
    }
    let mut find = query.get("find").cloned().unwrap_or(Bson::Undefined);
    let flat = flat::flatten(&mut find, true)?;
    query.insert("find", flat);
    join::create(app, am, query).await?;
    let mut deep_errors = std::mem::take(&mut am.deep_errors);
    let filled = join::fill(app, am, &request.headers, query, &mut deep_errors).await;
    am.deep_errors = deep_errors;
    filled
}

/// The second part of [`prepare_find`] : the values of the `find` of a query get the types of their columns.
pub(super) fn convert_find(am: &AmData, query: &mut Document) -> Outcome<()> {
    match (am.schema.as_deref(), query.get_mut("find")) {
        (Some(schema), Some(find)) => {
            let table = Table { schema, family: am.family() };
            to_schema::query(table, find)?;
        }
        (Some(schema), None) => {
            let table = Table { schema, family: am.family() };
            to_schema::query(table, &mut Bson::Undefined)?;
        }
        (None, Some(find)) if am.is_documents() => ids_dates_and_regexes(find),
        (None, _) => {}
    }
    Ok(())
}

/// The filter of an API which reaches one document of MongoDB by its id : the id, and the condition a hook (or the owner of
/// the rows) put beside it ([`as_its_table_has_it`]). A condition on the key itself is asked for beside the id, and never takes
/// its place.
pub(super) fn filter_by_id(am: &AmData, primary_key: &str, id: Bson, find: Option<&Bson>, upsert: bool) -> Document {
    let find = find.and_then(Bson::as_document).map(|find| as_its_table_has_it(am, find, upsert));
    flat::both(doc! { primary_key: id }, find.as_ref())
}

/// A condition of a hook, or the one of the owner of the rows, as a collection of MongoDB is asked it. An id which comes from a
/// token is a text : it gets the type of its column, as in the APIs which take a `find`, or it would match no row. Without a
/// schema nobody knows the type : a text which reads as an id stands for both. (An `upsert` makes its row of the values of the
/// filter : they stay as they are then.)
fn as_its_table_has_it(am: &AmData, find: &Document, upsert: bool) -> Document {
    let mut find = find.clone();
    match am.schema.as_deref() {
        Some(schema) => {
            let table = Table { schema, family: am.family() };
            let mut typed = Bson::Document(find.clone());
            // A column the schema does not have : the condition goes as the hook wrote it.
            if let (Ok(()), Bson::Document(typed)) = (to_schema::query(table, &mut typed), typed) {
                find = typed;
            }
        }
        None if !upsert => ids_as_both(&mut find),
        None => {}
    }
    find
}

/// What every row of an answer has to meet, whatever finds it : it is one of the person who sends the request, when the
/// settings of the table say whose its rows are ([`hooks::Hooks::own_rows`]).
pub(super) fn own_rows(am: &AmData) -> Option<Document> {
    let own = am.common.hooks.own_rows.as_deref()?;
    Some(if am.is_documents() { as_its_table_has_it(am, own, false) } else { own.clone() })
}

/// What a call API Maker makes itself asks of the row beside its id ([`crate::request::Internals::beside`]), once the hooks had
/// their turn : they can not take it away. (Whose the row is says the person who sends the request, and not the row they sent.)
pub(super) fn beside_the_id(am: &AmData, query: &mut Document) {
    let Some(beside) = am.common.internals.beside.as_deref() else { return };
    let says_whose = |column: &String| am.common.hooks.own_rows.as_ref().is_some_and(|own| own.contains_key(column));
    let beside: Document = beside
        .iter()
        .filter(|(column, _)| !says_whose(column))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    if !beside.is_empty() {
        let find = query.get("find").and_then(Bson::as_document).cloned().unwrap_or_default();
        query.insert("find", flat::both(find, Some(&beside)));
    }
}

/// The texts of a condition which read as ids of MongoDB : the id and the text both match.
pub(super) fn ids_as_both(find: &mut Document) {
    let both = |text: &str| schema::object_id(text).map(|id| [Bson::from(text), Bson::ObjectId(id)]);
    for (key, value) in find.iter_mut() {
        match value {
            Bson::String(text) if !key.starts_with('$') => {
                if let Some(both) = both(text) {
                    *value = bson::bson!({ "$in": both.to_vec() });
                }
            }
            Bson::Array(items) if matches!(key.as_str(), "$and" | "$or" | "$nor") => {
                items.iter_mut().filter_map(Bson::as_document_mut).for_each(ids_as_both);
            }
            Bson::Document(operators) if !key.starts_with('$') => {
                if let Ok(items) = operators.get_array_mut("$in") {
                    let ids: Vec<Bson> =
                        items.iter().filter_map(|item| item.as_str().and_then(both)).map(|[_, id]| id).collect();
                    items.extend(ids);
                }
            }
            _ => {}
        }
    }
}

/// Whether the rows of a read can be written as JSON straight from what the database sends : the answer goes to
/// the caller of the request as JSON, and nothing looks at the rows on the way. Neither hooks after the API,
/// nor single columns the groups of the API user restrict, references to fill, another shape of the rows,
/// encryption, the logs of the account or events the API triggers.
async fn renders_rows(app: &App, request: &ApiRequest, am: &AmData, query: &Document) -> bool {
    // The rows of an answer for code are given to it as they are written, unless they are kept with the answer
    // or the code of the account is in charge of the answer : both need the rows as values.
    let to_code =
        am.to_code && !am.common.is_caching_enabled && !crate::response::ByCode::of(&am.common.code.res).is_in_charge();
    if !(am.to_caller || to_code) || am.common.internals.is_internal_api_call {
        return false;
    }
    // The kind of content is compared in small letters, as the answer is written.
    let json = request
        .header(header::CONTENT_TYPE_RESPONSE)
        .is_none_or(|kind| kind.is_empty() || kind.to_lowercase() == "application/json");
    let shaped = shape::flattens(request.header(header::RESPONSE_OBJECT_TYPE))
        || request.header(header::RESPONSE_CASE).and_then(Case::parse).is_some();
    if !json
        || shaped
        || crate::payload::answer_sealing(request, &am.common).is_some()
        || hooks::after_runs(&am.common)
        || columns::are_set(am.common.api_user.as_ref())
        || deep::is_asked(query.get("deep"))
        || !am.common.code.triggers.is_empty()
    {
        return false;
    }
    crate::logs::profile_of(app, &am.common).await.is_none()
}

/// The rest of [`get_all`] and [`query`] for rows written as JSON straight from what the database sends
/// ([`renders_rows`]) : the same steps, none of which looks at the rows.
async fn answer_rendered(
    app: &Arc<App>,
    request: &mut ApiRequest,
    am: &mut AmData,
    query: &mut Document,
    from_body: bool,
) -> Api<Envelope> {
    let to_count = counted_at_once(am, query);
    let shared: &AmData = am;
    let reading = async {
        let started = now_millis();
        let rendered = rendered_rows_of(app, shared, query, from_body).await;
        (rendered, now_millis() - started)
    };
    let ((rendered, took), counted) = tokio::join!(reading, count_at_once(app, shared, to_count));
    am.common.db_query_execution_time_ms = took;
    let rendered = rendered?;
    let counted = match counted {
        Some(counted) => counted,
        None => total_of(app, am, query).await,
    };
    let mut total = match counted {
        Ok(total) => total,
        Err(thrown) => {
            // The answer of the error has the rows : as the values the text holds, which is the same text.
            let rows = am_value::json::parse(&String::from_utf8_lossy(&rendered.json)).unwrap_or(Bson::Null);
            let rows = if is_tagged(am) { am_sandbox::value::read(rows) } else { rows };
            return Err(with_rows(thrown, &rows, &Slot::Absent));
        }
    };
    // No hook runs after the API : this notes the query as every read does.
    let mut nothing = Bson::Null;
    if from_body {
        hooks::after_on_body(app, request, &mut am.common, query, &mut nothing, &mut total).await?;
    } else {
        hooks::after(app, request, &mut am.common, Query::Read(query), &mut nothing, &mut total).await?;
    }
    let envelope = finish(app, request, am, Bson::Null, total)?;
    am.rendered = Some(rendered);
    Ok(envelope)
}

/// [`rows_of`], written as a JSON list.
async fn rendered_rows_of(
    app: &Arc<App>,
    am: &AmData,
    query: &mut Document,
    from_body: bool,
) -> Outcome<response::Rendered> {
    if am.is_documents() {
        let collection = collection_of(app, am).await?;
        let find = find_of(app, am, &collection, query, Some(crate::consts::MAX_ROWS_RETURN)).await?;
        let rows = find.all_rendered(form_of(am)).await;
        return rows;
    }
    if !sql::prepare(am, query)? {
        return Ok(response::Rendered { json: b"[]".to_vec(), rows: 0, tagged: None });
    }
    let select = sql_selection(app, am, query, from_body).await?;
    sql::rendered_rows(app, am, query, select, from_body, form_of(am)).await
}

/// The form rows are written in for the answer of a request : the one of the runner, for code.
fn form_of(am: &AmData) -> am_value::json::raw::Form {
    if is_tagged(am) { am_value::json::raw::Form::Tagged } else { am_value::json::raw::Form::Json }
}

/// Whether the rows of an answer are written in the form which keeps the kinds of their values : for code whose
/// runner reads that form (JavaScript). A page of an SSR website reads plain JSON, as a caller does.
fn is_tagged(am: &AmData) -> bool {
    am.to_code && !am.common.internals.plain_code
}

/// The rows of a query, from the database of the request.
async fn rows_of(app: &Arc<App>, am: &AmData, query: &mut Document, from_body: bool) -> Outcome<Vec<Bson>> {
    if am.is_documents() {
        let collection = collection_of(app, am).await?;
        let rows = find_rows(app, am, &collection, query, crate::consts::MAX_ROWS_RETURN).await;
        return rows;
    }
    if !sql::prepare(am, query)? {
        return Ok(Vec::new());
    }
    let select = sql_selection(app, am, query, from_body).await?;
    sql::find_rows(app, am, query, select, from_body).await
}

/// How many rows match a `find`, in the database of the request.
pub(crate) async fn count_of(app: &Arc<App>, am: &AmData, find: Option<&Bson>) -> Outcome<Bson> {
    if am.is_documents() {
        let collection = collection_of(app, am).await?;
        let find = find.and_then(Bson::as_document).cloned().unwrap_or_default();
        return count_rows(&collection, find).await;
    }
    sql::count_rows(app, am, find.unwrap_or(&Bson::Undefined)).await
}

/// The rows of a query, and the number of rows it matches when it asks for it ([`total_of`]). A collection of
/// documents is asked for both at the same time ([`counted_at_once`]) : the time of the query is the one of its rows.
/// A query which can match nothing reads no row and counts none.
async fn rows_and_total(
    app: &Arc<App>,
    am: &mut AmData,
    query: &mut Document,
    from_body: bool,
    joined: Joined,
) -> Api<(Bson, Slot)> {
    if joined == Joined::MatchesNothing {
        let is_counted = query.get("getTotalCount").is_some_and(is_truthy);
        return Ok((Bson::Array(Vec::new()), if is_counted { Slot::Value(Bson::Int32(0)) } else { Slot::Absent }));
    }
    let to_count = counted_at_once(am, query);
    let shared: &AmData = am;
    let reading = async {
        let started = now_millis();
        let rows = rows_of(app, shared, query, from_body).await;
        (rows, now_millis() - started)
    };
    let ((rows, took), counted) = tokio::join!(reading, count_at_once(app, shared, to_count));
    am.common.db_query_execution_time_ms = took;
    let rows = Bson::Array(rows?);
    let counted = match counted {
        Some(counted) => counted,
        None => total_of(app, am, query).await,
    };
    let total = counted.map_err(|thrown| {
        // What goes wrong with the count is answered with the rows, as the groups of the API user let it read them.
        let mut rows = rows.clone();
        let is_shown = columns::check_always(am, Sending::User, &mut rows).is_ok();
        with_rows(thrown, if is_shown { &rows } else { &Bson::Null }, &Slot::Absent)
    })?;
    Ok((rows, total))
}

/// The `find` of a query whose rows are counted while they are read : a query of a collection of documents which
/// asks for the number of rows it matches. Reading the rows leaves its `find` as it is.
fn counted_at_once(am: &AmData, query: &Document) -> Option<Document> {
    if !am.is_documents() || !query.get("getTotalCount").is_some_and(is_truthy) {
        return None;
    }
    Some(query.get("find").and_then(Bson::as_document).cloned().unwrap_or_default())
}

/// Counts the rows of a `find` of [`counted_at_once`] : `None` without one, the count is made after the rows then.
async fn count_at_once(app: &Arc<App>, am: &AmData, find: Option<Document>) -> Option<Outcome<Slot>> {
    let find = find?;
    let counted = async {
        let collection = collection_of(app, am).await?;
        count_rows(&collection, find).await
    };
    Some(counted.await.map(Slot::Value))
}

/// The number of rows a query matches, when it asks for it.
pub(super) async fn total_of(app: &Arc<App>, am: &AmData, query: &Document) -> Outcome<Slot> {
    if !query.get("getTotalCount").is_some_and(is_truthy) {
        return Ok(Slot::Absent);
    }
    Ok(Slot::Value(count_of(app, am, query.get("find")).await?))
}

/// What a query selects, as the columns of an SQL statement. The columns the `deep` of a query reads its ids
/// from are selected with it for a query of a body, not for one of a query string : for a body the items of its
/// `deep` learn on the way what they select of the rows of the next ones (`GetProjectForQuery` works on the body
/// itself).
pub(super) async fn sql_selection(
    app: &App,
    am: &AmData,
    query: &mut Document,
    with_deep: bool,
) -> Outcome<Option<Document>> {
    if query.get("select").is_none_or(is_empty) {
        return Ok(None);
    }
    let mut item = if with_deep {
        query.clone()
    } else {
        let mut only_select = Document::new();
        only_select.insert("select", query.get("select").cloned().unwrap_or(Bson::Undefined));
        only_select
    };
    let selected = deep::select_of(app, am, &mut item, am.schema.as_deref(), None, None).await?;
    if with_deep && let Some(deep) = item.remove("deep") {
        query.insert("deep", deep);
    }
    Ok(match selected {
        Bson::Document(columns) if !columns.is_empty() => Some(columns),
        _ => None,
    })
}

/// What was thrown after the rows were read : the answer has the rows.
fn with_rows(thrown: Thrown, rows: &Bson, total: &Slot) -> Box<Failure> {
    Box::new(Failure { thrown, data: Slot::Value(rows.clone()), warnings: Slot::Absent, total_count: total.clone() })
}

/// Errors which leave nothing of the answer : `data` and `warnings` are written as `null`.
fn without_rows(errors: Vec<ResponseError>) -> Box<Failure> {
    Box::new(Failure {
        thrown: Thrown::Errors(errors),
        data: Slot::NULL,
        warnings: Slot::NULL,
        total_count: Slot::Absent,
    })
}

/// Fills the references the `deep` of a query asks for in the rows which were read.
async fn fill_references(
    app: &Arc<App>,
    request: &ApiRequest,
    am: &mut AmData,
    query: &mut Document,
    rows: &mut Bson,
    total: &Slot,
) -> Api<()> {
    if !deep::is_asked(query.get("deep")) {
        return Ok(());
    }
    let Some(asked) = query.get_mut("deep") else { return Ok(()) };
    let mut errors = std::mem::take(&mut am.deep_errors);
    let mut fills = std::mem::take(&mut am.fills);
    let filled = deep::populate(app, am, &request.headers, asked, rows, &mut errors, &mut fills).await;
    am.deep_errors = errors;
    am.fills = fills;
    filled.map_err(|thrown| with_rows(thrown, rows, total))?;
    if am.deep_errors.is_empty() { Ok(()) } else { Err(with_rows(Thrown::Errors(am.deep_errors.clone()), rows, total)) }
}

/// The envelope of a read which worked, with the time it took. The rows get the shape the caller asked for.
pub(super) fn finish(app: &App, request: &ApiRequest, am: &mut AmData, data: Bson, total_count: Slot) -> Api<Envelope> {
    // A call API Maker makes itself reads the rows as the database has them.
    let shaped = !(am.common.internals.is_internal_api_call
        && matches!(
            am.kind.kind,
            InstanceApiKind::GetById
                | InstanceApiKind::Query
                | InstanceApiKind::DeleteById
                | InstanceApiKind::BulkInsert
                | InstanceApiKind::UpdateById
                | InstanceApiKind::ReplaceById
        ));
    let data = if shaped { shape(request, &mut am.fills, data) } else { data };
    // What the hooks of the API logged and warned of comes with its answer.
    let of_code =
        |name: &str| am.common.code.res.get(name).and_then(Bson::as_array).map(Vec::as_slice).unwrap_or_default();
    let warnings: Vec<ResponseError> = of_code("warnings").iter().filter_map(Bson::as_document).cloned().collect();
    let mut envelope = response::success(Slot::Value(data), total_count, of_code("logs"), &am.common.meta, &warnings);
    // A caller who asks for the meta data is told what ran the code of the request (`createMetaObject`) : nothing,
    // for an API without hooks. That only shows in an answer written as XML.
    if am.common.is_having_meta_header {
        let ran_by = am.common.code.res.get("runBy").cloned().unwrap_or(Bson::Undefined);
        am.common.meta.insert("runBy", ran_by);
    }
    let arrived = am.common.request_time;
    set_execution_time(&mut am.common.meta, arrived);
    envelope.insert("meta", am.common.meta.clone());
    // The answer of an update of many rows is a number : it is never encrypted. Neither is the empty list a
    // query of rows as they arrive is answered with when it can match nothing.
    let encrypts = !matches!(
        am.kind.kind,
        InstanceApiKind::UpdateMany | InstanceApiKind::GetAllStream | InstanceApiKind::QueryStream
    );
    if let Some(sealing) = crate::payload::answer_sealing(request, &am.common).filter(|_| encrypts) {
        crate::payload::seal_answer(app, &am.common, &mut envelope, sealing).map_err(without_rows)?;
    }
    Ok(envelope)
}

/// Rows in the shape the headers of a request ask for : nested objects as columns, names in another case.
fn shape(request: &ApiRequest, fills: &mut Fills, data: Bson) -> Bson {
    let object_type = request.header(header::RESPONSE_OBJECT_TYPE);
    // Flat rows are made anew : what is left of the rows `deep` filled in is written in full.
    if shape::flattens(object_type) {
        fills.clear();
    }
    let mut data = shape::flat(data, object_type);
    if let Some(case) = request.header(header::RESPONSE_CASE).and_then(Case::parse) {
        shape::change_case(&mut data, case);
        fills.in_case(case);
    }
    data
}

pub(super) fn aqp_context(am: &AmData) -> aqp::Context {
    #[expect(clippy::cast_precision_loss, reason = "a limit of rows")]
    let max_rows = crate::consts::MAX_ROWS_RETURN as f64;
    aqp::Context { family: Some(am.family()), max_rows }
}

/// What an API asks of its body : rows (`query`, `query-stream`), or the rows a `find` matches (`count`, `distinct`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Asks {
    Rows,
    Find,
}

/// The body of a request which asks for rows, as the object it is. No body, `null`, `false`, `0` and an empty
/// text count as an empty object (`req.body || {}`).
///
/// # Errors
///
/// What the Node.js backend answers a body which is no object with, from what JavaScript makes of it : a list is
/// checked item by item (`validateData(…, true)`), and its `find` and `sort` are functions of every list, which the
/// query does not take; a property can not be set on a text, a number or `true`.
pub(super) fn query_body(request: &ApiRequest, am: &AmData, asks: Asks) -> Outcome<Document> {
    let refused = |message: &str| Thrown::validation(vec![message.to_owned()]);
    match &request.body {
        Bson::Document(body) => Ok(body.clone()),
        other if !is_truthy(other) => Ok(Document::new()),
        Bson::Array(items) if asks == Asks::Rows => {
            validation::validate("CrudGenQuery", &Bson::Array(items.clone()), true).map_err(Thrown::validation)?;
            // An empty list passes : the functions `find` and `sort` of a list reach the database.
            let (message, stack) = if am.is_documents() {
                ("Invalid sort format: undefined Sort must be a valid object", false)
            } else if am.common.api.id.starts_with("SCHEMA_") {
                (
                    "Using Helper '$orderBy' must be type of 'Object, Array, String', but got Type 'Function' with value 'undefined'",
                    true,
                )
            } else {
                ("Using Helper '$where' must be type of 'Object', but got Type 'Function' with value 'undefined'", true)
            };
            Err(Thrown::Exception(Box::new(crate::error::Exception {
                message: message.to_owned(),
                stack: stack.then(|| format!("Error: {message}")),
                fields: Document::new(),
            })))
        }
        // `{ find: [].find }` : a function is no object.
        Bson::Array(_) => Err(refused("Please provide find property value as object.")),
        other if asks == Asks::Rows => {
            let kind = match other {
                Bson::String(_) => "string",
                Bson::Boolean(_) => "boolean",
                _ => "number",
            };
            let message = format!("Cannot create property 'find' on {kind} '{}'", to_text(other));
            Err(Thrown::Exception(Box::new(crate::error::Exception {
                stack: Some(format!("TypeError: {message}")),
                message,
                fields: Document::new(),
            })))
        }
        // `{ find: (5).find }` : no `find`.
        _ => Err(refused("Please provide find object.")),
    }
}

/// The body of the request as an object : anything else counts as an empty one (`req.body || {}`).
pub(super) fn body_object(request: &ApiRequest) -> Document {
    match &request.body {
        Bson::Document(body) => body.clone(),
        _ => Document::new(),
    }
}

/// `-age,name` as `{age: -1, name: 1}`, an object as it is, nothing as `{}` (`GetSortForQuery`).
#[must_use]
pub fn sort_of(sort: Option<&Bson>) -> Document {
    match sort {
        Some(Bson::String(names)) if !names.is_empty() => {
            let mut sort = Document::new();
            for field in names.trim().split(',') {
                let descending = field.trim_start_matches(' ').starts_with('-');
                let name = field.trim_start_matches(' ').trim_start_matches('-').trim();
                sort.insert(name, if descending { -1 } else { 1 });
            }
            sort
        }
        Some(Bson::Document(sort)) => sort.clone(),
        _ => Document::new(),
    }
}

/// `a, b ,` as `["a", "b"]` (`getFieldsArrayFromCommaSeparatedString`).
fn fields_of(names: &str) -> Vec<String> {
    names.split(',').map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect()
}

/// The columns of a distinct must be columns of the schema, each named once.
fn check_fields(am: &AmData, fields: &[String], message_id: &str) -> Outcome<()> {
    let mut selected = Document::new();
    for field in fields {
        selected.insert(field.clone(), 1);
    }
    let mut columns = schema::projection(&Bson::Document(selected), am.schema.as_deref(), am.family(), false, None)?;
    if let Some(key) = am.schema.as_deref().and_then(schema::primary_key)
        && !fields.contains(&key)
    {
        columns.remove(&key);
    }
    if columns.is_empty() || fields.len() != columns.len() {
        let missing: Vec<&str> =
            fields.iter().filter(|field| !columns.contains_key(field.as_str())).map(String::as_str).collect();
        let text = message_with(message_id, &[("field", &missing.join(", "))]);
        return Err(Thrown::bad_request(text));
    }
    Ok(())
}

/// The client for the server of the request, whose database takes the commands of MongoDB.
pub(super) async fn client_of(app: &App, am: &AmData) -> Outcome<mongodb::Client> {
    let Some(documents) = am.engine.documents() else {
        let kind = am.engine.name();
        return Err(Thrown::exception(format!("A database of kind '{kind}' holds no collections of documents.")));
    };
    documents.client(app, am).await
}

/// The collection of the request.
///
/// An answer which is to be kept is read from the primary of a replica set, as long as there is one, whatever its connection
/// string prefers : a secondary can be behind the last write, and what it says would be given long after it caught up.
pub(super) async fn collection_of(app: &App, am: &AmData) -> Outcome<Collection<Document>> {
    let database = client_of(app, am).await?.database(am.common.base_param("dbUser"));
    let name = am.common.base_param("collection");
    let is_to_be_kept = am.common.making.is_some() || am.common.internals.made_of.is_some();
    let prefers_another =
        |criteria: &SelectionCriteria| !matches!(criteria, SelectionCriteria::ReadPreference(ReadPreference::Primary));
    if is_to_be_kept && database.selection_criteria().is_some_and(prefers_another) {
        let primary = ReadPreference::PrimaryPreferred { options: None };
        let options =
            CollectionOptions::builder().selection_criteria(SelectionCriteria::ReadPreference(primary)).build();
        return Ok(database.collection_with_options(name, options));
    }
    Ok(database.collection::<Document>(name))
}

/// What the query selects, as the projection for the database (`MongodbOps.getSelect`). The query gets the
/// projection in place of its selection.
pub(super) async fn selection(app: &App, am: &AmData, query: &mut Document) -> Outcome<Option<Document>> {
    if query.get("select").is_none_or(is_empty) {
        return Ok(None);
    }
    // Without a schema the conditions of a list which is matched are taken for what they look like, as the ones of `find`.
    if am.schema.is_none()
        && let Some(Bson::Document(selected)) = query.get_mut("select")
    {
        for (_, shaped) in selected.iter_mut().filter(|(_, shaped)| schema::shaping(shaped) == Some("$elemMatch")) {
            ids_dates_and_regexes(shaped);
        }
    }
    let select = match deep::select_of(app, am, query, am.schema.as_deref(), None, None).await? {
        Bson::Document(projection) if !projection.is_empty() => Some(projection),
        _ => None,
    };
    query.insert("select", select.clone().map_or(Bson::Undefined, Bson::Document));
    Ok(select)
}

/// The rows of a query : `find`, `sort`, `skip`, `limit` and `select` of it.
pub(super) async fn find_rows(
    app: &App,
    am: &AmData,
    collection: &Collection<Document>,
    query: &mut Document,
    max_rows: u64,
) -> Outcome<Vec<Bson>> {
    find_of(app, am, collection, query, Some(max_rows)).await?.all().await
}

/// The query of a collection for `find`, `sort`, `skip`, `limit` and `select` of a query. With `max_rows` the
/// query gives that many rows at most, also when it asks for more or sets no limit. Without it the limit is
/// the one of the query, and a query without a limit gives every row.
pub(super) async fn find_of(
    app: &App,
    am: &AmData,
    collection: &Collection<Document>,
    query: &mut Document,
    max_rows: Option<u64>,
) -> Outcome<mongo::Find> {
    let projection = selection(app, am, query).await?;

    let mut filter = query.get_document("find").cloned().unwrap_or_default();
    mongo::as_the_driver_sends(&mut filter);
    let sort = query.get_document("sort").cloned().unwrap_or_default();
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a positive number of rows")]
    let skip = query.get("skip").and_then(as_number).filter(|skip| *skip > 0.0).map(|skip| skip as u64);
    let asked = query.get("limit").and_then(as_number).filter(|limit| *limit != 0.0 && !limit.is_nan());
    #[expect(clippy::cast_possible_truncation, reason = "a number of rows")]
    let limit = match max_rows {
        Some(max) => {
            let max = i64::try_from(max).unwrap_or(i64::MAX);
            Some(asked.map_or(max, |limit| if limit >= to_f64(max) { max } else { limit as i64 }))
        }
        None => asked.map(|limit| limit as i64),
    };
    Ok(mongo::Find { collection: collection.clone(), filter, sort, skip, limit, projection })
}

#[expect(clippy::cast_precision_loss, reason = "a number of rows")]
fn to_f64(number: i64) -> f64 {
    number as f64
}

/// How many rows match (`MongodbOps.count`).
pub(super) async fn count_rows(collection: &Collection<Document>, mut find: Document) -> Outcome<Bson> {
    mongo::as_the_driver_sends(&mut find);
    let count = if is_for_a_query_alone(&find) {
        let mut count = 0_u64;
        let mut rows = collection.find(find).projection(doc! { "_id": 1 }).await.map_err(mongo::exception)?;
        while rows.advance().await.map_err(mongo::exception)? {
            count += 1;
        }
        count
    } else {
        collection.count_documents(find).await.map_err(mongo::exception)?
    };
    #[expect(clippy::cast_precision_loss, reason = "a number of rows")]
    Ok(am_value::json5::number_value(count as f64))
}

/// Whether a condition holds an operator MongoDB takes in a query and in no stage of an aggregation, which a count and the
/// different values of a column are asked with : `$where`, and the ones which order the rows by a place.
fn is_for_a_query_alone(find: &Document) -> bool {
    fn holds(value: &Bson) -> bool {
        match value {
            Bson::Document(parts) => is_for_a_query_alone(parts),
            Bson::Array(items) => items.iter().any(holds),
            _ => false,
        }
    }
    find.iter().any(|(key, value)| match key.as_str() {
        "$where" | "$near" | "$nearSphere" => true,
        "$expr" | "$jsonSchema" | "$comment" | "$text" => false,
        _ => holds(value),
    })
}

/// A condition as a stage of an aggregation takes it : one which is for a query alone ([`is_for_a_query_alone`]) is asked first,
/// and the rows it finds are named.
///
/// # Errors
///
/// What MongoDB answers, and more rows than can be named.
async fn for_a_stage(collection: &Collection<Document>, find: Document) -> Outcome<Document> {
    /// So many ids are named at most : a command of MongoDB has 16 MB of room.
    const MOST: usize = 400_000;
    if !is_for_a_query_alone(&find) {
        return Ok(find);
    }
    let found = collection.find(find).projection(doc! { "_id": 1 }).limit(i64::try_from(MOST).unwrap_or(i64::MAX) + 1);
    let rows = found.await.map_err(mongo::exception)?.try_collect::<Vec<Document>>().await.map_err(mongo::exception)?;
    if rows.len() > MOST {
        return Err(Thrown::bad_request(format!(
            "$where, $near and $nearSphere find more than {MOST} rows here : ask for fewer of them, with a $maxDistance or one more condition."
        )));
    }
    let ids: Vec<Bson> = rows.into_iter().filter_map(|mut row| row.remove("_id")).collect();
    Ok(doc! { "_id": { "$in": ids } })
}

/// The different values of columns (`MongodbOps.distinct`) : one object per combination, sorted by the columns,
/// each in its order (`asc`, `desc`, ... one per column, ascending when not given).
async fn distinct_rows(
    app: &App,
    am: &mut AmData,
    find: Document,
    fields: &[String],
    order: Option<&str>,
) -> Outcome<Vec<Bson>> {
    let orders: Vec<i32> = order
        .filter(|order| !order.is_empty())
        .map(|order| {
            order
                .split(',')
                .map(|item| match item.trim().to_lowercase().as_str() {
                    "-1" | "desc" | "0" | "dsc" | "false" => -1,
                    _ => 1,
                })
                .collect()
        })
        .unwrap_or_default();
    let mut group = Document::new();
    let mut sort = Document::new();
    for (index, field) in fields.iter().enumerate() {
        group.insert(field.clone(), format!("${field}"));
        sort.insert(format!("_id.{field}"), orders.get(index).copied().unwrap_or(1));
    }
    let mut find = find;
    mongo::as_the_driver_sends(&mut find);
    let collection = collection_of(app, am).await?;
    let started = now_millis();
    let rows = async {
        let find = for_a_stage(&collection, find).await?;
        let pipeline = vec![doc! { "$match": find }, doc! { "$group": { "_id": group } }, doc! { "$sort": sort }];
        let cursor = collection.aggregate(pipeline).allow_disk_use(true).await.map_err(mongo::exception)?;
        cursor.try_collect::<Vec<Document>>().await.map_err(mongo::exception)
    }
    .await;
    am.common.db_query_execution_time_ms = now_millis() - started;

    let values: Vec<Bson> = rows?.into_iter().map(|mut row| row.remove("_id").unwrap_or(Bson::Undefined)).collect();
    // A collection without the columns gives one combination of nothing : that is no value.
    if let [only] = values.as_slice() {
        if is_empty(only) {
            return Ok(Vec::new());
        }
        let all_null =
            fields.iter().all(|field| matches!(only.as_document().and_then(|only| only.get(field)), Some(Bson::Null)));
        if all_null {
            return Ok(Vec::new());
        }
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    #[test]
    fn a_sort_order_is_an_object() {
        assert_eq!(sort_of(Some(&bson!("-age, name"))), doc! { "age": -1, "name": 1 });
        assert_eq!(sort_of(Some(&bson!({ "age": -1 }))), doc! { "age": -1 });
        assert_eq!(sort_of(Some(&Bson::Undefined)), doc! {});
        assert_eq!(sort_of(None), doc! {});
    }

    /// A request for the rows of a table of a kind of database.
    fn of(kind: &str, engine: Arc<dyn crate::engine::Engine>) -> AmData {
        AmData {
            common: crate::request::Common::of_account(Arc::new(Document::new())),
            kind: crate::consts::InstanceApi { kind: InstanceApiKind::Query, schema: false },
            schema: None,
            instance: Arc::new(doc! { "name": "shop", "type": kind }),
            engine,
            deep_errors: Vec::new(),
            to_caller: true,
            to_code: false,
            rendered: None,
            fills: Fills::default(),
        }
    }

    #[test]
    fn the_rows_of_documents_are_counted_while_they_are_read() {
        let documents = of("MONGO_DB", Arc::new(crate::engine::mongo::MongoDb::default()));
        let counted = |query: Document| counted_at_once(&documents, &query);
        assert_eq!(counted(doc! { "find": { "a": 1 }, "getTotalCount": true }), Some(doc! { "a": 1 }));
        assert_eq!(counted(doc! { "getTotalCount": true }), Some(doc! {}));
        assert_eq!(counted(doc! { "find": { "a": 1 } }), None);
        assert_eq!(counted(doc! { "find": { "a": 1 }, "getTotalCount": false }), None);
        // The statements of SQL are counted once the rows are read : the count reads the query they prepared.
        let sql = of("MYSQL_DB", Arc::new(crate::engine::mysql::MySql::for_mysql(std::time::Duration::from_secs(60))));
        assert_eq!(counted_at_once(&sql, &doc! { "find": { "a": 1 }, "getTotalCount": true }), None);
    }

    #[test]
    fn columns_are_named_separated_by_commas() {
        assert_eq!(fields_of("a, b ,,c"), ["a", "b", "c"]);
        assert!(fields_of(" , ").is_empty());
    }
}
