//! The entry a request leaves in the logs of its account (`LogUtils.saveLog`).
//!
//! An entry is begun when the API is over ([`Draft::of`]) : what the request was and what is known about it. It
//! is finished once its answer is written ([`Draft::finished`]) : how it ended, and the headers and the size of
//! the answer. The fields are in the order of the model of the Node.js backend, which is the order they are
//! stored in.

use std::sync::Arc;

use am_value::js::value::{is_truthy, to_number, to_text};
use bson::oid::ObjectId;
use bson::{Bson, Document};

use super::profile::{self, Asked};
use crate::app::App;
use crate::consts::{ApiCategory, header};
use crate::request::{AmData, ApiRequest, Common};

/// The table of an API of a table, as an entry names it.
#[derive(Debug, Clone)]
struct OfTable {
    /// The name of the instance.
    instance: String,
    /// The database and the table, as the request went on with them.
    database: String,
    table: String,
    /// The names the API itself goes by : a profile lists those.
    listed: (String, String, String),
    unique_id: String,
}

/// What code sees of a request, written with it : its body and its query (`sandboxReq`).
#[derive(Debug, Clone)]
pub(crate) struct Seen {
    /// `g.req.body`
    pub body: Bson,
    /// `g.req.query`
    pub query: Bson,
}

/// An entry which waits for the answer of its request.
#[derive(Debug, Clone)]
pub struct Draft {
    profile: Arc<Document>,
    category: ApiCategory,
    server: String,
    url: String,
    method: String,
    table: Option<OfTable>,
    api_name: String,
    api_id: String,
    /// For a call of the emit API : the event it emitted, or no name when there was none.
    event: Option<String>,
    api_user: String,
    access_type: &'static str,
    payload: Option<String>,
    headers: Document,
    query: Option<String>,
    meta: Document,
    logs: String,
    user: ObjectId,
    request_id: String,
    request_time: i64,
    /// How long the code of the request waited for its sandboxes.
    waited_ms: u64,
    sent_length: Option<f64>,
    client_ip: Option<String>,
    /// Where the request says it came from (`x-forwarded-for`).
    forwarded: Option<String>,
    user_agent: Option<String>,
    caching: bool,
    /// The headers the code of the account gave the answer (`g.res.headers`), as it gave them.
    code_headers: Document,
    /// The request of the admin panel : its entry is written before its answer goes out.
    from_admin_panel: bool,
    /// A call of code of the account : nothing is sent.
    from_code: bool,
}

/// How a request was answered.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Answered<'a> {
    /// With an object : the envelope of the API, or what the code of a custom API returned as its answer.
    Object(&'a Document),
    /// With a text : another kind of content, or an answer which was kept.
    Text(&'a str),
    /// With bytes (an image) : an object of JavaScript which says nothing about itself.
    Bytes(&'a [u8]),
    /// With what the code of a custom API returned as its whole answer and is neither : a list, a number,
    /// `null`, nothing.
    Value(&'a Bson),
}

impl Answered<'_> {
    /// The answer as a value : what an event the API triggers is given as its data.
    pub(crate) fn value(&self) -> Bson {
        match self {
            Self::Object(object) => Bson::Document((*object).clone()),
            Self::Text(text) => Bson::String((*text).to_owned()),
            Self::Bytes(bytes) => {
                Bson::Binary(bson::Binary { subtype: bson::spec::BinarySubtype::Generic, bytes: bytes.to_vec() })
            }
            Self::Value(value) => (*value).clone(),
        }
    }
}

/// An event an API triggered, for the entry it leaves in the logs (`triggerEvents`).
#[derive(Debug, Clone)]
pub(crate) struct Triggered {
    /// The account.
    pub user: ObjectId,
    /// The name of the event, when it was found.
    pub event: String,
    /// The id of the request which triggered it.
    pub request_id: String,
    /// What the event was emitted with, as JSON.
    pub payload: String,
    /// The headers its listeners were given.
    pub headers: Document,
    /// What its listeners logged.
    pub logs: String,
    /// When it was emitted, and how long its listeners waited for their sandboxes.
    pub started: i64,
    #[allow(missing_docs, reason = "see started")]
    pub waited_ms: u64,
}

/// A run of a scheduler, for the entry it leaves in the logs (`SchedulerUtils.addScheduler`).
#[derive(Debug, Clone)]
pub(crate) struct Ran {
    /// The account.
    pub user: ObjectId,
    /// The name of the scheduler.
    pub scheduler: String,
    /// The id of the run.
    pub request_id: String,
    /// What the code was given : `g.req.headers`.
    pub headers: Document,
    /// What the code logged.
    pub logs: String,
    /// When it started, and how long it waited for its sandbox.
    pub started: i64,
    #[allow(missing_docs, reason = "see started")]
    pub waited_ms: u64,
}

/// What an entry takes from the answer of its request.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sent<'a> {
    /// The answer.
    pub answered: Answered<'a>,
    /// The status an answer which is a text was kept with.
    pub kept_status: Option<u16>,
    /// The answer was one which was kept.
    pub kept: bool,
    /// The answer was a text before it was written : one which was kept, or what the code of a custom API
    /// returned as its whole answer.
    pub was_text: bool,
    /// The headers the answer names itself : its kind of content, where it came from, the ids. None for a call
    /// API Maker made itself : nothing is written for it.
    pub headers: Option<&'a [(&'static str, String)]>,
    /// The bytes of its body.
    pub length: usize,
}

