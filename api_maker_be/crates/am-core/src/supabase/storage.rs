//! `/storage/v1` : Supabase Storage. The metadata is Storage's own tables (`storage.buckets`, `storage.objects`) : an
//! existing Supabase database keeps its file list. Every statement runs as the role of the caller, with the claims of its
//! token, as Storage runs them : the policies of `storage.objects` decide who reads and writes which file. The bytes
//! are kept in a folder (`api_maker/data/storage` in development) or a bucket of S3 ([`super::storage_backend`]), one
//! file per version, as Storage keeps them (`<bucket>/<name>/<version>`).
//!
//! Errors are Storage's : HTTP 400 with the real status as a text in `statusCode`, and its codes (`NoSuchKey`,
//! `KeyAlreadyExists`, `AccessDenied`, `EntityTooLarge`, `InvalidMimeType`, `NoSuchBucket`).

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use bytes::Bytes;
use md5::Digest as _;
use serde_json::{Map, Value, json};

use super::keys::Caller;
use super::storage_backend::Unread;
use super::storage_checks as checks;
use super::storage_form::{Upload as Sent, metadata_of_header, upload_of};
use super::storage_render::{self as render, Source};
use super::storage_serve::{expires_of, serve_file};
use super::{Asked, Context, Reply};
use crate::engine::postgres::{Failed, Transaction};

/// An error of Storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageError {
    /// The HTTP status (400 for most, as Storage answers).
    pub http: u16,
    /// The status Storage names in the body.
    pub status: String,
    /// `error`.
    pub error: String,
    /// `message`.
    pub message: String,
    /// `code`.
    pub code: String,
}

impl StorageError {
    pub(super) fn new(status: u16, error: &str, message: impl Into<String>, code: &str) -> Self {
        Self {
            http: 400,
            status: status.to_string(),
            error: error.to_owned(),
            message: message.into(),
            code: code.to_owned(),
        }
    }

    /// An error whose status is the one of the answer too (the others are answered with 400, and say their own in the body).
    pub(super) fn of_http(status: u16, error: &str, message: &str, code: &str) -> Self {
        Self { http: status, ..Self::new(status, error, message, code) }
    }

    pub(super) fn not_found() -> Self {
        Self::new(404, "not_found", "Object not found", "NoSuchKey")
    }

    pub(super) fn no_bucket() -> Self {
        Self::new(404, "Bucket not found", "Bucket not found", "NoSuchBucket")
    }

    pub(super) fn unexpected(message: impl Into<String>) -> Self {
        let mut error = Self::new(500, "internal", message, "InternalError");
        error.http = 500;
        error
    }

    pub(super) fn reply(&self) -> Reply {
        Reply::json(
            self.http,
            &json!({ "statusCode": self.status, "error": self.error, "message": self.message, "code": self.code }),
        )
    }

    /// The answer of a route which says nothing of its errors (`/health`, resumable uploads) : Storage writes their fields in the
    /// order it has them, the ones of every other route in the order its description of them has.
    fn reply_as_it_is(self) -> Reply {
        let Self { http, status, error, message, code } = self;
        Reply::json(http, &json!({ "statusCode": status, "code": code, "error": error, "message": message }))
    }

    /// No policy lets the caller write the row of the file.
    pub(super) fn refused_by_policy() -> Self {
        Self::new(403, "Unauthorized", "new row violates row-level security policy", "AccessDenied")
    }

    /// A file which is larger than it may be.
    pub(super) fn too_large() -> Self {
        Self::new(413, "Payload too large", "The object exceeded the maximum allowed size", "EntityTooLarge")
    }

    /// Something of Storage this server does not have.
    pub(super) fn no_feature(name: &str) -> Self {
        super::unmet::note(|| name.to_owned());
        let said = format!("The feature {name} is not enabled for this resource");
        Self::new(409, "FeatureNotEnabled", said, "FeatureNotEnabled")
    }

    /// A file of that name is there.
    fn already_there() -> Self {
        Self::new(409, "Duplicate", "The resource already exists", "KeyAlreadyExists")
    }

    /// The error of a statement the database refused, as Storage says it (`DBError.fromDBError`) : a policy, a duplicate, a value which
    /// is none of its type (a policy which casts a part of the name of a file, `(storage.foldername(name))[1]::uuid`)… Of any other
    /// one the caller is told the code alone, and the log the rest. What code of the project says itself (`RAISE EXCEPTION`)
    /// reaches them, as it always did here.
    pub(super) fn of_database(error: &crate::engine::postgres::ServerError) -> Self {
        let of = |status, code: &str, said: &str| Self::new(status, code, said, code);
        match error.code.as_str() {
            "42501" if error.message.contains("row-level security") => return Self::refused_by_policy(),
            "42501" => return Self::new(403, "Unauthorized", error.message.clone(), "AccessDenied"),
            "23505" => return Self::already_there(),
            "23503"
                if error.detail.as_deref().is_some_and(|detail| detail.contains("is still referenced from table")) =>
            {
                let said = "The resource could not be updated or removed due to a foreign key constraint";
                return of(409, "ResourceReferenced", said);
            }
            "23503" => return of(404, "InvalidRequest", "The related resource does not exist"),
            "22P02" | "22007" | "22008" => return of(400, "InvalidParameter", &error.message),
            "P0001" => return Self::new(500, "internal", error.message.clone(), "DatabaseError"),
            _ => {}
        }
        tracing::warn!(code = error.code, message = error.message, "the database refused a statement of Storage");
        match error.code.as_str() {
            "55P03" => of(423, "ResourceLocked", "The resource is locked"),
            "57014" => Self { http: 544, ..of(544, "DatabaseTimeout", "The connection to the database timed out") },
            "25006" => {
                of(503, "DatabaseReadOnly", "The database is currently in read-only mode. Please try again later.")
            }
            "42P17" => of(503, "DatabaseInvalidObjectDefinition", "The database schema is invalid or incompatible."),
            "42703" | "42P01" => {
                let said = "The database schema is out of sync. Please run migrations or contact support.";
                of(503, "DatabaseSchemaMismatch", said)
            }
            code => Self::of_the_database(code),
        }
    }

    /// An error of the database of which its code alone is told.
    pub(super) fn of_the_database(code: &str) -> Self {
        Self { http: 500, ..Self::new(500, "DatabaseError", format!("database error, code: {code}"), "DatabaseError") }
    }
}

pub(super) type Result<T> = std::result::Result<T, StorageError>;

/// Answers a request of `/storage/v1`.
pub async fn handle(context: &Context, asked: &Asked, now: i64) -> Reply {
    match super::storage_told::of(context, asked, route(context, asked, now)).await.and_then(with_headers_which_can_be)
    {
        Ok(reply) => reply,
        Err(error) => error.reply(),
    }
}

/// An answer whose headers can be sent : a file may have a type no header can carry (`€/x`).
///
/// # Errors
///
/// Storage names the header.
fn with_headers_which_can_be(reply: Reply) -> Result<Reply> {
    let odd = |letter: char| (letter < ' ' && letter != '\t') || letter == '\u{7f}' || letter > '\u{ff}';
    match reply.headers.iter().find(|(_, value)| value.contains(odd)) {
        Some((name, value)) => {
            let value: String = value.chars().take(50).collect();
            let said = format!("Invalid character in response header \"{name}\": {value}");
            Err(StorageError::new(400, "invalid_header_char", said, "InvalidRequest"))
        }
        None => Ok(reply),
    }
}

/// The project's folder of Storage : `[storage] folder`, else `data/storage` of the project folder. The bytes of the
/// files are there with the backend `folder` ; uploads in progress and transformed images are there with any.
pub(super) fn root_of(context: &Context) -> PathBuf {
    root_of_settings(&context.project, &context.folder)
}

/// [`root_of`], from the settings and the folder of a project.
#[must_use]
pub fn root_of_settings(project: &am_supabase::config::Project, folder: &Path) -> PathBuf {
    project.text("storage.folder").map_or_else(|| folder.join("data").join("storage"), PathBuf::from)
}

/// The bytes of a version, as Storage answers when they are not there : `NoSuchKey`.
pub(super) async fn read_bytes(context: &Context, bucket: &str, name: &str, version: &str) -> Result<Vec<u8>> {
    context.storage.read(bucket, name, version).await.map_err(|unread| match unread {
        Unread::Missing => StorageError::not_found(),
        Unread::Failed(said) => StorageError::unexpected(said),
    })
}

/// Some of the bytes of a version, from the first of the two to the second one.
pub(super) async fn read_part(
    context: &Context,
    bucket: &str,
    name: &str,
    version: &str,
    part: (u64, u64),
) -> Result<Vec<u8>> {
    context.storage.read_part(bucket, name, version, part).await.map_err(|unread| match unread {
        Unread::Missing => StorageError::not_found(),
        Unread::Failed(said) => StorageError::unexpected(said),
    })
}

/// Removes the bytes of a version whose row went : what fails is logged, the answer is the row's.
pub(super) async fn forget_bytes(context: &Context, bucket: &str, name: &str, version: &str) {
    if let Err(said) = context.storage.remove(bucket, name, version).await {
        tracing::warn!(bucket, name, version, %said, "the bytes of a file of Storage which went were not removed");
    }
    render::forget(context, bucket, name, version).await;
}

/// The decoded path of a request after a prefix : (bucket, name).
fn bucket_and_name(rest: &str) -> Option<(String, String)> {
    let decoded = percent_encoding::percent_decode_str(rest).decode_utf8_lossy().into_owned();
    let (bucket, name) = decoded.split_once('/')?;
    (!bucket.is_empty() && !name.is_empty()).then(|| (bucket.to_owned(), name.to_owned()))
}

/// Runs statements as the caller, in one transaction : the rows of each, committed.
pub(super) async fn as_caller(
    context: &Context,
    caller: &Caller,
    statements: &[(&str, Vec<Option<String>>)],
) -> Result<Vec<crate::engine::postgres::Rows>> {
    let (settings, values) = super::storage_told::settings(context, caller).await?;
    let mut watch = super::kept_answers::watch(context, statements.iter().map(|(sql, _)| *sql).collect()).await;
    let pool = context.pool().map_err(|error| StorageError::unexpected(error.message))?;
    let mut transaction =
        Transaction::open(pool, "BEGIN").await.map_err(|thrown| StorageError::unexpected(format!("{thrown:?}")))?;
    transaction.prepare_statements(context.keeps_prepared());
    let mut all: Vec<(&str, &[Option<String>])> = vec![(settings, &values)];
    for (sql, values) in statements {
        all.push((sql, values));
    }
    if let Some(watch) = &mut watch {
        watch.around(&mut all);
    }
    let mut done = transaction.run(&all, true).await;
    if let Some(mut watch) = watch
        && !matches!(done, Err(Failed::Statement(..)))
    {
        // (One whose connection failed can be done.)
        if let Ok(rows) = &mut done {
            watch.count(rows);
        }
        watch.tell(true).await;
    }
    match done {
        Ok(mut rows) => {
            rows.remove(0);
            Ok(rows)
        }
        Err(Failed::Statement(_, error)) => Err(StorageError::of_database(&error)),
        Err(Failed::Other(thrown)) => Err(StorageError::unexpected(format!("{thrown:?}"))),
    }
}

/// The JSON of the first column of the first row.
pub(super) fn json_of(rows: &crate::engine::postgres::Rows) -> Option<Value> {
    let text = rows.rows.first()?.first()?.clone()?;
    serde_json::from_str(&text).ok()
}

