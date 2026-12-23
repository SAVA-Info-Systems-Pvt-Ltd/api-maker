//! The twelve routes every model of the admin panel has (`MongooseModelUtils`), and what a model adds before and
//! after them (`MongooseHooksUtils.executeHooks`).
//!
//! A route runs the steps of its model which come before it (`pre`) : the first one which answers ends the request
//! with that answer. Then the work itself, with what mongoose does to the documents, the updates and the filters
//! (`am-models`). Then the steps which come after it (`post`), which can change the answer or give another one.
//! An error anywhere is the answer (`getErrorResponse(getErrorsArray(e))`).
//!
//! The same steps run for a request and for the calls API Maker makes itself (the defaults of a new account, a
//! pull from git, a save of an item of the local client) : those say so in [`Origin`].

use std::sync::Arc;

use am_internal_db::options::ReturnDocument;
use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use super::models::{Model, Spec};
use super::reach::{self, Reach};
use super::{refused_by_database, with_models};
use crate::app::App;
use crate::error::Thrown;
use crate::response::{self, Envelope, Failed, Slot};

/// What a route of a model does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// `GET /` : the documents a query of the URL finds.
    All,
    /// `GET /:id`
    ById,
    /// `POST /`
    Create,
    /// `PUT /:id` : some values of a document.
    Change,
    /// `PUT /:id/replace` : a document, whole.
    Replace,
    /// `POST /query`
    Query,
    /// `POST /aggregate`
    Aggregate,
    /// `POST /count`
    Count,
    /// `GET /distinct/:field/:order`
    Distinct,
    /// `POST /distinct/:field/:order`
    DistinctOf,
    /// `DELETE /:id`
    Remove,
    /// `POST /query/delete`
    RemoveMany,
}

impl Operation {
    /// The methods a hook is registered for (`EMongooseHookMethods`).
    #[must_use]
    pub fn hook_name(self) -> &'static str {
        match self {
            Self::All => "GET_ALL",
            Self::ById => "GET_BY_ID",
            Self::Create => "POST",
            Self::Change => "PUT",
            Self::Replace => "PUT_REPLACE",
            Self::Query => "QUERY",
            Self::Aggregate => "AGGREGATE",
            Self::Count => "COUNT",
            Self::Distinct => "DISTINCT",
            Self::DistinctOf => "DISTINCT_POST",
            Self::Remove => "DELETE",
            Self::RemoveMany => "DELETE_ALL",
        }
    }

    /// Whether it is one of the writes which save a document (`POST`, `PUT`, `PUT_REPLACE`).
    #[must_use]
    pub fn saves(self) -> bool {
        matches!(self, Self::Create | Self::Change | Self::Replace)
    }
}

/// Who calls a route.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Origin {
    /// A request of the admin panel or of a client with the token of the process.
    #[default]
    Request,
    /// API Maker itself (the defaults of a new account, the first start, an operation of the root user).
    Internal,
    /// A pull of a branch of git (`isComingFromGitPull`).
    GitPull,
    /// A save of an item of the local client (`isComingFromLocalClient`).
    LocalClient,
}

/// A call of a route of a model, and what its steps note on the way (`req` of the Node.js backend).
#[derive(Debug, Clone)]
pub struct Call {
    /// The model.
    pub model: Model,
    /// What is asked of it.
    pub operation: Operation,
    /// `:id` of the URL : an id, or `guid:user`, until the steps turn it into the id of the document.
    pub id: Option<String>,
    /// `:field` of the distinct routes.
    pub field: Option<String>,
    /// `:order` of the distinct routes.
    pub order: Option<String>,
    /// The query string, parsed.
    pub query: Document,
    /// The body.
    pub body: Bson,
    /// The headers of the request, names in lower case.
    pub headers: Document,
    /// What the token of the panel says of who calls (`$$$$_User`) : `None` for the token of the process and for
    /// the calls API Maker makes.
    pub person: Option<Document>,
    /// The document as it was before the request, read by the steps (`__oldData`).
    pub old: Option<Document>,
    /// Who calls.
    pub origin: Origin,
    /// A save of the file of the admin user of a git branch (`isUserFileOfGit`) : its settings replace the stored
    /// ones as a whole.
    pub user_file_of_git: bool,
    /// What the steps before the route found worth telling, answered next to the data when the route succeeds
    /// (`body.warnings` of the schemas).
    pub warnings: Vec<Document>,
    /// The request came inside the encrypted channel of the admin panel : its secret fields (a password, the code of
    /// a secret) come plain and go back plain, where other callers encrypt them with `passCommunication`
    /// ([`crate::request::ApiRequest::secure`]).
    pub secure: bool,
    /// Whose documents the call reaches : the account of the person of a request, found when the route runs
    /// ([`run`]); every account for the others.
    pub reach: Reach,
    /// The secrets a save of a new default secret took the default from before it wrote : they get it back when
    /// the save fails, so the account keeps a default.
    pub took_default_from: Vec<Bson>,
    /// The call is only checked ([`check`]) : its steps before the route write nothing and tell nobody.
    pub checking: bool,
}

impl Call {
    /// A call of a route.
    #[must_use]
    pub fn new(model: Model, operation: Operation) -> Self {
        Self {
            model,
            operation,
            id: None,
            field: None,
            order: None,
            query: Document::new(),
            body: Bson::Undefined,
            headers: Document::new(),
            person: None,
            old: None,
            origin: Origin::Request,
            user_file_of_git: false,
            warnings: Vec::new(),
            secure: false,
            reach: Reach::Everything,
            took_default_from: Vec::new(),
            checking: false,
        }
    }

    /// A call API Maker makes itself, with a body.
    #[must_use]
    pub fn internal(model: Model, operation: Operation, body: Bson) -> Self {
        Self { body, origin: Origin::Internal, ..Self::new(model, operation) }
    }

