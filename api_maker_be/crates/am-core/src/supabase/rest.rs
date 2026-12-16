//! `/rest/v1` : PostgREST's requests, run on the project's database as the role of their caller.
//!
//! A request is read ([`am_supabase::rest::parse`]), made into PostgREST's statement ([`am_supabase::rest::build`]) and
//! run in a transaction which first sets the role, the claims of the JWT, the method, the path and the headers, as
//! PostgREST sets them : the policies of the tables decide what the caller sees and writes, `auth.uid()` gives the
//! user, a function runs with the rights it has. A read runs read-only, in one round trip ; a write is committed once
//! its answer is known to be one (a single object asked for, and several rows written : nothing is kept).

use bytes::Bytes;

use am_supabase::ident::quote;
use am_supabase::rest::build::{self, Session, Shape, Write, WriteAsked, answer};
use am_supabase::rest::error::{ApiError, DatabaseError};
use am_supabase::rest::schema::{Returns, SchemaCache};
use am_supabase::rest::{Media, Query, Return, parse};

use super::keys::Caller;
use super::{Asked, Context, Reply};
use crate::engine::postgres::{Failed, Rows, Transaction};

/// The `BEGIN` of a read.
const READ_ONLY: &str = "BEGIN ISOLATION LEVEL READ COMMITTED READ ONLY";
/// The `BEGIN` of a write.
const READ_WRITE: &str = "BEGIN ISOLATION LEVEL READ COMMITTED";