/// A time of the database as JavaScript writes it : milliseconds, `Z`.
pub(super) fn js_time(column: &str) -> String {
    format!("to_char(({column}) AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"')")
}

/// The JSON of a bucket of the row `b`.
fn bucket_json(with_type: bool) -> String {
    format!(
        "json_build_object('id', b.id, 'name', b.name, 'owner', coalesce(b.owner::text, b.owner_id, ''), 'public', b.public, {}\
         'versioning_status', b.versioning_status, 'file_size_limit', b.file_size_limit, 'allowed_mime_types', b.allowed_mime_types, \
         'created_at', {}, 'updated_at', {})",
        if with_type { "'type', b.type, " } else { "" },
        js_time("b.created_at"),
        js_time("b.updated_at")
    )
}

/// The JSON of an object of the row `o`, as a delete or a copy answers it.
fn object_json() -> String {
    format!(
        "json_build_object('name', o.name, 'bucket_id', o.bucket_id, 'owner', coalesce(o.owner_id, ''), \
         'owner_id', coalesce(o.owner_id, ''), 'version', o.version, 'id', o.id, 'updated_at', {}, 'created_at', {}, 'last_accessed_at', {}, 'metadata', o.metadata, \
         'user_metadata', o.user_metadata, 'archived_at', o.archived_at, 'is_delete_marker', o.is_delete_marker, \
         'is_versioned', o.is_versioned)",
        js_time("o.updated_at"),
        js_time("o.created_at"),
        js_time("o.last_accessed_at")
    )
}

/// Bytes of a size Storage's settings write : `50MiB`, `1MB`, `5242880`.
fn size_of_text(text: &str) -> Option<i64> {
    let text = text.trim();
    let split = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
    let number: f64 = text[..split].parse().ok()?;
    let factor: f64 = match text[split..].trim().to_ascii_uppercase().as_str() {
        "" | "B" => 1.0,
        "KB" => 1000.0,
        "MB" => 1000.0 * 1000.0,
        "GB" => 1000.0 * 1000.0 * 1000.0,
        "KIB" => 1024.0,
        "MIB" => 1024.0 * 1024.0,
        "GIB" => 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((number * factor) as i64)
}

/// The size limit a bucket gets : bytes, or a text with a unit, not more than the project takes.
fn limit_of(context: &Context, value: &Value) -> Result<Option<i64>> {
    let bytes = match value {
        Value::Null => return Ok(None),
        Value::String(text) => checks::bytes_of(text).unwrap_or(i64::MAX),
        number => number.as_i64().unwrap_or(i64::MAX),
    };
    if bytes > global_limit(context) { Err(StorageError::too_large()) } else { Ok(Some(bytes)) }
}

/// The body of a request, as its shape says it.
fn body_of(asked: &Asked, shape: &checks::Shape) -> Result<Map<String, Value>> {
    checks::body(&asked.body, asked.header("content-type"), shape)
}

/// The version of storage-api whose answers these are.
const VERSION: &str = "1.112.34";

/// The answer for an address which is not there. The parts of Storage say it one way, the rest of the server another.
pub(super) fn no_route(asked: &Asked, path: &str) -> Reply {
    super::unmet::note(|| "the address".to_owned());
    let query = if asked.query.is_empty() { String::new() } else { format!("?{}", asked.query) };
    let said = format!("Route {}:{path}{query} not found", asked.method);
    let of_a_part = ["/bucket", "/object", "/vector", "/cdn", "/render/image"]
        .iter()
        .any(|part| path.strip_prefix(part).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')));
    if of_a_part {
        let mut reply = StorageError::of_http(404, "Not Found", &said, "InvalidRequest").reply();
        // (It says no charset here.)
        reply
            .headers
            .iter_mut()
            .filter(|(name, _)| name == "content-type")
            .for_each(|(_, kind)| "application/json".clone_into(kind));
        return reply;
    }
    Reply::json(404, &json!({ "message": said, "error": "Not Found", "statusCode": 404 }))
}

/// Who asks for a file : its caller, or nobody Storage knows, who reads the files of public buckets.
#[derive(Clone, Copy)]
enum Reader<'a> {
    Caller(&'a Caller),
    Nobody,
}

#[am_boxed::boxed]
async fn route(context: &Context, asked: &Asked, now: i64) -> Result<Reply> {
    let path = asked.path.strip_prefix("/storage/v1").unwrap_or(&asked.path).to_owned();
    let method = asked.method.as_str();
    let reads = matches!(method, "GET" | "HEAD");
    // What needs no key : public files, signed links (to read a file, and to upload one), images.
    if reads && let Some(rest) = path.strip_prefix("/object/public/") {
        return public_object(context, asked, rest).await;
    }
    if reads && let Some(rest) = path.strip_prefix("/object/info/public/") {
        return info(context, asked, Reader::Nobody, rest).await;
    }
    if reads && let Some(rest) = path.strip_prefix("/object/sign/") {
        return signed_object(context, asked, rest, now).await;
    }
    if method == "PUT"
        && let Some(rest) = path.strip_prefix("/object/upload/sign/")
    {
        return signed_upload(context, asked, rest, now).await;
    }
    if path.starts_with("/render/image/") && (!reads || !render::is_on(context)) {
        // Pictures are not made smaller unless the settings say so, as a local Supabase answers.
        return Ok(no_route(asked, &path));
    }
    // Pictures : public ones and signed links need no key.
    if let Some(rest) = path.strip_prefix("/render/image/public/") {
        return render::render(context, asked, Source::Public, rest, now).await;
    }
    if let Some(rest) = path.strip_prefix("/render/image/sign/") {
        return render::render(context, asked, Source::Signed, rest, now).await;
    }
    if let Some(answer) = about_the_server(method, &path) {
        return Ok(answer);
    }
    // Resumable uploads (TUS 1.0.0) : with a key, or with the token of a signed link (`/sign`, `x-signature`).
    if path == "/upload/resumable" || path.starts_with("/upload/resumable/") {
        return resumable(context, asked, &path, now).await;
    }
    if method == "GET" && path.trim_end_matches('/') == "/health" {
        return Ok(match caller_of_a_token(context, asked, now) {
            Ok(_) => ok(&json!({ "healthy": context.pool().is_ok() })),
            Err(refused) => refused.reply_as_it_is(),
        });
    }
    let caller = caller_of(context, asked, now);
    // A file, of whoever asks : one of a public bucket needs no key.
    if reads
        && !path.starts_with("/object/authenticated/")
        && let Some(rest) = path.strip_prefix("/object/")
        && rest.contains('/')
    {
        let reader = caller.as_ref().map_or(Reader::Nobody, Reader::Caller);
        return match rest.strip_prefix("info/") {
            Some(rest) if !rest.starts_with("authenticated/") => info(context, asked, reader, rest).await,
            Some(rest) => info(context, asked, Reader::Caller(&caller?), &rest["authenticated/".len()..]).await,
            None => download(context, asked, reader, rest).await,
        };
    }
    match (method, path.trim_end_matches('/')) {
        ("GET" | "HEAD", "/bucket") => {
            let query = checks::query(&asked.query, &checks::BUCKETS)?;
            return list_buckets(context, &caller?, &query).await;
        }
        ("POST", "/bucket") => {
            let body = body_of(asked, &checks::NEW_BUCKET)?;
            return create_bucket(context, &caller?, &body).await;
        }
        ("POST", "/object/move") => {
            let body = body_of(asked, &checks::MOVE)?;
            return move_object(context, &caller?, &body).await;
        }
        ("POST", "/object/copy") => {
            let body = body_of(asked, &checks::COPY)?;
            return copy_object(context, &caller?, asked, &body).await;
        }
        _ => {}
    }
    if let Some(rest) = path.strip_prefix("/bucket/") {
        return bucket_route(context, asked, caller, &path, rest).await;
    }
    if method == "POST" {
        if let Some(bucket) = path.strip_prefix("/object/list/") {
            let body = body_of(asked, &checks::LIST)?;
            return list_objects(context, &caller?, &decoded(bucket), &body).await;
        }
        if let Some(bucket) = path.strip_prefix("/object/list-v2/") {
            let body = body_of(asked, &checks::PAGES)?;
            return super::storage_pages::list(context, &caller?, &decoded(bucket), &body).await;
        }
        if let Some(rest) = path.strip_prefix("/object/upload/sign/") {
            return sign_upload(context, &caller?, rest, asked, now).await;
        }
        if let Some(rest) = path.strip_prefix("/object/sign/") {
            return sign(context, asked, caller, rest, now).await;
        }
    }
    if reads && let Some(rest) = path.strip_prefix("/object/authenticated/") {
        return download(context, asked, Reader::Caller(&caller?), rest).await;
    }
    if let Some(rest) = path.strip_prefix("/render/image/authenticated/") {
        return render::render(context, asked, Source::Caller(&caller), rest, now).await;
    }
    if method == "DELETE" && (path == "/cdn" || path.starts_with("/cdn/")) {
        // (There is no CDN between the server and a browser which would keep a file.)
        caller?;
        let said = "Missing Required Parameter CDN_PURGE_ENDPOINT_URL is not set";
        return Err(StorageError::new(400, "MissingParameter", said, "MissingParameter"));
    }
    if let Some(rest) = path.strip_prefix("/object/") {
        match method {
            "POST" | "PUT" if rest.contains('/') => {
                return upload(context, &caller?, asked, rest, method == "PUT").await;
            }
            "DELETE" if !rest.contains('/') => {
                let body = body_of(asked, &checks::REMOVE)?;
                return remove(context, &caller?, &decoded(rest), &body).await;
            }
            "DELETE" => return remove_one(context, &caller?, asked, rest).await,
            _ => {}
        }
    }
    Ok(no_route(asked, &path))
}

/// The caller of a request, as Storage says who is none. (The gateway of a local Supabase gives every request an
/// `Authorization`, an empty one too : Storage finds a wrong token then, not a header which is missing.)
fn caller_of(context: &Context, asked: &Asked, now: i64) -> Result<Caller> {
    let (key, authorization) = (asked.header("apikey"), asked.header("authorization"));
    if key.is_none() && authorization.is_none() && !context.project.is_local() {
        return Err(checks::refused("headers must have required property 'authorization'"));
    }
    caller_of_a_token(context, asked, now)
}

/// The caller of a request to a part of Storage which asks for no header : who has none is told that the token is wrong.
fn caller_of_a_token(context: &Context, asked: &Asked, now: i64) -> Result<Caller> {
    let (key, authorization) = (asked.header("apikey"), asked.header("authorization"));
    let refused = |said: String| StorageError::new(403, "Unauthorized", said, "AccessDenied");
    if key.is_none() && authorization.is_none() {
        return Err(refused("Invalid Compact JWS".to_owned()));
    }
    context.keys.caller_storage(key, authorization, now).map_err(|error| refused(error.message))
}

/// What the server says of itself.
fn about_the_server(method: &str, path: &str) -> Option<Reply> {
    let text = |body: &'static str| {
        let kind = "text/plain; charset=utf-8".to_owned();
        Reply {
            status: 200,
            headers: vec![("content-type".to_owned(), kind)],
            body: Bytes::from_static(body.as_bytes()),
        }
    };
    match (method, path) {
        ("GET" | "HEAD", "/status") => Some(Reply { status: 200, headers: Vec::new(), body: Bytes::new() }),
        ("GET" | "HEAD", "/version") => Some(text(VERSION)),
        // (The keys its links are signed with : they are signed with the secret of the project, which has no public part.)
        ("GET", "/.well-known/jwks.json") => {
            let mut reply = Reply::json(200, &json!({ "keys": [] }));
            reply.headers.push(("cache-control".to_owned(), "public, max-age=600".to_owned()));
            Some(reply)
        }
        _ => None,
    }
}

/// `/upload/resumable`, and `/upload/resumable/sign` for who has a signed link instead of a key.
async fn resumable(context: &Context, asked: &Asked, path: &str, now: i64) -> Result<Reply> {
    let rest = path.strip_prefix("/upload/resumable").unwrap_or_default().trim_start_matches('/');
    let signed = rest == "sign" || rest.starts_with("sign/");
    let id = if signed { rest["sign".len()..].trim_start_matches('/') } else { rest };
    // What a client of TUS asks before it uploads : no key needed.
    if asked.method == "OPTIONS" {
        return Ok(super::resumable::capabilities(context));
    }
    let by = if signed {
        super::resumable::By::Link(asked.header("x-signature").map(str::to_owned))
    } else {
        match caller_of_a_token(context, asked, now) {
            Ok(caller) => super::resumable::By::Caller(caller),
            Err(refused) => return Ok(refused.reply_as_it_is()),
        }
    };
    Ok(super::resumable::handle(context, by, asked, id, now).await)
}

/// A piece of a path, decoded.
fn decoded(piece: &str) -> String {
    percent_encoding::percent_decode_str(piece.trim_end_matches('/')).decode_utf8_lossy().into_owned()
}

pub(super) fn ok(body: &Value) -> Reply {
    Reply::json(200, body)
}

/// `GET /bucket?limit=&offset=&sortColumn=&sortOrder=&search=`.
async fn list_buckets(context: &Context, caller: &Caller, query: &Map<String, Value>) -> Result<Reply> {
    let text = |name: &str| query.get(name).and_then(Value::as_str);
    // (Without a column the order is the one the table has them in, as Storage lists them.)
    let order = text("sortColumn").map_or_else(String::new, |column| {
        let direction = if text("sortOrder") == Some("desc") { "DESC" } else { "ASC" };
        format!("ORDER BY {} {direction}", am_supabase::ident::quote(column))
    });
    let sql = format!(
        "SELECT coalesce(json_agg({}), '[]')::text FROM (SELECT * FROM storage.buckets \
         WHERE $1::text IS NULL OR name ILIKE $1::text {order} LIMIT $2::bigint OFFSET $3::bigint) b",
        bucket_json(true)
    );
    let search = text("search").filter(|search| !search.is_empty()).map(|search| format!("%{}%", like_literal(search)));
    let number = |name: &str| query.get(name).and_then(Value::as_i64).map(|number| number.to_string());
    let offset = number("offset").or_else(|| Some("0".to_owned()));
    let rows = as_caller(context, caller, &[(&sql, vec![search, number("limit"), offset])]).await?;
    Ok(ok(&json_of(&rows[0]).unwrap_or_else(|| json!([]))))
}

/// Files of which an older version is kept are not there yet : a bucket which asks for them is refused.
fn no_versions(body: &Map<String, Value>) -> Result<()> {
    match body.get("versioning_status").and_then(Value::as_str) {
        None | Some("DISABLED") => Ok(()),
        Some(_) => Err(StorageError::no_feature("object versioning")),
    }
}

/// `POST /bucket`.
pub(super) async fn create_bucket(context: &Context, caller: &Caller, body: &Map<String, Value>) -> Result<Reply> {
    let text = |name: &str| body.get(name).and_then(Value::as_str).filter(|value| !value.is_empty());
    let name = text("name").unwrap_or_default().to_owned();
    if !checks::is_bucket_name(&name) {
        return Err(StorageError::new(400, "Invalid Input", "Bucket name invalid", "InvalidBucketName"));
    }
    no_versions(body)?;
    if text("type") == Some("ANALYTICS") {
        return Err(StorageError::no_feature("Iceberg buckets are not enabled for this tenant"));
    }
    let limit = body.get("file_size_limit").map(|limit| limit_of(context, limit)).transpose()?.flatten();
    let types = match body.get("allowed_mime_types") {
        Some(Value::Array(types)) => Some(json!(checks::types_of_a_bucket(types)?).to_string()),
        _ => None,
    };
    let sql = "INSERT INTO storage.buckets (id, name, owner, owner_id, public, file_size_limit, allowed_mime_types) \
               VALUES ($1::text, $2::text, nullif($3::text, '')::uuid, nullif($3::text, ''), $4::boolean, $5::bigint, \
               CASE WHEN $6::text IS NULL THEN NULL ELSE ARRAY(SELECT jsonb_array_elements_text($6::jsonb)) END)";
    let values = vec![
        Some(text("id").unwrap_or(&name).to_owned()),
        Some(name.clone()),
        Some(caller.user_id().unwrap_or_default().to_owned()),
        Some(body.get("public").and_then(Value::as_bool).unwrap_or(false).to_string()),
        limit.map(|limit| limit.to_string()),
        types,
    ];
    match as_caller(context, caller, &[(sql, values)]).await {
        Ok(_) => Ok(ok(&json!({ "name": name }))),
        Err(error) if error.code == "KeyAlreadyExists" => {
            Err(StorageError::new(409, "Duplicate", "The resource already exists", "BucketAlreadyExists"))
        }
        Err(error) => Err(error),
    }
}

/// `/bucket/{id}`, `/bucket/{id}/empty`, `/bucket/{id}/lifecycle`.
async fn bucket_route(
    context: &Context,
    asked: &Asked,
    caller: Result<Caller>,
    path: &str,
    rest: &str,
) -> Result<Reply> {
    let (id, action) =
        rest.trim_end_matches('/').split_once('/').map_or((rest, None), |(id, action)| (id, Some(action)));
    let id = decoded(id);
    match (asked.method.as_str(), action) {
        ("GET" | "HEAD", None) => {
            let sql = format!("SELECT {}::text FROM storage.buckets b WHERE b.id = $1::text", bucket_json(false));
            let rows = as_caller(context, &caller?, &[(&sql, vec![Some(id)])]).await?;
            json_of(&rows[0]).map(|bucket| ok(&bucket)).ok_or_else(StorageError::no_bucket)
        }
        ("PUT", None) => {
            let body = body_of(asked, &checks::BUCKET_CHANGE)?;
            change_bucket(context, &caller?, id, &body).await
        }
        ("POST", Some("empty")) => empty_bucket(context, &caller?, &id).await,
        ("DELETE", None) => delete_bucket(context, &caller?, id).await,
        ("GET" | "PUT" | "DELETE", Some("lifecycle")) => {
            caller?;
            Err(StorageError::no_feature("object lifecycles"))
        }
        _ => Ok(no_route(asked, path)),
    }
}

/// `PUT /bucket/{id}` : what the body names changes, `null` takes a limit away.
async fn change_bucket(context: &Context, caller: &Caller, id: String, body: &Map<String, Value>) -> Result<Reply> {
    no_versions(body)?;
    let limit = body.get("file_size_limit").map(|limit| limit_of(context, limit)).transpose()?;
    let types = match body.get("allowed_mime_types") {
        Some(Value::Array(types)) => Some(Some(json!(checks::types_of_a_bucket(types)?).to_string())),
        Some(_) => Some(None),
        None => None,
    };
    let sql = "UPDATE storage.buckets SET public = coalesce($2::boolean, public), \
               file_size_limit = CASE WHEN $3::boolean THEN $4::bigint ELSE file_size_limit END, \
               allowed_mime_types = CASE WHEN NOT $5::boolean THEN allowed_mime_types WHEN $6::text IS NULL THEN NULL \
                 ELSE ARRAY(SELECT jsonb_array_elements_text($6::jsonb)) END, updated_at = now() \
               WHERE id = $1::text RETURNING id";
    let values = vec![
        Some(id),
        body.get("public").and_then(Value::as_bool).map(|public| public.to_string()),
        Some(limit.is_some().to_string()),
        limit.flatten().map(|limit| limit.to_string()),
        Some(types.is_some().to_string()),
        types.flatten(),
    ];
    if as_caller(context, caller, &[(sql, values)]).await?[0].rows.is_empty() {
        return Err(StorageError::no_bucket());
    }
    Ok(ok(&json!({ "message": "Successfully updated" })))
}

/// `POST /bucket/{id}/empty` : every file of a bucket goes. For the server of the project alone, as in Storage.
async fn empty_bucket(context: &Context, caller: &Caller, id: &str) -> Result<Reply> {
    if caller.role != "service_role" {
        return Err(StorageError::of_http(403, "Unauthorized", "Access denied: Invalid role", "AccessDenied"));
    }
    bucket_settings(context, id).await?;
    let sql = "DELETE FROM storage.objects WHERE bucket_id = $1::text RETURNING name, version";
    let rows = as_caller(context, caller, &[(sql, vec![Some(id.to_owned())])]).await?;
    for row in &rows[0].rows {
        if let Some(Some(name)) = row.first() {
            let version = row.get(1).cloned().flatten().unwrap_or_default();
            forget_bytes(context, id, name, &version).await;
        }
    }
    Ok(ok(&json!({ "message": "Empty bucket has been queued. Completion may take up to an hour." })))
}

/// `DELETE /bucket/{id}` : a bucket which holds nothing, whoever may see what it holds.
pub(super) async fn delete_bucket(context: &Context, caller: &Caller, id: String) -> Result<Reply> {
    bucket_settings(context, &id).await?;
    let held = context
        .read("SELECT 1 FROM storage.objects WHERE bucket_id = $1::text LIMIT 1", &[Some(id.clone())])
        .await
        .map_err(|error| StorageError::unexpected(error.to_string()))?;
    if !held.rows.is_empty() {
        let said = "The bucket you tried to delete is not empty";
        return Err(StorageError::new(409, "ResourceNotEmpty", said, "ResourceNotEmpty"));
    }
    let sql = "DELETE FROM storage.buckets WHERE id = $1::text RETURNING id";
    if as_caller(context, caller, &[(sql, vec![Some(id.clone())])]).await?[0].rows.is_empty() {
        return Err(StorageError::no_bucket());
    }
    if let Err(said) = context.storage.remove_bucket(&id).await {
        tracing::warn!(bucket = %id, %said, "the bytes of a bucket of Storage which went were not removed");
    }
    Ok(ok(&json!({ "message": "Successfully deleted" })))
}

/// The settings of a bucket a write needs : its size limit and its types, and whether it is public.
pub(super) async fn bucket_settings(
    context: &Context,
    bucket: &str,
) -> Result<(Option<i64>, Option<Vec<String>>, bool)> {
    let found = context
        .read_json(
            "SELECT json_build_object('limit', file_size_limit, 'types', allowed_mime_types, 'public', public)::text FROM storage.buckets WHERE id = $1::text",
            &[Some(bucket.to_owned())],
        )
        .await
        .map_err(|error| StorageError::unexpected(error.to_string()))?
        .ok_or_else(StorageError::no_bucket)?;
    let types = found
        .get("types")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(Value::as_str).map(str::to_owned).collect());
    Ok((
        found.get("limit").and_then(Value::as_i64),
        types,
        found.get("public").and_then(Value::as_bool).unwrap_or(false),
    ))
}

/// Whether a type of a file is one a bucket takes (`image/*` takes every image).
pub(super) fn type_allowed(types: Option<&[String]>, kind: &str) -> bool {
    let Some(types) = types.filter(|types| !types.is_empty()) else { return true };
    let kind = kind.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    types.iter().any(|allowed| {
        let allowed = allowed.to_ascii_lowercase();
        match allowed.strip_suffix("/*") {
            Some(family) => kind.split('/').next() == Some(family),
            None => allowed == kind,
        }
    })
}

#[cfg(test)]
#[path = "buckets_tests.rs"]
mod buckets_tests;

/// Files the Supabase CLI does not upload from an `objects_path` : what an operating system leaves in a folder.
const NOT_UPLOADED: [&str; 3] = [".DS_Store", "Thumbs.db", "desktop.ini"];

/// The most bytes of the metadata of one file in an `objects_metadata_path`, as JSON.
const MOST_METADATA: usize = 6000;

/// Whether a name is one a bucket may have, as the Supabase CLI checks it.
fn is_bucket_name(name: &str) -> bool {
    name.chars().all(|letter| letter.is_ascii_alphanumeric() || "_!-.*'() &$@=;:+,?".contains(letter))
}

/// A file to upload into a bucket : where it is, how the CLI shows it, its key in the bucket.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Upload {
    path: PathBuf,
    shown: String,
    key: String,
}

