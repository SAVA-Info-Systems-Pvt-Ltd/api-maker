//! `/rest/v1` : PostgREST's requests, run on the project's database as the role of their caller.
//!
//! A request is read ([`am_supabase::rest::parse`]), made into PostgREST's statement ([`am_supabase::rest::build`]) and
//! run in a transaction which first sets the role, the claims of the JWT, the method, the path and the headers, as
//! PostgREST sets them : the policies of the tables decide what the caller sees and writes, `auth.uid()` gives the
//! user, a function runs with the rights it has. A read runs read-only, in one round trip ; a write is committed once
//! its answer is known to be one (a single object asked for, and several rows written : nothing is kept).

use std::sync::Arc;

use bytes::Bytes;

use am_supabase::ident::quote;
use am_supabase::rest::build::{self, Session, Shape, Write, WriteAsked, answer};
use am_supabase::rest::error::{ApiError, DatabaseError};
use am_supabase::rest::location::{content_location, location, renamed_warning};
use am_supabase::rest::openapi;
use am_supabase::rest::schema::{Returns, SchemaCache};
use am_supabase::rest::{Act, Media, Query, Return, parse};

use super::kept_answers::{self, Watch};
use super::keys::Caller;
use super::{Asked, Context, Reply};
use crate::engine::postgres::{Failed, Rows, Transaction, knows_functions};

/// The `BEGIN` of a read.
const READ_ONLY: &str = "BEGIN ISOLATION LEVEL READ COMMITTED READ ONLY";
/// The `BEGIN` of a write.
const READ_WRITE: &str = "BEGIN ISOLATION LEVEL READ COMMITTED";

/// `Vary` of every answer of PostgREST which is no error.
const VARY: &str = "Accept, Prefer, Range";

/// Answers a request of `/rest/v1`.
pub async fn handle(context: &Context, asked: &Asked, now: i64) -> Reply {
    let caller = match context.keys.caller(asked.header("apikey"), asked.header("authorization"), now) {
        Ok(caller) => caller,
        // No key, or one which is not the project's : the gateway refuses it, PostgREST never sees it.
        Err(error) if error.code.is_empty() => return Reply::of_gateway(&error),
        Err(refused) => return answered(context, Reply::of_error(&refused)),
    };
    let reply = match answer(context, asked, &caller).await {
        Ok(mut reply) => {
            reply.headers.push(("vary".to_owned(), VARY.to_owned()));
            reply
        }
        Err(error) => Reply::of_error(&error),
    };
    answered(context, reply)
}

/// PostgREST's answer as it goes out : one of 503 says when to ask again (`Retry-After`, before its other headers),
/// the delay of PostgREST's reconnection. It doubles at each 503 in a row (1, 2, 4… up to 32 seconds) and starts again
/// at 1 after any other answer of PostgREST, as PostgREST 16.7 answered (17 Dec 2026).
fn answered(context: &Context, mut reply: Reply) -> Reply {
    use std::sync::atomic::Ordering::Relaxed;
    if reply.status == 503 {
        let in_a_row = context.unavailable.fetch_add(1, Relaxed);
        reply.headers.insert(0, ("retry-after".to_owned(), (1_u64 << in_a_row.min(5)).to_string()));
    } else if context.unavailable.load(Relaxed) != 0 {
        context.unavailable.store(0, Relaxed);
    }
    reply
}

/// What a request is for.
enum Target<'a> {
    /// `/rest/v1/` : the root (PostgREST's OpenAPI document).
    Root,
    /// A table or a view.
    Table(&'a str),
    /// `/rest/v1/rpc/<function>`.
    Function(&'a str),
}

fn target_of(path: &str) -> Result<Target<'_>, ApiError> {
    let rest = path.strip_prefix("/rest/v1").unwrap_or(path).trim_start_matches('/');
    if rest.is_empty() {
        return Ok(Target::Root);
    }
    if let Some(function) = rest.strip_prefix("rpc/") {
        return Ok(Target::Function(function.trim_end_matches('/')));
    }
    let name = rest.trim_end_matches('/');
    if name.contains('/') {
        return Err(ApiError::new(404, "PGRST125", "Invalid path specified in request URL"));
    }
    Ok(Target::Table(name))
}

/// The profile a request names, as PostgREST reads it : `Content-Profile` for `POST`, `PATCH`, `PUT` and `DELETE`,
/// `Accept-Profile` for the others.
fn profile_of(asked: &Asked) -> Option<&str> {
    if matches!(asked.method.as_str(), "POST" | "PATCH" | "PUT" | "DELETE") {
        asked.header("content-profile")
    } else {
        asked.header("accept-profile")
    }
    .map(str::trim)
}

/// The schema of a request : the one its profile names, else the first exposed one. A profile which names no exposed
/// schema, an empty one too, is refused (`PGRST106`).
fn schema_of(context: &Context, asked: &Asked) -> Result<String, ApiError> {
    let schemas = context.schemas();
    match profile_of(asked) {
        None => Ok(schemas.first().cloned().unwrap_or_else(|| "public".to_owned())),
        Some(profile) if schemas.iter().any(|schema| schema == profile) => Ok(profile.to_owned()),
        Some(profile) => Err(ApiError::invalid_schema(&schemas, profile)),
    }
}

