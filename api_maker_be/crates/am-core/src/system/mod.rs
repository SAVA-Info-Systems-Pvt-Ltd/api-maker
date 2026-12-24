//! The system APIs : `/api/system-api/:apiPath/<name>` (`SystemApi`, `SystemApiCUtils`).
//!
//! What API Maker itself offers an account next to the APIs of its tables : encryption, its secrets, the keys it
//! keeps in the cache, tokens, events. The code of an account reaches the same APIs as `g.sys.system` and
//! `g.sys.cache` ([`call`]).
//!
//! A request which needs what this server does not do is given back untouched ([`Handled::NotDone`], a 501 which
//! says what is missing), and answered with an error which says so for a call of code.

mod apis;
pub(crate) mod at_once;
mod connections;
pub(crate) mod events;
pub(crate) mod external;
mod generators;
pub mod indexes;
pub(crate) mod tables;
pub(crate) mod token;
mod ws;

use std::sync::Arc;

use am_meta::Is;
use am_value::js::value::{is_nullish, is_truthy};
use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;

use crate::app::{App, collection};
use crate::cache;
use crate::consts::{AccessType, ApiCategory, header, status};
use crate::error::{Exception, Outcome, ResponseError, Thrown};
use crate::instance::hooks::{self, Coded, Hooks, Query};
use crate::instance::{Done, Failure, Given, Handled, access, context, fill, set_execution_time, shape};
use crate::messages::{message, message_with};
use crate::request::{Api, ApiRequest, Common, Sender};
use crate::response::{self, ByCode, Envelope, Failed, Slot};
use crate::validation;

/// A system API (`EAPIId`, the ones below `/api/system-api`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SystemApi {
    #[allow(missing_docs, reason = "the names say what they are")]
    EncryptData,
    #[allow(missing_docs, reason = "the names say what they are")]
    DecryptData,
    #[allow(missing_docs, reason = "the names say what they are")]
    HashData,
    #[allow(missing_docs, reason = "the names say what they are")]
    GetToken,
    #[allow(missing_docs, reason = "the names say what they are")]
    CallExternalApi,
    #[allow(missing_docs, reason = "the names say what they are")]
    ExecutePlainQuery,
    #[allow(missing_docs, reason = "the names say what they are")]
    GetSecret,
    #[allow(missing_docs, reason = "the names say what they are")]
    GetRedisKey,
    #[allow(missing_docs, reason = "the names say what they are")]
    SetRedisKey,
    #[allow(missing_docs, reason = "the names say what they are")]
    RemoveRedisKey,
    #[allow(missing_docs, reason = "the names say what they are")]
    ResetRedisCacheDb,
    #[allow(missing_docs, reason = "the names say what they are")]
    ResetRedisCacheCustomApis,
    #[allow(missing_docs, reason = "the names say what they are")]
    ResetRedisCacheSystemApis,
    #[allow(missing_docs, reason = "the names say what they are")]
    GetTableMeta,
    #[allow(missing_docs, reason = "the names say what they are")]
    CreateIndexes,
    #[allow(missing_docs, reason = "the names say what they are")]
    DropIndexes,
    #[allow(missing_docs, reason = "the names say what they are")]
    GetIndexes,
    #[allow(missing_docs, reason = "the names say what they are")]
    EmitEvent,
    #[allow(missing_docs, reason = "the names say what they are")]
    EmitEventWs,
    #[allow(missing_docs, reason = "the names say what they are")]
    IsValidDataForTable,
    #[allow(missing_docs, reason = "the names say what they are")]
    IsValidDataForCustomApi,
    #[allow(missing_docs, reason = "the names say what they are")]
    IsValidConnectionString,
}

