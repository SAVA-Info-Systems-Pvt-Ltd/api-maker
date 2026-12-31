//! The custom APIs of an account (`CustomApiCUtils.engine`) : code of the account behind a URL of its own,
//! `/api/custom-api/<account>/<path of the API>`.
//!
//! A custom API is found by its path and its method. Who may call it, whether its answers are kept and how its
//! request is checked are settings of the API, as for every other API. Its code runs between the hooks of its
//! versions : the ones which come before it can answer in its place, the ones which come after it see what it
//! returned as `g.res.output`. What the code returns is the data of the answer, unless the code names a kind of
//! content (`g.res.contentType`) : then what it returned is the whole answer.

#[cfg(test)]
mod long_code_tests;
mod uploads;

use std::sync::Arc;

use am_meta::Is;
use am_sandbox::Code;
use am_value::js::value::{id_text, is_empty, is_truthy};
use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;

use crate::app::{App, collection};
use crate::cache;
use crate::code::CodeToRun;
use crate::consts::{AccessType, ApiCategory, header, status, text};
use crate::engine::Family;
use crate::error::{Exception, Outcome, Thrown};
use crate::files::{self, Sending};
use crate::instance::after::{self, DependsOn};
use crate::instance::hooks::{self, Coded, Hooks, PostHooks, Query};
use crate::instance::to_row::{self, Mode};
use crate::instance::to_schema::Table;
use crate::instance::{Done, Failure, Given, Handled, access, context, fill, set_execution_time, shape};
use crate::messages::message_with;
use crate::request::{Api, ApiRequest, Common};
use crate::response::{self, ByCode, Envelope, Failed, Slot};
use crate::stored_code::Holder;
use crate::system::events::Trigger;

/// What a call of a custom API gave.
enum Ran {
    Done(Box<Done>),
    /// A file is the answer.
    Files(Box<Sending>),
    NotDone(&'static str),
}

/// Who a custom API runs for : it answers with files only where an answer goes out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum For {
    /// A request : what the API makes is sent.
    Caller,
    /// Code of an account : what the API makes is given to the code.
    Code,
}

/// The account and the path of the API a request below `/api/custom-api/` is for (`splitApiPath`) : the path is
/// cut at its first `/` after its first letter.
#[must_use]
pub fn split_path(path: &str) -> (String, String) {
    let units: Vec<u16> = path.encode_utf16().collect();
    let cut = units.iter().skip(1).position(|unit| *unit == u16::from(b'/')).map(|at| at + 1);
    // Without a second part JavaScript cuts before the last letter (`slice(0, -1)` and `slice(-1)`).
    let cut = cut.unwrap_or_else(|| units.len().saturating_sub(1));
    (String::from_utf16_lossy(&units[..cut]), String::from_utf16_lossy(&units[cut..]))
}

/// Answers a request for a custom API.
pub async fn handle(app: &Arc<App>, request: ApiRequest) -> Handled {
    // A call from a sandbox is no request from outside : its header is never taken from a caller.
    if request
        .headers
        .get(header::INTER_COMM)
        .is_some_and(|value| !matches!(value, Bson::String(text) if text.is_empty()))
    {
        return Handled::NotDone("call from a sandbox");
    }
    let wanted = request.header(header::CONTENT_TYPE_RESPONSE).map(str::to_owned);
    if let Some(refused) = crate::instance::refuse_invalid_headers(&request) {
        // A refused header is answered in the form the request asks for, as far as it names one.
        return match refused.into_answer_as(app, wanted.as_deref()) {
            Ok(answer) => Handled::Answer(answer),
            Err(what) => Handled::NotDone(what),
        };
    }
    match run(app, request, For::Caller).await {
        Ran::Files(sending) => Handled::File(sending),
        Ran::Done(mut done) => {
            let making = done.making.take();
            done.admitted(app).await;
            match done.into_answer_as(app, wanted.as_deref()) {
                Ok(answer) => {
                    // The answer is kept once it is on its way.
                    if let Some(making) = making {
                        crate::instance::keep(app, making, &answer);
                    }
                    Handled::Answer(answer)
                }
                Err(what) => Handled::NotDone(what),
            }
        }
        Ran::NotDone(what) => Handled::NotDone(what),
    }
}

/// Calls a custom API for code of an account. The answer goes the way of every answer, only that nothing is
/// sent.
///
/// # Errors
///
/// [`Thrown::NotDone`] when the call needs what is not done by this backend yet.
pub async fn call(app: &Arc<App>, request: ApiRequest) -> Outcome<Given> {
    let wanted = request.header(header::CONTENT_TYPE_RESPONSE).map(str::to_owned);
    match run(app, request, For::Code).await {
        Ran::Done(done) => Ok(done.into_given(app, wanted.as_deref()).await),
        // Nothing is sent to code : it is given what the API returned, and never a file.
        Ran::Files(_) => Err(Thrown::exception("A file is no answer for a call of code.")),
        Ran::NotDone(what) => Err(Thrown::NotDone(what)),
    }
}

/// The name a custom API goes by in the tracking of the calls of a request (`getCustomApiCycleKey`).
fn cycle_key(api_path: &str, name: &str) -> String {
    format!("CUSTOM_APIS -> {api_path} -> {name}")
}

