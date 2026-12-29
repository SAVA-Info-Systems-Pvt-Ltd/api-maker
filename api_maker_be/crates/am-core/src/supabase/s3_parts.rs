//! Uploads in parts of the S3 protocol : a large file is sent piece by piece, several at once, and becomes one file at the end. What
//! an upload is and which parts came is kept in Storage's own tables (`storage.s3_multipart_uploads` and `…_parts`), the bytes of
//! the parts in the project's folder of Storage (`.s3-multipart/<upload>/`) until the end.
//!
//! Whether the caller may write the file is asked at the beginning, at each part and at the end, by the policies of
//! `storage.objects`.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::Context;
use super::s3::{
    Request, expires_of, fault, held, may_be_copied, may_replace, missing_parameter, of_the_app, source_of, written,
};
use super::s3_document::Answer;
use super::storage::{self, Content, Result, StorageError};
use super::storage_checks as checks;
use super::storage_form::Upload as Sent;

/// The most parts, and the most uploads, of an answer.
const MOST: i64 = 1000;
/// How long the bytes of an upload nobody ended stay.
const KEPT_FOR: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 3600);
/// How many bytes are read at once of a part.
const AT_ONCE: usize = 256 * 1024;

/// An upload.
#[derive(Debug, Clone)]
struct Upload {
    version: String,
    /// The type, the encoding, `Cache-Control` and `Expires` of the file.
    metadata: Value,
    of_the_app: Map<String, Value>,
}

fn no_upload() -> StorageError {
    fault(404, "NoSuchUpload", "Upload not found")
}

fn told(error: &super::SqlError) -> StorageError {
    match error {
        super::SqlError::Server(error) => StorageError::of_database(error),
        super::SqlError::Unreachable(said) => StorageError::unexpected(said.clone()),
    }
}

fn unwritten(error: &std::io::Error) -> StorageError {
    StorageError::unexpected(error.to_string())
}

fn uploads_folder(context: &Context) -> PathBuf {
    storage::root_of(context).join(".s3-multipart")
}

/// The folder of the bytes of an upload : none for an id which is none of this server's.
fn folder_of(context: &Context, id: &str) -> Option<PathBuf> {
    let is_ours = !id.is_empty() && id.len() <= 64 && id.bytes().all(|byte| byte.is_ascii_alphanumeric());
    is_ours.then(|| uploads_folder(context).join(id))
}

fn part_file(folder: &Path, number: i64) -> PathBuf {
    folder.join(format!("part-{number:05}"))
}

/// The upload of an id, for its bucket and its file alone.
async fn upload_of(context: &Context, request: &Request<'_>, id: &str) -> Result<Upload> {
    let sql = "SELECT json_build_object('version', u.version, 'metadata', to_jsonb(u) -> 'metadata', 'user_metadata', \
               to_jsonb(u) -> 'user_metadata')::text FROM storage.s3_multipart_uploads u \
               WHERE u.id = $1::text AND u.bucket_id = $2::text AND u.key = $3::text";
    let values = [Some(id.to_owned()), Some(request.bucket.to_owned()), Some(request.key.to_owned())];
    let row = context.read_json(sql, &values).await.map_err(|error| told(&error))?.ok_or_else(no_upload)?;
    Ok(Upload {
        version: row["version"].as_str().unwrap_or_default().to_owned(),
        metadata: row["metadata"].clone(),
        of_the_app: row["user_metadata"].as_object().cloned().unwrap_or_default(),
    })
}

/// Whether the caller may write the file of an upload, now.
async fn may_write(context: &Context, request: &Request<'_>, upload: &Upload, replaces: bool) -> Result<()> {
    let place = (request.bucket, request.key);
    let metadata = if upload.metadata.is_object() { upload.metadata.clone() } else { json!({}) };
    storage::may_write(context, request.caller, place, replaces, &metadata, Some(&upload.of_the_app)).await
}