impl Draft {
    /// The entry of a request, when the default log profile of its account logs its API. `seen` is what code
    /// sees of the request : none for a request which was refused before its API began.
    pub(crate) async fn of(
        app: &App,
        request: &ApiRequest,
        am: &Common,
        table: Option<&AmData>,
        seen: Option<Seen>,
    ) -> Option<Self> {
        let user = am.user_id()?;
        if am.internals.is_internal_api_call {
            return None;
        }
        let profile = super::profile_of(app, am).await?;
        let table = table.map(|table| OfTable {
            instance: table.instance.get_str("name").unwrap_or_default().to_owned(),
            database: am.base_param("dbEnvironment").to_owned(),
            table: am.base_param("collection").to_owned(),
            listed: (am.api.instance_name.clone(), am.api.database_name.clone(), am.api.collection_name.clone()),
            unique_id: am.api.unique_id.clone(),
        });
        let mut draft = Self {
            profile,
            category: am.api_category,
            server: app.settings.internal.be_protocol_host_port.clone(),
            url: request.url.clone(),
            method: request.method.to_uppercase(),
            table,
            api_name: am.api.name.clone(),
            api_id: am.api.id.clone(),
            event: (am.api.id == "EMIT_EVENT").then(|| am.code.event.clone().unwrap_or_default()),
            api_user: String::new(),
            access_type: am.api_access_type.name(),
            payload: None,
            headers: request.headers.clone(),
            query: None,
            meta: am.meta.clone(),
            logs: String::new(),
            user,
            request_id: am.request_id.clone(),
            request_time: am.request_time,
            waited_ms: am.code.waited_ms.saturating_add(am.functions.waited_ms()),
            sent_length: None,
            client_ip: None,
            forwarded: None,
            user_agent: None,
            caching: am.is_caching_enabled,
            code_headers: am.code.res.get_document("headers").cloned().unwrap_or_default(),
            from_admin_panel: am.internals.is_fe_request,
            from_code: am.internals.is_api_request_from_user == Some(false),
        };
        // Whether the API is logged does not depend on how the request ends : only whether its answer is.
        draft.saves(true)?;
        draft.api_user = am
            .api_user
            .as_ref()
            .and_then(|caller| caller.document.get("name"))
            .filter(|name| is_truthy(name))
            .map(to_text)
            .unwrap_or_default();
        if let Some(Seen { body, query }) = seen {
            draft.payload = Some(body).filter(is_truthy).map(|body| am_value::json::to_string(&body));
            draft.query = Some(query).filter(is_truthy).map(|query| am_value::json::to_string(&query));
        }
        if let Ok(lines) = am.code.res.get_array("logs") {
            draft.logs = super::text_of(app, lines).await;
        }
        // The kind of content the code named is noted among the headers of the request (`writeResponse`).
        if let Some(kind) = am.code.res.get("contentType").filter(|kind| is_truthy(kind)) {
            draft.headers.insert(header::CONTENT_TYPE_RESPONSE, kind.clone());
        }
        let sent = |name: &str| request.headers.get(name).filter(|value| is_truthy(value));
        draft.sent_length = sent("content-length").map(to_number).filter(|length| *length > 0.0);
        // A call of code arrives from nowhere.
        let address = Some(request.remote_ip.clone()).filter(|ip| !ip.is_empty() && !draft.from_code);
        draft.forwarded = sent("x-forwarded-for").map(to_text);
        draft.client_ip = address.or_else(|| draft.forwarded.clone());
        draft.user_agent = sent("user-agent").map(|agent| first_units(&to_text(agent), 300));
        Some(draft)
    }

    /// The entry of an event an API triggered, when the default log profile of the account logs the event. No
    /// request arrived for it : the entry has neither an address nor a caller.
    pub(crate) async fn of_triggered(app: &App, triggered: Triggered) -> Option<Self> {
        if !app.logs.is_wanted(app).await {
            return None;
        }
        let draft = Self {
            profile: super::default_profile(app, triggered.user).await?,
            category: ApiCategory::SystemApis,
            server: app.settings.internal.be_protocol_host_port.clone(),
            url: String::new(),
            method: "POST".to_owned(),
            table: None,
            api_name: "Emit event".to_owned(),
            api_id: "EMIT_EVENT".to_owned(),
            event: Some(triggered.event),
            api_user: String::new(),
            access_type: "TOKEN_ACCESS",
            payload: Some(triggered.payload),
            headers: triggered.headers,
            query: None,
            meta: Document::new(),
            logs: triggered.logs,
            user: triggered.user,
            request_id: triggered.request_id,
            request_time: triggered.started,
            waited_ms: triggered.waited_ms,
            sent_length: None,
            client_ip: None,
            forwarded: None,
            user_agent: None,
            caching: false,
            code_headers: Document::new(),
            from_admin_panel: false,
            from_code: false,
        };
        draft.saves(true)?;
        Some(draft)
    }

    /// The entry of a run of a scheduler, when the default log profile of the account logs the scheduler. No
    /// request arrived for it : the entry has neither an address, a method nor a caller.
    pub(crate) async fn of_scheduler(app: &App, ran: Ran) -> Option<Self> {
        if !app.logs.is_wanted(app).await {
            return None;
        }
        let draft = Self {
            profile: super::default_profile(app, ran.user).await?,
            category: ApiCategory::Schedulers,
            server: app.settings.internal.be_protocol_host_port.clone(),
            url: String::new(),
            method: String::new(),
            table: None,
            api_name: ran.scheduler,
            api_id: String::new(),
            event: None,
            api_user: String::new(),
            access_type: "TOKEN_ACCESS",
            // `g.req.body` and `g.req.query` of a run : empty objects.
            payload: Some("{}".to_owned()),
            headers: ran.headers,
            query: Some("{}".to_owned()),
            // `getDummyMetaObject`
            meta: bson::doc! { "executionTime": "0ms", "executionTimeMS": 0 },
            logs: ran.logs,
            user: ran.user,
            request_id: ran.request_id,
            request_time: ran.started,
            waited_ms: ran.waited_ms,
            sent_length: None,
            client_ip: None,
            forwarded: None,
            user_agent: None,
            caching: false,
            code_headers: Document::new(),
            from_admin_panel: false,
            from_code: false,
        };
        draft.saves(true)?;
        Some(draft)
    }