    /// The model's facts.
    #[must_use]
    pub fn spec(&self) -> &'static Spec {
        self.model.spec()
    }

    /// The body as an object, when it is one.
    #[must_use]
    pub fn body_document(&self) -> Option<&Document> {
        self.body.as_document()
    }

    /// The body as an object to change, made one when it is something else.
    pub fn body_document_mut(&mut self) -> Option<&mut Document> {
        self.body.as_document_mut()
    }

    /// A value of the query string as text.
    #[must_use]
    pub fn query_text(&self, name: &str) -> Option<String> {
        self.query.get(name).map(to_text)
    }
}

/// What a step decides.
pub type Hooked = Result<Option<Envelope>, Thrown>;

/// Runs a route of a model : its steps before, the work, its steps after. Never fails : the errors are the answer.
#[am_boxed::boxed]
pub async fn run(app: &Arc<App>, call: &mut Call) -> Envelope {
    // A change can not set the id, and a replacement keeps no time of a change of its own : both are taken out of
    // the body before the steps see it (`put`, `putReplace`).
    let replaces = call.operation == Operation::Replace;
    if matches!(call.operation, Operation::Change | Operation::Replace)
        && let Some(body) = call.body_document_mut()
    {
        body.remove("_id");
        if replaces {
            body.remove("updatedAt");
        }
    }
    // A person of the panel reaches the documents of its own account : what the call names is checked before any
    // step reads it, and what the route sends to the database is kept to them ([`reach`]).
    if call.origin == Origin::Request {
        match Reach::of_person(app, call.person.as_ref()).await {
            Ok(reach) => call.reach = reach,
            Err(thrown) => return failed(thrown),
        }
        if let Err(thrown) = reach::admit(app, call).await {
            return failed(thrown);
        }
    }
    match super::hooks::pre(app, call).await {
        Ok(Some(answer)) => {
            super::hooks::failed(app, call).await;
            return answer;
        }
        Ok(None) => {}
        Err(thrown) => {
            super::hooks::failed(app, call).await;
            return failed(thrown);
        }
    }
    let data = match work(app, call).await {
        Ok(data) => data,
        Err(thrown) => {
            super::hooks::failed(app, call).await;
            return failed(thrown);
        }
    };
    let mut envelope = success(data);
    match super::hooks::post(app, call, &mut envelope).await {
        Ok(Some(answer)) => answer,
        Ok(None) => envelope,
        Err(thrown) => failed(thrown),
    }
}

/// What a save would be refused for, without saving : whose documents the call reaches, the steps of its model which
/// come before the route, and what mongoose says of the document.
///
/// # Errors
///
/// What the save would answer.
pub(crate) async fn check(app: &Arc<App>, call: &mut Call) -> Result<(), Thrown> {
    call.checking = true;
    if call.operation == Operation::Change
        && let Some(body) = call.body_document_mut()
    {
        body.remove("_id");
    }
    if call.origin == Origin::Request {
        call.reach = Reach::of_person(app, call.person.as_ref()).await?;
        reach::admit(app, call).await?;
    }
    if let Some(answer) = super::hooks::pre(app, call).await? {
        let errors = answer.get_array("errors").cloned().unwrap_or_default();
        if !errors.is_empty() {
            return Err(Thrown::Errors(errors.into_iter().filter_map(|error| error.as_document().cloned()).collect()));
        }
    }
    match call.operation {
        Operation::Create => new_document(call.model, &call.body).map(drop),
        Operation::Change => {
            let mongoose = mongoose_model(call.model)?;
            let body = call.body_document().cloned().unwrap_or_default();
            with_models(|context| am_models::update(&mongoose, &body, context))
                .map(drop)
                .map_err(|error| cast_error(&error))
        }
        _ => Ok(()),
    }
}

/// The answer of a route which worked (`getSuccessObject(data)`).
#[must_use]
pub fn success(data: Bson) -> Envelope {
    response::success(Slot::Value(data), Slot::Absent, &[], &Document::new(), &[])
}

/// The answer for errors (`getErrorResponse`) : `data`, `logs` and `warnings` written as `null`.
#[must_use]
pub fn failed(thrown: Thrown) -> Envelope {
    match thrown {
        Thrown::Errors(errors) => response::failure(errors, Failed::EARLY),
        Thrown::Exception(exception) => {
            let mut error = doc! { "message": exception.message.clone() };
            if let Some(stack) = exception.stack {
                error.insert("stack", stack);
            }
            response::failure(vec![error], Failed::EARLY)
        }
        Thrown::NotDone(what) => response::failure(vec![doc! { "message": what }], Failed::EARLY),
    }
}

/// An answer of errors with a status : one error, its message and its code.
#[must_use]
pub fn refusal(code: i32, message: &str) -> Envelope {
    response::failure(vec![doc! { "message": message, "code": code }], Failed::EARLY)
}

/// Whether an answer worked and has data (`returnValue.success && returnValue.data`).
#[must_use]
pub fn has_data(envelope: &Envelope) -> bool {
    envelope.get_bool("success").unwrap_or(false) && envelope.get("data").is_some_and(is_truthy)
}

/// The collection of a model, in the database it is kept in.
#[am_boxed::boxed]
pub(crate) async fn documents(app: &App, model: Model) -> am_internal_db::Collection<Document> {
    let spec = model.spec();
    if spec.in_logs_database
        && let Some(database) = app.logs.database(app).await
    {
        return database.collection(spec.collection);
    }
    app.meta.database().collection(spec.collection)
}

/// Tells every process that a model was written : what they keep of it is read again.
pub(crate) async fn written(app: &App, model: Model) {
    super::written(app, model.spec().collection).await;
}

fn database_error(error: &am_internal_db::Error) -> Thrown {
    Thrown::Errors(vec![refused_by_database(error)])
}

/// The work of the route itself.
async fn work(app: &Arc<App>, call: &mut Call) -> Result<Bson, Thrown> {
    match call.operation {
        Operation::ById => by_id(app, call).await,
        Operation::All => all(app, call).await,
        Operation::Query => query(app, call).await,
        Operation::Create => create(app, call).await,
        Operation::Change => change(app, call).await,
        Operation::Replace => replace(app, call).await,
        Operation::Remove => remove(app, call).await,
        Operation::RemoveMany => remove_many(app, call).await,
        Operation::Aggregate => aggregate(app, call).await,
        Operation::Count => count(app, call).await,
        Operation::Distinct | Operation::DistinctOf => distinct(app, call).await,
    }
}

