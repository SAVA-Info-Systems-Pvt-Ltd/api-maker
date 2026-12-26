//! What `g.sys` does for the code of an account (`SysGlobal`, `SGeneralUtils.sgApiHit`).
//!
//! A call of `g.sys.db` is a call of an API of a table, made inside the process : the API runs as it does for a
//! request, without asking who calls (the code is the account's own) and without hooks unless the call asks for
//! them. A call of `g.sys.system` or `g.sys.cache` is a system API.

use std::sync::{Arc, OnceLock};

use am_sandbox::{Called, Calls, There, Wrong};
use am_value::js::value::{is_nullish, is_truthy, to_text};
use am_value::json::raw::Form;
use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;

use crate::app::{App, collection};
use crate::cache::MadeOf;
use crate::consts::{InstanceApi, InstanceApiKind, header, path as api_path, status};
use crate::error::{Outcome, Thrown};
use crate::instance::Given;
use crate::instance::stream::Rows;
use crate::request::{ApiRequest, Internals, Sender};
use crate::system::SystemApi;
use crate::validation;

/// What a line of the logs of a run starts with when it names the request of a call the code made.
pub const REQUEST_ID_PREFIX: &str = "🆔_🆔";

/// The timeout calls of code get when the request of the code names none (`DEFAULT_UNDICI_TIMEOUT`).
const DEFAULT_TIMEOUT_MS: i32 = 600_000;

/// The categories of code whose calls never count as a step of a cycle (`sgApiHit`). `SSR` : the pages of the SSR
/// websites (`crate::ssr`).
const NEVER_A_CYCLE: [&str; 6] =
    ["CUSTOM_APIS", "SCHEDULERS", "PROCESS_INITIALIZER", "MIGRATION_SCRIPT", "AM_TEST_CASE", "SSR"];

/// `g.sys` of one run of code.
#[derive(Debug)]
pub struct Sys {
    app: Arc<App>,
    /// The category of the API the code belongs to.
    category: String,
    /// The path of the account of the code.
    admin_path: String,
    /// `g.req.params`, `g.req.headers` and `g.req.requestId` as they were when the code started. (`apiPath` is the path of the
    /// account of the code.)
    params: Document,
    headers: Document,
    request_id: Option<String>,
    /// The events the code was started by (`g.req.executedEvents`).
    executed_events: Bson,
    /// The run counts what its code runs, for the coverage of a run of test cases (`g.req.coverage`).
    covered: bool,
    /// Nobody keeps what the code logs : the answers of its calls carry no logs.
    quiet: bool,
    /// What a run of this code in the server itself was answered before it was given up ([`crate::lean`]), in the
    /// order of its calls : the same calls are answered the same here, and are not made twice.
    answered: crate::lean::AnsweredBefore,
    /// The calls are made as the visitor of a page of an SSR website (`ctx.api`) : the APIs ask who calls (the tokens
    /// among the headers of the request), and their hooks run, as for a request of the visitor's browser.
    visitor: bool,
    /// The answers the code runs for, which are kept once they are made ([`crate::cache::for_answers`]) : the calls are
    /// made for them, wherever they are answered.
    for_answers: Option<Arc<str>>,
    /// Where the tables are noted whose rows the calls read ([`crate::cache::noted_by_code`]).
    made_of: Option<Arc<MadeOf>>,
    /// The number of the request the code runs for ([`Sender::request`]), once something asked for it.
    for_request: OnceLock<u64>,
    /// The number of the program outside of the server which makes the calls, when one does ([`Sender::caller`]).
    caller: Option<u64>,
    /// The code runs on the machine of the server ([`Internals::on_the_machine`]).
    on_the_machine: bool,
}

/// What went wrong where code runs, as what a call throws : a list of errors as it is, an error of the language as
/// an exception.
fn thrown_of(wrong: Wrong) -> Thrown {
    match wrong {
        Wrong::Errors(errors) => Thrown::Errors(
            errors
                .into_iter()
                .map(|error| match error {
                    Bson::Document(error) => error,
                    other => doc! { "message": other },
                })
                .collect(),
        ),
        Wrong::Exception { message, stack } => {
            let mut exception = crate::error::Exception::new(message);
            exception.stack = stack;
            Thrown::from(exception)
        }
    }
}

/// What a call gives the code.
enum Gives {
    /// A value.
    Value(Bson),
    /// A value written already in the form of the runner : rows straight from the database.
    Written(am_sandbox::Written),
}

impl Gives {
    /// The value itself : what was written is read back.
    fn into_value(self) -> Bson {
        match self {
            Self::Value(value) => value,
            Self::Written(written) => {
                let read = am_value::json::parse(&String::from_utf8_lossy(&written.json)).unwrap_or(Bson::Null);
                if written.plain { read } else { am_sandbox::value::read(read) }
            }
        }
    }
}

/// What a call of an API of a table gave.
enum Tabled {
    /// Its answer.
    Given(Given),
    /// Its rows went to the code as they arrived.
    Streamed,
}

/// The function of the code which takes rows as they arrive : it is where the code runs, and is handed the
/// rows there.
struct RowsThere {
    there: Arc<dyn There>,
    /// What names the function for the runner of the code.
    to: Bson,
}

impl Rows for RowsThere {
    fn take<'a>(&'a self, rows: Vec<Bson>) -> BoxFuture<'a, Outcome<()>> {
        Box::pin(async move {
            let of = doc! { "to": self.to.clone(), "rows": rows };
            // What the function threw ends the call : a list of errors as it is, an error of the language in the
            // words of the kind of database of the rows.
            self.there.ask("rows", Bson::Document(of)).await.map(|_| ()).map_err(thrown_of)
        })
    }

    /// The form of the runner, when what is written reaches it as it is : the one which keeps the kinds of the
    /// values, as the runner of JavaScript reads it.
    fn form(&self) -> Option<Form> {
        self.there.takes_written().then_some(Form::Tagged)
    }

    fn take_written<'a>(&'a self, rows: crate::rows::Written) -> BoxFuture<'a, Outcome<()>> {
        Box::pin(async move {
            let of = rows_message(&self.to, &rows);
            self.there.ask_written("rows", of).await.map(|_| ()).map_err(thrown_of)
        })
    }
}

