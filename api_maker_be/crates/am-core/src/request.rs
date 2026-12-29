//! A request, and what is known about it while it is answered.

use std::sync::Arc;

use am_value::js::value::to_text;
use bson::{Bson, Document};

use crate::consts::{AccessType, ApiCategory, InstanceApi, header};
use crate::engine::{Engine, Family};
use crate::error::ResponseError;
use crate::instance::hooks::{Coded, Hooks};
use crate::saving::{SavedRows, Transactions};

/// A request for an API, the way the HTTP server hands it over : everything is read and parsed already.
#[derive(Debug, Clone, Default)]
pub struct ApiRequest {
    /// `GET`, `POST`, ... in upper case.
    pub method: String,
    /// Path and query as they were sent.
    pub url: String,
    /// The headers, names in lower case.
    pub headers: Document,
    /// The parts of the path the route names.
    pub params: Document,
    /// The query string, parsed : texts, and arrays of texts for names written more than once.
    pub query: Bson,
    /// The body. `Bson::Undefined` when there is none.
    pub body: Bson,
    /// What API Maker knows about a request it makes itself.
    pub internals: Internals,
    /// The id of the request : the one of its `x-am-request-id` header, or a new one.
    pub request_id: String,
    /// When the request arrived, in milliseconds since 1970.
    pub request_time: i64,
    /// The address of the caller.
    pub remote_ip: String,
    /// The place the code runs in which made this request, for a call of code (`g.sys`) : what has to happen
    /// where the code is, is asked of it.
    pub there: Option<Arc<dyn am_sandbox::There>>,
    /// The files of a form of several parts sent to a custom API, by their fields (`req.files` of multer) : written
    /// to the folder of the uploads already.
    pub files: Option<Document>,
    /// The request came inside the encrypted channel of the admin panel (`/api/secure/request` of the server) : what
    /// the panel sends plain there, a request from elsewhere sends encrypted with `passCommunication` (a password,
    /// the code of a secret), and what goes back to it plain too.
    pub secure: bool,
}

impl ApiRequest {
    /// The id the API calls of the request are tracked under, see [`crate::cycle::id_of`].
    #[must_use]
    pub fn cycle_id(&self) -> std::borrow::Cow<'_, str> {
        crate::cycle::id_of(&self.internals, &self.request_id)
    }

    /// The value of a header.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        // Not `get_str` : most headers asked for were not sent, and it makes an error with their name for each.
        self.headers.get(name).and_then(Bson::as_str)
    }

    /// Whether a header says `true`, in any case (`getHeaderValueAsBoolean`).
    #[must_use]
    pub fn header_is_true(&self, name: &str) -> bool {
        header_is_true(&self.headers, name)
    }

    /// The value of a header, when it is not empty (`getHeaderValueAsString`).
    #[must_use]
    pub fn header_or<'a>(&'a self, name: &str, default: &'a str) -> &'a str {
        self.header(name).filter(|value| !value.is_empty()).unwrap_or(default)
    }

    /// `x-am-meta` is for the admin panel only : the meta data of an answer (the time the call took, what ran its code
    /// and on which server, the groups which let the caller in) is given to its page of API testing, which sends
    /// inside its encrypted channel ([`ApiRequest::secure`]) with the token of an administrator
    /// ([`Internals::is_fe_request`]). The header of any other caller is taken out of the request : the API answers
    /// it as if it had not asked, and its code runs as it runs for any caller. What the header says was validated
    /// before, for every caller.
    pub fn meta_for_the_panel_only(&mut self) {
        if !(self.secure && self.internals.is_fe_request) {
            self.headers.remove(header::META);
        }
    }

    /// A parameter of the path.
    #[must_use]
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params.get(name).and_then(Bson::as_str)
    }
}

/// Whether a header says `true`, in any case.
#[must_use]
pub fn header_is_true(headers: &Document, name: &str) -> bool {
    headers.get(name).is_some_and(|value| to_text(value).eq_ignore_ascii_case("true"))
}