/// `Content-Type` and `Content-Profile` of an answer which has a body : the profile when the request named one, or
/// when several schemas are exposed, as PostgREST says it.
fn content_headers(media: Media, schema: &str, context: &Context, asked: &Asked) -> Vec<(String, String)> {
    let mut headers = vec![("content-type".to_owned(), media.content_type().to_owned())];
    if profile_of(asked).is_some() || context.schemas().len() > 1 {
        headers.push(("content-profile".to_owned(), schema.to_owned()));
    }
    headers
}

/// `Preference-Applied`, when a preference was followed.
fn applied_header(prefer: &am_supabase::rest::Prefer, act: Act) -> Option<(String, String)> {
    prefer.applied(act).map(|applied| ("preference-applied".to_owned(), applied))
}

/// What the database holds, read now when it was never read.
async fn loaded_cache(context: &Context) -> Result<Arc<SchemaCache>, ApiError> {
    let cache = context.schema_cache();
    if cache.tables.is_empty() && cache.functions.is_empty() {
        return context.reload_schema_cache().await;
    }
    Ok(cache)
}

/// `OPTIONS` which is no preflight : what PostgREST allows on the target, as PostgREST 16.7 answers it. It needs what
/// the database holds ; the query string is read as filters ; the table or the function must be there (a function
/// found as a call without arguments).
async fn options(context: &Context, asked: &Asked, target: &Target<'_>, schema: &str) -> Result<Reply, ApiError> {
    let mut cache = loaded_cache(context).await?;
    let allow = match target {
        Target::Root => "OPTIONS,GET,HEAD".to_owned(),
        Target::Table(name) => {
            parse::query(&asked.query)?;
            let name = decoded(name);
            if cache.table(schema, &name).is_none() {
                cache = context.refresh_if_stale().await.unwrap_or(cache);
            }
            let table = cache.table_or_error(schema, &name)?;
            let mut allow = "OPTIONS,GET,HEAD".to_owned();
            if table.insertable {
                allow.push_str(",POST");
            }
            if table.insertable && table.updatable && !table.primary_key.is_empty() {
                allow.push_str(",PUT");
            }
            if table.updatable {
                allow.push_str(",PATCH");
            }
            if table.deletable {
                allow.push_str(",DELETE");
            }
            allow
        }
        Target::Function(name) => {
            parse::query(&asked.query)?;
            let name = decoded(name);
            if cache.functions_named(schema, &name).next().is_none() {
                cache = context.refresh_if_stale().await.unwrap_or(cache);
            }
            let function = build::function_by_get(&cache, schema, &name, &[])?;
            if function.is_stable() { "OPTIONS,GET,HEAD,POST" } else { "OPTIONS,POST" }.to_owned()
        }
    };
    let headers = vec![("access-control-allow-origin".to_owned(), "*".to_owned()), ("allow".to_owned(), allow)];
    Ok(Reply { status: 200, headers, body: Bytes::new() })
}

/// The text of a name in a path, decoded.
fn decoded(name: &str) -> String {
    parse::decode(name)
}

/// What PostgREST gives at the root (`openapi-mode`), when the database says it (`ALTER ROLE authenticator SET
/// pgrst.openapi_mode = 'disabled'`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Described {
    /// What the caller may use : the default.
    Allowed,
    /// All of the schema, whoever asks.
    Everything,
    /// No document.
    Nothing,
}

impl Described {
    fn of(cache: &SchemaCache) -> Self {
        match cache.postgrest_setting("openapi_mode").map(str::trim) {
            Some("ignore-privileges") => Self::Everything,
            Some("disabled") => Self::Nothing,
            _ => Self::Allowed,
        }
    }
}

