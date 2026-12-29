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
use am_supabase::rest::body::{self, Kind, Payload};
use am_supabase::rest::build::{self, Session, Shape, Write, WriteAsked, answer};
use am_supabase::rest::error::{ApiError, DatabaseError};
use am_supabase::rest::location::{content_location, location, renamed_warning};
use am_supabase::rest::media::accepted;
use am_supabase::rest::openapi;
use am_supabase::rest::parse::{self, Reading};
use am_supabase::rest::schema::{Isolation, Returns, SchemaCache, Taken};
use am_supabase::rest::{Accept, Act, Explain, Media, Query, Return, SelectItem};

use super::kept_answers::{self, Watch};
use super::keys::Caller;
use super::{Asked, Context, Reply};
use crate::engine::postgres::{Failed, Rows, Transaction, knows_functions};

/// The `BEGIN` of a read.
const READ_ONLY: &str = "BEGIN ISOLATION LEVEL READ COMMITTED READ ONLY";
/// The `BEGIN` of a write.
const READ_WRITE: &str = "BEGIN ISOLATION LEVEL READ COMMITTED";

/// The `BEGIN` of a request.
const fn begin(isolation: Isolation, read_only: bool) -> &'static str {
    match (isolation, read_only) {
        (Isolation::ReadCommitted, true) => READ_ONLY,
        (Isolation::ReadCommitted, false) => READ_WRITE,
        (Isolation::RepeatableRead, true) => "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY",
        (Isolation::RepeatableRead, false) => "BEGIN ISOLATION LEVEL REPEATABLE READ",
        (Isolation::Serializable, true) => "BEGIN ISOLATION LEVEL SERIALIZABLE READ ONLY",
        (Isolation::Serializable, false) => "BEGIN ISOLATION LEVEL SERIALIZABLE",
    }
}

/// `Vary` of every answer of PostgREST which is no error.
const VARY: &str = "Accept, Prefer, Range";

/// The token of a request as PostgREST takes it : what follows the word `Bearer`, in any case of its letters. An empty one is
/// one too, which PostgREST refuses.
fn bearer_of(asked: &Asked) -> Option<&str> {
    let said = asked.header("authorization")?;
    let (word, token) = said.split_once(char::is_whitespace).unwrap_or((said, ""));
    word.eq_ignore_ascii_case("bearer").then(|| token.trim())
}

/// Answers a request of `/rest/v1`.
pub async fn handle(context: &Context, asked: &Asked, now: i64) -> Reply {
    let cache = context.schema_cache();
    // (The time each part of an answer takes is noted when somebody wants to read it.)
    let mut reply = if cache.said_flag("server_timing_enabled") == Some(true) {
        TIMES.scope(std::cell::RefCell::new(Times::default()), handled(context, asked, &cache, now)).await
    } else {
        handled(context, asked, &cache, now).await
    };
    // The header a request is followed by through the services of a project, as it came (`server_trace_header`).
    if let Some(name) = cache.said("server_trace_header").map(str::to_ascii_lowercase) {
        let value = asked.header(&name).unwrap_or_default().to_owned();
        reply.headers.push((name, value));
    }
    reply
}

/// [`handle`], the settings of the database known.
async fn handled(context: &Context, asked: &Asked, cache: &SchemaCache, now: i64) -> Reply {
    let caller = match caller_of(context, asked, cache, now) {
        Ok(caller) => caller,
        // No key, or one which is not the project's : the gateway refuses it, PostgREST never sees it.
        Err(error) if error.code.is_empty() => return Reply::of_gateway(&error),
        Err(refused) => return answered(context, refusal(cache, &refused)),
    };
    passed(Part::Jwt);
    let reply = match answer(context, asked, &caller).await {
        Ok(mut reply) => {
            passed(Part::Response);
            reply.headers.extend(TIMES.try_with(|times| ("server-timing".to_owned(), times.borrow().written())));
            reply.headers.push(("vary".to_owned(), VARY.to_owned()));
            reply
        }
        Err(error) => refusal(cache, &error),
    };
    answered(context, reply)
}

/// The answer of an error : its details and its hint too, unless the database says that errors tell the least
/// (`client_error_verbosity`).
fn refusal(cache: &SchemaCache, error: &ApiError) -> Reply {
    let mut reply = Reply::of_error(error);
    if cache.said("client_error_verbosity") == Some("minimal") {
        reply.body = Bytes::from(error.short_body().to_string());
    }
    reply
}