    /// The entry of what a client of a web socket event was told, when the default log profile of the account logs
    /// the event (`saveLog` of a delivery). `event` is the id of the event (`Custom APIs:getOrders`), `started`
    /// when its delivery started. Nothing arrived for it : the entry has neither an address, a method, a caller nor
    /// an id of a request.
    pub(crate) async fn of_ws_event(app: &App, user: ObjectId, event: String, started: i64) -> Option<Self> {
        if !app.logs.is_wanted(app).await {
            return None;
        }
        let draft = Self {
            profile: super::default_profile(app, user).await?,
            category: ApiCategory::WebSocketEvent,
            server: app.settings.internal.be_protocol_host_port.clone(),
            url: String::new(),
            method: String::new(),
            table: None,
            api_name: event,
            api_id: String::new(),
            event: None,
            api_user: String::new(),
            access_type: "TOKEN_ACCESS",
            payload: None,
            headers: Document::new(),
            query: None,
            meta: Document::new(),
            logs: String::new(),
            user,
            request_id: String::new(),
            request_time: started,
            waited_ms: 0,
            sent_length: None,
            client_ip: None,
            forwarded: None,
            user_agent: None,
            caching: false,
            code_headers: Document::new(),
            from_admin_panel: false,
            from_code: false,
        };
        draft.saves(true)?;
        Some(draft)
    }

    /// The body of the request as its API left it, in place of the one which was sent.
    pub(crate) fn body_became(&mut self, body: &Bson) {
        self.payload = Some(body).filter(|body| is_truthy(body)).map(am_value::json::to_string);
    }

    fn saves(&self, success: bool) -> Option<bool> {
        let (instance, database, table, unique_id) = match &self.table {
            Some(of) => (of.listed.0.as_str(), of.listed.1.as_str(), of.listed.2.as_str(), of.unique_id.as_str()),
            None => ("", "", "", ""),
        };
        profile::saves(
            &self.profile,
            &Asked {
                category: self.category,
                instance,
                database,
                table,
                unique_id,
                name: &self.api_name,
                id: &self.api_id,
                event: self.event.as_deref(),
                success,
            },
        )
    }