/// Who sends a statement to a database whose connections stay where a statement somebody wrote went (`USE two` of
/// `executeQuery`, [`crate::engine::Engine::connections_stay`]) : the next statements of this one run there, and nobody
/// else's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sender {
    /// The request it is sent for, by a number : all the code which runs for one request is one sender (its hooks, and the
    /// code of the APIs it calls). Code which has no request is one by itself.
    pub request: u64,
    /// The caller of the request, by a number, when they wrote the statement themself (`execute-plain-query`, or `g.sys` of
    /// a program outside of the server).
    pub caller: Option<u64>,
}

impl Sender {
    /// The number of the request with this id, in this process.
    pub(crate) fn number_of(id: &str) -> u64 {
        number(id)
    }

    /// The number of a run of code which has no request.
    pub(crate) fn number_of_a_run() -> u64 {
        static RUNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        number(&RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }

    /// The number of a caller, by what they send with each of their calls. (It is none of a request, whatever its id is.)
    pub(crate) fn caller(who: &impl std::hash::Hash) -> u64 {
        number(&("caller", who))
    }

    /// The caller of a request which arrived. Who sends the same tokens through the same address is taken for the same.
    pub(crate) fn of_caller(request: &ApiRequest) -> Self {
        // (`authorization`, `x-am-authorization` and the others which carry a token.)
        let tells = |name: &str| name.ends_with(header::AUTHORIZATION) || name == "x-forwarded-for";
        let told = request.headers.iter().filter(|(name, _)| tells(name));
        // (In whatever order they come.)
        let caller = told.fold(Self::caller(&request.remote_ip), |caller, (name, value)| {
            caller.wrapping_add(Self::caller(&(name, value.as_str())))
        });
        Self { request: Self::number_of(&request.request_id), caller: Some(caller) }
    }
}

/// A number which tells those apart which are there at the same time. (Nobody outside of this process can work it out.)
fn number<T: std::hash::Hash + ?Sized>(what: &T) -> u64 {
    use std::hash::BuildHasher;
    static HASHER: std::sync::LazyLock<foldhash::quality::RandomState> = std::sync::LazyLock::new(Default::default);
    HASHER.hash_one(what)
}

/// What API Maker notes about a request while it handles it, and hands on to the requests it makes itself
/// (`IAMInternals`).
#[derive(Debug, Clone, Default)]
pub struct Internals {
    /// The request comes from the admin panel of the account of the API : its `authorization` header is the one of the person of
    /// the account, of the root user or of the process. (The panel of another account is a caller like any :
    /// [`crate::instance::fill::is_for`].)
    pub is_fe_request: bool,
    /// The panel tries a hook of one of the versions of a custom API alone (`x-am-test-hook`) : the code of the API runs without
    /// the hooks of its versions. A hook can be what refuses a caller, so the header says nothing of anybody else.
    pub tries_a_hook: bool,
    /// API Maker calls the API itself, to fill references or to check a value.
    pub is_internal_api_call: bool,
    /// The hooks of the API are not run.
    pub skip_hook_execution: bool,
    /// The caller was checked before : the API does not ask who calls.
    pub skip_api_access_check: bool,
    /// `false` for a call made by code of the account, not by its user.
    pub is_api_request_from_user: Option<bool>,
    /// The id of the run of code from the admin panel this request belongs to.
    pub code_exec_id: Option<String>,
    /// The rows the request this call belongs to saved and changed so far : a call which saves a row of
    /// another table on the way adds what it did.
    pub transactions: Option<Arc<Transactions>>,
    /// The row each table got last on the way of one row of a master save.
    pub saved: Option<Arc<SavedRows>>,
    /// What the code of this request logs is kept by who made the request : the code which called it and keeps its
    /// own logs, or a request of the admin panel it was made for.
    pub caller_keeps_logs: bool,
    /// The code which made the call reads plain JSON (a page of an SSR website) : rows which are written for it
    /// straight from what the database sends are written as JSON has them.
    pub plain_code: bool,
    /// The rows of a stream go to code which takes them written already, in this form of JSON
    /// ([`crate::instance::stream::Rows::form`]) : they are written in it once, straight from what the database
    /// sends when it can, unless something changes them on the way. `None` : they go to it as values.
    pub code_rows: Option<am_value::json::raw::Form>,
    /// API Maker makes this call while it answers an outside caller (a person, an application, the admin panel),
    /// not code of the account : the calls it makes for the request carry the mark on ([`Internals::within`]). A call
    /// which reads or writes rows of a table for that caller (the rows a `deep` brings, the rows a master save reads
    /// and changes) runs the hooks of the table and is checked as the caller is ([`Internals::as_the_caller`]).
    pub for_caller: bool,
    /// The body of a request to a custom API, as it came : kept for an API which asks for it (`keepRawBody`), which
    /// reads it as `g.req.rawBody` ; let go for any other. The bytes the request was read into, never a copy. A call
    /// made for the request never gets it.
    pub raw_body: Option<bytes::Bytes>,
    /// The answers this call is made for, which are kept once they are made : their ids, apart from each other by a space
    /// ([`crate::cache::for_answers`]). What the call writes, their own code wrote : it does not keep them from being kept
    /// ([`crate::cache::Change::Written`]). Only API Maker says so, for the calls of code it runs : no request which
    /// arrives can.
    pub for_answers: Option<std::sync::Arc<str>>,
    /// Where this call notes the table it reads, when it reads rows of another table for an answer which is to be kept
    /// ([`crate::cache::rows_for`], [`crate::cache::noted_by_code`]) : the rows `deep` brings, the ones a search by a column of
    /// that table goes by, and the ones code reads which has a say in the answer. The answer is given only while that table
    /// did not change.
    pub made_of: Option<std::sync::Arc<crate::cache::MadeOf>>,
    /// Who sends the statements which run for this call, when code makes it : the request that code runs for. The ones the code
    /// wrote run where an earlier one of the same sender went (`USE two`), and on PostgreSQL the ones API Maker makes for the
    /// call as well (`SET app.tenant`). `None` for a request which arrived, and for what API Maker does by itself
    /// ([`Common::sender`] says it for those too).
    pub sender: Option<Sender>,
    /// The other columns of the key of the row this call is about, where its id is the value of one of them (`PRIMARY KEY (team_id,
    /// user_id)`) : several rows have that value, and the call reads, changes or removes no other one than the row it means.
    pub beside: Option<Arc<Document>>,
    /// The code which makes this call runs on the machine of the server (`runOnNativeProcess`) : the files it names are in
    /// the folder of the uploads of the server, not in the one of its account.
    pub on_the_machine: bool,
}

impl Internals {
    /// Whether the request is answered for an outside caller : it came from outside, or API Maker makes it for a
    /// request which did. The requests of code do not : code runs under its own rules.
    #[must_use]
    pub fn serves_a_caller(&self) -> bool {
        self.for_caller || (!self.is_internal_api_call && self.is_api_request_from_user != Some(false))
    }