/// What is the same for every system API, by API : its id, the end of its path, the name the admin panel shows,
/// the validation of its body, and the name code calls it by.
const TABLE: [(SystemApi, &str, &str, &str, &str, &str); 22] = {
    use SystemApi as A;
    [
        (A::EncryptData, "ENCRYPT_DATA", "/encrypt-data", "Encrypt data", "", "system.encrypt"),
        (A::DecryptData, "DECRYPT_DATA", "/decrypt-data", "Decrypt data", "", "system.decrypt"),
        (A::HashData, "HASH_DATA", "/hash-data", "Hash data", "", "system.hash"),
        (A::GetToken, "GET_TOKEN", "/token", "Get token", "", "system.getToken"),
        (
            A::CallExternalApi,
            "CALL_EXTERNAL_API",
            "/call-external-api",
            "Call external API",
            "",
            "system.callExternalApi",
        ),
        (
            A::ExecutePlainQuery,
            "EXECUTE_PLAIN_QUERY",
            "/execute-plain-query",
            "Execute plain query",
            "",
            "system.executeQuery",
        ),
        (A::GetSecret, "GET_SECRET", "/get-secret-by-name", "Get secret key-keys", "GetSecretKeys", "system.getSecret"),
        (A::GetRedisKey, "GET_REDIS_KEY", "/get-redis-key", "Get redis key-keys", "GetRedisKeys", "cache.getKey"),
        (A::SetRedisKey, "SET_REDIS_KEY", "/set-redis-key", "Set redis key-keys", "SetRedisKeys", "cache.setKey"),
        (
            A::RemoveRedisKey,
            "REMOVE_REDIS_KEY",
            "/remove-redis-key",
            "Remove redis key-keys",
            "RemoveRedisKeys",
            "cache.removeKey",
        ),
        (
            A::ResetRedisCacheDb,
            "RESET_REDIS_CACHE_DB",
            "/reset-redis-cache-db",
            "Reset database cache",
            "ResetRedisCacheDB",
            "cache.resetCacheDB",
        ),
        (
            A::ResetRedisCacheCustomApis,
            "RESET_REDIS_CACHE_CUSTOM_APIS",
            "/reset-redis-cache-custom-apis",
            "Reset custom apis cache",
            "ResetRedisCacheCustomAndSystemApis",
            "cache.resetCacheCustomApis",
        ),
        (
            A::ResetRedisCacheSystemApis,
            "RESET_REDIS_CACHE_SYSTEM_APIS",
            "/reset-redis-cache-system-apis",
            "Reset system apis cache",
            "ResetRedisCacheCustomAndSystemApis",
            "cache.resetCacheSystemApis",
        ),
        (
            A::GetTableMeta,
            "GET_TABLE_META",
            "/get-table-meta",
            "Get table meta data",
            "GetTableMeta",
            "system.getTableMeta",
        ),
        (
            A::CreateIndexes,
            "CREATE_INDEXES",
            "/create-indexes",
            "Create indexes",
            "CreateIndexes",
            "system.createIndexes",
        ),
        (A::DropIndexes, "DROP_INDEXES", "/drop-indexes", "Drop indexes", "DropIndexes", "system.dropIndexes"),
        (A::GetIndexes, "GET_INDEXES", "/get-indexes", "Get indexes", "GetIndexes", "system.getIndexes"),
        (A::EmitEvent, "EMIT_EVENT", "/emit-event", "Emit event", "EmitEvent", "system.emitEvent"),
        (A::EmitEventWs, "EMIT_EVENT_WS", "/emit-event-ws", "Emit event WS", "EmitEventWS", "system.emitEventWS"),
        (
            A::IsValidDataForTable,
            "IS_VALID_DATA_FOR_TABLE",
            "/is-valid-data-for-table",
            "Is valid data for table",
            "IsValidDataForTable",
            "system.isValidDataForTable",
        ),
        (
            A::IsValidDataForCustomApi,
            "IS_VALID_DATA_FOR_CUSTOM_API",
            "/is-valid-data-for-custom-api",
            "Is valid data for custom API",
            "IsValidDataForCustomApi",
            "system.isValidDataForCustomAPI",
        ),
        (
            A::IsValidConnectionString,
            "IS_VALID_CONNECTION_STRING",
            "/is-valid-connection-string",
            "Is valid connection string",
            "IsValidConnectionString",
            "system.isValidConnectionString",
        ),
    ]
};