    /// The entry, once the request was answered. `None` for a request the profile does not log after all.
    #[expect(clippy::too_many_lines, reason = "the fields of an entry, in the order they are stored")]
    pub(crate) fn finished(self, sent: &Sent<'_>, now_millis: i64) -> Option<Document> {
        let object = match sent.answered {
            Answered::Object(object) => Some(object),
            _ => None,
        };
        // An answer which is a text has succeeded when its status says so, anything else has.
        let (success, status): (Bson, Bson) = match sent.answered {
            Answered::Object(object) => (
                object.get("success").cloned().unwrap_or(Bson::Undefined),
                object.get("statusCode").cloned().unwrap_or(Bson::Undefined),
            ),
            Answered::Text(_) => {
                let status = sent.kept_status.filter(|status| *status != 0).unwrap_or(200);
                (Bson::Boolean(status == 200 || status == 201), Bson::Int32(i32::from(status)))
            }
            // Bytes and a list are objects for JavaScript, which name neither.
            Answered::Bytes(_) | Answered::Value(Bson::Array(_)) => (Bson::Undefined, Bson::Undefined),
            Answered::Value(_) => (Bson::Boolean(true), Bson::Int32(200)),
        };
        // The profile is asked with what the answer says about itself : a text says nothing.
        let said = object.and_then(|object| object.get("success")).is_some_and(is_truthy);
        let with_answer = self.saves(said)?;
        let errors = object.and_then(|object| object.get("errors")).filter(|errors| is_truthy(errors));
        let warnings = object.and_then(|object| object.get("warnings")).filter(|warnings| is_truthy(warnings));
        let first_error = match errors {
            Some(Bson::Array(errors)) => errors.first().filter(|first| is_truthy(first)).cloned(),
            _ => None,
        };

        let mut entry = Document::new();
        entry.insert("_id", id_of_now());
        // An event an API triggered has no address.
        if !self.url.is_empty() {
            entry.insert("url", self.url.clone());
        }
        // A run of a scheduler has no method.
        if !self.method.is_empty() {
            entry.insert("requestMethod", self.method.clone());
        }
        entry.insert("success", if matches!(success, Bson::Undefined) { Bson::Boolean(true) } else { success });
        put(&mut entry, "statusCode", Some(status));
        entry.insert("server", self.server.clone());
        entry.insert("category", self.category.name());
        if let Some(table) = &self.table {
            entry.insert("instanceName", table.instance.clone());
            entry.insert("databaseName", table.database.clone());
            entry.insert("collectionName", table.table.clone());
            entry.insert("instanceApiName", self.api_id.clone());
            entry.insert("instanceApiLabel", self.api_name.clone());
        }
        match self.category {
            // Code tested from the admin panel is no custom API of the account.
            ApiCategory::CustomApis if self.api_id == crate::consts::text::TEST_HOOK_PATH => {}
            ApiCategory::CustomApis => {
                entry.insert("customApiName", self.api_name.clone());
            }
            ApiCategory::SystemApis => {
                entry.insert("systemApiName", self.api_name.clone());
            }
            _ => {}
        }
        entry.insert("apiUserName", self.api_user.clone());
        entry.insert("apiAccessType", self.access_type);
        put(&mut entry, "reqPayload", self.payload.clone().map(Bson::String));
        put(&mut entry, "reqHeaders", Some(Bson::Document(self.headers.clone())));
        put(&mut entry, "queryParams", self.query.clone().map(Bson::String));
        put(&mut entry, "meta", Some(Bson::Document(self.meta.clone())));
        let answer_headers = self.answer_headers(sent);
        put(&mut entry, "resHeaders", Some(Bson::Document(answer_headers)));
        if with_answer {
            let answer = match sent.answered {
                Answered::Object(object) => {
                    let mut answer = object.clone();
                    if let Some(errors) = answer.get_mut("errors") {
                        *errors = as_stored(errors.clone());
                    }
                    Some(Bson::Document(answer))
                }
                Answered::Text(text) => Some(Bson::String(text.to_owned())),
                Answered::Bytes(bytes) => Some(Bson::Binary(bson::Binary {
                    subtype: bson::spec::BinarySubtype::Generic,
                    bytes: bytes.to_vec(),
                })),
                Answered::Value(value) => Some(value.clone()),
            };
            put(&mut entry, "resPayload", answer);
        }
        // The rows of an answer are counted for the APIs of tables : a list by its length, anything else
        // which JavaScript calls an object (`null` too) as one row.
        let rows = match (self.table.is_some(), object.and_then(|object| object.get("data"))) {
            (true, Some(Bson::Array(rows))) => i32::try_from(rows.len()).unwrap_or(i32::MAX),
            (true, Some(Bson::Document(_) | Bson::Null | Bson::DateTime(_) | Bson::ObjectId(_))) => 1,
            _ => 0,
        };
        entry.insert("rowCount", rows);
        put(&mut entry, "apiErrors", errors.cloned().map(as_stored));
        put(&mut entry, "warnings", warnings.cloned());
        entry.insert("logs", self.logs.clone());
        entry.insert("user", self.user);
        if let Some(event) = self.event.as_deref().filter(|event| !event.is_empty()) {
            entry.insert("eventName", event);
        }
        if self.category == ApiCategory::Schedulers {
            entry.insert("schedulerName", self.api_name.clone());
        }
        if self.category == ApiCategory::WebSocketEvent {
            entry.insert("webSocketEventName", self.api_name.clone());
        }
        entry.insert("isCachedResponse", self.caching && sent.kept);
        entry.insert("apiIdentity", self.identity());
        // A delivery to a client of a web socket event is no request.
        if !self.request_id.is_empty() || self.category != ApiCategory::WebSocketEvent {
            entry.insert("requestId", self.request_id.clone());
        }

        // The time the request took : what its meta data says when that was measured, else the time since it
        // arrived.
        let measured = self.meta.get("executionTimeMS").map(to_number).filter(|taken| *taken > 0.0);
        let taken = measured.map_or_else(
            || if self.request_time > 0 { (now_millis - self.request_time).max(0) } else { 0 },
            #[expect(clippy::cast_possible_truncation, reason = "a number of milliseconds")]
            |taken| taken.round() as i64,
        );
        // Waiting for a sandbox (a cold start, a queue) is not work of the API : it is named on its own.
        let waited = i64::try_from(self.waited_ms).unwrap_or(i64::MAX);
        entry.insert("executionTimeMS", whole(if taken > 0 { (taken - waited).max(0) } else { 0 }));
        if waited > 0 {
            entry.insert("sandboxSpinupMS", whole(waited));
        }
        // What the caller sent : the length its header names, else the body as it was read.
        let sent_bytes = self.sent_length.unwrap_or_else(|| {
            #[expect(clippy::cast_precision_loss, reason = "a number of bytes")]
            self.payload.as_deref().filter(|payload| *payload != "{}").map_or(0.0, |payload| payload.len() as f64)
        });
        #[expect(clippy::cast_possible_truncation, reason = "a number of bytes")]
        entry.insert("reqSize", whole(sent_bytes as i64));
        entry.insert("resSize", whole(i64::try_from(sent.length).unwrap_or(i64::MAX)));
        if let Some(first) = &first_error {
            let of_first = |name: &str| first.as_document().and_then(|first| first.get(name));
            let message = of_first("message").filter(|message| is_truthy(message)).map(to_text).unwrap_or_default();
            entry.insert("errorMessage", first_units(&message, 500));
            if let Some(code) = of_first("code").filter(|code| !matches!(code, Bson::Null | Bson::Undefined)) {
                entry.insert("errorCode", to_text(code));
            }
        }
        entry.insert("hasConsoleLogs", !self.logs.is_empty());
        // A call API Maker made itself arrived from nowhere.
        let client_ip = if sent.headers.is_some() { &self.client_ip } else { &self.forwarded };
        put(&mut entry, "clientIp", client_ip.clone().map(Bson::String));
        put(&mut entry, "userAgent", self.user_agent.clone().map(Bson::String));
        let now = bson::DateTime::from_millis(now_millis);
        entry.insert("createdAt", now);
        entry.insert("updatedAt", now);
        entry.insert("__v", 0);
        Some(entry)
    }

    /// The name the API goes by wherever its calls are counted (`buildApiIdentity`).
    fn identity(&self) -> String {
        match (&self.table, self.category) {
            (Some(table), _) => {
                let parts =
                    [table.instance.as_str(), table.database.as_str(), table.table.as_str(), self.api_id.as_str()];
                parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(":")
            }
            (None, ApiCategory::SystemApis) if self.event.as_deref().is_some_and(|event| !event.is_empty()) => {
                format!("event:{}", self.event.as_deref().unwrap_or_default())
            }
            (None, ApiCategory::CustomApis)
                if self.api_name.is_empty() || self.api_id == crate::consts::text::TEST_HOOK_PATH =>
            {
                "custom-api".to_owned()
            }
            (None, ApiCategory::SystemApis) if self.api_name.is_empty() => "system-api".to_owned(),
            (None, ApiCategory::CustomApis | ApiCategory::SystemApis) => self.api_name.clone(),
            (None, ApiCategory::Schedulers) if self.api_name.is_empty() => "scheduler".to_owned(),
            (None, ApiCategory::Schedulers) => self.api_name.clone(),
            (None, ApiCategory::WebSocketEvent) if self.api_name.is_empty() => "ws-event".to_owned(),
            (None, ApiCategory::WebSocketEvent) => self.api_name.clone(),
            (None, _) if self.url.is_empty() => "unknown".to_owned(),
            (None, _) => self.url.clone(),
        }
    }