/// `GET /rest/v1/` : the OpenAPI document of the schema ([`openapi`]), of the tables and the functions the caller may use. A
/// program which was given the address of a project and its public key learns the tables there.
#[am_boxed::boxed]
async fn root(
    context: &Context,
    asked: &Asked,
    caller: &Caller,
    cache: &SchemaCache,
    schema: &str,
) -> Result<Reply, ApiError> {
    if !matches!(asked.method.as_str(), "GET" | "HEAD") {
        return Err(ApiError::new(405, "PGRST117", format!("Unsupported HTTP method: {}", asked.method)));
    }
    let accept = asked.header("accept").map(str::trim).filter(|accept| !accept.is_empty()).unwrap_or("*/*");
    let takes = |part: &str| {
        let kind = part.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
        matches!(kind.as_str(), "application/openapi+json" | "application/json" | "*/*")
    };
    if !accept.split(',').any(takes) {
        let message = format!("None of these media types are available: {accept}");
        return Err(ApiError::new(406, "PGRST107", message));
    }
    let described = Described::of(cache);
    let claims = caller.claims_text();
    let headers_json = asked.headers_json();
    let path = search_path(context, schema);
    let limits = cache.settings_of(&caller.role);
    let settings = build::settings(&session(asked, caller, &claims, &headers_json, &path, &limits, None));
    let allowed = Allowed::of(context, cache);
    let named = [Some(schema.to_owned())];
    let mut statements: Vec<(&str, &[Option<String>])> = vec![(settings.sql.as_str(), &settings.values)];
    statements.extend(allowed.pre_request.as_deref().map(|sql| (sql, &[] as &[Option<String>])));
    if described == Described::Everything {
        statements.push(("SELECT pg_catalog.set_config('role', 'none', true)", &[]));
    }
    statements.push((openapi::FUNCTIONS, &named));
    // The types of the columns are written in full, whatever the path of the request.
    statements.push(("SELECT pg_catalog.set_config('search_path', '', true)", &[]));
    statements.push((openapi::TABLES, &named));
    let mut transaction =
        Transaction::open(context.pool()?, READ_ONLY).await.map_err(|thrown| connection_error(&thrown))?;
    transaction.prepare_statements(allowed.prepared);
    let rows = transaction.run(&statements, true).await.map_err(|failed| match failed {
        Failed::Statement(_, error) => {
            DatabaseError { code: error.code, message: error.message, detail: error.detail, hint: error.hint }
                .to_api(caller.authenticated())
        }
        Failed::Other(thrown) => connection_error(&thrown),
    })?;
    let text = |at: usize| {
        let row = rows.len().checked_sub(at).and_then(|at| rows.get(at)).and_then(|rows| rows.rows.first());
        row.and_then(|row| row.first().cloned().flatten()).unwrap_or_default()
    };
    let place = cache
        .postgrest_setting("openapi_server_proxy_uri")
        .and_then(openapi::Place::of_url)
        .or_else(|| openapi::Place::of_url(&context.project.external_url))
        .unwrap_or_else(|| openapi::Place {
            scheme: "http".to_owned(),
            host: format!("127.0.0.1:{}", context.project.port),
            path: "/".to_owned(),
        });
    let with_security = cache
        .postgrest_setting("openapi_security_active")
        .is_some_and(|said| matches!(said.trim(), "true" | "on" | "yes" | "1"));
    let document = openapi::document(cache, schema, &text(1), &text(3), &place, with_security)
        .map_err(|error| ApiError::new(500, "PGRST000", error))?;
    let mut headers = content_headers(Media::Json, schema, context, asked);
    headers[0].1 = "application/openapi+json; charset=utf-8".to_owned();
    let body = if asked.method == "HEAD" { Bytes::new() } else { Bytes::from(document.to_string()) };
    Ok(Reply { status: 200, headers, body })
}

async fn answer(context: &Context, asked: &Asked, caller: &Caller) -> Result<Reply, ApiError> {
    let mut target = target_of(&asked.path)?;
    let schema = schema_of(context, asked)?;
    // The root as the database says it : nothing, a function of the project (`pgrst.db_root_spec`), or the document.
    let instead = if matches!(target, Target::Root) {
        let cache = loaded_cache(context).await?;
        if Described::of(&cache) == Described::Nothing {
            return Err(ApiError::new(404, "PGRST126", "Root endpoint metadata is disabled"));
        }
        let function = cache.postgrest_setting("db_root_spec").map(str::trim).filter(|name| !name.is_empty());
        function.map(|name| name.rsplit('.').next().unwrap_or(name).trim_matches('"').to_owned())
    } else {
        None
    };
    if let Some(function) = &instead {
        target = Target::Function(function);
    }
    if asked.method == "OPTIONS" {
        return options(context, asked, &target, &schema).await;
    }
    if matches!(target, Target::Root) {
        return root(context, asked, caller, &*loaded_cache(context).await?, &schema).await;
    }
    let media = Media::of_accept(asked.header("accept")).ok_or_else(|| {
        ApiError::new(
            406,
            "PGRST107",
            format!("None of these media types are available: {}", asked.header("accept").unwrap_or_default()),
        )
    })?;
    if media == Media::GeoJson {
        return Err(ApiError::not_implemented("application/geo+json answers"));
    }
    let prefer = parse::prefer(asked.headers_named("prefer"));
    if prefer.strict && !prefer.unknown.is_empty() {
        return Err(ApiError::unknown_preferences(&prefer.unknown));
    }
    let cache = loaded_cache(context).await?;
    match target {
        Target::Root => root(context, asked, caller, &cache, &schema).await,
        Target::Table(name) => {
            let name = decoded(name);
            let cache = match cache.table(&schema, &name) {
                Some(_) => cache,
                None => context.refresh_if_stale().await.unwrap_or(cache),
            };
            match table(context, asked, caller, &cache, &schema, &name, media, &prefer).await {
                // What the request names may be newer than what was read : read again, once.
                Err(error) if may_be_newer(&error) => match context.refresh_if_stale().await {
                    Some(fresh) => table(context, asked, caller, &fresh, &schema, &name, media, &prefer).await,
                    None => Err(error),
                },
                answered => answered,
            }
        }
        Target::Function(name) => {
            let name = decoded(name);
            let cache = if cache.functions_named(&schema, &name).next().is_some() {
                cache
            } else {
                context.refresh_if_stale().await.unwrap_or(cache)
            };
            match function(context, asked, caller, &cache, &schema, &name, media, &prefer).await {
                Err(error) if may_be_newer(&error) => match context.refresh_if_stale().await {
                    Some(fresh) => function(context, asked, caller, &fresh, &schema, &name, media, &prefer).await,
                    None => Err(error),
                },
                answered => answered,
            }
        }
    }
}