fn run(app: &Arc<App>, mut request: ApiRequest, runs_for: For) -> BoxFuture<'_, Ran> {
    Box::pin(async move {
        // The files a form sent, which are on the disk already : a request which is answered before any code of the
        // API ran (no such account or API, a caller who may not call it, a body its schema refuses, a kept answer)
        // leaves none of them behind ([`uploads::unseen`]). No code saw their names : nothing can need them.
        let mut sent_files = request.files.take();
        // The code the admin panel tests, read before anything else (`getCodeHashObject`, `getTestingCode`).
        let code_hash = code_hash_of(&request);
        let testing = match testing_code(app, &request, &code_hash).await {
            Ok(testing) => testing,
            Err(done) => {
                uploads::unseen(sent_files.as_ref()).await;
                return Ran::Done(done);
            }
        };
        app.cycles.hold(&request.cycle_id());
        let ran = match filled(app, &mut request, &mut sent_files, &code_hash, testing.as_ref()).await {
            Filled::NotDone(what) => {
                uploads::unseen(sent_files.as_ref()).await;
                Ran::NotDone(what)
            }
            Filled::Answered(done) => {
                uploads::unseen(sent_files.as_ref()).await;
                Ran::Done(done)
            }
            Filled::Ready(mut am, api) => {
                let result = answer(app, &mut request, &mut am, &api, runs_for, testing.as_ref()).await;
                if !am.code.ran_code {
                    uploads::unseen(sent_files.as_ref()).await;
                }
                match result {
                    Err(failure) if matches!(failure.thrown, Thrown::NotDone(_)) && !am.code.ran_code => {
                        app.cycles.leave(&am.cycle_id(), &am.code.tracked);
                        let Thrown::NotDone(what) = failure.thrown else { unreachable!("matched just above") };
                        Ran::NotDone(what)
                    }
                    // A file which goes out is the whole answer : nothing is written, and nothing is kept.
                    Ok(Made::Files(sending)) => {
                        close(app, &am).await;
                        Ran::Files(sending)
                    }
                    Ok(Made::Written(written)) => {
                        let mut done = end(app, &mut am, Ok(written)).await;
                        // The rows the code handed back are the `data` of the answer, written already.
                        done.rendered = am.code.rows.take();
                        done.events = Trigger::of(&am, || Some(hooks::request_info(&request, &am)));
                        done.ws = crate::ws::Tell::of(&am);
                        done.log = crate::logs::begin(app, &request, &am, None, true).await;
                        Ran::Done(Box::new(done))
                    }
                    Err(failure) => {
                        let mut done = end(app, &mut am, Err(failure)).await;
                        done.events = Trigger::of(&am, || Some(hooks::request_info(&request, &am)));
                        done.ws = crate::ws::Tell::of(&am);
                        done.log = crate::logs::begin(app, &request, &am, None, true).await;
                        Ran::Done(Box::new(done))
                    }
                }
            }
        };
        app.release(&request);
        ran
    })
}

/// The parts of a path which hold a value are named this way : `:id`.
const VALUE_PART: char = ':';

/// The names a part of a path may not take : the parameters every custom API has already.
pub const RESERVED_PATH_NAMES: [&str; 3] = ["apiPath", "tail", "reqMethod"];

/// Whether a name of a part of a path is one : a letter or `_` first, then letters, digits and `_`.
#[must_use]
pub fn is_path_name(name: &str) -> bool {
    let mut letters = name.chars();
    letters.next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && letters.all(|letter| letter.is_ascii_alphanumeric() || letter == '_')
        && !RESERVED_PATH_NAMES.contains(&name)
}

/// The values a path takes from a path like `/users/:id` (`/users/5` : `{ id: "5" }`), when it fits : as many parts,
/// the same text in each part which names no value, a value which is not empty in each one which does.
#[must_use]
pub fn path_values(pattern: &str, path: &str) -> Option<Document> {
    let wanted: Vec<&str> = pattern.split('/').collect();
    let given: Vec<&str> = path.split('/').collect();
    if wanted.len() != given.len() {
        return None;
    }
    let mut values = Document::new();
    for (part, value) in wanted.iter().zip(&given) {
        match part.strip_prefix(VALUE_PART).filter(|name| is_path_name(name)) {
            Some(name) if !value.is_empty() => {
                values.insert(name, *value);
            }
            Some(_) => return None,
            None if part == value => {}
            None => return None,
        }
    }
    Some(values)
}

/// How sure a path like `/users/:id` is of a path it fits : the more parts which are text, the surer. `/users/me` wins
/// over `/users/:id` for `/users/me`.
fn sureness(pattern: &str) -> usize {
    pattern.split('/').filter(|part| !part.starts_with(VALUE_PART)).count()
}

/// The API whose path like `/users/:id` fits a path best, with the values it takes : the surest, then the first by its
/// path, so the same request always finds the same API.
#[must_use]
pub fn best_fit(apis: &[Arc<Document>], path: &str) -> Option<(Arc<Document>, Document)> {
    let mut fits: Vec<(usize, &str, &Arc<Document>, Document)> = apis
        .iter()
        .filter_map(|api| {
            let pattern = api.get_str("path").ok()?;
            path_values(pattern, path).map(|values| (sureness(pattern), pattern, api, values))
        })
        .collect();
    fits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    fits.into_iter().next().map(|(_, _, api, values)| (Arc::clone(api), values))
}

/// The custom API of an account for a path and a method : the one of that exact path, else the one whose path holds
/// values (`/users/:id`) and fits it best, with its values. Those are looked at only when no API has the exact path,
/// and only among the APIs whose path holds a value : a call which finds its API by its path costs nothing more.
///
/// # Errors
///
/// What the database said.
pub(crate) async fn find_api(
    app: &App,
    user_id: bson::oid::ObjectId,
    path: &str,
    method: &str,
) -> Outcome<Option<(Arc<Document>, Document)>> {
    let exact = [
        ("active", Is::Flag(true)),
        ("path", Is::Text(path)),
        ("requestMethod", Is::Text(method)),
        ("user", Is::Id(user_id)),
    ];
    if let Some(api) = app.find_one_by(collection::CUSTOM_APIS, &exact).await? {
        return Ok(Some((api, Document::new())));
    }
    let with_values = doc! { "user": user_id, "requestMethod": method, "active": true, "path": { "$regex": "/:" } };
    let apis = app.find(collection::CUSTOM_APIS, with_values).await?;
    Ok(best_fit(&apis, path))
}

/// Whether the API a request is for reads its `Authorization` header itself (`ownAuthorizationHeader`).
async fn own_authorization(app: &App, request: &ApiRequest) -> bool {
    let tail = request.param("tail").unwrap_or_default();
    if tail == text::TEST_HOOK_PATH {
        return false;
    }
    let Ok(Some(user)) = app.account_of_path(request.param("apiPath").unwrap_or_default()).await else {
        return false;
    };
    let Ok(user_id) = user.get_object_id("_id") else { return false };
    let method = request.method.to_uppercase();
    matches!(find_api(app, user_id, tail, &method).await, Ok(Some((api, _))) if has_own_authorization(&api))
}

/// Whether the `Authorization` header of an API is the caller's own (`ownAuthorizationHeader`).
fn has_own_authorization(api: &Document) -> bool {
    api.get_bool("ownAuthorizationHeader").unwrap_or(false)
}

/// Whether the API a call is of reads its `Authorization` header itself : it says who calls then.
pub(crate) fn reads_own_authorization(am: &Common) -> bool {
    am.api_category == ApiCategory::CustomApis && has_own_authorization(&am.api_settings)
}

/// The code the admin panel tests (`ICodeCacheFormat`) : its text, its category (`a`), and whether it runs on the
/// machine of the backend (`n`).
#[derive(Debug, Clone)]
struct Testing {
    code: String,
    category: String,
    native: Bson,
    /// The language of the code (`l`) : TypeScript when it says none.
    language: Option<String>,
    /// The runtime which runs the code (`r`) : the one of its language when it says none.
    runtime: Option<String>,
}

