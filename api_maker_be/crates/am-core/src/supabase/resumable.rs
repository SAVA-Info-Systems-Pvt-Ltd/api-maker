//! Resumable uploads of Storage : TUS 1.0.0 at `/storage/v1/upload/resumable`, as supabase-js's guide and
//! `tus-js-client` speak it (the extensions `creation`, `creation-with-upload`, `termination`, `expiration`).
//!
//! - `POST` makes an upload : `Upload-Length`, `Upload-Metadata` (`bucketName`, `objectName`, `contentType`,
//!   `cacheControl`, each in Base64), `x-upsert`. The bucket, its size limit and its types are checked, and whether the
//!   caller may write the file (the insert of its row, rolled back : the policies of `storage.objects` decide). `201`
//!   with its `Location`. The first bytes may come with it.
//! - `PATCH` adds bytes at `Upload-Offset` (`409` when it is not where the upload is) ; the last ones make the file,
//!   as an upload of Storage makes it ([`super::storage::store`]).
//! - `HEAD` says how far the upload is ; `DELETE` forgets it ; `OPTIONS` says what this server takes.
//!
//! An upload is kept in `data/storage/.uploads/<id>/` (what it is, and its bytes so far) for a day, and is the caller's
//! own : another caller is answered `404`.

use std::path::PathBuf;

use base64::Engine as _;
use bytes::Bytes;
use serde::{Deserialize, Serialize};

use super::keys::Caller;
use super::storage::{StorageError, bucket_settings, global_limit, root_of, settings_sql, store, type_allowed};
use super::{Asked, Context, Reply};

/// The version of TUS.
const VERSION: &str = "1.0.0";
/// The extensions of TUS this server has.
const EXTENSIONS: &str = "creation,creation-with-upload,termination,expiration";
/// How long an upload which is not finished is kept.
const KEPT_FOR: chrono::Duration = chrono::Duration::hours(24);
/// The headers a browser may read of an answer.
const EXPOSED: &str = "Upload-Offset, Location, Upload-Length, Tus-Version, Tus-Resumable, Tus-Max-Size, Tus-Extension, Upload-Metadata, Upload-Expires";

/// An upload which is not finished.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Upload {
    bucket: String,
    name: String,
    length: u64,
    offset: u64,
    content_type: String,
    cache_control: String,
    upsert: bool,
    /// Who made it : the user, else the role.
    who: String,
    /// When it is forgotten, in seconds.
    expires: i64,
    /// `Upload-Metadata` as it came.
    metadata: String,
}

/// The answer of TUS : its status, its headers, the `Tus-Resumable` of every answer.
fn tus(status: u16, headers: Vec<(&str, String)>, body: &str) -> Reply {
    let mut all = vec![
        ("tus-resumable".to_owned(), VERSION.to_owned()),
        ("access-control-allow-origin".to_owned(), "*".to_owned()),
        ("access-control-expose-headers".to_owned(), EXPOSED.to_owned()),
        ("cache-control".to_owned(), "no-store".to_owned()),
    ];
    all.extend(headers.into_iter().map(|(name, value)| (name.to_owned(), value)));
    if !body.is_empty() {
        all.push(("content-type".to_owned(), "text/plain; charset=utf-8".to_owned()));
    }
    Reply { status, headers: all, body: Bytes::from(body.to_owned()) }
}