/// Whether a request was refused before it ran, for what the database did not hold (or not allow) when it was read : a
/// column, a relationship, the arguments of a function, aggregates.
fn may_be_newer(error: &ApiError) -> bool {
    matches!(error.code.as_str(), "PGRST123" | "PGRST200" | "PGRST202" | "PGRST204")
}

/// What PostgREST's settings of a project are : the ones of its database (`ALTER ROLE authenticator SET pgrst.…`) over the
/// ones of its files.
struct Allowed {
    /// The most rows of an answer.
    max_rows: Option<u64>,
    /// Aggregate functions in a `select`.
    aggregates: bool,
    /// The function every request runs first (`db_pre_request`), as SQL.
    pre_request: Option<String>,
    /// The statements are kept prepared on the connections (`db_prepared_statements`, `[api] prepared_statements`) :
    /// PostgreSQL parses and plans each once, not at every request. Off behind a pooler of transactions, which hands
    /// each transaction to another session.
    prepared: bool,
}

impl Allowed {
    fn of(context: &Context, cache: &SchemaCache) -> Self {
        let in_database = |name: &str| cache.postgrest_setting(name).map(str::trim).filter(|value| !value.is_empty());
        let said = |value: &str| matches!(value.to_ascii_lowercase().as_str(), "true" | "on" | "yes" | "1");
        Self {
            max_rows: in_database("db_max_rows").and_then(|most| most.parse().ok()).or(context.project.max_rows),
            aggregates: in_database("db_aggregates_enabled")
                .map_or_else(|| context.project.flag("api.aggregates").unwrap_or(false), said),
            pre_request: in_database("db_pre_request").map(|name| {
                let parts: Vec<String> = name.split('.').map(|part| quote(part.trim().trim_matches('"'))).collect();
                format!("SELECT {}()", parts.join("."))
            }),
            prepared: in_database("db_prepared_statements")
                .map_or_else(|| context.project.flag("api.prepared_statements").unwrap_or(true), said),
        }
    }
}

/// The settings of the transaction of a request.
fn session<'a>(
    asked: &'a Asked,
    caller: &'a Caller,
    claims: &'a str,
    headers: &'a str,
    search_path: &'a [String],
    limits: &'a [(&'a str, &'a str)],
    timezone: Option<&'a str>,
) -> Session<'a> {
    Session {
        role: &caller.role,
        claims,
        method: &asked.method,
        path: &asked.path,
        headers,
        cookies: "{}",
        search_path,
        limits,
        timezone,
    }
}

/// The search path of a request : its schema, then the extra ones.
fn search_path(context: &Context, schema: &str) -> Vec<String> {
    let mut path = vec![schema.to_owned()];
    for extra in &context.project.extra_search_path {
        if !path.contains(extra) {
            path.push(extra.clone());
        }
    }
    path
}

/// What the statement of a request gave.
struct Found {
    total: Option<i64>,
    /// The rows the planner thinks the request finds, when it asks for that.
    planned: Option<i64>,
    page: i64,
    body: String,
    headers: Option<String>,
    status: Option<String>,
    inserted: Option<i64>,
    /// The keys of the rows an insert wrote, when it says where they are : a JSON list of lists of texts.
    keys: Option<String>,
}

fn found_of(rows: &Rows) -> Found {
    let row = rows.rows.first().cloned().unwrap_or_default();
    let text = |at: usize| row.get(at).cloned().flatten();
    let number = |at: usize| text(at).and_then(|value| value.parse::<i64>().ok());
    Found {
        total: number(answer::TOTAL),
        planned: None,
        page: number(answer::PAGE).unwrap_or(0),
        body: text(answer::BODY).unwrap_or_default(),
        headers: text(answer::HEADERS),
        status: text(answer::STATUS),
        inserted: number(answer::INSERTED),
        keys: text(answer::LOCATION),
    }
}

/// The transaction of a write which is left open.
struct Open<'a> {
    transaction: Transaction,
    /// What it makes old of what API Maker's own APIs keep.
    watch: Option<Watch<'a>>,
}

impl Open<'_> {
    /// Ends the transaction, keeping what it did, and drops what was kept and is old from then on. `wrote` : there were rows to
    /// write, as far as the answer says.
    async fn commit(self, wrote: bool) -> Result<(), Failed> {
        let committed = self.transaction.commit().await;
        // One the server refused changed nothing. One whose connection failed may be done.
        if let Some(watch) = self.watch
            && !matches!(committed, Err(Failed::Statement(..)))
        {
            watch.tell(wrote).await;
        }
        committed
    }

    /// Ends the transaction, undoing what it did.
    async fn rollback(self) {
        self.transaction.rollback().await;
    }
}