/// The files of an `objects_path` (a folder, or one file) of `supabase/`, in the order of their keys : the files of its
/// folders too, a key made of the names between them with `/`. Links, and what an operating system leaves, aside.
fn uploads_of(supabase: &Path, objects_path: &str) -> std::result::Result<Vec<Upload>, String> {
    let written = Path::new(objects_path);
    let (root, shown) = if written.is_absolute() {
        (written.to_path_buf(), objects_path.to_owned())
    } else {
        let relative = objects_path.trim_start_matches("./");
        (supabase.join(relative), format!("supabase/{relative}"))
    };
    let kind = std::fs::metadata(&root).map_err(|error| format!("{shown} : {error}"))?;
    let mut found = Vec::new();
    if kind.is_file() {
        let name = root.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        if !NOT_UPLOADED.contains(&name.as_str()) {
            found.push(Upload { path: root, shown, key: name });
        }
        return Ok(found);
    }
    fn walk(folder: &Path, shown: &str, key: &str, found: &mut Vec<Upload>) {
        let Ok(entries) = std::fs::read_dir(folder) else { return };
        let mut names: Vec<String> = entries
            .filter_map(std::result::Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        for name in names {
            let path = folder.join(&name);
            let (shown, key) =
                (format!("{shown}/{name}"), if key.is_empty() { name.clone() } else { format!("{key}/{name}") });
            let Ok(kind) = std::fs::symlink_metadata(&path) else { continue };
            if kind.is_dir() {
                walk(&path, &shown, &key, found);
            } else if kind.is_file() && !NOT_UPLOADED.contains(&name.as_str()) {
                found.push(Upload { path, shown, key });
            }
        }
    }
    walk(&root, &shown, "", &mut found);
    found.sort_by(|one, other| one.key.cmp(&other.key));
    Ok(found)
}

/// The metadata `objects_metadata_path` gives the files of a bucket, by key, checked as the Supabase CLI checks it : a
/// JSON object of objects, each key one of a file of `objects_path`, each at most 6000 bytes as JSON.
fn metadata_of_uploads(
    supabase: &Path,
    bucket: &str,
    path: &str,
    objects: &str,
    uploads: &[Upload],
) -> std::result::Result<Map<String, Value>, String> {
    let written = Path::new(path);
    let (file, shown) = if written.is_absolute() {
        (written.to_path_buf(), path.to_owned())
    } else {
        let relative = path.trim_start_matches("./");
        (supabase.join(relative), format!("supabase/{relative}"))
    };
    let failed = |why: String| format!("Invalid objects_metadata_path for bucket {bucket}: {why}");
    if uploads.iter().any(|upload| upload.path == file) {
        return Err(failed(format!("{shown} is inside objects_path for bucket {bucket}.")));
    }
    let text = match std::fs::metadata(&file) {
        Ok(kind) if kind.is_file() => {
            std::fs::read_to_string(&file).map_err(|_| failed(format!("{shown} cannot be read.")))?
        }
        Ok(_) => return Err(failed(format!("{shown} is not a file."))),
        Err(_) => return Err(failed(format!("{shown} does not exist."))),
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return Err(failed(format!("{shown} is not valid JSON.")));
    };
    let Value::Object(all) = value else { return Err(failed(format!("{shown} must contain a JSON object."))) };
    let some = |keys: Vec<&String>| {
        let shown: Vec<&str> = keys.iter().take(5).map(|key| key.as_str()).collect();
        if keys.len() > 5 { format!("{} and {} more", shown.join(", "), keys.len() - 5) } else { shown.join(", ") }
    };
    let not_objects: Vec<&String> = all.iter().filter(|(_, value)| !value.is_object()).map(|(key, _)| key).collect();
    if !not_objects.is_empty() {
        return Err(failed(format!("{shown} has non-object metadata for keys: {}.", some(not_objects))));
    }
    let unknown: Vec<&String> = all.keys().filter(|key| !uploads.iter().any(|upload| &upload.key == *key)).collect();
    if !unknown.is_empty() {
        let such = uploads.first().map_or_else(String::new, |upload| format!(", such as {}", upload.key));
        return Err(failed(format!(
            "{shown} lists keys with no matching file under {objects}: {}. Keys must be exact object paths{such}, with / separators.",
            some(unknown)
        )));
    }
    let large: Vec<&String> =
        all.iter().filter(|(_, value)| value.to_string().len() > MOST_METADATA).map(|(key, _)| key).collect();
    if !large.is_empty() {
        return Err(failed(format!(
            "{shown} has metadata over {MOST_METADATA} bytes of JSON for keys: {}.",
            some(large)
        )));
    }
    Ok(all)
}

/// What `supabase start` does with `[storage.buckets]`, as the owner of the tables : each bucket made, or set as the
/// settings say ; then the files of its `objects_path` uploaded into it, a file of the same key replaced, with the
/// metadata its `objects_metadata_path` gives them. A file which is there with the same bytes and type is left as it is.
/// What was done, a line each, in the CLI's words.
///
/// # Errors
///
/// A setting which can not be followed (nothing is changed then), or the first step which failed.
pub async fn seed_buckets(context: &Context) -> std::result::Result<Vec<String>, String> {
    let buckets = &context.project.buckets;
    if buckets.is_empty() {
        return Ok(Vec::new());
    }
    let supabase =
        context.folder.parent().map(|app| app.join("supabase")).ok_or("the api_maker folder has no parent")?;
    let global = global_limit(context);
    // Every setting checked before anything is written.
    let mut planned = Vec::new();
    for bucket in buckets {
        if !is_bucket_name(&bucket.name) {
            return Err(format!(
                "Invalid Bucket name: {}. Only lowercase letters, numbers, dots, hyphens, and spaces are allowed.",
                bucket.name
            ));
        }
        // A bucket which says no limit has Storage's, as the Supabase CLI gives it.
        let limit = match &bucket.file_size_limit {
            Some(written) => size_of_text(written)
                .ok_or_else(|| format!("storage.buckets.{}.file_size_limit : {written} is no size", bucket.name))?,
            None => global,
        };
        if limit > global {
            return Err(format!(
                "storage.buckets.{}.file_size_limit ({}) exceeds storage.file_size_limit ({}).\nRaise storage.file_size_limit or lower the bucket limit.",
                bucket.name,
                bucket.file_size_limit.as_deref().unwrap_or_default(),
                context.project.text("storage.file_size_limit").unwrap_or("50MiB")
            ));
        }
        let uploads = match &bucket.objects_path {
            Some(path) => uploads_of(&supabase, path)?,
            None => Vec::new(),
        };
        let metadata = match (&bucket.objects_metadata_path, &bucket.objects_path) {
            (Some(path), Some(objects)) => {
                let objects = if Path::new(objects).is_absolute() {
                    objects.clone()
                } else {
                    format!("supabase/{}", objects.trim_start_matches("./"))
                };
                metadata_of_uploads(&supabase, &bucket.name, path, &objects, &uploads)?
            }
            _ => Map::new(),
        };
        planned.push((bucket, limit, uploads, metadata));
    }
    let unreachable = |error: super::SqlError| format!("[storage.buckets] : {error}");
    let found = context
        .sql("SELECT coalesce(json_agg(id), '[]')::text FROM storage.buckets", &[])
        .await
        .map_err(unreachable)?;
    let there: Vec<String> = found
        .rows
        .first()
        .and_then(|row| row.first().cloned().flatten())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let mut said = Vec::new();
    for (bucket, limit, _, _) in &planned {
        let types =
            (!bucket.allowed_mime_types.is_empty()).then(|| Value::from(bucket.allowed_mime_types.clone()).to_string());
        let values = vec![
            Some(bucket.name.clone()),
            bucket.public.map(|public| public.to_string()),
            Some(limit.to_string()),
            types,
        ];
        let (sql, line) = if there.contains(&bucket.name) {
            (
                "UPDATE storage.buckets SET public = coalesce($2::boolean, public), file_size_limit = $3::bigint, allowed_mime_types = \
                 CASE WHEN $4::text IS NULL THEN NULL ELSE ARRAY(SELECT jsonb_array_elements_text($4::jsonb)) END, updated_at = now() \
                 WHERE id = $1::text",
                format!("Updating Storage bucket: {}", bucket.name),
            )
        } else {
            (
                "INSERT INTO storage.buckets (id, name, public, file_size_limit, allowed_mime_types) VALUES ($1::text, $1::text, \
                 coalesce($2::boolean, false), $3::bigint, CASE WHEN $4::text IS NULL THEN NULL ELSE ARRAY(SELECT jsonb_array_elements_text($4::jsonb)) END)",
                format!("Creating Storage bucket: {}", bucket.name),
            )
        };
        context.sql(sql, &values).await.map_err(unreachable)?;
        said.push(line);
    }
    for (bucket, _, uploads, metadata) in &planned {
        for upload in uploads {
            let bytes = std::fs::read(&upload.path).map_err(|error| format!("{} : {error}", upload.shown))?;
            let kind = kind_of(&upload.key);
            let tag = format!("\"{}\"", hex::encode(md5::Md5::digest(&bytes)));
            let user = metadata.get(&upload.key).cloned().unwrap_or_else(|| json!({})).to_string();
            let same = context
                .sql(
                    "SELECT 1 FROM storage.objects WHERE bucket_id = $1::text AND name = $2::text AND metadata ->> 'eTag' = $3::text \
                     AND metadata ->> 'mimetype' = $4::text AND coalesce(user_metadata, '{}'::jsonb) = $5::jsonb",
                    &[Some(bucket.name.clone()), Some(upload.key.clone()), Some(tag), Some(kind.clone()), Some(user.clone())],
                )
                .await
                .map_err(unreachable)?;
            if !same.rows.is_empty() {
                continue;
            }
            let asked = Asked {
                method: "POST".to_owned(),
                path: format!("/storage/v1/object/{}/{}", bucket.name, upload.key),
                query: String::new(),
                headers: vec![
                    ("content-type".to_owned(), kind.clone()),
                    ("cache-control".to_owned(), "max-age=3600".to_owned()),
                ],
                body: Bytes::from(bytes),
                remote: std::net::IpAddr::from([127, 0, 0, 1]),
            };
            store(context, None, &bucket.name, &upload.key, &asked, true, None, true)
                .await
                .map_err(|error| format!("{} => {}/{} : {}", upload.shown, bucket.name, upload.key, error.message))?;
            context
                .sql(
                    "UPDATE storage.objects SET user_metadata = $3::jsonb WHERE bucket_id = $1::text AND name = $2::text",
                    &[Some(bucket.name.clone()), Some(upload.key.clone()), Some(user)],
                )
                .await
                .map_err(unreachable)?;
            said.push(format!("Uploading: {} => {}/{}", upload.shown, bucket.name, upload.key));
        }
    }
    Ok(said)
}

/// The type the Supabase CLI gives a file it uploads, by its name : text in UTF-8 says so.
#[must_use]
pub fn kind_of(key: &str) -> String {
    match crate::system::external::sent::mime_of(key) {
        Some(text) if text.starts_with("text/") || text == "application/json" => format!("{text}; charset=utf-8"),
        Some(kind) => kind.to_owned(),
        None => "application/octet-stream".to_owned(),
    }
}

/// The global size limit of uploads : `[storage] file_size_limit`.
pub(super) fn global_limit(context: &Context) -> i64 {
    context.project.text("storage.file_size_limit").and_then(size_of_text).unwrap_or(50 * 1024 * 1024)
}

/// Where the bytes of an upload are.
#[derive(Debug, Clone, Copy)]
pub(super) enum Content<'a> {
    /// Here.
    Bytes(&'a [u8]),
    /// In a file of this machine, which becomes the file of the bucket : its path, its size and its MD5 in hex.
    File(&'a Path, u64, &'a str),
}

impl Content<'_> {
    fn size(self) -> u64 {
        match self {
            Self::Bytes(bytes) => bytes.len() as u64,
            Self::File(_, size, _) => size,
        }
    }

    fn md5(self) -> String {
        match self {
            Self::Bytes(bytes) => hex::encode(md5::Md5::digest(bytes)),
            Self::File(_, _, md5) => md5.to_owned(),
        }
    }
}