/// `OPTIONS` : what this server takes.
#[must_use]
pub fn capabilities() -> Reply {
    tus(
        204,
        vec![
            ("tus-version", VERSION.to_owned()),
            ("tus-extension", EXTENSIONS.to_owned()),
            ("access-control-allow-methods", "POST, HEAD, PATCH, DELETE, OPTIONS".to_owned()),
            (
                "access-control-allow-headers",
                "Authorization, apikey, x-upsert, Upload-Length, Upload-Metadata, Upload-Offset, Tus-Resumable, Content-Type, Upload-Defer-Length, X-Requested-With".to_owned(),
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

fn read(context: &Context, id: &str) -> Option<(PathBuf, Upload)> {
    let folder = folder_of(context, id)?;
    let text = std::fs::read_to_string(folder.join("upload.json")).ok()?;
    let upload: Upload = serde_json::from_str(&text).ok()?;
    if upload.expires < chrono::Utc::now().timestamp() {
        let _ = std::fs::remove_dir_all(&folder);
        return None;
    }
    Some((folder, upload))
}

fn keep(folder: &std::path::Path, upload: &Upload) -> Result<(), StorageError> {
    std::fs::write(folder.join("upload.json"), serde_json::to_vec(upload).unwrap_or_default())
        .map_err(|error| StorageError::unexpected(error.to_string()))
}

/// Who a caller is, for its own uploads.
fn who_of(caller: &Caller) -> String {
    caller.user_id().map_or_else(|| format!("role:{}", caller.role), str::to_owned)
}

/// The fields of `Upload-Metadata` : `name base64, name base64`.
fn metadata_of(text: &str) -> Vec<(String, String)> {
    text.split(',')
        .filter_map(|pair| {
            let pair = pair.trim();
            let (name, value) = pair.split_once(' ').unwrap_or((pair, ""));
            let decoded = base64::engine::general_purpose::STANDARD.decode(value.trim()).ok()?;
            Some((name.to_owned(), String::from_utf8(decoded).ok()?))
        })
        .collect()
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

/// Answers a request of `/upload/resumable` (`id` : the upload, after the path ; empty for its creation).
pub async fn handle(context: &Context, caller: &Caller, asked: &Asked, id: &str) -> Reply {
    if asked.header("tus-resumable").is_some_and(|version| version != VERSION) && asked.method != "OPTIONS" {
        return tus(412, vec![("tus-version", VERSION.to_owned())], "Unsupported version");
    }
    let answered = match (asked.method.as_str(), id.is_empty()) {
        ("POST", true) => create(context, caller, asked).await,
        ("HEAD", false) => Ok(head(context, caller, id)),
        ("PATCH", false) => patch(context, caller, asked, id).await,
        ("DELETE", false) => Ok(remove(context, caller, id)),
        ("OPTIONS", _) => Ok(capabilities()),
        _ => Ok(tus(405, Vec::new(), "Method not allowed")),
    };
    // As storage-api's TUS server answers an error (`onResponseError`) : the status Storage names (403 for a policy
    // which says no), the message as the body.
    answered.unwrap_or_else(|error| tus(error.status.parse().unwrap_or(error.http), Vec::new(), &error.message))
}

/// `POST` : an upload made, its first bytes added when they came with it.
async fn create(context: &Context, caller: &Caller, asked: &Asked) -> Result<Reply, StorageError> {
    sweep(context);
    let invalid = |what: &str| StorageError::new(400, "Invalid Input", what.to_owned(), "InvalidRequest");
    let length: u64 = asked
        .header("upload-length")
        .ok_or_else(|| invalid("Upload-Length is required : this server takes no deferred length"))?
        .trim()
        .parse()
        .map_err(|_| invalid("Upload-Length is no number"))?;
    let raw_metadata = asked.header("upload-metadata").unwrap_or_default().to_owned();
    let metadata = metadata_of(&raw_metadata);
    let field = |name: &str| metadata.iter().find(|(found, _)| found == name).map(|(_, value)| value.clone());
    let bucket = field("bucketName").ok_or_else(|| invalid("Upload-Metadata names no bucketName"))?;
    let name = field("objectName").ok_or_else(|| invalid("Upload-Metadata names no objectName"))?;
    let content_type = field("contentType").unwrap_or_else(|| "application/octet-stream".to_owned());
    let cache_control = field("cacheControl").map_or_else(
        || "max-age=3600".to_owned(),
        |cache| if cache.chars().all(|c| c.is_ascii_digit()) { format!("max-age={cache}") } else { cache },
    );
    let upsert = asked.header("x-upsert").is_some_and(|value| value == "true");
    let (limit, types, _) = bucket_settings(context, &bucket).await?;
    let most = limit.unwrap_or(i64::MAX).min(global_limit(context));
    if i64::try_from(length).unwrap_or(i64::MAX) > most {
        return Err(StorageError::new(
            413,
            "Payload too large",
            "The object exceeded the maximum allowed size",
            "EntityTooLarge",
        ));
    }
    if !type_allowed(types.as_deref(), &content_type) {
        return Err(StorageError::new(
            415,
            "invalid_mime_type",
            format!("mime type {content_type} is not supported"),
            "InvalidMimeType",
        ));
    }
    may_write(context, caller, &bucket, &name, upsert).await?;
    let id = uuid::Uuid::new_v4().simple().to_string();
    let folder = folder_of(context, &id).ok_or_else(|| StorageError::unexpected("no folder for the upload"))?;
    std::fs::create_dir_all(&folder).map_err(|error| StorageError::unexpected(error.to_string()))?;
    std::fs::write(folder.join("data"), b"").map_err(|error| StorageError::unexpected(error.to_string()))?;
    let expires = (chrono::Utc::now() + KEPT_FOR).timestamp();
    let mut upload = Upload {
        bucket,
        name,
        length,
        offset: 0,
        content_type,
        cache_control,
        upsert,
        who: who_of(caller),
        expires,
        metadata: raw_metadata,
    };
    keep(&folder, &upload)?;
    let host = asked.header("host").map_or_else(|| format!("127.0.0.1:{}", context.project.port), str::to_owned);
    let scheme = asked.header("x-forwarded-proto").unwrap_or("http");
    let location = format!("{scheme}://{host}/storage/v1/upload/resumable/{id}");
    let mut headers = vec![("location", location), ("upload-expires", expires_text(expires))];
    // `creation-with-upload` : the first bytes with the creation.
    if !asked.body.is_empty() && asked.header("content-type") == Some("application/offset+octet-stream") {
        append(&folder, &mut upload, &asked.body)?;
        headers.push(("upload-offset", upload.offset.to_string()));
        if upload.offset == upload.length {
            finish(context, caller, &folder, &upload).await?;
        }
    } else if length == 0 {
        finish(context, caller, &folder, &upload).await?;
    }
    Ok(tus(201, headers, ""))
}

/// When an upload is forgotten, as HTTP writes a date.
fn expires_text(seconds: i64) -> String {
    chrono::DateTime::from_timestamp(seconds, 0)
        .map(|time| time.format("%a, %d %b %Y %H:%M:%S GMT").to_string())
        .unwrap_or_default()
}

/// Whether the caller may write the file : its row inserted (or updated, for an upsert) as the caller, and rolled
/// back. Asked before the bytes come : by a resumable upload, and by a signed link to upload.
pub(super) async fn may_write(
    context: &Context,
    caller: &Caller,
    bucket: &str,
    name: &str,
    upsert: bool,
) -> Result<(), StorageError> {
    let pool = context.pool().map_err(|error| StorageError::unexpected(error.message))?;
    let mut transaction = crate::engine::postgres::Transaction::open(pool, "BEGIN")
        .await
        .map_err(|thrown| StorageError::unexpected(format!("{thrown:?}")))?;
    let (settings, values) = settings_sql(caller);
    let owner = caller.user_id().unwrap_or_default().to_owned();
    let insert = "INSERT INTO storage.objects (bucket_id, name, owner, owner_id, metadata, version) \
                  VALUES ($1::text, $2::text, nullif($3::text, '')::uuid, nullif($3::text, ''), '{}'::jsonb, 'tus-check')";
    let update =
        "UPDATE storage.objects SET version = 'tus-check' WHERE bucket_id = $1::text AND name = $2::text RETURNING id";
    let row = vec![Some(bucket.to_owned()), Some(name.to_owned()), Some(owner)];
    let names = vec![Some(bucket.to_owned()), Some(name.to_owned())];
    let failed = |failed| match failed {
        crate::engine::postgres::Failed::Statement(_, error) => StorageError::of_database(&error),
        crate::engine::postgres::Failed::Other(thrown) => StorageError::unexpected(format!("{thrown:?}")),
    };
    // An upsert of a file which is there is checked by its update ; else by the insert of a new row. Whether it is there is
    // asked on the connection of the transaction, as its owner, before it takes the role of the caller : a second connection
    // of the pool, waited for while this one is held, never came once as many uploads began as the pool has connections.
    let there = "SELECT 1 FROM storage.objects WHERE bucket_id = $1::text AND name = $2::text";
    let exists = upsert
        && transaction
            .run(&[(there, &names)], false)
            .await
            .map_err(failed)?
            .first()
            .is_some_and(|at| !at.rows.is_empty());
    let mut steps: Vec<(&str, &[Option<String>])> = vec![(settings.as_str(), &values)];
    if upsert {
        steps.push((update, &names));
    }
    if !exists {
        steps.push((insert, &row));
    }
    let checked = transaction.run(&steps, false).await;
    transaction.rollback().await;
    // A file which is there and which no policy lets the caller update.
    if checked.map_err(failed)?.last().is_none_or(|rows| rows.rows.is_empty()) && exists {
        return Err(StorageError::refused_by_policy());
    }
    Ok(())
}

/// Adds bytes to an upload.
fn append(folder: &std::path::Path, upload: &mut Upload, bytes: &[u8]) -> Result<(), StorageError> {
    let after = upload.offset + bytes.len() as u64;
    if after > upload.length {
        return Err(StorageError::new(413, "Payload too large", "The bytes go past Upload-Length", "EntityTooLarge"));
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

/// The last bytes came : the file is made as an upload of Storage makes it, and the upload is forgotten.
async fn finish(
    context: &Context,
    caller: &Caller,
    folder: &std::path::Path,
    upload: &Upload,
) -> Result<(), StorageError> {
    let bytes = std::fs::read(folder.join("data")).map_err(|error| StorageError::unexpected(error.to_string()))?;
    let asked = Asked {
        method: "POST".to_owned(),
        path: String::new(),
        query: String::new(),
        headers: vec![
            ("content-type".to_owned(), upload.content_type.clone()),
            ("cache-control".to_owned(), upload.cache_control.clone()),
        ],
        body: Bytes::from(bytes),
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    };
    let owner = caller.user_id().map(str::to_owned);
    let stored = store(context, Some(caller), &upload.bucket, &upload.name, &asked, upload.upsert, owner, true).await;
    let _ = std::fs::remove_dir_all(folder);
    stored.map(|_| ())
}

/// `HEAD` : how far an upload is.
fn head(context: &Context, caller: &Caller, id: &str) -> Reply {
    match read(context, id).filter(|(_, upload)| upload.who == who_of(caller)) {
        Some((_, upload)) => tus(
            200,
            vec![
                ("upload-offset", upload.offset.to_string()),
                ("upload-length", upload.length.to_string()),
                ("upload-metadata", upload.metadata.clone()),
                ("upload-expires", expires_text(upload.expires)),
            ],
            "",
        ),
        None => tus(404, Vec::new(), ""),
    }
}

/// `PATCH` : bytes added where the upload is.
async fn patch(context: &Context, caller: &Caller, asked: &Asked, id: &str) -> Result<Reply, StorageError> {
    let Some((folder, mut upload)) = read(context, id).filter(|(_, upload)| upload.who == who_of(caller)) else {
        return Ok(tus(404, Vec::new(), "Upload not found"));
    };
    if asked.header("content-type") != Some("application/offset+octet-stream") {
        return Ok(tus(415, Vec::new(), "Content-Type must be application/offset+octet-stream"));
    }
    let Some(offset) = asked.header("upload-offset").and_then(|offset| offset.trim().parse::<u64>().ok()) else {
        return Ok(tus(400, Vec::new(), "Upload-Offset is required"));
    };
    if offset != upload.offset {
        return Ok(tus(409, vec![("upload-offset", upload.offset.to_string())], "Upload-Offset does not match"));
    }
    append(&folder, &mut upload, &asked.body)?;
    if upload.offset == upload.length {
        finish(context, caller, &folder, &upload).await?;
    }
    Ok(tus(
        204,
        vec![("upload-offset", upload.offset.to_string()), ("upload-expires", expires_text(upload.expires))],
        "",
    ))
}

/// `DELETE` : the upload forgotten.
fn remove(context: &Context, caller: &Caller, id: &str) -> Reply {
    match read(context, id).filter(|(_, upload)| upload.who == who_of(caller)) {
        Some((folder, _)) => {
            let _ = std::fs::remove_dir_all(folder);
            tus(204, Vec::new(), "")
        }
        None => tus(404, Vec::new(), ""),
    }
}

#[cfg(test)]
#[path = "resumable_tests.rs"]
mod tests;