/// Who a request is from, as PostgREST takes it with what the database says of the tokens : where the role is among the
/// claims (`jwt_role_claim_key`), whom a token is for (`jwt_aud`), who a visitor is (`db_anon_role`).
fn caller_of(context: &Context, asked: &Asked, cache: &SchemaCache, now: i64) -> Result<Caller, ApiError> {
    let bearer = bearer_of(asked);
    if bearer == Some("") {
        return Err(ApiError::jwt("Empty JWT is sent in Authorization header"));
    }
    let bearer = bearer.map(|token| format!("Bearer {token}"));
    let mut caller = Caller::without_key(&context.project, asked)
        .map_or_else(|| context.keys.caller(asked.header("apikey"), bearer.as_deref(), now), Ok)?;
    if !cache.said_audience_has(&caller.claims) {
        return Err(ApiError::jwt_claims("JWT not in audience"));
    }
    let said = match cache.said_role_path() {
        Some(path) => path.role_of(&caller.claims),
        None => match caller.claims.get("role") {
            Some(serde_json::Value::String(_)) => return Ok(caller),
            Some(other) => Some(other.to_string()),
            None => None,
        },
    };
    caller.role = said.unwrap_or_else(|| cache.said("db_anon_role").unwrap_or("anon").to_owned());
    caller.claims.insert("role".to_owned(), serde_json::Value::String(caller.role.clone()));
    Ok(caller)
}

/// A part of an answer whose time PostgREST tells (`Server-Timing`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Jwt,
    Parse,
    Plan,
    Transaction,
    Response,
}

/// The time each part of an answer took, in milliseconds.
struct Times {
    last: std::time::Instant,
    parts: [f64; 5],
}

impl Default for Times {
    fn default() -> Self {
        Self { last: std::time::Instant::now(), parts: [0.0; 5] }
    }
}

impl Times {
    fn written(&self) -> String {
        let named = ["jwt", "parse", "plan", "transaction", "response"].iter().zip(&self.parts);
        named.map(|(name, time)| format!("{name};dur={time:.1}")).collect::<Vec<_>>().join(", ")
    }
}

tokio::task_local! {
    static TIMES: std::cell::RefCell<Times>;
}