/// The metadata Storage keeps of a file.
fn metadata_of(sent: &Sent, content: Content<'_>) -> Value {
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let mut metadata = json!({
        "eTag": format!("\"{}\"", content.md5()),
        "size": content.size(),
        "mimetype": sent.kind,
        "cacheControl": sent.cache,
        "lastModified": now,
        "contentLength": content.size(),
        "httpStatusCode": 200,
    });
    for (name, value) in [("contentEncoding", &sent.encoding), ("xRobotsTag", &sent.robots), ("expires", &sent.expires)]
    {
        if let Some(value) = value {
            metadata[name] = json!(value);
        }
    }
    metadata
}

/// The error of a name which is no place for bytes : an empty one, one which would climb out of its bucket, one with a letter
/// nobody can write. (Storage refuses every letter outside of ASCII too. Files with such names were always taken here.)
pub(super) fn invalid_key(name: &str) -> StorageError {
    StorageError::new(400, "InvalidKey", format!("Invalid key: {name}"), "InvalidKey")
}

/// The size a file of a bucket may have, and the types it may be of : the empty file which keeps a folder is of any type.
///
/// # Errors
///
/// As Storage refuses one which is larger, or of another type.
pub(super) async fn may_hold(context: &Context, bucket: &str, name: &str, size: u64, kind: &str) -> Result<()> {
    let (limit, types, _) = bucket_settings(context, bucket).await?;
    let is_placeholder = name.ends_with(".emptyFolderPlaceholder");
    if !is_placeholder && !type_allowed(types.as_deref(), kind) {
        return Err(checks::no_such_type(kind));
    }
    let most = if is_placeholder { 0 } else { limit.unwrap_or(i64::MAX).min(global_limit(context)) };
    if i64::try_from(size).unwrap_or(i64::MAX) > most { Err(StorageError::too_large()) } else { Ok(()) }
}