/// What the statement of a request is let do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Access {
    /// Its transaction refuses a write.
    Read,
    Write,
    /// It is let write, and it is known that it does not ([`kept_answers::can_write`]).
    WritesNothing,
}

/// Runs the statement of a request after its settings (and the function the project runs before every request) : a read in
/// one round trip, committed ; a write left open, for the caller to commit or roll back. The statements are kept prepared
/// unless the project says not to.
async fn run<'a>(
    context: &'a Context,
    settings: &build::Statement,
    allowed: &'a Allowed,
    statement: &'a build::Statement,
    access: Access,
    authenticated: bool,
) -> Result<(Found, Option<Open<'a>>), ApiError> {
    let read_only = access == Access::Read;
    let mut watch = if read_only {
        None
    } else {
        // (The settings of the transaction write no row.)
        let looked_at = (access == Access::Write).then_some(statement.sql.as_str());
        kept_answers::watch(context, allowed.pre_request.as_deref().into_iter().chain(looked_at).collect()).await
    };
    let pool = context.pool()?;
    // (A function of the project can leave a setting on its connection, which nobody else finds there.)
    knows_functions(&pool).await.map_err(|thrown| connection_error(&thrown))?;
    let mut transaction = Transaction::open(pool, if read_only { READ_ONLY } else { READ_WRITE })
        .await
        .map_err(|thrown| connection_error(&thrown))?;
    transaction.prepare_statements(allowed.prepared);
    let mut statements: Vec<(&str, &[Option<String>])> = vec![(settings.sql.as_str(), &settings.values)];
    statements.extend(allowed.pre_request.as_deref().map(|sql| (sql, &[] as &[Option<String>])));
    if let Some(plan) = &statement.count_plan {
        statements.push((plan.sql.as_str(), &plan.values));
    }
    statements.push((statement.sql.as_str(), &statement.values));
    if let Some(watch) = &mut watch {
        watch.around(&mut statements);
    }
    match transaction.run(&statements, read_only).await {
        Ok(mut rows) => {
            if let Some(watch) = &mut watch {
                watch.count(&mut rows);
            }
            let mut found = rows
                .last()
                .map(found_of)
                .ok_or_else(|| ApiError::new(500, "PGRST000", "The statement gave no answer"))?;
            if statement.count_plan.is_some() {
                let plan = rows.len().checked_sub(2).and_then(|at| rows[at].rows.first()?.first()?.as_deref());
                found.planned = plan.and_then(build::planned_rows);
            }
            Ok((found, if read_only { None } else { Some(Open { transaction, watch }) }))
        }
        Err(Failed::Statement(_, error)) => {
            if tracing::enabled!(tracing::Level::DEBUG) {
                tracing::debug!(sql = %statement.inlined(), code = %error.code, message = %error.message, "a statement of /rest/v1 was refused");
            }
            Err(DatabaseError { code: error.code, message: error.message, detail: error.detail, hint: error.hint }
                .to_api(authenticated))
        }
        Err(Failed::Other(thrown)) => Err(connection_error(&thrown)),
    }
}

/// `PGRST000` : the database was not reached, or the connection failed, as PostgREST 16.7 says it. The details are what
/// the engine's connection said (PostgREST gives libpq's words).
fn connection_error(thrown: &crate::error::Thrown) -> ApiError {
    ApiError::new(503, "PGRST000", "Database connection error.").details(super::said(thrown))
}

/// `Content-Range` : `0-5/*`, `1-2/6`, `*/0`.
fn content_range(offset: u64, page: i64, total: Option<i64>) -> String {
    let total = total.map_or_else(|| "*".to_owned(), |total| total.to_string());
    if page <= 0 {
        return format!("*/{total}");
    }
    let page = u64::try_from(page).unwrap_or(0);
    format!("{offset}-{}/{total}", offset + page - 1)
}

/// The status of a read : 206 for a part of the rows when their total is known, 416 for a range past them.
fn read_status(offset: u64, page: i64, total: Option<i64>) -> u16 {
    let Some(total) = total else { return 200 };
    let lower = i64::try_from(offset).unwrap_or(i64::MAX);
    let upper = lower + page - 1;
    if lower > total {
        416
    } else if 1 + upper - lower < total {
        206
    } else {
        200
    }
}

/// `Range: 0-9` of a read : the rows of the root, as `offset` and `limit` say them.
fn take_range(asked: &Asked, query: &mut Query) {
    if let Some(range) = asked.header("range").filter(|_| matches!(asked.method.as_str(), "GET" | "HEAD"))
        && let Some((from, to)) = range.trim().split_once('-')
    {
        let from = from.trim().parse::<u64>().unwrap_or(0);
        let level = query.level_mut(&[]);
        level.offset = Some(level.offset.unwrap_or(0).max(from));
        if let Ok(to) = to.trim().parse::<u64>() {
            level.limit = Some(level.limit.unwrap_or(u64::MAX).min(to.saturating_sub(from) + 1));
        }
    }
}

