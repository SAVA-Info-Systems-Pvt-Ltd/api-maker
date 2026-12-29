//! Resumable uploads of Storage : TUS 1.0.0 at `/storage/v1/upload/resumable`, as supabase-js's guide and
//! `tus-js-client` speak it (the extensions `creation`, `creation-with-upload`, `creation-defer-length`, `termination`,
//! `expiration`). The answers are the ones of storage-api, whose TUS server is `@tus/server`.
//!
//! - `POST` makes an upload : `Upload-Length` (or `Upload-Defer-Length: 1`, and the length with a later `PATCH`),
//!   `Upload-Metadata` (`bucketName`, `objectName`, `contentType`, `cacheControl`, `contentEncoding`, and `metadata`, the JSON
//!   the app gives the file, each in Base64), `x-upsert`. The bucket, its size limit and its types are checked, and whether
//!   the caller may write the file (the insert of its row, rolled back : the policies of `storage.objects` decide). `201`
//!   with its `Location`. The first bytes may come with it.
//! - `PATCH` adds bytes at `Upload-Offset` (`409` when it is not where the upload is) ; the last ones make the file,
//!   as an upload of Storage makes it ([`super::storage::store`]), and the answer names it (`Supabase-Object-Id`).
//! - `HEAD` says how far the upload is ; `DELETE` forgets it ; `OPTIONS` says what this server takes.
//!
//! Who has a signed link to upload (`createSignedUploadUrl`) uploads at `/upload/resumable/sign` with its token in `x-signature`,
//! without a key.
//!
//! An upload is kept in `data/storage/.uploads/<id>/` (what it is, and its bytes so far) for a day.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::keys::Caller;
use super::storage::{self, StorageError, bucket_settings, global_limit, may_hold, root_of, store_sent};
use super::storage_checks::encoding;
use super::storage_form::{Upload as Sent, metadata_of_text};
use super::{Asked, Context, Reply};

/// The version of TUS.
const VERSION: &str = "1.0.0";
/// The extensions of TUS this server has.
const EXTENSIONS: &str = "creation,creation-with-upload,creation-defer-length,termination,expiration";
/// How long an upload is kept.
const KEPT_FOR: chrono::Duration = chrono::Duration::hours(24);
/// The headers a browser may read of an answer.
const EXPOSED: &str = "Authorization, Content-Type, Location, Tus-Extension, Tus-Max-Size, Tus-Resumable, Tus-Version, \
     Upload-Concat, Upload-Defer-Length, Upload-Length, Upload-Metadata, Upload-Offset, Upload-Expires, X-HTTP-Method-Override, \
     X-Requested-With, X-Forwarded-Host, X-Forwarded-Proto, Forwarded, Tus-Complete, Supabase-Object-Id, Supabase-Object-Version-Id";
/// The type of the bytes of a `PATCH`.
const BYTES: &str = "application/offset+octet-stream";

/// Who uploads.
#[derive(Debug, Clone)]
pub(super) enum By {
    /// Somebody with a key.
    Caller(Caller),
    /// Whoever has the token of a signed link to upload (`x-signature`).
    Link(Option<String>),
}

/// An upload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Upload {
    bucket: String,
    name: String,
    /// How many bytes it will have. None : nobody said it yet.
    #[serde(default)]
    length: Option<u64>,
    offset: u64,
    content_type: String,
    cache_control: String,
    #[serde(default)]
    encoding: Option<String>,
    /// What the app says of the file, a JSON object.
    #[serde(default)]
    of_the_app: Option<String>,
    upsert: bool,
    /// When it is forgotten, in seconds.
    expires: i64,
    /// `Upload-Metadata` as it is told.
    metadata: String,
    /// The file it became : its id and its version.
    #[serde(default)]
    done: Option<(String, String)>,
}

/// A refusal of the TUS server itself.
fn refused(status: u16, said: &str) -> StorageError {
    StorageError::of_http(status, "TusError", said, "TusError")
}

