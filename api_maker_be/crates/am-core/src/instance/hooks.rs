//! The hooks of the APIs of tables (`ApiHookUtils`) : code of the account which runs before and after an API.
//!
//! Hooks can be set on an instance, on a database, on a collection and on one API of a collection. Before the
//! API they run in that order, after it in the opposite one. A hook sees the request as `g.req` and can change
//! it; a hook which returns a value ends the request with that value as its answer. After the API the hooks see
//! what it made as `g.res.output`, and can change that.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Weak};

use am_sandbox::Code;
use am_value::js::value::{id_text, is_truthy};
use bson::{Bson, Document, doc};
use parking_lot::RwLock;

use super::{Api, Failure, row_owner, server_writes, spelling};
use crate::app::App;
use crate::code::{self, CodeToRun};
use crate::consts::ApiCategory;
use crate::error::{Outcome, Thrown};
use crate::request::{ApiRequest, ApiUser, Common, Sender};
use crate::response::Slot;
use crate::stored_code::{self, Holder};

/// The hooks an API runs with : the documents of its instance, its database, its collection and of itself.
#[derive(Debug, Clone, Default)]
pub struct Hooks {
    #[allow(missing_docs, reason = "see the type")]
    pub instance: Option<Arc<Document>>,
    #[allow(missing_docs, reason = "see the type")]
    pub database: Option<Arc<Document>>,
    #[allow(missing_docs, reason = "see the type")]
    pub collection: Option<Arc<Document>>,
    #[allow(missing_docs, reason = "see the type")]
    pub api: Option<Arc<Document>>,
    /// Whose the rows of the table are, when its settings say it : done before the hooks run ([`row_owner`]).
    pub(crate) row_owner: Option<Arc<row_owner::Declared>>,
    /// The condition the rows of the person meet who sends the request, once it was limited to them by that : no answer holds a
    /// row which does not, whatever the request wrote.
    pub(crate) own_rows: Option<Arc<Document>>,
    /// The columns its server writes, when its settings name some : done before the hooks too ([`server_writes`]).
    pub(crate) server_writes: Option<Arc<server_writes::Declared>>,
    /// The columns those two name, where a caller can call them by more than their names ([`spelling`]).
    pub(crate) spelling: Option<Arc<spelling::Spelling>>,
}

impl Hooks {
    /// The levels, in the order their hooks run before an API.
    pub(crate) fn levels(&self) -> [Option<&Arc<Document>>; 4] {
        [self.instance.as_ref(), self.database.as_ref(), self.collection.as_ref(), self.api.as_ref()]
    }

    /// Whether there is a hook at any level (`hasAnyHook`).
    #[must_use]
    pub fn any(&self) -> bool {
        self.levels()
            .into_iter()
            .flatten()
            .any(|level| !of(level, "preHooks").is_empty() || !of(level, "postHooks").is_empty())
    }
}

/// What the code of the account left behind while a request was answered.
#[derive(Debug, Clone, Default)]
pub struct Coded {
    /// `g.res` : `logs`, `warnings`, `headers`, `statusCode`, `shared`, `runBy`.
    pub res: Document,
    /// What the code added to `g.req`, next to the parts the API keeps itself.
    pub req: Document,
    /// The hooks which run after the API ([`following`]).
    pub(crate) post_hooks: PostHooks,
    /// The hooks which come before the API had their turn : the ones which come after it are known.
    pub ran: bool,
    /// Code of the account ran for the request : the request is answered whatever happens from here on.
    pub ran_code: bool,
    /// The headers of the request as the code left them, for what follows the API (how long its logs are kept).
    pub headers: Document,
    /// The request leaves an entry in the logs of its account : the query as its API read it is kept for it.
    pub keeps_query: bool,
    /// The query as the API read it, and as code changed it (`g.req.query`), for the entry in the logs.
    pub query_read: Option<Document>,
    /// The body as the API works on it (`g.req.body` of an API whose query is its body), for the entry in the
    /// logs.
    pub body_seen: Option<Bson>,
    /// How long the code of the request waited for its sandboxes, in milliseconds (`sandboxSpinupMS`) : that
    /// is no time the API took.
    pub waited_ms: u64,
    /// The event the request emitted (`amData.api.eventName`) : the entry of the request in the logs names it.
    pub event: Option<String>,
    /// The key the API of the request is noted under while it runs ([`crate::cycle`]). It is kept from when it was noted : code can
    /// change the parameters it was made of.
    pub tracked: String,
    /// The events the API of the request triggers once it answered.
    pub triggers: Vec<Arc<Document>>,
    /// The web socket event of the API of the request : its clients are told once it answered.
    pub ws_event: Option<crate::ws::keys::Event>,
    /// The default log profile of the account, as the request read it : once (see [`crate::logs::profile_of`]).
    pub(crate) log_profile: std::sync::OnceLock<Option<Arc<Document>>>,
    /// The answer of the request is written with rows as they are : rows its code hands back without looking at
    /// them are kept as the JSON they are written as ([`code::Exchange::keeps_rows`]), in [`Coded::rows`].
    pub(crate) keeps_rows: bool,
    /// The rows the code handed back : the `output` of `res` says `null` in their place.
    pub(crate) rows: Option<crate::response::Rendered>,
}

/// The hooks which run after an API, as a request has them.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) enum PostHooks {
    /// The ones which are stored for the API.
    #[default]
    Stored,
    /// The ones code of the request left (`g.req.postHooks`) : none, once they had their turn.
    Left(Vec<Document>),
}