/// The body of a read : its rows, or `PGRST103` for a range past them (`416`, which PostgREST answers with the headers of
/// rows, its media type too), nothing for `HEAD`.
fn read_body(asked: &Asked, status: u16, offset: u64, found: &Found) -> Bytes {
    if asked.method == "HEAD" {
        Bytes::new()
    } else if status == 416 {
        Bytes::from(ApiError::range_not_satisfiable(offset, found.total.unwrap_or(0)).body().to_string())
    } else {
        Bytes::from(found.body.clone())
    }
}

/// `Location` of the one row an insert wrote with `return=headers-only` : its primary key. None for several rows, or
/// none.
fn located(name: &str, table: &am_supabase::rest::schema::Table, found: &Found) -> Option<String> {
    let keys: Vec<Vec<Option<String>>> = serde_json::from_str(found.keys.as_deref()?).ok()?;
    let [key] = keys.as_slice() else { return None };
    let pairs: Vec<(String, String)> =
        table.primary_key.iter().cloned().zip(key.iter().map(|value| value.clone().unwrap_or_default())).collect();
    Some(location(name, &pairs))
}

/// `PGRST124` : a write or a call changed more rows than `max-affected` allows (`handling=strict`).
fn too_many(prefer: &am_supabase::rest::Prefer, page: i64) -> Option<ApiError> {
    let most = prefer.most_affected()?;
    (u64::try_from(page).unwrap_or(0) > most).then(|| {
        ApiError::new(400, "PGRST124", "Query result exceeds max-affected preference constraint")
            .details(format!("The query affects {page} rows"))
    })
}

/// What a function set with `response.headers` and `response.status`, over the answer.
fn with_function_settings(mut reply: Reply, found: &Found) -> Reply {
    if let Some(headers) = &found.headers
        && let Ok(serde_json::Value::Array(list)) = serde_json::from_str::<serde_json::Value>(headers)
    {
        for item in list {
            if let serde_json::Value::Object(pairs) = item {
                for (name, value) in pairs {
                    if let Some(value) = value.as_str() {
                        reply.headers.retain(|(found, _)| !found.eq_ignore_ascii_case(&name));
                        reply.headers.push((name.to_ascii_lowercase(), value.to_owned()));
                    }
                }
            }
        }
    }
    if let Some(status) = found.status.as_deref().and_then(|status| status.parse::<u16>().ok()) {
        reply.status = status;
    }
    reply
}