    /// The headers of the answer as the entry has them (`res.getHeaders()` when the entry is written) : for a
    /// request of the admin panel before the answer goes out, for any other after it went out, and for a call
    /// of code without the ones only an answer which is sent has. A call API Maker made itself has none.
    fn answer_headers(&self, sent: &Sent<'_>) -> Document {
        let Some(given) = sent.headers else { return Document::new() };
        let named = |name: &str| given.iter().find(|(header, _)| *header == name).map(|(_, value)| value.clone());
        let kind = named("content-type").unwrap_or_else(|| "application/json; charset=utf-8".to_owned());
        // The character set is named when the answer is sent.
        let after_sending = !self.from_admin_panel && !self.from_code;
        let kind = if after_sending { kind } else { kind.split(';').next().unwrap_or_default().trim().to_owned() };
        // What is set on the answer itself comes first : for an answer which was a text its kind of content
        // and who may ask for it, then what the code of the account set.
        let mut headers = Document::new();
        if sent.was_text && !self.from_code {
            headers.insert("content-type", kind.clone());
            headers.insert("access-control-allow-headers", "*");
            headers.insert("access-control-allow-origin", "*");
            headers.insert("access-control-expose-headers", "*");
            headers.insert("access-control-allow-methods", "GET, POST, OPTIONS, PUT, PATCH, DELETE");
        }
        for (name, value) in &self.code_headers {
            headers.insert(name.to_lowercase(), value.clone());
        }
        if !self.from_code {
            headers.insert("access-control-allow-origin", "*");
            headers.insert("access-control-expose-headers", "*");
        }
        headers.insert("content-type", kind);
        for name in [header::DATA_SOURCE, header::REQUEST_ID, header::CODE_EXEC_ID] {
            put(&mut headers, name, named(name).map(Bson::String));
        }
        if after_sending {
            headers.insert("content-length", sent.length.to_string());
        }
        headers
    }
}

/// A whole number as JavaScript hands it to the database : 32 bits when it fits.
fn whole(number: i64) -> Bson {
    #[expect(clippy::cast_precision_loss, reason = "a count of bytes or milliseconds")]
    i32::try_from(number).map_or(Bson::Double(number as f64), Bson::Int32)
}

/// Sets a field which has a value, as it is stored.
fn put(entry: &mut Document, name: &str, value: Option<Bson>) {
    if let Some(value) = value.and_then(|value| minimized(value, false)) {
        entry.insert(name, value);
    }
}

/// A value as the model of the Node.js backend stores it (`minimize` of mongoose) : nothing for `undefined`, and
/// nothing for an object without fields, however deep it is. Such an object stays where it is an item of a list,
/// and `undefined` is `null` there.
fn minimized(value: Bson, in_list: bool) -> Option<Bson> {
    match value {
        Bson::Undefined => in_list.then_some(Bson::Null),
        Bson::Document(object) => {
            let kept: Document = object
                .into_iter()
                .filter_map(|(name, value)| minimized(value, false).map(|value| (name, value)))
                .collect();
            (in_list || !kept.is_empty()).then_some(Bson::Document(kept))
        }
        Bson::Array(items) => Some(Bson::Array(items.into_iter().filter_map(|item| minimized(item, true)).collect())),
        other => Some(other),
    }
}

/// The fields an error of the PostgreSQL driver of Node.js has, in their order : the ones the server did not
/// send are there too, without a value.
const POSTGRES_ERROR: [&str; 18] = [
    "length",
    "name",
    "severity",
    "code",
    "detail",
    "hint",
    "position",
    "internalPosition",
    "internalQuery",
    "where",
    "schema",
    "table",
    "column",
    "dataType",
    "constraint",
    "file",
    "line",
    "routine",
];

/// Errors as the Node.js backend stores them. What a driver threw is an error of JavaScript there, which is
/// stored by the fields one can list : not its message and not its stack, and a field without a value as
/// `null`.
fn as_stored(errors: Bson) -> Bson {
    let Bson::Array(errors) = errors else { return errors };
    let stored = errors.into_iter().map(|error| match error {
        Bson::Document(mut error) if error.keys().next().is_some_and(|first| first == "stack") => {
            error.remove("stack");
            error.remove("message");
            if error.contains_key("severity") && error.contains_key("routine") {
                let mut whole = Document::new();
                for field in POSTGRES_ERROR {
                    whole.insert(field, error.remove(field).unwrap_or(Bson::Null));
                }
                whole.extend(error);
                error = whole;
            }
            Bson::Document(error)
        }
        other => other,
    });
    Bson::Array(stored.collect())
}

/// The first `count` units of a text, as JavaScript counts (`slice(0, count)`).
fn first_units(text: &str, count: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().take(count).collect();
    String::from_utf16_lossy(&units)
}

/// The id of an entry which is made now.
///
/// The logs are listed by their ids, the newest first. An id of MongoDB starts with the second it was made in, then
/// names its process, then counts : the entries of one process are in the order they were made, the ones of two
/// processes made in the same second are in the order of what names their processes. A server and the agents of its
/// sandboxes are such processes, and each writes its own entries. So the id of an entry says when it was made to the
/// microsecond, before what tells its process apart : the entries are in the order they were made, whoever wrote
/// them. It still is an id of MongoDB, and still starts with its second.
fn id_of_now() -> ObjectId {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    id_at(now.as_secs(), now.subsec_micros(), ObjectId::new())
}

/// The id of an entry made at a second and a microsecond of it : `made` is an id of this process, of which the entry
/// keeps what tells the process apart (two bytes of it) and its count.
fn id_at(seconds: u64, micros: u32, made: ObjectId) -> ObjectId {
    let made = made.bytes();
    let mut bytes = [0_u8; 12];
    // The second of an id of MongoDB is four bytes, which hold the seconds until 2106 : from then on it is the
    // last one they hold, so an entry of later is never taken for one of 1970.
    bytes[..4].copy_from_slice(&crate::num::saturating_u32(seconds).to_be_bytes());
    // A microsecond of a second is below a million : three bytes.
    bytes[4..7].copy_from_slice(&micros.min(999_999).to_be_bytes()[1..]);
    bytes[7..9].copy_from_slice(&made[4..6]);
    bytes[9..].copy_from_slice(&made[9..]);
    ObjectId::from_bytes(bytes)
}