    /// Whether this call reads or writes rows for an outside caller, in its place : it is the caller's own, so the
    /// hooks of its table run (its row scoping), and an API closed to the outside (`NO_ACCESS`) stays closed to it.
    #[must_use]
    pub fn as_the_caller(&self) -> bool {
        self.for_caller && self.is_internal_api_call && !self.skip_hook_execution
    }

    /// What a call API Maker makes to read or write rows of a table for a request is : one of its own, which skips
    /// the hooks of that table, made for code or for API Maker itself (made for code, it then runs them as the code
    /// asked for its own call, [`Internals::within`]) ; or, for a request which serves an outside caller, the
    /// caller's own ([`Internals::as_the_caller`]) : a person who may read only their rows reads no other rows
    /// through a `deep` or a master save than through the APIs of the table.
    #[must_use]
    pub fn of_rows_for(request: &Self) -> Self {
        let caller = request.serves_a_caller();
        Self { is_internal_api_call: true, skip_hook_execution: !caller, for_caller: caller, ..Self::default() }
    }

    /// What API Maker knows about a call it makes for a request, given what it knows about the request. A
    /// request which is a call of code hands that on : the call is one of code too, whatever it was made as
    /// (nobody is asked who calls, the hooks run as they do for the request, and it is no call API Maker keeps
    /// to itself). In the Node.js backend the mark of a call of code is among the headers of the request, every
    /// call made for the request gets those headers, and what the mark says wins
    /// (`getInternalsFromSandboxRequest`).
    #[must_use]
    pub fn within(self, request: &Self) -> Self {
        let caller_keeps_logs = self.caller_keeps_logs || request.caller_keeps_logs || request.is_fe_request;
        let for_answers = self.for_answers.clone().or_else(|| request.for_answers.clone());
        let sender = self.sender.or(request.sender);
        if request.is_api_request_from_user != Some(false) {
            let for_caller = self.for_caller || request.serves_a_caller();
            return Self { caller_keeps_logs, for_caller, for_answers, sender, ..self };
        }
        Self {
            is_internal_api_call: false,
            skip_api_access_check: true,
            is_api_request_from_user: Some(false),
            skip_hook_execution: request.skip_hook_execution,
            caller_keeps_logs,
            for_answers,
            sender,
            ..self
        }
    }
}

/// What an API is, for the request (`ISupportedAPI`, the part requests use).
#[derive(Debug, Clone, PartialEq)]
pub struct Api {
    /// `SCHEMA_GET_BY_ID`
    pub id: String,
    /// `Get by id - schema`
    pub name: String,
    /// `instance:database:collection:SCHEMA_GET_BY_ID`
    pub unique_id: String,
    /// `instance:database:collection`
    pub collection_id: String,
    /// `SCHEMA` or `GEN`
    pub schema_type: &'static str,
    /// Whether it changes data.
    pub modifies_data: bool,
    /// Who may call it.
    pub access_type: AccessType,
    /// The instance, database and collection it works on.
    pub instance_name: String,
    #[allow(missing_docs, reason = "see instance_name")]
    pub database_name: String,
    #[allow(missing_docs, reason = "see instance_name")]
    pub collection_name: String,
    /// The path of the API below the kind of API, with the names of its parameters.
    pub url: String,
    /// The method it answers.
    pub request_method: &'static str,
}

/// The API user of the token of a request, with its groups.
#[derive(Debug, Clone)]
pub struct ApiUser {
    /// The document of the API user.
    pub document: Arc<Document>,
    /// The documents of its groups.
    pub groups: Arc<[Arc<Document>]>,
}

/// What is known about a request whatever kind of API it is for (`IAMRequestData`, the part every API shares).
#[derive(Debug)]
pub struct Common {
    /// The category of the API.
    pub api_category: ApiCategory,
    /// The default secret of the account.
    pub secret: Option<Arc<Document>>,
    /// What API Maker noted about the request.
    pub internals: Internals,
    /// `executionTime` and `executionTimeMS` of the answer.
    pub meta: Document,
    /// The caller asked for the meta data of the answer.
    pub is_having_meta_header: bool,
    /// The parameters of the path, as the request goes on : the database is named `dbEnvironment` (as the caller
    /// named it) and `dbUser` (the real one), the collection carries its schema for PostgreSQL.
    pub base_params: Document,
    /// The account.
    pub user: Arc<Document>,
    /// The API.
    pub api: Api,
    /// The API user of the token.
    pub api_user: Option<ApiUser>,
    /// The settings of the API, merged from the ones of the API, of its collection and of its database.
    pub api_settings: Arc<Document>,
    /// Who may call the API.
    pub api_access_type: AccessType,
    /// Answers are kept in the cache.
    pub is_caching_enabled: bool,
    /// The answer the request is making, when answers of the API are kept : the key it goes under, and what it can not be
    /// older than ([`crate::cache::Answers::look_up`]).
    pub making: Option<Box<crate::cache::Making>>,
    /// When the request arrived, in milliseconds since 1970.
    pub request_time: i64,
    /// The id of the request.
    pub request_id: String,
    /// `auth` of the request, for the code of the account : who the caller is.
    pub auth: Document,
    /// The time the database took, in milliseconds.
    pub db_query_execution_time_ms: i64,
    /// A statement which writes was sent to the database of the request. From then on the request is answered
    /// by this backend, whatever happens : another one would write once more.
    pub wrote: bool,
    /// What it did to the rows of its table.
    pub rows: crate::instance::written::Rows,
    /// Whatever was kept and is old by that was dropped ([`crate::instance::written::tell`]).
    pub(crate) is_told: bool,
    /// The hooks of the API.
    pub hooks: Hooks,
    /// What the code of the account left behind while the request was answered.
    pub code: Coded,
    /// Where the functions of schemas run for the request (`validatorFun`, `conversionFun`, `defaultFun`).
    pub functions: crate::functions::Place,
}

impl Common {
    /// What API Maker knows when it works for an account on its own, outside a request (the security report, the
    /// loops) : the account, and nothing of a caller.
    #[must_use]
    pub fn of_account(user: Arc<Document>) -> Self {
        let api_path = user.get_str("apiPath").unwrap_or_default().to_owned();
        Self {
            api_category: crate::consts::ApiCategory::SystemApis,
            secret: None,
            internals: Internals { skip_api_access_check: true, ..Internals::default() },
            meta: Document::new(),
            is_having_meta_header: false,
            base_params: bson::doc! { "apiPath": api_path },
            user,
            api: Api {
                id: String::new(),
                name: String::new(),
                unique_id: String::new(),
                collection_id: String::new(),
                schema_type: "",
                modifies_data: false,
                access_type: AccessType::NoAccess,
                instance_name: String::new(),
                database_name: String::new(),
                collection_name: String::new(),
                url: String::new(),
                request_method: "POST",
            },
            api_user: None,
            api_settings: Arc::default(),
            api_access_type: AccessType::NoAccess,
            is_caching_enabled: false,
            making: None,
            request_time: crate::instance::now_millis(),
            request_id: uuid::Uuid::new_v4().to_string(),
            auth: Document::new(),
            db_query_execution_time_ms: 0,
            wrote: false,
            rows: crate::instance::written::Rows::default(),
            is_told: false,
            hooks: Hooks::default(),
            code: Coded::default(),
            functions: crate::functions::Place::of(None),
        }
    }