/// Writes the bytes of a version.
async fn write_file(
    context: &Context,
    (bucket, name): (&str, &str),
    version: &str,
    content: Content<'_>,
    kind: &str,
) -> Result<()> {
    if super::storage_backend::place(bucket, name, version).is_none() {
        return Err(invalid_key(name));
    }
    match content {
        Content::Bytes(bytes) => context.storage.write(bucket, name, version, bytes, kind).await,
        Content::File(file, ..) => context.storage.write_file(bucket, name, version, file, kind).await,
    }
    .map_err(StorageError::unexpected)
}

/// `POST` / `PUT /object/{bucket}/{name}` : an upload, as the caller (the insert policy decides ; `x-upsert` or `PUT`
/// replaces, the update policy then decides too).
async fn upload(context: &Context, caller: &Caller, asked: &Asked, rest: &str, put: bool) -> Result<Reply> {
    let (bucket, name) = bucket_and_name(rest).ok_or_else(|| invalid_key(""))?;
    let upsert = put || asked.header("x-upsert").is_some_and(|value| value == "true");
    let owner = caller.user_id().map(str::to_owned);
    store(context, Some(caller), &bucket, &name, asked, upsert, owner, true).await
}

/// The row of a new file, as its caller writes it : bucket, name, owner, metadata, version, its id, made here, and the metadata of the
/// app. PostgreSQL asks for
/// a policy to read a row as soon as a statement gives it back (`RETURNING`), and an upload to Storage needs the one for
/// its insert alone.
pub(super) const NEW_ROW: &str = "INSERT INTO storage.objects (id, bucket_id, name, owner, owner_id, metadata, version, user_metadata) \
     VALUES ($6::uuid, $1::text, $2::text, nullif($3::text, '')::uuid, nullif($3::text, ''), $4::jsonb, $5::text, $7::jsonb)";

/// The values of [`NEW_ROW`].
pub(super) fn row_of(
    (bucket, name): (&str, &str),
    owner: Option<&str>,
    metadata: &Value,
    version: &str,
    of_the_app: Option<&Map<String, Value>>,
) -> Vec<Option<String>> {
    let of_the_app = of_the_app.cloned().map_or_else(|| json!({}), Value::Object);
    vec![
        Some(bucket.to_owned()),
        Some(name.to_owned()),
        Some(owner.unwrap_or_default().to_owned()),
        Some(metadata.to_string()),
        Some(version.to_owned()),
        Some(uuid::Uuid::new_v4().to_string()),
        Some(of_the_app.to_string()),
    ]
}

/// The id of a row of [`row_of`].
fn id_of_row(row: &[Option<String>]) -> String {
    row.get(5).cloned().flatten().unwrap_or_default()
}

/// Where the rows of `storage.objects` are read from beside a condition which names `archived_at` alone : Storage's schemas before the
/// versions of files have no such column, and it is NULL there. (`to_jsonb(o) ->> 'archived_at'` says the same, and makes a
/// JSON of the whole row for it.)
const NO_VERSIONS: &str = "(SELECT NULL::timestamptz AS archived_at) AS no_versions";

/// The current row of a name, written over with what [`NEW_ROW`] is given ; never the one that statement just made.
const OLD_ROW: &str = "UPDATE storage.objects o SET metadata = $4::jsonb, version = $5::text, owner = nullif($3::text, '')::uuid, \
     owner_id = nullif($3::text, ''), user_metadata = $7::jsonb, updated_at = now(), last_accessed_at = now() \
     WHERE o.bucket_id = $1::text AND o.name = $2::text AND o.id <> $6::uuid AND (to_jsonb(o) ->> 'archived_at') IS NULL \
     RETURNING o.id::text";

/// Whether a file may take the place of the one of its name (`x-upsert`), asked and done as the caller : the policies Storage
/// asks for are the ones of `INSERT … ON CONFLICT DO UPDATE … RETURNING`. Its insert has to be allowed though the name is
/// taken, its row read, and the row which is there updated. In two statements, as the index of the names differs between the
/// versions of Storage's schema : a name which is taken makes the first one do nothing, and the second one is for it.
pub(super) fn upsert_as_caller(row: &[Option<String>]) -> [(&'static str, Vec<Option<String>>); 2] {
    static INSERT: LazyLock<String> = LazyLock::new(|| format!("{NEW_ROW} ON CONFLICT DO NOTHING RETURNING id::text"));
    [(INSERT.as_str(), row.to_vec()), (OLD_ROW, row.to_vec())]
}

/// The id of the row which was written, of the answers of [`upsert_as_caller`]. None : a row is there which no policy lets the
/// caller update.
pub(super) fn upserted(answers: &[crate::engine::postgres::Rows]) -> Result<String> {
    answers.iter().find_map(|answer| answer.rows.first()?.first()?.clone()).ok_or_else(StorageError::refused_by_policy)
}

/// Writes the row of a file whose rights were checked before (a signed upload, a file of the settings) : its id.
async fn write_as_owner(context: &Context, row: &[Option<String>], upsert: bool) -> Result<String> {
    let id = id_of_row(row);
    let told = |error| match error {
        super::SqlError::Server(error) => StorageError::of_database(&error),
        super::SqlError::Unreachable(said) => StorageError::unexpected(said),
    };
    if !upsert {
        return context.sql_kept(NEW_ROW, row).await.map(|_| id).map_err(told);
    }
    let mut answers = Vec::with_capacity(2);
    for (sql, row) in upsert_as_caller(row) {
        answers.push(context.sql_kept(sql, &row).await.map_err(told)?);
        if answers.iter().any(|answer| !answer.rows.is_empty()) {
            break;
        }
    }
    upserted(&answers)
}

/// Writes the row of a new file as the caller : its id.
async fn insert_as_caller(context: &Context, caller: &Caller, row: Vec<Option<String>>) -> Result<String> {
    let id = id_of_row(&row);
    as_caller(context, caller, &[(NEW_ROW, row)]).await.map(|_| id)
}

/// Keeps an upload : the checks of the bucket, the row (as the caller, or as the owner of a signed upload), the bytes.
#[expect(clippy::too_many_arguments, reason = "what an upload is made of")]
pub(super) async fn store(
    context: &Context,
    caller: Option<&Caller>,
    bucket: &str,
    name: &str,
    asked: &Asked,
    upsert: bool,
    owner: Option<String>,
    with_id: bool,
) -> Result<Reply> {
    if super::storage_backend::place(bucket, name, "v").is_none() {
        return Err(invalid_key(name));
    }
    store_sent(context, caller, (bucket, name), &upload_of(asked)?, upsert, owner.as_deref(), with_id).await
}

/// [`store`], of an upload which is read already.
pub(super) async fn store_sent(
    context: &Context,
    caller: Option<&Caller>,
    (bucket, name): (&str, &str),
    sent: &Sent,
    upsert: bool,
    owner: Option<&str>,
    with_id: bool,
) -> Result<Reply> {
    let content = Content::Bytes(&sent.bytes);
    let kept = keep(context, caller, (bucket, name), sent, content, upsert, owner).await?;
    let mut answer = Map::new();
    answer.insert("Key".to_owned(), json!(format!("{bucket}/{name}")));
    if with_id {
        answer.insert("Id".to_owned(), json!(kept.id));
    }
    answer.insert("version".to_owned(), json!(kept.version));
    Ok(ok(&Value::Object(answer)))
}

/// A file which was kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Kept {
    /// The id of its row.
    pub(super) id: String,
    /// Its version.
    pub(super) version: String,
    /// The `ETag` of its bytes.
    pub(super) etag: String,
}

/// Keeps a file : the checks of the bucket, its bytes, its row (as the caller, or as the owner of a signed upload).
///
/// # Errors
///
/// A file the bucket does not take, one no policy lets the caller write, one which is there already when it may not take its place.
pub(super) async fn keep(
    context: &Context,
    caller: Option<&Caller>,
    (bucket, name): (&str, &str),
    sent: &Sent,
    content: Content<'_>,
    upsert: bool,
    owner: Option<&str>,
) -> Result<Kept> {
    if super::storage_backend::place(bucket, name, "v").is_none() {
        return Err(invalid_key(name));
    }
    may_hold(context, bucket, name, content.size(), &sent.kind).await?;
    let version = uuid::Uuid::new_v4().to_string();
    let metadata = metadata_of(sent, content);
    let row = row_of((bucket, name), owner, &metadata, &version, sent.metadata.as_ref());
    // The version which is replaced goes once the new one is kept.
    let previous = context
        .read(
            "SELECT version FROM storage.objects WHERE bucket_id = $1::text AND name = $2::text",
            &[Some(bucket.to_owned()), Some(name.to_owned())],
        )
        .await
        .ok()
        .and_then(|rows| rows.rows.first().and_then(|row| row.first().cloned().flatten()));
    // The bytes first, under their new version : a row is never there without them. A refused row takes them away.
    write_file(context, (bucket, name), &version, content, &sent.kind).await?;
    let written = match caller {
        Some(caller) if upsert => {
            as_caller(context, caller, &upsert_as_caller(&row)).await.and_then(|answers| upserted(&answers))
        }
        Some(caller) => insert_as_caller(context, caller, row).await,
        None => write_as_owner(context, &row, upsert).await,
    };
    let id = match written {
        Ok(id) => id,
        Err(error) => {
            forget_bytes(context, bucket, name, &version).await;
            return Err(error);
        }
    };
    if let Some(previous) = previous.filter(|previous| *previous != version) {
        forget_bytes(context, bucket, name, &previous).await;
    }
    let etag = metadata["eTag"].as_str().unwrap_or_default().to_owned();
    Ok(Kept { id, version, etag })
}

/// What a file is served with.
pub(super) struct Served {
    pub(super) version: String,
    pub(super) metadata: Value,
}

/// The row of an object, read as the caller (`None` : as the owner, for public files and signed links).
pub(super) async fn find_object(
    context: &Context,
    caller: Option<&Caller>,
    bucket: &str,
    name: &str,
) -> Result<Served> {
    static FILE: LazyLock<String> =
        LazyLock::new(|| format!("SELECT file.text FROM {NO_VERSIONS}, LATERAL ({CURRENT_ROW}) AS file"));
    let values = vec![Some(bucket.to_owned()), Some(name.to_owned())];
    let found = match caller {
        Some(caller) => json_of(&as_caller(context, caller, &[(&FILE, values)]).await?[0]),
        None => context.read_json(&FILE, &values).await.map_err(|error| StorageError::unexpected(error.to_string()))?,
    };
    found.map(Served::of).ok_or_else(StorageError::not_found)
}

/// All of a file's row an answer of the S3 protocol may need, read as the caller : `version`, `metadata`, `user_metadata`, and when it
/// was made and changed.
///
/// # Errors
///
/// No such file, or none the caller may see.
pub(super) async fn whole_row(context: &Context, caller: &Caller, bucket: &str, name: &str) -> Result<Value> {
    static ROW: LazyLock<String> = LazyLock::new(|| {
        format!(
            "SELECT file.text FROM {NO_VERSIONS}, LATERAL (SELECT json_build_object('version', o.version, 'metadata', o.metadata, \
             'user_metadata', to_jsonb(o) -> 'user_metadata', 'created_at', {}, 'updated_at', {})::text AS text \
             FROM storage.objects o WHERE o.bucket_id = $1::text AND o.name = $2::text AND archived_at IS NULL) AS file",
            js_time("o.created_at"),
            js_time("o.updated_at")
        )
    });
    let values = vec![Some(bucket.to_owned()), Some(name.to_owned())];
    json_of(&as_caller(context, caller, &[(&ROW, values)]).await?[0]).ok_or_else(StorageError::not_found)
}

/// The version of a file which is there now and what is known of it, beside [`NO_VERSIONS`].
const CURRENT_ROW: &str = "SELECT json_build_object('version', o.version, 'metadata', o.metadata)::text AS text \
     FROM storage.objects o WHERE o.bucket_id = $1::text AND o.name = $2::text AND archived_at IS NULL";

impl Served {
    /// Of the JSON of [`CURRENT_ROW`].
    fn of(row: Value) -> Self {
        let Value::Object(mut row) = row else { return Self { version: String::new(), metadata: Value::Null } };
        let version = row.get("version").and_then(Value::as_str).unwrap_or_default().to_owned();
        Self { version, metadata: row.remove("metadata").unwrap_or_default() }
    }
}