/// The mongoose model of a model.
fn mongoose_model(model: Model) -> Result<Arc<am_models::Model>, Thrown> {
    am_models::model(model.spec().collection)
        .ok_or_else(|| Thrown::exception(format!("The model of '{}' is not known.", model.spec().collection)))
}

/// A filter as mongoose casts it for the model (`Query.cast`).
pub(crate) fn cast_filter(model: Model, filter: &Document) -> Result<Document, Thrown> {
    let mut cast = match am_models::model(model.spec().collection) {
        None => filter.clone(),
        Some(mongoose) => match with_models(|context| am_models::filter(&mongoose, filter, context)) {
            Ok(cast) => cast,
            Err(am_models::Refused::Error(error)) => return Err(cast_error(&error)),
            // What the cast does not know (`$where`, `$expr`…) goes to the database as it was sent.
            Err(am_models::Refused::NotModelled(_)) => filter.clone(),
        },
    };
    // A condition on `undefined` stays one : the driver of Node.js sends it as `null` (a filter `{ user:
    // undefined }` finds the documents without a user, not every document).
    crate::engine::mongo::as_the_driver_sends(&mut cast);
    Ok(cast)
}

/// An error of mongoose as the answer tells it (`getErrorsArray`) : the problems of a document one by one, a cast
/// error as the JSON of the `CastError` of mongoose.
pub(crate) fn cast_error(error: &am_models::Error) -> Thrown {
    match error {
        am_models::Error::Validation(errors) => {
            Thrown::Errors(errors.answer().into_iter().filter_map(|error| error.as_document().cloned()).collect())
        }
        am_models::Error::Cast(cast) => Thrown::Errors(vec![cast.json()]),
        am_models::Error::Other { name, message } => {
            Thrown::Errors(vec![doc! { "stack": [format!("{name}: {message}")], "message": message.clone() }])
        }
    }
}

/// The filter of one document by the id of the URL, cast as mongoose casts `{ _id: id }` : an id which is no id
/// is a cast error, no id (a `guid:user` which names nothing) finds nothing.
fn by_id_filter(model: Model, id: Option<&str>) -> Result<Document, Thrown> {
    match id {
        Some(id) => cast_filter(model, &doc! { "_id": id }),
        None => Ok(doc! { "_id": Bson::Null }),
    }
}

/// The projection of a `select` as mongoose takes it : names separated by spaces (`-name` leaves one out), an
/// object, or a list of names.
pub(crate) fn projection_of(select: Option<&Bson>) -> Option<Document> {
    let mut projection = Document::new();
    match select? {
        Bson::String(names) => {
            for name in names.split_whitespace() {
                if let Some(left_out) = name.strip_prefix('-') {
                    projection.insert(left_out, 0);
                } else if let Some(forced) = name.strip_prefix('+') {
                    projection.insert(forced, 1);
                } else {
                    projection.insert(name, 1);
                }
            }
        }
        Bson::Document(given) => {
            for (name, value) in given {
                let value = match value {
                    Bson::String(text) if text.starts_with('-') || text == "0" => Bson::Int32(0),
                    Bson::String(_) => Bson::Int32(1),
                    Bson::Boolean(flag) => Bson::Int32(i32::from(*flag)),
                    other => other.clone(),
                };
                projection.insert(name.clone(), value);
            }
        }
        Bson::Array(names) => {
            for name in names.iter().map(to_text) {
                projection.insert(name, 1);
            }
        }
        _ => return None,
    }
    (!projection.is_empty()).then_some(projection)
}

/// A sort order as mongoose takes it : `a -b`, or an object whose values are `1`, `-1`, `asc`, `desc`…
pub(crate) fn sort_of(sort: Option<&Bson>) -> Option<Document> {
    let mut order = Document::new();
    match sort? {
        Bson::String(names) => {
            for name in names.split_whitespace() {
                match name.strip_prefix('-') {
                    Some(name) => order.insert(name, -1),
                    None => order.insert(name, 1),
                };
            }
        }
        Bson::Document(given) => {
            for (name, value) in given {
                let direction = match value {
                    Bson::String(text) => match text.to_lowercase().as_str() {
                        "desc" | "descending" | "-1" => Bson::Int32(-1),
                        _ => Bson::Int32(1),
                    },
                    Bson::Document(meta) => Bson::Document(meta.clone()),
                    other if am_value::js::value::to_number(other) < 0.0 => Bson::Int32(-1),
                    _ => Bson::Int32(1),
                };
                order.insert(name.clone(), direction);
            }
        }
        _ => return None,
    }
    (!order.is_empty()).then_some(order)
}

/// Reads documents with a filter, as `MR.findModel` does : cast, projection, order, skip and limit, lean.
pub(crate) async fn find(
    app: &App,
    model: Model,
    filter: &Document,
    select: Option<&Bson>,
    sort: Option<&Bson>,
    limit: Option<i64>,
    skip: Option<u64>,
) -> Result<Vec<Document>, Thrown> {
    find_cast(app, model, cast_filter(model, filter)?, select, sort, limit, skip).await
}

/// Reads documents with a filter which is cast already.
async fn find_cast(
    app: &App,
    model: Model,
    filter: Document,
    select: Option<&Bson>,
    sort: Option<&Bson>,
    limit: Option<i64>,
    skip: Option<u64>,
) -> Result<Vec<Document>, Thrown> {
    let collection = documents(app, model).await;
    let mut finding = collection.find(filter);
    if let Some(projection) = projection_of(select) {
        finding = finding.projection(projection);
    }
    if let Some(order) = sort_of(sort) {
        finding = finding.sort(order);
    }
    if let Some(limit) = limit.filter(|limit| *limit > 0) {
        finding = finding.limit(limit);
    }
    if let Some(skip) = skip.filter(|skip| *skip > 0) {
        finding = finding.skip(skip);
    }
    let mut found: Vec<Document> = crate::db::all(finding).await.map_err(|error| database_error(&error))?;
    if !model.spec().not_cached {
        for document in &mut found {
            add_hash_fields(model, document);
        }
    }
    Ok(found)
}