    /// The id the API calls of the request are tracked under, see [`crate::cycle::id_of`].
    #[must_use]
    pub fn cycle_id(&self) -> std::borrow::Cow<'_, str> {
        crate::cycle::id_of(&self.internals, &self.request_id)
    }

    /// Whose the statements are which API Maker makes for this request : they run with the settings and in the transaction
    /// somebody of the same request left on a connection. That is the code which made the request, else the code which runs
    /// for it (its hooks). `None` as long as nobody left anything anywhere.
    pub(crate) fn sender(&self) -> Option<Sender> {
        crate::engine::is_anybody_away().then(|| self.own_sender())
    }

    /// [`Self::sender`], whether anybody left anything or not.
    pub(crate) fn own_sender(&self) -> Sender {
        let of_its_code = || Sender { request: Sender::number_of(&self.request_id), caller: None };
        self.internals.sender.unwrap_or_else(of_its_code)
    }

    /// What API Maker knows about a call it makes for this request ([`Internals::within`]). The statements of the call, and the
    /// ones of its hooks, are the ones of the same sender : they are in the transaction a hook of this request opened.
    pub(crate) fn within(&self, internals: Internals) -> Internals {
        self.of_its_sender(internals.within(&self.internals))
    }

    /// A call whose statements are the ones of the sender of this request.
    pub(crate) fn of_its_sender(&self, internals: Internals) -> Internals {
        Internals { sender: Some(self.own_sender()), ..internals }
    }