impl SystemApi {
    fn row(self) -> &'static (Self, &'static str, &'static str, &'static str, &'static str, &'static str) {
        TABLE.iter().find(|row| row.0 == self).unwrap_or(&TABLE[0])
    }

    /// The id of the API (`EAPIId`) : `ENCRYPT_DATA`.
    #[must_use]
    pub fn id(self) -> &'static str {
        self.row().1
    }

    /// What the path of the API ends with (`EApiPaths`) : `/encrypt-data`.
    #[must_use]
    pub fn path(self) -> &'static str {
        self.row().2
    }

    /// The name of the API as the admin panel and the messages show it (`EAPIIdToName`).
    #[must_use]
    pub fn name(self) -> &'static str {
        self.row().3
    }

    /// The validation of the body of the API, for the ones which have one.
    #[must_use]
    pub fn validation(self) -> Option<&'static str> {
        Some(self.row().4).filter(|name| !name.is_empty())
    }

    /// Every one of them.
    #[cfg(test)]
    pub(crate) fn all() -> Vec<Self> {
        TABLE.iter().map(|row| row.0).collect()
    }

    /// The API of an id (`EAPIId`) : `ENCRYPT_DATA`.
    #[must_use]
    pub fn of_id(id: &str) -> Option<Self> {
        TABLE.iter().find(|row| row.1 == id).map(|row| row.0)
    }

    /// The API a path below `/api/system-api/:apiPath` ends with.
    #[must_use]
    pub fn of_path(tail: &str) -> Option<Self> {
        TABLE.iter().find(|row| row.2 == tail).map(|row| row.0)
    }

    /// The API code calls as `g.sys.<name>` : `system.encrypt`, `cache.getKey`.
    #[must_use]
    pub fn of_call(name: &str) -> Option<Self> {
        TABLE.iter().find(|row| row.5 == name).map(|row| row.0)
    }

    /// Whether an answer of the API can be given again (`enableCaching`) : the one of an API which does something can not, it
    /// would not be done again. Nor can a token, which ends one day, and the value of a key, which is read from where the
    /// answer would be kept.
    #[must_use]
    pub fn can_be_kept(self) -> bool {
        match self {
            Self::EncryptData
            | Self::DecryptData
            | Self::HashData
            | Self::CallExternalApi
            | Self::GetSecret
            | Self::GetTableMeta
            | Self::GetIndexes
            | Self::IsValidDataForTable
            | Self::IsValidDataForCustomApi
            | Self::IsValidConnectionString => true,
            // (What a statement does says its text : [`crate::instance::statements::begins`].)
            Self::ExecutePlainQuery => true,
            Self::GetToken
            | Self::GetRedisKey
            | Self::SetRedisKey
            | Self::RemoveRedisKey
            | Self::ResetRedisCacheDb
            | Self::ResetRedisCacheCustomApis
            | Self::ResetRedisCacheSystemApis
            | Self::CreateIndexes
            | Self::DropIndexes
            | Self::EmitEvent
            | Self::EmitEventWs => false,
        }
    }

    /// The API the admin panel shows under this name (`getSystemAPIMapByName`) : `Hash data`.
    #[must_use]
    pub fn of_name(name: &str) -> Option<Self> {
        TABLE.iter().find(|row| row.3 == name).map(|row| row.0)
    }
}

/// What a call of a system API gave.
enum Ran {
    Done(Box<Done>),
    /// A file which is the answer of the request : the one a caller asked `callExternalApi` to download.
    File(Box<crate::files::Sending>),
    NotDone(&'static str),
}

/// Who a system API runs for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum For {
    /// A caller over HTTP, who is sent the answer.
    Caller,
    /// Code of an account, which is given the answer.
    Code,
}

