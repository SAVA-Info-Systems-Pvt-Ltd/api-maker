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
use serde_json::{Map, Value, json};
use sha2::Digest as _;

use super::keys::Caller;
use super::storage_backend::Unread;
use super::storage_serve::serve_file;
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

    fn no_bucket() -> Self {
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

    /// No policy lets the caller write the row of the file.
    pub(super) fn refused_by_policy() -> Self {
        Self::new(403, "Unauthorized", "new row violates row-level security policy", "AccessDenied")
    }

    /// A file of that name is there.
    fn already_there() -> Self {
        Self::new(409, "Duplicate", "The resource already exists", "KeyAlreadyExists")
    }

    /// The error of a statement the database refused : a policy, a duplicate, a value which is none of its type (a policy
    /// which casts a part of the name of a file, `(storage.foldername(name))[1]::uuid`), else the database's message.
    pub(super) fn of_database(error: &crate::engine::postgres::ServerError) -> Self {
        match error.code.as_str() {
            "42501" => Self::refused_by_policy(),
            "23505" => Self::already_there(),
            "23503" => Self::new(404, "InvalidRequest", "The related resource does not exist", "InvalidRequest"),
            "22P02" | "22007" | "22008" => {
                Self::new(400, "InvalidParameter", error.message.clone(), "InvalidParameter")
            }
            _ => Self::new(500, "internal", error.message.clone(), "DatabaseError"),
        }
    }
}

pub(super) type Result<T> = std::result::Result<T, StorageError>;