/// The row of a file of a public bucket, which anybody may read : the bucket and the file in one statement, as a page asks for many
/// pictures.
async fn find_public_object(context: &Context, bucket: &str, name: &str) -> Result<Served> {
    static FILE: LazyLock<String> = LazyLock::new(|| {
        format!(
            "SELECT b.public::text, (SELECT file.text FROM {NO_VERSIONS}, LATERAL ({CURRENT_ROW}) AS file) \
             FROM storage.buckets b WHERE b.id = $1::text"
        )
    });
    let rows = context
        .read(&FILE, &[Some(bucket.to_owned()), Some(name.to_owned())])
        .await
        .map_err(|error| StorageError::unexpected(error.to_string()))?;
    let mut row = rows.rows.into_iter().next().ok_or_else(StorageError::no_bucket)?.into_iter();
    if row.next().flatten().as_deref() != Some("true") {
        return Err(StorageError::no_bucket());
    }
    let file = row.next().flatten().ok_or_else(StorageError::not_found)?;
    serde_json::from_str(&file).map(Served::of).map_err(|error| StorageError::unexpected(error.to_string()))
}

/// Whether a request asks for one version of a file (`versionId`) : an older one is not kept, the file has one.
pub(super) fn of_version(asked: &Asked, served: Served) -> Result<Served> {
    let wanted = am_supabase::rest::parse::pairs(&asked.query).into_iter().find(|(name, _)| name == "versionId");
    match wanted {
        Some((_, version)) if version != served.version => Err(StorageError::not_found()),
        _ => Ok(served),
    }
}

/// `GET /object/{bucket}/{name}` (and `authenticated/`) : any file of a public bucket, one of another bucket as the caller.
async fn download(context: &Context, asked: &Asked, reader: Reader<'_>, rest: &str) -> Result<Reply> {
    let (bucket, name) = bucket_and_name(rest).ok_or_else(StorageError::not_found)?;
    let served = match reader {
        Reader::Nobody => find_public_object(context, &bucket, &name).await?,
        Reader::Caller(caller) => {
            let (_, _, public) = bucket_settings(context, &bucket).await?;
            find_object(context, (!public).then_some(caller), &bucket, &name).await?
        }
    };
    serve_file(context, &bucket, &name, &of_version(asked, served)?, asked, &disposition(asked)).await
}

/// `?download` of a file's address (supabase-js : `createSignedUrl(…, { download: true })`, `download('a.pdf')`) : the
/// browser saves the file instead of showing it, as storage-api's renderer says it. Empty : `attachment;` ; a name :
/// that name in UTF-8, percent-encoded (RFC 8187), and for a program which does not read that one, the name in ASCII.
pub(super) fn disposition(asked: &Asked) -> Vec<(&'static str, String)> {
    let pairs = am_supabase::rest::parse::pairs(&asked.query);
    let Some((_, name)) = pairs.iter().find(|(key, _)| key == "download") else { return Vec::new() };
    // (The answer to `HEAD` says it where Storage has no route of its own for it.)
    if asked.method == "HEAD" && !["/object/sign/", "/render/image/"].iter().any(|part| asked.path.contains(part)) {
        return Vec::new();
    }
    if name.is_empty() {
        return vec![("content-disposition", "attachment;".to_owned())];
    }
    let plain: String =
        name.chars().map(|c| if matches!(c, ' '..='~') && !matches!(c, '"' | '\\') { c } else { '_' }).collect();
    let is_token = |c: char| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c);
    let plain = if plain.chars().all(is_token) { plain } else { format!("\"{plain}\"") };
    let mut encoded = String::with_capacity(name.len());
    for byte in name.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'~' => {
                encoded.push(char::from(byte));
            }
            other => encoded.push_str(&format!("%{other:02X}")),
        }
    }
    vec![("content-disposition", format!("attachment; filename={plain}; filename*=UTF-8''{encoded}"))]
}

/// A bucket which is not public is not there for somebody without a key (`NoSuchBucket`).
pub(super) async fn public_bucket(context: &Context, bucket: &str) -> Result<()> {
    let (_, _, public) = bucket_settings(context, bucket).await?;
    if public { Ok(()) } else { Err(StorageError::no_bucket()) }
}

/// `GET /object/public/{bucket}/{name}` : any file of a public bucket.
async fn public_object(context: &Context, asked: &Asked, rest: &str) -> Result<Reply> {
    let (bucket, name) = bucket_and_name(rest).ok_or_else(StorageError::not_found)?;
    let served = of_version(asked, find_public_object(context, &bucket, &name).await?)?;
    serve_file(context, &bucket, &name, &served, asked, &disposition(asked)).await
}

/// `GET /object/info/{bucket}/{name}` (and `authenticated/`, `public/`) : what is known of a file.
async fn info(context: &Context, asked: &Asked, reader: Reader<'_>, rest: &str) -> Result<Reply> {
    let (bucket, name) = bucket_and_name(rest).ok_or_else(StorageError::not_found)?;
    let (_, _, public) = bucket_settings(context, &bucket).await?;
    let sql = format!(
        "SELECT json_build_object('id', o.id, 'name', o.name, 'version', o.version, 'bucket_id', o.bucket_id, \
         'size', (o.metadata->>'size')::bigint, 'content_type', o.metadata->>'mimetype', 'cache_control', o.metadata->>'cacheControl', \
         'content_encoding', o.metadata->>'contentEncoding', 'etag', o.metadata->>'eTag', 'metadata', o.user_metadata, \
         'last_modified', {}, 'created_at', {}, 'archived_at', o.archived_at, 'is_delete_marker', o.is_delete_marker, \
         'is_versioned', o.is_versioned)::text \
         FROM storage.objects o WHERE o.bucket_id = $1::text AND o.name = $2::text AND ($3::text IS NULL OR o.version = $3::text)",
        js_time("o.updated_at"),
        js_time("o.created_at")
    );
    let version = am_supabase::rest::parse::pairs(&asked.query).into_iter().find(|(name, _)| name == "versionId");
    let values = vec![Some(bucket), Some(name), version.map(|(_, version)| version)];
    let found = match reader {
        Reader::Caller(caller) if !public => json_of(&as_caller(context, caller, &[(&sql, values)]).await?[0]),
        Reader::Nobody if !public => return Err(StorageError::no_bucket()),
        _ => context.read_json(&sql, &values).await.map_err(|error| StorageError::unexpected(error.to_string()))?,
    };
    let found = found.ok_or_else(StorageError::not_found)?;
    let mut reply = ok(&found);
    for (header, field) in [("etag", "etag"), ("cache-control", "cache_control")] {
        if let Some(value) = found[field].as_str() {
            reply.headers.push((header.to_owned(), value.to_owned()));
        }
    }
    Ok(reply)
}

/// `POST /object/list/{bucket}` : the files and folders under a prefix, one level deep, as Storage lists them : by its
/// function `storage.search` of the database, called as the caller.
async fn list_objects(context: &Context, caller: &Caller, bucket: &str, body: &Map<String, Value>) -> Result<Reply> {
    let mut prefix = body.get("prefix").and_then(Value::as_str).unwrap_or_default().to_owned();
    if body.get("exactMatch").and_then(Value::as_bool) == Some(true) {
        return super::storage_pages::exact(context, caller, bucket, &prefix, body).await;
    }
    if !prefix.is_empty() && !prefix.ends_with('/') {
        prefix.push('/');
    }
    let mut search = body.get("search").and_then(Value::as_str).unwrap_or_default().to_owned();
    let number = |name: &str| body.get(name).and_then(Value::as_i64).filter(|number| *number > 0);
    let sort = |name: &str| body.get("sortBy").and_then(|sort| sort.get(name)).and_then(Value::as_str);
    let column = sort("column").unwrap_or("name");
    // By a time, the function compares with `ILIKE` ; by the name, letter by letter.
    if column != "name" {
        (prefix, search) = (like_literal(&prefix), like_literal(&search));
    }
    let levels = format!("{prefix}{search}").split('/').count();
    let shown = super::storage_pages::Shown::of(body);
    // (A schema of Storage which is older than versions has none of these two.)
    let versions = if shown.is_plain() { "" } else { ", $9::text, $10::text" };
    let sql = format!(
        "SELECT coalesce(json_agg(json_build_object('name', s.name, 'id', s.id, 'updated_at', {}, 'created_at', {}, \
             'last_accessed_at', {}, 'metadata', s.metadata, 'version', to_jsonb(s) -> 'version', \
             'archived_at', to_jsonb(s) -> 'archived_at', 'is_delete_marker', to_jsonb(s) -> 'is_delete_marker', \
             'is_versioned', to_jsonb(s) -> 'is_versioned')), '[]')::text \
         FROM storage.search($1::text, $2::text, $3::integer, $4::integer, $5::integer, $6::text, $7::text, $8::text{versions}) s",
        js_time("s.updated_at"),
        js_time("s.created_at"),
        js_time("s.last_accessed_at"),
    );
    let values = [
        prefix,
        bucket.to_owned(),
        number("limit").unwrap_or(100).to_string(),
        levels.to_string(),
        number("offset").unwrap_or(0).to_string(),
        search,
        column.to_owned(),
        if sort("order") == Some("desc") { "desc" } else { "asc" }.to_owned(),
    ];
    let mut values: Vec<Option<String>> = values.into_iter().map(Some).collect();
    if !shown.is_plain() {
        values.extend(shown.values());
    }
    let rows = as_caller(context, caller, &[(&sql, values)]).await?;
    Ok(ok(&json_of(&rows[0]).unwrap_or_else(|| json!([]))))
}