/// One document by a filter, cast.
pub(crate) async fn find_one(
    app: &App,
    model: Model,
    filter: &Document,
    select: Option<&Bson>,
) -> Result<Option<Document>, Thrown> {
    find_one_cast(app, model, cast_filter(model, filter)?, select).await
}

/// One document by a filter which is cast already.
async fn find_one_cast(
    app: &App,
    model: Model,
    filter: Document,
    select: Option<&Bson>,
) -> Result<Option<Document>, Thrown> {
    let collection = documents(app, model).await;
    let mut finding = collection.find_one(filter);
    if let Some(projection) = projection_of(select) {
        finding = finding.projection(projection);
    }
    let mut found = finding.await.map_err(|error| database_error(&error))?;
    if let Some(document) = &mut found
        && !model.spec().not_cached
    {
        add_hash_fields(model, document);
    }
    Ok(found)
}

/// One document by its id, from the database itself, without what cached reads add (`findByIdDB`).
pub(crate) async fn find_by_id_in_database(app: &App, model: Model, id: &Bson) -> Result<Option<Document>, Thrown> {
    let filter = cast_filter(model, &doc! { "_id": id.clone() })?;
    let documents = documents(app, model).await;
    documents.find_one(filter).await.map_err(|error| database_error(&error))
}

/// What cached reads add to the documents of a few models (`processObjectBeforeSettingIntoCache`) : the hashes
/// the compiled code is kept under.
pub(crate) fn add_hash_fields(model: Model, document: &mut Document) {
    let user = document.get("user").map(to_text).unwrap_or_default();
    let hash = |code: Option<&Bson>| {
        crate::code::hash_code(&format!("{user}{}", code.map(js_concat).unwrap_or_else(|| "undefined".to_owned())))
    };
    let hook_lists = |holder: &mut Document| {
        for list in ["preHooks", "postHooks"] {
            if let Ok(hooks) = holder.get_array_mut(list) {
                for hook in hooks.iter_mut().filter_map(Bson::as_document_mut) {
                    let value = hash(hook.get("hookCodeJS"));
                    hook.insert("hookCodeJSHash", value);
                }
            }
        }
    };
    let versions = |holder: &mut Document| {
        if let Ok(versions) = holder.get_array_mut("versions") {
            for version in versions.iter_mut().filter_map(Bson::as_document_mut) {
                let value = hash(version.get("apiCodeStrJS"));
                version.insert("apiCodeStrJSHash", value);
                hook_lists(version);
            }
        }
    };
    match model {
        Model::CustomApis if document.get("functionCodeJS").is_some_and(is_truthy) => {
            let value = hash(document.get("functionCodeJS"));
            document.insert("functionCodeJSHash", value);
            versions(document);
        }
        Model::Schedulers if document.get("schedulerCodeJS").is_some_and(is_truthy) => {
            let value = hash(document.get("schedulerCodeJS"));
            document.insert("schedulerCodeJSHash", value);
            versions(document);
        }
        Model::InstanceApiHooks
        | Model::SystemApiHooks
        | Model::InstanceHooks
        | Model::DatabaseHooks
        | Model::CollectionHooks
            if document.get("_id").is_some_and(is_truthy) =>
        {
            hook_lists(document);
        }
        Model::AmEvents if document.get("_id").is_some_and(is_truthy) => {
            if let Ok(listeners) = document.get_array_mut("eventListeners") {
                for listener in listeners.iter_mut().filter_map(Bson::as_document_mut) {
                    let value = hash(listener.get("apiCodeStrJS"));
                    listener.insert("apiCodeStrJSHash", value);
                    if let Ok(versions) = listener.get_array_mut("versions") {
                        for version in versions.iter_mut().filter_map(Bson::as_document_mut) {
                            let value = hash(version.get("apiCodeStrJS"));
                            version.insert("apiCodeStrJSHash", value);
                        }
                    }
                }
            }
        }
        Model::WebSocketEvents if document.get("canUserConnectViaWSCodeJS").is_some_and(is_truthy) => {
            let value = hash(document.get("canUserConnectViaWSCodeJS"));
            document.insert("canUserConnectViaWSCodeJSHash", value);
            versions(document);
        }
        _ => {}
    }
}

/// A value as `userId + value` writes it in JavaScript.
fn js_concat(value: &Bson) -> String {
    match value {
        Bson::Null => "null".to_owned(),
        Bson::Undefined => "undefined".to_owned(),
        other => to_text(other),
    }
}

/// `GET /:id` (`MR.findByIdCacheOriginal` with the `select` of the query string).
async fn by_id(app: &App, call: &Call) -> Result<Bson, Thrown> {
    let filter = call.reach.within(call.model, by_id_filter(call.model, call.id.as_deref())?);
    let found = find_one_cast(app, call.model, filter, call.query.get("select")).await?;
    Ok(found.map_or(Bson::Null, Bson::Document))
}

/// `GET /` : what the query string finds (`AQPUtils.getAQPObject`, then `MR.findModel`).
async fn all(app: &App, call: &Call) -> Result<Bson, Thrown> {
    let mut query = call.query.clone();
    let context = crate::aqp::Context {
        family: None,
        #[expect(clippy::cast_precision_loss, reason = "a count of rows")]
        max_rows: crate::consts::MAX_ROWS_RETURN as f64,
    };
    let read = crate::aqp::read(&mut query, &[], context)?;
    let filter = read.get_document("find").cloned().unwrap_or_default();
    let limit = read.get("limit").map(am_value::js::value::to_number).filter(|limit| limit.is_finite());
    #[expect(clippy::cast_possible_truncation, reason = "a count of rows")]
    let limit = limit.map(|limit| limit as i64);
    let skip = read.get("skip").map(am_value::js::value::to_number).filter(|skip| skip.is_finite() && *skip > 0.0);
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a count of rows")]
    let skip = skip.map(|skip| skip as u64);
    let filter = call.reach.within(call.model, cast_filter(call.model, &filter)?);
    let found = find_cast(app, call.model, filter, read.get("select"), read.get("sort"), limit, skip).await?;
    Ok(Bson::Array(found.into_iter().map(Bson::Document).collect()))
}