/// The most bytes a file of the bucket may have.
async fn most_of(context: &Context, bucket: &str) -> Result<i64> {
    let (limit, _, _) = storage::bucket_settings(context, bucket).await?;
    Ok(limit.unwrap_or(i64::MAX).min(storage::global_limit(context)))
}

/// `POST /{bucket}/{key}?uploads` : an upload begins.
pub(super) async fn begin(context: &Context, request: &Request<'_>) -> Result<Answer> {
    let asked = request.asked;
    let kind = asked.header("content-type").filter(|kind| !kind.is_empty());
    let encoding = checks::encoding(asked.header("content-encoding").unwrap_or_default())?;
    if super::storage_backend::place(request.bucket, request.key, "v").is_none() {
        return Err(storage::invalid_key(request.key));
    }
    let (_, types, _) = storage::bucket_settings(context, request.bucket).await?;
    if let Some(kind) = kind.filter(|kind| !storage::type_allowed(types.as_deref(), kind)) {
        return Err(checks::no_such_type(kind));
    }
    let mut metadata = json!({});
    let said = [
        ("mimetype", kind.map(str::to_owned)),
        ("contentEncoding", encoding),
        ("expires", expires_of(asked.header("expires"))),
        ("cacheControl", asked.header("cache-control").map(str::to_owned)),
    ];
    for (name, value) in said {
        if let Some(value) = value {
            metadata[name] = json!(value);
        }
    }
    let upload = Upload {
        version: uuid::Uuid::new_v4().to_string(),
        metadata,
        of_the_app: of_the_app(asked.headers.iter().map(|(name, value)| (name, value))),
    };
    may_write(context, request, &upload, true).await?;
    let id = uuid::Uuid::new_v4().simple().to_string();
    let folder = folder_of(context, &id).ok_or_else(|| StorageError::unexpected("no folder for the upload"))?;
    sweep(context).await;
    tokio::fs::create_dir_all(&folder).await.map_err(|error| unwritten(&error))?;
    // (Storage signs how far an upload is, so that its host finds a row somebody wrote : the owner of this server may write them.)
    let sql = "INSERT INTO storage.s3_multipart_uploads (id, bucket_id, key, version, upload_signature, owner_id, user_metadata, metadata) \
               VALUES ($1::text, $2::text, $3::text, $4::text, 'api-maker', nullif($5::text, ''), $6::jsonb, $7::jsonb)";
    let values = [
        Some(id.clone()),
        Some(request.bucket.to_owned()),
        Some(request.key.to_owned()),
        Some(upload.version.clone()),
        Some(request.caller.user_id().unwrap_or_default().to_owned()),
        (!upload.of_the_app.is_empty()).then(|| Value::Object(upload.of_the_app).to_string()),
        Some(upload.metadata.to_string()),
    ];
    if let Err(error) = context.sql_kept(sql, &values).await {
        let _ = tokio::fs::remove_dir_all(&folder).await;
        return Err(told(&error));
    }
    let inside = json!({ "Bucket": request.bucket, "Key": request.key, "UploadId": id });
    Ok(Answer::document("InitiateMultipartUploadResult", inside))
}

/// Forgets the bytes of uploads nobody ended, and their rows.
async fn sweep(context: &Context) {
    let Ok(mut entries) = tokio::fs::read_dir(uploads_folder(context)).await else { return };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let changed = entry.metadata().await.and_then(|metadata| metadata.modified()).ok();
        if changed.and_then(|changed| changed.elapsed().ok()).is_none_or(|age| age < KEPT_FOR) {
            continue;
        }
        let id = entry.file_name().to_string_lossy().into_owned();
        let _ = tokio::fs::remove_dir_all(entry.path()).await;
        forget(context, &id).await;
    }
}

/// Forgets an upload, and what is known of its parts.
async fn forget(context: &Context, id: &str) {
    if let Some(folder) = folder_of(context, id) {
        let _ = tokio::fs::remove_dir_all(folder).await;
    }
    let sql = "DELETE FROM storage.s3_multipart_uploads WHERE id = $1::text";
    if let Err(error) = context.sql_kept(sql, &[Some(id.to_owned())]).await {
        tracing::warn!(id, %error, "the row of an upload in parts which ended was not removed");
    }
}