/// A text as itself in a pattern of `LIKE`.
pub(super) fn like_literal(text: &str) -> String {
    text.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

/// A file to delete : its name, and its version when only that one is to go.
pub(super) type Entry = (String, Option<String>);

/// `DELETE /object/{bucket}` `{ prefixes }` : the files the caller may delete go ; the answer lists them.
async fn remove(context: &Context, caller: &Caller, bucket: &str, body: &Map<String, Value>) -> Result<Reply> {
    let entry = |entry: &Value| -> Option<Entry> {
        match entry {
            Value::String(name) => Some((name.clone(), None)),
            entry => Some((entry["path"].as_str()?.to_owned(), Some(entry["versionId"].as_str()?.to_owned()))),
        }
    };
    let entries = body.get("prefixes").and_then(Value::as_array).into_iter().flatten().filter_map(entry).collect();
    Ok(ok(&json!(delete_as_caller(context, caller, bucket, entries).await?)))
}

/// `DELETE /object/{bucket}/{name}` : one file. A list leaves out what the caller may not delete, one file is refused.
async fn remove_one(context: &Context, caller: &Caller, asked: &Asked, rest: &str) -> Result<Reply> {
    let (bucket, name) = bucket_and_name(rest).ok_or_else(StorageError::not_found)?;
    let version = am_supabase::rest::parse::pairs(&asked.query)
        .into_iter()
        .find(|(name, _)| name == "versionId")
        .map(|(_, version)| version);
    if delete_as_caller(context, caller, &bucket, vec![(name.clone(), version)]).await?.is_empty() {
        of_version(asked, find_object(context, None, &bucket, &name).await?)?;
        return Err(StorageError::new(403, "Unauthorized", "Access denied", "AccessDenied"));
    }
    Ok(ok(&json!({ "message": "Successfully deleted" })))
}

/// Deletes the files the caller may delete, with their bytes : what went.
pub(super) async fn delete_as_caller(
    context: &Context,
    caller: &Caller,
    bucket: &str,
    entries: Vec<Entry>,
) -> Result<Vec<Value>> {
    let sql = format!(
        "WITH d AS (DELETE FROM storage.objects o USING jsonb_to_recordset($2::jsonb) AS gone(name text, version text) \
         WHERE o.bucket_id = $1::text AND o.name = gone.name AND (gone.version IS NULL OR o.version = gone.version) \
         RETURNING {} AS object, o.name, o.version) \
         SELECT coalesce(json_agg(d.object), '[]')::text FROM d",
        object_json()
    );
    let listed: Vec<Value> =
        entries.into_iter().map(|(name, version)| json!({ "name": name, "version": version })).collect();
    let values = vec![Some(bucket.to_owned()), Some(Value::Array(listed).to_string())];
    let rows = as_caller(context, caller, &[(&sql, values)]).await?;
    let Some(Value::Array(removed)) = json_of(&rows[0]) else { return Ok(Vec::new()) };
    for object in &removed {
        if let Some(name) = object.get("name").and_then(Value::as_str) {
            let version = object.get("version").and_then(Value::as_str).unwrap_or_default();
            forget_bytes(context, bucket, name, version).await;
        }
    }
    Ok(removed)
}

/// The version a body names of the file it is about (`sourceVersionId`), which has to be the one there is.
fn source_version(body: &Map<String, Value>, source: Served) -> Result<Served> {
    match body.get("sourceVersionId").and_then(Value::as_str) {
        Some(version) if version != source.version => Err(StorageError::not_found()),
        _ => Ok(source),
    }
}

/// The bucket a copy or a move goes to : the one of the file, unless the body names another.
fn target_bucket(body: &Map<String, Value>, bucket: &str) -> String {
    let named = body.get("destinationBucket").and_then(Value::as_str).filter(|bucket| !bucket.is_empty());
    named.unwrap_or(bucket).to_owned()
}

/// `POST /object/move` : a file gets another name (the update policy decides, for the row before and after).
async fn move_object(context: &Context, caller: &Caller, body: &Map<String, Value>) -> Result<Reply> {
    let text = |name: &str| body.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let (bucket, source, target) = (text("bucketId"), text("sourceKey"), text("destinationKey"));
    let target_bucket = target_bucket(body, &bucket);
    let version = uuid::Uuid::new_v4().to_string();
    if super::storage_backend::place(&target_bucket, &target, &version).is_none() {
        return Err(invalid_key(&target));
    }
    let old = source_version(body, find_object(context, Some(caller), &bucket, &source).await?)?;
    let moved_to = |id: &Value, version: &str| {
        let key = format!("{target_bucket}/{target}");
        ok(&json!({ "message": "Successfully moved", "Id": id, "Key": key, "version": version }))
    };
    if (&bucket, &source) == (&target_bucket, &target) {
        // To its own name : nothing changes, for who may change it. (`FOR UPDATE` asks the update policies too.)
        let sql =
            "SELECT to_json(id)::text FROM storage.objects WHERE bucket_id = $1::text AND name = $2::text FOR UPDATE";
        let rows = as_caller(context, caller, &[(sql, vec![Some(bucket), Some(source)])]).await?;
        return Ok(moved_to(&json_of(&rows[0]).ok_or_else(StorageError::not_found)?, &old.version));
    }
    if find_object(context, None, &target_bucket, &target).await.is_ok() {
        return Err(StorageError::already_there());
    }
    // (It is of who moved it then, as Storage writes it.)
    let sql = "UPDATE storage.objects SET bucket_id = $3::text, name = $4::text, version = $5::text, updated_at = now(), \
               owner = nullif($6::text, '')::uuid, owner_id = nullif($6::text, ''), metadata = metadata || jsonb_build_object('lastModified', to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"')) \
               WHERE bucket_id = $1::text AND name = $2::text RETURNING to_json(id)::text";
    // The bytes are copied under the new name first, and the row moved as the caller : a refused move takes the copy
    // away, a done one the old bytes. Bytes which were never brought over (a file of Supabase not pulled yet) stay
    // missing : the row moves still.
    let copied = copy_bytes(context, (&bucket, &source, &old), (&target_bucket, &target, &version)).await?;
    let moved = as_caller(
        context,
        caller,
        &[(
            sql,
            vec![
                Some(bucket.clone()),
                Some(source.clone()),
                Some(target_bucket.clone()),
                Some(target.clone()),
                Some(version.clone()),
                Some(caller.user_id().unwrap_or_default().to_owned()),
            ],
        )],
    )
    .await;
    let id = match moved.and_then(|rows| json_of(&rows[0]).ok_or_else(StorageError::not_found)) {
        Ok(id) => id,
        Err(error) => {
            if copied {
                forget_bytes(context, &target_bucket, &target, &version).await;
            }
            return Err(error);
        }
    };
    forget_bytes(context, &bucket, &source, &old.version).await;
    Ok(moved_to(&id, &version))
}

/// The metadata a copy is kept with : the one of the file, or what the request says of it (`copyMetadata: false`).
fn metadata_of_copy(source: &Value, body: &Map<String, Value>) -> Result<Value> {
    let mut metadata = source.clone();
    if body.get("copyMetadata").and_then(Value::as_bool) == Some(false) {
        let said = |name: &str| body.get("metadata").and_then(|metadata| metadata.get(name)).and_then(Value::as_str);
        for name in ["cacheControl", "mimetype"] {
            if let Some(value) = said(name) {
                metadata[name] = json!(value);
            }
        }
        if let Some(value) = said("contentEncoding") {
            match checks::encoding(value)? {
                Some(encoding) => metadata["contentEncoding"] = json!(encoding),
                None => {
                    metadata.as_object_mut().map(|metadata| metadata.remove("contentEncoding"));
                }
            }
        }
    }
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    metadata["lastModified"] = json!(now);
    Ok(metadata)
}

/// `POST /object/copy` : a new file with the bytes of another one (the insert policy decides ; with `x-upsert` it takes the
/// place of a file, as an upload does).
async fn copy_object(context: &Context, caller: &Caller, asked: &Asked, body: &Map<String, Value>) -> Result<Reply> {
    let text = |name: &str| body.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let (bucket, source, target) = (text("bucketId"), text("sourceKey"), text("destinationKey"));
    let target_bucket = target_bucket(body, &bucket);
    let version = uuid::Uuid::new_v4().to_string();
    if super::storage_backend::place(&target_bucket, &target, &version).is_none() {
        return Err(invalid_key(&target));
    }
    let old = source_version(body, find_object(context, Some(caller), &bucket, &source).await?)?;
    let upsert = asked.header("x-upsert").is_some_and(|value| value == "true");
    let of_the_app = if body.get("copyMetadata").and_then(Value::as_bool) == Some(false) {
        metadata_of_header(asked)
    } else {
        let sql = "SELECT user_metadata::text FROM storage.objects WHERE bucket_id = $1::text AND name = $2::text";
        let rows = as_caller(context, caller, &[(sql, vec![Some(bucket.clone()), Some(source.clone())])]).await?;
        json_of(&rows[0]).and_then(|metadata| metadata.as_object().cloned())
    };
    let metadata = metadata_of_copy(&old.metadata, body)?;
    let copy = Copy {
        from: (&bucket, &source, &old),
        to: (&target_bucket, &target),
        metadata: &metadata,
        of_the_app: of_the_app.as_ref(),
        upsert,
    };
    let id = copy_as_caller(context, caller, &copy, &version).await?;
    // (The answer shows the row, which the caller may have no policy to read : it is what they just wrote.)
    let sql = format!("SELECT {}::text FROM storage.objects o WHERE o.id = $1::uuid", object_json());
    let made = context.sql_json(&sql, &[Some(id)]).await.ok().flatten();
    let made = made.ok_or_else(|| StorageError::unexpected("the copy was not written"))?;
    let mut answer = Map::new();
    answer.insert("Key".to_owned(), json!(format!("{target_bucket}/{target}")));
    answer.insert("Id".to_owned(), made.get("id").cloned().unwrap_or(Value::Null));
    if let Value::Object(object) = made {
        answer.extend(object);
    }
    Ok(ok(&Value::Object(answer)))
}

/// A copy of a file.
pub(super) struct Copy<'a> {
    /// The bucket, the name and the version of the file.
    pub(super) from: (&'a str, &'a str, &'a Served),
    /// The bucket and the name of the copy.
    pub(super) to: (&'a str, &'a str),
    /// What is known of the copy.
    pub(super) metadata: &'a Value,
    /// What the app says of it.
    pub(super) of_the_app: Option<&'a Map<String, Value>>,
    /// Whether it may take the place of a file.
    pub(super) upsert: bool,
}

/// Makes a copy as the caller, under a version : the id of its row.
///
/// # Errors
///
/// No policy lets the caller write it, a file is there whose place it may not take.
pub(super) async fn copy_as_caller(
    context: &Context,
    caller: &Caller,
    copy: &Copy<'_>,
    version: &str,
) -> Result<String> {
    let (bucket, name) = copy.to;
    // Whether the caller may write there comes first : who may not is not told whether a file is there.
    may_write(context, caller, copy.to, copy.upsert, copy.metadata, copy.of_the_app).await?;
    let replaced = match find_object(context, None, bucket, name).await {
        Ok(_) if !copy.upsert => return Err(StorageError::already_there()),
        there => there.ok(),
    };
    // The bytes first, the row then (as the caller) : a refused copy takes the bytes away.
    let copied = copy_bytes(context, copy.from, (bucket, name, version)).await?;
    let mut row = row_of(copy.to, caller.user_id(), copy.metadata, version, copy.of_the_app);
    if copy.of_the_app.is_none() {
        // (A copy of a file without any, or one which leaves them behind, has none : NULL, where an upload writes `{}`.)
        row[6] = None;
    }
    let written = if copy.upsert {
        as_caller(context, caller, &upsert_as_caller(&row)).await.and_then(|answers| upserted(&answers))
    } else {
        insert_as_caller(context, caller, row).await
    };
    match written {
        Ok(_) => {
            if let Some(replaced) = replaced {
                forget_bytes(context, bucket, name, &replaced.version).await;
            }
        }
        Err(_) if copied => forget_bytes(context, bucket, name, version).await,
        Err(_) => {}
    }
    written
}

/// Copies the bytes of a version under another place : whether there were bytes to copy (a file of Supabase which
/// was not pulled yet has none).
async fn copy_bytes(context: &Context, from: (&str, &str, &Served), to: (&str, &str, &str)) -> Result<bool> {
    let kind = from.2.metadata.get("mimetype").and_then(Value::as_str).unwrap_or_default();
    match context.storage.copy((from.0, from.1, &from.2.version), to, kind).await {
        Ok(()) => Ok(true),
        Err(Unread::Missing) => Ok(false),
        Err(Unread::Failed(said)) => Err(StorageError::unexpected(said)),
    }
}

/// A token of a signed link : HS256 with the project's JWT secret, as Storage signs them.
fn signed_token(context: &Context, claims: Value) -> String {
    let Value::Object(claims) = claims else { return String::new() };
    am_crypto::jws::sign_hs256(&claims, context.keys.jwt_secret.as_bytes())
}

/// `POST /object/sign/{bucket}/{name}` `{ expiresIn }`, or `/object/sign/{bucket}` `{ expiresIn, paths }`.
async fn sign(context: &Context, asked: &Asked, caller: Result<Caller>, rest: &str, now: i64) -> Result<Reply> {
    let many = !rest.trim_end_matches('/').contains('/');
    let body = body_of(asked, if many { &checks::LINKS } else { &checks::LINK })?;
    let caller = &caller?;
    let expires = body.get("expiresIn").and_then(Value::as_i64).unwrap_or(1);
    let ends = now.checked_add(expires).filter(|ends| *ends < 9_007_199_254_740_991).ok_or_else(|| {
        let said = "Invalid Parameter expiresIn";
        StorageError::new(400, "InvalidParameter", said, "InvalidParameter")
    })?;
    // A link to a picture which is made smaller : what is done to it is signed with it.
    let (transformations, format) = render::of_a_link(context, &body);
    let version = body.get("versionId").and_then(Value::as_str).filter(|version| !version.is_empty());
    let link = |bucket: &str, name: &str| {
        let url = format!("{bucket}/{name}");
        let mut claims = json!({ "url": url, "scope": Scope::Download.name(), "iat": now, "exp": ends });
        if let Some(version) = version {
            claims["versionId"] = json!(version);
        }
        if let Some(format) = &format {
            claims["format"] = json!(format);
        }
        let place = match &transformations {
            Some(signed) => {
                claims["transformations"] = json!(signed);
                "/render/image/sign"
            }
            None => "/object/sign",
        };
        let token = signed_token(context, claims);
        format!("{place}/{}?token={token}", in_a_link(&url))
    };
    if many {
        let bucket = decoded(rest);
        let paths: Vec<&str> =
            body.get("paths").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        // Every name in one statement : a page asks for the links of all its pictures.
        let sql = "SELECT coalesce(json_agg(o.name), '[]')::text FROM storage.objects o WHERE o.bucket_id = $1::text \
                   AND o.name = ANY (SELECT jsonb_array_elements_text($2::jsonb))";
        let values = vec![Some(bucket.clone()), Some(json!(paths).to_string())];
        let there = json_of(&as_caller(context, caller, &[(sql, values)]).await?[0]).unwrap_or_default();
        let there: std::collections::HashSet<&str> =
            there.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let answers = paths.into_iter().map(|path| {
            if there.contains(path) {
                return json!({ "error": null, "path": path, "signedURL": link(&bucket, path) });
            }
            let said = "Either the object does not exist or you do not have access to it";
            json!({ "error": said, "path": path, "signedURL": null })
        });
        return Ok(ok(&Value::Array(answers.collect())));
    }
    let (bucket, name) = bucket_and_name(rest).ok_or_else(StorageError::not_found)?;
    let served = find_object(context, Some(caller), &bucket, &name).await?;
    if version.is_some_and(|version| version != served.version) {
        return Err(StorageError::not_found());
    }
    Ok(ok(&json!({ "signedURL": link(&bucket, &name) })))
}

/// A path as a link of Storage writes it : as it is, for the client to escape. (supabase-js does : a path which was escaped
/// here already would be escaped twice, and `a b.txt` never found.) What would end the path is escaped.
fn in_a_link(path: &str) -> String {
    path.replace('%', "%25").replace('?', "%3F").replace('#', "%23")
}

/// What the token of a signed link lets do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    /// The file is read.
    Download,
    /// One file is uploaded.
    Upload,
}