/// `POST /query` : `{ find, select, sort, limit, skip }`, at most [`crate::consts::MAX_ROWS_RETURN`] documents.
async fn query(app: &App, call: &Call) -> Result<Bson, Thrown> {
    let body = call.body_document().cloned().unwrap_or_default();
    let filter = match body.get("find") {
        Some(Bson::Document(find)) => find.clone(),
        _ => Document::new(),
    };
    #[expect(clippy::cast_possible_wrap, reason = "a count of rows")]
    let most = crate::consts::MAX_ROWS_RETURN as i64;
    let asked = body.get("limit").filter(|limit| is_truthy(limit)).map(am_value::js::value::to_number);
    #[expect(clippy::cast_possible_truncation, reason = "a count of rows")]
    let limit = asked.filter(|limit| limit.is_finite()).map_or(most, |limit| (limit as i64).min(most));
    let skip = body.get("skip").filter(|skip| is_truthy(skip)).map(am_value::js::value::to_number);
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a count of rows")]
    let skip = skip.filter(|skip| skip.is_finite() && *skip > 0.0).map(|skip| skip as u64);
    let filter = call.reach.within(call.model, cast_filter(call.model, &filter)?);
    let found = find_cast(app, call.model, filter, body.get("select"), body.get("sort"), Some(limit), skip).await?;
    Ok(Bson::Array(found.into_iter().map(Bson::Document).collect()))
}

/// A new document as mongoose makes it, or the problems it has.
pub(crate) fn new_document(model: Model, given: &Bson) -> Result<Document, Thrown> {
    let mongoose = mongoose_model(model)?;
    with_models(|context| am_models::create(&mongoose, given, context)).map_err(|error| cast_error(&error))
}

/// `POST /` : one document, or a list of them (`MR.createModel`). The answer is the JSON of what was stored.
async fn create(app: &App, call: &Call) -> Result<Bson, Thrown> {
    let mongoose = mongoose_model(call.model)?;
    let given: Vec<Bson> = match &call.body {
        Bson::Array(items) => items.clone(),
        other => vec![other.clone()],
    };
    let collection = documents(app, call.model).await;
    let mut created = Vec::with_capacity(given.len());
    for item in &given {
        let stored = new_document(call.model, item)?;
        if let Err(error) = collection.insert_one(&stored).await {
            if !created.is_empty() {
                written(app, call.model).await;
            }
            return Err(database_error(&error));
        }
        created.push(Bson::Document(am_models::json_of(&mongoose, &stored)));
    }
    written(app, call.model).await;
    Ok(if call.body.as_array().is_some() {
        Bson::Array(created)
    } else {
        created.into_iter().next().unwrap_or(Bson::Null)
    })
}

/// `PUT /:id` : `findOneAndUpdate({ _id }, { $set: body }, { returnDocument: 'after' })` with the `select` of the
/// query string. An update which sets nothing is a read.
async fn change(app: &App, call: &mut Call) -> Result<Bson, Thrown> {
    let mongoose = mongoose_model(call.model)?;
    let body = call.body_document().cloned().unwrap_or_default();
    let filter = call.reach.within(call.model, by_id_filter(call.model, call.id.as_deref())?);
    let update =
        with_models(|context| am_models::update(&mongoose, &body, context)).map_err(|error| cast_error(&error))?;
    let collection = documents(app, call.model).await;
    let projection = projection_of(call.query.get("select"));
    if update.is_empty() {
        let mut finding = collection.find_one(filter);
        if let Some(projection) = projection {
            finding = finding.projection(projection);
        }
        let found = finding.await.map_err(|error| database_error(&error))?;
        return Ok(found.map_or(Bson::Null, Bson::Document));
    }
    let mut updating = collection.find_one_and_update(filter, update).return_document(ReturnDocument::After);
    if let Some(projection) = projection {
        updating = updating.projection(projection);
    }
    let changed = updating.await.map_err(|error| database_error(&error))?;
    written(app, call.model).await;
    Ok(changed.map_or(Bson::Null, Bson::Document))
}

/// `PUT /:id/replace` : `replaceOne` with the document as mongoose makes it; the answer is what the database
/// says of the replacement.
async fn replace(app: &App, call: &mut Call) -> Result<Bson, Thrown> {
    let mongoose = mongoose_model(call.model)?;
    let body = call.body_document().cloned().unwrap_or_default();
    let filter = call.reach.within(call.model, by_id_filter(call.model, call.id.as_deref())?);
    let replacement = with_models(|context| am_models::replacement(&mongoose, &body, context));
    let documents = documents(app, call.model).await;
    let replaced = documents.replace_one(filter, replacement).await.map_err(|error| database_error(&error))?;
    written(app, call.model).await;
    let count = |count: u64| Bson::Int64(i64::try_from(count).unwrap_or(i64::MAX));
    Ok(Bson::Document(doc! {
        "acknowledged": true,
        "modifiedCount": count(replaced.modified_count),
        "upsertedId": replaced.upserted_id.clone().unwrap_or(Bson::Null),
        "upsertedCount": i32::from(replaced.upserted_id.is_some()),
        "matchedCount": count(replaced.matched_count),
    }))
}