/// The hooks which run after the API of a request, in their order : after the API the levels run the other way round, each
/// with its hooks in their order. (Those of a custom API are the ones of all its versions.)
pub(crate) fn following(am: &Common) -> Vec<Holder<'_>> {
    match &am.code.post_hooks {
        PostHooks::Left(hooks) => hooks.iter().map(Holder::changed).collect(),
        PostHooks::Stored if am.api_category == ApiCategory::CustomApis => {
            let versions = Holder::stored(&am.api_settings).each("versions");
            versions.flat_map(|version| version.each("postHooks")).collect()
        }
        PostHooks::Stored => {
            let levels = am.hooks.levels().into_iter().rev().flatten();
            levels.flat_map(|level| Holder::stored(level).each("postHooks")).collect()
        }
    }
}

/// Keeps the query as the API has it now, for a request which leaves an entry in the logs.
fn note_query(am: &mut Common, query: &Query<'_>) {
    if let Query::Read(read) = query {
        note_read(am, read);
    }
}

/// Keeps the query an API read from the query string as it is now, see [`Coded::query_read`]. An API says so
/// whenever it completed its query : the entry of a request which fails has the query as it was then.
pub(super) fn note_read(am: &mut Common, query: &Document) {
    if am.code.keeps_query {
        am.code.query_read = Some(query.clone());
    }
}

/// Keeps the body an API works on as it is now, see [`Coded::body_seen`].
pub(super) fn note_body(am: &mut Common, body: &Document) {
    if am.code.keeps_query {
        am.code.body_seen = Some(Bson::Document(body.clone()));
    }
}

/// Keeps the rows of a request as its API made them (converted to what the schema of the table asks for), see
/// [`Coded::body_seen`].
pub(super) fn note_rows(am: &mut Common, rows: &Bson) {
    if am.code.keeps_query {
        am.code.body_seen = Some(rows.clone());
    }
}

/// Keeps the body of a request which is a list (the pipeline of an aggregation) as it is now, see
/// [`Coded::body_seen`].
pub(super) fn note_list(am: &mut Common, items: &[Bson]) {
    if am.code.keeps_query {
        am.code.body_seen = Some(Bson::Array(items.to_vec()));
    }
}

/// The part of a request an API reads its query from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    /// The query string, as the API read it.
    Query,
    /// The body.
    Body,
}

/// Keeps a part of the request as its API has it now, see [`note_read`] and [`note_body`].
pub(super) fn note(am: &mut Common, part: Part, value: &Document) {
    match part {
        Part::Query => note_read(am, value),
        Part::Body => note_body(am, value),
    }
}

/// The hooks of a level, of one kind.
fn of<'a>(level: &'a Document, kind: &str) -> &'a [Bson] {
    level.get_array(kind).map_or(&[], Vec::as_slice)
}

/// What `g.req.query` is for an API.
#[derive(Debug)]
pub(crate) enum Query<'a> {
    /// The query string as the API read it (`find`, `sort`, `select`, ...).
    Read(&'a mut Document),
    /// The query string as it was sent.
    Sent,
}

/// Whether the hooks of the API run for this request : not for a call API Maker makes itself, and not for a call
/// of code which did not ask for them.
/// Whether hooks will run after the API of a request : they can change its answer.
pub(super) fn after_runs(am: &Common) -> bool {
    run_for(am) && am.code.ran && !following(am).is_empty()
}

fn run_for(am: &Common) -> bool {
    !am.internals.skip_hook_execution && !am.base_params.get("skipHookRunning").is_some_and(is_truthy)
}

/// Runs the hooks which come before the API (`executePreHooksInstanceApis`). Gives the answer of the request
/// when a hook returned one : the API itself does not run then.
///
/// # Errors
///
/// What a hook threw, and what kept it from running.
pub(crate) async fn before(
    app: &Arc<App>,
    request: &mut ApiRequest,
    am: &mut Common,
    mut query: Query<'_>,
) -> Api<Option<Bson>> {
    if let Some(spelling) = spelling::of_a_caller(am).filter(|_| run_for(am)) {
        spelling.on(request, &am.api.id)?;
    }
    if let Some(writes) = writes_of(am)
        && let Ok(writes) = &*writes
    {
        writes.on(request, &am.api.id, &query)?;
    }
    let Some(scope) = scope_of(app, am).await? else { return run_before(app, request, am, query).await };
    am.hooks.own_rows = Some(Arc::new(scope.condition().clone()));
    let api = am.api.id.clone();
    scope.on(request, &api, &mut query)?;
    let answer = match &mut query {
        Query::Read(read) => run_before(app, request, am, Query::Read(read)).await?,
        Query::Sent => run_before(app, request, am, Query::Sent).await?,
    };
    if answer.is_none() && am.code.ran_code {
        // A hook adds conditions, it takes this one not away.
        scope.on(request, &api, &mut query)?;
        note_query(am, &query);
    }
    Ok(answer)
}

/// The columns the server of the table writes, for a request whose hooks run too.
fn writes_of(am: &Common) -> Option<Arc<server_writes::Declared>> {
    if am.hooks.server_writes.is_none() || !run_for(am) {
        return None;
    }
    server_writes::for_a_caller(am)
}

/// What the settings of the table limit the request to, for a request whose hooks run too. Nothing is looked for where the
/// settings say nothing.
async fn scope_of(app: &Arc<App>, am: &Common) -> Outcome<Option<row_owner::Scope>> {
    if am.hooks.row_owner.is_none() || !run_for(am) {
        return Ok(None);
    }
    // (On its own : the requests of the other tables carry nothing of it.)
    crate::boxed(row_owner::scope(app, am)).await
}