/// `x-am-code-hash` as JSON reads it (`getCodeHashObject`) : `{}` for nothing, or what is no JSON.
fn code_hash_of(request: &ApiRequest) -> Document {
    match request.header(header::CODE_HASH).map(am_value::json::parse) {
        Some(Ok(Bson::Document(hash))) => hash,
        _ => Document::new(),
    }
}

/// Whether a request only tries something : a hook of a version alone, or code of the editor of the admin panel which is not the
/// code of the API as it is saved. What it is answered is no answer of the API : it is kept for nobody, and none which is kept
/// is given to who wants to see what his code does. (The code of the editor is sent with every test. When it is the saved one
/// the test is a call like any other, and the panel shows whether its answer was a kept one.)
fn only_tries(request: &ApiRequest, api: &Document, testing: Option<&Testing>) -> bool {
    if request.internals.tries_a_hook {
        return true;
    }
    let Some(tried) = testing.filter(|testing| !testing.code.is_empty()) else { return false };
    let is_as_saved = |said: Option<&String>, saved: Option<String>, when_none: &str| {
        said.is_none_or(|said| saved.as_deref().unwrap_or(when_none).eq_ignore_ascii_case(said))
    };
    api.get_str("functionCode").ok() != Some(tried.code.as_str())
        || !is_as_saved(tried.language.as_ref(), crate::code::language_of(api), "typescript")
        || !is_as_saved(tried.runtime.as_ref(), crate::code::runtime_of(api), "")
}

/// The code the panel of the account of the request kept under the hash (`getTestingCode`) : none without a hash. A hash whose
/// code is not there (any more) is answered as what the code of the Node.js backend throws there (an `Error`, to its error
/// handler).
async fn testing_code(app: &App, request: &ApiRequest, code_hash: &Document) -> Result<Option<Testing>, Box<Done>> {
    let Some(hash) = code_hash.get("hash").filter(|hash| is_truthy(hash)) else { return Ok(None) };
    let (account, hash) = (request.param("apiPath").unwrap_or_default(), am_value::js::value::to_text(hash));
    let Some(kept) = crate::sites::test_tokens::testing_code(app, account, &hash).await else {
        let message = "Unable to find code to execute.";
        let envelope = doc! {
            "success": false, "statusCode": 500, "data": null,
            "errors": [{ "stack": format!("Error: {message}"), "message": message }], "stackTraceErrors": [],
        };
        let mut done = Done::early(envelope);
        done.by_code = ByCode {
            content_type: Some("application/json".to_owned()),
            status: Some(Bson::Int32(500)),
            headers: Vec::new(),
        };
        return Err(Box::new(done));
    };
    let text = |name: &str| {
        kept.get(name).filter(|value| is_truthy(value)).map(am_value::js::value::to_text).unwrap_or_default()
    };
    Ok(Some(Testing {
        code: text("code"),
        category: text("a"),
        native: kept.get("n").cloned().unwrap_or(Bson::Undefined),
        language: Some(text("l")).filter(|language| !language.is_empty()),
        runtime: Some(text("r")).filter(|runtime| !runtime.is_empty()),
    }))
}

/// `validateCodeHashAndThrowError` : the code tested from the admin panel names its item and its category; a
/// migration script and a process initializer have to be there.
async fn check_code_hash(app: &App, code_hash: &Document) -> Result<(), Thrown> {
    let id = code_hash.get("apiId").filter(|id| is_truthy(id));
    let category = code_hash.get("apiCategory").filter(|category| is_truthy(category));
    let (Some(id), Some(category)) = (id, category) else {
        return Err(Thrown::bad_request(message_with("AM_00068", &[])));
    };
    let model = match category.as_str() {
        Some("MIGRATION_SCRIPT") => crate::sites::models::Model::DatabasesMigrations,
        Some("PROCESS_INITIALIZER") => crate::sites::models::Model::ProcessInitializers,
        _ => return Ok(()),
    };
    let filter = crate::sites::generic::cast_filter(model, &doc! { "_id": id.clone() })?;
    if app.find_one(model.spec().collection, filter).await?.is_none() {
        return Err(Thrown::bad_request(crate::messages::message("AM_00069", &[("apiId", id)])));
    }
    Ok(())
}