#[expect(clippy::too_many_arguments, reason = "the parts of a request a table answers it with")]
async fn table(
    context: &Context,
    asked: &Asked,
    caller: &Caller,
    cache: &SchemaCache,
    schema: &str,
    name: &str,
    media: Media,
    prefer: &am_supabase::rest::Prefer,
) -> Result<Reply, ApiError> {
    let table = cache.table_or_error(schema, name)?;
    let pairs = parse::pairs(&asked.query);
    let mut query: Query = parse::query_of(&pairs)?;
    take_range(asked, &mut query);
    let claims = caller.claims_text();
    let headers_json = asked.headers_json();
    let path = search_path(context, schema);
    let limits = cache.settings_of(&caller.role);
    let zone = prefer.timezone.as_deref();
    let settings = build::settings(&session(asked, caller, &claims, &headers_json, &path, &limits, zone));
    let allowed = Allowed::of(context, cache);
    match asked.method.as_str() {
        "GET" | "HEAD" => {
            let shape =
                Shape { media, count: prefer.count, max_rows: allowed.max_rows, aggregates: allowed.aggregates };
            let statement = build::read(cache, schema, table, &query, shape)?;
            let (mut found, _) =
                run(context, &settings, &allowed, &statement, Access::Read, caller.authenticated()).await?;
            found.total = build::total(prefer.count, allowed.max_rows, found.total, found.planned);
            let offset = query.level(&[]).and_then(|level| level.offset).unwrap_or(0);
            if media == Media::Object && found.page != 1 {
                return Err(ApiError::singular(found.page));
            }
            let status = read_status(offset, found.page, found.total);
            let mut headers = vec![
                ("content-range".to_owned(), content_range(offset, found.page, found.total)),
                ("content-location".to_owned(), content_location(name, &asked.query)),
            ];
            headers.extend(content_headers(media, schema, context, asked));
            headers.extend(applied_header(prefer, Act::Read));
            headers.extend(renamed_warning(&statement.renamed).map(|warning| ("warning".to_owned(), warning)));
            let body = read_body(asked, status, offset, &found);
            Ok(with_function_settings(Reply { status, headers, body }, &found))
        }
        "POST" | "PATCH" | "PUT" | "DELETE" => {
            let kind = match asked.method.as_str() {
                "POST" => Write::Insert,
                "PATCH" => Write::Update,
                "PUT" => Write::Put,
                _ => Write::Delete,
            };
            let body_text = String::from_utf8_lossy(&asked.body).into_owned();
            let body = if kind == Write::Delete {
                None
            } else {
                let trimmed = body_text.trim();
                if trimmed.is_empty() {
                    if kind == Write::Update {
                        Some(serde_json::Value::Object(serde_json::Map::new()))
                    } else {
                        return Err(ApiError::invalid_body("Empty or invalid json"));
                    }
                } else {
                    Some(
                        serde_json::from_str::<serde_json::Value>(trimmed)
                            .map_err(|_| ApiError::invalid_body("Empty or invalid json"))?,
                    )
                }
            };
            let body_text = if body_text.trim().is_empty() { "{}".to_owned() } else { body_text };
            let asked_write = WriteAsked {
                kind,
                body: body.as_ref(),
                body_text: &body_text,
                prefer,
                media,
                aggregates: allowed.aggregates,
            };
            let statement = build::write(cache, schema, table, &query, &asked_write)?;
            let (found, transaction) =
                run(context, &settings, &allowed, &statement, Access::Write, caller.authenticated()).await?;
            let Some(transaction) = transaction else {
                return Err(ApiError::new(500, "PGRST000", "The write was not left open"));
            };
            if media == Media::Object && found.page != 1 {
                transaction.rollback().await;
                return Err(ApiError::singular(found.page));
            }
            if let Some(refused) = too_many(prefer, found.page) {
                transaction.rollback().await;
                return Err(refused);
            }
            // (The rows of the answer can be fewer than the ones which were written : `other!inner(…)`.)
            let wrote = found.page > 0 || prefer.return_ == Some(Return::Representation);
            if prefer.rollback {
                transaction.rollback().await;
            } else if let Err(failed) = transaction.commit(wrote).await {
                return Err(match failed {
                    Failed::Statement(_, error) => DatabaseError {
                        code: error.code,
                        message: error.message,
                        detail: error.detail,
                        hint: error.hint,
                    }
                    .to_api(caller.authenticated()),
                    Failed::Other(thrown) => connection_error(&thrown),
                });
            }
            let represented = matches!(prefer.return_, Some(Return::Representation)) || media == Media::Object;
            let status = match kind {
                Write::Insert if found.inserted == Some(0) && found.page > 0 => 200,
                Write::Insert => 201,
                // A `PUT` which made its row says so with its representation only : minimal, it is a 204.
                Write::Put if represented && found.inserted == Some(1) => 201,
                Write::Put | Write::Update | Write::Delete if represented => 200,
                Write::Put | Write::Update | Write::Delete => 204,
            };
            // As PostgREST 16.7 orders them : the place of the row, the range, the preferences, the type of the body.
            let mut headers = Vec::new();
            if kind == Write::Insert
                && let Some(place) = located(name, table, &found)
            {
                headers.push(("location".to_owned(), place));
            }
            let total = found.total.map_or_else(|| "*".to_owned(), |total| total.to_string());
            let range = match kind {
                // An insert and a delete answer `*/<total>` : no range of rows. A `PUT` answers none.
                Write::Insert | Write::Delete => Some(format!("*/{total}")),
                Write::Update => Some(content_range(0, found.page, found.total)),
                Write::Put => None,
            };
            let typed = if represented { content_headers(media, schema, context, asked) } else { Vec::new() };
            let act = match kind {
                Write::Insert => Act::Insert,
                Write::Update => Act::Update,
                Write::Put => Act::Put,
                Write::Delete => Act::Delete,
            };
            if kind == Write::Put {
                headers.extend(typed);
                headers.extend(applied_header(prefer, act));
            } else {
                headers.extend(range.map(|range| ("content-range".to_owned(), range)));
                headers.extend(applied_header(prefer, act));
                headers.extend(typed);
            }
            let body = if represented { Bytes::from(found.body.clone()) } else { Bytes::new() };
            Ok(with_function_settings(Reply { status, headers, body }, &found))
        }
        other => Err(ApiError::new(405, "PGRST117", format!("Unsupported HTTP method: {other}"))),
    }
}