/// [`before`] without what the settings of the table say of its owner.
async fn run_before(
    app: &Arc<App>,
    request: &mut ApiRequest,
    am: &mut Common,
    mut query: Query<'_>,
) -> Api<Option<Bson>> {
    note_query(am, &query);
    if !run_for(am) || !am.hooks.any() {
        return Ok(None);
    }
    // The hooks of the levels run for one request : they are one language on one runtime, or none of them runs.
    if let Some(refused) = mixed(app, am) {
        let refused = Thrown::Errors(vec![doc! { "code": crate::consts::status::BAD_REQUEST, "message": refused }]);
        return Err(failed(am, refused, None, Slot::Absent));
    }
    am.code.post_hooks = PostHooks::Stored;
    am.code.ran = true;

    let pre = am.hooks.levels().into_iter().flatten().flat_map(|level| Holder::stored(level).each("preHooks"));
    let codes = codes_of(am, pre, "pre_hook");
    if codes.is_empty() {
        return Ok(None);
    }
    let ran = run_codes(app, request, am, &mut query, &codes).await;
    let returned = am.code.res.get("isReturnByUser").is_some_and(is_truthy);
    let output = am.code.res.get("output").filter(|output| !matches!(output, Bson::Undefined)).cloned();
    ran.map_err(|thrown| failed(am, thrown, output.clone(), Slot::Absent))?;
    // A value which was only assigned to `g.res.output` is no answer : the API runs.
    Ok(output.filter(|_| returned))
}

/// Runs pieces of code of the account on the request (`SandboxUtils.runCode`) : they see the request as `g.req`
/// and what was made of it so far as `g.res`, and what they change there is taken over.
///
/// # Errors
///
/// What the code threw or left in `g.res.errors`, and what kept it from running.
pub(crate) async fn run_codes(
    app: &Arc<App>,
    request: &mut ApiRequest,
    am: &mut Common,
    query: &mut Query<'_>,
    codes: &[CodeToRun],
) -> Outcome<()> {
    let timeout = code::timeout_of(app, &request.headers);
    // What the code logs is kept for the admin panel (for a request of its own), for the code which made the
    // request and keeps its own logs, and for the entry the request leaves in the logs of its account : for nobody
    // else.
    let kept_by_caller = am.internals.is_fe_request || am.internals.caller_keeps_logs;
    let quiet = !kept_by_caller && crate::logs::profile_of(app, am).await.is_none();
    // The parts of the request go to the run as they are, and come back from it : nothing of them is copied.
    let client_ip = crate::throttle::address_of(request);
    let (req, kept) = sandbox_request(client_ip, request, am, query);
    let mut res = std::mem::take(&mut am.code.res);
    if am.api_category != ApiCategory::CustomApis && !res.contains_key("errors") {
        res.insert("errors", Vec::<Bson>::new());
    }
    am.code.ran_code = true;
    let (category, user) = (am.api_category.name(), Arc::clone(&am.user));
    let as_is = am.internals.is_api_request_from_user == Some(false);
    let mut exchange = code::Exchange {
        req,
        res,
        waited_ms: 0,
        as_is,
        quiet,
        keeps_rows: am.code.keeps_rows,
        rows: None,
        was: Vec::new(),
        kept,
        for_answers: crate::cache::for_answers(am),
        made_of: crate::cache::noted_by_code(am),
        for_request: match am.internals.sender {
            Some(sender) => Some(sender.request),
            // (The hooks of a system API are not told the id of their request.)
            None if am.api_category == ApiCategory::SystemApis => Some(Sender::number_of(&am.request_id)),
            None => None,
        },
    };
    let ran = code::run(app, category, &user, codes, &mut exchange, timeout).await;
    am.code.waited_ms = am.code.waited_ms.saturating_add(exchange.waited_ms);
    am.code.rows = exchange.rows.take();
    take_back(request, am, query, exchange.req, exchange.was);
    am.code.res = exchange.res;
    ran
}

/// Runs the hooks which come after the API (`executePostHooks`) on what the API made.
///
/// # Errors
///
/// What a hook threw, and what kept it from running.
pub(crate) async fn after(
    app: &Arc<App>,
    request: &mut ApiRequest,
    am: &mut Common,
    mut query: Query<'_>,
    output: &mut Bson,
    total: &mut Slot,
) -> Api<()> {
    note_query(am, &query);
    if !run_for(am) || !am.code.ran {
        return Ok(());
    }
    let codes = codes_of(am, following(am).into_iter(), "post_hook");
    if codes.is_empty() {
        return Ok(());
    }
    // (It comes back from there when the hooks ran.)
    am.code.res.insert("output", std::mem::replace(output, Bson::Undefined));
    if let Slot::Value(count) = &*total {
        am.code.res.insert("totalCount", count.clone());
    }
    let ran = run_codes(app, request, am, &mut query, &codes).await;
    note_query(am, &query);
    // They had their turn : an API which comes here once more does not run them again.
    am.code.post_hooks = PostHooks::Left(Vec::new());
    *output = am.code.res.get("output").cloned().unwrap_or(Bson::Undefined);
    if let Some(count) = am.code.res.get("totalCount").filter(|count| !matches!(count, Bson::Undefined)) {
        *total = Slot::Value(count.clone());
    }
    ran.map_err(|thrown| failed(am, thrown, Some(output.clone()), total.clone()))
}