/// What [`filled`] found.
enum Filled {
    /// The request may call the API : what is known about it, and the API.
    Ready(Box<Common>, Arc<Document>),
    Answered(Box<Done>),
    NotDone(&'static str),
}

/// Finds out who sends the request, which API it is for and whether it may call it (`FillDataUtils.fillData`,
/// for custom APIs). `sent_files` : the files a form sent with it, which are where the code of the API finds them then.
#[expect(clippy::too_many_lines, reason = "the steps of one check, in the order the errors of a request are found")]
async fn filled(
    app: &Arc<App>,
    request: &mut ApiRequest,
    sent_files: &mut Option<Document>,
    code_hash: &Document,
    testing: Option<&Testing>,
) -> Filled {
    let early = |thrown: Thrown| Filled::Answered(Box::new(fill::early_answer(thrown)));
    // The `authorization` header is the one of the admin panel.
    let person = match fill::admin_panel(app, request).await {
        Ok(person) => person,
        // An API which reads the `Authorization` header itself (`ownAuthorizationHeader`) : a header which is no token
        // of the admin panel is the caller's own, for its code. Looked at only for such a header.
        Err(refused) if !own_authorization(app, request).await => return Filled::Answered(refused),
        Err(_) => {
            request.meta_for_the_panel_only();
            None
        }
    };
    let account_path = request.param("apiPath").unwrap_or_default().to_owned();
    let tail = request.param("tail").unwrap_or_default().to_owned();
    request.params.insert("reqMethod", request.method.to_uppercase());

    let user = match app.account_of_path(&account_path).await {
        Ok(Some(user)) => user,
        Ok(None) => {
            let message = message_with("AM_00099", &[("value", &account_path)]);
            return early(Thrown::bad_request(message));
        }
        Err(thrown) => return early(thrown),
    };
    let Ok(user_id) = user.get_object_id("_id") else { return Filled::NotDone("account without an id") };
    fill::is_for(request, person, Some(user_id));
    let secret = match context::default_secret(app, user_id).await {
        Ok(secret) => secret,
        Err(thrown) => return early(thrown),
    };
    if let Err(thrown) = fill::check_allowed_origin(request, &user) {
        return early(thrown);
    }
    request.internals.tries_a_hook = request.internals.is_fe_request && request.header_is_true(header::TEST_HOOK);
    // A call the code of a run made belongs to its run.
    request.internals.code_exec_id = fill::code_run_of(request);

    // Code which is tested from the admin panel has no API of its own : it runs public, never kept.
    let testing_path = tail == text::TEST_HOOK_PATH;
    let method = request.method.to_uppercase();
    let api = if testing_path {
        if let Err(thrown) = check_code_hash(app, code_hash).await {
            return early(thrown);
        }
        Arc::new(doc! { "name": "Custom API test call" })
    } else {
        match find_api(app, user_id, &tail, &method).await {
            Ok(Some((api, values))) => {
                // The values of the parts of a path like `/users/:id` : `g.req.params.id`.
                for (name, value) in values {
                    request.params.insert(name, value);
                }
                api
            }
            Ok(None) => {
                let url = format!("{method}: {}", request.url);
                let message = message_with("AM_00057", &[("url", &url)]);
                return early(Thrown::Errors(vec![doc! { "code": status::NOT_FOUND, "message": message }]));
            }
            Err(thrown) => return early(thrown),
        }
    };
    let api_id = if testing_path {
        text::TEST_HOOK_PATH.to_owned()
    } else {
        let Some(api_id) = api.get_object_id("_id").ok().map(|id| id_text(&id)) else {
            return Filled::NotDone("custom API without an id");
        };
        api_id
    };
    let name = api.get_str("name").unwrap_or_default().to_owned();
    // The body as it came (`keepRawBody`) : for the code which checks the signature of a webhook. Any other API lets it
    // go at once.
    if testing_path || !api.get("keepRawBody").and_then(Bson::as_bool).unwrap_or(false) {
        request.internals.raw_body = None;
    }
    // The files sent with the request are checked against the settings of the API, and are fields of its body
    // (`validateFileUpload`, then `body[fieldName] = req.files[fieldName]`). Code the admin panel tests is given none :
    // they go at once.
    if let Some(files) = sent_files {
        if testing_path {
            uploads::remove_all(files).await;
        } else {
            if let Err(thrown) = uploads::check(&api, files).await {
                return early(thrown);
            }
            // Code of a sandbox sees the folder of its account, and nothing beside it. (Code which runs on the machine of
            // the server finds the files where the form left them.)
            if Places::of(&api).sandbox {
                let own = files::own_folder(&files::folder_of(&app.settings.app_root), user_id);
                if let Err(error) = files::hand_over(files, &own).await {
                    let message = format!("The files of the request could not be handed to the code : {error}");
                    return early(Thrown::exception(message));
                }
            }
            if let Bson::Document(body) = &mut request.body {
                for (field, list) in files.iter() {
                    body.insert(field.clone(), list.clone());
                }
            }
        }
    }
    // An API which names how long its code may take says so for every request which does not : its code and the hooks
    // of its versions are given that time, wherever they run.
    if !request.headers.get(header::SANDBOX_TIMEOUT).is_some_and(is_truthy)
        && let Some(ms) = crate::code::Timed::CustomApi.named_ms(&api)
    {
        #[expect(clippy::cast_precision_loss, reason = "a JavaScript number is a double")]
        let ms = ms as f64;
        request.headers.insert(header::SANDBOX_TIMEOUT, ms);
    }

    let truthy = |name: &str| api.get(name).is_some_and(is_truthy);
    let access_type = if testing_path {
        AccessType::Public
    } else {
        api.get_str("apiAccessType").ok().and_then(AccessType::parse).unwrap_or(AccessType::Token)
    };
    let keeps_answers = truthy("enableCaching") && !only_tries(request, &api, testing);
    if keeps_answers && let Some(what) = app.answers.unavailable() {
        return Filled::NotDone(what);
    }
    // An API which only takes what was sent encrypted. A call API Maker makes itself sends nothing that way.
    let only_encrypted = truthy("acceptOnlyEncryptedData") && !request.internals.is_internal_api_call;
    let sent_event = if testing_path {
        Ok(None)
    } else {
        let of_api =
            [("apiCategory", Is::Text("CUSTOM_APIS")), ("customApiName", Is::Text(&name)), ("user", Is::Id(user_id))];
        app.find_one_by(collection::WEB_SOCKET_EVENTS, &of_api).await
    };
    // The clients of the web socket event of the API are told once it answered.
    let ws_event = match sent_event {
        Ok(None) => None,
        Ok(Some(_)) => Some(crate::ws::keys::Event {
            kind: "CUSTOM_APIS".to_owned(),
            api_name: name.clone(),
            ..crate::ws::keys::Event::default()
        }),
        Err(thrown) => return early(thrown),
    };
    let triggers =
        [("triggerOnApis.apiCategory", Is::Text("CUSTOM_APIS")), ("triggerOnApis.customApiName", Is::Text(&name))];
    let triggers = match fill::needs_more_of(app, &user, &triggers).await {
        Ok(fill::Needed::Ready { events, .. }) => events,
        Ok(fill::Needed::NotDone(what)) => return Filled::NotDone(what),
        Err(thrown) => return early(thrown),
    };
    let request_id = request.request_id.clone();
    let tracked = cycle_key(&account_path, &name);
    if let Err(thrown) = app.cycles.enter(&request.cycle_id(), &tracked) {
        return early(thrown);
    }
    let path_of_api = tail.strip_prefix('/').unwrap_or(&tail);
    let mut am = Box::new(Common {
        api_category: ApiCategory::CustomApis,
        secret,
        internals: request.internals.clone(),
        meta: doc! { "executionTime": "0ms", "executionTimeMS": 0 },
        is_having_meta_header: request.header_is_true(header::META),
        base_params: request.params.clone(),
        user,
        api: Api {
            id: api_id.clone(),
            name: name.clone(),
            unique_id: api_id,
            collection_id: String::new(),
            schema_type: "",
            modifies_data: false,
            access_type,
            instance_name: String::new(),
            database_name: String::new(),
            collection_name: String::new(),
            url: format!("/custom-api/{account_path}/{path_of_api}"),
            request_method: "POST",
        },
        api_user: None,
        // The API itself says which authentication providers it asks for.
        api_settings: Arc::clone(&api),
        api_access_type: access_type,
        is_caching_enabled: keeps_answers,
        making: None,
        request_time: request.request_time,
        request_id,
        auth: Document::new(),
        db_query_execution_time_ms: 0,
        wrote: false,
        rows: crate::instance::written::Rows::default(),
        is_told: false,
        hooks: Hooks::default(),
        code: Coded { tracked, ..Coded::default() },
        functions: crate::functions::Place::of(request.there.clone()),
    });
    am.code.triggers = triggers;
    am.code.ws_event = ws_event;

    let leave = |app: &App, am: &Common| app.cycles.leave(&am.cycle_id(), &am.code.tracked);
    // What the caller sent encrypted is read once the caller was checked.
    let checked = match access::check(app, request, &mut am).await {
        Ok(access::Checked::Allowed) => {
            crate::payload::read(app, request, &am, only_encrypted).map(|()| access::Checked::Allowed)
        }
        other => other,
    };
    match checked {
        Ok(access::Checked::Allowed) => {
            if !am.is_caching_enabled {
                return Filled::Ready(am, api);
            }
            // What was kept for this request is the answer, unless the caller wants it made anew.
            let kept_under = cache::custom_key(&am, request);
            let above = am.internals.made_of.as_ref();
            match app.answers.look_up_for(kept_under, cache::resets(request, false), false, above).await {
                cache::Looked::Kept(kept) => {
                    leave(app, &am);
                    let mut done = Done::kept(kept, am.request_id.clone());
                    done.events = Trigger::of(&am, || Some(hooks::request_info(request, &am)));
                    done.ws = crate::ws::Tell::of(&am);
                    done.log = crate::logs::begin(app, request, &am, None, false).await;
                    return Filled::Answered(Box::new(done));
                }
                cache::Looked::Nothing(making) => am.making = Some(making),
            }
            Filled::Ready(am, api)
        }
        Ok(access::Checked::NotDone(what)) => {
            leave(app, &am);
            Filled::NotDone(what)
        }
        Err(thrown) => {
            let mut envelope = response::thrown(thrown, Failed::EARLY);
            envelope.remove("logs");
            leave(app, &am);
            let log = crate::logs::begin(app, request, &am, None, false).await;
            Filled::Answered(Box::new(Done {
                envelope,
                raw: None,
                with_meta: am.is_having_meta_header,
                request_id: Some(am.request_id.clone()),
                code_exec_id: None,
                kept: None,
                making: None,
                wrote: false,
                by_code: ByCode::default(),
                log,
                events: None,
                ws: crate::ws::Tell::of(&am),
                rendered: None,
                fills: crate::instance::fills::Fills::default(),
            }))
        }
    }
}

/// What the code of a custom API made.
enum Made {
    /// An answer which is written.
    Written(Written),
    /// A file of the folder of the uploads, which is the answer as it is.
    Files(Box<Sending>),
}

/// An answer which is written : an envelope around what the code returned, or what it returned as it is.
enum Written {
    Envelope(Envelope),
    Raw(Bson),
}

/// The hooks of the versions of a custom API (`executePreHooks` with the versions of the API) : the ones which
/// come before the code are the ones of the versions which are in use, the ones which come after it the ones
/// of every version.
fn hooks_of(api: &Arc<Document>) -> (Vec<Holder<'_>>, Vec<Holder<'_>>) {
    let mut pre = Vec::new();
    let mut post = Vec::new();
    for version in Holder::stored(api).each("versions") {
        if version.document().get("isActive") == Some(&Bson::Boolean(true)) {
            pre.extend(version.each("preHooks"));
        }
        post.extend(version.each("postHooks"));
    }
    (pre, post)
}

/// Where the code runs which answers the requests of a custom API : its own, and the one of the hooks of its versions.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Places {
    /// Some of it in a sandbox of the account.
    sandbox: bool,
    /// Some of it on the machine of the server (`runOnNativeProcess`).
    machine: bool,
}