#[expect(clippy::too_many_arguments, reason = "the parts of a request a function answers it with")]
async fn function(
    context: &Context,
    asked: &Asked,
    caller: &Caller,
    cache: &SchemaCache,
    schema: &str,
    name: &str,
    media: Media,
    prefer: &am_supabase::rest::Prefer,
) -> Result<Reply, ApiError> {
    let pairs = parse::pairs(&asked.query);
    let (read_only, arguments_text, given, mut query) = match asked.method.as_str() {
        "GET" | "HEAD" => {
            // The parameters which are no filter are the arguments ; which ones the function takes decides it. A value
            // which is no filter is an argument whatever its name, as PostgREST reads it (`PGRST202` when no function
            // takes it).
            let known: Vec<&str> = cache
                .functions_named(schema, name)
                .flat_map(|function| function.arguments.iter().map(|argument| argument.name.as_str()))
                .collect();
            let candidates = parse::arguments_by_get(&pairs, &known);
            let query = parse::query_for_function(&pairs, &candidates)?;
            let mut given: Vec<String> = Vec::new();
            for (argument, _) in &query.arguments {
                if !given.contains(argument) {
                    given.push(argument.clone());
                }
            }
            (true, "{}".to_owned(), given, query)
        }
        "POST" => {
            let text = String::from_utf8_lossy(&asked.body).into_owned();
            let text = if text.trim().is_empty() { "{}".to_owned() } else { text };
            let body: serde_json::Value = serde_json::from_str(&text)
                .map_err(|error| ApiError::invalid_body("Empty or invalid json").details(error.to_string()))?;
            let given: Vec<String> = match &body {
                serde_json::Value::Object(object) => object.keys().cloned().collect(),
                _ => Vec::new(),
            };
            (false, text, given, parse::query_of(&pairs)?)
        }
        other => return Err(ApiError::new(405, "PGRST101", format!("Cannot use the {other} method on RPC"))),
    };
    take_range(asked, &mut query);
    let found_function = if read_only {
        build::function_by_get(cache, schema, name, &given)?
    } else {
        build::function(cache, schema, name, &given)?
    };
    let allowed = Allowed::of(context, cache);
    let shape = Shape { media, count: prefer.count, max_rows: allowed.max_rows, aggregates: allowed.aggregates };
    let statement = build::call(cache, schema, found_function, &arguments_text, &given, &query, shape)?;
    let claims = caller.claims_text();
    let headers_json = asked.headers_json();
    let path = search_path(context, schema);
    let limits = cache.settings_of(&caller.role);
    let zone = prefer.timezone.as_deref();
    let settings = build::settings(&session(asked, caller, &claims, &headers_json, &path, &limits, zone));
    let access = if read_only {
        Access::Read
    } else if kept_answers::can_write(schema, name, &arguments_text) {
        Access::Write
    } else {
        Access::WritesNothing
    };
    let (found, transaction) = run(context, &settings, &allowed, &statement, access, caller.authenticated()).await?;
    let returns_set = found_function.returns.is_set();
    if media == Media::Object && returns_set && found.page != 1 {
        if let Some(transaction) = transaction {
            transaction.rollback().await;
        }
        return Err(ApiError::singular(found.page));
    }
    if let Some(refused) = too_many(prefer, found.page) {
        if let Some(transaction) = transaction {
            transaction.rollback().await;
        }
        return Err(refused);
    }
    if let Some(transaction) = transaction {
        if prefer.rollback {
            transaction.rollback().await;
        } else if let Err(failed) = transaction.commit(true).await {
            return Err(match failed {
                Failed::Statement(_, error) => {
                    DatabaseError { code: error.code, message: error.message, detail: error.detail, hint: error.hint }
                        .to_api(caller.authenticated())
                }
                Failed::Other(thrown) => connection_error(&thrown),
            });
        }
    }
    let offset = query.level(&[]).and_then(|level| level.offset).unwrap_or(0);
    let media_of_answer =
        if !returns_set && found_function.returns.is_rows() && media == Media::Json { Media::Json } else { media };
    // As PostgREST 16.7 orders them : the range, the preferences, the type of the body (none for a void function).
    let mut headers = vec![("content-range".to_owned(), content_range(offset, found.page, found.total))];
    headers.extend(applied_header(prefer, Act::Call));
    if matches!(found_function.returns, Returns::Void) {
        return Ok(with_function_settings(Reply { status: 204, headers, body: Bytes::new() }, &found));
    }
    headers.extend(content_headers(media_of_answer, schema, context, asked));
    let status = if returns_set { read_status(offset, found.page, found.total) } else { 200 };
    let body = read_body(asked, status, offset, &found);
    Ok(with_function_settings(Reply { status, headers, body }, &found))
}

#[cfg(test)]
#[path = "rest_answers_tests.rs"]
mod answers_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_and_statuses_are_postgrest_s() {
        assert_eq!(content_range(0, 6, None), "0-5/*");
        assert_eq!(content_range(1, 2, Some(6)), "1-2/6");
        assert_eq!(content_range(0, 0, Some(0)), "*/0");
        assert_eq!(content_range(0, 0, None), "*/*");
        assert_eq!(read_status(1, 2, Some(6)), 206);
        assert_eq!(read_status(0, 6, Some(6)), 200);
        assert_eq!(read_status(0, 6, None), 200);
        assert_eq!(read_status(10, 0, Some(6)), 416);
    }

    #[test]
    fn paths_name_a_table_or_a_function() {
        assert!(matches!(target_of("/rest/v1/tasks"), Ok(Target::Table("tasks"))));
        assert!(matches!(target_of("/rest/v1/tasks/"), Ok(Target::Table("tasks"))));
        assert!(matches!(target_of("/rest/v1/rpc/add_numbers"), Ok(Target::Function("add_numbers"))));
        assert!(matches!(target_of("/rest/v1/"), Ok(Target::Root)));
        assert!(matches!(target_of("/rest/v1"), Ok(Target::Root)));
        assert!(target_of("/rest/v1/a/b").is_err());
    }
}