    /// The id of the account.
    #[must_use]
    pub fn user_id(&self) -> Option<bson::oid::ObjectId> {
        self.user.get_object_id("_id").ok()
    }

    /// The path of the account whose API the request is for. Code can change the parameters of its request, `apiPath` too : what is
    /// done for the request is done in its account all the same, so this is asked for and not [`Self::base_param`].
    #[must_use]
    pub fn api_path(&self) -> &str {
        self.user.get_str("apiPath").unwrap_or_else(|_| self.base_param("apiPath"))
    }

    /// A parameter of the path.
    #[must_use]
    pub fn base_param(&self, name: &str) -> &str {
        self.base_params.get(name).and_then(Bson::as_str).unwrap_or_default()
    }
}

/// Everything known about a request of an API of a table : what every API shares, and its table.
#[derive(Debug)]
pub struct AmData {
    /// What is known about the request whatever kind of API it is for.
    pub common: Common,
    /// The API.
    pub kind: InstanceApi,
    /// The schema of the table, for a request below `/api/schema`.
    pub schema: Option<Arc<Document>>,
    /// The instance.
    pub instance: Arc<Document>,
    /// The kind of database of the instance.
    pub engine: Arc<dyn Engine>,
    /// Errors found while references were filled.
    pub deep_errors: Vec<ResponseError>,
    /// The answer goes to the caller of the HTTP request as it is written : not to code of the account, not to
    /// another API. Rows can then be written straight from what the database sent.
    pub to_caller: bool,
    /// The answer goes to code of the account (`g.sys.db.*`) : rows can be written straight from what the
    /// database sent, in the form of the runner of the code.
    pub to_code: bool,
    /// The rows of the answer, written as JSON already : the `data` of the envelope is `null` meanwhile.
    pub rendered: Option<crate::response::Rendered>,
    /// The places of the answer `deep` filled, for an answer written as YAML.
    pub fills: crate::instance::fills::Fills,
}