/// `DELETE /:id` : `findOneAndDelete` with the `select` of the query string as its projection. The states the
/// page of API testing kept for the document go with it.
async fn remove(app: &Arc<App>, call: &Call) -> Result<Bson, Thrown> {
    // `getIdWithType` : an id when the text is one, else the text; no id at all is refused.
    let Some(id) = call.id.clone().filter(|id| !id.is_empty()) else {
        return Err(Thrown::Errors(vec![
            doc! { "code": crate::consts::status::BAD_REQUEST, "message": "Please provide id param value" },
        ]));
    };
    let key = ObjectId::parse_str(&id).map_or(Bson::String(id), Bson::ObjectId);
    let mut query = call.query.clone();
    let context = crate::aqp::Context {
        family: None,
        #[expect(clippy::cast_precision_loss, reason = "a count of rows")]
        max_rows: crate::consts::MAX_ROWS_RETURN as f64,
    };
    let select = crate::aqp::read(&mut query, &[], context)?.get("select").cloned();
    let filter = call.reach.within(call.model, cast_filter(call.model, &doc! { "_id": key })?);
    let collection = documents(app, call.model).await;
    let mut deleting = collection.find_one_and_delete(filter);
    if let Some(projection) = projection_of(select.as_ref()) {
        deleting = deleting.projection(projection);
    }
    let removed = deleting.await.map_err(|error| database_error(&error))?;
    written(app, call.model).await;
    // A pull takes every item away and saves the ones of its branch, most of them the items they were : the states
    // of the API testing page recorded against an item (each person's own ones too, which no repository has) go
    // only for the items the branch really has no more, once the pull knows which ([`crate::git::read`]).
    if call.origin != Origin::GitPull {
        let named = call.old.clone().or_else(|| removed.clone());
        super::hooks::testing_states::remove_states_of_deleted_item(app, call.model, named.as_ref()).await;
    }
    Ok(removed.map_or(Bson::Null, Bson::Document))
}

/// `POST /query/delete` : `deleteMany` with the body as the filter, which has to say something.
async fn remove_many(app: &App, call: &Call) -> Result<Bson, Thrown> {
    let filter = call.body_document().cloned().unwrap_or_default();
    let filter = call.reach.within(call.model, cast_filter(call.model, &filter)?);
    let documents = documents(app, call.model).await;
    let removed = documents.delete_many(filter).await.map_err(|error| database_error(&error))?;
    written(app, call.model).await;
    Ok(Bson::Document(doc! {
        "acknowledged": true,
        "deletedCount": i64::try_from(removed.deleted_count).unwrap_or(i64::MAX),
    }))
}

/// Whether a body asks nothing (`SGeneralUtils.isEmpty`).
#[must_use]
pub fn is_empty_body(body: &Bson) -> bool {
    match body {
        Bson::Null | Bson::Undefined => true,
        Bson::Document(document) => document.is_empty(),
        Bson::Array(items) => items.is_empty(),
        Bson::String(text) => text.is_empty(),
        _ => false,
    }
}

/// The error of a delete by query without a query.
#[must_use]
pub fn no_query_to_delete(body: &Bson) -> Envelope {
    let value = match body {
        Bson::Undefined => Bson::Null,
        other => other.clone(),
    };
    response::failure(
        vec![
            doc! { "message": "Please pass query to select documents.", "field": Bson::Null, "type": Bson::Null, "value": value },
        ],
        Failed::EARLY,
    )
}

/// Texts which are ids made ids, in every object and list of a pipeline (`assignNormalIdToObjectId`).
fn ids_in(value: &mut Bson) {
    match value {
        Bson::Document(document) => {
            for (_, inner) in document.iter_mut() {
                ids_in(inner);
            }
        }
        Bson::Array(items) => items.iter_mut().for_each(ids_in),
        Bson::String(text) if text.len() == 24 => {
            if let Ok(id) = ObjectId::parse_str(text.as_str()) {
                *value = Bson::ObjectId(id);
            }
        }
        _ => {}
    }
}

/// The names of a filter which end with `-o`, `-r` or `-d` give their value as an id, a regular expression or a
/// date, under the name without the end (`convertObjectPropertiesForFind`).
pub(crate) fn suffixed_values(value: &mut Bson) {
    let Bson::Document(document) = value else {
        if let Bson::Array(items) = value {
            items
                .iter_mut()
                .filter(|item| matches!(item, Bson::Document(_) | Bson::Array(_)))
                .for_each(suffixed_values);
        }
        return;
    };
    let keys: Vec<String> = document.keys().cloned().collect();
    for key in keys {
        let Some(inner) = document.get_mut(&key) else { continue };
        match inner {
            Bson::Document(_) | Bson::Array(_) => suffixed_values(inner),
            Bson::String(text) => {
                let Some(dash) = key.rfind('-') else { continue };
                let plain = key[..dash].to_owned();
                let replacement = if key.ends_with("-o") {
                    ObjectId::parse_str(text.as_str()).ok().map(Bson::ObjectId)
                } else if key.ends_with("-r") {
                    let pattern = text.clone();
                    let last = pattern.rfind('/').filter(|last| *last > 0 && pattern.starts_with('/'));
                    last.map(|last| am_value::js::value::regex(&pattern[1..last], &pattern[last + 1..]))
                } else if key.ends_with("-d") {
                    am_value::moment::parse_iso(&Bson::String(text.clone()))
                        .map(|millis| Bson::DateTime(bson::DateTime::from_millis(millis)))
                } else {
                    None
                };
                if let Some(replacement) = replacement {
                    document.remove(&key);
                    document.insert(plain, replacement);
                }
            }
            _ => {}
        }
    }
}

/// The stages of a pipeline which write : into another collection, or over the one they read.
const WRITING_STAGES: [&str; 2] = ["$out", "$merge"];
/// The stages of a pipeline which read another collection than the one of the model of the route.
const REACHING_STAGES: [&str; 3] = ["$lookup", "$graphLookup", "$unionWith"];

/// The first of `names` which is a key anywhere in a pipeline : a stage of it, or a stage of a pipeline inside a
/// stage (`$facet`, `$lookup`, `$unionWith`). No field of a document has such a name.
fn stage_named<'a>(pipeline: &Bson, names: &[&'a str]) -> Option<&'a str> {
    match pipeline {
        Bson::Document(stage) => stage.iter().find_map(|(key, inner)| {
            names.iter().copied().find(|name| *name == key).or_else(|| stage_named(inner, names))
        }),
        Bson::Array(stages) => stages.iter().find_map(|stage| stage_named(stage, names)),
        _ => None,
    }
}