#[cfg(test)]
mod tests {
    use bson::{bson, doc};

    use super::*;

    #[test]
    fn entries_are_listed_in_the_order_they_were_made_whoever_wrote_them() {
        // Two processes : what names the second one sorts before what names the first one.
        let of_one = ObjectId::from_bytes([0, 0, 0, 0, 0xf0, 0xb4, 0x16, 0x49, 0xfd, 0x45, 0x94, 0x13]);
        let of_another = ObjectId::from_bytes([0, 0, 0, 0, 0x4e, 0xbb, 0xf6, 0x8e, 0xb3, 0xca, 0xbd, 0x58]);
        let second = 1_791_478_441;
        // The same second, 91 milliseconds apart : the later entry has the greater id, whichever process made it.
        let earlier = id_at(second, 691_000, of_one);
        let later = id_at(second, 782_000, of_another);
        assert!(later > earlier, "{later} against {earlier}");
        assert!(id_at(second, 782_000, of_one) > id_at(second, 691_000, of_another));
        // The next second is later than any moment of this one.
        assert!(id_at(second + 1, 0, of_another) > id_at(second, 999_999, of_one));
        // In the same microsecond, the entries of one process are in the order it counted them.
        let (first, next) = (ObjectId::new(), ObjectId::new());
        assert!(id_at(second, 5, next) > id_at(second, 5, first));
        // It is an id of MongoDB : it starts with its second, and says what its process and its count are.
        assert_eq!(later.timestamp().timestamp_millis(), i64::from(u32::try_from(second).expect("before 2106")) * 1000);
        // Beyond 2106 the four bytes of the second hold the last second they can : such an id is after every other.
        let beyond = id_at(u64::from(u32::MAX) + 5, 1, of_one);
        assert_eq!(beyond.bytes()[..4], [0xff; 4]);
        assert!(beyond > later);
        assert_eq!(later.bytes(), [0x6a, 0xc7, 0xca, 0xa9, 0x0b, 0xee, 0xb0, 0x4e, 0xbb, 0xca, 0xbd, 0x58]);
        // Made now : within a moment of now, and after the one made before it.
        let (before, now) = (id_of_now(), id_of_now());
        assert!(now > before);
        let made = now.timestamp().timestamp_millis();
        assert!((bson::DateTime::now().timestamp_millis() - made).abs() < 5_000);
    }

    fn draft(category: ApiCategory, every: &str) -> Draft {
        Draft {
            profile: Arc::new(doc! { "apisRegex": { every: true } }),
            category,
            server: "http://127.0.0.1:38246".to_owned(),
            url: "/api/schema/test/mongodb/inventory/customers?limit=2".to_owned(),
            method: "GET".to_owned(),
            table: (category == ApiCategory::Instances).then(|| OfTable {
                instance: "mongodb".to_owned(),
                database: "inventory".to_owned(),
                table: "customers".to_owned(),
                listed: ("mongodb".to_owned(), "inventory".to_owned(), "customers".to_owned()),
                unique_id: "mongodb:inventory:customers:SCHEMA_GET_ALL".to_owned(),
            }),
            api_name: "Get all - schema".to_owned(),
            api_id: "SCHEMA_GET_ALL".to_owned(),
            event: None,
            api_user: "TestApiUser".to_owned(),
            access_type: "TOKEN_ACCESS",
            payload: Some("{}".to_owned()),
            headers: doc! { "host": "127.0.0.1:38246", "x-am-request-id": "id-1" },
            query: Some("{\"find\":{}}".to_owned()),
            meta: doc! { "executionTime": "8ms", "executionTimeMS": 8 },
            logs: String::new(),
            user: ObjectId::parse_str("608ea15e890e0c4d20101a4d").expect("an id"),
            request_id: "id-1".to_owned(),
            request_time: 1_000,
            waited_ms: 0,
            sent_length: None,
            client_ip: Some("127.0.0.1".to_owned()),
            user_agent: Some("node".to_owned()),
            forwarded: None,
            caching: false,
            code_headers: Document::new(),
            from_admin_panel: false,
            from_code: false,
        }
    }

    const HEADERS: [(&str, String); 0] = [];