impl AmData {
    /// The family of the database of the instance.
    #[must_use]
    pub fn family(&self) -> Family {
        self.engine.family()
    }

    /// Whether the database of the instance is one of documents.
    #[must_use]
    pub fn is_documents(&self) -> bool {
        self.family() == Family::Documents
    }
}

#[cfg(test)]
mod tests {
    use bson::doc;

    #[test]
    fn a_call_made_for_a_call_of_code_is_a_call_of_code() {
        let internal = || Internals { is_internal_api_call: true, skip_hook_execution: true, ..Internals::default() };
        // For a request which arrived, a call stays what it was made as.
        let made = internal().within(&Internals::default());
        assert!(made.is_internal_api_call && made.skip_hook_execution && !made.skip_api_access_check);
        // For a call of code : nobody is asked who calls, and the hooks run as they do for that call.
        let of_code =
            Internals { skip_api_access_check: true, is_api_request_from_user: Some(false), ..Internals::default() };
        let made = internal().within(&of_code);
        assert!(!made.is_internal_api_call && made.skip_api_access_check && !made.skip_hook_execution);
        assert_eq!(made.is_api_request_from_user, Some(false));
        let made = Internals::default().within(&Internals { skip_hook_execution: true, ..of_code });
        assert!(made.skip_hook_execution && made.skip_api_access_check);
    }