/// Refuses a pipeline which leaves the collection of its route. The route reads : a pipeline which writes (`$out`,
/// `$merge`) is refused for everybody, it would write past every step and every cache. A pipeline which reads
/// another collection (`$lookup`, `$graphLookup`, `$unionWith`) reaches what no route gives a person, the settings
/// of the root user first : only who reaches every account sends one ([`Reach::Everything`] : the root user as it
/// is kept today, and the token the process was started with).
fn refuse_leaving(call: &Call) -> Result<(), Thrown> {
    if call.origin != Origin::Request {
        return Ok(());
    }
    if let Some(stage) = stage_named(&call.body, &WRITING_STAGES) {
        return Err(Thrown::bad_request(format!("The stage '{stage}' writes : a pipeline of this route only reads.")));
    }
    if call.reach != Reach::Everything
        && let Some(stage) = stage_named(&call.body, &REACHING_STAGES)
    {
        return Err(Thrown::forbidden(format!(
            "The stage '{stage}' reads another collection : only the root user can use it."
        )));
    }
    Ok(())
}

/// `POST /aggregate` : a pipeline; texts which are ids become ids, and the `$match` stages take the names with
/// endings (`-o`, `-r`, `-d`). A pipeline stays in the collection of its model ([`refuse_leaving`]), and starts with
/// the documents the caller reaches.
async fn aggregate(app: &App, call: &mut Call) -> Result<Bson, Thrown> {
    refuse_leaving(call)?;
    ids_in(&mut call.body);
    let Bson::Array(stages) = &call.body else { return Ok(Bson::Null) };
    let mut pipeline: Vec<Document> = Vec::with_capacity(stages.len());
    for stage in stages {
        let Bson::Document(stage) = stage else { continue };
        let mut stage = stage.clone();
        if let Some(matched) = stage.get_mut("$match") {
            suffixed_values(matched);
        }
        pipeline.push(stage);
    }
    call.reach.first_stage(call.model, &mut pipeline);
    run_pipeline(app, call.model, pipeline).await
}

/// Runs a pipeline on the collection of a model, with disk use allowed.
pub(crate) async fn run_pipeline(app: &App, model: Model, pipeline: Vec<Document>) -> Result<Bson, Thrown> {
    let documents = documents(app, model).await;
    let found: Vec<Document> = crate::db::all(documents.aggregate(pipeline).allow_disk_use(true))
        .await
        .map_err(|error| database_error(&error))?;
    Ok(Bson::Array(found.into_iter().map(Bson::Document).collect()))
}

/// `POST /count` : how many documents the body finds.
async fn count(app: &App, call: &Call) -> Result<Bson, Thrown> {
    let mut filter = call.body.clone();
    suffixed_values(&mut filter);
    let filter = filter.as_document().cloned().unwrap_or_default();
    let filter = call.reach.within(call.model, cast_filter(call.model, &filter)?);
    let documents = documents(app, call.model).await;
    let counted = documents.count_documents(filter).await.map_err(|error| database_error(&error))?;
    Ok(Bson::Int64(i64::try_from(counted).unwrap_or(i64::MAX)))
}