/// `PUT /{bucket}/{key}?uploadId=&partNumber=` : a part.
pub(super) async fn part(context: &Context, request: &Request<'_>) -> Result<Answer> {
    let query = request.query(&checks::S3_PART)?;
    let (id, number) = (query["uploadId"].as_str().unwrap_or_default(), query["partNumber"].as_i64().unwrap_or(1));
    let upload = upload_of(context, request, id).await?;
    let bytes = request.signed.body(request.asked)?;
    let etag = keep_part(context, request, (id, &upload, number), &bytes).await?;
    Ok(Answer::empty(200).with("etag", etag).with("access-control-expose-headers", "etag"))
}

/// Keeps the bytes of a part, which takes the place of the one of its number : its `ETag`.
async fn keep_part(
    context: &Context,
    request: &Request<'_>,
    (id, upload, number): (&str, &Upload, i64),
    bytes: &[u8],
) -> Result<String> {
    use md5::Digest as _;
    let size = i64::try_from(bytes.len()).unwrap_or(i64::MAX);
    let most = most_of(context, request.bucket).await?;
    may_write(context, request, upload, true).await?;
    // The bytes are counted before they are kept, so that parts which come at once are not too many together. The part whose
    // place this one takes does not count.
    let sql = "UPDATE storage.s3_multipart_uploads u SET in_progress_size = u.in_progress_size + $2::bigint \
               WHERE u.id = $1::text AND $2::bigint <= $4::bigint AND u.in_progress_size + $2::bigint - coalesce((SELECT p.size \
               FROM storage.s3_multipart_uploads_parts p WHERE p.upload_id = $1::text AND p.part_number = $3::integer \
               ORDER BY p.created_at DESC LIMIT 1), 0) <= $4::bigint RETURNING 1";
    let values = [Some(id.to_owned()), Some(size.to_string()), Some(number.to_string()), Some(most.to_string())];
    let counted = context.sql_kept(sql, &values).await.map_err(|error| told(&error))?;
    if counted.rows.is_empty() {
        return Err(StorageError::too_large());
    }
    let etag = format!("\"{}\"", hex::encode(md5::Md5::digest(bytes)));
    let kept = write_part(context, id, number, bytes).await;
    if let Err(error) = kept {
        let sql = "UPDATE storage.s3_multipart_uploads SET in_progress_size = greatest(in_progress_size - $2::bigint, 0) WHERE id = $1::text";
        let _ = context.sql_kept(sql, &[Some(id.to_owned()), Some(size.to_string())]).await;
        return Err(error);
    }
    let sql = "WITH gone AS (DELETE FROM storage.s3_multipart_uploads_parts WHERE upload_id = $1::text AND part_number = $2::integer RETURNING size), \
               made AS (INSERT INTO storage.s3_multipart_uploads_parts (upload_id, part_number, size, etag, bucket_id, key, version, owner_id) \
               VALUES ($1::text, $2::integer, $3::bigint, $4::text, $5::text, $6::text, $7::text, nullif($8::text, ''))) \
               UPDATE storage.s3_multipart_uploads SET in_progress_size = greatest(in_progress_size - coalesce((SELECT sum(size) FROM gone), 0), $3::bigint) \
               WHERE id = $1::text";
    let values = [
        Some(id.to_owned()),
        Some(number.to_string()),
        Some(size.to_string()),
        Some(etag.clone()),
        Some(request.bucket.to_owned()),
        Some(request.key.to_owned()),
        Some(upload.version.clone()),
        Some(request.caller.user_id().unwrap_or_default().to_owned()),
    ];
    context.sql_kept(sql, &values).await.map_err(|error| told(&error))?;
    Ok(etag)
}