    fn sent<'a>(answered: Answered<'a>, headers: &'a [(&'static str, String)], length: usize) -> Sent<'a> {
        Sent { answered, kept_status: None, kept: false, was_text: false, headers: Some(headers), length }
    }

    #[test]
    fn an_object_without_fields_is_not_stored_unless_it_is_an_item_of_a_list() {
        let value = bson!({
            "errors": [{ "message": "no", "value": {} }, {}, [{}], Bson::Undefined],
            "data": { "inner": { "deeper": {} } },
            "kept": { "list": [], "nothing": null },
            "gone": Bson::Undefined,
        });
        assert_eq!(
            minimized(value, false),
            Some(bson!({ "errors": [{ "message": "no" }, {}, [{}], null], "kept": { "list": [], "nothing": null } }))
        );
        assert_eq!(minimized(bson!({ "a": {} }), false), None);
        assert_eq!(minimized(bson!({ "a": {} }), true), Some(bson!({})));
    }

    #[test]
    fn a_call_api_maker_made_itself_has_no_headers_of_an_answer() {
        let object = doc! { "success": true, "statusCode": 200, "data": [] };
        let mut made = draft(ApiCategory::Instances, "allInstances");
        made.client_ip = Some("127.0.0.1".to_owned());
        let unsent = Sent { headers: None, ..sent(Answered::Object(&object), &HEADERS, 43) };
        let entry = made.finished(&unsent, 1_001).expect("logged");
        assert!(!entry.contains_key("resHeaders"));
        assert!(!entry.contains_key("clientIp"));
        assert_eq!(entry.get_i32("resSize").ok(), Some(43));
    }

    #[test]
    fn waiting_for_a_sandbox_is_not_time_the_api_took() {
        let object = doc! { "success": true, "statusCode": 200 };
        // The time since the request arrived, for a request whose meta data did not measure it.
        let unmeasured = || Draft { meta: Document::new(), ..draft(ApiCategory::CustomApis, "allCustomApis") };
        let waited = Draft { waited_ms: 300, ..unmeasured() };
        let entry = waited.finished(&sent(Answered::Object(&object), &HEADERS, 35), 1_750).expect("logged");
        assert_eq!(entry.get_i32("executionTimeMS").ok(), Some(450));
        assert_eq!(entry.get_i32("sandboxSpinupMS").ok(), Some(300));
        // A request which did not wait says nothing about it.
        let entry = unmeasured().finished(&sent(Answered::Object(&object), &HEADERS, 35), 1_750).expect("logged");
        assert_eq!(entry.get_i32("executionTimeMS").ok(), Some(750));
        assert!(!entry.contains_key("sandboxSpinupMS"));
        // What took less than the wait is no time at all.
        let entry = Draft { waited_ms: 300, ..draft(ApiCategory::CustomApis, "allCustomApis") }
            .finished(&sent(Answered::Object(&object), &HEADERS, 35), 1_750)
            .expect("logged");
        assert_eq!(entry.get_i32("executionTimeMS").ok(), Some(0));
    }

    #[test]
    fn bytes_and_lists_say_nothing_about_themselves() {
        let bytes = sent(Answered::Bytes(b"GIF89a"), &HEADERS, 6);
        let entry = draft(ApiCategory::CustomApis, "allCustomApis").finished(&bytes, 1_001).expect("logged");
        assert_eq!(entry.get_bool("success").ok(), Some(true));
        assert!(!entry.contains_key("statusCode"));
        assert!(matches!(entry.get("resPayload"), Some(Bson::Binary(binary)) if binary.bytes == b"GIF89a"));

        let list = bson!([1, 2]);
        let entry = draft(ApiCategory::CustomApis, "allCustomApis")
            .finished(&sent(Answered::Value(&list), &HEADERS, 5), 1_001)
            .expect("logged");
        assert!(!entry.contains_key("statusCode"));
        assert_eq!(entry.get("resPayload"), Some(&list));

        let entry = draft(ApiCategory::CustomApis, "allCustomApis")
            .finished(&sent(Answered::Value(&Bson::Null), &HEADERS, 4), 1_001)
            .expect("logged");
        assert_eq!(entry.get_i32("statusCode").ok(), Some(200));
        assert_eq!(entry.get("resPayload"), Some(&Bson::Null));
    }

    #[test]
    fn what_a_driver_threw_is_stored_by_the_fields_one_can_list() {
        let errors = bson!([
            { "stack": ["error: column \"x\" does not exist"], "message": "column \"x\" does not exist", "length": 101,
              "name": "error", "severity": "ERROR", "code": "42703", "position": "42", "file": "parse_relation.c",
              "line": "3407", "routine": "errorMissingColumn" },
            { "stack": ["Error: Duplicate entry"], "message": "Duplicate entry", "code": "ER_DUP_ENTRY", "errno": 1062 },
            { "code": 400, "message": "An error of API Maker.", "stack": ["kept"] },
        ]);
        let Bson::Array(stored) = as_stored(errors) else { panic!("a list") };
        let names = |error: &Bson| error.as_document().expect("an object").keys().cloned().collect::<Vec<_>>();
        assert_eq!(names(&stored[0]), POSTGRES_ERROR);
        assert_eq!(stored[0].as_document().and_then(|error| error.get("detail")), Some(&Bson::Null));
        assert_eq!(names(&stored[1]), ["code", "errno"]);
        assert_eq!(names(&stored[2]), ["code", "message", "stack"]);
    }

    #[test]
    fn what_the_code_set_on_the_answer_comes_first() {
        let mut by_code = draft(ApiCategory::CustomApis, "allCustomApis");
        by_code.code_headers = doc! { "X-One": "one", "x-two": 2 };
        let object = doc! { "success": true, "statusCode": 200 };
        let entry = by_code.finished(&sent(Answered::Object(&object), &HEADERS, 55), 1_001).expect("logged");
        let names: Vec<&str> = entry.get_document("resHeaders").expect("headers").keys().map(String::as_str).collect();
        assert_eq!(
            names,
            [
                "x-one",
                "x-two",
                "access-control-allow-origin",
                "access-control-expose-headers",
                "content-type",
                "content-length"
            ]
        );
        // An answer which was a text says its kind of content first, and who may ask for it.
        let of_text = [("content-type", "text/plain".to_owned())];
        let text = Sent { was_text: true, ..sent(Answered::Text("a text"), &of_text, 6) };
        let entry = draft(ApiCategory::CustomApis, "allCustomApis").finished(&text, 1_001).expect("logged");
        let headers = entry.get_document("resHeaders").expect("headers");
        assert_eq!(
            headers.keys().map(String::as_str).collect::<Vec<_>>(),
            [
                "content-type",
                "access-control-allow-headers",
                "access-control-allow-origin",
                "access-control-expose-headers",
                "access-control-allow-methods",
                "content-length",
            ]
        );
        assert_eq!(headers.get_str("content-type").ok(), Some("text/plain"));
    }

    #[test]
    fn an_entry_has_its_fields_in_the_order_of_the_model() {
        let envelope = doc! { "success": true, "statusCode": 200, "data": [{ "a": 1 }, { "a": 2 }], "errors": null };
        let headers = [("x-am-data-source", "api".to_owned()), ("x-am-request-id", "id-1".to_owned())];
        let entry = draft(ApiCategory::Instances, "allInstances")
            .finished(&sent(Answered::Object(&envelope), &headers, 418), 5_000)
            .expect("logged");
        let names: Vec<&str> = entry.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            [
                "_id",
                "url",
                "requestMethod",
                "success",
                "statusCode",
                "server",
                "category",
                "instanceName",
                "databaseName",
                "collectionName",
                "instanceApiName",
                "instanceApiLabel",
                "apiUserName",
                "apiAccessType",
                "reqPayload",
                "reqHeaders",
                "queryParams",
                "meta",
                "resHeaders",
                "rowCount",
                "logs",
                "user",
                "isCachedResponse",
                "apiIdentity",
                "requestId",
                "executionTimeMS",
                "reqSize",
                "resSize",
                "hasConsoleLogs",
                "clientIp",
                "userAgent",
                "createdAt",
                "updatedAt",
                "__v",
            ]
        );
        assert_eq!(entry.get("rowCount"), Some(&bson!(2)));
        assert_eq!(entry.get_str("apiIdentity").ok(), Some("mongodb:inventory:customers:SCHEMA_GET_ALL"));
        // The time the meta data measured, and the sizes : nothing was sent, the answer has 418 bytes.
        assert_eq!(entry.get("executionTimeMS"), Some(&bson!(8)));
        assert_eq!((entry.get("reqSize"), entry.get("resSize")), (Some(&bson!(0)), Some(&bson!(418))));
        assert_eq!(
            entry.get_document("resHeaders").ok(),
            Some(&doc! {
                "access-control-allow-origin": "*",
                "access-control-expose-headers": "*",
                "content-type": "application/json; charset=utf-8",
                "x-am-data-source": "api",
                "x-am-request-id": "id-1",
                "content-length": "418",
            })
        );
    }

    #[test]
    fn what_failed_is_written_with_its_answer_and_its_first_error() {
        let envelope = doc! {
            "success": false, "statusCode": 401, "data": null, "meta": Bson::Undefined,
            "errors": [{ "code": 401, "message": "You are not authorized to access this API." }], "warnings": null,
        };
        let mut failed = draft(ApiCategory::Instances, "allInstances");
        failed.meta = doc! { "executionTime": "0ms", "executionTimeMS": 0 };
        let entry = failed.finished(&sent(Answered::Object(&envelope), &HEADERS, 141), 1_002).expect("logged");
        assert_eq!(entry.get("success"), Some(&bson!(false)));
        // `null` is an object for JavaScript : one row.
        assert_eq!(entry.get("rowCount"), Some(&bson!(1)));
        // What is `undefined` is not stored.
        let answer = entry.get_document("resPayload").expect("the answer");
        assert_eq!(answer.keys().collect::<Vec<_>>(), ["success", "statusCode", "data", "errors", "warnings"]);
        assert_eq!(entry.get_str("errorMessage").ok(), Some("You are not authorized to access this API."));
        assert_eq!(entry.get_str("errorCode").ok(), Some("401"));
        // Nothing was measured : the time since the request arrived.
        assert_eq!(entry.get("executionTimeMS"), Some(&bson!(2)));
        assert!(entry.get("warnings").is_none());
    }

    #[test]
    fn a_text_is_an_answer_which_says_nothing_about_itself() {
        let entry = draft(ApiCategory::CustomApis, "allCustomApis")
            .finished(
                &sent(Answered::Text("<root/>"), &[("content-type", "text/xml; charset=utf-8".to_owned())], 7),
                1_001,
            )
            .expect("logged");
        assert_eq!((entry.get("success"), entry.get("statusCode")), (Some(&bson!(true)), Some(&bson!(200))));
        // An answer which does not say that it succeeded is written.
        assert_eq!(entry.get_str("resPayload").ok(), Some("<root/>"));
        assert_eq!(entry.get_str("customApiName").ok(), Some("Get all - schema"));
        assert_eq!(entry.get("rowCount"), Some(&bson!(0)));
        // A kept answer has the status it was kept with.
        let kept =
            Sent { kept_status: Some(404), kept: true, was_text: true, ..sent(Answered::Text("{}"), &HEADERS, 2) };
        let mut cached = draft(ApiCategory::CustomApis, "allCustomApis");
        cached.caching = true;
        let entry = cached.finished(&kept, 1_001).expect("logged");
        assert_eq!((entry.get("success"), entry.get("statusCode")), (Some(&bson!(false)), Some(&bson!(404))));
        assert_eq!(entry.get("isCachedResponse"), Some(&bson!(true)));
    }

    #[test]
    fn the_headers_of_the_answer_depend_on_when_the_entry_is_written() {
        let headers = [("x-am-data-source", "api".to_owned()), ("x-am-code-exec-id", "run-1".to_owned())];
        let mut of_panel = draft(ApiCategory::SystemApis, "allSystemApis");
        of_panel.from_admin_panel = true;
        let object = doc! { "success": true, "statusCode": 200 };
        let entry = of_panel.finished(&sent(Answered::Object(&object), &headers, 107), 1_001).expect("logged");
        assert_eq!(
            entry.get_document("resHeaders").ok(),
            Some(&doc! {
                "access-control-allow-origin": "*",
                "access-control-expose-headers": "*",
                "content-type": "application/json",
                "x-am-data-source": "api",
                "x-am-code-exec-id": "run-1",
            })
        );
        assert_eq!(entry.get_str("systemApiName").ok(), Some("Get all - schema"));
        let mut of_code = draft(ApiCategory::Instances, "allInstances");
        of_code.from_code = true;
        let entry = of_code.finished(&sent(Answered::Object(&object), &headers[..1], 138), 1_001).expect("logged");
        assert_eq!(
            entry.get_document("resHeaders").ok(),
            Some(&doc! { "content-type": "application/json", "x-am-data-source": "api" })
        );
    }

    #[test]
    fn what_the_profile_does_not_name_leaves_no_entry() {
        let object = doc! { "success": true };
        let entry =
            draft(ApiCategory::Instances, "allCustomApis").finished(&sent(Answered::Object(&object), &HEADERS, 1), 1);
        assert!(entry.is_none());
    }

    #[test]
    fn a_text_is_cut_by_the_units_of_javascript() {
        assert_eq!(first_units("abcdef", 3), "abc");
        assert_eq!(first_units("ab", 3), "ab");
        assert_eq!(first_units("a😀b", 2), "a\u{fffd}");
    }
}