/// What [`RowsThere::take`] hands the runner for rows written already in its form, `{"to":…,"rows":[…]}` : the text the
/// values of the rows are written as, made around the text of the rows.
fn rows_message(to: &Bson, rows: &crate::rows::Written) -> Vec<u8> {
    let mut of = Vec::with_capacity(rows.json.len() + rows.ends.len() + 64);
    // The object of `to` as the writer of values writes it, opened again for the rows.
    let head = Bson::Document(doc! { "to": to.clone() });
    am_sandbox::value::write(&mut of, &head);
    of.pop();
    of.extend_from_slice(if of.len() > 1 { br#","rows":["# } else { br#""rows":["# });
    for (at, row) in rows.rows().enumerate() {
        if at > 0 {
            of.push(b',');
        }
        of.extend_from_slice(row);
    }
    of.extend_from_slice(b"]}");
    of
}

/// How `g.sys.db.<name>` is an API of a table.
struct TableCall {
    kind: InstanceApiKind,
    method: &'static str,
    /// The validations of what the call was given : by the schema of the table, and without one.
    validation: (&'static str, &'static str),
}

fn table_call(name: &str) -> Option<TableCall> {
    use InstanceApiKind as K;
    let (kind, method, validation) = match name {
        "getAll" => (K::GetAll, "GET", ("SysApiGetAll", "GetAllGen")),
        "query" => (K::Query, "POST", ("SysApiQuery", "QueryGen")),
        "getById" => (K::GetById, "GET", ("SysApiGetById", "GetByIdGen")),
        "saveSingleOrMultiple" => (K::BulkInsert, "POST", ("SysApiSaveSingleOrMultiple", "SaveSingleOrMultipleGen")),
        "masterSave" => (K::MasterSave, "POST", ("MasterSave", "MasterSaveGen")),
        "arrayOperations" => (K::ArrayOperations, "PUT", ("SysApiArrayOperations", "ArrayOperationsGen")),
        "updateById" => (K::UpdateById, "PUT", ("SysApiUpdateById", "UpdateByIdGen")),
        "updateMany" => (K::UpdateMany, "PUT", ("SysApiUpdateMany", "UpdateManyGen")),
        "replaceById" => (K::ReplaceById, "PUT", ("SysApiReplaceById", "ReplaceByIdGen")),
        "removeById" => (K::DeleteById, "DELETE", ("SysApiRemoveById", "RemoveByIdGen")),
        "removeByQuery" => (K::QueryDelete, "POST", ("SysApiRemoveByQuery", "RemoveByQueryGen")),
        "aggregate" => (K::Aggregate, "POST", ("SysApiAggregate", "AggregateGen")),
        "count" => (K::Count, "POST", ("SysApiCount", "CountGen")),
        "distinct" => (K::Distinct, "GET", ("Distinct", "DistinctGen")),
        "distinctQuery" => (K::DistinctQuery, "POST", ("SysApiDistinctQuery", "DistinctQueryGen")),
        // Rows as they arrive : each is handed to a function of the code.
        "getAllByStream" => (K::GetAllStream, "GET", ("GetAllByStream", "GetAllByStreamGen")),
        "queryByStream" => (K::QueryStream, "POST", ("QueryByStream", "QueryByStreamGen")),
        _ => return None,
    };
    Some(TableCall { kind, method, validation })
}

impl Sys {
    /// `g.sys` for code of `category` of the account with path `admin_path`, running on the request `req`
    /// (`g.req`).
    #[must_use]
    pub fn new(app: Arc<App>, category: &str, admin_path: &str, req: &Document) -> Self {
        let part = |name: &str| req.get_document(name).ok().cloned().unwrap_or_default();
        let mut params = part("params");
        // The calls of code go to its own account. What code wrote there (a hook which ran before it, too) names no other one.
        if !admin_path.is_empty() && params.contains_key("apiPath") {
            params.insert("apiPath", admin_path);
        }
        Self {
            app,
            category: category.to_owned(),
            admin_path: admin_path.to_owned(),
            params,
            headers: part("headers"),
            executed_events: req.get("executedEvents").cloned().unwrap_or(Bson::Undefined),
            request_id: req.get("requestId").filter(|id| is_truthy(id)).map(to_text),
            covered: req.get("coverage").is_some_and(is_truthy),
            quiet: false,
            answered: crate::lean::AnsweredBefore::default(),
            visitor: false,
            for_answers: None,
            made_of: None,
            for_request: OnceLock::new(),
            caller: None,
            on_the_machine: false,
        }
    }

    /// `g.sys` of code which runs on the machine of the server (`runOnNativeProcess`), and in no sandbox.
    #[must_use]
    pub(crate) fn on_the_machine(mut self, is: bool) -> Self {
        self.on_the_machine = is;
        self
    }

    /// `g.sys` whose calls are made for answers which are kept once they are made ([`crate::cache::for_answers`]).
    #[must_use]
    pub fn for_answers(mut self, for_answers: Option<Arc<str>>) -> Self {
        self.for_answers = for_answers;
        self
    }

    /// `g.sys` which notes the tables its calls read, for an answer which is given only while they do not change
    /// ([`crate::cache::noted_by_code`]). What the calls write is not noted : the code wrote it itself.
    #[must_use]
    pub fn made_of(mut self, made_of: Option<Arc<MadeOf>>) -> Self {
        self.made_of = made_of;
        self
    }

    /// `g.sys` of code which runs for the request with this number, whatever the id of its own is : it belongs to code which
    /// called for it.
    #[must_use]
    pub(crate) fn for_request(mut self, number: Option<u64>) -> Self {
        if let Some(number) = number {
            self.for_request = OnceLock::from(number);
        }
        self
    }

    /// `g.sys` of a program outside of the server, whose calls come one by one.
    #[must_use]
    pub(crate) fn called_by(mut self, caller: u64) -> Self {
        self.caller = Some(caller);
        self
    }

    /// Who sends the statements of the code.
    fn sender(&self) -> Sender {
        let number = || self.request_id.as_deref().map_or_else(Sender::number_of_a_run, Sender::number_of);
        Sender { request: *self.for_request.get_or_init(number), caller: self.caller }
    }

    /// The code whose calls these are ended, in the agent of its runner. Gives whether it left a transaction open, which waits
    /// for the rest of its request ([`Self::request_is_over`]).
    #[must_use]
    pub fn leaves_open(&self) -> bool {
        self.app.is_anything_open() && {
            let number = self.sender().request;
            // (Code which has no request is a whole by itself.)
            if self.request_id.is_none() {
                self.app.request_is_over(number);
            }
            self.app.engines.request_can_be_over(number)
        }
    }

    /// The request is over which the code ran for.
    pub fn request_is_over(&self) {
        self.app.request_is_over(self.sender().request);
    }

    /// What the calls read so far, for who started the run of the code in another process ([`MadeOf::noted`]). `None` when
    /// nobody asks for it.
    #[must_use]
    pub fn noted(&self) -> Option<Bson> {
        self.made_of.as_ref().map(|made_of| made_of.noted())
    }

    /// `g.sys` whose calls are made as a visitor of an SSR website : the APIs check the tokens of the headers of the
    /// request, and run their hooks.
    #[must_use]
    pub(crate) fn for_visitor(mut self) -> Self {
        self.visitor = true;
        self
    }

    /// `g.sys` which answers the first calls of the code with what a run of the same code on the same request
    /// was answered already ([`crate::lean::Answered`]) : as long as the code makes the same calls, in their order.
    #[must_use]
    pub(crate) fn answered(mut self, answered: Vec<crate::lean::Answered>) -> Self {
        self.answered = crate::lean::AnsweredBefore::of(answered);
        self
    }

    /// `g.sys` whose calls carry no logs : nobody keeps what the code of the run logs.
    #[must_use]
    pub fn quiet(mut self, quiet: bool) -> Self {
        self.quiet = quiet;
        self
    }

    /// What a call gives : the data of the answer, or the whole answer when the code asked for it. The errors of
    /// an answer are thrown.
    async fn dispatch(
        &self,
        api: &str,
        mut args: Vec<Bson>,
        there: Arc<dyn There>,
        logs: &mut Vec<String>,
    ) -> Outcome<Gives> {
        if api == RECORDED_CHANGES {
            let full = args.get(1).is_some_and(is_truthy);
            return self.recorded_changes(args.first(), logs, full).await.map(Gives::Value);
        }
        if api == crate::code_locks::GET || api == crate::code_locks::RELEASE {
            let full = args.get(1).is_some_and(is_truthy);
            return self.code_lock(api, args.first(), full).await.map(Gives::Value);
        }
        if api == crate::signatures::VERIFY {
            let full = args.get(1).is_some_and(is_truthy);
            let answered = crate::signatures::Asked::of(args.first().unwrap_or(&Bson::Undefined))
                .map(|asked| Bson::Boolean(asked.holds(crate::instance::now_millis())))
                .map_err(|said| Thrown::Errors(vec![doc! { "code": status::BAD_REQUEST, "message": said }]));
            return whole(answered, full).map(Gives::Value);
        }
        if let Some(system) = SystemApi::of_call(api) {
            let (body, full) = self.system_body(system, args);
            // The value is made at once when the whole way of a system API would do nothing more for the call.
            if !full && let Some(value) = self.at_once(system, &body, logs).await {
                return Ok(Gives::Value(value));
            }
            return self.system(system, body, full, there, logs).await.map(Gives::Value);
        }
        // What a test case uses is for the code of a test case.
        if api.starts_with("test.") && self.category != "AM_TEST_CASE" {
            return Err(Thrown::exception(format!("g.sys.{api} is only available inside a test case.")));
        }
        if api == "test.customApi" {
            return self.custom_api_for_test(args.first()).await.map(Gives::Value);
        }
        let (schema, name) = match api.strip_prefix("db.gen.") {
            Some(name) => (false, name.strip_suffix("Gen").unwrap_or(name)),
            None => match api.strip_prefix("db.") {
                Some(name) => (true, name),
                None => return Err(not_here(api)),
            },
        };
        let Some(call) = table_call(name) else { return Err(not_here(api)) };
        if matches!(call.kind, InstanceApiKind::GetAllStream | InstanceApiKind::QueryStream) {
            // The function of the code which takes the rows stays where the code is : the call names it.
            let to = args.get(1).and_then(Bson::as_document).and_then(|named| named.get("$rows")).cloned();
            let asked = if args.is_empty() { Bson::Undefined } else { args.swap_remove(0) };
            let sink = RowsThere { there, to: to.unwrap_or(Bson::Undefined) };
            return match self.table(schema, &call, asked, Some(&sink), logs, false).await? {
                Tabled::Streamed | Tabled::Given(_) => Ok(Gives::Value(Bson::Undefined)),
            };
        }
        let full = args.get(1).is_some_and(is_truthy);
        let asked = if args.is_empty() { Bson::Undefined } else { args.swap_remove(0) };
        // Rows which are written straight from what the database sends are written in the form the runner of the
        // code reads.
        let plain = there.is_plain();
        match self.table(schema, &call, asked, None, logs, plain).await? {
            Tabled::Given(given) => from_given(given, full, plain),
            Tabled::Streamed => Ok(Gives::Value(Bson::Undefined)),
        }
    }

    /// What a system API answers the code at once ([`crate::system::at_once`]) : the value the whole way of the API gives
    /// ([`Self::system`]), without the work of a request of a system API, when that work would change nothing for the
    /// call. That is, the call is code's own (no visitor of a website, no token of the admin panel, no run of the panel,
    /// no headers of its own, an origin its account allows), the hooks of the API do not run for it (they run for code
    /// only when its request asks : `skipHookRunning`), and it is no step of a cycle (a call which is one gets an id of
    /// its own). `body` is what the API takes, made of the call ([`Self::system_body`]) ; the caller checked that the
    /// code asks for the value and not for the whole answer. `None` : the call goes the whole way, which says every
    /// error in its own words.
    ///
    /// The logs of the code get the id of the request of the call, as from the whole way.
    async fn at_once(&self, api: SystemApi, body: &Bson, logs: &mut Vec<String>) -> Option<Bson> {
        if self.visitor || !crate::system::at_once::answers(api) {
            return None;
        }
        let of_request = |name: &str| self.params.get(name).filter(|value| !is_nullish(value));
        if !of_request("skipHookRunning").is_none_or(is_truthy) || of_request("headers").is_some() {
            return None;
        }
        let no_cycle = NEVER_A_CYCLE.contains(&self.category.as_str())
            || self.category == "INSTANCES"
            || of_request("noCycle").is_some_and(is_truthy);
        if !no_cycle {
            return None;
        }
        let sent = |name: &str| self.headers.get(name).filter(|value| is_truthy(value)).map(to_text);
        if sent(header::AUTHORIZATION).is_some() || sent(header::CODE_EXEC_ID).is_some() {
            return None;
        }
        let api_path =
            self.params.get("apiPath").filter(|path| is_truthy(path)).map_or_else(|| self.admin_path.clone(), to_text);
        let user = self.app.account_of_path(&api_path).await.ok()??;
        if let Some(origin) = sent(header::ORIGIN)
            && !crate::instance::fill::origin_allowed(&origin, &user)
        {
            return None;
        }
        let token = sent(header::AUTHORIZATION_AM).unwrap_or_default();
        // `body ?? {}` : what the API is given.
        let empty = Bson::Document(Document::new());
        let body = if is_nullish(body) { &empty } else { body };
        let value = crate::system::at_once::answer(&self.app, &user, api, body, &self.params, &token).await?;
        #[cfg(test)]
        {
            *AT_ONCE.lock().entry((self.admin_path.clone(), api.id())).or_default() += 1;
        }
        logs.push(format!("{REQUEST_ID_PREFIX}{}", uuid::Uuid::new_v4()));
        Some(value)
    }

    /// `g.sys.system.applyRecordedChanges` : the changes the panel recorded into a migration script, made on this
    /// installation ([`crate::recorder::apply`]). Every code of the account calls it, as it calls the other system
    /// APIs : a migration script when a deploy runs it, the same script sent from the page of API testing (which runs
    /// as a custom API), a custom API, a scheduler, a test case. Only a call made as the visitor of an SSR website is
    /// refused ([`Self::recorded_changes_made`]). The agent of a runner hands it to its server : the server reaches the
    /// databases, and keeps what became of each change.
    async fn recorded_changes(&self, asked: Option<&Bson>, logs: &mut Vec<String>, full: bool) -> Outcome<Bson> {
        if self.app.agent.is_some() {
            return Err(Thrown::NotDone("the recorded changes are made by the server"));
        }
        let made = self.recorded_changes_made(asked, logs).await;
        if !full {
            return made;
        }
        // The whole answer : what was made, or the errors, never thrown.
        Ok(Bson::Document(match made {
            Ok(data) => doc! { "success": true, "statusCode": 200, "data": data },
            Err(Thrown::NotDone(what)) => return Err(Thrown::NotDone(what)),
            Err(thrown) => {
                let errors = match thrown {
                    Thrown::Errors(errors) => errors,
                    other => vec![doc! { "message": crate::system::indexes::said(&other) }],
                };
                let code = errors.first().and_then(|error| error.get("code")).cloned().unwrap_or(Bson::Int32(500));
                doc! { "success": false, "statusCode": code, "data": Bson::Null, "errors": errors }
            }
        }))
    }

    /// [`Self::recorded_changes`], thrown when it fails. The category of the code says nothing here : a migration
    /// script, a custom API, a scheduler… all make the changes. The calls of a visitor of an SSR website are the ones
    /// its browser could make, and no request of a browser reaches the recorded changes : such a call is refused.
    async fn recorded_changes_made(&self, asked: Option<&Bson>, logs: &mut Vec<String>) -> Outcome<Bson> {
        if self.visitor {
            return Err(Thrown::Errors(vec![doc! {
                "code": status::FORBIDDEN,
                "message": format!("g.sys.{RECORDED_CHANGES} can not be called as the visitor of a website."),
            }]));
        }
        let asked = crate::recorder::apply::Asked::of(asked.unwrap_or(&Bson::Undefined))?;
        let Some(user) = self.app.account_of_path(&self.admin_path).await? else {
            return Err(Thrown::exception(format!("Invalid user path '{}' provided.", self.admin_path)));
        };
        let results = crate::recorder::apply::apply(&self.app, &user, &asked, logs).await?;
        if let Some(failed) = crate::recorder::apply::failure_of(&results) {
            return Err(failed);
        }
        Ok(Bson::Array(results.into_iter().map(Bson::Document).collect()))
    }

    /// `g.sys.system.getLock` and `g.sys.system.releaseLock` ([`crate::code_locks`]) : answered where the code runs, by
    /// the agent of its runner on its own connection to Redis, never by the server of the runner. The whole answer
    /// when the code asked for it.
    async fn code_lock(&self, api: &str, asked: Option<&Bson>, full: bool) -> Outcome<Bson> {
        let answered = self.code_lock_answer(api, asked.unwrap_or(&Bson::Undefined)).await;
        whole(answered, full)
    }

    /// [`Self::code_lock`], thrown when it fails : the lock `getLock` answers, whether `releaseLock` gave the lock back.
    async fn code_lock_answer(&self, api: &str, asked: &Bson) -> Outcome<Bson> {
        use crate::code_locks::{self as locks, Trouble};
        let thrown = |trouble: Trouble| match trouble {
            Trouble::Asked(said) => Thrown::Errors(vec![doc! { "code": status::BAD_REQUEST, "message": said }]),
            Trouble::Redis(said) => Thrown::exception(said),
        };
        if api == locks::GET {
            let asked = locks::Asked::of(asked).map_err(|said| thrown(Trouble::Asked(said)))?;
            let lock = locks::get(&self.app, &self.admin_path, &asked).await.map_err(thrown)?;
            if asked.throw_if_not_acquired && !lock.acquired {
                return Err(Thrown::Errors(vec![doc! {
                    "code": status::BAD_REQUEST,
                    "message": format!("The lock '{}' is held by others : it was not taken.", asked.name),
                }]));
            }
            return Ok(Bson::Document(lock.to_document()));
        }
        // A lock which was not taken has no token : nothing is given back.
        match locks::token_of(asked).map_err(|said| thrown(Trouble::Asked(said)))? {
            Some(token) => locks::release(&self.app, &self.admin_path, &token).await.map(Bson::Boolean).map_err(thrown),
            None => Ok(Bson::Boolean(false)),
        }
    }

    /// The code of a custom API of the account for `g.sys.test.runCustomApi` (`getCustomApiOfAdmin`,
    /// `getCustomApiCodeForTest`) : the JavaScript it serves, or the one of a version of it, compiled when the
    /// version never was. With its name, path and method, for the request of the test.
    async fn custom_api_for_test(&self, options: Option<&Bson>) -> Outcome<Bson> {
        let options = options.and_then(Bson::as_document).cloned().unwrap_or_default();
        let name = options.get("name").map(to_text).unwrap_or_default();
        let user = self.app.account_of_path(&self.admin_path).await?;
        let user_id = user.as_ref().and_then(|user| user.get_object_id("_id").ok());
        let api = match user_id {
            Some(user) => {
                self.app.find_one(collection::CUSTOM_APIS, doc! { "user": user, "name": &name, "active": true }).await?
            }
            None => None,
        };
        let Some(api) = api else { return Err(Thrown::exception(format!("Custom API '{name}' not found."))) };
        // Code in a language API Maker does not run is refused, in the words a run of it gets.
        crate::code::CodeToRun { language: crate::code::language_of(&api), ..crate::code::CodeToRun::default() }
            .family()?;
        let text = |document: &Document, field: &str| {
            document.get_str(field).ok().filter(|text| !text.is_empty()).map(str::to_owned)
        };
        let version = options.get("version").filter(|version| is_truthy(version)).map(to_text);
        let (code, map) = if let Some(version) = version {
            let versions = api
                .get_array("versions")
                .map(|versions| versions.iter().filter_map(Bson::as_document).collect::<Vec<_>>())
                .unwrap_or_default();
            let found = versions.into_iter().find(|item| {
                item.get("version").map(to_text).as_deref() == Some(version.as_str())
                    || item.get("name").map(to_text).as_deref() == Some(version.as_str())
            });
            let Some(found) = found else {
                return Err(Thrown::exception(format!("Custom API '{name}' has no version '{version}'.")));
            };
            match text(found, "apiCodeStrJS") {
                Some(code) => (code, text(found, "apiCodeStrMap")),
                None => {
                    let compiled = compiled_for_test(found.get_str("apiCodeStr").unwrap_or_default()).await?;
                    (compiled.code, Some(compiled.map))
                }
            }
        } else {
            match text(&api, "functionCodeJS") {
                Some(code) => (code, text(&api, "functionCodeMap")),
                None => {
                    let compiled = compiled_for_test(api.get_str("functionCode").unwrap_or_default()).await?;
                    (compiled.code, Some(compiled.map))
                }
            }
        };
        Ok(Bson::Document(doc! {
            "name": api.get("name").cloned().unwrap_or(Bson::String(name)),
            "path": api.get("path").cloned().unwrap_or(Bson::Undefined),
            "requestMethod": api.get("requestMethod").cloned().unwrap_or(Bson::Undefined),
            "code": code,
            "codeSourceMap": map.map_or(Bson::Undefined, Bson::String),
        }))
    }

    /// Calls an API of a table (`sgApiHit` for `EApiPaths.GEN` and `EApiPaths.SCHEMA`).
    async fn table(
        &self,
        schema: bool,
        call: &TableCall,
        asked: Bson,
        rows: Option<&dyn Rows>,
        logs: &mut Vec<String>,
        plain: bool,
    ) -> Outcome<Tabled> {
        use InstanceApiKind as K;
        // What a call without an object is given can not name a table : the validation says what is missing.
        let mut query = match asked {
            Bson::Document(query) => query,
            other => {
                let name = if schema { call.validation.0 } else { call.validation.1 };
                validation::validate(name, &other, true).map_err(Thrown::validation)?;
                Document::new()
            }
        };
        // `query.find = query.find || {}`, for the calls which filter.
        if matches!(call.kind, K::Query | K::QueryStream | K::QueryDelete | K::Count | K::DistinctQuery)
            && !query.get("find").is_some_and(is_truthy)
        {
            query.insert("find", Document::new());
        }
        // What the answer of a write holds (`returnData`) : the validations have no such key (the one of
        // `removeByQuery` refuses every key it does not name), so it is taken out before them. It
        // goes to the API where the API reads it : in the body of a removal by query and of an update of many rows,
        // in the query of a save.
        let return_data = match call.kind {
            K::QueryDelete | K::UpdateMany | K::BulkInsert | K::MasterSave => {
                query.remove(crate::consts::text::RETURN_DATA).filter(|flag| !is_nullish(flag))
            }
            _ => None,
        };

        let given = |name: &str| query.get(name).filter(|value| !is_nullish(value));
        let text_of = |name: &str| given(name).filter(|value| is_truthy(value)).map(to_text).unwrap_or_default();
        // Hooks are not run for an API code calls, unless the call asks for them. A visitor's call runs them always.
        let skip_hooks = !self.visitor && given("skipHookRunning").is_none_or(is_truthy);
        let streams = matches!(call.kind, K::GetAllStream | K::QueryStream);
        let no_cycle = if NEVER_A_CYCLE.contains(&self.category.as_str()) {
            true
        } else if self.category == "INSTANCES" {
            // A call which runs hooks can come back to the API it was made from.
            skip_hooks
        } else {
            // Rows as they arrive never count as a step of a cycle.
            streams || given("noCycle").is_some_and(is_truthy)
        };

        let api_path =
            self.params.get("apiPath").filter(|path| is_truthy(path)).map_or_else(|| self.admin_path.clone(), to_text);
        let collection = match given("collection").filter(|value| is_truthy(value)) {
            Some(collection) => to_text(collection),
            None => text_of("table"),
        };
        // Every parameter is a text, and what is not given an empty one.
        let flag = |on: bool| if on { "true".to_owned() } else { String::new() };
        let mut params = doc! {
            "apiPath": api_path.clone(),
            "instanceName": text_of("instance"),
            "database": text_of("database"),
            "collection": collection.clone(),
            "skipHookRunning": flag(skip_hooks),
            "id": text_of("id"),
            "primaryKey": text_of("primaryKey"),
            "field": text_of("distinctField"),
            "order": text_of("order"),
        };
        if schema && matches!(call.kind, K::UpdateById | K::ReplaceById | K::MasterSave) {
            params.insert("skipConcurrencyControl", flag(given("skipConcurrencyControl").is_none_or(is_truthy)));
        }
        params.insert("noCycle", flag(no_cycle));

        let id_path = || {
            let key = given("primaryKey").filter(|key| is_truthy(key)).map(|key| format!("/{}", to_text(key)));
            format!("{}{}", js_text(query.get("id")), key.unwrap_or_default())
        };
        let distinct_path = || format!("/distinct/{}/{}", js_text(query.get("distinctField")), text_of("order"));
        let append = match call.kind {
            K::GetAll => "/".to_owned(),
            K::Query => "/query".to_owned(),
            K::GetById => format!("/get-by-id/{}", id_path()),
            K::BulkInsert => "/save-single-or-multiple".to_owned(),
            K::MasterSave => "/master-save".to_owned(),
            K::ArrayOperations => "/array-operations".to_owned(),
            K::UpdateById => format!("/update-by-id/{}", id_path()),
            K::UpdateMany => "/update-many".to_owned(),
            K::ReplaceById => format!("/replace-by-id/{}", id_path()),
            K::DeleteById => format!("/{}", id_path()),
            K::QueryDelete => "/query/delete".to_owned(),
            K::Aggregate => "/aggregate".to_owned(),
            K::Count => "/count".to_owned(),
            K::Distinct | K::DistinctQuery => distinct_path(),
            K::GetAllStream => "/stream".to_owned(),
            K::QueryStream => "/query-stream".to_owned(),
        };
        let base = if schema { api_path::SCHEMA } else { api_path::GEN };
        let url = format!(
            "{base}/{api_path}/{}/{}/{}{append}",
            js_text(query.get("instance")),
            js_text(query.get("database")),
            js_text(given("collection").filter(|value| is_truthy(value)).or_else(|| query.get("table"))),
        );

        // The headers of the request of the code, with what the call adds (`getHeadersForUndici`).
        let mut headers = self.headers_for(given("headers"));
        let request_id = if no_cycle {
            None
        } else {
            headers.get_str(header::REQUEST_ID).ok().filter(|id| !id.is_empty()).map(str::to_owned)
        };
        if given("noCycle").is_some_and(is_truthy) {
            headers.remove(header::REQUEST_ID);
        }

        // What the call was given is checked as it is, and then handed on : it is not copied for the check, nor for
        // the body of the API (the rows of a save of many rows travel once).
        let name = if schema { call.validation.0 } else { call.validation.1 };
        let checked = Bson::Document(query);
        validation::validate(name, &checked, true).map_err(Thrown::validation)?;
        let Bson::Document(mut query) = checked else { unreachable!("the query was made an object just above") };

        // What the API gets as its query and as its body : the query is written first (its objects as the text of
        // their JSON, `stringifyObjectsForQueryParams`), then the parts of the body are taken out of the call.
        let sent = match call.kind {
            K::GetAll | K::GetAllStream => query.get_document("queryParams").ok(),
            K::GetById | K::DeleteById | K::UpdateById | K::ReplaceById => Some(&query),
            _ => None,
        };
        let mut sent_query = Bson::Document(sent.map(query_as_texts).unwrap_or_default());
        let body = match call.kind {
            K::GetAll | K::GetAllStream | K::GetById | K::DeleteById | K::Distinct => Bson::Undefined,
            K::Query | K::QueryStream => Bson::Document(take_body_of_query(&mut query)),
            K::BulkInsert | K::MasterSave => query.remove("saveData").unwrap_or(Bson::Undefined),
            K::ArrayOperations => Bson::Document(take_parts(&mut query, &["find", "operations"])),
            K::UpdateById | K::ReplaceById => query.remove("updateData").unwrap_or(Bson::Undefined),
            K::UpdateMany => Bson::Document(take_parts(&mut query, &["find", "updateData"])),
            K::QueryDelete => Bson::Document(take_parts(&mut query, &["find"])),
            K::Aggregate => query.remove("aggregateQuery").unwrap_or(Bson::Undefined),
            K::Count | K::DistinctQuery => Bson::Document(query),
        };
        // `body ?? {}` : an empty text, `0` and `false` reach the API as they are.
        let mut body = if is_nullish(&body) { Bson::Document(Document::new()) } else { body };
        if let Some(flag) = return_data {
            let place = if matches!(call.kind, K::BulkInsert | K::MasterSave) { &mut sent_query } else { &mut body };
            if let Bson::Document(place) = place {
                place.insert(crate::consts::text::RETURN_DATA, flag);
            }
        }

        let request_id = request_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        headers.insert(header::REQUEST_ID, request_id.clone());
        let api = InstanceApi { kind: call.kind, schema };
        let request = ApiRequest {
            method: call.method.to_owned(),
            url,
            headers,
            params,
            query: sent_query,
            body,
            internals: Internals {
                is_internal_api_call: false,
                skip_api_access_check: !self.visitor,
                is_api_request_from_user: if self.visitor { None } else { Some(false) },
                skip_hook_execution: skip_hooks,
                caller_keeps_logs: !self.quiet,
                plain_code: plain,
                // The rows of a stream go to the runner of the code written once, in its form, when it takes them so.
                code_rows: rows.and_then(|rows| rows.form()),
                for_answers: self.for_answers.clone(),
                made_of: if api.modifies_data() { None } else { self.made_of.clone() },
                sender: Some(self.sender()),
                ..Internals::default()
            },
            request_id: request_id.clone(),
            request_time: crate::instance::now_millis(),
            remote_ip: "127.0.0.1".to_owned(),
            there: None,
            files: None,
            secure: false,
        };
        if let Some(rows) = rows {
            crate::instance::stream_from_code(&self.app, request, api, rows).await?;
            return Ok(Tabled::Streamed);
        }
        let mut given = crate::instance::call_from_code(&self.app, request, api).await?;
        take_logs(&mut given, &request_id, logs);
        Ok(Tabled::Given(given))
    }

    /// What a call of a system API was given, as the body the API takes (`SysGlobal`), and whether the call asked for the
    /// whole answer with it.
    ///
    /// What the call was given is taken into the body, not copied : the data to encrypt, the request of
    /// `callExternalApi`, the rows to check travel once. The flags are read before. The body of `getSecret` names the
    /// request the code runs on (`parentParams`) without its values : they are put in on the whole way
    /// ([`Self::system`]), the way at once reads them where they are.
    fn system_body(&self, api: SystemApi, mut args: Vec<Bson>) -> (Bson, bool) {
        use SystemApi as A;
        let flag = |args: &[Bson], index: usize| {
            args.get(index).filter(|value| !matches!(value, Bson::Undefined)).is_some_and(is_truthy)
        };
        let is_boolean = |args: &[Bson], index: usize| matches!(args.get(index), Some(Bson::Boolean(_)));
        match api {
            // `encrypt(data, true)` : the flag of the whole answer can come right after the data.
            A::EncryptData | A::DecryptData => {
                let flag_second = is_boolean(&args, 1);
                let full = if flag_second { flag(&args, 1) } else { flag(&args, 3) };
                let mut body = Document::new();
                body.insert("data", taken(&mut args, 0));
                body.insert("algorithm", if flag_second { Bson::Undefined } else { taken(&mut args, 1) });
                body.insert("pass", taken(&mut args, 2));
                (Bson::Document(body), full)
            }
            A::GetSecret => {
                // The name of another secret, or the flag of the whole answer in its place.
                let other = args.get(1).and_then(Bson::as_str).filter(|name| !name.is_empty()).map(str::to_owned);
                let full = if is_boolean(&args, 1) { flag(&args, 1) } else { flag(&args, 2) };
                let mut body = Document::new();
                body.insert("keys", taken(&mut args, 0));
                body.insert("parentParams", Bson::Undefined);
                body.insert("fromSecretName", other.map_or(Bson::Undefined, Bson::String));
                (Bson::Document(body), full)
            }
            A::GetRedisKey => {
                let full = flag(&args, 1);
                (Bson::Document(doc! { "keys": taken(&mut args, 0) }), full)
            }
            A::RemoveRedisKey => {
                let full = flag(&args, 1);
                let keys = match taken(&mut args, 0) {
                    Bson::String(name) => Bson::Array(vec![Bson::String(name)]),
                    other => other,
                };
                (Bson::Document(doc! { "keys": keys }), full)
            }
            A::SetRedisKey => {
                let full = flag(&args, 3);
                let body = match taken(&mut args, 0) {
                    items @ Bson::Array(_) => items,
                    name => {
                        let mut item = Document::new();
                        item.insert("key", name);
                        item.insert("value", taken(&mut args, 1));
                        item.insert("ttl", taken(&mut args, 2));
                        Bson::Array(vec![Bson::Document(item)])
                    }
                };
                (body, full)
            }
            // An event : its name, what it carries, and which of its listeners run. The events the code was
            // started by go with it, so that an event does not start itself again.
            A::EmitEvent => {
                let full = flag(&args, 3);
                let mut body = Document::new();
                body.insert("name", taken(&mut args, 0));
                body.insert("eventData", taken(&mut args, 1));
                body.insert("executeListeners", taken(&mut args, 2));
                body.insert("executedEvents", self.executed_events.clone());
                (Bson::Document(body), full)
            }
            A::EmitEventWs => {
                let full = flag(&args, 2);
                let mut body = Document::new();
                body.insert("name", taken(&mut args, 0));
                body.insert("eventData", taken(&mut args, 1));
                (Bson::Document(body), full)
            }
            // The name of an API, or an object which names it.
            A::ResetRedisCacheCustomApis | A::ResetRedisCacheSystemApis => {
                let full = flag(&args, 1);
                let mut body = Document::new();
                match taken(&mut args, 0) {
                    Bson::String(name) => {
                        body.insert("name", name);
                    }
                    Bson::Document(mut named) => {
                        body.insert("name", named.remove("name").unwrap_or(Bson::Undefined));
                    }
                    _ => {}
                }
                (Bson::Document(body), full)
            }
            // The other APIs take what they were given as their body.
            _ => {
                let full = flag(&args, 1);
                (taken(&mut args, 0), full)
            }
        }
    }

    /// Calls a system API (`sgApiHit` for `EApiPaths.SYSTEM_API`) with the body the call made ([`Self::system_body`]),
    /// `full` when the call asked for the whole answer with it.
    async fn system(
        &self,
        api: SystemApi,
        mut body: Bson,
        full: bool,
        there: Arc<dyn There>,
        logs: &mut Vec<String>,
    ) -> Outcome<Bson> {
        use SystemApi as A;
        // A read of the secret names the request the code runs on : an installed bundle of APIs reads its own keys.
        if api == A::GetSecret
            && let Bson::Document(body) = &mut body
        {
            body.insert("parentParams", self.params.clone());
        }
        // A query for a database is checked before it is sent, in the words of a call of code.
        if api == A::ExecutePlainQuery {
            validation::validate("SysInternalExecuteQuery", &body, true).map_err(Thrown::validation)?;
        }

        // A call from code never asks who calls. What says whether the hooks of the API run and whether the
        // call counts as a step of a cycle is read from the parameters of the request the code runs for (`bp`
        // is `g.req.params` for a system API) : a request which was called with its hooks hands that on to
        // the calls of its code.
        let api_path =
            self.params.get("apiPath").filter(|path| is_truthy(path)).map_or_else(|| self.admin_path.clone(), to_text);
        let of_request = |name: &str| self.params.get(name).filter(|value| !is_nullish(value));
        let text_of = |name: &str| of_request(name).filter(|value| is_truthy(value)).map(to_text).unwrap_or_default();
        let skip_hooks = !self.visitor && of_request("skipHookRunning").is_none_or(is_truthy);
        let asked_no_cycle = of_request("noCycle").is_some_and(is_truthy);
        let no_cycle = if NEVER_A_CYCLE.contains(&self.category.as_str()) {
            true
        } else if self.category == "INSTANCES" {
            skip_hooks
        } else {
            asked_no_cycle
        };
        let mut headers = self.headers_for(of_request("headers"));
        let request_id = match headers.get_str(header::REQUEST_ID).ok().filter(|id| !id.is_empty() && !no_cycle) {
            Some(id) => id.to_owned(),
            None => uuid::Uuid::new_v4().to_string(),
        };
        // A request which was asked not to count is sent without its id : the id it gets is its last header.
        if asked_no_cycle {
            headers.remove(header::REQUEST_ID);
        }
        headers.insert(header::REQUEST_ID, request_id.clone());
        // Every parameter is a text, and what is not given an empty one.
        let flag = |on: bool| if on { "true" } else { "" };
        let collection = match of_request("collection").filter(|value| is_truthy(value)) {
            Some(collection) => to_text(collection),
            None => text_of("table"),
        };
        let params = doc! {
            "apiPath": api_path.clone(),
            "instanceName": text_of("instance"),
            "database": text_of("database"),
            "collection": collection,
            "skipHookRunning": flag(skip_hooks),
            "id": text_of("id"),
            "primaryKey": text_of("primaryKey"),
            "field": text_of("distinctField"),
            "order": text_of("order"),
            "noCycle": flag(no_cycle),
        };
        let request = ApiRequest {
            method: "POST".to_owned(),
            url: format!("{}/{api_path}{}", api_path::SYSTEM_API, api.path()),
            headers,
            params,
            query: Bson::Document(Document::new()),
            body: if is_nullish(&body) { Bson::Document(Document::new()) } else { body },
            internals: Internals {
                is_internal_api_call: false,
                skip_api_access_check: !self.visitor,
                is_api_request_from_user: if self.visitor { None } else { Some(false) },
                skip_hook_execution: skip_hooks,
                caller_keeps_logs: !self.quiet,
                for_answers: self.for_answers.clone(),
                made_of: self.made_of.clone(),
                sender: Some(self.sender()),
                on_the_machine: self.on_the_machine,
                ..Internals::default()
            },
            request_id: request_id.clone(),
            request_time: crate::instance::now_millis(),
            remote_ip: "127.0.0.1".to_owned(),
            there: Some(there),
            files: None,
            secure: false,
        };
        let mut given = crate::system::call(&self.app, request, api).await?;
        take_logs(&mut given, &request_id, logs);
        // A system API gives a value : what was written for it is read back, in the form which keeps the kinds.
        from_given(given, full, false).map(Gives::into_value)
    }

    /// The headers a call of the code is made with (`getHeadersForSysGlobal`, `getHeadersForUndici`).
    fn headers_for(&self, of_call: Option<&Bson>) -> Document {
        let mut headers = Document::new();
        let mut keep = |name: &str| {
            if let Some(value) = self.headers.get(name).filter(|value| is_truthy(value)) {
                headers.insert(name, value.clone());
            }
        };
        for name in [
            header::ORIGIN,
            header::AUTHORIZATION,
            header::AUTHORIZATION_AM,
            header::AUTHORIZATION_AM_USER,
            header::AUTHORIZATION_AWS,
            header::AUTHORIZATION_GOOGLE,
            header::AUTHORIZATION_AZURE,
            header::AUTHORIZATION_CUSTOM,
            // The caller of a project moved from Supabase : what its code reads and writes runs as that caller.
            header::SUPABASE_API_KEY,
            header::AUTHORIZATION_SUPABASE,
            header::RUN_IN_SANDBOX,
        ] {
            keep(name);
        }
        if let Some(timeout) = self.headers.get(header::SANDBOX_TIMEOUT).filter(|timeout| is_truthy(timeout)) {
            headers.insert(header::SANDBOX_TIMEOUT, timeout.clone());
        }
        headers.insert(header::NO_COMPRESSION, "true");
        headers.insert("accept-encoding", "initial");
        if let Some(id) = &self.request_id {
            headers.insert(header::REQUEST_ID, id.clone());
        }
        for name in [header::REQUEST_ID, header::CODE_EXEC_ID] {
            if let Some(value) = self.headers.get(name).filter(|value| is_truthy(value)) {
                headers.insert(name, value.clone());
            }
        }
        if let Some(Bson::Document(of_call)) = of_call {
            headers.extend(of_call.clone());
        }
        // Every header is a text, and what is not given an empty one.
        for (_, value) in headers.iter_mut() {
            *value = Bson::String(if is_truthy(value) { to_text(value) } else { String::new() });
        }
        if !headers.get(header::SANDBOX_TIMEOUT).is_some_and(is_truthy) {
            headers.insert(header::SANDBOX_TIMEOUT, DEFAULT_TIMEOUT_MS);
        }
        if !headers.get("content-type").is_some_and(is_truthy) {
            headers.insert("content-type", "application/json");
        }
        headers.remove("connection");
        headers
    }
}

/// An argument of a call, taken out of the list (`undefined` left in its place) : `undefined` for one which was not
/// given.
fn taken(args: &mut [Bson], index: usize) -> Bson {
    args.get_mut(index).map_or(Bson::Undefined, |value| std::mem::replace(value, Bson::Undefined))
}

/// What a call of code answers : what it gave, or what it threw ; with `full` the whole answer, the errors never thrown
/// (`g.sys.system.getLock(…, true)`).
fn whole(answered: Outcome<Bson>, full: bool) -> Outcome<Bson> {
    if !full {
        return answered;
    }
    Ok(Bson::Document(match answered {
        Ok(data) => doc! { "success": true, "statusCode": 200, "data": data },
        Err(thrown) => {
            let errors = match thrown {
                Thrown::Errors(errors) => errors,
                other => vec![doc! {
                    "code": status::INTERNAL_SERVER_ERROR,
                    "message": crate::system::indexes::said(&other),
                }],
            };
            let code = errors.first().and_then(|error| error.get("code")).cloned().unwrap_or(Bson::Int32(500));
            doc! { "success": false, "statusCode": code, "data": Bson::Null, "errors": errors }
        }
    }))
}

/// How many calls of `g.sys` this process answered itself ([`Sys`]) : a server counts the calls the agents of its
/// runners did not answer where their code runs (and the ones of lean code, which runs in the server).
static ANSWERED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How many calls of `g.sys` this process answered itself : what a test of a whole server tells the calls the agent of
/// a runner answered by (they leave this count as it was).
#[must_use]
pub fn calls_answered() -> u64 {
    ANSWERED.load(std::sync::atomic::Ordering::Relaxed)
}

impl Sys {
    /// What the server needs to answer a call the agent of a runner does not answer itself.
    fn of_call(&self) -> Document {
        let mut of_call = doc! {
            "category": &self.category,
            "adminPath": &self.admin_path,
            "quiet": self.quiet,
            "req": {
                "params": self.params.clone(),
                "headers": self.headers.clone(),
                "executedEvents": self.executed_events.clone(),
                "requestId": self.request_id.clone().map_or(Bson::Null, Bson::String),
            },
        };
        if let Some(ids) = self.for_answers.as_deref() {
            of_call.insert("forAnswers", ids);
        }
        if let Some(made_of) = &self.made_of {
            of_call.insert(crate::agent::MADE_OF, made_of.told());
        }
        // (The server knows the number of the id of the request.)
        let sender = self.sender().request;
        if self.request_id.as_deref().map(Sender::number_of) != Some(sender) {
            crate::agent::tell_request(&mut of_call, sender);
        }
        of_call
    }
}

/// How the agent of a runner hands its server a call it can not answer where it is, as the call was made.
enum Again<'a> {
    /// The text the arguments came as.
    Written(&'a str),
    /// A copy of the arguments, made before anything was done : for a call which came without its text.
    Kept(Vec<Bson>),
}

impl Sys {
    /// Has the server of an agent answer a call as it was made.
    async fn elsewhere(&self, agent: &crate::agent::Agent, api: &str, again: Again<'_>) -> Called {
        let called = match again {
            Again::Written(written) => agent.sys_elsewhere_written(self.of_call(), api, written).await,
            Again::Kept(args) => agent.sys_elsewhere(self.of_call(), api, args).await,
        };
        match &self.made_of {
            Some(made_of) => crate::agent::apart(called, made_of),
            None => called,
        }
    }

    /// Answers a call of the code ([`Calls::call`]) : `written` is the text the arguments came as, when they came as one.
    async fn answer_call(&self, api: &str, args: Vec<Bson>, written: Option<&str>, there: Arc<dyn There>) -> Called {
        if let Some(called) = self.answered.next(api, &args) {
            return called;
        }
        ANSWERED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut logs = Vec::new();
        // What the agent of a sandbox can not answer where it is (a database its sandbox does not reach), its server
        // answers : the call goes there as it was made, as the text its arguments came as. A call which came without
        // that text is copied before anything is done (the values are taken into what the call makes).
        let again = match (&self.app.agent, written) {
            (Some(_), Some(written)) => Some(Again::Written(written)),
            (Some(_), None) => {
                #[cfg(test)]
                {
                    *ARGS_KEPT.lock().entry(self.admin_path.clone()).or_default() += 1;
                }
                Some(Again::Kept(args.clone()))
            }
            (None, _) => None,
        };
        let dispatched = self.dispatch(api, args, there, &mut logs).await;
        if let (Err(Thrown::NotDone(_)), Some(agent), Some(again)) = (&dispatched, &self.app.agent, again) {
            return self.elsewhere(agent, api, again).await;
        }
        if tracing::enabled!(tracing::Level::DEBUG) {
            let said = match &dispatched {
                Ok(_) => "ok".to_owned(),
                Err(Thrown::Errors(errors)) => errors.first().map(ToString::to_string).unwrap_or_default(),
                Err(Thrown::Exception(exception)) => exception.message.clone(),
                Err(Thrown::NotDone(what)) => (*what).to_owned(),
            };
            tracing::debug!(api, category = %self.category, %said, "a call of code");
        }
        let mut written = None;
        let outcome = match dispatched {
            Ok(Gives::Value(given)) => Ok(given),
            Ok(Gives::Written(value)) => {
                written = Some(value);
                Ok(Bson::Null)
            }
            Err(Thrown::Errors(errors)) => Err(errors.into_iter().map(Bson::Document).collect()),
            Err(Thrown::Exception(exception)) => {
                let mut error = doc! { "code": status::INTERNAL_SERVER_ERROR, "message": exception.message };
                if let Some(stack) = exception.stack {
                    error.insert("stack", stack);
                }
                error.extend(exception.fields);
                Err(vec![Bson::Document(error)])
            }
            Err(Thrown::NotDone(what)) => Err(vec![Bson::Document(doc! {
                "code": status::INTERNAL_SERVER_ERROR,
                "message": format!("g.sys.{api} needs what this server does not do yet : {what}."),
            })]),
        };
        if self.quiet {
            logs.clear();
        }
        Called { outcome, logs, written }
    }
}

impl Calls for Sys {
    fn call<'a>(&'a self, api: &'a str, args: Vec<Bson>, there: Arc<dyn There>) -> BoxFuture<'a, Called> {
        Box::pin(self.answer_call(api, args, None, there))
    }

    /// The agent of a runner hands its server what it can not answer as this text, and keeps no copy of `args` for it.
    fn call_written<'a>(
        &'a self,
        api: &'a str,
        args: Vec<Bson>,
        written: &'a str,
        there: Arc<dyn There>,
    ) -> BoxFuture<'a, Called> {
        Box::pin(self.answer_call(api, args, Some(written), there))
    }

    fn keeps_logs(&self) -> bool {
        !self.quiet
    }

    /// The agent of the runner of the code answers these calls itself, with a `g.sys` it makes of the same request.
    /// Not the calls of a test case (the server answers them), and not the ones of a run which counts what its code
    /// runs : the server hands that to the runners.
    fn category(&self) -> Option<&str> {
        let here = !self.covered && self.category != "AM_TEST_CASE";
        here.then_some(self.category.as_str())
    }

    fn for_answers(&self) -> Option<&str> {
        self.for_answers.as_deref()
    }

    fn made_of(&self) -> Option<Bson> {
        self.made_of.as_ref().map(|made_of| made_of.told())
    }

    fn read_there(&self, noted: &Bson) {
        if let Some(made_of) = &self.made_of {
            made_of.note_elsewhere(noted);
        }
    }

    fn left_open_there(&self, run: u64, there: Arc<dyn There>) {
        self.app.open_there.note(self.sender().request, run, there);
    }
}