/// Writes a part under a name of its own first : a part which is sent twice at once is one of the two, never a mix.
async fn write_part(context: &Context, id: &str, number: i64, bytes: &[u8]) -> Result<()> {
    let folder = folder_of(context, id).ok_or_else(no_upload)?;
    tokio::fs::create_dir_all(&folder).await.map_err(|error| unwritten(&error))?;
    let draft = folder.join(format!("draft-{}", uuid::Uuid::new_v4().simple()));
    let written = async {
        tokio::fs::write(&draft, bytes).await?;
        tokio::fs::rename(&draft, part_file(&folder, number)).await
    };
    let written = written.await;
    if written.is_err() {
        let _ = tokio::fs::remove_file(&draft).await;
    }
    written.map_err(|error| unwritten(&error))
}

/// `PUT /{bucket}/{key}?uploadId=&partNumber=` with `x-amz-copy-source` : a part of a file which is there.
pub(super) async fn part_of_a_file(context: &Context, request: &Request<'_>) -> Result<Answer> {
    let query = request.query(&checks::S3_PART)?;
    let (id, number) = (query["uploadId"].as_str().unwrap_or_default(), query["partNumber"].as_i64().unwrap_or(1));
    let asked = request.asked;
    let (bucket, key) = source_of(asked)?;
    if bucket.is_empty() {
        return Err(StorageError::no_bucket());
    }
    if key.is_empty() {
        return Err(StorageError::not_found());
    }
    let upload = upload_of(context, request, id).await?;
    let source = storage::whole_row(context, request.caller, &bucket, &key).await?;
    let version = source["version"].as_str().unwrap_or_default();
    let size = source["metadata"]["size"].as_u64().unwrap_or(0);
    let modified =
        source["metadata"]["lastModified"].as_str().and_then(|time| chrono::DateTime::parse_from_rfc3339(time).ok());
    may_be_copied(
        asked,
        source["metadata"]["eTag"].as_str().unwrap_or_default(),
        modified.map(|time| time.timestamp()),
    )?;
    let bytes = match asked.header("x-amz-copy-source-range") {
        Some(range) => {
            let bounds =
                range.strip_prefix("bytes=").and_then(|range| range.split_once('-')).and_then(|(first, last)| {
                    let number = |text: &str| {
                        text.bytes().all(|byte| byte.is_ascii_digit()).then(|| text.parse::<u64>().ok()).flatten()
                    };
                    Some((number(first)?, number(last)?)).filter(|(first, last)| first <= last && *last < size)
                });
            let bounds = bounds.ok_or_else(|| fault(400, "InvalidRange", "invalid range provided"))?;
            storage::read_part(context, &bucket, &key, version, bounds).await?
        }
        None => storage::read_bytes(context, &bucket, &key, version).await?,
    };
    let etag = keep_part(context, request, (id, &upload, number), &bytes).await?;
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    Ok(Answer::document("CopyPartResult", json!({ "ETag": etag, "LastModified": now })))
}

/// What is known of the parts of an upload : their numbers and their `ETag`s.
async fn known_parts(context: &Context, id: &str) -> Result<Vec<(i64, String)>> {
    let sql = "SELECT coalesce(json_agg(json_build_array(p.part_number, p.etag) ORDER BY p.part_number), '[]')::text FROM \
               (SELECT DISTINCT ON (part_number) part_number, etag FROM storage.s3_multipart_uploads_parts WHERE upload_id = $1::text \
               ORDER BY part_number, created_at DESC) p";
    let rows = context.read_json(sql, &[Some(id.to_owned())]).await.map_err(|error| told(&error))?;
    let rows = rows.as_ref().and_then(Value::as_array).cloned().unwrap_or_default();
    Ok(rows.iter().filter_map(|row| Some((row[0].as_i64()?, row[1].as_str()?.to_owned()))).collect())
}