/// [`before`] for an API which works on the body of its request : `body` is `g.req.body`, and comes back as the
/// hooks left it.
///
/// # Errors
///
/// See [`before`].
pub(super) async fn before_on_body(
    app: &Arc<App>,
    request: &mut ApiRequest,
    am: &mut Common,
    body: &mut Document,
) -> Api<Option<Bson>> {
    if let Some(spelling) = spelling::of_a_caller(am).filter(|_| run_for(am)) {
        spelling.on_body(&am.api.id, body)?;
    }
    if let Some(writes) = writes_of(am)
        && let Ok(writes) = &*writes
    {
        writes.on_body(&am.api.id, body)?;
    }
    let scope = scope_of(app, am).await?;
    if let Some(scope) = &scope {
        am.hooks.own_rows = Some(Arc::new(scope.condition().clone()));
        scope.on_body(&am.api.id, body)?;
    }
    note_body(am, body);
    if !run_for(am) || !am.hooks.any() {
        return Ok(None);
    }
    request.body = Bson::Document(std::mem::take(body));
    let answer = run_before(app, request, am, Query::Sent).await;
    if let Bson::Document(left) = &request.body {
        body.clone_from(left);
    }
    if let (Some(scope), Ok(None)) = (&scope, &answer) {
        scope.on_body(&am.api.id, body)?;
    }
    note_body(am, body);
    answer
}

/// [`after`] for an API which works on the body of its request, see [`before_on_body`].
///
/// # Errors
///
/// See [`after`].
pub(super) async fn after_on_body(
    app: &Arc<App>,
    request: &mut ApiRequest,
    am: &mut Common,
    body: &mut Document,
    output: &mut Bson,
    total: &mut Slot,
) -> Api<()> {
    note_body(am, body);
    if !run_for(am) || !am.code.ran {
        return Ok(());
    }
    request.body = Bson::Document(std::mem::take(body));
    let done = after(app, request, am, Query::Sent, output, total).await;
    if let Bson::Document(left) = &request.body {
        body.clone_from(left);
    }
    note_body(am, body);
    done
}

/// Why the hooks of the levels of an API can not run for one request ([`code::mixed_refusal`]) : `None` when they are
/// one language on one runtime, which is seen at once when they are written the same way. A document is saved only
/// when its hooks agree with the ones of the other levels : this meets what was saved before that was so.
fn mixed(app: &App, am: &Common) -> Option<String> {
    let levels = am.hooks.levels();
    let hooks = levels.iter().flatten().flat_map(|level| of(level, "preHooks").iter().chain(of(level, "postHooks")));
    if code::written_alike(hooks.filter_map(Bson::as_document)) {
        return None;
    }
    let mut pieces = Vec::new();
    for (level, whose) in levels.iter().zip([" of the instance", " of the database", " of the table", " of the API"]) {
        if let Some(level) = level {
            pieces.extend(code::hook_pieces(level, whose));
        }
    }
    code::mixed_refusal(app, &am.user, &pieces)
}

/// What a hook threw, with what the request had made by then (`getErrorResponse` with `sandboxRes.output`).
fn failed(am: &Common, thrown: Thrown, output: Option<Bson>, total: Slot) -> Box<Failure> {
    // An exception is answered in the words of the database of the request, without anything else.
    if !matches!(thrown, Thrown::Errors(_)) {
        return thrown.into();
    }
    let warnings = am.code.res.get("warnings").filter(|warnings| !matches!(warnings, Bson::Undefined));
    Box::new(Failure {
        thrown,
        data: output.map_or(Slot::Absent, Slot::Value),
        warnings: warnings.cloned().map_or(Slot::Absent, Slot::Value),
        total_count: total,
    })
}

/// The hooks of a list which run for the caller of the request, as code.
pub(crate) fn codes_of<'a>(am: &Common, hooks: impl Iterator<Item = Holder<'a>>, kind: &str) -> Vec<CodeToRun> {
    let admin = am.user_id().map(|id| id_text(&id)).unwrap_or_default();
    let groups_of_caller: Vec<&str> = am
        .api_user
        .as_ref()
        .and_then(|caller| caller.document.get_array("groupNames").ok())
        .map(|names| names.iter().filter_map(Bson::as_str).collect())
        .unwrap_or_default();
    hooks
        .filter(|hook| hook.document().get("isActive").is_some_and(is_truthy))
        // A hook which names groups only runs for a caller of one of them (`isHookAllowedForApiUser`).
        .filter(|hook| match hook.document().get_array("groupNames") {
            Ok(names) if !names.is_empty() => {
                names.iter().filter_map(Bson::as_str).any(|name| groups_of_caller.contains(&name))
            }
            _ => true,
        })
        .map(|holder| {
            let (hook, text) = (holder.document(), holder.text("hookCodeJS").unwrap_or_default());
            CodeToRun {
                code: Code {
                    api_category: am.api_category.name().to_owned(),
                    hash: Some(crate::lean::hash_of(&admin, &text)),
                    code: text,
                    source_map: holder.text("hookCodeMap"),
                    kind: Some(kind.to_owned()),
                    name: hook.get_str("name").ok().map(str::to_owned),
                    source_file: None,
                    do_not_return_on_output: false,
                },
                native: hook.get("runOnNativeProcess").cloned().unwrap_or(Bson::Undefined),
                language: crate::code::language_of(hook),
                runtime: crate::code::runtime_of(hook),
                separate: hook.get_document("separateSandboxSettings").ok().cloned(),
            }
        })
        .collect()
}

/// What a request is about, as code is told (`reqInfo`, `getRequestInfoObject`), with the address of its caller
/// ([`crate::throttle::address_of`]) : the one a login or a public API counts the tries of.
pub(crate) fn request_info(request: &ApiRequest, am: &Common) -> Document {
    info_of(request, am, crate::throttle::address_of(request))
}

fn info_of(request: &ApiRequest, am: &Common, client_ip: String) -> Document {
    let schema_type = if am.api.schema_type.is_empty() { Bson::Undefined } else { Bson::from(am.api.schema_type) };
    doc! {
        "apiCategory": am.api_category.name(),
        "apiInfo": { "id": &am.api.id, "name": &am.api.name, "url": &am.api.url, "schemaType": schema_type },
        "reqMethod": request.method.to_uppercase(),
        "url": &request.url,
        "clientIp": client_ip,
    }
}