/// A part of an answer is done : what passed since the one before is its time, when somebody wants to know.
fn passed(part: Part) {
    let _ = TIMES.try_with(|times| {
        let mut times = times.borrow_mut();
        let now = std::time::Instant::now();
        times.parts[part as usize] += now.duration_since(times.last).as_secs_f64() * 1000.0;
        times.last = now;
    });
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
    super::say_the_charset(reply.status, &mut reply.headers);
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
fn content_headers(kind: String, schema: &str, context: &Context, asked: &Asked) -> Vec<(String, String)> {
    let mut headers = vec![("content-type".to_owned(), kind)];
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
    let accepts = accepted(asked.header("accept"));
    let takes = |accept: &Accept| match accept {
        Accept::Any => true,
        Accept::Named(name) => matches!(name.as_str(), "application/openapi+json" | "application/json"),
        Accept::Own(_) | Accept::Plan(..) => false,
    };
    if !accepts.iter().any(takes) {
        return Err(none_available(&accepts, cache));
    }
    let described = Described::of(cache);
    let settings = settings_of(context, asked, caller, cache, schema, None, &[]);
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
    let mut headers = content_headers(Media::Json.content_type(cache), schema, context, asked);
    headers[0].1 = "application/openapi+json; charset=utf-8".to_owned();
    let body = if asked.method == "HEAD" { Bytes::new() } else { Bytes::from(document.to_string()) };
    Ok(Reply { status: 200, headers, body })
}

/// Whether the role of a caller is one a request may run as : the statement which takes it would be refused under PostgREST, whose
/// connection may become the roles of the API only. A role which is new is asked for once.
async fn may_run(context: &Context, caller: &Caller) -> Result<(), ApiError> {
    let (code, message) = match taken_of(context, &*loaded_cache(context).await?, &caller.role).await {
        Taken::Allowed => return Ok(()),
        Taken::Refused => ("42501", format!("permission denied to set role \"{}\"", caller.role)),
        Taken::Unknown => ("22023", format!("role \"{}\" does not exist", caller.role)),
    };
    let refused = DatabaseError { code: code.to_owned(), message, detail: None, hint: None };
    Err(refused.to_api(caller.authenticated()))
}

async fn taken_of(context: &Context, cache: &SchemaCache, role: &str) -> Taken {
    let taken = cache.taken(role);
    if taken != Taken::Allowed
        && let Some(fresh) = context.refresh_if_stale().await
    {
        return fresh.taken(role);
    }
    taken
}

/// The same for Storage, whose own connection may become the same roles. While nobody can say, only the three of Supabase are taken.
pub(super) async fn taken(context: &Context, role: &str) -> Taken {
    match loaded_cache(context).await {
        Ok(cache) => taken_of(context, &cache, role).await,
        Err(_) if matches!(role, "anon" | "authenticated" | "service_role") => Taken::Allowed,
        Err(_) => Taken::Refused,
    }
}

async fn answer(context: &Context, asked: &Asked, caller: &Caller) -> Result<Reply, ApiError> {
    let mut target = target_of(&asked.path)?;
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
    let schema = schema_of(context, asked)?;
    if let Some(function) = &instead {
        target = Target::Function(function);
    }
    if asked.method == "OPTIONS" {
        return options(context, asked, &target, &schema).await;
    }
    may_run(context, caller).await?;
    if matches!(target, Target::Root) {
        return root(context, asked, caller, &*loaded_cache(context).await?, &schema).await;
    }
    let accepts = accepted(asked.header("accept"));
    let cache = loaded_cache(context).await?;
    let mut prefer = parse::prefer(asked.headers_named("prefer"));
    // (Where the database says that a request may not say how its transaction ends, what it says of it counts for nothing.)
    let may_be_said = cache.said_ends().is_none_or(|ends| ends.may_be_said);
    prefer.commit &= may_be_said;
    prefer.rollback &= may_be_said;
    let prefer = prefer;
    if let Some(zone) = prefer.timezone.as_deref().filter(|zone| !cache.takes_zone(zone)) {
        return Err(ApiError::long_time_zone(zone));
    }
    for unknown in &prefer.unknown {
        super::unmet::note(|| {
            format!("Prefer: {}", unknown.split_once('=').map_or(unknown.as_str(), |(name, _)| name))
        });
    }
    match target {
        Target::Root => root(context, asked, caller, &cache, &schema).await,
        Target::Table(name) => {
            let name = decoded(name);
            let cache = match cache.table(&schema, &name) {
                Some(_) => cache,
                None => context.refresh_if_stale().await.unwrap_or(cache),
            };
            match table(context, asked, caller, &cache, &schema, &name, &accepts, &prefer).await {
                // What the request names may be newer than what was read : read again, once.
                Err(error) if may_be_newer(&error) => match context.refresh_if_stale().await {
                    Some(fresh) => table(context, asked, caller, &fresh, &schema, &name, &accepts, &prefer).await,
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
            match function(context, asked, caller, &cache, &schema, &name, &accepts, &prefer).await {
                Err(error) if may_be_newer(&error) => match context.refresh_if_stale().await {
                    Some(fresh) => function(context, asked, caller, &fresh, &schema, &name, &accepts, &prefer).await,
                    None => Err(error),
                },
                answered => answered,
            }
        }
    }
}

/// A preference which is not known, when the request says that each one has to be followed.
fn strictly(prefer: &am_supabase::rest::Prefer) -> Result<(), ApiError> {
    if prefer.strict && !prefer.unknown.is_empty() {
        return Err(ApiError::unknown_preferences(&prefer.unknown));
    }
    Ok(())
}

/// The rows a request writes : its body as JSON, or what a CSV or a form holds.
fn rows_of(asked: &Asked, columns: Option<&[String]>) -> Result<Payload, ApiError> {
    let text = String::from_utf8_lossy(&asked.body).into_owned();
    match Kind::of(asked.header("content-type")) {
        Kind::Json => Payload::of_json(text, columns, false),
        Kind::Csv => Payload::of_csv(&text),
        Kind::Form => Ok(Payload::of_form(&text)),
        // (JSON which does not say that it is JSON is read all the same.)
        _ if serde_json::from_str::<serde::de::IgnoredAny>(&text).is_ok() => Payload::of_json(text, columns, false),
        kind => Err(kind.refused()),
    }
}

/// The arguments of a function in the body of a request : what the body is, its text, the names it gives. The ones of a form are the
/// ones of a `GET` : each a text its type reads.
fn arguments_of(asked: &Asked, query: &mut Query) -> Result<(Kind, Payload), ApiError> {
    let text = String::from_utf8_lossy(&asked.body).into_owned();
    let kind = Kind::of(asked.header("content-type"));
    let value = |text: String| Payload { text, names: Vec::new() };
    let columns = query.columns.as_deref();
    let payload = match kind {
        Kind::Json => Payload::of_json(text, columns, true)?,
        Kind::Csv => Payload::of_csv(&text)?,
        Kind::Form => {
            query.arguments = body::fields_of_form(&text);
            Payload { text, names: names_of(&query.arguments) }
        }
        Kind::Text | Kind::Xml => value(text),
        Kind::Bytes => value(format!("\\x{}", hex::encode(&asked.body))),
        Kind::Other(_) if text.is_empty() || serde_json::from_str::<serde::de::IgnoredAny>(&text).is_ok() => {
            return Ok((Kind::Json, Payload::of_json(text, columns, true)?));
        }
        Kind::Other(_) => return Err(kind.refused()),
    };
    Ok((kind, payload))
}

/// The names of arguments, each once.
fn names_of(arguments: &[(String, String)]) -> Vec<String> {
    let mut names: Vec<String> = arguments.iter().map(|(name, _)| name.clone()).collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// What the answer of a table or a function is, of the types a request accepts ([`SchemaCache::negotiate`]), or `PGRST107`.
fn negotiated(
    cache: &SchemaCache,
    allowed: &Allowed,
    accepts: &[Accept],
    of: (&str, &str),
    query: &Query,
) -> Result<(Media, Option<Explain>), ApiError> {
    let whole = matches!(query.select.as_slice(), [] | [SelectItem::Star]);
    cache.negotiate(accepts, of, whole, allowed.plans).ok_or_else(|| none_available(accepts, cache))
}

/// `PGRST107` : the answer can be none of the types a request accepts.
fn none_available(accepts: &[Accept], cache: &SchemaCache) -> ApiError {
    let kinds: Vec<String> = accepts.iter().map(|accept| accept.name(cache)).collect();
    ApiError::new(406, "PGRST107", format!("None of these media types are available: {}", kinds.join(", ")))
}

/// The answer which is the plan of a statement.
fn plan_of(cache: &SchemaCache, media: Media, explain: Explain, found: Found, asked: &Asked) -> Reply {
    let headers = vec![("content-type".to_owned(), explain.content_type(&media.name(cache)))];
    let body = if asked.method == "HEAD" { Bytes::new() } else { Bytes::from(found.body) };
    Reply { status: 200, headers, body }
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
    /// The plan of a statement may be asked for (`db_plan_enabled`).
    plans: bool,
}

impl Allowed {
    fn of(context: &Context, cache: &SchemaCache) -> Self {
        let aggregates = || context.project.flag("api.aggregates").unwrap_or(false);
        Self {
            max_rows: cache.said_max_rows().unwrap_or(context.project.max_rows),
            aggregates: cache.said_flag("db_aggregates_enabled").unwrap_or_else(aggregates),
            pre_request: cache.said("db_pre_request").map(|name| {
                let parts: Vec<String> = name.split('.').map(|part| quote(part.trim().trim_matches('"'))).collect();
                format!("SELECT {}()", parts.join("."))
            }),
            prepared: context.keeps_prepared_by(cache),
            plans: cache.said_flag("db_plan_enabled") == Some(true),
        }
    }
}

/// The statement which sets up the transaction of a request. `of_function` : the settings of the function it calls.
fn settings_of(
    context: &Context,
    asked: &Asked,
    caller: &Caller,
    cache: &SchemaCache,
    schema: &str,
    timezone: Option<&str>,
    of_function: &[(&str, &str)],
) -> build::Statement {
    // (The path and the headers as PostgREST gets them : Supabase's gateway takes the name of the service off, says where the
    // caller found it, and puts the token of a key into `Authorization`.)
    let path = asked.path.strip_prefix("/rest/v1").unwrap_or(&asked.path);
    let forwarded = asked.forwarded("/rest/v1/");
    let authorization = context.keys.authorization_of(asked);
    let own = asked.headers.iter().filter(|(name, _)| name != "cookie" && name != "authorization");
    let headers = own
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .chain(forwarded.iter().map(|(name, value)| (*name, value.as_str())))
        .chain(authorization.as_deref().map(|value| ("authorization", value)))
        .collect();
    build::settings(&Session {
        role: &caller.role,
        claims: &caller.claims_text(),
        method: &asked.method,
        path: if path.is_empty() { "/" } else { path },
        headers: &super::json_object(headers),
        cookies: &asked.cookies_json(),
        search_path: &search_path(context, cache, schema),
        limits: &cache.settings_of(&caller.role),
        timezone,
        of_function,
    })
}

/// The search path of a request : its schema, then the extra ones, as PostgREST writes it (a schema which is one of the extra ones too
/// stands twice).
fn search_path(context: &Context, cache: &SchemaCache, schema: &str) -> Vec<String> {
    let more = cache.said_search_path().unwrap_or_else(|| context.project.extra_search_path.clone());
    std::iter::once(schema.to_owned()).chain(more).collect()
}

/// What the statement of a request gave.
#[derive(Default)]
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

/// The plan `EXPLAIN` gave : its lines.
fn plan_in(rows: &Rows) -> Found {
    let lines = rows.rows.iter().filter_map(|row| row.first().cloned().flatten());
    let body = lines.fold(String::new(), |text, line| text + &line + "\n");
    Found { body, ..Found::default() }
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

    /// Ends the transaction as somebody asked for it who wants to see what it would do : what is checked at its end only
    /// (a deferred constraint) is checked before it is undone, as PostgREST does it.
    async fn undo(mut self) -> Result<(), Failed> {
        self.transaction.run(&[("SET CONSTRAINTS ALL IMMEDIATE", &[])], false).await?;
        self.transaction.rollback().await;
        Ok(())
    }
}

/// Whether what a request did is undone at its end : it says so, or the database does and the request does not say
/// otherwise.
fn is_undone(cache: &SchemaCache, prefer: &am_supabase::rest::Prefer) -> bool {
    prefer.rollback || (!prefer.commit && cache.said_ends().is_some_and(|ends| ends.rolls_back))
}

/// The error of the end of a transaction.
fn end_error(failed: Failed, caller: &Caller) -> ApiError {
    match failed {
        Failed::Statement(_, error) => {
            DatabaseError { code: error.code, message: error.message, detail: error.detail, hint: error.hint }
                .to_api(caller.authenticated())
        }
        Failed::Other(thrown) => connection_error(&thrown),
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
#[expect(clippy::too_many_arguments, reason = "the parts of a request its statement runs with")]
async fn run<'a>(
    context: &'a Context,
    settings: &build::Statement,
    isolation: Isolation,
    allowed: &'a Allowed,
    statement: &'a build::Statement,
    explain: Option<Explain>,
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
    let mut transaction =
        Transaction::open(pool, begin(isolation, read_only)).await.map_err(|thrown| connection_error(&thrown))?;
    transaction.prepare_statements(allowed.prepared);
    let mut statements: Vec<(&str, &[Option<String>])> = vec![(settings.sql.as_str(), &settings.values)];
    statements.extend(allowed.pre_request.as_deref().map(|sql| (sql, &[] as &[Option<String>])));
    if let Some(plan) = statement.count_plan.as_ref().filter(|_| explain.is_none()) {
        statements.push((plan.sql.as_str(), &plan.values));
    }
    let explained = explain.map(|explain| explain.sql() + &statement.sql);
    statements.push((explained.as_deref().unwrap_or(&statement.sql), &statement.values));
    if let Some(watch) = &mut watch {
        watch.around(&mut statements);
    }
    match transaction.run(&statements, read_only).await {
        Ok(mut rows) => {
            if let Some(watch) = &mut watch {
                watch.count(&mut rows);
            }
            let read = if explain.is_some() { plan_in } else { found_of };
            let mut found =
                rows.last().map(read).ok_or_else(|| ApiError::new(500, "PGRST000", "The statement gave no answer"))?;
            if statement.count_plan.is_some() && explain.is_none() {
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
        Err(Failed::Other(thrown)) => Err(lost_error(&thrown)),
    }
}

/// `PGRST001` : the connection was lost while a statement ran, as PostgREST says it.
fn lost_error(thrown: &crate::error::Thrown) -> ApiError {
    ApiError::new(503, "PGRST001", "Database client error. Retrying the connection.").details(super::said(thrown))
}

/// `PGRST000` : the database was not reached, as PostgREST says it. The details are what the engine's connection said (PostgREST
/// gives libpq's words).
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

/// The `Range` header of a `GET`. (PostgREST looks at the one of no other method.)
fn range_of(asked: &Asked) -> Option<&str> {
    asked.header("range").filter(|_| asked.method == "GET")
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

/// Ends the transaction of a plan : a statement which `EXPLAIN` ran (`analyze`) wrote what it writes.
/// `undone` : what it did is taken back. `wrote` : as in [`Open::commit`].
async fn settled(open: Open<'_>, undone: bool, wrote: bool, caller: &Caller) -> Result<(), ApiError> {
    let ended = if undone { open.undo().await } else { open.commit(wrote).await };
    ended.map_err(|failed| end_error(failed, caller))
}

/// The body of a read : its rows, or `PGRST103` for a range past them (`416`, which PostgREST answers with the headers of
/// rows, its media type too), nothing for `HEAD`.
fn read_body(asked: &Asked, status: u16, offset: u64, found: &Found, bytes: bool) -> Bytes {
    if asked.method == "HEAD" {
        Bytes::new()
    } else if status == 416 {
        Bytes::from(ApiError::range_not_satisfiable(offset, found.total.unwrap_or(0)).body().to_string())
    } else {
        body_as(found, bytes)
    }
}

/// The body a statement gave. `bytes` : it is the text PostgreSQL writes bytes as (`\\x6869`).
fn body_as(found: &Found, bytes: bool) -> Bytes {
    let hex = found.body.strip_prefix("\\x").filter(|_| bytes);
    hex.and_then(|hex| hex::decode(hex).ok()).map_or_else(|| Bytes::from(found.body.clone()), Bytes::from)
}

/// Whether the answers of a type are bytes.
fn writes_bytes(cache: &SchemaCache, media: Media) -> bool {
    matches!(media, Media::Custom(at) if cache.handler(at).is_some_and(|handler| handler.bytes))
}

/// `Location` of the one row an insert wrote with `return=headers-only` : its primary key. None for several rows, or
/// none.
fn located(name: &str, found: &Found) -> Option<String> {
    let keys: Vec<Vec<Option<String>>> = serde_json::from_str(found.keys.as_deref()?).ok()?;
    let [key] = keys.as_slice() else { return None };
    let (pairs, _) = key.as_chunks::<2>();
    let pairs: Vec<(String, String)> = pairs
        .iter()
        .map(|[name, value]| (name.clone().unwrap_or_default(), value.clone().unwrap_or_default()))
        .collect();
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

/// The headers a function set with `response.headers` : a list of objects of one name and one text each.
fn headers_said(text: &str) -> Option<Vec<(String, String)>> {
    let list: Vec<serde_json::Map<String, serde_json::Value>> = serde_json::from_str(text).ok()?;
    let one = |object: serde_json::Map<String, serde_json::Value>| {
        let is_one = object.len() == 1;
        let (name, value) = object.into_iter().next().filter(|_| is_one)?;
        Some((name.to_ascii_lowercase(), value.as_str()?.to_owned()))
    };
    list.into_iter().map(one).collect()
}

/// What a function set with `response.headers` and `response.status`, over the answer.
///
/// # Errors
///
/// `PGRST112`, `PGRST111` for one which is none. (What the request did is done all the same.)
fn with_function_settings(mut reply: Reply, found: &Found) -> Result<Reply, ApiError> {
    if let Some(status) = &found.status {
        // (Its digits, whatever follows them.)
        let digits = status.find(|letter: char| !letter.is_ascii_digit()).unwrap_or(status.len());
        let said = status[..digits].parse::<u16>().ok();
        let wrong = || ApiError::new(500, "PGRST112", "response.status guc must be a valid status code");
        reply.status = said.ok_or_else(wrong)?;
    }
    if let Some(headers) = &found.headers {
        const WRONG: &str =
            "response.headers guc must be a JSON array composed of objects with a single key and a string value";
        let said = headers_said(headers).ok_or_else(|| ApiError::new(500, "PGRST111", WRONG))?;
        reply.headers.retain(|(name, _)| !said.iter().any(|(own, _)| name.eq_ignore_ascii_case(own)));
        reply.headers.extend(said);
    }
    Ok(reply)
}

#[expect(clippy::too_many_arguments, reason = "the parts of a request a table answers it with")]
async fn table(
    context: &Context,
    asked: &Asked,
    caller: &Caller,
    cache: &SchemaCache,
    schema: &str,
    name: &str,
    accepts: &[Accept],
    prefer: &am_supabase::rest::Prefer,
) -> Result<Reply, ApiError> {
    let is_put = asked.method == "PUT";
    let reading = Reading { range: range_of(asked), put: is_put, call: false };
    let query: Query = parse::query_for(&asked.query, reading)?;
    let writes = matches!(asked.method.as_str(), "POST" | "PATCH" | "PUT");
    let payload = if writes { Some(rows_of(asked, query.columns.as_deref())?) } else { None };
    strictly(prefer)?;
    passed(Part::Parse);
    let table = cache.table_or_error(schema, name)?;
    let settings = settings_of(context, asked, caller, cache, schema, prefer.timezone.as_deref(), &[]);
    let isolation = cache.isolation_of(&caller.role, None);
    let allowed = Allowed::of(context, cache);
    let (media, explain) = negotiated(cache, &allowed, accepts, (schema, name), &query)?;
    match asked.method.as_str() {
        "GET" | "HEAD" => {
            let shape =
                Shape { media, count: prefer.count, max_rows: allowed.max_rows, aggregates: allowed.aggregates };
            let statement = build::read(cache, schema, table, &query, shape)?;
            passed(Part::Plan);
            let authenticated = caller.authenticated();
            let (mut found, _) =
                run(context, &settings, isolation, &allowed, &statement, explain, Access::Read, authenticated).await?;
            passed(Part::Transaction);
            if let Some(explain) = explain {
                return Ok(plan_of(cache, media, explain, found, asked));
            }
            found.total = build::total(prefer.count, allowed.max_rows, found.total, found.planned);
            let offset = u64::try_from(query.range.offset).unwrap_or(0);
            if media.is_object() && found.page != 1 {
                return Err(ApiError::singular(found.page));
            }
            let status = read_status(offset, found.page, found.total);
            let mut headers = vec![
                ("content-range".to_owned(), content_range(offset, found.page, found.total)),
                ("content-location".to_owned(), content_location(name, &asked.query)),
            ];
            headers.extend(content_headers(media.content_type(cache), schema, context, asked));
            headers.extend(applied_header(prefer, Act::Read));
            headers.extend(renamed_warning(&statement.renamed).map(|warning| ("warning".to_owned(), warning)));
            let body = read_body(asked, status, offset, &found, writes_bytes(cache, media));
            with_function_settings(Reply { status, headers, body }, &found)
        }
        "POST" | "PATCH" | "PUT" | "DELETE" => {
            let kind = match asked.method.as_str() {
                "POST" => Write::Insert,
                "PATCH" => Write::Update,
                "PUT" => Write::Put,
                _ => Write::Delete,
            };
            let payload = payload.as_ref();
            let asked_write = WriteAsked { kind, payload, prefer, media, aggregates: allowed.aggregates };
            let statement = build::write(cache, schema, table, &query, &asked_write)?;
            passed(Part::Plan);
            let authenticated = caller.authenticated();
            let (found, transaction) =
                run(context, &settings, isolation, &allowed, &statement, explain, Access::Write, authenticated).await?;
            let Some(transaction) = transaction else {
                return Err(ApiError::new(500, "PGRST000", "The write was not left open"));
            };
            if let Some(explain) = explain {
                settled(transaction, is_undone(cache, prefer), true, caller).await?;
                return Ok(plan_of(cache, media, explain, found, asked));
            }
            // (A `PUT` whose body is not the row of its URL wrote nothing.)
            let another = (is_put && found.page != 1).then(ApiError::put_other_key);
            let several = (media.is_object() && found.page != 1).then(|| ApiError::singular(found.page));
            if let Some(refused) = another.or(several).or_else(|| too_many(prefer, found.page)) {
                transaction.rollback().await;
                return Err(refused);
            }
            // (The rows of the answer can be fewer than the ones which were written : `other!inner(…)`.)
            let wrote = found.page > 0 || prefer.return_ == Some(Return::Representation);
            settled(transaction, is_undone(cache, prefer), wrote, caller).await?;
            passed(Part::Transaction);
            let represented = matches!(prefer.return_, Some(Return::Representation));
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
                && let Some(place) = located(name, &found)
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
            let typed = if represented {
                content_headers(media.content_type(cache), schema, context, asked)
            } else {
                Vec::new()
            };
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
                // (Without a key there are no duplicates to resolve.)
                let resolved = !table.primary_key.is_empty() || query.on_conflict.is_some();
                let told =
                    am_supabase::rest::Prefer { resolution: prefer.resolution.filter(|_| resolved), ..prefer.clone() };
                headers.extend(applied_header(&told, act));
                headers.extend(typed);
            }
            let body = if represented { body_as(&found, writes_bytes(cache, media)) } else { Bytes::new() };
            with_function_settings(Reply { status, headers, body }, &found)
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
    accepts: &[Accept],
    prefer: &am_supabase::rest::Prefer,
) -> Result<Reply, ApiError> {
    let (sent, payload, query) = match asked.method.as_str() {
        // The values which are no filters are the arguments : which function takes them all is looked for then.
        "GET" | "HEAD" => {
            let reading = Reading { range: range_of(asked), put: false, call: true };
            let query = parse::query_for(&asked.query, reading)?;
            (None, Payload { text: String::new(), names: names_of(&query.arguments) }, query)
        }
        "POST" => {
            let mut query = parse::query(&asked.query)?;
            let (kind, payload) = arguments_of(asked, &mut query)?;
            // (A text which is JSON, and which no function of a text takes, is one which does not say that it is JSON.)
            let is_taken = || build::function(cache, schema, name, &payload.names, &kind).is_ok();
            match kind {
                Kind::Text if payload.text.trim_start().starts_with('{') && !is_taken() => {
                    match Payload::of_json(payload.text.clone(), query.columns.as_deref(), true) {
                        Ok(read) => (Some(Kind::Json), read, query),
                        Err(_) => (Some(kind), payload, query),
                    }
                }
                kind => (Some(kind), payload, query),
            }
        }
        other => return Err(ApiError::new(405, "PGRST101", format!("Cannot use the {other} method on RPC"))),
    };
    strictly(prefer)?;
    passed(Part::Parse);
    let given = &payload.names;
    let found_function = match &sent {
        None => build::function_by_get(cache, schema, name, given)?,
        Some(kind) => build::function(cache, schema, name, given, kind)?,
    };
    let allowed = Allowed::of(context, cache);
    // (The rows of a table a function gives are the ones of the table, in the schema of the function.)
    let of = match &found_function.returns {
        Returns::Rows { relation, .. } => relation.1.as_str(),
        _ => name,
    };
    let (media, explain) = negotiated(cache, &allowed, accepts, (schema, of), &query)?;
    if prefer.most_affected().is_some() && !found_function.returns.is_set() {
        const WHY: &str =
            "Function must return SETOF or TABLE when max-affected preference is used with handling=strict";
        return Err(ApiError::new(400, "PGRST128", WHY));
    }
    let shape = Shape { media, count: prefer.count, max_rows: allowed.max_rows, aggregates: allowed.aggregates };
    let text = sent.as_ref().map(|_| payload.text.as_str());
    let statement = build::call(cache, schema, found_function, text, given, &query, shape)?;
    let of_function = cache.settings_of_call(found_function);
    let zone = prefer.timezone.as_deref();
    let settings = settings_of(context, asked, caller, cache, schema, zone, &of_function);
    let isolation = cache.isolation_of(&caller.role, Some(found_function));
    let access = if sent.is_none() {
        Access::Read
    } else if kept_answers::can_write(schema, name, &payload.text) {
        Access::Write
    } else {
        Access::WritesNothing
    };
    let authenticated = caller.authenticated();
    passed(Part::Plan);
    let (found, transaction) =
        run(context, &settings, isolation, &allowed, &statement, explain, access, authenticated).await?;
    if let Some(explain) = explain {
        if let Some(transaction) = transaction {
            settled(transaction, is_undone(cache, prefer), true, caller).await?;
        }
        return Ok(plan_of(cache, media, explain, found, asked));
    }
    let returns_set = found_function.returns.is_set();
    if media.is_object() && returns_set && found.page != 1 {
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
        settled(transaction, is_undone(cache, prefer), true, caller).await?;
    }
    passed(Part::Transaction);
    let offset = u64::try_from(query.range.offset).unwrap_or(0);
    // As PostgREST 16.7 orders them : the range, the preferences, the type of the body (none for a void function).
    let mut headers = vec![("content-range".to_owned(), content_range(offset, found.page, found.total))];
    headers.extend(applied_header(prefer, Act::Call));
    if matches!(found_function.returns, Returns::Void) {
        return with_function_settings(Reply { status: 204, headers, body: Bytes::new() }, &found);
    }
    headers.extend(content_headers(media.content_type(cache), schema, context, asked));
    let status = if returns_set { read_status(offset, found.page, found.total) } else { 200 };
    let body = read_body(asked, status, offset, &found, writes_bytes(cache, media));
    with_function_settings(Reply { status, headers, body }, &found)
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