/// Answers a request for a system API.
pub async fn handle(app: &Arc<App>, request: ApiRequest, api: SystemApi) -> Handled {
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
    match run(app, request, api, For::Caller).await {
        Ran::File(sending) => Handled::File(sending),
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

/// Calls a system API for code of an account (`g.sys.system`, `g.sys.cache`). The answer goes the way of every
/// answer, only that nothing is sent : the code is given the envelope, or the text the answer is.
///
/// # Errors
///
/// [`Thrown::NotDone`] when the call needs something this server does not do.
pub async fn call(app: &Arc<App>, request: ApiRequest, api: SystemApi) -> Outcome<Given> {
    let wanted = request.header(header::CONTENT_TYPE_RESPONSE).map(str::to_owned);
    match run(app, request, api, For::Code).await {
        Ran::Done(done) => Ok(done.into_given(app, wanted.as_deref()).await),
        // Nothing is sent to code : it is given what the API answered, and never a file.
        Ran::File(_) => Err(Thrown::exception("A file is no answer for a call of code.")),
        Ran::NotDone(what) => Err(Thrown::NotDone(what)),
    }
}

/// The name a system API is tracked under : the emit API with the event it is asked for, so that an event whose
/// listener emits another event is no cycle.
fn tracked_name(api: SystemApi, body: &Bson) -> String {
    if api != SystemApi::EmitEvent {
        return api.name().to_owned();
    }
    let event = body.as_document().and_then(|body| body.get("name"));
    format!("{} : {}", api.name(), event.map_or_else(|| "undefined".to_owned(), am_value::js::value::to_text))
}

/// The key the API of a request is tracked under.
fn tracked_key(am: &Common) -> String {
    cycle_key(am.base_param("apiPath"), am.code.tracked.as_deref().unwrap_or(&am.api.name))
}

/// The name a system API goes by in the tracking of the calls of a request (`getSystemApiCycleKey`).
fn cycle_key(api_path: &str, name: &str) -> String {
    format!("SYSTEM_APIS -> {api_path} -> {name}")
}

/// Runs a system API.
fn run(app: &Arc<App>, mut request: ApiRequest, api: SystemApi, runs_for: For) -> BoxFuture<'_, Ran> {
    Box::pin(async move {
        app.cycles.hold(&request.cycle_id());
        let ran = match filled(app, &mut request, api).await {
            Filled::NotDone(what) => Ran::NotDone(what),
            Filled::Answered(done) => Ran::Done(done),
            Filled::Ready(mut am) => {
                let result = answer(app, &mut request, &mut am, api).await;
                // The file a caller asked another server for (`download`) is the answer itself : it goes out as it
                // is, and nothing is written or kept, as for the file a custom API answers with.
                let file = match (&result, runs_for, api) {
                    (Ok(envelope), For::Caller, SystemApi::CallExternalApi) => {
                        external::downloaded(&crate::files::folder_of(&app.settings.app_root), envelope.get("data"))
                            .await
                    }
                    _ => None,
                };
                match (file, result) {
                    (Some(sending), _) => {
                        crate::logs::keep_of(app, &am, &am.code.headers).await;
                        app.cycles.leave(&am.cycle_id(), &tracked_key(&am));
                        Ran::File(Box::new(sending))
                    }
                    // What changed a database, or ran code of the account, is never done twice.
                    (None, Err(failure))
                        if matches!(failure.thrown, Thrown::NotDone(_)) && !am.code.ran_code && !am.wrote =>
                    {
                        app.cycles.leave(&am.cycle_id(), &tracked_key(&am));
                        let Thrown::NotDone(what) = failure.thrown else { unreachable!("matched just above") };
                        Ran::NotDone(what)
                    }
                    (None, result) => {
                        let mut done = end(app, &mut am, api, result).await;
                        // The secret API writes its answer itself, and leaves no entry in the logs.
                        if api != SystemApi::GetSecret {
                            done.events = events::Trigger::of(&am, || None);
                            done.ws = crate::ws::Tell::of(&am);
                            done.log = crate::logs::begin(app, &request, &am, None, true).await;
                            if let Some(draft) = &mut done.log
                                && let Some(left) = apis::body_left(api, &am, &request.body)
                            {
                                draft.body_became(&left);
                            }
                        }
                        Ran::Done(Box::new(done))
                    }
                }
            }
        };
        app.cycles.release(&request.cycle_id());
        ran
    })
}

/// What [`filled`] found.
enum Filled {
    Ready(Box<Common>),
    Answered(Box<Done>),
    NotDone(&'static str),
}

/// Finds out who sends the request and whether it may call the API (`FillDataUtils.fillData`, for system APIs).
async fn filled(app: &Arc<App>, request: &mut ApiRequest, api: SystemApi) -> Filled {
    let early = |thrown: Thrown| Filled::Answered(Box::new(fill::early_answer(thrown)));
    // The `authorization` header is the one of the admin panel.
    if let Err(refused) = fill::admin_panel(app, request).await {
        return Filled::Answered(refused);
    }
    // A call the code of a run of the admin panel made belongs to the run.
    request.internals.code_exec_id = fill::code_run_of(request);
    let api_path = request.param("apiPath").unwrap_or_default().to_owned();
    request.params.insert("reqMethod", request.method.to_uppercase());

    let user = match app.account_of_path(&api_path).await {
        Ok(Some(user)) => user,
        Ok(None) => {
            let message = message_with("AM_00099", &[("value", &api_path)]);
            return early(Thrown::bad_request(message));
        }
        Err(thrown) => return early(thrown),
    };
    let Ok(user_id) = user.get_object_id("_id") else { return Filled::NotDone("account without an id") };
    let secret = match context::default_secret(app, user_id).await {
        Ok(secret) => secret,
        Err(thrown) => return early(thrown),
    };
    if let Err(thrown) = fill::check_allowed_origin(request, &user) {
        return early(thrown);
    }

    // The settings and the hooks of the API. The description of the API takes the settings whatever their
    // state, the request only the ones which are in use.
    let in_use = [("active", Is::Flag(true)), ("apiId", Is::Text(api.id())), ("user", Is::Id(user_id))];
    let read = async {
        let described = app.find_one_by(collection::SYSTEM_API_SETTINGS, &in_use[1..]).await?;
        // (There are none, nearly always, or they are in use : then these are the ones of the request, too.)
        let settings = match &described {
            Some(settings) if settings.get("active") != Some(&Bson::Boolean(true)) => {
                app.find_one_by(collection::SYSTEM_API_SETTINGS, &in_use).await?
            }
            same => same.clone(),
        };
        let hooks = app.find_one_by(collection::SYSTEM_API_HOOKS, &in_use).await?;
        Outcome::Ok((described, settings, hooks))
    };
    let (described, settings, api_hooks) = match read.await {
        Ok(found) => found,
        Err(thrown) => return early(thrown),
    };
    let access_of = |settings: Option<&Arc<Document>>| {
        settings.and_then(|settings| settings.get_str("apiAccessType").ok()).and_then(AccessType::parse)
    };
    // The API which gives tokens is open to everybody, unless its settings say who may call it.
    let default = if api == SystemApi::GetToken { AccessType::Public } else { AccessType::NoAccess };
    let described_access = access_of(described.as_ref()).unwrap_or(default);
    let asks_for_providers = settings
        .as_ref()
        .is_some_and(|settings| matches!(settings.get("authProviders"), Some(Bson::Array(_) | Bson::String(_))));
    let access_type = match &settings {
        Some(_) if asks_for_providers => access_of(settings.as_ref()).unwrap_or(AccessType::NoAccess),
        Some(_) if api == SystemApi::GetToken => AccessType::Public,
        Some(_) => access_of(settings.as_ref()).unwrap_or(AccessType::NoAccess),
        None => default,
    };
    let truthy = |name: &str| settings.as_ref().and_then(|settings| settings.get(name)).is_some_and(is_truthy);
    // The answers of the API are kept for a while.
    let keeps_answers = truthy("enableCaching") && api.can_be_kept();
    if keeps_answers && let Some(what) = app.answers.unavailable() {
        return Filled::NotDone(what);
    }
    // An API which only takes what was sent encrypted. A call API Maker makes itself sends nothing that way.
    let only_encrypted = truthy("acceptOnlyEncryptedData") && !request.internals.is_internal_api_call;
    let hooks = Hooks { api: api_hooks, ..Hooks::default() };
    let triggers = match fill::needs_more_of(app, &user, &triggers_of(api)).await {
        Ok(fill::Needed::Ready { events }) => events,
        Ok(fill::Needed::NotDone(what)) => return Filled::NotDone(what),
        Err(thrown) => return early(thrown),
    };
    let sent_event = ws_event_of(app, user_id, api).await;
    // The clients of the web socket event of the API are told once it answered.
    let ws_event = match sent_event {
        Ok(None) => None,
        Ok(Some(_)) => Some(crate::ws::keys::Event {
            kind: "SYSTEM_APIS".to_owned(),
            api_name: api.id().to_owned(),
            ..crate::ws::keys::Event::default()
        }),
        Err(thrown) => return early(thrown),
    };

    let request_id = request.request_id.clone();
    // The event is named by the body, which the Node.js backend reads before it knows that there is one.
    if api == SystemApi::EmitEvent && is_nullish(&request.body) {
        let found = if matches!(request.body, Bson::Null) { "null" } else { "undefined" };
        let message = format!("Cannot read properties of {found} (reading 'name')");
        let mut exception = crate::error::Exception::new(message.clone());
        exception.stack = Some(format!("TypeError: {message}"));
        return early(Thrown::Exception(Box::new(exception)));
    }
    let tracked = tracked_name(api, &request.body);
    if let Err(thrown) = app.cycles.enter(&request.cycle_id(), &cycle_key(&api_path, &tracked)) {
        return early(thrown);
    }
    let mut am = Box::new(Common {
        api_category: ApiCategory::SystemApis,
        secret,
        internals: request.internals.clone(),
        meta: doc! { "executionTime": "0ms", "executionTimeMS": 0 },
        is_having_meta_header: request.header_is_true(header::META),
        base_params: request.params.clone(),
        user,
        api: Api {
            id: api.id().to_owned(),
            name: api.name().to_owned(),
            unique_id: api.id().to_owned(),
            collection_id: String::new(),
            schema_type: "",
            modifies_data: false,
            access_type: described_access,
            instance_name: String::new(),
            database_name: String::new(),
            collection_name: String::new(),
            url: format!("/system-api/{api_path}{}", api.path()),
            request_method: "POST",
        },
        api_user: None,
        api_settings: settings.clone().unwrap_or_default(),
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
        hooks,
        code: Coded::default(),
        functions: crate::functions::Place::of(request.there.clone()),
    });
    am.code.tracked = Some(tracked);
    am.code.triggers = triggers;
    am.code.ws_event = ws_event;

    let leave = |app: &App, am: &Common| app.cycles.leave(&am.cycle_id(), &tracked_key(am));
    // What the caller sent encrypted is read once the caller was checked.
    let checked = match access::check(app, request, &mut am).await {
        Ok(access::Checked::Allowed) => {
            crate::payload::read(app, request, &am, only_encrypted).map(|()| access::Checked::Allowed)
        }
        other => other,
    };
    match checked {
        Ok(access::Checked::Allowed) => {
            // A statement of somebody who went elsewhere (`USE two`) reads there what others do not, and so does the code
            // which runs for them : they are given nothing which was kept for others, and nobody is given their answer.
            let sender = || Some(am.internals.sender.unwrap_or_else(|| Sender::of_caller(request)));
            let reads_there =
                matches!(api, SystemApi::ExecutePlainQuery | SystemApi::EmitEvent) || fill::runs_hooks(&am);
            if reads_there && crate::engine::is_away(sender) {
                am.is_caching_enabled = false;
            }
            if !am.is_caching_enabled {
                return Filled::Ready(am);
            }
            // What was kept for this request is the answer, unless the caller wants it made anew.
            let (kept_under, anew) = (cache::system_key(&am, request, api.id()), cache::resets(request, false));
            match app.answers.look_up_for(kept_under, anew, true, am.internals.made_of.as_ref()).await {
                cache::Looked::Kept(kept) => {
                    leave(app, &am);
                    let mut done = Done::kept(kept, am.request_id.clone());
                    done.events = events::Trigger::of(&am, || None);
                    done.ws = crate::ws::Tell::of(&am);
                    done.log = crate::logs::begin(app, request, &am, None, false).await;
                    return Filled::Answered(Box::new(done));
                }
                cache::Looked::Nothing(making) => am.making = Some(making),
            }
            Filled::Ready(am)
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

/// A system API in the words of the events which are triggered by the APIs they name (`triggerOnApis`).
fn triggers_of(api: SystemApi) -> [(&'static str, Is<'static>); 2] {
    [("triggerOnApis.apiCategory", Is::Text("SYSTEM_APIS")), ("triggerOnApis.systemApiName", Is::Text(api.id()))]
}

/// The web socket event of a system API of an account, when it has one : its clients are told of every answer of the
/// API.
async fn ws_event_of(app: &App, user: bson::oid::ObjectId, api: SystemApi) -> Outcome<Option<Arc<Document>>> {
    let of_api =
        [("apiCategory", Is::Text("SYSTEM_APIS")), ("systemApiName", Is::Text(api.id())), ("user", Is::Id(user))];
    app.find_one_by(collection::WEB_SOCKET_EVENTS, &of_api).await
}

/// Runs the API between its hooks, and makes the envelope of what it gave (`genericSystemApiCall`,
/// `getSecretByName`).
async fn answer(
    app: &Arc<App>,
    request: &mut ApiRequest,
    am: &mut Common,
    api: SystemApi,
) -> Result<Envelope, Box<Failure>> {
    request.headers.insert(header::REQUEST_ID, am.request_id.clone());
    // What the code of the API finds in `g.res` before it ran : the secret API starts with nothing, the others
    // with no errors and no warnings. An answer which failed names its warnings when there is such a list.
    if api != SystemApi::GetSecret {
        am.code.res.insert("errors", Vec::<Bson>::new());
        am.code.res.insert("warnings", Vec::<Bson>::new());
    }
    // `reqBody ?? {}` : an empty text, `0` and `false` are what the caller sent.
    if is_nullish(&request.body) {
        request.body = Bson::Document(Document::new());
    }
    let mut output = match hooks::before(app, request, am, Query::Sent).await? {
        Some(answer) => answer,
        None => {
            let made = async {
                // The secret API validates its body once it found its secret.
                if api != SystemApi::GetSecret
                    && let Some(name) = api.validation()
                {
                    validation::validate(name, &request.body, false).map_err(Thrown::validation)?;
                }
                let started = crate::instance::now_millis();
                let made = apis::run(app, request, am, api).await;
                am.db_query_execution_time_ms += crate::instance::now_millis() - started;
                made
            };
            let mut made = made.await.map_err(|thrown| failure_of(am, api, thrown))?;
            hooks::after(app, request, am, Query::Sent, &mut made, &mut Slot::Absent).await?;
            made
        }
    };
    if api != SystemApi::GetSecret {
        output = shape::flat(output, request.header(header::RESPONSE_OBJECT_TYPE));
        if let Some(case) = request.header(header::RESPONSE_CASE).and_then(shape::Case::parse) {
            shape::change_case(&mut output, case);
        }
    }
    let of_code = |name: &str| am.code.res.get_array(name).map(Vec::as_slice).unwrap_or_default();
    let warnings: Vec<ResponseError> = of_code("warnings").iter().filter_map(Bson::as_document).cloned().collect();
    let mut envelope = response::success(Slot::Value(output), Slot::Absent, of_code("logs"), &am.meta, &warnings);
    if api != SystemApi::GetSecret {
        if am.is_having_meta_header {
            let ran_by = am.code.res.get("runBy").cloned().unwrap_or(Bson::Undefined);
            am.meta.insert("runBy", ran_by);
        }
        let arrived = am.request_time;
        set_execution_time(&mut am.meta, arrived);
        envelope.insert("meta", am.meta.clone());
    }
    // The caller who asks for the data encrypted gets it so, as from every other kind of API.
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
    Ok(envelope)
}

/// What an API threw, as its answer has it : errors for the client as they are, anything else as one error
/// which says what happened.
fn failure_of(am: &Common, api: SystemApi, thrown: Thrown) -> Box<Failure> {
    let warnings = am.code.res.get("warnings").filter(|warnings| !matches!(warnings, Bson::Undefined));
    let warnings = warnings.cloned().map_or(Slot::Absent, Slot::Value);
    let thrown = match thrown {
        Thrown::Exception(exception) => {
            let Exception { message, stack, .. } = *exception;
            let mut error = doc! { "code": status::INTERNAL_SERVER_ERROR, "message": message };
            if api == SystemApi::GetSecret {
                // The error itself is written twice more : an error of JavaScript is an empty object as JSON.
                error.insert("systemMessage", Document::new());
                error.insert("value", Document::new());
            } else {
                error.insert("stack", stack.map_or(Bson::Undefined, Bson::String));
            }
            Thrown::Errors(vec![error])
        }
        other => other,
    };
    // What was made before the error is answered with it (`getErrorResponse` with `sandboxRes.output`).
    let made = am.code.res.get("output").filter(|output| !matches!(output, Bson::Undefined));
    let data = made.cloned().map_or(Slot::Absent, Slot::Value);
    Box::new(Failure { thrown, data, warnings, total_count: Slot::Absent })
}

/// Makes the envelope of a call and does what follows every call (`apiCallEndCommon`).
async fn end(app: &Arc<App>, am: &mut Common, api: SystemApi, result: Result<Envelope, Box<Failure>>) -> Done {
    let mut envelope = match result {
        Ok(envelope) => envelope,
        Err(failure) => {
            let Failure { thrown, data, warnings, total_count } = *failure;
            // The secret API writes its answer itself, with the place of the logs in it.
            let logs = if api == SystemApi::GetSecret { Slot::NULL } else { Slot::Absent };
            let with = Failed { data, logs, warnings, total_count };
            let thrown = match thrown {
                Thrown::NotDone(what) => {
                    tracing::error!(api = api.id(), what, "a system API whose code ran needs what is not done here");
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
    // What the code of the account logged goes to the log of the request, not to the caller. The secret API
    // answers without that step.
    if api != SystemApi::GetSecret {
        envelope.remove("logs");
    }
    crate::logs::keep_of(app, am, &am.code.headers).await;
    // What the code of the account decided about the answer itself (`writeResponse`). The secret API writes
    // the status the code named into its answer before that, whoever is in charge of the answer.
    let by_code = ByCode::of(&am.code.res);
    if api == SystemApi::GetSecret
        && let Some(status) = &by_code.status
    {
        envelope.insert("statusCode", status.clone());
    }
    app.cycles.leave(&am.cycle_id(), &tracked_key(am));
    Done {
        envelope,
        raw: None,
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

/// The error of a value an API refuses (`ErrorUtils.invalidValue`).
fn invalid_value(field: &str, id: &str, algorithm: &str) -> ResponseError {
    let text = message_with(id, &[("field", field), ("algorithm", algorithm)]);
    doc! { "type": "invalidValue", "field": field, "message": text, "code": status::BAD_REQUEST }
}

/// The message of an error without parts.
fn plain(id: &str) -> String {
    message(id, &[])
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_api_has_its_own_id_path_and_name_and_a_known_validation() {
        let ids: HashSet<&str> = TABLE.iter().map(|row| row.1).collect();
        let paths: HashSet<&str> = TABLE.iter().map(|row| row.2).collect();
        let calls: HashSet<&str> = TABLE.iter().map(|row| row.5).collect();
        assert_eq!((ids.len(), paths.len(), calls.len()), (22, 22, 22));
        for (api, id, path, name, _, call) in TABLE {
            assert_eq!((api.id(), api.path(), api.name()), (id, path, name));
            assert_eq!(SystemApi::of_path(path), Some(api));
            assert_eq!(SystemApi::of_call(call), Some(api));
            if let Some(validation) = api.validation() {
                assert!(crate::validation::is_known(validation), "{id} : {validation}");
            }
        }
        assert_eq!(SystemApi::of_path("/nothing"), None);
        assert_eq!(SystemApi::of_call("system.nothing"), None);
        assert_eq!(SystemApi::EncryptData.validation(), None);
        assert_eq!(cycle_key("test", "Hash data"), "SYSTEM_APIS -> test -> Hash data");
    }

    /// The settings of a request are the ones which are in use, wherever they are among the others.
    #[tokio::test]
    async fn settings_which_are_not_in_use_are_not_the_ones_of_a_request() {
        let Some((app, _root)) = crate::testing::app_on_store_with("system_settings", &[]).await else { return };
        let user = bson::oid::ObjectId::new();
        let store = async |collection: &str, documents: Vec<Document>| {
            let into = app.meta.database().collection::<Document>(collection);
            into.delete_many(doc! {}).await.expect("emptied");
            into.insert_many(documents).await.expect("stored");
            app.meta.cache().invalidate(collection);
        };
        let secret = doc! { "user": user, "name": "main", "isDefault": true, "active": true, "secret": {} };
        store(collection::USERS, vec![doc! { "_id": user, "apiPath": "shop", "active": true }]).await;
        store(collection::SECRETS, vec![secret]).await;
        let status = async || {
            let request = ApiRequest {
                method: "POST".to_owned(),
                url: "/api/system-api/shop/is-valid-connection-string".to_owned(),
                params: doc! { "apiPath": "shop" },
                body: Bson::Document(Document::new()),
                request_id: uuid::Uuid::new_v4().to_string(),
                ..ApiRequest::default()
            };
            match Box::pin(handle(&app, request, SystemApi::IsValidConnectionString)).await {
                Handled::Answer(answer) => answer.status,
                other => panic!("{other:?}"),
            }
        };
        let settings = |active: Bson| {
            let id = SystemApi::IsValidConnectionString.id();
            doc! { "user": user, "apiId": id, "active": active, "apiAccessType": "IS_PUBLIC" }
        };
        // (What an open API answers for an empty body is no matter here : it lets the caller in.)
        let refused = status().await;
        assert!([401, 403].contains(&refused), "nobody said who may call it : {refused}");
        for active in [Bson::Boolean(false), Bson::Null, Bson::Int32(1), Bson::String("true".to_owned())] {
            store(collection::SYSTEM_API_SETTINGS, vec![settings(active.clone())]).await;
            assert_eq!(status().await, refused, "active : {active}");
        }
        store(collection::SYSTEM_API_SETTINGS, vec![settings(Bson::Boolean(true))]).await;
        let let_in = status().await;
        assert!(![401, 403].contains(&let_in), "{let_in}");
        store(
            collection::SYSTEM_API_SETTINGS,
            vec![settings(Bson::Boolean(false)), settings(Bson::Null), settings(Bson::Boolean(true))],
        )
        .await;
        assert_eq!(status().await, let_in, "the third ones are in use");
    }
}