/// `GET` and `POST /distinct/:field/:order` : the values of a field, lists unwound, in order; the body of the
/// `POST` is a `$match` first.
async fn distinct(app: &App, call: &Call) -> Result<Bson, Thrown> {
    let field = call.field.clone().unwrap_or_default();
    let ascending = call.order.as_deref().unwrap_or_default().to_uppercase().starts_with("ASC");
    let mut pipeline: Vec<Document> = Vec::new();
    if call.operation == Operation::DistinctOf {
        let matched = match &call.body {
            Bson::Document(body) => body.clone(),
            _ => Document::new(),
        };
        pipeline.push(doc! { "$match": matched });
    }
    pipeline.push(doc! { "$unwind": format!("${field}") });
    pipeline.push(doc! { "$group": { "_id": format!("${field}") } });
    pipeline.push(doc! { "$sort": { "_id": if ascending { 1 } else { -1 } } });
    call.reach.first_stage(call.model, &mut pipeline);
    let Bson::Array(found) = run_pipeline(app, call.model, pipeline).await? else { return Ok(Bson::Array(Vec::new())) };
    Ok(Bson::Array(
        found
            .into_iter()
            .map(|group| group.as_document().and_then(|group| group.get("_id")).cloned().unwrap_or(Bson::Null))
            .collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selections_and_orders_are_read_as_mongoose_reads_them() {
        assert_eq!(
            projection_of(Some(&Bson::String("name -password +secret".to_owned()))),
            Some(doc! { "name": 1, "password": 0, "secret": 1 })
        );
        assert_eq!(
            projection_of(Some(&Bson::String("name,apiId".to_owned()))),
            Some(doc! { "name,apiId": 1 }),
            "one unknown name"
        );
        assert_eq!(projection_of(Some(&Bson::String(String::new()))), None);
        assert_eq!(sort_of(Some(&Bson::String("a -b".to_owned()))), Some(doc! { "a": 1, "b": -1 }));
        assert_eq!(
            sort_of(Some(&Bson::Document(doc! { "a": "desc", "b": 1, "c": -1 }))),
            Some(doc! { "a": -1, "b": 1, "c": -1 })
        );
    }

    #[test]
    fn names_with_endings_give_typed_values() {
        let mut filter = Bson::Document(
            doc! { "user-o": "507f1f77bcf86cd799439011", "name-r": "/^a/i", "$or": [{ "x-o": "nope" }] },
        );
        suffixed_values(&mut filter);
        let filter = filter.as_document().expect("an object");
        assert!(matches!(filter.get("user"), Some(Bson::ObjectId(_))));
        assert!(
            matches!(filter.get("name"), Some(Bson::RegularExpression(regex)) if regex.pattern.as_str() == "^a" && regex.options.as_str() == "i")
        );
        assert_eq!(
            filter.get_array("$or").expect("a list")[0],
            Bson::Document(doc! { "x-o": "nope" }),
            "no id : left as it is"
        );
    }

    #[test]
    fn ids_in_a_pipeline_become_ids() {
        let mut pipeline = Bson::Array(vec![Bson::Document(
            doc! { "$match": { "user": "507f1f77bcf86cd799439011", "$or": [{ "a": "507f1f77bcf86cd799439012" }], "name": "x" } },
        )]);
        ids_in(&mut pipeline);
        let stage = pipeline.as_array().expect("a list")[0]
            .as_document()
            .expect("a stage")
            .get_document("$match")
            .expect("a match");
        assert!(matches!(stage.get("user"), Some(Bson::ObjectId(_))));
        assert!(matches!(
            stage.get_array("$or").expect("a list")[0].as_document().expect("x").get("a"),
            Some(Bson::ObjectId(_))
        ));
        assert_eq!(stage.get_str("name").ok(), Some("x"));
    }

    #[test]
    fn a_pipeline_stays_in_the_collection_of_its_route() {
        // Who asks is told by what it reaches : an account for an administrator or a developer, everything for the
        // root user as it is kept and for the token of the process ([`Reach::of_person`]).
        let call = |reach: Reach, pipeline: Bson| {
            let mut call = Call::new(Model::Groups, Operation::Aggregate);
            call.reach = reach;
            call.body = pipeline;
            call
        };
        let refusal = |call: &Call| match refuse_leaving(call) {
            Ok(()) => None,
            Err(Thrown::Errors(errors)) => Some((
                errors[0].get_i32("code").expect("a code"),
                errors[0].get_str("message").expect("a message").to_owned(),
            )),
            Err(other) => panic!("{other:?}"),
        };
        let admin = || Reach::Account(ObjectId::parse_str("6c00000000000000000000a1").expect("an id"));
        let root = || Reach::Everything;
        let stays = bson::bson!([{ "$match": { "active": true } }, { "$group": { "_id": "$user", "n": { "$sum": 1 } } }, { "$facet": { "a": [{ "$count": "n" }] } }]);
        for reach in [admin(), root()] {
            assert_eq!(refusal(&call(reach, stays.clone())), None);
        }

        // Another collection is read by the root user and by the token of the process only : the settings of the
        // root user are one `$lookup` away from every model.
        let reaching = [
            bson::bson!([{ "$limit": 1 }, { "$lookup": { "from": "am_root_user_settings", "pipeline": [], "as": "settings" } }]),
            bson::bson!([{ "$unionWith": { "coll": "am_root_user_settings" } }]),
            bson::bson!([{ "$unionWith": "am_users" }]),
            bson::bson!([{ "$graphLookup": { "from": "am_users", "startWith": "$user", "connectFromField": "user", "connectToField": "_id", "as": "people" } }]),
            bson::bson!([{ "$facet": { "inside": [{ "$limit": 1 }, { "$lookup": { "from": "am_secrets", "pipeline": [], "as": "s" } }] } }]),
        ];
        for pipeline in &reaching {
            let (code, message) = refusal(&call(admin(), pipeline.clone())).expect("refused");
            assert_eq!(code, 403, "{pipeline}");
            assert!(message.ends_with("reads another collection : only the root user can use it."), "{message}");
            assert_eq!(refusal(&call(root(), pipeline.clone())), None);
            // What a token says of its person does not count : a person who reaches an account is refused.
            let mut said_root = call(admin(), pipeline.clone());
            said_root.person = Some(doc! { "userType": "ROOT" });
            assert_eq!(refusal(&said_root).map(|(code, _)| code), Some(403));
        }
        assert_eq!(
            refusal(&call(admin(), reaching[0].clone())),
            Some((403, "The stage '$lookup' reads another collection : only the root user can use it.".to_owned()))
        );

        // The route reads : nobody writes through it, wherever the stage is.
        let writing = [
            bson::bson!([{ "$match": {} }, { "$out": "am_root_user_settings" }]),
            bson::bson!([{ "$merge": { "into": "am_root_user_settings", "whenMatched": "replace" } }]),
            bson::bson!([{ "$unionWith": { "coll": "am_groups", "pipeline": [{ "$merge": { "into": "am_users" } }] } }]),
        ];
        for pipeline in &writing {
            for reach in [admin(), root()] {
                let (code, message) = refusal(&call(reach, pipeline.clone())).expect("refused");
                assert_eq!(code, 400, "{pipeline}");
                assert!(message.ends_with("writes : a pipeline of this route only reads."), "{message}");
            }
        }
        // What API Maker asks itself is not a request.
        let mut internal = Call::internal(Model::Groups, Operation::Aggregate, reaching[0].clone());
        internal.reach = admin();
        assert_eq!(refusal(&internal), None);
        // A body which is no pipeline has no stage.
        assert_eq!(refusal(&call(admin(), Bson::String("$lookup".to_owned()))), None);
        assert_eq!(stage_named(&bson::bson!({ "a": [1, { "b": { "$out": 1 } }] }), &WRITING_STAGES), Some("$out"));
    }

    #[test]
    fn hash_fields_follow_the_code_and_its_account() {
        let mut hooks = doc! { "_id": 1, "user": "u", "preHooks": [{ "hookCodeJS": "a" }] };
        add_hash_fields(Model::InstanceApiHooks, &mut hooks);
        let hook = hooks.get_array("preHooks").expect("hooks")[0].as_document().expect("a hook").clone();
        assert_eq!(hook.get_str("hookCodeJSHash").ok(), Some(crate::code::hash_code("ua").as_str()));
        let mut no_code = doc! { "_id": 1, "user": "u", "preHooks": [{}] };
        add_hash_fields(Model::InstanceApiHooks, &mut no_code);
        let hook = no_code.get_array("preHooks").expect("hooks")[0].as_document().expect("a hook").clone();
        assert_eq!(hook.get_str("hookCodeJSHash").ok(), Some(crate::code::hash_code("uundefined").as_str()));
    }
}