/// The answer of TUS : its status, its headers, the `Tus-Resumable` of every answer.
fn tus(status: u16, headers: Vec<(&str, String)>, body: &str) -> Reply {
    let mut all = vec![
        ("tus-resumable".to_owned(), VERSION.to_owned()),
        ("access-control-allow-origin".to_owned(), "*".to_owned()),
        ("access-control-expose-headers".to_owned(), EXPOSED.to_owned()),
    ];
    all.extend(headers.into_iter().map(|(name, value)| (name.to_owned(), value)));
    if status != 204 {
        all.push(("content-type".to_owned(), "text/plain;charset=UTF-8".to_owned()));
    }
    Reply { status, headers: all, body: Bytes::from(body.to_owned()) }
}

/// `OPTIONS` : what this server takes.
#[must_use]
pub fn capabilities(context: &Context) -> Reply {
    tus(
        204,
        vec![
            ("tus-version", VERSION.to_owned()),
            ("tus-extension", EXTENSIONS.to_owned()),
            ("tus-max-size", global_limit(context).to_string()),
            ("access-control-allow-methods", "POST, HEAD, PATCH, OPTIONS, DELETE".to_owned()),
            ("access-control-max-age", "86400".to_owned()),
            (
                "access-control-allow-headers",
                "Authorization, Content-Type, Location, Tus-Extension, Tus-Max-Size, Tus-Resumable, Tus-Version, Upload-Concat, \
                 Upload-Defer-Length, Upload-Length, Upload-Metadata, Upload-Offset, X-HTTP-Method-Override, X-Requested-With, \
                 X-Forwarded-Host, X-Forwarded-Proto, Forwarded, Authorization, X-Upsert, Upload-Expires, ApiKey, x-signature"
                    .to_owned(),
            ),
        ],
        "",
    )
}

/// The folder of the uploads.
fn uploads_of(context: &Context) -> PathBuf {
    root_of(context).join(".uploads")
}

/// The folder of one upload : `None` for an id which is none of this server's.
fn folder_of(context: &Context, id: &str) -> Option<PathBuf> {
    (!id.is_empty() && id.len() <= 64 && id.chars().all(|letter| letter.is_ascii_alphanumeric()))
        .then(|| uploads_of(context).join(id))
}

/// An upload which is kept, by its id.
fn read(context: &Context, id: &str) -> Result<(PathBuf, Upload), StorageError> {
    let kept = || {
        let folder = folder_of(context, id)?;
        let text = std::fs::read_to_string(folder.join("upload.json")).ok()?;
        let upload: Upload = serde_json::from_str(&text).ok()?;
        if upload.expires < chrono::Utc::now().timestamp() {
            let _ = std::fs::remove_dir_all(&folder);
            return None;
        }
        Some((folder, upload))
    };
    kept().ok_or_else(|| refused(404, "The file for this url was not found\n"))
}

fn keep(folder: &std::path::Path, upload: &Upload) -> Result<(), StorageError> {
    std::fs::write(folder.join("upload.json"), serde_json::to_vec(upload).unwrap_or_default())
        .map_err(|error| StorageError::unexpected(error.to_string()))
}

/// The fields of `Upload-Metadata` : `name base64, name base64`, a name alone for one without a value.
fn metadata_of(text: &str) -> Option<Vec<(String, String)>> {
    let mut fields: Vec<(String, String)> = Vec::new();
    for pair in text.split(',') {
        let mut parts = pair.trim_start().split(' ');
        let name = parts.next().filter(|name| !name.is_empty() && name.is_ascii())?;
        let value = parts.next().unwrap_or_default();
        if parts.next().is_some() || fields.iter().any(|(had, _)| had == name) {
            return None;
        }
        let decoded = STANDARD.decode(value).ok()?;
        fields.push((name.to_owned(), String::from_utf8_lossy(&decoded).into_owned()));
    }
    Some(fields)
}