    /// The callers of `execute-plain-query` are told apart by what they send : one goes on where they left a connection, and
    /// nobody else does.
    #[test]
    fn a_caller_is_known_by_their_tokens_and_their_address() {
        let from = |remote_ip: &str, headers: Document| {
            let request = ApiRequest {
                request_id: "one".to_owned(),
                remote_ip: remote_ip.to_owned(),
                headers,
                ..Default::default()
            };
            let sender = Sender::of_caller(&request);
            assert_eq!(sender.request, Sender::number_of("one"));
            sender.caller.expect("a request which arrived has a caller")
        };
        let headers = doc! { "authorization": "a", "x-am-user-authorization": "b", "x-forwarded-for": "c" };
        let caller = from("1", headers.clone());
        // Whatever else is sent, and in whatever order.
        let others = doc! {
            "x-request-id": "1", "x-forwarded-for": "c", "accept": "d", "authorization": "a", "user-agent": "e",
            "x-am-user-authorization": "b",
        };
        assert_eq!(from("1", others), caller);
        assert_ne!(from("2", headers.clone()), caller);
        for name in [
            "authorization",
            "x-am-authorization",
            "x-am-user-authorization",
            "x-aws-authorization",
            "x-google-authorization",
            "x-azure-authorization",
            "x-custom-authorization",
            "x-forwarded-for",
        ] {
            let mut other = headers.clone();
            other.insert(name, "z");
            assert_ne!(from("1", other), caller, "{name}");
        }
        // The same words in other headers are the ones of somebody else.
        let (one, two) = ("authorization", "x-am-authorization");
        assert_ne!(from("1", doc! { one: "a" }), from("1", doc! { two: "a" }));
        assert_ne!(from("1", doc! { one: "a", two: "b" }), from("1", doc! { one: "b", two: "a" }));
        assert_ne!(from("1", doc! { one: "a" }), from("1", doc! {}));
        // Nobody is taken for a caller by the id they give their request.
        assert_ne!(from("1", doc! {}), Sender::number_of("1"));
    }

    /// The rows API Maker reads and writes for a request of an outside caller (a `deep`, a master save) are read and
    /// written as the caller : the hooks of their table run and the call is not let in as API Maker's own. For code,
    /// a call of its own whose hooks run as the code asked for its own call (`skipHookRunning`) ; for API Maker
    /// itself, a call of its own without the hooks.
    #[test]
    fn rows_read_for_an_outside_caller_are_read_as_the_caller() {
        // A request which arrived from outside : a person, an application, the admin panel.
        let arrived = Internals::default();
        assert!(arrived.serves_a_caller() && !arrived.as_the_caller());
        let rows = Internals::of_rows_for(&arrived).within(&arrived);
        assert!(rows.is_internal_api_call && !rows.skip_hook_execution && rows.for_caller && rows.as_the_caller());
        // The calls made for such a request carry the mark on : the rows a call of its own reads for it, its own
        // table again (the rows a remove by query gives back), are read for the caller too.
        let own = Internals { is_internal_api_call: true, skip_hook_execution: true, ..Internals::default() }
            .within(&arrived);
        assert!(own.for_caller && own.serves_a_caller() && !own.as_the_caller(), "its own table : no hooks again");
        let rows = Internals::of_rows_for(&own).within(&own);
        assert!(rows.as_the_caller() && !rows.skip_hook_execution);
        // A call of code : the rows are read as code reads them, the hooks as that call says.
        let of_code =
            Internals { skip_api_access_check: true, is_api_request_from_user: Some(false), ..Internals::default() };
        assert!(!of_code.serves_a_caller());
        let rows = Internals::of_rows_for(&of_code).within(&of_code);
        assert!(!rows.for_caller && !rows.as_the_caller() && rows.skip_api_access_check && !rows.skip_hook_execution);
        let rows = Internals::of_rows_for(&of_code).within(&Internals { skip_hook_execution: true, ..of_code.clone() });
        assert!(rows.skip_hook_execution && !rows.as_the_caller());
        // A call API Maker makes for itself, not for a request : its own, without the hooks.
        let itself = Internals { is_internal_api_call: true, skip_hook_execution: true, ..Internals::default() };
        assert!(!itself.serves_a_caller());
        let rows = Internals::of_rows_for(&itself);
        assert!(rows.skip_hook_execution && !rows.for_caller && !rows.as_the_caller());
    }