/// `g.req` for the code of an API (`sandboxReq`).
///
/// The parts the API keeps itself (the body, the parameters of the path, the query, the headers, who calls) are
/// taken out of the request for the run, not copied : [`take_back`] puts them back once the code ran, as the code
/// left them. Nothing reads them from the request meanwhile.
///
/// Who calls (`apiUser`) is the same for every request of its token : it is kept ([`caller_part`]), and `g.req`
/// holds its place only. `client_ip` : the address of the caller, read while the headers are the request's.
fn sandbox_request(
    client_ip: String,
    request: &mut ApiRequest,
    am: &mut Common,
    query: &mut Query<'_>,
) -> (Document, Vec<am_sandbox::Kept>) {
    let category = am.api_category;
    // What an earlier piece of code added stays, under what the API itself knows of the request. The code of a
    // custom API is told how the request arrived, before anything else.
    let mut req = Document::new();
    if category == ApiCategory::CustomApis {
        req.insert("protocol", "http");
        req.insert("originalUrl", request.url.clone());
        req.insert("remoteAddress", request.remote_ip.clone());
    }
    req.extend(std::mem::take(&mut am.code.req));
    // A system API takes an empty text, `0` and `false` as what the caller sent.
    let sent_body = is_truthy(&request.body)
        || (category == ApiCategory::SystemApis && !am_value::js::value::is_nullish(&request.body));
    let body =
        if sent_body { std::mem::replace(&mut request.body, Bson::Null) } else { Bson::Document(Document::new()) };
    req.insert("body", body);
    req.insert("params", std::mem::take(&mut am.base_params));
    let sent = match query {
        Query::Read(query) => Bson::Document(std::mem::take(&mut **query)),
        Query::Sent if is_truthy(&request.query) => std::mem::replace(&mut request.query, Bson::Null),
        Query::Sent => Bson::Document(Document::new()),
    };
    req.insert("query", sent);
    req.insert("headers", std::mem::take(&mut request.headers));
    let auth = match category {
        // A custom API always gets the object, also when nobody is known.
        ApiCategory::CustomApis => Bson::Document(std::mem::take(&mut am.auth)),
        _ if am.auth.is_empty() => Bson::Undefined,
        _ => Bson::Document(std::mem::take(&mut am.auth)),
    };
    req.insert("auth", auth);
    let from_user = category == ApiCategory::CustomApis || am.internals.is_api_request_from_user.unwrap_or(true);
    req.insert("isApiRequestFromUser", from_user);
    let info = || info_of(request, am, client_ip);
    match category {
        // The hooks of a system API get neither the id of the request nor what it is about.
        ApiCategory::SystemApis => {}
        ApiCategory::CustomApis => {
            req.insert("reqInfo", info());
            req.insert("requestId", am.request_id.clone());
            // The body as it came, for an API which asked for it (`keepRawBody`) : Base64, byte for byte.
            if let Some(raw) = &request.internals.raw_body {
                use base64::Engine as _;
                req.insert("rawBody", base64::engine::general_purpose::STANDARD.encode(raw));
            }
        }
        _ => {
            req.insert("requestId", am.request_id.clone());
            req.insert("reqInfo", info());
        }
    }
    // The API user of the token, with the groups it is in : kept, and told to the run from there.
    let mut kept = Vec::new();
    match &am.api_user {
        Some(caller) => {
            req.insert("apiUser", Bson::Null);
            kept.push(caller_part(caller));
        }
        None => {
            req.insert("apiUser", Bson::Undefined);
        }
    }
    // The hooks which follow the API are part of the request : code can look at them, and change them. The ones which are
    // stored are the same for every request : they are kept, as who calls is.
    if am.code.ran {
        let hooks = following(am);
        let list = || Bson::Array(hooks.iter().map(|hook| Bson::Document(hook.document().clone())).collect());
        match &am.code.post_hooks {
            PostHooks::Stored if !hooks.is_empty() => {
                let of = match category {
                    ApiCategory::CustomApis => [Some(&am.api_settings), None, None, None],
                    _ => am.hooks.levels(),
                };
                req.insert("postHooks", Bson::Null);
                kept.push(stored_code::part_of(of, || am_sandbox::Kept::new("postHooks", list())));
            }
            _ => {
                req.insert("postHooks", list());
            }
        }
    }
    req.insert("stopExecutionOnReturn", true);
    (req, kept)
}

/// `g.req.apiUser` as it was made of the documents of an API user and of its groups, while they are the documents
/// they are.
struct Caller {
    user: Weak<Document>,
    groups: Vec<Weak<Document>>,
    part: am_sandbox::Kept,
}

impl Caller {
    /// Whether it was made of these very documents : none of them was read anew since.
    fn is_of(&self, caller: &ApiUser) -> bool {
        let same = |kept: &Weak<Document>, now: &Arc<Document>| {
            kept.strong_count() > 0 && std::ptr::eq(kept.as_ptr(), Arc::as_ptr(now))
        };
        same(&self.user, &caller.document)
            && self.groups.len() == caller.groups.len()
            && self.groups.iter().zip(caller.groups.iter()).all(|(kept, now)| same(kept, now))
    }
}

/// What was made of the API users which called, by where the document of each is.
static CALLERS: LazyLock<RwLock<HashMap<usize, Caller>>> = LazyLock::new(RwLock::default);
const MOST_CALLERS: usize = 4096;