impl Places {
    /// The places of the code of an API and of the hooks of its versions.
    fn of(api: &Arc<Document>) -> Self {
        let (pre, post) = hooks_of(api);
        let mut places = Self::default();
        for code in std::iter::once(Holder::stored(api)).chain(pre).chain(post) {
            places.add(code.document().get("runOnNativeProcess").unwrap_or(&Bson::Undefined));
        }
        places
    }

    /// One more piece of code, by its `runOnNativeProcess`.
    fn add(&mut self, native: &Bson) {
        if is_truthy(native) {
            self.machine = true;
        } else {
            self.sandbox = true;
        }
    }
}

/// The hooks of the versions of a custom API, in the sandboxes of the API : the ones of its group of separate
/// sandboxes when it names one (`separateSandboxSettings`). The code of an API and its hooks
/// run for one request in one place, and what a hook leaves in `g.shared` is there for the others.
fn in_its_sandboxes(mut codes: Vec<CodeToRun>, api: &Document) -> Vec<CodeToRun> {
    let separate = api.get_document("separateSandboxSettings").ok();
    for code in codes.iter_mut().filter(|code| code.separate.is_none()) {
        code.separate = separate.cloned();
    }
    codes
}

/// Why the code of a custom API can not run with the hooks of its versions ([`crate::code::mixed_refusal`]) : `None`
/// when they are one language on one runtime. The code the admin panel tests takes the place of the code of the
/// API, in the language and for the runtime its editor names. An API is saved only when it is so : this meets what
/// was saved before that was so.
fn mixed_code(app: &App, am: &Common, api: &Document, testing: Option<&Testing>) -> Option<String> {
    let tested = testing.filter(|testing| am.api.id != text::TEST_HOOK_PATH && !testing.code.is_empty());
    let written = |from: Option<&String>, field: &str| {
        from.cloned().map(Bson::String).or_else(|| api.get(field).cloned()).unwrap_or(Bson::Null)
    };
    let own = doc! {
        "codeLanguage": written(tested.and_then(|tested| tested.language.as_ref()), "codeLanguage"),
        "codeRuntime": written(tested.and_then(|tested| tested.runtime.as_ref()), "codeRuntime"),
    };
    let mut pieces = crate::code::custom_api_pieces(api);
    if let Some(first) = pieces.first_mut() {
        first.holder = &own;
    }
    if crate::code::written_alike(pieces.iter().map(|piece| piece.holder)) {
        return None;
    }
    crate::code::mixed_refusal(app, &am.user, &pieces)
}