/// Answers a request of `/storage/v1`.
pub async fn handle(context: &Context, asked: &Asked, now: i64) -> Reply {
    match route(context, asked, now).await {
        Ok(reply) => reply,
        Err(error) => error.reply(),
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
}

/// The decoded path of a request after a prefix : (bucket, name).
fn bucket_and_name(rest: &str) -> Option<(String, String)> {
    let decoded = percent_encoding::percent_decode_str(rest).decode_utf8_lossy().into_owned();
    let (bucket, name) = decoded.split_once('/')?;
    (!bucket.is_empty() && !name.is_empty()).then(|| (bucket.to_owned(), name.to_owned()))
}

/// The settings statement of a transaction of Storage : the caller's role and claims, deletes allowed.
pub(super) fn settings_sql(caller: &Caller) -> (String, Vec<Option<String>>) {
    (
        "SELECT pg_catalog.set_config('role', $1, true), pg_catalog.set_config('request.jwt.claims', $2, true), \
         pg_catalog.set_config('storage.allow_delete_query', 'true', true), pg_catalog.set_config('request.method', $3, true)"
            .to_owned(),
        vec![Some(caller.role.clone()), Some(caller.claims_text()), Some("storage".to_owned())],
    )
}

/// Runs statements as the caller, in one transaction : the rows of each, committed.
pub(super) async fn as_caller(
    context: &Context,
    caller: &Caller,
    statements: &[(&str, Vec<Option<String>>)],
) -> Result<Vec<crate::engine::postgres::Rows>> {
    let mut watch = super::kept_answers::watch(context, statements.iter().map(|(sql, _)| *sql).collect()).await;
    let pool = context.pool().map_err(|error| StorageError::unexpected(error.message))?;
    let mut transaction =
        Transaction::open(pool, "BEGIN").await.map_err(|thrown| StorageError::unexpected(format!("{thrown:?}")))?;
    transaction.prepare_statements(context.keeps_prepared());
    let (settings, values) = settings_sql(caller);
    let mut all: Vec<(&str, &[Option<String>])> = vec![(settings.as_str(), &values)];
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
fn json_of(rows: &crate::engine::postgres::Rows) -> Option<Value> {
    let text = rows.rows.first()?.first()?.clone()?;
    serde_json::from_str(&text).ok()
}

/// A time of the database as JavaScript writes it : milliseconds, `Z`.
fn js_time(column: &str) -> String {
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
         'user_metadata', coalesce(o.user_metadata, '{{}}'::jsonb), 'archived_at', o.archived_at, 'is_delete_marker', o.is_delete_marker, \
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

/// The size limit of a body : a number, or a text with a unit.
fn limit_of(value: Option<&Value>) -> Option<i64> {
    match value? {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => size_of_text(text),
        _ => None,
    }
}

/// A JSON body.
fn body_of(asked: &Asked) -> Map<String, Value> {
    match serde_json::from_slice::<Value>(&asked.body) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

#[am_boxed::boxed]
async fn route(context: &Context, asked: &Asked, now: i64) -> Result<Reply> {
    let path = asked.path.strip_prefix("/storage/v1").unwrap_or(&asked.path).to_owned();
    let method = asked.method.as_str();
    // What needs no key : public files, signed links (to read a file, and to upload one), images.
    if let Some(rest) = path.strip_prefix("/object/public/") {
        return public_object(context, asked, rest).await;
    }
    if method == "GET"
        && let Some(rest) = path.strip_prefix("/object/sign/")
    {
        return signed_object(context, asked, rest, now).await;
    }
    if method == "PUT"
        && let Some(rest) = path.strip_prefix("/object/upload/sign/")
    {
        return signed_upload(context, asked, rest, now).await;
    }
    if path.starts_with("/render/image/") && !transformations_on(context) {
        // Images are not transformed unless the settings say so, as a local Supabase answers.
        return render(context, asked, Source::Public, "", now).await;
    }
    // Images, when the settings turn their transformations on : public ones and signed links need no key.
    if let Some(rest) = path.strip_prefix("/render/image/public/") {
        return render(context, asked, Source::Public, rest, now).await;
    }
    if let Some(rest) = path.strip_prefix("/render/image/sign/") {
        return render(context, asked, Source::Signed, rest, now).await;
    }
    // What a client of TUS asks before it uploads : no key needed.
    if method == "OPTIONS" && (path == "/upload/resumable" || path.starts_with("/upload/resumable/")) {
        return Ok(super::resumable::capabilities());
    }
    let caller =
        context.keys.caller_storage(asked.header("apikey"), asked.header("authorization"), now).map_err(|error| {
            let mut refused = StorageError::new(403, "Unauthorized", error.message, "AccessDenied");
            refused.http = 400;
            refused
        })?;
    // Resumable uploads (TUS 1.0.0).
    if path == "/upload/resumable" || path.starts_with("/upload/resumable/") {
        let id = path.strip_prefix("/upload/resumable").unwrap_or_default().trim_start_matches('/');
        return Ok(super::resumable::handle(context, &caller, asked, id).await);
    }
    match (method, path.as_str()) {
        ("GET", "/bucket") => list_buckets(context, &caller).await,
        ("POST", "/bucket") => create_bucket(context, &caller, &body_of(asked)).await,
        ("POST", "/object/move") => move_object(context, &caller, &body_of(asked)).await,
        ("POST", "/object/copy") => copy_object(context, &caller, &body_of(asked)).await,
        _ => {
            if let Some(rest) = path.strip_prefix("/bucket/") {
                return bucket_route(context, &caller, method, rest, &body_of(asked)).await;
            }
            if let Some(bucket) = path.strip_prefix("/object/list/") {
                return list_objects(context, &caller, bucket, &body_of(asked)).await;
            }
            if let Some(rest) =
                path.strip_prefix("/object/info/").or_else(|| path.strip_prefix("/object/info/authenticated/"))
            {
                return info(context, &caller, rest).await;
            }
            if method == "POST"
                && let Some(rest) = path.strip_prefix("/object/upload/sign/")
            {
                return sign_upload(context, &caller, rest, asked, now).await;
            }
            if method == "POST"
                && let Some(rest) = path.strip_prefix("/object/sign/")
            {
                return sign(context, &caller, rest, &body_of(asked), now).await;
            }
            if let Some(rest) = path.strip_prefix("/object/authenticated/") {
                return download(context, &caller, rest, asked).await;
            }
            if let Some(rest) = path.strip_prefix("/render/image/authenticated/") {
                return render(context, asked, Source::Caller(&caller), rest, now).await;
            }
            if let Some(rest) = path.strip_prefix("/object/") {
                return match method {
                    "POST" | "PUT" => upload(context, &caller, asked, rest, method == "PUT").await,
                    "GET" | "HEAD" => download(context, &caller, rest, asked).await,
                    "DELETE" if !rest.contains('/') => remove(context, &caller, rest, &body_of(asked)).await,
                    "DELETE" => remove_one(context, &caller, rest).await,
                    _ => Err(StorageError::new(404, "Not Found", "Route not found", "InvalidRequest")),
                };
            }
            Err(StorageError::new(404, "Not Found", format!("Route {method}:{path} not found"), "InvalidRequest"))
        }
    }
}

fn ok(body: &Value) -> Reply {
    Reply::json(200, body)
}

async fn list_buckets(context: &Context, caller: &Caller) -> Result<Reply> {
    let sql =
        format!("SELECT coalesce(json_agg({} ORDER BY b.name), '[]')::text FROM storage.buckets b", bucket_json(true));
    let rows = as_caller(context, caller, &[(&sql, Vec::new())]).await?;
    Ok(ok(&json_of(&rows[0]).unwrap_or_else(|| json!([]))))
}

async fn create_bucket(context: &Context, caller: &Caller, body: &Map<String, Value>) -> Result<Reply> {
    let id = body.get("id").or_else(|| body.get("name")).and_then(Value::as_str).unwrap_or_default().to_owned();
    if id.is_empty() || id.contains('/') {
        return Err(StorageError::new(400, "Invalid Input", "Bucket name invalid", "InvalidBucketName"));
    }
    let name = body.get("name").and_then(Value::as_str).unwrap_or(&id).to_owned();
    let public = body.get("public").and_then(Value::as_bool).unwrap_or(false);
    let limit = limit_of(body.get("file_size_limit"));
    let types = body.get("allowed_mime_types").filter(|types| !types.is_null()).map(Value::to_string);
    let sql = "INSERT INTO storage.buckets (id, name, owner, owner_id, public, file_size_limit, allowed_mime_types) \
               VALUES ($1::text, $2::text, nullif($3::text, '')::uuid, nullif($3::text, ''), $4::boolean, $5::bigint, \
               CASE WHEN $6::text IS NULL THEN NULL ELSE ARRAY(SELECT jsonb_array_elements_text($6::jsonb)) END)";
    let owner = caller.user_id().unwrap_or_default().to_owned();
    let result = as_caller(
        context,
        caller,
        &[(
            sql,
            vec![
                Some(id),
                Some(name.clone()),
                Some(owner),
                Some(public.to_string()),
                limit.map(|limit| limit.to_string()),
                types,
            ],
        )],
    )
    .await;
    match result {
        Ok(_) => Ok(ok(&json!({ "name": name }))),
        Err(error) if error.code == "KeyAlreadyExists" => {
            Err(StorageError::new(409, "Duplicate", "The resource already exists", "BucketAlreadyExists"))
        }
        Err(error) => Err(error),
    }
}

async fn bucket_route(
    context: &Context,
    caller: &Caller,
    method: &str,
    rest: &str,
    body: &Map<String, Value>,
) -> Result<Reply> {
    let (id, action) = match rest.split_once('/') {
        Some((id, action)) => (id.to_owned(), Some(action)),
        None => (rest.to_owned(), None),
    };
    match (method, action) {
        ("GET", None) => {
            let sql = format!("SELECT {}::text FROM storage.buckets b WHERE b.id = $1::text", bucket_json(false));
            let rows = as_caller(context, caller, &[(&sql, vec![Some(id)])]).await?;
            json_of(&rows[0]).map(|bucket| ok(&bucket)).ok_or_else(StorageError::no_bucket)
        }
        ("PUT", None) => {
            let public = body.get("public").and_then(Value::as_bool);
            let limit = limit_of(body.get("file_size_limit"));
            let types = body
                .get("allowed_mime_types")
                .map(|types| if types.is_null() { "null".to_owned() } else { types.to_string() });
            let sql = "UPDATE storage.buckets SET public = coalesce($2::boolean, public), \
                       file_size_limit = CASE WHEN $3::bigint IS NULL THEN file_size_limit ELSE $3::bigint END, \
                       allowed_mime_types = CASE WHEN $4::text IS NULL THEN allowed_mime_types WHEN $4::text = 'null' THEN NULL \
                         ELSE ARRAY(SELECT jsonb_array_elements_text($4::jsonb)) END, updated_at = now() \
                       WHERE id = $1::text RETURNING id";
            let rows = as_caller(
                context,
                caller,
                &[(
                    sql,
                    vec![Some(id), public.map(|value| value.to_string()), limit.map(|limit| limit.to_string()), types],
                )],
            )
            .await?;
            if rows[0].rows.is_empty() {
                return Err(StorageError::no_bucket());
            }
            Ok(ok(&json!({ "message": "Successfully updated" })))
        }
        ("POST", Some("empty")) => {
            let sql = "DELETE FROM storage.objects WHERE bucket_id = $1::text RETURNING name, version";
            let rows = as_caller(context, caller, &[(sql, vec![Some(id.clone())])]).await?;
            for row in &rows[0].rows {
                if let Some(Some(name)) = row.first() {
                    let version = row.get(1).cloned().flatten().unwrap_or_default();
                    forget_bytes(context, &id, name, &version).await;
                }
            }
            Ok(ok(&json!({ "message": "Empty bucket has been queued. Completion may take up to an hour." })))
        }
        ("DELETE", None) => {
            let count = as_caller(
                context,
                caller,
                &[("SELECT count(*)::text FROM storage.objects WHERE bucket_id = $1::text", vec![Some(id.clone())])],
            )
            .await?;
            let held: i64 = count[0]
                .rows
                .first()
                .and_then(|row| row.first().cloned().flatten())
                .and_then(|text| text.parse().ok())
                .unwrap_or(0);
            if held > 0 {
                return Err(StorageError::new(
                    409,
                    "Bucket not empty",
                    "The bucket you tried to delete is not empty",
                    "BucketNotEmpty",
                ));
            }
            let rows = as_caller(
                context,
                caller,
                &[("DELETE FROM storage.buckets WHERE id = $1::text RETURNING id", vec![Some(id.clone())])],
            )
            .await?;
            if rows[0].rows.is_empty() {
                return Err(StorageError::no_bucket());
            }
            if let Err(said) = context.storage.remove_bucket(&id).await {
                tracing::warn!(bucket = %id, %said, "the bytes of a bucket of Storage which went were not removed");
            }
            Ok(ok(&json!({ "message": "Successfully deleted" })))
        }
        _ => Err(StorageError::new(404, "Not Found", "Route not found", "InvalidRequest")),
    }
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
            // As the Supabase CLI types an upload : text in UTF-8 says so.
            let kind = match crate::system::external::sent::mime_of(&upload.key) {
                Some(text) if text.starts_with("text/") || text == "application/json" => {
                    format!("{text}; charset=utf-8")
                }
                Some(kind) => kind.to_owned(),
                None => "application/octet-stream".to_owned(),
            };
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

/// The global size limit of uploads : `[storage] file_size_limit`.
pub(super) fn global_limit(context: &Context) -> i64 {
    context.project.text("storage.file_size_limit").and_then(size_of_text).unwrap_or(50 * 1024 * 1024)
}

/// The metadata Storage keeps of a file.
fn metadata_of(bytes: &[u8], kind: &str, cache: &str) -> Value {
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    json!({
        "eTag": format!("\"{}\"", hex::encode(md5::Md5::digest(bytes))),
        "size": bytes.len(),
        "mimetype": kind,
        "cacheControl": cache,
        "lastModified": now,
        "contentLength": bytes.len(),
        "httpStatusCode": 200,
    })
}

/// The bytes and the type of an upload : the body, or the file of a form of several parts.
fn upload_parts(asked: &Asked) -> (Bytes, String, String) {
    let kind = asked.header("content-type").unwrap_or("application/octet-stream").to_owned();
    let cache = asked.header("cache-control").unwrap_or("no-cache").to_owned();
    if kind.starts_with("multipart/form-data")
        && let Some((bytes, part_kind, part_cache)) = first_file_of_form(&asked.body, &kind)
    {
        let cache = part_cache.map_or_else(|| "no-cache".to_owned(), |seconds| format!("max-age={seconds}"));
        return (bytes, part_kind, cache);
    }
    (asked.body.clone(), kind, cache)
}

/// The file of a form of several parts (`multipart/form-data`) : its bytes, its type, and its `cacheControl` field.
fn first_file_of_form(body: &[u8], kind: &str) -> Option<(Bytes, String, Option<String>)> {
    let boundary = kind.split(';').find_map(|part| part.trim().strip_prefix("boundary="))?.trim_matches('"');
    let marker = format!("--{boundary}");
    let text = body;
    let mut file: Option<(Bytes, String)> = None;
    let mut cache = None;
    let mut start = 0;
    let positions: Vec<usize> = find_all(text, marker.as_bytes());
    for window in positions.windows(2) {
        let part = &text[window[0] + marker.len()..window[1]];
        let part = part.strip_prefix(b"\r\n").unwrap_or(part);
        let Some(split) = find_all(part, b"\r\n\r\n").first().copied() else { continue };
        let head = String::from_utf8_lossy(&part[..split]).to_ascii_lowercase();
        let mut content = &part[split + 4..];
        content = content.strip_suffix(b"\r\n").unwrap_or(content);
        if head.contains("filename=") || file.is_none() && head.contains("name=\"\"") {
            let part_kind = head
                .lines()
                .find_map(|line| line.strip_prefix("content-type:"))
                .map_or_else(|| "application/octet-stream".to_owned(), |kind| kind.trim().to_owned());
            file = Some((Bytes::copy_from_slice(content), part_kind));
        } else if head.contains("name=\"cachecontrol\"") {
            cache = Some(String::from_utf8_lossy(content).trim().to_owned());
        }
        start = window[1];
    }
    let _ = start;
    file.map(|(bytes, kind)| (bytes, kind, cache))
}

fn find_all(haystack: &[u8], needle: &[u8]) -> Vec<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return Vec::new();
    }
    (0..=haystack.len() - needle.len()).filter(|at| &haystack[*at..*at + needle.len()] == needle).collect()
}

/// The error of a name which is no place for bytes.
fn invalid_key() -> StorageError {
    StorageError::new(400, "Invalid Input", "The object name is invalid", "InvalidKey")
}

/// Writes the bytes of a version.
async fn write_file(
    context: &Context,
    bucket: &str,
    name: &str,
    version: &str,
    bytes: &[u8],
    kind: &str,
) -> Result<()> {
    if super::storage_backend::place(bucket, name, version).is_none() {
        return Err(invalid_key());
    }
    context.storage.write(bucket, name, version, bytes, kind).await.map_err(StorageError::unexpected)
}

/// `POST` / `PUT /object/{bucket}/{name}` : an upload, as the caller (the insert policy decides ; `x-upsert` or `PUT`
/// replaces, the update policy then decides too).
async fn upload(context: &Context, caller: &Caller, asked: &Asked, rest: &str, put: bool) -> Result<Reply> {
    let (bucket, name) = bucket_and_name(rest)
        .ok_or_else(|| StorageError::new(400, "Invalid Input", "The object name is invalid", "InvalidKey"))?;
    let upsert = put || asked.header("x-upsert").is_some_and(|value| value == "true");
    let owner = caller.user_id().map(str::to_owned);
    store(context, Some(caller), &bucket, &name, asked, upsert, owner, true).await
}

/// The row of a new file, as its caller writes it : bucket, name, owner, metadata, version, and its id, made here. PostgreSQL asks for
/// a policy to read a row as soon as a statement gives it back (`RETURNING`), and an upload to Storage needs the one for
/// its insert alone.
pub(super) const NEW_ROW: &str = "INSERT INTO storage.objects (id, bucket_id, name, owner, owner_id, metadata, version, user_metadata) \
     VALUES ($6::uuid, $1::text, $2::text, nullif($3::text, '')::uuid, nullif($3::text, ''), $4::jsonb, $5::text, '{}'::jsonb)";

/// Where the rows of `storage.objects` are read from beside a condition which names `archived_at` alone : Storage's schemas before the
/// versions of files have no such column, and it is NULL there. (`to_jsonb(o) ->> 'archived_at'` says the same, and makes a
/// JSON of the whole row for it.)
const NO_VERSIONS: &str = "(SELECT NULL::timestamptz AS archived_at) AS no_versions";

/// The current row of a name, written over with what [`NEW_ROW`] is given ; never the one that statement just made.
const OLD_ROW: &str = "UPDATE storage.objects o SET metadata = $4::jsonb, version = $5::text, owner = nullif($3::text, '')::uuid, \
     owner_id = nullif($3::text, ''), updated_at = now(), last_accessed_at = now() \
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
    let id = row.last().cloned().flatten().unwrap_or_default();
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
    let id = row.last().cloned().flatten().unwrap_or_default();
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
    let (bytes, kind, cache) = upload_parts(asked);
    let (limit, types, _) = bucket_settings(context, bucket).await?;
    let most = limit.unwrap_or(i64::MAX).min(global_limit(context));
    if bytes.len() as i64 > most {
        return Err(StorageError::new(
            413,
            "Payload too large",
            "The object exceeded the maximum allowed size",
            "EntityTooLarge",
        ));
    }
    if !type_allowed(types.as_deref(), &kind) {
        return Err(StorageError::new(
            415,
            "invalid_mime_type",
            format!("mime type {kind} is not supported"),
            "InvalidMimeType",
        ));
    }
    let version = uuid::Uuid::new_v4().to_string();
    let metadata = metadata_of(&bytes, &kind, &cache);
    let row = vec![
        Some(bucket.to_owned()),
        Some(name.to_owned()),
        Some(owner.unwrap_or_default()),
        Some(metadata.to_string()),
        Some(version.clone()),
        Some(uuid::Uuid::new_v4().to_string()),
    ];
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
    write_file(context, bucket, name, &version, &bytes, &kind).await?;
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
    let key = format!("{bucket}/{name}");
    let mut answer = Map::new();
    answer.insert("Key".to_owned(), json!(key));
    if with_id {
        answer.insert("Id".to_owned(), json!(id));
    }
    answer.insert("version".to_owned(), json!(version));
    Ok(ok(&Value::Object(answer)))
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

/// `GET /object/{bucket}/{name}` (and `authenticated/`) : as the caller.
async fn download(context: &Context, caller: &Caller, rest: &str, asked: &Asked) -> Result<Reply> {
    let (bucket, name) = bucket_and_name(rest).ok_or_else(StorageError::not_found)?;
    let served = find_object(context, Some(caller), &bucket, &name).await?;
    serve_file(context, &bucket, &name, &served, asked, &disposition(asked)).await
}

/// `?download` of a file's address (supabase-js : `createSignedUrl(…, { download: true })`, `download('a.pdf')`) : the
/// browser saves the file instead of showing it, as storage-api's renderer says it. Empty : `attachment;` ; a name :
/// that name in UTF-8, percent-encoded (RFC 8187), and for a program which does not read that one, the name in ASCII.
fn disposition(asked: &Asked) -> Vec<(&'static str, String)> {
    let pairs = am_supabase::rest::parse::pairs(&asked.query);
    let Some((_, name)) = pairs.iter().find(|(key, _)| key == "download") else { return Vec::new() };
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
async fn public_bucket(context: &Context, bucket: &str) -> Result<()> {
    let (_, _, public) = bucket_settings(context, bucket).await?;
    if public { Ok(()) } else { Err(StorageError::no_bucket()) }
}

/// `GET /object/public/{bucket}/{name}` : any file of a public bucket.
async fn public_object(context: &Context, asked: &Asked, rest: &str) -> Result<Reply> {
    let (bucket, name) = bucket_and_name(rest).ok_or_else(StorageError::not_found)?;
    let served = find_public_object(context, &bucket, &name).await?;
    serve_file(context, &bucket, &name, &served, asked, &disposition(asked)).await
}

/// `GET /object/info/{bucket}/{name}`.
async fn info(context: &Context, caller: &Caller, rest: &str) -> Result<Reply> {
    let (bucket, name) = bucket_and_name(rest).ok_or_else(StorageError::not_found)?;
    let sql = format!(
        "SELECT json_build_object('id', o.id, 'name', o.name, 'version', o.version, 'bucket_id', o.bucket_id, \
         'size', (o.metadata->>'size')::bigint, 'content_type', o.metadata->>'mimetype', 'cache_control', o.metadata->>'cacheControl', \
         'content_encoding', o.metadata->>'contentEncoding', 'etag', o.metadata->>'eTag', 'metadata', coalesce(o.user_metadata, '{{}}'::jsonb), \
         'last_modified', {}, 'created_at', {}, 'archived_at', o.archived_at, 'is_delete_marker', o.is_delete_marker, 'is_versioned', o.is_versioned)::text \
         FROM storage.objects o WHERE o.bucket_id = $1::text AND o.name = $2::text",
        js_time("o.updated_at"),
        js_time("o.created_at")
    );
    let rows = as_caller(context, caller, &[(&sql, vec![Some(bucket), Some(name)])]).await?;
    let found = json_of(&rows[0]).ok_or_else(StorageError::not_found)?;
    let mut reply = ok(&found);
    if let Some(etag) = found.get("etag").and_then(Value::as_str) {
        reply.headers.push(("etag".to_owned(), etag.to_owned()));
    }
    Ok(reply)
}

/// `POST /object/list/{bucket}` : the files and folders under a prefix, one level deep, as Storage lists them : by its
/// function `storage.search` of the database, called as the caller.
async fn list_objects(context: &Context, caller: &Caller, bucket: &str, body: &Map<String, Value>) -> Result<Reply> {
    let mut prefix = body.get("prefix").and_then(Value::as_str).unwrap_or_default().to_owned();
    if !prefix.is_empty() && !prefix.ends_with('/') {
        prefix.push('/');
    }
    let mut search = body.get("search").and_then(Value::as_str).unwrap_or_default().to_owned();
    let number = |name: &str| body.get(name).and_then(Value::as_i64).filter(|number| *number > 0);
    let sort = |name: &str| body.get("sortBy").and_then(|sort| sort.get(name)).and_then(Value::as_str);
    let column = sort("column")
        .filter(|column| matches!(*column, "updated_at" | "created_at" | "last_accessed_at"))
        .unwrap_or("name");
    // By a time, the function compares with `ILIKE` ; by the name, letter by letter.
    if column != "name" {
        (prefix, search) = (like_literal(&prefix), like_literal(&search));
    }
    let levels = format!("{prefix}{search}").split('/').count();
    let sql = format!(
        "SELECT coalesce(json_agg(json_build_object('name', s.name, 'id', s.id, 'updated_at', {}, 'created_at', {}, \
             'last_accessed_at', {}, 'metadata', s.metadata, 'version', to_jsonb(s) -> 'version', \
             'archived_at', to_jsonb(s) -> 'archived_at', 'is_delete_marker', to_jsonb(s) -> 'is_delete_marker', \
             'is_versioned', to_jsonb(s) -> 'is_versioned')), '[]')::text \
         FROM storage.search($1::text, $2::text, $3::integer, $4::integer, $5::integer, $6::text, $7::text, $8::text) s",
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
    let rows = as_caller(context, caller, &[(&sql, values.into_iter().map(Some).collect())]).await?;
    Ok(ok(&json_of(&rows[0]).unwrap_or_else(|| json!([]))))
}

/// A text as itself in a pattern of `LIKE`.
fn like_literal(text: &str) -> String {
    text.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

/// `DELETE /object/{bucket}` `{ prefixes }` : the files the caller may delete go ; the answer lists them.
async fn remove(context: &Context, caller: &Caller, bucket: &str, body: &Map<String, Value>) -> Result<Reply> {
    let names: Vec<String> = body
        .get("prefixes")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();
    Ok(ok(&json!(delete_as_caller(context, caller, bucket, names).await?)))
}

/// `DELETE /object/{bucket}/{name}` : one file. A list leaves out what the caller may not delete, one file is refused.
async fn remove_one(context: &Context, caller: &Caller, rest: &str) -> Result<Reply> {
    let (bucket, name) = bucket_and_name(rest).ok_or_else(StorageError::not_found)?;
    if delete_as_caller(context, caller, &bucket, vec![name.clone()]).await?.is_empty() {
        find_object(context, None, &bucket, &name).await?;
        return Err(StorageError::new(403, "Unauthorized", "Access denied", "AccessDenied"));
    }
    Ok(ok(&json!({ "message": "Successfully deleted" })))
}

/// Deletes the files the caller may delete, with their bytes : what went.
async fn delete_as_caller(context: &Context, caller: &Caller, bucket: &str, names: Vec<String>) -> Result<Vec<Value>> {
    let sql = format!(
        "WITH d AS (DELETE FROM storage.objects o WHERE o.bucket_id = $1::text \
         AND o.name = ANY (SELECT jsonb_array_elements_text($2::jsonb)) RETURNING {} AS object, o.name, o.version) \
         SELECT coalesce(json_agg(d.object), '[]')::text FROM d",
        object_json()
    );
    let rows =
        as_caller(context, caller, &[(&sql, vec![Some(bucket.to_owned()), Some(Value::from(names).to_string())])])
            .await?;
    let Some(Value::Array(removed)) = json_of(&rows[0]) else { return Ok(Vec::new()) };
    for object in &removed {
        if let Some(name) = object.get("name").and_then(Value::as_str) {
            let version = object.get("version").and_then(Value::as_str).unwrap_or_default();
            forget_bytes(context, bucket, name, version).await;
        }
    }
    Ok(removed)
}

/// `POST /object/move` : a file gets another name (the update policy decides, for the row before and after).
async fn move_object(context: &Context, caller: &Caller, body: &Map<String, Value>) -> Result<Reply> {
    let text = |name: &str| body.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let (bucket, source, target) = (text("bucketId"), text("sourceKey"), text("destinationKey"));
    let target_bucket =
        body.get("destinationBucket").and_then(Value::as_str).map_or_else(|| bucket.clone(), str::to_owned);
    let version = uuid::Uuid::new_v4().to_string();
    if super::storage_backend::place(&target_bucket, &target, &version).is_none() {
        return Err(invalid_key());
    }
    let old = find_object(context, Some(caller), &bucket, &source).await?;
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

/// `POST /object/copy` : a new file with the bytes of another one (the insert policy decides).
async fn copy_object(context: &Context, caller: &Caller, body: &Map<String, Value>) -> Result<Reply> {
    let text = |name: &str| body.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let (bucket, source, target) = (text("bucketId"), text("sourceKey"), text("destinationKey"));
    let target_bucket =
        body.get("destinationBucket").and_then(Value::as_str).map_or_else(|| bucket.clone(), str::to_owned);
    let old = find_object(context, Some(caller), &bucket, &source).await?;
    let version = uuid::Uuid::new_v4().to_string();
    let owner = caller.user_id().unwrap_or_default().to_owned();
    let mut metadata = old.metadata.clone();
    if let Value::Object(map) = &mut metadata {
        map.insert(
            "lastModified".to_owned(),
            json!(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
        );
    }
    if super::storage_backend::place(&target_bucket, &target, &version).is_none() {
        return Err(invalid_key());
    }
    // The bytes first, the row then (as the caller) : a refused copy takes the bytes away.
    let copied = copy_bytes(context, (&bucket, &source, &old), (&target_bucket, &target, &version)).await?;
    let row = vec![
        Some(target_bucket.clone()),
        Some(target.clone()),
        Some(owner),
        Some(metadata.to_string()),
        Some(version.clone()),
        Some(uuid::Uuid::new_v4().to_string()),
    ];
    let made = match insert_as_caller(context, caller, row).await {
        // (The answer shows the row, which the caller may have no policy to read : it is what they just wrote.)
        Ok(id) => {
            let sql = format!("SELECT {}::text FROM storage.objects o WHERE o.id = $1::uuid", object_json());
            let found = context.sql_json(&sql, &[Some(id)]).await;
            found.ok().flatten().ok_or_else(|| StorageError::unexpected("the copy was not written"))?
        }
        Err(error) => {
            if copied {
                forget_bytes(context, &target_bucket, &target, &version).await;
            }
            return Err(error);
        }
    };
    let mut answer = Map::new();
    answer.insert("Key".to_owned(), json!(format!("{target_bucket}/{target}")));
    answer.insert("Id".to_owned(), made.get("id").cloned().unwrap_or(Value::Null));
    if let Value::Object(object) = made {
        for (key, value) in object {
            answer.insert(key, value);
        }
    }
    Ok(ok(&Value::Object(answer)))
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
async fn sign(context: &Context, caller: &Caller, rest: &str, body: &Map<String, Value>, now: i64) -> Result<Reply> {
    let expires = body.get("expiresIn").and_then(Value::as_i64).unwrap_or(60).max(1);
    // A link to a transformed image : its transformations are signed with it, as Storage signs them.
    let transformations = body
        .get("transform")
        .and_then(Value::as_object)
        .filter(|_| transformations_on(context))
        .map(Transform::of_object)
        .transpose()?
        .map(|transform| transform.signed());
    let link = |bucket: &str, name: &str| {
        let url = format!("{bucket}/{name}");
        let mut claims = json!({ "url": url, "scope": Scope::Download.name(), "iat": now, "exp": now + expires });
        let place = match &transformations {
            Some(signed) => {
                claims["transformations"] = json!(signed);
                "/render/image/sign"
            }
            None => "/object/sign",
        };
        let token = signed_token(context, claims);
        format!("{place}/{}?token={token}", encode_path(&url))
    };
    if let Some(paths) = body.get("paths").and_then(Value::as_array) {
        let bucket = percent_encoding::percent_decode_str(rest.trim_end_matches('/')).decode_utf8_lossy().into_owned();
        let mut answers = Vec::new();
        for path in paths.iter().filter_map(Value::as_str) {
            match find_object(context, Some(caller), &bucket, path).await {
                Ok(_) => answers.push(json!({ "error": null, "path": path, "signedURL": link(&bucket, path) })),
                Err(_) => answers.push(json!({
                    "error": "Either the object does not exist or you do not have access to it",
                    "path": path,
                    "signedURL": null,
                })),
            }
        }
        return Ok(ok(&Value::Array(answers)));
    }
    let (bucket, name) = bucket_and_name(rest).ok_or_else(StorageError::not_found)?;
    find_object(context, Some(caller), &bucket, &name).await?;
    Ok(ok(&json!({ "signedURL": link(&bucket, &name) })))
}

/// A path written into a URL : each piece escaped, the `/` kept.
fn encode_path(path: &str) -> String {
    const PIECE: &percent_encoding::AsciiSet =
        &percent_encoding::NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~');
    path.split('/')
        .map(|piece| percent_encoding::utf8_percent_encode(piece, PIECE).to_string())
        .collect::<Vec<_>>()
        .join("/")
}

/// What the token of a signed link lets do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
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
fn checked_token(context: &Context, asked: &Asked, scope: Scope, url: &str, now: i64) -> Result<Map<String, Value>> {
    let token = am_supabase::rest::parse::pairs(&asked.query)
        .into_iter()
        .find(|(name, _)| name == "token")
        .map(|(_, value)| value)
        .ok_or_else(|| {
            StorageError::new(400, "Error", "querystring must have required property 'token'", "InvalidRequest")
        })?;
    let claims = am_crypto::jws::verify(
        &token,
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
    let expires = claims
        .get("exp")
        .and_then(Value::as_i64)
        .and_then(|exp| chrono::DateTime::from_timestamp(exp, 0))
        .map(|time| time.format("%a, %d %b %Y %H:%M:%S GMT").to_string())
        .unwrap_or_default();
    let mut extra = vec![("expires", expires)];
    extra.extend(disposition(asked));
    serve_file(context, &bucket, &name, &served, asked, &extra).await
}

/// `POST /object/upload/sign/{bucket}/{name}` : a link to upload one file, without a key, for two hours. Only for a caller who
/// may write that file : its row is written as the caller, and rolled back. The upload itself asks no policy any more.
async fn sign_upload(context: &Context, caller: &Caller, rest: &str, asked: &Asked, now: i64) -> Result<Reply> {
    let (bucket, name) = bucket_and_name(rest).ok_or_else(invalid_key)?;
    let upsert = asked.header("x-upsert").is_some_and(|value| value == "true");
    super::resumable::may_write(context, caller, &bucket, &name, upsert).await?;
    let url = format!("{bucket}/{name}");
    let owner = caller.user_id().map_or(Value::Null, |id| json!(id));
    let token = signed_token(
        context,
        json!({ "owner": owner, "url": url, "upsert": upsert, "scope": Scope::Upload.name(), "iat": now, "exp": now + 7200 }),
    );
    Ok(ok(&json!({ "url": format!("/object/upload/sign/{}?token={token}", encode_path(&url)), "token": token })))
}

/// `PUT /object/upload/sign/{bucket}/{name}?token=` : the upload a signed link allows, as its owner. No key is needed.
async fn signed_upload(context: &Context, asked: &Asked, rest: &str, now: i64) -> Result<Reply> {
    let (bucket, name) = bucket_and_name(rest).ok_or_else(invalid_key)?;
    let claims = checked_token(context, asked, Scope::Upload, &format!("{bucket}/{name}"), now)?;
    let owner = claims.get("owner").and_then(Value::as_str).map(str::to_owned);
    let upsert = claims.get("upsert").and_then(Value::as_bool).unwrap_or(false);
    store(context, None, &bucket, &name, asked, upsert, owner, false).await
}

/// Whether the settings turn the transformations of images on (`[storage.image_transformation] enabled`).
fn transformations_on(context: &Context) -> bool {
    context.project.flag("storage.image_transformation.enabled").unwrap_or(false)
}

/// Where a transformed image is read from.
enum Source<'a> {
    /// A file of a public bucket.
    Public,
    /// A link whose token says the file and its transformations.
    Signed,
    /// As the caller : the policies decide.
    Caller(&'a Caller),
}

/// The transformations of an image, as `/render/image` takes them (`width`, `height`, `resize`, `quality`,
/// `format`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Transform {
    width: Option<u32>,
    height: Option<u32>,
    resize: am_images::Resize,
    quality: Option<u8>,
    /// `origin` : the format of the file ; else WebP for a browser which takes it.
    origin: bool,
}

/// The widest and highest image Storage makes.
const MOST_SIDE: u32 = 2500;

impl Transform {
    /// From the parameters of a request, or of a signed token (`width:100,height:100,resize:cover`).
    fn of_pairs<'a>(pairs: impl Iterator<Item = (&'a str, &'a str)>) -> Result<Self> {
        let invalid = |what: &str| StorageError::new(400, "InvalidRequest", what.to_owned(), "InvalidRequest");
        // Without `resize`, Storage covers the box.
        let mut transform = Self { resize: am_images::Resize::Cover, ..Self::default() };
        let side = |value: &str, name: &str| -> Result<Option<u32>> {
            if value.is_empty() {
                return Ok(None);
            }
            match value.parse::<u32>() {
                Ok(0) => Ok(None),
                Ok(side) if side <= MOST_SIDE => Ok(Some(side)),
                _ => Err(invalid(&format!("{name} must be a number from 1 to {MOST_SIDE}"))),
            }
        };
        for (name, value) in pairs {
            match name {
                "width" => transform.width = side(value, "width")?,
                "height" => transform.height = side(value, "height")?,
                "resize" => {
                    transform.resize = match value {
                        "" | "cover" => am_images::Resize::Cover,
                        "contain" => am_images::Resize::Fit,
                        "fill" => am_images::Resize::Fill,
                        _ => return Err(invalid("resize must be cover, contain or fill")),
                    };
                }
                "quality" if !value.is_empty() => match value.parse::<u8>() {
                    Ok(quality) if (20..=100).contains(&quality) => transform.quality = Some(quality),
                    _ => return Err(invalid("quality must be a number from 20 to 100")),
                },
                "format" => transform.origin = value == "origin",
                _ => {}
            }
        }
        Ok(transform)
    }

    /// From the `transform` of a request to sign a link.
    fn of_object(object: &Map<String, Value>) -> Result<Self> {
        let texts: Vec<(String, String)> = object
            .iter()
            .map(|(name, value)| (name.clone(), value.as_str().map_or_else(|| value.to_string(), str::to_owned)))
            .collect();
        Self::of_pairs(texts.iter().map(|(name, value)| (name.as_str(), value.as_str())))
    }

    /// The transformations a signed token carries : `height:100,width:200,resize:cover,quality:80,format:origin`.
    fn signed(&self) -> String {
        let mut parts = Vec::new();
        if let Some(height) = self.height {
            parts.push(format!("height:{height}"));
        }
        if let Some(width) = self.width {
            parts.push(format!("width:{width}"));
        }
        parts.push(format!(
            "resize:{}",
            match self.resize {
                am_images::Resize::Cover => "cover",
                am_images::Resize::Fit => "contain",
                am_images::Resize::Fill => "fill",
            }
        ));
        if let Some(quality) = self.quality {
            parts.push(format!("quality:{quality}"));
        }
        if self.origin {
            parts.push("format:origin".to_owned());
        }
        parts.join(",")
    }

    /// The options of the encoder : WebP for a browser which takes it unless the format of the file is asked for.
    fn options(&self, accepts_webp: bool) -> am_images::Options {
        am_images::Options {
            max_width: self.width,
            max_height: self.height,
            quality: self.quality.unwrap_or(80),
            resize: self.resize,
            target: if !self.origin && accepts_webp { am_images::Target::Webp } else { am_images::Target::Keep },
            ..am_images::Options::default()
        }
    }
}

/// `GET /render/image/{public|authenticated|sign}/{bucket}/{name}` : an image transformed as the parameters (or the
/// signed token) say, read from the cache of transformed images when it was made already. A file which is no image
/// this engine reads (SVG, an animation) is answered as Storage answers it : an error.
async fn render(context: &Context, asked: &Asked, source: Source<'_>, rest: &str, now: i64) -> Result<Reply> {
    if !transformations_on(context) {
        let path = asked.path.strip_prefix("/storage/v1").unwrap_or(&asked.path);
        let shown = if asked.query.is_empty() { path.to_owned() } else { format!("{path}?{}", asked.query) };
        let mut reply = Reply::json(
            404,
            &json!({ "statusCode": "404", "error": "Not Found", "message": format!("Route {}:{shown} not found", asked.method), "code": "InvalidRequest" }),
        );
        reply.headers = vec![("content-type".to_owned(), "application/json".to_owned())];
        return Ok(reply);
    }
    let (bucket, name) = bucket_and_name(rest).ok_or_else(StorageError::not_found)?;
    let pairs = am_supabase::rest::parse::pairs(&asked.query);
    let (served, transform) = match source {
        Source::Public => {
            public_bucket(context, &bucket).await?;
            let transform = Transform::of_pairs(pairs.iter().map(|(name, value)| (name.as_str(), value.as_str())))?;
            (find_object(context, None, &bucket, &name).await?, transform)
        }
        Source::Caller(caller) => {
            let transform = Transform::of_pairs(pairs.iter().map(|(name, value)| (name.as_str(), value.as_str())))?;
            (find_object(context, Some(caller), &bucket, &name).await?, transform)
        }
        Source::Signed => {
            let claims = checked_token(context, asked, Scope::Download, &format!("{bucket}/{name}"), now)?;
            let signed = claims.get("transformations").and_then(Value::as_str).unwrap_or_default().to_owned();
            let transform = Transform::of_pairs(signed.split(',').filter_map(|pair| pair.split_once(':')))?;
            (find_object(context, None, &bucket, &name).await?, transform)
        }
    };
    let accepts_webp = asked.header("accept").is_some_and(|accept| accept.contains("image/webp"));
    let options = transform.options(accepts_webp);
    let key = format!("{bucket}/{name}/{}/{}", served.version, serde_json::to_string(&options).unwrap_or_default());
    let cached = root_of(context).join(".render").join(hex::encode(sha2::Sha256::digest(key.as_bytes())));
    let (bytes, format) = if let Ok(bytes) = tokio::fs::read(&cached).await {
        let format = am_images::Format::of(&bytes);
        (bytes, format)
    } else {
        let original = read_bytes(context, &bucket, &name, &served.version).await?;
        let made = crate::tools::tools()
            .compress(original, &options)
            .await
            .map_err(|unavailable| StorageError::unexpected(unavailable.0))?
            .map_err(|refused| StorageError::new(400, "InvalidImage", refused.to_string(), "InvalidRequest"))?;
        if let Some(parent) = cached.parent() {
            let _ = tokio::fs::create_dir_all(parent).await;
        }
        let _ = tokio::fs::write(&cached, &made.bytes).await;
        (made.bytes, made.format)
    };
    let cache = served.metadata.get("cacheControl").and_then(Value::as_str).unwrap_or("no-cache").to_owned();
    Ok(Reply {
        status: 200,
        headers: vec![
            ("content-type".to_owned(), format.mime().to_owned()),
            ("cache-control".to_owned(), cache),
            ("x-robots-tag".to_owned(), "none".to_owned()),
        ],
        body: Bytes::from(if asked.method == "HEAD" { Vec::new() } else { bytes }),
    })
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
        assert_eq!(encode_path("attachments/a b/plan.txt"), "attachments/a%20b/plan.txt");
    }

    #[test]
    fn a_form_of_several_parts_gives_its_file() {
        let body = b"--XYZ\r\nContent-Disposition: form-data; name=\"cacheControl\"\r\n\r\n3600\r\n--XYZ\r\nContent-Disposition: form-data; name=\"\"; filename=\"a.txt\"\r\nContent-Type: text/plain\r\n\r\nhello\r\n--XYZ--\r\n";
        let (bytes, kind, cache) = first_file_of_form(body, "multipart/form-data; boundary=XYZ").expect("a file");
        assert_eq!(&bytes[..], b"hello");
        assert_eq!(kind, "text/plain");
        assert_eq!(cache.as_deref(), Some("3600"));
    }
}

/// The transformations of images, and the files they are made of. The live tests need a database with Storage's schema
/// (`AM_TEST_SUPABASE_DB`) : else they do nothing.
#[cfg(test)]
mod render_tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn the_parameters_of_a_transformation_are_read_as_storage_reads_them() {
        let read = |query: &str| {
            let pairs = am_supabase::rest::parse::pairs(query);
            Transform::of_pairs(pairs.iter().map(|(name, value)| (name.as_str(), value.as_str())))
        };
        let plain = read("width=100&height=50").unwrap();
        assert_eq!((plain.width, plain.height, plain.resize), (Some(100), Some(50), am_images::Resize::Cover));
        assert_eq!(read("width=100&resize=contain").unwrap().resize, am_images::Resize::Fit);
        assert_eq!(read("height=10&resize=fill&quality=55").unwrap().quality, Some(55));
        assert!(read("format=origin").unwrap().origin);
        for wrong in ["width=-1", "width=2501", "height=x", "resize=stretch", "quality=10", "quality=101"] {
            assert!(read(wrong).is_err(), "{wrong}");
        }
        // Signed with the link, read back the same.
        let signed = read("width=100&height=50&resize=fill&quality=70&format=origin").unwrap();
        let text = signed.signed();
        assert_eq!(text, "height:50,width:100,resize:fill,quality:70,format:origin");
        let back = Transform::of_pairs(text.split(',').filter_map(|pair| pair.split_once(':'))).unwrap();
        assert_eq!(back, signed);
        // WebP for a browser which takes it, unless the format of the file is asked for.
        assert_eq!(plain.options(true).target, am_images::Target::Webp);
        assert_eq!(plain.options(false).target, am_images::Target::Keep);
        assert_eq!(signed.options(true).target, am_images::Target::Keep);
    }

    /// A project of a scratch database with transformations on, and a public bucket.
    async fn project(url: &str) -> (tempfile::TempDir, Arc<Context>, String) {
        let folder = tempfile::tempdir().unwrap();
        let own = folder.path().join("api_maker");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(
            own.join("config.toml"),
            format!("[project]\nname = \"render\"\n\n[db]\nurl = \"{url}\"\n\n[storage.image_transformation]\nenabled = true\n"),
        )
        .unwrap();
        let context = Arc::new(Context::of_folder(&own, &|_| None).unwrap());
        let bucket = format!("imgs{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        let made = handle(
            &context,
            &asked(
                &context,
                "POST",
                "/storage/v1/bucket",
                "",
                json!({ "id": bucket, "public": true }).to_string().into_bytes(),
                "application/json",
            ),
            now(),
        )
        .await;
        assert_eq!(made.status, 200, "{}", String::from_utf8_lossy(&made.body));
        (folder, context, bucket)
    }

    fn now() -> i64 {
        chrono::Utc::now().timestamp()
    }

    fn asked(context: &Context, method: &str, path: &str, query: &str, body: Vec<u8>, kind: &str) -> Asked {
        Asked {
            method: method.to_owned(),
            path: path.to_owned(),
            query: query.to_owned(),
            headers: vec![
                ("apikey".to_owned(), context.keys.service_role_key.clone()),
                ("authorization".to_owned(), format!("Bearer {}", context.keys.service_role_key)),
                ("content-type".to_owned(), kind.to_owned()),
            ],
            body: Bytes::from(body),
            remote: std::net::IpAddr::from([127, 0, 0, 1]),
        }
    }

    /// A photo of 400 × 200 pixels, as a PNG.
    fn png() -> Vec<u8> {
        include_bytes!("testdata/photo.png").to_vec()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_image_is_transformed_as_the_request_says() {
        let Ok(url) = std::env::var("AM_TEST_SUPABASE_DB") else { return };
        let (_folder, context, bucket) = project(&url).await;
        let upload = asked(&context, "POST", &format!("/storage/v1/object/{bucket}/photo.png"), "", png(), "image/png");
        let stored = handle(&context, &upload, now()).await;
        assert_eq!(stored.status, 200, "{}", String::from_utf8_lossy(&stored.body));
        let size = |reply: &Reply| {
            let info = am_images::info(&reply.body).expect("an image");
            (info.format, info.width, info.height)
        };
        // Public, cover by default : the box, cut around the middle.
        let mut public = asked(
            &context,
            "GET",
            &format!("/storage/v1/render/image/public/{bucket}/photo.png"),
            "width=100&height=100",
            Vec::new(),
            "",
        );
        public.headers.clear();
        let reply = handle(&context, &public, now()).await;
        assert_eq!(reply.status, 200, "{}", String::from_utf8_lossy(&reply.body));
        assert_eq!(size(&reply), (am_images::Format::Png, 100, 100));
        assert!(reply.headers.iter().any(|(name, value)| name == "content-type" && value == "image/png"));
        // contain and fill.
        public.query = "width=100&height=100&resize=contain".to_owned();
        assert_eq!(size(&handle(&context, &public, now()).await), (am_images::Format::Png, 100, 50));
        public.query = "width=80&height=60&resize=fill".to_owned();
        assert_eq!(size(&handle(&context, &public, now()).await), (am_images::Format::Png, 80, 60));
        // WebP for a browser which takes it, unless the format of the file is asked for.
        public.query = "width=100".to_owned();
        public.headers.push(("accept".to_owned(), "image/avif,image/webp,*/*".to_owned()));
        assert_eq!(size(&handle(&context, &public, now()).await), (am_images::Format::Webp, 100, 50));
        public.query = "width=100&format=origin".to_owned();
        assert_eq!(size(&handle(&context, &public, now()).await).0, am_images::Format::Png);
        // The same transformation again is read from the cache.
        let cached = std::fs::read_dir(root_of(&context).join(".render")).map(Iterator::count).unwrap_or(0);
        assert!(cached >= 4, "{cached}");
        // Wrong parameters, a file which is not there.
        public.query = "width=9999".to_owned();
        assert_eq!(handle(&context, &public, now()).await.status, 400);
        public.path = format!("/storage/v1/render/image/public/{bucket}/none.png");
        public.query = "width=10".to_owned();
        assert_eq!(handle(&context, &public, now()).await.status, 400, "Storage answers 400 with statusCode 404");
        // As the caller.
        let authenticated = asked(
            &context,
            "GET",
            &format!("/storage/v1/render/image/authenticated/{bucket}/photo.png"),
            "height=20",
            Vec::new(),
            "",
        );
        assert_eq!(size(&handle(&context, &authenticated, now()).await), (am_images::Format::Png, 40, 20));
        // A signed link carries its transformations.
        let sign = asked(
            &context,
            "POST",
            &format!("/storage/v1/object/sign/{bucket}/photo.png"),
            "",
            json!({ "expiresIn": 60, "transform": { "width": 30, "height": 10, "resize": "fill" } })
                .to_string()
                .into_bytes(),
            "application/json",
        );
        let signed = handle(&context, &sign, now()).await;
        let link: Value = serde_json::from_slice(&signed.body).unwrap();
        let link = link["signedURL"].as_str().expect("a link").to_owned();
        assert!(link.starts_with(&format!("/render/image/sign/{bucket}/photo.png?token=")), "{link}");
        let (path, query) = link.split_once('?').unwrap();
        let mut follow = asked(&context, "GET", &format!("/storage/v1{path}"), query, Vec::new(), "");
        follow.headers.clear();
        assert_eq!(size(&handle(&context, &follow, now()).await), (am_images::Format::Png, 30, 10));
        // A text is no image : Storage's error.
        let text = asked(
            &context,
            "POST",
            &format!("/storage/v1/object/{bucket}/note.txt"),
            "",
            b"hello".to_vec(),
            "text/plain",
        );
        assert_eq!(handle(&context, &text, now()).await.status, 200);
        public.path = format!("/storage/v1/render/image/public/{bucket}/note.txt");
        let refused = handle(&context, &public, now()).await;
        assert_eq!(refused.status, 400, "{}", String::from_utf8_lossy(&refused.body));
    }
}

#[cfg(test)]
#[path = "signed_upload_tests.rs"]
mod signed_upload_tests;

#[cfg(test)]
#[path = "storage_policies_tests.rs"]
mod storage_policies_tests;