/// `g.req.apiUser` : the API user of a token, with the documents of the groups it is in (`groupsDB`). The documents
/// of API Maker's own data are kept while they do not change, and so is what is made of them here : the value, and
/// the JSON a run is sent. A request copies neither.
fn caller_part(caller: &ApiUser) -> am_sandbox::Kept {
    let place = Arc::as_ptr(&caller.document) as usize;
    if let Some(found) = CALLERS.read().get(&place).filter(|found| found.is_of(caller)) {
        return found.part.clone();
    }
    let mut document = (*caller.document).clone();
    if document.get("groupNames").is_some_and(is_truthy) {
        let groups: Vec<Bson> = caller.groups.iter().map(|group| Bson::Document((**group).clone())).collect();
        document.insert("groupsDB", groups);
    }
    let part = am_sandbox::Kept::new("apiUser", Bson::Document(document));
    let mut callers = CALLERS.write();
    if callers.len() >= MOST_CALLERS {
        // The documents which are gone : what was made of them is no use.
        callers.retain(|_, of| of.user.strong_count() > 0);
        if callers.len() >= MOST_CALLERS {
            callers.clear();
        }
    }
    let made = Caller {
        user: Arc::downgrade(&caller.document),
        groups: caller.groups.iter().map(Arc::downgrade).collect(),
        part: part.clone(),
    };
    callers.insert(place, made);
    part
}