/// `POST /{bucket}/{key}?uploadId=` : the parts become the file.
pub(super) async fn complete(context: &Context, request: &Request<'_>) -> Result<Answer> {
    let query = request.query(&checks::S3_PARTS)?;
    let id = query["uploadId"].as_str().unwrap_or_default();
    let body = request.signed.body(request.asked)?;
    let document = super::s3_document::read(&body, request.asked.header("content-type"), &["Part"])?;
    let listed = match document {
        None | Some(Value::Null) => Vec::new(),
        Some(_) => {
            let body = request.document(&checks::S3_COMPLETE, &["Part"])?;
            body.get("CompleteMultipartUpload")
                .and_then(|complete| complete["Part"].as_array().cloned())
                .unwrap_or_default()
        }
    };
    let replaces = may_replace(request.asked)?;
    let upload = upload_of(context, request, id).await?;
    may_write(context, request, &upload, replaces).await.map_err(|error| held(error, replaces))?;
    let bare = |etag: &str| etag.trim_matches('"').to_owned();
    let listed: Vec<(i64, String)> = listed
        .iter()
        .map(|part| (part["PartNumber"].as_i64().unwrap_or(0), bare(part["ETag"].as_str().unwrap_or_default())))
        .collect();
    if listed.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
        let said = "The list of parts was not in ascending order. Parts must be ordered by part number.";
        return Err(fault(400, "InvalidPartOrder", said));
    }
    let known: Vec<(i64, String)> =
        known_parts(context, id).await?.into_iter().map(|(number, etag)| (number, bare(&etag))).collect();
    let wanted = if listed.is_empty() { &known } else { &listed };
    let folder = folder_of(context, id).ok_or_else(no_upload)?;
    let mut files = Vec::with_capacity(wanted.len());
    for (number, etag) in wanted {
        let file = part_file(&folder, *number);
        let found = known.iter().find(|(known, _)| known == number);
        let Some((_, own)) = found.filter(|_| file.is_file()) else {
            return Err(fault(400, "MissingPart", format!("Part {number} is missing for upload id {id}")));
        };
        if own != etag {
            return Err(fault(400, "InvalidChecksum", format!("Invalid ETag for part {number}")));
        }
        files.push(file);
    }
    let whole = folder.join(format!("whole-{}", uuid::Uuid::new_v4().simple()));
    let (size, md5) = joined(&files, &whole).await.map_err(|error| unwritten(&error))?;
    let text = |name: &str| upload.metadata[name].as_str().filter(|text| !text.is_empty()).map(str::to_owned);
    let sent = Sent {
        bytes: bytes::Bytes::new(),
        kind: text("mimetype").unwrap_or_else(|| "application/octet-stream".to_owned()),
        cache: text("cacheControl").unwrap_or_else(|| "no-cache".to_owned()),
        encoding: text("contentEncoding"),
        metadata: Some(upload.of_the_app.clone()),
        robots: None,
        expires: text("expires"),
    };
    let caller = request.caller;
    let content = Content::File(&whole, size, &md5);
    let place = (request.bucket, request.key);
    let kept = storage::keep(context, Some(caller), place, &sent, content, replaces, caller.user_id()).await;
    let _ = tokio::fs::remove_file(&whole).await;
    let kept = match kept {
        Ok(kept) => kept,
        Err(error) => {
            let error = held(error, replaces);
            // (It is too large however often it ends, or its place is taken for good.)
            if matches!(error.code.as_str(), "EntityTooLarge" | "PreconditionFailed") {
                forget(context, id).await;
            }
            return Err(error);
        }
    };
    forget(context, id).await;
    let (bucket, key) = place;
    let inside = json!({ "Location": format!("{bucket}/{key}"), "Bucket": bucket, "Key": key, "ETag": kept.etag });
    Ok(Answer::document("CompleteMultipartUploadResult", inside))
}

/// Writes the parts one after the other into a file : its size and its MD5.
async fn joined(parts: &[PathBuf], whole: &Path) -> std::io::Result<(u64, String)> {
    use md5::Digest as _;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let mut out = tokio::fs::File::create(whole).await?;
    let (mut hash, mut size) = (md5::Md5::new(), 0_u64);
    let mut buffer = vec![0; AT_ONCE];
    for part in parts {
        let mut part = tokio::fs::File::open(part).await?;
        loop {
            let read = part.read(&mut buffer).await?;
            if read == 0 {
                break;
            }
            hash.update(&buffer[..read]);
            size += read as u64;
            out.write_all(&buffer[..read]).await?;
        }
    }
    out.flush().await?;
    Ok((size, hex::encode(hash.finalize())))
}