/// Checks a part of the request against the schema the API gives it (`convertAndValidate` with
/// `ESendingTo.SAVE`), and converts its values to the types the schema names. `headers` are the ones of the
/// request, for the functions of the schema.
async fn check_against(
    app: &Arc<App>,
    am: &Common,
    headers: &Document,
    properties: &Bson,
    data: &mut Bson,
) -> Outcome<()> {
    let schema = doc! { "properties": properties.clone() };
    let table = Table { schema: &schema, family: Family::Documents };
    let functions = crate::functions::OfRequest { app, am, headers };
    let functions = Some(&functions as &dyn to_row::Functions);
    let keys = am.secret.as_ref().map(|secret| app.keys_of_secret(secret));
    let with = to_row::With { functions, secret: Some(to_row::Secret::of(keys.as_ref())), json: &[] };
    to_row::rows(table, Mode::Save, data, with).await
}

/// Runs the code of the API between the hooks of its versions, and makes the answer of what it returned.
async fn answer(
    app: &Arc<App>,
    request: &mut ApiRequest,
    am: &mut Common,
    api: &Arc<Document>,
    runs_for: For,
    testing: Option<&Testing>,
) -> Result<Made, Box<Failure>> {
    request.headers.insert(header::REQUEST_ID, am.request_id.clone());
    let failed = |am: &Common, thrown: Thrown| failure_of(am, thrown);
    // The test of a hook from the admin panel runs the code alone : without the hooks of the versions.
    let test_hook = request.internals.tries_a_hook;
    // Where the code ran which made the answer.
    let mut places = Places::default();

    let (pre, post) = hooks_of(api);
    // The code of the API and the hooks of its versions run for one request : they are one language on one runtime,
    // or none of them runs.
    if !test_hook
        && !(pre.is_empty() && post.is_empty())
        && let Some(refused) = mixed_code(app, am, api, testing)
    {
        return Err(failed(am, Thrown::Errors(vec![doc! { "code": status::BAD_REQUEST, "message": refused }])));
    }
    am.code.post_hooks = if test_hook { PostHooks::Left(Vec::new()) } else { PostHooks::Stored };
    am.code.ran = true;
    let codes =
        if test_hook { Vec::new() } else { in_its_sandboxes(hooks::codes_of(am, pre.into_iter(), "pre_hook"), api) };
    if !codes.is_empty() {
        codes.iter().for_each(|code| places.add(&code.native));
        let ran = hooks::run_codes(app, request, am, &mut Query::Sent, &codes).await;
        ran.map_err(|thrown| failed(am, thrown))?;
    }
    // A value a hook only assigned to `g.res.output` is no answer : the code of the API runs.
    let answered = am.code.res.get("isReturnByUser").is_some_and(is_truthy)
        && !matches!(am.code.res.get("output"), None | Some(Bson::Undefined));
    if !answered {
        if let Some(properties) = api.get("reqBodySchema").filter(|properties| !is_empty(properties)) {
            if !is_truthy(&request.body) {
                request.body = Bson::Document(Document::new());
            }
            let checked = check_against(app, am, &request.headers, properties, &mut request.body).await;
            checked.map_err(|thrown| failed(am, thrown))?;
        }
        if let Some(properties) = api.get("reqQueryParametersSchema").filter(|properties| !is_empty(properties)) {
            if !is_truthy(&request.query) {
                request.query = Bson::Document(Document::new());
            }
            let checked = check_against(app, am, &request.headers, properties, &mut request.query).await;
            checked.map_err(|thrown| failed(am, thrown))?;
        }

        // The code of the API, and after it the hooks which follow it : what the code returns does not end
        // the run, what a hook returns does.
        let admin = am.user_id().map(|id| id_text(&id)).unwrap_or_default();
        // The code the admin panel tests takes the place of the code of the API : with the category and the place
        // it names on the path of tests, else in the place of the API.
        let tested = testing.filter(|testing| am.api.id == text::TEST_HOOK_PATH || !testing.code.is_empty());
        let of_api = crate::code::language_of(api);
        let runtime_of_api = crate::code::runtime_of(api);
        let (category, text, map, native, language, runtime) = match tested {
            Some(testing) => {
                let on_path = am.api.id == text::TEST_HOOK_PATH;
                let language = if on_path {
                    testing.language.clone()
                } else {
                    testing.language.clone().or_else(|| of_api.clone())
                };
                // The runtime the editor names with the code, else the one of the API whose code it takes the place of.
                let runtime = if on_path {
                    testing.runtime.clone()
                } else {
                    testing.runtime.clone().or_else(|| runtime_of_api.clone())
                };
                let compiled = crate::sites::hooks::common::compiled_in(&testing.code, language.as_deref())
                    .await
                    .map_err(|thrown| failed(am, thrown))?;
                let category =
                    if on_path { testing.category.clone() } else { ApiCategory::CustomApis.name().to_owned() };
                let native = if on_path {
                    testing.native.clone()
                } else {
                    api.get("runOnNativeProcess").cloned().unwrap_or(Bson::Undefined)
                };
                let map = Some(compiled.map).filter(|map| !map.is_empty()).map(Into::into);
                (category, compiled.code.into(), map, native, language, runtime)
            }
            None => (
                ApiCategory::CustomApis.name().to_owned(),
                Holder::stored(api).text("functionCodeJS").unwrap_or_default(),
                Holder::stored(api).text("functionCodeMap").filter(|map| !map.is_empty()),
                api.get("runOnNativeProcess").cloned().unwrap_or(Bson::Undefined),
                of_api,
                runtime_of_api,
            ),
        };
        let mut codes = vec![CodeToRun {
            code: Code {
                api_category: category,
                hash: Some(crate::lean::hash_of(&admin, &text)),
                code: text,
                source_map: map,
                kind: None,
                name: None,
                source_file: None,
                do_not_return_on_output: true,
            },
            native,
            language,
            runtime,
            separate: api.get_document("separateSandboxSettings").ok().cloned(),
        }];
        let post = hooks::codes_of(am, hooks::following(am).into_iter(), "post_hook");
        codes.extend(in_its_sandboxes(post, api));
        codes.iter().for_each(|code| places.add(&code.native));
        // Rows the code hands back without looking at them go into the answer as they are written, when nothing
        // on the way to the caller looks at them either.
        am.code.keeps_rows = keeps_rows(app, request, am, runs_for).await;
        let ran = hooks::run_codes(app, request, am, &mut Query::Sent, &codes).await;
        am.code.keeps_rows = false;
        if ran.is_err() || ByCode::of(&am.code.res).is_in_charge() {
            // The answer of an error, and an answer the code is in charge of, hold what the code returned as a value.
            crate::code::rows_as_values(&mut am.code.res, &mut am.code.rows);
        }
        ran.map_err(|thrown| failed(am, thrown))?;
    }

    // What the code returned is taken, not copied : an error from here on puts it back for its answer.
    let mut output =
        am.code.res.get_mut("output").map_or(Bson::Undefined, |output| std::mem::replace(output, Bson::Undefined));
    let case = request.header(header::RESPONSE_CASE).and_then(shape::Case::parse);
    let object_type = request.header(header::RESPONSE_OBJECT_TYPE);
    // The answer of an error has what the code returned as it returned it, before it was shaped.
    let unshaped = (shape::flattens(object_type) || case.is_some()).then(|| output.clone());
    let failed_with = |am: &mut Common, output: &Bson, thrown: Thrown| {
        if let Some(left) = am.code.res.get_mut("output") {
            *left = unshaped.clone().unwrap_or_else(|| output.clone());
        }
        failure_of(am, thrown)
    };
    output = shape::flat(output, object_type);
    if let Some(case) = case {
        shape::change_case(&mut output, case);
    }
    // Files as the answer (`downloadFilesFromSandbox`) : what the code names in the folder of the uploads
    // goes out. A file which is not there is no answer : the answer is then what the code returned.
    if runs_for == For::Caller {
        let wanted = match files::Wanted::of(&output) {
            Ok(wanted) => wanted,
            Err(thrown) => return Err(failed_with(am, &output, thrown)),
        };
        if let Some(wanted) = wanted {
            match files::open(&folders_of(app, am, places), wanted).await {
                Ok(Some(sending)) => return Ok(Made::Files(Box::new(sending))),
                Ok(None) => {}
                Err(thrown) => return Err(failed_with(am, &output, thrown)),
            }
        }
    }

    // The code which names a kind of content is in charge of the answer : what it returned is all of it.
    if ByCode::of(&am.code.res).is_in_charge() {
        return Ok(Made::Written(Written::Raw(output)));
    }
    let of_code = |name: &str| am.code.res.get(name).and_then(Bson::as_array).map(Vec::as_slice).unwrap_or_default();
    let warnings: Vec<Document> = of_code("warnings").iter().filter_map(Bson::as_document).cloned().collect();
    let total = am.code.res.get("totalCount").cloned().map_or(Slot::Absent, Slot::Value);
    let mut envelope = response::success(Slot::Value(output), total, of_code("logs"), &am.meta, &warnings);
    if am.is_having_meta_header {
        let ran_by = am.code.res.get("runBy").cloned().unwrap_or(Bson::Undefined);
        am.meta.insert("runBy", ran_by);
    }
    let arrived = am.request_time;
    set_execution_time(&mut am.meta, arrived);
    envelope.insert("meta", am.meta.clone());
    // The caller who asks for the data encrypted gets it so; an answer the code is in charge of is left alone.
    if let Some(sealing) = crate::payload::answer_sealing(request, am) {
        crate::payload::seal_answer(app, am, &mut envelope, sealing).map_err(|errors| {
            Box::new(Failure {
                thrown: Thrown::Errors(errors),
                data: Slot::NULL,
                warnings: Slot::NULL,
                total_count: Slot::Absent,
            })
        })?;
    }
    Ok(Made::Written(Written::Envelope(envelope)))
}