/// Takes the parts of `g.req` the API keeps itself back from what the code left : the code may have changed
/// them. What else is in `g.req` is kept for the hooks which follow.
///
/// A part which has to be an object stays what it was when the code left something else in its place (`g.req.params
/// = null`) : `was` holds what such a part was before the code replaced it ([`code::Exchange::was`]).
fn take_back(
    request: &mut ApiRequest,
    am: &mut Common,
    query: &mut Query<'_>,
    mut req: Document,
    mut was: Vec<(String, Bson)>,
) {
    // What a part was before code left what is no object in its place.
    let mut before = |name: &str| match was.iter().position(|(part, _)| part == name).map(|at| was.swap_remove(at).1) {
        Some(Bson::Document(before)) => Some(before),
        _ => None,
    };
    // (The last ones first : what is behind a part moves up when it is taken out.)
    let following = req.remove("postHooks");
    for known in ["apiUser", "requestId", "reqInfo", "isApiRequestFromUser"] {
        req.remove(known);
    }
    let [auth, headers, sent, params, body] =
        ["auth", "headers", "query", "params", "body"].map(|part| req.remove(part));
    for known in ["remoteAddress", "originalUrl", "protocol"] {
        req.remove(known);
    }
    if let Some(body) = body {
        request.body = body;
    }
    let params = match params {
        Some(Bson::Document(params)) => Some(params),
        _ => before("params"),
    };
    if let Some(params) = params {
        // The parts of the path an API reads after its hooks : a hook can change them.
        for name in ["id", "primaryKey", "field", "order"] {
            match params.get(name) {
                Some(value) => request.params.insert(name, value.clone()),
                None => request.params.remove(name),
            };
        }
        am.base_params = params;
    }
    match (sent, query) {
        (Some(Bson::Document(changed)), Query::Read(query)) => **query = changed,
        (Some(_), Query::Read(query)) => {
            if let Some(read) = before("query") {
                **query = read;
            }
        }
        (Some(changed), Query::Sent) => request.query = changed,
        _ => {}
    }
    match headers {
        Some(Bson::Document(headers)) => request.headers = headers,
        _ => {
            if let Some(headers) = before("headers") {
                request.headers = headers;
            }
        }
    }
    // The headers as the code left them say how long the logs of a request of the admin panel are kept : only such
    // a request keeps them for that.
    if am.internals.is_fe_request {
        am.code.headers.clone_from(&request.headers);
    }
    match auth {
        Some(Bson::Document(auth)) => am.auth = auth,
        _ => {
            if let Some(auth) = before("auth") {
                am.auth = auth;
            }
        }
    }
    // (Kept ones which no code changed are no list here : they are what they were.)
    if let Some(Bson::Array(following)) = following {
        let hooks =
            following.into_iter().filter_map(|hook| if let Bson::Document(hook) = hook { Some(hook) } else { None });
        am.code.post_hooks = PostHooks::Left(hooks.collect());
    }
    am.code.req = req;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hooks(pre: Vec<Bson>, post: Vec<Bson>) -> Arc<Document> {
        Arc::new(doc! { "preHooks": pre, "postHooks": post })
    }

    #[test]
    fn who_calls_is_made_once_for_the_documents_it_is_made_of() {
        let user = Arc::new(
            doc! { "_id": bson::oid::ObjectId::from_bytes([7; 12]), "username": "app", "groupNames": ["all"], "at": bson::DateTime::from_millis(5) },
        );
        let group = Arc::new(doc! { "name": "all", "apisRegex": { "allInstances": true } });
        let caller = ApiUser { document: Arc::clone(&user), groups: Arc::from(vec![Arc::clone(&group)]) };
        let part = caller_part(&caller);
        assert_eq!(part.name, "apiUser");
        // The API user, with the documents of its groups : as a value, and as the JSON a plain run is sent.
        let expected = bson::bson!({ "_id": bson::oid::ObjectId::from_bytes([7; 12]), "username": "app", "groupNames": ["all"], "at": bson::DateTime::from_millis(5), "groupsDB": [{ "name": "all", "apisRegex": { "allInstances": true } }] });
        assert_eq!(*part.value, expected);
        assert_eq!(
            &*part.plain,
            r#"{"_id":"070707070707070707070707","username":"app","groupNames":["all"],"at":"1970-01-01T00:00:00.005Z","groupsDB":[{"name":"all","apisRegex":{"allInstances":true}}]}"#
        );
        // The same documents : the very same part, nothing is made again. (Another list of the same groups is the same.)
        let again = ApiUser { document: Arc::clone(&user), groups: Arc::from(vec![Arc::clone(&group)]) };
        assert!(
            Arc::ptr_eq(&caller_part(&again).value, &part.value)
                && Arc::ptr_eq(&caller_part(&caller).plain, &part.plain)
        );
        // A group which was read anew (it changed), one group more, or the user read anew : made anew.
        let changed = ApiUser {
            document: Arc::clone(&user),
            groups: Arc::from(vec![Arc::new(doc! { "name": "all", "apisRegex": { "allInstances": false } })]),
        };
        let of_changed = caller_part(&changed);
        assert!(!Arc::ptr_eq(&of_changed.value, &part.value));
        assert!(of_changed.plain.contains(r#""allInstances":false"#));
        let more =
            ApiUser { document: Arc::clone(&user), groups: Arc::from(vec![Arc::clone(&group), Arc::clone(&group)]) };
        assert!(caller_part(&more).plain.matches(r#""name":"all""#).count() == 2);
        let read_anew = ApiUser { document: Arc::new((*user).clone()), groups: Arc::from(vec![Arc::clone(&group)]) };
        assert!(!Arc::ptr_eq(&caller_part(&read_anew).value, &part.value));
        // An API user without groups has no `groupsDB`.
        let alone = ApiUser { document: Arc::new(doc! { "username": "alone" }), groups: Arc::from(Vec::new()) };
        assert_eq!(&*caller_part(&alone).plain, r#"{"username":"alone"}"#);
    }

    /// What code sees of a request is taken out of it for the run, and is the request's again as the code left it. What nobody
    /// takes back stays for the code which follows, in the order it was in.
    #[test]
    fn what_code_left_of_a_request_is_the_request() {
        let id = bson::oid::ObjectId::from_bytes([7; 12]);
        let sent = |category: ApiCategory| {
            let mut am = Common::of_account(Arc::new(doc! { "_id": id, "apiPath": "shop" }));
            am.api_category = category;
            am.base_params = doc! { "apiPath": "shop", "id": "7" };
            am.auth = doc! { "_id": "of a visitor" };
            am.code.req = doc! { "first": 1, "stopExecutionOnReturn": true, "last": 2 };
            am.code.ran = true;
            am.code.post_hooks = PostHooks::Left(vec![doc! { "name": "after" }]);
            let mut request = ApiRequest {
                method: "POST".to_owned(),
                url: "/api/custom-api/shop/orders?a=1".to_owned(),
                headers: doc! { "x-one": "1" },
                params: doc! { "id": "7", "field": "name" },
                query: bson::bson!({ "a": "1" }),
                body: bson::bson!({ "name": "sent" }),
                ..ApiRequest::default()
            };
            request.internals.raw_body = Some(b"raw".to_vec().into());
            (request, am)
        };
        let names = |of: &Document| of.keys().cloned().collect::<Vec<String>>();
        for (category, stays) in [
            (ApiCategory::CustomApis, &["first", "stopExecutionOnReturn", "last", "rawBody", "more"][..]),
            (ApiCategory::Instances, &["first", "stopExecutionOnReturn", "last", "more"]),
            (ApiCategory::SystemApis, &["first", "stopExecutionOnReturn", "last", "more"]),
        ] {
            // What the code changed is changed.
            let (mut request, mut am) = sent(category);
            let (mut req, _) = sandbox_request("192.0.2.7".to_owned(), &mut request, &mut am, &mut Query::Sent);
            let told = req.get_document("reqInfo").ok().and_then(|info| info.get_str("clientIp").ok());
            assert_eq!(told, (category != ApiCategory::SystemApis).then_some("192.0.2.7"), "{category:?}");
            assert!(request.headers.is_empty() && am.base_params.is_empty() && am.auth.is_empty(), "{category:?}");
            for (name, value) in [
                ("body", bson::bson!({ "name": "changed" })),
                ("params", bson::bson!({ "apiPath": "shop", "id": "8" })),
                ("query", bson::bson!({ "a": "2" })),
                ("headers", bson::bson!({ "x-one": "2" })),
                ("auth", bson::bson!({ "_id": "of another one" })),
                ("postHooks", bson::bson!([{ "name": "another" }, "no hook"])),
                ("more", Bson::Int32(3)),
            ] {
                req.insert(name, value);
            }
            take_back(&mut request, &mut am, &mut Query::Sent, req, Vec::new());
            assert_eq!(request.body, bson::bson!({ "name": "changed" }));
            assert_eq!(request.query, bson::bson!({ "a": "2" }));
            assert_eq!(request.headers, doc! { "x-one": "2" });
            assert_eq!(request.params, doc! { "id": "8" });
            assert_eq!(am.base_params, doc! { "apiPath": "shop", "id": "8" });
            assert_eq!(am.auth, doc! { "_id": "of another one" });
            assert_eq!(am.code.post_hooks, PostHooks::Left(vec![doc! { "name": "another" }]));
            assert_eq!(names(&am.code.req), stays, "{category:?}");

            // The next code finds it, and a part which must be an object is what it was before code left something else there.
            let mut read = doc! { "limit": 5 };
            let (mut req, _) = sandbox_request(String::new(), &mut request, &mut am, &mut Query::Read(&mut read));
            assert_eq!(req.get("more"), Some(&Bson::Int32(3)));
            assert!(read.is_empty());
            let was = ["params", "query", "headers", "auth"].map(|part| (part.to_owned(), req[part].clone()));
            for part in ["params", "query", "headers", "auth", "body", "postHooks"] {
                req.insert(part, Bson::Null);
            }
            take_back(&mut request, &mut am, &mut Query::Read(&mut read), req, was.to_vec());
            assert_eq!(request.body, Bson::Null);
            assert_eq!(read, doc! { "limit": 5 });
            assert_eq!(request.headers, doc! { "x-one": "2" });
            assert_eq!(am.base_params, doc! { "apiPath": "shop", "id": "8" });
            assert_eq!(am.auth, doc! { "_id": "of another one" });
            assert_eq!(am.code.post_hooks, PostHooks::Left(vec![doc! { "name": "another" }]));
            assert_eq!(names(&am.code.req), stays, "{category:?} : after the second code");
        }
    }

    /// The hooks which follow an API are told to its code and are run as they are stored, without a copy for each request.
    /// The ones code left in their place are run once it changed them.
    #[test]
    fn the_hooks_which_follow_an_api_are_kept_until_code_changes_them() {
        let hook = |name: &str| bson::bson!({ "name": name, "isActive": true, "hookCodeJS": format!("// {name}") });
        let level = |name: &str| Some(hooks(vec![hook("before")], vec![hook(name), Bson::Null]));
        let tables = |category: ApiCategory| {
            let mut am = Common::of_account(Arc::new(doc! { "_id": bson::oid::ObjectId::from_bytes([7; 12]) }));
            am.api_category = category;
            am.code.ran = true;
            am
        };
        let mut of_a_table = tables(ApiCategory::Instances);
        of_a_table.hooks =
            Hooks { instance: level("instance"), database: level("database"), api: level("api"), ..Hooks::default() };
        let mut of_the_system = tables(ApiCategory::SystemApis);
        of_the_system.hooks = Hooks { api: level("api"), ..Hooks::default() };
        // (A custom API : the hooks of all its versions, whether they are in use or not.)
        let mut custom = tables(ApiCategory::CustomApis);
        custom.api_settings = Arc::new(doc! { "versions": [
            { "isActive": true, "preHooks": [hook("before")], "postHooks": [hook("one")] },
            { "isActive": false, "postHooks": [hook("two")] },
        ] });
        let names = |am: &Common| -> Vec<String> {
            following(am).iter().map(|hook| hook.document().get_str("name").unwrap_or_default().to_owned()).collect()
        };
        for (mut am, stored) in
            [(of_a_table, &["api", "database", "instance"][..]), (of_the_system, &["api"]), (custom, &["one", "two"])]
        {
            let what = am.api_category;
            assert_eq!(names(&am), stored, "{what:?}");
            let mut request = ApiRequest::default();
            let mut told = |am: &mut Common| {
                let (req, kept) = sandbox_request(String::new(), &mut request, am, &mut Query::Sent);
                (req, kept.into_iter().find(|part| part.name == "postHooks"))
            };
            // Told to the code from what is kept of them : the value, and the JSON a run is sent.
            let (req, part) = told(&mut am);
            let part = part.expect("kept");
            let list = Bson::Array(stored.iter().map(|name| hook(name)).collect());
            assert_eq!((req.get("postHooks"), &*part.value), (Some(&Bson::Null), &list), "{what:?}");
            assert_eq!(*part.plain, am_value::json::to_string(&list), "{what:?}");
            // Code which left them alone : the next code is told the very same, and they are run from their documents.
            take_back(&mut ApiRequest::default(), &mut am, &mut Query::Sent, req, Vec::new());
            assert_eq!(am.code.post_hooks, PostHooks::Stored, "{what:?}");
            assert!(told(&mut am).1.is_some_and(|again| Arc::ptr_eq(&again.plain, &part.plain)), "{what:?}");
            let codes = |am: &Common| codes_of(am, following(am).into_iter(), "post_hook");
            let (first, again) = (codes(&am), codes(&am));
            assert_eq!(first.iter().map(|code| &*code.code.code).collect::<Vec<_>>(), {
                stored.iter().map(|name| format!("// {name}")).collect::<Vec<_>>()
            });
            assert!(first.iter().zip(&again).all(|(first, again)| again.code.code.is(&first.code.code)), "{what:?}");
            // Code which changed them : what it left is told, and run.
            let left = vec![hook("another"), Bson::Null, hook("more")];
            let (mut req, _) = told(&mut am);
            req.insert("postHooks", left);
            take_back(&mut ApiRequest::default(), &mut am, &mut Query::Sent, req, Vec::new());
            assert_eq!(names(&am), ["another", "more"], "{what:?}");
            assert_eq!(codes(&am).iter().map(|code| &*code.code.code).collect::<Vec<_>>(), ["// another", "// more"]);
            let (req, part) = told(&mut am);
            assert_eq!(req.get("postHooks"), Some(&bson::bson!([hook("another"), hook("more")])), "{what:?}");
            assert!(part.is_none(), "{what:?}");
            // The next request finds the stored ones.
            am.code.post_hooks = PostHooks::Stored;
            assert_eq!(names(&am), stored, "{what:?}");
        }
        // An API nothing follows is told so.
        let mut alone = tables(ApiCategory::CustomApis);
        let (req, kept) = sandbox_request(String::new(), &mut ApiRequest::default(), &mut alone, &mut Query::Sent);
        assert_eq!((req.get("postHooks"), kept.len()), (Some(&Bson::Array(Vec::new())), 0));
    }

    #[test]
    fn a_level_without_hooks_is_no_hook() {
        assert!(!Hooks::default().any());
        let empty = Hooks { instance: Some(hooks(Vec::new(), Vec::new())), ..Hooks::default() };
        assert!(!empty.any());
        let only_after = Hooks {
            collection: Some(hooks(Vec::new(), vec![Bson::Document(doc! { "name": "a" })])),
            ..Hooks::default()
        };
        assert!(only_after.any());
        let only_before =
            Hooks { api: Some(hooks(vec![Bson::Document(doc! { "name": "a" })], Vec::new())), ..Hooks::default() };
        assert!(only_before.any());
    }
}