impl Scope {
    /// As a token says it (`scope`).
    const fn name(self) -> &'static str {
        match self {
            Self::Download => "download",
            Self::Upload => "upload",
        }
    }

    /// Whether the claims of a token let it : a link to read a file writes none, a link to upload one reads none. A token
    /// made before tokens said their scope is known by `upsert`, which the ones of uploads alone had.
    fn is_of(self, claims: &Map<String, Value>) -> bool {
        match claims.get("scope") {
            Some(scope) => scope.as_str() == Some(self.name()),
            None => claims.contains_key("upsert") == (self == Self::Upload),
        }
    }
}

/// The claims of a token of a signed link, checked : it lets do what is asked, and its `url` is the file asked for.
pub(super) fn checked_token(
    context: &Context,
    asked: &Asked,
    scope: Scope,
    url: &str,
    now: i64,
) -> Result<Map<String, Value>> {
    let token = am_supabase::rest::parse::pairs(&asked.query)
        .into_iter()
        .find(|(name, _)| name == "token")
        .map(|(_, value)| value)
        .ok_or_else(|| {
            StorageError::new(400, "Error", "querystring must have required property 'token'", "InvalidRequest")
        })?;
    claims_of_link(context, &token, scope, url, now)
}

/// The claims of a token of a signed link : see [`checked_token`].
fn claims_of_link(context: &Context, token: &str, scope: Scope, url: &str, now: i64) -> Result<Map<String, Value>> {
    let claims = am_crypto::jws::verify(
        token,
        &am_crypto::jws::Keys { secret: Some(context.keys.jwt_secret.as_bytes()), public: Vec::new() },
        now,
    )
    .map_err(|refused| match refused {
        am_crypto::jws::Refused::Expired => {
            StorageError::new(400, "InvalidJWT", "\"exp\" claim timestamp check failed", "InvalidJWT")
        }
        _ if token.split('.').count() != 3 => StorageError::new(400, "InvalidJWT", "Invalid Compact JWS", "InvalidJWT"),
        _ => StorageError::new(400, "InvalidJWT", "signature verification failed", "InvalidJWT"),
    })?;
    let invalid = |message: String| StorageError::new(400, "InvalidSignature", message, "InvalidSignature");
    if !scope.is_of(&claims) {
        return Err(invalid(format!("Token is not scoped for {}", scope.name())));
    }
    // (A token which never ends is none of ours.)
    if claims.get("url").and_then(Value::as_str) != Some(url) || !claims.get("exp").is_some_and(Value::is_number) {
        return Err(invalid("Invalid signature".to_owned()));
    }
    Ok(claims)
}

/// `GET /object/sign/{bucket}/{name}?token=` : a file whose link was signed.
async fn signed_object(context: &Context, asked: &Asked, rest: &str, now: i64) -> Result<Reply> {
    let (bucket, name) = bucket_and_name(rest).ok_or_else(StorageError::not_found)?;
    let claims = checked_token(context, asked, Scope::Download, &format!("{bucket}/{name}"), now)?;
    let served = find_object(context, None, &bucket, &name).await?;
    if claims.get("versionId").and_then(Value::as_str).is_some_and(|version| version != served.version) {
        return Err(StorageError::not_found());
    }
    let mut extra = vec![("expires", expires_of(&claims))];
    extra.extend(disposition(asked));
    serve_file(context, &bucket, &name, &served, asked, &extra).await
}

/// `POST /object/upload/sign/{bucket}/{name}` : a link to upload one file, without a key, for two hours. Only for a caller who
/// may write that file : its row is written as the caller, and rolled back. The upload itself asks no policy any more.
async fn sign_upload(context: &Context, caller: &Caller, rest: &str, asked: &Asked, now: i64) -> Result<Reply> {
    let (bucket, name) = bucket_and_name(rest).ok_or_else(|| invalid_key(""))?;
    let upsert = asked.header("x-upsert").is_some_and(|value| value == "true");
    // What the policies may ask of the file which will come, as the request says it.
    let mut metadata = json!({});
    if let Some(kind) = asked.header("content-type") {
        metadata["mimetype"] = json!(kind);
    }
    if let Some(length) = asked.header("content-length").and_then(|length| length.trim().parse::<u64>().ok()) {
        metadata["contentLength"] = json!(length);
    }
    let of_the_app = metadata_of_header(asked);
    may_write(context, caller, (&bucket, &name), upsert, &metadata, of_the_app.as_ref()).await?;
    let url = format!("{bucket}/{name}");
    let owner = caller.user_id().map_or(Value::Null, |id| json!(id));
    let token = signed_token(
        context,
        json!({ "owner": owner, "url": url, "upsert": upsert, "scope": Scope::Upload.name(), "iat": now, "exp": now + 7200 }),
    );
    Ok(ok(&json!({ "url": format!("/object/upload/sign/{}?token={token}", in_a_link(&url)), "token": token })))
}

/// `PUT /object/upload/sign/{bucket}/{name}?token=` : the upload a signed link allows, as its owner. No key is needed.
async fn signed_upload(context: &Context, asked: &Asked, rest: &str, now: i64) -> Result<Reply> {
    let (bucket, name) = bucket_and_name(rest).ok_or_else(|| invalid_key(""))?;
    let claims = checked_token(context, asked, Scope::Upload, &format!("{bucket}/{name}"), now)?;
    let owner = claims.get("owner").and_then(Value::as_str).map(str::to_owned);
    let upsert = claims.get("upsert").and_then(Value::as_bool).unwrap_or(false);
    store(context, None, &bucket, &name, asked, upsert, owner, false).await
}

/// What the token of a signed link to upload lets do : who owns the file, and whether it may take the place of one.
///
/// # Errors
///
/// A token of another file, or one whose time is over.
pub(super) fn upload_of_link(
    context: &Context,
    token: &str,
    (bucket, name): (&str, &str),
    now: i64,
) -> Result<(Option<String>, bool)> {
    let claims = claims_of_link(context, token, Scope::Upload, &format!("{bucket}/{name}"), now)?;
    let owner = claims.get("owner").and_then(Value::as_str).map(str::to_owned);
    Ok((owner, claims.get("upsert").and_then(Value::as_bool).unwrap_or(false)))
}

/// Whether the caller may write the file : its row inserted (or updated, for an upsert) as the caller, and rolled back. Asked
/// before the bytes come : by a resumable upload, and by a signed link to upload. `metadata` : what is known of the file, for
/// the policies which ask for it.
pub(super) async fn may_write(
    context: &Context,
    caller: &Caller,
    (bucket, name): (&str, &str),
    upsert: bool,
    metadata: &Value,
    of_the_app: Option<&Map<String, Value>>,
) -> Result<()> {
    let (settings, values) = super::storage_told::settings(context, caller).await?;
    let pool = context.pool().map_err(|error| StorageError::unexpected(error.message))?;
    let mut transaction =
        Transaction::open(pool, "BEGIN").await.map_err(|thrown| StorageError::unexpected(format!("{thrown:?}")))?;
    let row = row_of((bucket, name), caller.user_id(), metadata, "check", of_the_app);
    let upserts = upsert_as_caller(&row);
    let mut steps: Vec<(&str, &[Option<String>])> = vec![(settings, &values)];
    if upsert {
        steps.extend(upserts.iter().map(|(sql, row)| (*sql, row.as_slice())));
    } else {
        steps.push((NEW_ROW, &row));
    }
    let checked = transaction.run(&steps, false).await;
    transaction.rollback().await;
    let answers = checked.map_err(|failed| match failed {
        Failed::Statement(_, error) => StorageError::of_database(&error),
        Failed::Other(thrown) => StorageError::unexpected(format!("{thrown:?}")),
    })?;
    // (The first answer is the one of the settings.)
    if upsert { upserted(&answers[1..]).map(|_| ()) } else { Ok(()) }
}

/// The folder of the bytes of a project, for the panel and for `doctor`.
#[must_use]
pub fn folder(context: &Context) -> PathBuf {
    root_of(context)
}

/// Whether a path is inside the folder of the bytes.
#[must_use]
pub fn is_inside(root: &Path, path: &Path) -> bool {
    path.starts_with(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `?download` of a file's address, as storage-api's renderer answers it : empty, the browser saves the file ; a
    /// name, under that name, written as `encodeURIComponent` writes it ; none, nothing is said.
    #[test]
    fn a_file_asked_with_download_is_an_attachment() {
        let asking = |query: &str| Asked {
            method: "GET".to_owned(),
            path: "/storage/v1/object/sign/vault/a.pdf".to_owned(),
            query: query.to_owned(),
            headers: Vec::new(),
            body: Bytes::new(),
            remote: std::net::IpAddr::from([127, 0, 0, 1]),
        };
        assert!(disposition(&asking("token=t")).is_empty());
        assert_eq!(disposition(&asking("token=t&download=")), vec![("content-disposition", "attachment;".to_owned())]);
        assert_eq!(disposition(&asking("download")), vec![("content-disposition", "attachment;".to_owned())]);
        assert_eq!(
            disposition(&asking("token=t&download=My%20invoice%20(1).pdf")),
            vec![(
                "content-disposition",
                "attachment; filename=\"My invoice (1).pdf\"; filename*=UTF-8''My%20invoice%20%281%29.pdf".to_owned()
            )]
        );
        assert_eq!(
            disposition(&asking("download=r%C3%A9sum%C3%A9%2Bnotes.pdf")),
            vec![(
                "content-disposition",
                "attachment; filename=r_sum_+notes.pdf; filename*=UTF-8''r%C3%A9sum%C3%A9%2Bnotes.pdf".to_owned()
            )]
        );
    }

    #[test]
    fn sizes_are_read_with_their_units() {
        assert_eq!(size_of_text("50MiB"), Some(52_428_800));
        assert_eq!(size_of_text("1MB"), Some(1_000_000));
        assert_eq!(size_of_text("5242880"), Some(5_242_880));
        assert_eq!(size_of_text("2 GB"), Some(2_000_000_000));
        assert_eq!(size_of_text("lots"), None);
    }

    #[test]
    fn types_of_a_bucket_take_families() {
        let types = vec!["image/png".to_owned(), "image/webp".to_owned()];
        assert!(type_allowed(Some(&types), "image/png"));
        assert!(!type_allowed(Some(&types), "text/plain"));
        assert!(type_allowed(Some(&["image/*".to_owned()]), "image/jpeg; charset=binary"));
        assert!(type_allowed(None, "anything/at-all"));
    }

    #[test]
    fn paths_never_climb_out_of_the_folder() {
        assert_eq!(bucket_and_name("avatars/u1/avatar.png"), Some(("avatars".to_owned(), "u1/avatar.png".to_owned())));
        assert_eq!(bucket_and_name("avatars"), None);
    }

    /// supabase-js writes the path of a signed link into a URL itself : what it would escape is left to it.
    #[test]
    fn a_link_escapes_only_what_would_end_its_path() {
        assert_eq!(in_a_link("attachments/a b/plan.txt"), "attachments/a b/plan.txt");
        assert_eq!(in_a_link("a/100%.txt"), "a/100%25.txt");
        assert_eq!(in_a_link("a/what?#1.txt"), "a/what%3F%231.txt");
    }
}

#[cfg(test)]
#[path = "signed_upload_tests.rs"]
mod signed_upload_tests;

#[cfg(test)]
#[path = "storage_policies_tests.rs"]
mod storage_policies_tests;