/// The call which makes the changes the panel recorded into a migration script : no system API answers it over HTTP,
/// only code calls it, of any category (a migration script, a custom API, a scheduler…).
pub const RECORDED_CHANGES: &str = "system.applyRecordedChanges";

/// How many calls of code a system API answered at once ([`Sys::at_once`]), by the path of their account and the id of
/// the API : for the tests, which count the calls of their own account.
#[cfg(test)]
pub(crate) static AT_ONCE: std::sync::LazyLock<AtOnce> = std::sync::LazyLock::new(parking_lot::Mutex::default);

/// The counts of [`AT_ONCE`].
#[cfg(test)]
pub(crate) type AtOnce = parking_lot::Mutex<std::collections::HashMap<(String, &'static str), u64>>;

/// How many calls the agent of a runner copied the arguments of, to hand them to its server should it have to
/// ([`Again::Kept`]), by the path of their account : for the tests, which count the calls of their own account which
/// came without their text.
#[cfg(test)]
pub(crate) static ARGS_KEPT: std::sync::LazyLock<parking_lot::Mutex<std::collections::HashMap<String, u64>>> =
    std::sync::LazyLock::new(parking_lot::Mutex::default);

/// The error of a call this server has no answer for.
fn not_here(api: &str) -> Thrown {
    Thrown::Errors(vec![doc! {
        "code": status::INTERNAL_SERVER_ERROR,
        "message": format!("g.sys.{api} is not available on this server yet."),
    }])
}

/// The logs of an API are the logs of the code which called it (`getOnlyDataAndSetLogs`) : its lines, and the
/// id of its request, which stands for what it logged elsewhere.
fn take_logs(given: &mut Given, request_id: &str, logs: &mut Vec<String>) {
    if let Given::Envelope(envelope) | Given::Rendered { envelope, .. } = given
        && let Some(Bson::Array(lines)) = envelope.remove("logs")
    {
        logs.extend(lines.iter().map(to_text));
    }
    logs.push(format!("{REQUEST_ID_PREFIX}{request_id}"));
}

/// The data of what an API answered a call of an SSR page, as JSON, or the errors of its answer (`crate::ssr`).
///
/// # Errors
///
/// The errors of the answer.
pub(crate) fn data_json(given: Given) -> Outcome<String> {
    match from_given(given, false, true)? {
        Gives::Written(written) => Ok(String::from_utf8_lossy(&written.json).into_owned()),
        Gives::Value(Bson::Undefined) => Ok(String::new()),
        Gives::Value(value) => Ok(am_value::json::to_string(&value)),
    }
}

/// What code gets of what a call was given (`getOnlyDataAndSetLogs`) : of an envelope its data or all of it, a
/// text as it is. What was kept as JSON and is no object has no data.
fn from_given(given: Given, full: bool, plain: bool) -> Outcome<Gives> {
    match given {
        Given::Envelope(envelope) => from_answer(envelope, full).map(Gives::Value),
        Given::Rendered { envelope, rows } => from_rendered(&envelope, rows, full, plain),
        Given::Other(text @ Bson::String(_)) => Ok(Gives::Value(text)),
        Given::Other(other) => Ok(Gives::Value(if full { other } else { Bson::Undefined })),
    }
}

/// [`from_answer`] for an answer whose rows were written already for the runner : its rows, or the whole answer
/// written around them. `plain` : the rows are plain JSON, for a runner which reads that.
fn from_rendered(envelope: &Document, rows: Vec<u8>, full: bool, plain: bool) -> Outcome<Gives> {
    if !full {
        if let Some(Bson::Array(errors)) = envelope.get("errors")
            && !errors.is_empty()
        {
            return Err(Thrown::Errors(errors.iter().filter_map(|error| error.as_document().cloned()).collect()));
        }
        return Ok(Gives::Written(am_sandbox::Written { json: rows, plain }));
    }
    // As the writer of values writes the envelope : an object with the key of the runner is wrapped, which an
    // envelope never is.
    if !plain && envelope.contains_key("$am") {
        let mut envelope = envelope.clone();
        let rows = am_value::json::parse(&String::from_utf8_lossy(&rows)).unwrap_or(Bson::Null);
        envelope.insert("data", am_sandbox::value::read(rows));
        return Ok(Gives::Value(Bson::Document(envelope)));
    }
    let mut out = Vec::with_capacity(rows.len() + 256);
    out.push(b'{');
    let mut first = true;
    for (key, value) in envelope {
        // What is `undefined` is not there in plain JSON, as `JSON.stringify` leaves it out.
        if plain && key != "data" && matches!(value, Bson::Undefined) {
            continue;
        }
        if !first {
            out.push(b',');
        }
        first = false;
        am_value::json::write_string(&mut out, key);
        out.push(b':');
        if key == "data" {
            out.extend_from_slice(&rows);
        } else if plain {
            am_value::json::write_bson(&mut out, value);
        } else {
            am_sandbox::value::write(&mut out, value);
        }
    }
    out.push(b'}');
    Ok(Gives::Written(am_sandbox::Written { json: out, plain }))
}

/// What code gets of the answer of an API (`getResponseFromObject`) : the whole answer when it asked for it,
/// else its data, and its errors are thrown.
fn from_answer(mut envelope: Document, full: bool) -> Outcome<Bson> {
    if full {
        return Ok(Bson::Document(envelope));
    }
    if let Some(Bson::Array(errors)) = envelope.get("errors")
        && !errors.is_empty()
    {
        return Err(Thrown::Errors(errors.iter().filter_map(|error| error.as_document().cloned()).collect()));
    }
    Ok(envelope.remove("data").unwrap_or(Bson::Undefined))
}

/// The body of a query API from what `g.sys.db.query` was given (`getApiBodyFromQuery`) : the parts which say
/// something, taken out of it.
fn take_body_of_query(query: &mut Document) -> Document {
    let mut body = Document::new();
    for name in ["find", "sort", "skip", "limit", "select", "deep", "groupBy", "updateData", "getTotalCount"] {
        if query.get(name).is_some_and(is_truthy)
            && let Some(value) = query.remove(name)
        {
            body.insert(name, value);
        }
    }
    body
}

/// The parts of what a call was given which are there (`null` too), in this order, taken out of it.
fn take_parts(query: &mut Document, names: &[&str]) -> Document {
    names.iter().filter_map(|name| query.remove(*name).map(|value| ((*name).to_owned(), value))).collect()
}

/// A query as the query of a request carries it : its objects, its lists and `null` as the text of their JSON
/// (`stringifyObjectsForQueryParams`), the rest as it is.
fn query_as_texts(query: &Document) -> Document {
    query
        .iter()
        .map(|(name, value)| {
            let value = match value {
                Bson::Document(_) | Bson::Array(_) | Bson::Null => Bson::String(am_value::json::to_string(value)),
                other => other.clone(),
            };
            (name.clone(), value)
        })
        .collect()
}

/// A value inside a text of JavaScript : `${value}`, where what is missing reads `undefined`.
fn js_text(value: Option<&Bson>) -> String {
    value.map_or_else(|| "undefined".to_owned(), to_text)
}

/// TypeScript as the JavaScript a save makes of it (`convertTsToJs`).
async fn compiled_for_test(code: &str) -> Outcome<am_tools_client::Compiled> {
    crate::sites::hooks::common::compiled(code).await
}

#[cfg(test)]
#[path = "sys_secret_tests.rs"]
mod secret_tests;

#[cfg(test)]
#[path = "sys_at_once_tests.rs"]
mod at_once_tests;

#[cfg(test)]
#[path = "sys_languages_live_tests.rs"]
mod languages_live_tests;

#[cfg(test)]
#[path = "sys_recorded_changes_tests.rs"]
mod recorded_changes_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// A place of code which keeps what it is asked, as the text it came as.
    #[derive(Debug)]
    struct Kept {
        written: bool,
        asked: parking_lot::Mutex<Vec<Vec<u8>>>,
    }

    impl There for Kept {
        fn runtime(&self) -> &str {
            "node"
        }

        fn takes_written(&self) -> bool {
            self.written
        }

        fn ask<'a>(&'a self, what: &'a str, of: Bson) -> BoxFuture<'a, Result<Bson, Wrong>> {
            let mut written = Vec::new();
            am_sandbox::value::write(&mut written, &of);
            self.ask_written(what, written)
        }

        fn ask_written<'a>(&'a self, _what: &'a str, of: Vec<u8>) -> BoxFuture<'a, Result<Bson, Wrong>> {
            self.asked.lock().push(of);
            Box::pin(async { Ok(Bson::Null) })
        }
    }

    /// Rows with what each form of JSON writes its own way : dates, ids, `undefined`, a name `$am`, numbers JSON has no
    /// text for, whole numbers past 2^53, bytes, texts to escape.
    fn rows_of_every_kind() -> Vec<Bson> {
        let id = bson::oid::ObjectId::parse_str("608ea15e890e0c4d20101a4d").unwrap_or_default();
        vec![
            Bson::Document(
                doc! { "n": 1, "name": "a \"b\" \\ é", "at": bson::DateTime::from_millis(1_577_934_245_678) },
            ),
            Bson::Document(doc! {
                "_id": id, "nothing": Bson::Undefined, "none": Bson::Null, "big": 9_007_199_254_740_993_i64,
                "nan": f64::NAN, "list": [1, Bson::Undefined, { "deep": [true, 2.5] }],
                "bytes": bson::Binary { subtype: bson::spec::BinarySubtype::Generic, bytes: vec![0, 1, 255] },
            }),
            Bson::Document(doc! { "$am": "mine", "v": -0.0 }),
            Bson::Document(doc! {}),
        ]
    }

    #[tokio::test]
    async fn rows_written_once_are_handed_to_the_runner_as_the_same_text_as_their_values() {
        for to in [Bson::Int32(7), Bson::Double(3.0), Bson::Undefined, Bson::Null] {
            let there = Arc::new(Kept { written: true, asked: parking_lot::Mutex::default() });
            let sink = RowsThere { there: Arc::clone(&there) as Arc<dyn There>, to: to.clone() };
            assert_eq!(sink.form(), Some(Form::Tagged));
            // As values, then written once in the form of the runner, as a reader of rows writes them.
            sink.take(rows_of_every_kind()).await.expect("taken");
            let mut written = crate::rows::Written::new();
            for row in rows_of_every_kind() {
                am_sandbox::value::write(&mut written.json, &row);
                written.ended_row();
            }
            sink.take_written(written).await.expect("taken");
            let asked = there.asked.lock().clone();
            assert_eq!(asked.len(), 2);
            assert_eq!(String::from_utf8_lossy(&asked[1]), String::from_utf8_lossy(&asked[0]), "to {to:?}");
        }
        // A place of code which does not take what is written as it is takes values.
        let there = Arc::new(Kept { written: false, asked: parking_lot::Mutex::default() });
        let sink = RowsThere { there: there as Arc<dyn There>, to: Bson::Int32(1) };
        assert_eq!(sink.form(), None);
    }

    #[test]
    fn what_went_wrong_where_code_runs_is_what_a_call_throws() {
        match thrown_of(Wrong::Errors(vec![
            Bson::Document(doc! { "code": 409, "message": "closed" }),
            Bson::String("plain".to_owned()),
        ])) {
            Thrown::Errors(errors) => {
                assert_eq!(errors, vec![doc! { "code": 409, "message": "closed" }, doc! { "message": "plain" }]);
            }
            other => panic!("errors, not {other:?}"),
        }
        match thrown_of(Wrong::Exception { message: "x is 1".to_owned(), stack: Some("at main.js:3".to_owned()) }) {
            Thrown::Exception(exception) => {
                assert_eq!(exception.message, "x is 1");
                assert_eq!(exception.stack.as_deref(), Some("at main.js:3"));
            }
            other => panic!("an exception, not {other:?}"),
        }
    }

    #[test]
    fn the_body_of_a_query_is_the_parts_which_say_something() {
        let mut query = doc! {
            "instance": "mongodb", "collection": "customers", "find": {}, "limit": 0, "skip": 2,
            "select": "", "sort": "-age", "getTotalCount": true,
        };
        assert_eq!(
            take_body_of_query(&mut query),
            doc! { "find": {}, "sort": "-age", "skip": 2, "getTotalCount": true }
        );
        // What says nothing stays where it was.
        assert_eq!(query, doc! { "instance": "mongodb", "collection": "customers", "limit": 0, "select": "" });
        // The parts of a body are taken in their order, `null` too, and only the ones which are there.
        let mut asked = doc! { "operations": [1], "find": Bson::Null, "x": 1 };
        assert_eq!(
            take_parts(&mut asked, &["find", "operations", "gone"]),
            doc! { "find": Bson::Null, "operations": [1] }
        );
        assert_eq!(asked, doc! { "x": 1 });
        // A query of a request carries texts for its objects, its lists and `null`.
        let texts =
            query_as_texts(&doc! { "id": 5, "find": { "a": 1 }, "list": [1, "b"], "none": Bson::Null, "s": "x" });
        assert_eq!(texts, doc! { "id": 5, "find": "{\"a\":1}", "list": "[1,\"b\"]", "none": "null", "s": "x" });
    }

    #[test]
    fn code_gets_the_data_of_an_answer_or_its_errors_or_all_of_it() {
        let answer = doc! { "success": true, "statusCode": 200, "data": [1, 2], "errors": Bson::Null };
        assert_eq!(from_answer(answer.clone(), false), Ok(Bson::Array(vec![Bson::Int32(1), Bson::Int32(2)])));
        assert_eq!(from_answer(answer.clone(), true), Ok(Bson::Document(answer)));
        let failed = doc! { "success": false, "statusCode": 400, "data": Bson::Null, "errors": [{ "code": 400, "message": "no" }] };
        assert_eq!(
            from_answer(failed.clone(), false),
            Err(Thrown::Errors(vec![doc! { "code": 400, "message": "no" }]))
        );
        assert_eq!(from_answer(failed.clone(), true), Ok(Bson::Document(failed)));
        assert_eq!(from_answer(doc! { "success": true }, false), Ok(Bson::Undefined));
    }

    #[test]
    fn every_call_of_g_sys_db_is_an_api_of_a_table() {
        for name in [
            "getAll",
            "query",
            "getById",
            "saveSingleOrMultiple",
            "masterSave",
            "arrayOperations",
            "updateById",
            "updateMany",
            "replaceById",
            "removeById",
            "removeByQuery",
            "aggregate",
            "count",
            "distinct",
            "distinctQuery",
        ] {
            let call = table_call(name).unwrap_or_else(|| panic!("{name} is a call"));
            // Both validations are ones the backend has.
            for validation in [call.validation.0, call.validation.1] {
                assert!(crate::validation::is_known(validation), "{name} : {validation}");
            }
        }
        assert!(table_call("dropEverything").is_none());
        assert_eq!(js_text(None), "undefined");
        assert_eq!(js_text(Some(&Bson::Int32(7))), "7");
    }
}