/// The folders of the uploads the code of an answer may have written a file to, which it names for its caller : code of a
/// sandbox has the one of its account and sees no other, code on the machine of the server works with the one of the
/// server. An API may have code at both.
fn folders_of(app: &App, am: &Common, places: Places) -> Vec<std::path::PathBuf> {
    let uploads = files::folder_of(&app.settings.app_root);
    let own = am.user_id().map(|id| files::own_folder(&uploads, id));
    own.filter(|_| places.sandbox).into_iter().chain(places.machine.then_some(uploads)).collect()
}

/// Whether rows the code of the API hands back without looking at them (`return await g.sys.db.getAll(…)`) can go
/// into the answer as they are written : the answer is JSON for the caller of the request, and nothing looks at
/// what the code returned on the way. Neither another shape of the answer, encryption, the events the API
/// triggers, nor the logs of the account. (As [`crate::instance::read`] decides it for the rows of a table.)
async fn keeps_rows(app: &App, request: &ApiRequest, am: &Common, runs_for: For) -> bool {
    // The kind of content is compared in small letters, as the answer is written.
    let json = request
        .header(header::CONTENT_TYPE_RESPONSE)
        .is_none_or(|kind| kind.is_empty() || kind.to_lowercase() == "application/json");
    let shaped = shape::flattens(request.header(header::RESPONSE_OBJECT_TYPE))
        || request.header(header::RESPONSE_CASE).and_then(shape::Case::parse).is_some();
    runs_for == For::Caller
        && json
        && !shaped
        && crate::payload::answer_sealing(request, am).is_none()
        && am.code.triggers.is_empty()
        && crate::logs::profile_of(app, am).await.is_none()
}

/// What the code of an API threw, as its answer has it (`handleSandboxError`, `getErrorResponse` with what the
/// code had left in `g.res`) : errors for the client as they are, anything else as one error which says what
/// happened.
fn failure_of(am: &Common, thrown: Thrown) -> Box<Failure> {
    let left = |name: &str| am.code.res.get(name).filter(|value| !matches!(value, Bson::Undefined)).cloned();
    let thrown = match thrown {
        Thrown::Exception(exception) => {
            let Exception { message, stack, fields } = *exception;
            let mut error = doc! { "code": status::INTERNAL_SERVER_ERROR, "message": message };
            let lines = stack.map(|stack| stack.split('\n').map(Bson::from).collect::<Vec<Bson>>());
            error.insert("stack", lines.map_or(Bson::Undefined, Bson::Array));
            for (name, value) in fields {
                if !error.contains_key(&name) {
                    error.insert(name, value);
                }
            }
            Thrown::Errors(vec![error])
        }
        other => other,
    };
    Box::new(Failure {
        thrown,
        data: left("output").into(),
        warnings: left("warnings").into(),
        total_count: left("totalCount").into(),
    })
}