    #[test]
    fn a_call_made_for_a_request_whose_logs_are_kept_keeps_its_own() {
        let internal = || Internals { is_internal_api_call: true, ..Internals::default() };
        assert!(!internal().within(&Internals::default()).caller_keeps_logs);
        // The admin panel reads what the code of its request logged, and the code of the calls made for it.
        assert!(internal().within(&Internals { is_fe_request: true, ..Internals::default() }).caller_keeps_logs);
        // Code which keeps its logs keeps the ones of the calls made for its own calls.
        let of_code =
            Internals { is_api_request_from_user: Some(false), caller_keeps_logs: true, ..Internals::default() };
        assert!(internal().within(&of_code).caller_keeps_logs);
        assert!(Internals { caller_keeps_logs: true, ..internal() }.within(&Internals::default()).caller_keeps_logs);
    }

    use super::*;

    #[test]
    fn a_call_is_made_for_the_answers_its_request_is_made_for() {
        let made_for = |ids: &str| Internals { for_answers: Some(std::sync::Arc::from(ids)), ..Internals::default() };
        let of_code = |internals: Internals| Internals { is_api_request_from_user: Some(false), ..internals };
        for request in [made_for("above"), of_code(made_for("above"))] {
            let internal = Internals { is_internal_api_call: true, ..Internals::default() };
            assert_eq!(internal.within(&request).for_answers.as_deref(), Some("above"));
            assert_eq!(made_for("own above").within(&request).for_answers.as_deref(), Some("own above"));
        }
        assert_eq!(Internals::default().within(&Internals::default()).for_answers, None);
        // A request which arrives is made for none.
        assert_eq!(ApiRequest::default().internals.for_answers, None);
    }

    #[test]
    fn only_a_call_which_reads_rows_for_an_answer_notes_its_table_with_that_answer() {
        let noted = || crate::cache::MadeOf::under(None);
        let for_an_answer = Internals { made_of: Some(noted()), ..Internals::default() };
        let of_code = Internals { is_api_request_from_user: Some(false), ..for_an_answer.clone() };
        for request in [for_an_answer, of_code] {
            let own = noted();
            let reads = Internals { is_internal_api_call: true, made_of: Some(own.clone()), ..Internals::default() };
            let reads = reads.within(&request).made_of.expect("where the rows are noted");
            assert!(std::sync::Arc::ptr_eq(&reads, &own));
            // (Whatever else runs for the request says itself what it reads : a hook, where its code is run.)
            assert!(Internals::default().within(&request).made_of.is_none());
        }
        // A request which arrives reads for itself.
        assert!(ApiRequest::default().internals.made_of.is_none());
    }

    #[test]
    fn headers_are_read_as_javascript_reads_them() {
        let request = ApiRequest {
            headers: doc! { "x-am-meta": "TRUE", "x-empty": "", "x-n": 5, "a": "b" },
            ..ApiRequest::default()
        };
        assert!(request.header_is_true("x-am-meta"));
        assert!(!request.header_is_true("a"));
        assert!(!request.header_is_true("missing"));
        assert_eq!(request.header("a"), Some("b"));
        assert_eq!(request.header("x-n"), None);
        assert_eq!(request.header_or("x-empty", "DEFAULT"), "DEFAULT");
        assert_eq!(request.header_or("a", "DEFAULT"), "b");
    }

    /// `x-am-meta` stays on a request of the admin panel only : inside its encrypted channel, with the token of an
    /// administrator. A caller who has one of the two and not the other is any caller.
    #[test]
    fn only_the_admin_panel_keeps_the_meta_header() {
        let kept = |secure: bool, of_the_panel: bool| {
            let mut request = ApiRequest {
                headers: doc! { "x-am-meta": "true", "a": "b" },
                internals: Internals { is_fe_request: of_the_panel, ..Internals::default() },
                secure,
                ..ApiRequest::default()
            };
            request.meta_for_the_panel_only();
            request.headers
        };
        assert_eq!(kept(true, true), doc! { "x-am-meta": "true", "a": "b" });
        for (secure, of_the_panel) in [(false, false), (true, false), (false, true)] {
            assert_eq!(kept(secure, of_the_panel), doc! { "a": "b" }, "secure {secure}, of the panel {of_the_panel}");
        }
    }
}