/// `DELETE /{bucket}/{key}?uploadId=` : an upload is given up.
pub(super) async fn abort(context: &Context, request: &Request<'_>) -> Result<Answer> {
    let query = request.query(&checks::S3_PARTS)?;
    let id = query["uploadId"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or_else(|| fault(400, "InvalidUploadId", "Invalid upload id"))?;
    let upload = upload_of(context, request, id).await?;
    may_write(context, request, &upload, true).await?;
    forget(context, id).await;
    Ok(Answer::empty(204))
}

/// `GET /{bucket}/{key}?uploadId=` : the parts which came, as far as the caller may see them.
pub(super) async fn parts(context: &Context, request: &Request<'_>) -> Result<Answer> {
    let query = request.query(&checks::S3_PARTS)?;
    let id = query["uploadId"].as_str().filter(|id| !id.is_empty()).ok_or_else(|| missing_parameter("UploadId"))?;
    upload_of(context, request, id).await?;
    let most = query.get("max-parts").and_then(Value::as_i64).unwrap_or(MOST).min(MOST);
    let after = query.get("part-number-marker").and_then(Value::as_str);
    let sql = format!(
        "SELECT coalesce(json_agg(json_build_object('PartNumber', p.part_number, 'Size', p.size, 'LastModified', {}, 'ETag', p.etag) \
         ORDER BY p.part_number), '[]')::text FROM (SELECT DISTINCT ON (part_number) etag, part_number, size, created_at \
         FROM storage.s3_multipart_uploads_parts WHERE upload_id = $1::text AND part_number > coalesce(nullif($2::text, '')::integer, -1) \
         ORDER BY part_number, created_at DESC LIMIT $3::bigint) p",
        storage::js_time("p.created_at")
    );
    let values = vec![Some(id.to_owned()), after.map(str::to_owned), Some((most + 1).to_string())];
    let rows = storage::as_caller(context, request.caller, &[(&sql, values)]).await?;
    let mut parts = storage::json_of(&rows[0]).and_then(|rows| rows.as_array().cloned()).unwrap_or_default();
    let more = parts.len() > usize::try_from(most).unwrap_or(usize::MAX);
    parts.truncate(usize::try_from(most).unwrap_or(usize::MAX));
    let mut inside = json!({ "Bucket": request.bucket, "Key": request.key, "UploadId": id });
    if let Some(after) = after {
        inside["PartNumberMarker"] = json!(after);
    }
    if let Some(last) = parts.last().filter(|_| more) {
        inside["NextPartNumberMarker"] = last["PartNumber"].clone();
    }
    inside["MaxParts"] = json!(most);
    inside["IsTruncated"] = json!(more);
    inside["Part"] = Value::Array(parts);
    Ok(Answer::document("ListPartsResult", inside))
}

/// `GET /{bucket}?uploads` : the uploads which did not end, as far as the caller may see them.
pub(super) async fn uploads(context: &Context, request: &Request<'_>) -> Result<Answer> {
    let query = request.query(&checks::S3_UPLOADS)?;
    let text = |name: &str| query.get(name).and_then(Value::as_str);
    let encoding = query.get("encoding-type");
    let most = query.get("max-uploads").and_then(Value::as_i64).unwrap_or(MOST);
    storage::bucket_settings(context, request.bucket).await?;
    let (prefix, delimiter) = (text("prefix").unwrap_or_default(), text("delimiter").filter(|end| !end.is_empty()));
    let (after, after_upload) = (text("key-marker"), text("upload-id-marker"));
    // (Several uploads of one file are in the order they began. The one of the marker may be gone : the ones of its file come again.)
    let all = "SELECT u.id, u.key, u.created_at FROM storage.s3_multipart_uploads u WHERE u.bucket_id = $1::text \
               AND u.key COLLATE \"C\" LIKE $2::text || '%' AND ($3::text = '' OR u.key COLLATE \"C\" > $3::text OR \
               ($4::text <> '' AND u.key COLLATE \"C\" = $3::text AND coalesce((u.created_at, u.id COLLATE \"C\") > \
               (SELECT m.created_at, m.id COLLATE \"C\" FROM storage.s3_multipart_uploads m WHERE m.bucket_id = $1::text \
               AND m.key COLLATE \"C\" = $3::text AND m.id = $4::text), true))) \
               ORDER BY u.key COLLATE \"C\", u.created_at, u.id COLLATE \"C\" LIMIT $5::bigint";
    let by_folder = "SELECT f.id, f.key, f.created_at FROM storage.list_multipart_uploads_with_delimiter($1::text, $2::text, $6::text, \
                     $5::integer, $3::text, $4::text) f";
    let sql = format!(
        "SELECT coalesce(json_agg(json_build_object('id', l.id, 'key', l.key, 'created', {}) ORDER BY l.key COLLATE \"C\", l.created_at, l.id COLLATE \"C\"), \
         '[]')::text FROM ({}) l",
        storage::js_time("l.created_at"),
        if delimiter.is_some() { by_folder } else { all }
    );
    let mut values = vec![
        Some(request.bucket.to_owned()),
        Some(storage::like_literal(prefix)),
        Some(after.unwrap_or_default().to_owned()),
        Some(after_upload.unwrap_or_default().to_owned()),
        Some((most + 1).to_string()),
    ];
    values.extend(delimiter.map(|delimiter| Some(delimiter.to_owned())));
    let rows = storage::as_caller(context, request.caller, &[(&sql, values)]).await?;
    let rows = storage::json_of(&rows[0]).and_then(|rows| rows.as_array().cloned()).unwrap_or_default();
    // An upload below a folder is the folder, once.
    let mut entries: Vec<(String, Option<Value>, String)> = Vec::new();
    for row in &rows {
        let (key, id) = (row["key"].as_str().unwrap_or_default(), row["id"].as_str().unwrap_or_default());
        let end = delimiter
            .and_then(|delimiter| Some(prefix.len() + key.get(prefix.len()..)?.find(delimiter)? + delimiter.len()));
        match end {
            Some(end) if entries.last().is_some_and(|(last, of, _)| of.is_none() && *last == key[..end]) => {}
            Some(end) => entries.push((key[..end].to_owned(), None, id.to_owned())),
            None => entries.push((key.to_owned(), Some(row["created"].clone()), id.to_owned())),
        }
    }
    let whole = usize::try_from(most).unwrap_or(usize::MAX);
    let more = entries.len() > whole;
    entries.truncate(whole);
    let (mut uploads, mut folders) = (Vec::new(), Vec::new());
    for (key, created, id) in &entries {
        match created {
            Some(created) => uploads.push(json!({ "Key": written(key, encoding), "Initiated": created, "UploadId": id, "StorageClass": "STANDARD" })),
            None => folders.push(json!({ "Prefix": written(key, encoding) })),
        }
    }
    let last = entries.last().filter(|_| more);
    let fields = [
        ("Bucket", Some(json!(request.bucket))),
        ("Prefix", Some(written(prefix, encoding))),
        ("KeyMarker", after.map(|after| written(after, encoding))),
        ("UploadIdMarker", after_upload.map(|after| json!(after))),
        ("NextKeyMarker", last.map(|(key, _, _)| written(key, encoding))),
        ("NextUploadIdMarker", last.map(|(_, _, id)| json!(id))),
        ("Upload", Some(Value::Array(uploads))),
        ("IsTruncated", Some(json!(more))),
        ("MaxUploads", Some(json!(most))),
        ("Delimiter", delimiter.map(|delimiter| written(delimiter, encoding))),
        ("EncodingType", encoding.cloned()),
        ("CommonPrefixes", Some(Value::Array(folders))),
    ];
    let inside = fields.into_iter().filter_map(|(name, value)| Some((name.to_owned(), value?))).collect();
    Ok(Answer::document("ListMultipartUploadsResult", Value::Object(inside)))
}