/// Forgets the uploads whose day is over.
fn sweep(context: &Context) {
    let now = chrono::Utc::now().timestamp();
    let Ok(entries) = std::fs::read_dir(uploads_of(context)) else { return };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let gone = std::fs::read_to_string(path.join("upload.json"))
            .ok()
            .and_then(|text| serde_json::from_str::<Upload>(&text).ok())
            .is_none_or(|upload| upload.expires < now);
        if gone {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}

/// A header which is a number.
fn number(asked: &Asked, name: &str) -> Option<u64> {
    asked.header(name).and_then(|text| text.parse().ok())
}

/// The headers of TUS which are not what they have to be, as `@tus/server` names them.
fn invalid_headers(asked: &Asked) -> Vec<&'static str> {
    let is_number = |text: &str| text.parse::<u64>().is_ok_and(|number| number.to_string() == text);
    let checks: [(&'static str, bool); 6] = [
        ("tus-resumable", asked.header("tus-resumable").is_none_or(|version| version == VERSION)),
        ("upload-offset", asked.header("upload-offset").is_none_or(is_number)),
        ("upload-length", asked.header("upload-length").is_none_or(is_number)),
        ("upload-defer-length", asked.header("upload-defer-length").is_none_or(|defer| defer == "1")),
        ("upload-metadata", asked.header("upload-metadata").is_none_or(|text| metadata_of(text).is_some())),
        ("content-type", asked.method != "PATCH" || asked.header("content-type").is_none_or(|kind| kind == BYTES)),
    ];
    checks.into_iter().filter(|(_, fits)| !fits).map(|(name, _)| name).collect()
}

/// One request at a time for one upload : the bytes of two would be mixed.
struct Turns(parking_lot::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>);

static TURNS: LazyLock<Turns> = LazyLock::new(|| Turns(parking_lot::Mutex::default()));

impl Turns {
    fn of(&self, id: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut turns = self.0.lock();
        // The ones nobody waits for go.
        turns.retain(|_, turn| Arc::strong_count(turn) > 1);
        Arc::clone(turns.entry(id.to_owned()).or_default())
    }
}

/// Answers a request of `/upload/resumable` (`id` : the upload, after the path ; empty for its creation).
pub(super) async fn handle(context: &Context, by: By, asked: &Asked, id: &str, now: i64) -> Reply {
    if asked.header("tus-resumable").is_none() {
        return tus(412, Vec::new(), "Tus-Resumable Required\n");
    }
    let invalid = invalid_headers(asked);
    if !invalid.is_empty() {
        return tus(400, Vec::new(), &format!("Invalid {}\n", invalid.join(" ")));
    }
    let turn = TURNS.of(id);
    let _turn = if id.is_empty() { None } else { Some(turn.lock().await) };
    let answered = match (asked.method.as_str(), id.is_empty()) {
        // (One which is made below another one's address is a new one all the same.)
        ("POST", _) => create(context, by, asked, now).await,
        ("HEAD", false) => head(context, &by, id, now),
        ("PATCH", false) => patch(context, &by, asked, id, now).await,
        ("DELETE", false) => remove(context, &by, id, now).await,
        _ => Ok(tus(404, Vec::new(), "Not found\n")),
    };
    // As storage-api's TUS server answers an error (`onResponseError`) : the status Storage names (403 for a policy
    // which says no), the message as the body.
    answered.unwrap_or_else(|error| {
        let headers = if asked.method == "HEAD" { vec![("cache-control", "no-store".to_owned())] } else { Vec::new() };
        tus(error.status.parse().unwrap_or(error.http), headers, &error.message)
    })
}

/// Who may do something with an upload : the caller by the policies, whoever has the link by its token. Gives who owns the
/// file and whether it may take the place of another one.
async fn may(context: &Context, by: &By, upload: &Upload, now: i64) -> Result<(Option<String>, bool), StorageError> {
    let place = (upload.bucket.as_str(), upload.name.as_str());
    match by {
        By::Link(token) => by_link(context, token.as_deref(), place, now),
        By::Caller(caller) => {
            let mut metadata = json!({ "mimetype": upload.content_type });
            if let Some(length) = upload.length {
                metadata["contentLength"] = json!(length);
            }
            let of_the_app = upload.of_the_app.as_deref().and_then(|text| serde_json::from_str(text).ok());
            storage::may_write(context, caller, place, upload.upsert, &metadata, of_the_app.as_ref()).await?;
            Ok((caller.user_id().map(str::to_owned), upload.upsert))
        }
    }
}

fn by_link(
    context: &Context,
    token: Option<&str>,
    place: (&str, &str),
    now: i64,
) -> Result<(Option<String>, bool), StorageError> {
    let token = token
        .filter(|token| !token.is_empty())
        .ok_or_else(|| StorageError::new(400, "InvalidSignature", "Missing x-signature header", "InvalidSignature"))?;
    storage::upload_of_link(context, token, place, now)
}

/// `POST` : an upload made, its first bytes added when they came with it.
async fn create(context: &Context, by: By, asked: &Asked, now: i64) -> Result<Reply, StorageError> {
    sweep(context);
    let length = number(asked, "upload-length");
    if length.is_some() == asked.header("upload-defer-length").is_some() {
        return Err(refused(400, "Upload-Length or Upload-Defer-Length header required\n"));
    }
    let mut metadata = asked
        .header("upload-metadata")
        .and_then(metadata_of)
        .ok_or_else(|| StorageError::new(400, "InvalidRequest", "Metadata header is required", "InvalidRequest"))?;
    let field = |name: &str| {
        metadata
            .iter()
            .find(|(found, _)| found == name)
            .map(|(_, value)| value.clone())
            .filter(|value| !value.is_empty())
    };
    let bucket = field("bucketName")
        .ok_or_else(|| StorageError::new(400, "Invalid Input", "Bucket name invalid", "InvalidBucketName"))?;
    let name = field("objectName").unwrap_or_default();
    if super::storage_backend::place(&bucket, &name, "v").is_none() {
        return Err(StorageError::new(400, "InvalidKey", format!("Invalid key: {name}"), "InvalidKey"));
    }
    let is_seconds = |text: &str| {
        let digits = text.strip_prefix('-').unwrap_or(text);
        !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
    };
    let cache_control = field("cacheControl")
        .filter(|cache| is_seconds(cache))
        .map_or_else(|| "no-cache".to_owned(), |seconds| format!("max-age={seconds}"));
    let of_the_app = field("metadata").map(|text| metadata_of_text(text.as_bytes())).transpose()?.flatten();
    let mut upload = Upload {
        length,
        offset: 0,
        content_type: field("contentType").unwrap_or_else(|| "application/octet-stream".to_owned()),
        encoding: encoding(&field("contentEncoding").unwrap_or_default())?,
        of_the_app: of_the_app.map(|metadata| Value::Object(metadata).to_string()),
        upsert: asked.header("x-upsert").is_some_and(|value| value == "true"),
        expires: (chrono::Utc::now() + KEPT_FOR).timestamp(),
        metadata: String::new(),
        done: None,
        bucket,
        name,
        cache_control,
    };
    // (Who has a link is told that its token is wrong before anything of the bucket.)
    if let By::Link(token) = &by {
        by_link(context, token.as_deref(), (&upload.bucket, &upload.name), now)?;
    }
    let most = most_of(&upload.name, bucket_settings(context, &upload.bucket).await?.0, context);
    if length.is_some_and(|length| length > most) {
        return Err(refused(413, "Maximum size exceeded\n"));
    }
    let (_, upsert) = may(context, &by, &upload, now).await?;
    upload.upsert = upsert;
    may_hold(context, &upload.bucket, &upload.name, length.unwrap_or(0), &upload.content_type).await?;
    // The metadata is told as it is kept.
    match metadata.iter_mut().find(|(name, _)| name == "cacheControl") {
        Some((_, told)) => told.clone_from(&upload.cache_control),
        None => metadata.push(("cacheControl".to_owned(), upload.cache_control.clone())),
    }
    let told = |(name, value): &(String, String)| format!("{name} {}", STANDARD.encode(value));
    upload.metadata = metadata.iter().map(told).collect::<Vec<_>>().join(",");
    let id = uuid::Uuid::new_v4().simple().to_string();
    let folder = folder_of(context, &id).ok_or_else(|| StorageError::unexpected("no folder for the upload"))?;
    std::fs::create_dir_all(&folder).map_err(|error| StorageError::unexpected(error.to_string()))?;
    std::fs::write(folder.join("data"), b"").map_err(|error| StorageError::unexpected(error.to_string()))?;
    keep(&folder, &upload)?;
    let host = asked.header("host").map_or_else(|| format!("127.0.0.1:{}", context.project.port), str::to_owned);
    let scheme = asked.header("x-forwarded-proto").unwrap_or("http");
    let signed = if matches!(by, By::Link(_)) { "sign/" } else { "" };
    let location = format!("{scheme}://{host}/storage/v1/upload/resumable/{signed}{id}");
    let mut headers = vec![("location", location), ("upload-expires", expires_text(upload.expires))];
    // `creation-with-upload` : the first bytes with the creation.
    let has_bytes = asked.header("content-type") == Some(BYTES);
    if has_bytes {
        append(context, &folder, &mut upload, &asked.body).await?;
        headers.push(("upload-offset", upload.offset.to_string()));
    }
    if (has_bytes || length == Some(0)) && upload.length == Some(upload.offset) {
        finish(context, &by, &folder, &mut upload, now).await?;
        headers.extend(told_of(&upload, true));
    }
    Ok(tus(201, headers, ""))
}

/// The most bytes a file of a bucket may have.
fn most_of(name: &str, limit: Option<i64>, context: &Context) -> u64 {
    if name.ends_with(".emptyFolderPlaceholder") {
        return 0;
    }
    u64::try_from(limit.unwrap_or(i64::MAX).min(global_limit(context))).unwrap_or(0)
}

/// The headers which name the file an upload became.
fn told_of(upload: &Upload, complete: bool) -> Vec<(&'static str, String)> {
    let Some((id, version)) = &upload.done else { return Vec::new() };
    let mut headers = vec![("supabase-object-id", id.clone()), ("supabase-object-version-id", version.clone())];
    if complete {
        headers.push(("tus-complete", "1".to_owned()));
    }
    headers
}

/// When an upload is forgotten, as HTTP writes a date.
fn expires_text(seconds: i64) -> String {
    chrono::DateTime::from_timestamp(seconds, 0)
        .map(|time| time.format("%a, %d %b %Y %H:%M:%S GMT").to_string())
        .unwrap_or_default()
}

/// Adds bytes to an upload.
async fn append(
    context: &Context,
    folder: &std::path::Path,
    upload: &mut Upload,
    bytes: &[u8],
) -> Result<(), StorageError> {
    let after = upload.offset + bytes.len() as u64;
    let most = match upload.length {
        Some(length) => length,
        None => most_of(&upload.name, bucket_settings(context, &upload.bucket).await?.0, context),
    };
    if after > most {
        return Err(refused(413, "upload's size exceeded\n"));
    }
    use std::io::Write as _;
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(folder.join("data"))
        .map_err(|error| StorageError::unexpected(error.to_string()))?;
    file.write_all(bytes).map_err(|error| StorageError::unexpected(error.to_string()))?;
    upload.offset = after;
    keep(folder, upload)
}

/// The last bytes came : the file is made as an upload of Storage makes it. What it became is told for as long as the upload
/// is kept ; its bytes go.
async fn finish(
    context: &Context,
    by: &By,
    folder: &std::path::Path,
    upload: &mut Upload,
    now: i64,
) -> Result<(), StorageError> {
    let bytes = std::fs::read(folder.join("data")).map_err(|error| StorageError::unexpected(error.to_string()))?;
    let sent = Sent {
        bytes: Bytes::from(bytes),
        kind: upload.content_type.clone(),
        cache: upload.cache_control.clone(),
        encoding: upload.encoding.clone(),
        metadata: upload.of_the_app.as_ref().map(|text| metadata_of_text(text.as_bytes())).transpose()?.flatten(),
        robots: None,
        expires: None,
    };
    let place = (upload.bucket.as_str(), upload.name.as_str());
    let (caller, owner, upsert) = match by {
        By::Caller(caller) => (Some(caller), caller.user_id().map(str::to_owned), upload.upsert),
        By::Link(token) => {
            let (owner, upsert) = by_link(context, token.as_deref(), place, now)?;
            (None, owner, upsert)
        }
    };
    let stored = store_sent(context, caller, place, &sent, upsert, owner.as_deref(), true).await;
    let made: Map<String, Value> = match stored {
        Ok(reply) => serde_json::from_slice(&reply.body).unwrap_or_default(),
        Err(error) => {
            let _ = std::fs::remove_dir_all(folder);
            return Err(error);
        }
    };
    let text = |name: &str| made.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    upload.done = Some((text("Id"), text("version")));
    let _ = std::fs::remove_file(folder.join("data"));
    keep(folder, upload)
}

/// `HEAD` : how far an upload is.
fn head(context: &Context, by: &By, id: &str, now: i64) -> Result<Reply, StorageError> {
    let (_, upload) = read(context, id)?;
    if let By::Link(token) = by {
        by_link(context, token.as_deref(), (&upload.bucket, &upload.name), now)?;
    }
    let mut headers = vec![
        ("cache-control", "no-store".to_owned()),
        ("upload-offset", upload.offset.to_string()),
        ("upload-metadata", upload.metadata.clone()),
        ("upload-expires", expires_text(upload.expires)),
        match upload.length {
            Some(length) => ("upload-length", length.to_string()),
            None => ("upload-defer-length", "1".to_owned()),
        },
    ];
    headers.extend(told_of(&upload, false));
    Ok(tus(200, headers, ""))
}

/// `PATCH` : bytes added where the upload is.
async fn patch(context: &Context, by: &By, asked: &Asked, id: &str, now: i64) -> Result<Reply, StorageError> {
    let offset = number(asked, "upload-offset").ok_or_else(|| refused(403, "Upload-Offset header required\n"))?;
    if asked.header("content-type").is_none() {
        return Err(refused(415, "Content-Type header required\n"));
    }
    let (folder, mut upload) = read(context, id)?;
    may(context, by, &upload, now).await?;
    if upload.done.is_some() || offset != upload.offset {
        return Err(refused(409, "Upload-Offset conflict\n"));
    }
    if let Some(length) = number(asked, "upload-length") {
        if upload.length.is_some() || length < upload.offset {
            return Err(refused(400, "Upload-Length or Upload-Defer-Length header required\n"));
        }
        if length > most_of(&upload.name, bucket_settings(context, &upload.bucket).await?.0, context) {
            return Err(refused(413, "Maximum size exceeded\n"));
        }
        upload.length = Some(length);
    }
    append(context, &folder, &mut upload, &asked.body).await?;
    if upload.length == Some(upload.offset) {
        finish(context, by, &folder, &mut upload, now).await?;
    }
    let mut headers =
        vec![("upload-offset", upload.offset.to_string()), ("upload-expires", expires_text(upload.expires))];
    headers.extend(told_of(&upload, true));
    Ok(tus(204, headers, ""))
}

/// `DELETE` : the upload forgotten.
async fn remove(context: &Context, by: &By, id: &str, now: i64) -> Result<Reply, StorageError> {
    let (folder, upload) = read(context, id)?;
    may(context, by, &upload, now).await?;
    if upload.done.is_some() {
        return Err(refused(400, "Cannot terminate an already completed upload"));
    }
    let _ = std::fs::remove_dir_all(folder);
    Ok(tus(204, Vec::new(), ""))
}

#[cfg(test)]
#[path = "resumable_tests.rs"]
mod tests;