/// Answers a request of `/rest/v1`.
pub async fn handle(context: &Context, asked: &Asked, now: i64) -> Reply {
    // `OPTIONS` which is no preflight : what PostgREST allows on the target.
    if asked.method == "OPTIONS" {
        let allow = match target_of(&asked.path) {
            Ok(Target::Root) => "OPTIONS,GET,HEAD",
            Ok(Target::Function(_)) => "OPTIONS,GET,HEAD,POST",
            Ok(Target::Table(_)) | Err(_) => "OPTIONS,GET,HEAD,POST,PUT,PATCH,DELETE",
        };
        return Reply { status: 200, headers: vec![("allow".to_owned(), allow.to_owned())], body: bytes::Bytes::new() };
    }
    let caller = match context.keys.caller(asked.header("apikey"), asked.header("authorization"), now) {
        Ok(caller) => caller,
        Err(error) => return Reply::of_gateway(&error),
    };
    match answer(context, asked, &caller).await {
        Ok(reply) => reply,
        Err(error) => Reply::of_error(&error),
    }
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

/// The schema of a request : `Accept-Profile` for a read, `Content-Profile` for a write, else the first exposed one.
fn schema_of(context: &Context, asked: &Asked) -> Result<String, ApiError> {
    let profile = if matches!(asked.method.as_str(), "GET" | "HEAD" | "DELETE") {
        asked.header("accept-profile")
    } else {
        asked.header("content-profile")
    };
    let schemas = context.schemas();
    match profile.map(str::trim).filter(|profile| !profile.is_empty()) {
        None => Ok(schemas.first().cloned().unwrap_or_else(|| "public".to_owned())),
        Some(profile) if schemas.iter().any(|schema| schema == profile) => Ok(profile.to_owned()),
        Some(_) => Err(ApiError::invalid_schema(&schemas)),
    }
}

/// The text of a name in a path, decoded.
fn decoded(name: &str) -> String {
    parse::decode(name)
}

async fn answer(context: &Context, asked: &Asked, caller: &Caller) -> Result<Reply, ApiError> {
    let target = target_of(&asked.path)?;
    let schema = schema_of(context, asked)?;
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
    let mut cache = context.schema_cache();
    if cache.tables.is_empty() && cache.functions.is_empty() {
        cache = context.reload_schema_cache().await?;
    }
    match target {
        Target::Root => Err(ApiError::new(404, "PGRST125", "Invalid path specified in request URL")),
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
    page: i64,
    body: String,
    headers: Option<String>,
    status: Option<String>,
    inserted: Option<i64>,
}

fn found_of(rows: &Rows) -> Found {
    let row = rows.rows.first().cloned().unwrap_or_default();
    let text = |at: usize| row.get(at).cloned().flatten();
    let number = |at: usize| text(at).and_then(|value| value.parse::<i64>().ok());
    Found {
        total: number(answer::TOTAL),
        page: number(answer::PAGE).unwrap_or(0),
        body: text(answer::BODY).unwrap_or_default(),
        headers: text(answer::HEADERS),
        status: text(answer::STATUS),
        inserted: number(answer::INSERTED),
    }
}

/// Runs the statement of a request after its settings (and the function the project runs before every request) : a read in
/// one round trip, committed ; a write left open, for the caller to commit or roll back.
async fn run(
    context: &Context,
    settings: &build::Statement,
    pre_request: Option<&str>,
    statement: &build::Statement,
    read_only: bool,
    authenticated: bool,
) -> Result<(Found, Option<Transaction>), ApiError> {
    let pool = context.pool()?;
    let mut transaction =
        Transaction::open(pool, if read_only { READ_ONLY } else { READ_WRITE }).await.map_err(|thrown| {
            ApiError::new(503, "PGRST000", "Database connection error. Retrying the connection.")
                .details(format!("{thrown:?}"))
        })?;
    let mut statements: Vec<(&str, &[Option<String>])> = vec![(settings.sql.as_str(), &settings.values)];
    statements.extend(pre_request.map(|sql| (sql, &[] as &[Option<String>])));
    statements.push((statement.sql.as_str(), &statement.values));
    match transaction.run(&statements, read_only).await {
        Ok(rows) => {
            let found = rows
                .last()
                .map(found_of)
                .ok_or_else(|| ApiError::new(500, "PGRST000", "The statement gave no answer"))?;
            Ok((found, if read_only { None } else { Some(transaction) }))
        }
        Err(Failed::Statement(_, error)) => {
            if tracing::enabled!(tracing::Level::DEBUG) {
                tracing::debug!(sql = %statement.inlined(), code = %error.code, message = %error.message, "a statement of /rest/v1 was refused");
            }
            Err(DatabaseError { code: error.code, message: error.message, detail: error.detail, hint: error.hint }
                .to_api(authenticated))
        }
        Err(Failed::Other(thrown)) => {
            Err(ApiError::new(503, "PGRST000", "Database connection error. Retrying the connection.")
                .details(format!("{thrown:?}")))
        }
    }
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

/// The headers every answer of a request has.
fn headers_of(media: Media, applied: &[String], schema: &str, context: &Context) -> Vec<(String, String)> {
    let mut headers = vec![("content-type".to_owned(), media.content_type().to_owned())];
    if !applied.is_empty() {
        headers.push(("preference-applied".to_owned(), applied.join(", ")));
    }
    if context.schemas().first().is_none_or(|first| first != schema) {
        headers.push(("content-profile".to_owned(), schema.to_owned()));
    }
    headers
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
    // `Range: 0-9` : the rows of the root, as `offset` and `limit` say them.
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
    let claims = caller.claims_text();
    let headers_json = asked.headers_json();
    let path = search_path(context, schema);
    let limits = cache.settings_of(&caller.role);
    let settings = build::settings(&session(asked, caller, &claims, &headers_json, &path, &limits));
    let allowed = Allowed::of(context, cache);
    let applied: Vec<String> = prefer.applied.clone();
    match asked.method.as_str() {
        "GET" | "HEAD" => {
            let shape = Shape {
                media,
                count: prefer.count.is_some(),
                max_rows: allowed.max_rows,
                aggregates: allowed.aggregates,
            };
            let statement = build::read(cache, schema, table, &query, shape)?;
            let pre_request = allowed.pre_request.as_deref();
            let (found, _) = run(context, &settings, pre_request, &statement, true, caller.authenticated()).await?;
            let offset = query.level(&[]).and_then(|level| level.offset).unwrap_or(0);
            if media == Media::Object && found.page != 1 {
                return Err(ApiError::singular(found.page));
            }
            let mut headers = headers_of(media, &applied, schema, context);
            headers.push(("content-range".to_owned(), content_range(offset, found.page, found.total)));
            let status = read_status(offset, found.page, found.total);
            let body = if asked.method == "HEAD" { Bytes::new() } else { Bytes::from(found.body.clone()) };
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
            let pre_request = allowed.pre_request.as_deref();
            let (found, transaction) =
                run(context, &settings, pre_request, &statement, false, caller.authenticated()).await?;
            let Some(transaction) = transaction else {
                return Err(ApiError::new(500, "PGRST000", "The write was not left open"));
            };
            if media == Media::Object && found.page != 1 {
                transaction.rollback().await;
                return Err(ApiError::singular(found.page));
            }
            if let Some(most) = prefer.max_affected
                && u64::try_from(found.page).unwrap_or(0) > most
            {
                transaction.rollback().await;
                return Err(ApiError::new(400, "PGRST124", "Query result exceeds max-affected preference constraint")
                    .details(format!("The query affects {} rows", found.page)));
            }
            if prefer.rollback {
                transaction.rollback().await;
            } else if let Err(failed) = transaction.commit().await {
                return Err(match failed {
                    Failed::Statement(_, error) => DatabaseError {
                        code: error.code,
                        message: error.message,
                        detail: error.detail,
                        hint: error.hint,
                    }
                    .to_api(caller.authenticated()),
                    Failed::Other(thrown) => {
                        ApiError::new(503, "PGRST000", "Database connection error").details(format!("{thrown:?}"))
                    }
                });
            }
            let represented = matches!(prefer.return_, Some(Return::Representation)) || media == Media::Object;
            let status = match kind {
                Write::Insert if found.inserted == Some(0) && found.page > 0 => 200,
                Write::Insert => 201,
                Write::Put if found.inserted == Some(1) => 201,
                Write::Put | Write::Update | Write::Delete if represented => 200,
                Write::Put | Write::Update | Write::Delete => 204,
            };
            let mut headers = headers_of(media, &applied, schema, context);
            if kind != Write::Put {
                headers.push(("content-range".to_owned(), content_range(0, found.page, found.total)));
            }
            if matches!(kind, Write::Insert | Write::Delete) || (!represented && kind != Write::Put) {
                // It answers `*/<total>` : no range of rows.
                headers.retain(|(name, _)| name != "content-range");
                headers.push((
                    "content-range".to_owned(),
                    format!("*/{}", found.total.map_or_else(|| "*".to_owned(), |total| total.to_string())),
                ));
            }
            let body = if represented { Bytes::from(found.body.clone()) } else { Bytes::new() };
            if !represented {
                headers.retain(|(name, _)| name != "content-type");
            }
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
    let (read_only, arguments_text, given, query) = match asked.method.as_str() {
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
            let mut object = serde_json::Map::new();
            for (argument, value) in &query.arguments {
                object.insert(argument.clone(), serde_json::Value::String(value.clone()));
            }
            let given: Vec<String> = query.arguments.iter().map(|(argument, _)| argument.clone()).collect();
            (true, serde_json::Value::Object(object).to_string(), given, query)
        }
        "POST" => {
            let text = String::from_utf8_lossy(&asked.body).into_owned();
            let text = if text.trim().is_empty() { "{}".to_owned() } else { text };
            let body: serde_json::Value = serde_json::from_str(&text)
                .map_err(|error| ApiError::invalid_body("Empty or invalid json").details(error.to_string()))?;
            let given: Vec<String> = match (&body, prefer.single_object) {
                (serde_json::Value::Object(object), false) => object.keys().cloned().collect(),
                _ => Vec::new(),
            };
            (false, text, given, parse::query_of(&pairs)?)
        }
        other => return Err(ApiError::new(405, "PGRST101", format!("Cannot use the {other} method on RPC"))),
    };
    let found_function = if read_only {
        build::function_by_get(cache, schema, name, &given)?
    } else {
        build::function(cache, schema, name, &given, prefer.single_object)?
    };
    let allowed = Allowed::of(context, cache);
    let shape =
        Shape { media, count: prefer.count.is_some(), max_rows: allowed.max_rows, aggregates: allowed.aggregates };
    let statement = build::call(cache, schema, found_function, &arguments_text, &given, &query, shape)?;
    let claims = caller.claims_text();
    let headers_json = asked.headers_json();
    let path = search_path(context, schema);
    let limits = cache.settings_of(&caller.role);
    let settings = build::settings(&session(asked, caller, &claims, &headers_json, &path, &limits));
    let pre_request = allowed.pre_request.as_deref();
    let (found, transaction) =
        run(context, &settings, pre_request, &statement, read_only, caller.authenticated()).await?;
    let returns_set =
        matches!(found_function.returns, Returns::Rows { set: true, .. } | Returns::Scalar { set: true, .. });
    if media == Media::Object && returns_set && found.page != 1 {
        if let Some(transaction) = transaction {
            transaction.rollback().await;
        }
        return Err(ApiError::singular(found.page));
    }
    if let Some(transaction) = transaction {
        if prefer.rollback {
            transaction.rollback().await;
        } else if let Err(failed) = transaction.commit().await {
            return Err(match failed {
                Failed::Statement(_, error) => {
                    DatabaseError { code: error.code, message: error.message, detail: error.detail, hint: error.hint }
                        .to_api(caller.authenticated())
                }
                Failed::Other(thrown) => {
                    ApiError::new(503, "PGRST000", "Database connection error").details(format!("{thrown:?}"))
                }
            });
        }
    }
    let offset = query.level(&[]).and_then(|level| level.offset).unwrap_or(0);
    let media_of_answer =
        if !returns_set && matches!(found_function.returns, Returns::Rows { .. }) && media == Media::Json {
            Media::Json
        } else {
            media
        };
    let mut headers = headers_of(media_of_answer, &prefer.applied, schema, context);
    if matches!(found_function.returns, Returns::Void) {
        headers.retain(|(name, _)| name != "content-type");
        return Ok(with_function_settings(Reply { status: 204, headers, body: Bytes::new() }, &found));
    }
    headers.push(("content-range".to_owned(), content_range(offset, found.page, found.total)));
    let status = if returns_set { read_status(offset, found.page, found.total) } else { 200 };
    let body = if asked.method == "HEAD" { Bytes::new() } else { Bytes::from(found.body.clone()) };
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