/// Makes the answer of a call and does what follows every call (`apiCallEndCommon`).
async fn end(app: &Arc<App>, am: &mut Common, result: Result<Written, Box<Failure>>) -> Done {
    let mut raw = None;
    let mut envelope = match result {
        Ok(Written::Envelope(envelope)) => envelope,
        Ok(Written::Raw(output)) => {
            raw = Some(output);
            Envelope::new()
        }
        Err(failure) => {
            let Failure { thrown, data, warnings, total_count } = *failure;
            let with = Failed { data, logs: Slot::Absent, warnings, total_count };
            let thrown = match thrown {
                Thrown::NotDone(what) => {
                    tracing::error!(api = %am.api.name, what, "a custom API whose code ran needs what is not done here");
                    Thrown::Errors(vec![doc! {
                        "code": status::INTERNAL_SERVER_ERROR,
                        "message": format!("The code of the account ran, but the answer needs what this server does not do yet : {what}."),
                    }])
                }
                other => other,
            };
            response::thrown(thrown, with)
        }
    };
    // What the code of the account logged goes to the log of the request, not to the caller.
    envelope.remove("logs");
    if let Some(Bson::Document(object)) = &mut raw {
        object.remove("logs");
    }
    close(app, am).await;
    // The custom APIs whose kept answers depend on the calls of this one lose them before the answer goes out
    // (`resetCacheOfDependentsOnModification`) : also for a call which failed, its code may have run.
    if let Some(user) = am.user_id() {
        let names = std::slice::from_ref(&am.api.name);
        match after::answers_depending_on(app, user, DependsOn::CustomApi, names).await {
            Ok(stale) => {
                app.answers.drop_kept(&stale, cache::Change::Called).await;
            }
            Err(thrown) => {
                tracing::error!(?thrown, api = %am.api.name, "what was kept and depends on a custom API could not be dropped");
            }
        }
    }
    let by_code = ByCode::of(&am.code.res);
    Done {
        envelope,
        raw,
        with_meta: am.is_having_meta_header,
        request_id: Some(am.request_id.clone()),
        code_exec_id: am.internals.code_exec_id.clone(),
        kept: None,
        making: am.making.take(),
        wrote: am.wrote || am.code.ran_code,
        by_code,
        log: None,
        events: None,
        ws: None,
        rendered: None,
        fills: crate::instance::fills::Fills::default(),
    }
}

/// What follows every call whose code ran (`triggerEventAndSaveLog`) : what the code logged is kept for who
/// asks for it, and the call is over for the tracking of the calls of its request.
async fn close(app: &Arc<App>, am: &Common) {
    crate::logs::keep_of(app, am, &am.code.headers).await;
    app.cycles.leave(&am.cycle_id(), &am.code.tracked);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_cut_into_its_account_and_the_path_of_its_api() {
        assert_eq!(split_path("test/hello"), ("test".to_owned(), "/hello".to_owned()));
        assert_eq!(split_path("test/a/b?x"), ("test".to_owned(), "/a/b?x".to_owned()));
        assert_eq!(split_path("test/"), ("test".to_owned(), "/".to_owned()));
        // Without a second part the last letter is taken for it, as JavaScript cuts.
        assert_eq!(split_path("test"), ("tes".to_owned(), "t".to_owned()));
        assert_eq!(split_path("/x/y"), ("/x".to_owned(), "/y".to_owned()));
        assert_eq!(split_path(""), (String::new(), String::new()));
        assert_eq!(split_path("a"), (String::new(), "a".to_owned()));
    }

    #[test]
    fn the_hooks_before_the_code_are_the_ones_of_the_versions_in_use() {
        let hook = |name: &str| Bson::Document(doc! { "name": name });
        let api = Arc::new(doc! { "versions": [
            { "isActive": true, "preHooks": [hook("a")], "postHooks": [hook("b")] },
            { "isActive": false, "preHooks": [hook("c")], "postHooks": [hook("d")] },
            { "preHooks": [hook("e")] },
        ] });
        let names = |hooks: Vec<Holder<'_>>| -> Vec<String> {
            hooks.iter().map(|hook| hook.document().get_str("name").unwrap_or_default().to_owned()).collect()
        };
        let (pre, post) = hooks_of(&api);
        assert_eq!(names(pre), ["a"]);
        assert_eq!(names(post), ["b", "d"]);
        let none = Arc::default();
        let (pre, post) = hooks_of(&none);
        assert!(pre.is_empty() && post.is_empty());
    }

    #[test]
    fn a_call_is_tracked_under_the_name_of_its_api() {
        assert_eq!(cycle_key("test", "hello"), "CUSTOM_APIS -> test -> hello");
    }

    #[test]
    fn a_path_with_values_takes_them_from_a_path_which_fits() {
        assert_eq!(path_values("/users/:id", "/users/5"), Some(doc! { "id": "5" }));
        assert_eq!(
            path_values("/shops/:shop/orders/:order", "/shops/a b/orders/7"),
            Some(doc! { "shop": "a b", "order": "7" })
        );
        assert_eq!(path_values("/users/:id", "/users"), None, "as many parts");
        assert_eq!(path_values("/users/:id", "/users/5/cards"), None);
        assert_eq!(path_values("/users/:id", "/user/5"), None, "the same text");
        assert_eq!(path_values("/users/:id", "/users/"), None, "a value is not empty");
        assert_eq!(path_values("/users/:tail", "/users/5"), None, "a reserved name is text");
        assert_eq!(path_values("/users/me", "/users/me"), Some(Document::new()), "no value");
        assert!(is_path_name("id") && is_path_name("_x9") && !is_path_name("9x") && !is_path_name("a-b"));
        assert!(!is_path_name("") && !is_path_name("apiPath"));
    }

    #[test]
    fn the_surest_path_wins_and_the_same_request_always_finds_the_same_api() {
        let api = |path: &str| Arc::new(doc! { "path": path, "name": path });
        let path_of = |found: Option<(Arc<Document>, Document)>| {
            found.map(|(api, values)| (api.get_str("path").unwrap_or_default().to_owned(), values))
        };
        let apis = vec![api("/users/:id"), api("/users/me"), api("/users/:id/cards"), api("/:kind/me")];
        assert_eq!(path_of(best_fit(&apis, "/users/me")), Some(("/users/me".to_owned(), Document::new())), "text wins");
        assert_eq!(path_of(best_fit(&apis, "/users/7")), Some(("/users/:id".to_owned(), doc! { "id": "7" })));
        assert_eq!(
            path_of(best_fit(&apis, "/users/7/cards")).map(|(path, _)| path),
            Some("/users/:id/cards".to_owned())
        );
        assert!(best_fit(&apis, "/orders").is_none());
        // Two as sure : the first by its path, whatever their order.
        let tied = vec![api("/a/:x/b"), api("/a/c/:y")];
        let tied_back = vec![api("/a/c/:y"), api("/a/:x/b")];
        assert_eq!(path_of(best_fit(&tied, "/a/c/b")).map(|(path, _)| path), Some("/a/:x/b".to_owned()));
        assert_eq!(path_of(best_fit(&tied_back, "/a/c/b")).map(|(path, _)| path), Some("/a/:x/b".to_owned()));
    }
}
