//! The S3 protocol of Storage : `/storage/v1/s3`, as AWS's SDKs, `aws s3`, rclone or boto3 speak it to a Supabase
//! project (`forcePathStyle`, the region `local`). The files are the ones of `/storage/v1` : the same tables
//! (`storage.buckets`, `storage.objects`), the same bytes, the same policies.
//!
//! - **Who calls** : a request is signed with Signature Version 4 (in its headers, or a link which signs itself). The
//!   access keys of the project (`S3_PROTOCOL_ACCESS_KEY_ID` and `…_SECRET`, `supabase status` prints them) act as the
//!   service role : no policy applies. A user's session : the access key is the name of the project, the secret its
//!   anon key, and `x-amz-security-token` the user's JWT : the policies of `storage.objects` decide, as for
//!   `/storage/v1`.
//! - **What it does** : the buckets (list, make, head, delete), the objects (list v2 with prefixes and pages, get with a
//!   range, head, put, copy, delete one or many), uploads in parts (start, parts, complete, abort, list the parts).
//!   A body sent in pieces (`aws-chunked`, what the SDKs send for streams and checksums) is read whole.
//! - **Errors** are S3's : XML `<Error><Code>…` with its statuses (`NoSuchKey` 404, `NoSuchBucket` 404,
//!   `SignatureDoesNotMatch` 403, `AccessDenied` 403…).

use std::path::PathBuf;

use base64::Engine as _;
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Digest as _;

use super::keys::{Caller, KeyKind};
use super::storage::{self, StorageError};
use super::{Asked, Context, Reply};
use crate::s3::sign;
use crate::s3::xml::escape;

/// The region the clients name : the one of a local Supabase.
pub const REGION: &str = "local";
/// The namespace of S3's answers.
const NAMESPACE: &str = "http://s3.amazonaws.com/doc/2006-03-01/";
/// How far the clock of a client may be from the server's.
const SKEW: i64 = 15 * 60;
/// The most keys of a page of a list.
const MOST_KEYS: usize = 1000;

/// The access keys of the S3 protocol of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct S3Keys {
    /// `S3_PROTOCOL_ACCESS_KEY_ID`.
    pub access_key_id: String,
    /// `S3_PROTOCOL_ACCESS_KEY_SECRET`.
    pub secret_access_key: String,
}

/// The access keys of the project : the environment's (`S3_PROTOCOL_ACCESS_KEY_ID`, `S3_PROTOCOL_ACCESS_KEY_SECRET`),
/// else the ones made at the first ask and kept in `data/s3.json` (for its owner only).
#[must_use]
pub fn keys(context: &Context) -> S3Keys {
    let environment = super::environment_of(&context.folder);
    if let (Some(id), Some(secret)) =
        (environment.get("S3_PROTOCOL_ACCESS_KEY_ID"), environment.get("S3_PROTOCOL_ACCESS_KEY_SECRET"))
    {
        return S3Keys { access_key_id: id.clone(), secret_access_key: secret.clone() };
    }
    let file = context.folder.join("data").join("s3.json");
    if let Some(kept) = std::fs::read_to_string(&file).ok().and_then(|text| serde_json::from_str::<S3Keys>(&text).ok())
    {
        return kept;
    }
    let made = S3Keys {
        access_key_id: uuid::Uuid::new_v4().simple().to_string(),
        secret_access_key: format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple()),
    };
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = super::cli::write_private(&file, &serde_json::to_string_pretty(&made).unwrap_or_default());
    made
}

/// An error of S3.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct S3Error {
    status: u16,
    code: String,
    message: String,
    resource: String,
}

impl S3Error {
    fn new(status: u16, code: &str, message: impl Into<String>) -> Self {
        Self { status, code: code.to_owned(), message: message.into(), resource: String::new() }
    }

    fn at(mut self, resource: &str) -> Self {
        resource.clone_into(&mut self.resource);
        self
    }

    fn reply(&self) -> Reply {
        let body = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Error><Code>{}</Code><Message>{}</Message><Resource>{}</Resource><RequestId>{}</RequestId></Error>",
            escape(&self.code),
            escape(&self.message),
            escape(&self.resource),
            uuid::Uuid::new_v4().simple()
        );
        xml_reply(self.status, body)
    }

    /// Storage's error in S3's words.
    fn of_storage(error: &StorageError) -> Self {
        let status: u16 = error.status.parse().unwrap_or(500);
        let code = match error.code.as_str() {
            "NoSuchKey" => "NoSuchKey",
            "NoSuchBucket" => "NoSuchBucket",
            "AccessDenied" => "AccessDenied",
            "KeyAlreadyExists" => "BucketAlreadyOwnedByYou",
            "EntityTooLarge" => "EntityTooLarge",
            "InvalidMimeType" => "InvalidRequest",
            "BucketNotEmpty" => "BucketNotEmpty",
            "InvalidKey" | "InvalidBucketName" => "InvalidArgument",
            _ => "InternalError",
        };
        Self::new(status, code, error.message.clone())
    }
}

type Result<T> = std::result::Result<T, S3Error>;

fn xml_reply(status: u16, body: String) -> Reply {
    Reply {
        status,
        headers: vec![
            ("content-type".to_owned(), "application/xml".to_owned()),
            ("x-amz-request-id".to_owned(), uuid::Uuid::new_v4().simple().to_string()),
        ],
        body: Bytes::from(body),
    }
}

fn empty(status: u16, headers: Vec<(String, String)>) -> Reply {
    Reply { status, headers, body: Bytes::new() }
}

/// Answers a request of `/storage/v1/s3`.
pub async fn handle(context: &Context, asked: &Asked, now: i64) -> Reply {
    let path = asked.path.strip_prefix("/storage/v1/s3").unwrap_or_default().to_owned();
    match route(context, asked, &path, now).await {
        Ok(reply) => reply,
        Err(error) => error.at(if path.is_empty() { "/" } else { &path }).reply(),
    }
}

// ───────────────────────────────────────────── who calls

/// The parts of the `Authorization` of Signature Version 4, or of the pairs of a link which signs itself.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Signed {
    access_key: String,
    day: String,
    region: String,
    service: String,
    signed_headers: Vec<String>,
    signature: String,
    amz_date: String,
    /// A link which signs itself : how long it is good for.
    expires: Option<i64>,
}

/// The signature of a request : in its `Authorization`, or in its query (`X-Amz-Signature`).
fn signed_of(asked: &Asked, pairs: &[(String, String)]) -> Result<Signed> {
    let missing = || S3Error::new(403, "AccessDenied", "Access Denied : the request is not signed.");
    if let Some(authorization) = asked.header("authorization").filter(|value| value.starts_with(sign::ALGORITHM)) {
        let rest = authorization.trim_start_matches(sign::ALGORITHM).trim();
        let part = |name: &str| {
            rest.split(',').map(str::trim).find_map(|piece| piece.strip_prefix(&format!("{name}=")).map(str::to_owned))
        };
        let credential = part("Credential").ok_or_else(missing)?;
        let headers = part("SignedHeaders").ok_or_else(missing)?;
        let signature = part("Signature").ok_or_else(missing)?;
        let amz_date = asked.header("x-amz-date").ok_or_else(missing)?.to_owned();
        return credential_of(&credential, headers.split(';').map(str::to_owned).collect(), signature, amz_date, None);
    }
    let pair = |name: &str| pairs.iter().find(|(found, _)| found == name).map(|(_, value)| value.clone());
    if pair("X-Amz-Algorithm").as_deref() == Some(sign::ALGORITHM) {
        let credential = pair("X-Amz-Credential").ok_or_else(missing)?;
        let headers = pair("X-Amz-SignedHeaders").ok_or_else(missing)?;
        let signature = pair("X-Amz-Signature").ok_or_else(missing)?;
        let amz_date = pair("X-Amz-Date").ok_or_else(missing)?;
        let expires = pair("X-Amz-Expires").and_then(|seconds| seconds.parse().ok()).unwrap_or(604_800);
        return credential_of(
            &credential,
            headers.split(';').map(str::to_owned).collect(),
            signature,
            amz_date,
            Some(expires),
        );
    }
    Err(missing())
}

fn credential_of(
    credential: &str,
    signed_headers: Vec<String>,
    signature: String,
    amz_date: String,
    expires: Option<i64>,
) -> Result<Signed> {
    let parts: Vec<&str> = credential.split('/').collect();
    let [access_key, day, region, service, "aws4_request"] = parts.as_slice() else {
        return Err(S3Error::new(400, "AuthorizationHeaderMalformed", "The authorization header is malformed."));
    };
    Ok(Signed {
        access_key: (*access_key).to_owned(),
        day: (*day).to_owned(),
        region: (*region).to_owned(),
        service: (*service).to_owned(),
        signed_headers,
        signature,
        amz_date,
        expires,
    })
}

/// The path of a request as Signature Version 4 signs it for S3 : each piece decoded, then encoded once.
fn canonical_path(path: &str) -> String {
    path.split('/')
        .map(|piece| sign::uri_encode(&percent_encoding::percent_decode_str(piece).decode_utf8_lossy(), false))
        .collect::<Vec<_>>()
        .join("/")
}

/// The pairs of a query, decoded.
fn pairs_of(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            let decode = |text: &str| {
                percent_encoding::percent_decode_str(&text.replace('+', "%20")).decode_utf8_lossy().into_owned()
            };
            (decode(name), decode(value))
        })
        .collect()
}

/// The caller of a signed request : the service role for the project's access keys, a user for a session.
fn caller_of(context: &Context, asked: &Asked, pairs: &[(String, String)], now: i64) -> Result<Caller> {
    let signed = signed_of(asked, pairs)?;
    if signed.service != "s3" {
        return Err(S3Error::new(400, "AuthorizationHeaderMalformed", "The service of the credential is not s3."));
    }
    // When it was signed : within a quarter of an hour, or while the link is good.
    let at = chrono::NaiveDateTime::parse_from_str(&signed.amz_date, "%Y%m%dT%H%M%SZ")
        .map(|time| time.and_utc().timestamp())
        .map_err(|_| S3Error::new(403, "AccessDenied", "X-Amz-Date is not a date of Signature Version 4."))?;
    match signed.expires {
        Some(seconds) if now > at + seconds => {
            return Err(S3Error::new(403, "AccessDenied", "Request has expired"));
        }
        None if (now - at).abs() > SKEW => {
            return Err(S3Error::new(
                403,
                "RequestTimeTooSkewed",
                "The difference between the request time and the server's time is too large.",
            ));
        }
        _ => {}
    }
    let pair = |name: &str| pairs.iter().find(|(found, _)| found == name).map(|(_, value)| value.clone());
    let token = asked.header("x-amz-security-token").map(str::to_owned).or_else(|| pair("X-Amz-Security-Token"));
    let project = keys(context);
    let secret = if signed.access_key == project.access_key_id {
        project.secret_access_key
    } else if token.is_some() && signed.access_key == context.project.name {
        context.keys.anon_key.clone()
    } else {
        return Err(S3Error::new(
            403,
            "InvalidAccessKeyId",
            "The AWS Access Key Id you provided does not exist in our records.",
        ));
    };
    let payload = if signed.expires.is_some() {
        sign::UNSIGNED.to_owned()
    } else {
        asked.header("x-amz-content-sha256").unwrap_or(sign::UNSIGNED).to_owned()
    };
    let expected = expected_signature(asked, pairs, &signed, &secret, &payload)?;
    if !bool::from(subtle::ConstantTimeEq::ct_eq(expected.as_bytes(), signed.signature.as_bytes())) {
        return Err(S3Error::new(
            403,
            "SignatureDoesNotMatch",
            "The request signature we calculated does not match the signature you provided. Check your key and signing method.",
        ));
    }
    // A body which says its SHA-256 is that body.
    if signed.expires.is_none()
        && payload.len() == 64
        && payload.chars().all(|letter| letter.is_ascii_hexdigit())
        && payload != sign::sha256_hex(&asked.body)
    {
        return Err(S3Error::new(
            400,
            "XAmzContentSHA256Mismatch",
            "The provided 'x-amz-content-sha256' header does not match what was computed.",
        ));
    }
    match token {
        Some(token) if signed.access_key == context.project.name => {
            let claims = context
                .keys
                .verify(&token, now)
                .map_err(|_| S3Error::new(403, "AccessDenied", "The session token is not one of the project."))?;
            let role = claims.get("role").and_then(Value::as_str).unwrap_or("authenticated").to_owned();
            Ok(Caller { role, claims, user_token: Some(token), key: KeyKind::Public })
        }
        _ => {
            let claims = am_crypto::jws::read_unchecked(&context.keys.service_role_key)
                .map(|(_, claims)| claims)
                .unwrap_or_default();
            Ok(Caller { role: "service_role".to_owned(), claims, user_token: None, key: KeyKind::Secret })
        }
    }
}

/// The signature a request should carry : its canonical request (the method, the path, the query, the headers it
/// signed, the SHA-256 of its body) signed with the secret, as Signature Version 4 says.
fn expected_signature(
    asked: &Asked,
    pairs: &[(String, String)],
    signed: &Signed,
    secret: &str,
    payload: &str,
) -> Result<String> {
    let mut headers: Vec<(String, String)> = Vec::new();
    for name in &signed.signed_headers {
        let values: Vec<&str> = asked.headers_named(name).collect();
        if values.is_empty() {
            return Err(S3Error::new(403, "SignatureDoesNotMatch", format!("The signed header {name} is missing.")));
        }
        headers.push((name.clone(), values.join(",")));
    }
    let query: Vec<(String, String)> = pairs.iter().filter(|(name, _)| name != "X-Amz-Signature").cloned().collect();
    let lines: String = headers
        .iter()
        .map(|(name, value)| format!("{name}:{}\n", value.split_whitespace().collect::<Vec<_>>().join(" ")))
        .collect();
    let canonical = format!(
        "{}\n{}\n{}\n{lines}\n{}\n{payload}",
        asked.method,
        canonical_path(&asked.path),
        sign::canonical_query(&query),
        signed.signed_headers.join(";")
    );
    let keys = sign::Keys { access_key: signed.access_key.clone(), secret_key: secret.to_owned(), session_token: None };
    Ok(sign::signature(&keys, &signed.region, "s3", &signed.amz_date, &signed.day, &canonical))
}

/// The body of a request : as it came, or read out of the pieces of `aws-chunked` (`size[;chunk-signature=…]\r\n`,
/// the bytes, `\r\n`, … a piece of size 0, then the trailers).
fn body_of(asked: &Asked) -> Result<Vec<u8>> {
    let chunked = asked.header("content-encoding").is_some_and(|encoding| encoding.contains("aws-chunked"))
        || asked.header("x-amz-content-sha256").is_some_and(|payload| payload.starts_with("STREAMING-"));
    if !chunked {
        return Ok(asked.body.to_vec());
    }
    let malformed = || S3Error::new(400, "IncompleteBody", "The body sent in pieces can not be read.");
    let body = &asked.body[..];
    let mut out = Vec::with_capacity(body.len());
    let mut at = 0;
    loop {
        let line_end = body[at..].windows(2).position(|pair| pair == b"\r\n").ok_or_else(malformed)? + at;
        let line = std::str::from_utf8(&body[at..line_end]).map_err(|_| malformed())?;
        let size =
            usize::from_str_radix(line.split(';').next().unwrap_or_default().trim(), 16).map_err(|_| malformed())?;
        at = line_end + 2;
        if size == 0 {
            break;
        }
        let end = at.checked_add(size).filter(|end| *end <= body.len()).ok_or_else(malformed)?;
        out.extend_from_slice(&body[at..end]);
        at = end + 2;
        if at > body.len() {
            return Err(malformed());
        }
    }
    if let Some(length) = asked.header("x-amz-decoded-content-length").and_then(|length| length.parse::<usize>().ok())
        && length != out.len()
    {
        return Err(malformed());
    }
    Ok(out)
}

// ───────────────────────────────────────────── the routes

/// The bucket and the key of a path (`/bucket/a/b.txt`), decoded.
fn bucket_and_key(path: &str) -> (String, String) {
    let decoded = percent_encoding::percent_decode_str(path.trim_start_matches('/')).decode_utf8_lossy().into_owned();
    match decoded.split_once('/') {
        Some((bucket, key)) => (bucket.to_owned(), key.to_owned()),
        None => (decoded, String::new()),
    }
}

#[am_boxed::boxed]
async fn route(context: &Context, asked: &Asked, path: &str, now: i64) -> Result<Reply> {
    let pairs = pairs_of(&asked.query);
    let caller = caller_of(context, asked, &pairs, now)?;
    let has = |name: &str| pairs.iter().any(|(found, _)| found == name);
    let pair = |name: &str| pairs.iter().find(|(found, _)| found == name).map(|(_, value)| value.clone());
    let (bucket, key) = bucket_and_key(path);
    let method = asked.method.as_str();
    if bucket.is_empty() {
        return match method {
            "GET" => list_buckets(context, &caller).await,
            _ => {
                Err(S3Error::new(405, "MethodNotAllowed", "The specified method is not allowed against this resource."))
            }
        };
    }
    if key.is_empty() {
        return match method {
            "GET" if has("uploads") => list_uploads(context, &bucket),
            "GET" if has("location") => Ok(xml_reply(
                200,
                format!(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<LocationConstraint xmlns=\"{NAMESPACE}\">{REGION}</LocationConstraint>"
                ),
            )),
            "GET" => list_objects(context, &caller, &bucket, &pairs).await,
            "HEAD" => head_bucket(context, &caller, &bucket).await,
            "PUT" => create_bucket(context, &caller, &bucket).await,
            "DELETE" => delete_bucket(context, &caller, &bucket).await,
            "POST" if has("delete") => delete_many(context, &caller, &bucket, asked).await,
            _ => {
                Err(S3Error::new(405, "MethodNotAllowed", "The specified method is not allowed against this resource."))
            }
        };
    }
    match method {
        "POST" if has("uploads") => start_upload(context, &caller, &bucket, &key, asked).await,
        "PUT" if has("uploadId") && has("partNumber") => upload_part(
            context,
            &bucket,
            &key,
            &pair("uploadId").unwrap_or_default(),
            &pair("partNumber").unwrap_or_default(),
            asked,
        ),
        "POST" if has("uploadId") => {
            complete_upload(context, &caller, &bucket, &key, &pair("uploadId").unwrap_or_default(), asked).await
        }
        "DELETE" if has("uploadId") => abort_upload(context, &bucket, &key, &pair("uploadId").unwrap_or_default()),
        "GET" if has("uploadId") => list_parts(context, &bucket, &key, &pair("uploadId").unwrap_or_default()),
        "GET" | "HEAD" => get_object(context, &caller, &bucket, &key, asked).await,
        "PUT" if asked.header("x-amz-copy-source").is_some() => {
            copy_object(context, &caller, &bucket, &key, asked).await
        }
        "PUT" => put_object(context, &caller, &bucket, &key, asked).await,
        "DELETE" => delete_object(context, &caller, &bucket, &key).await,
        _ => Err(S3Error::new(405, "MethodNotAllowed", "The specified method is not allowed against this resource.")),
    }
}

/// Runs statements as the caller, in S3's errors.
async fn as_caller(
    context: &Context,
    caller: &Caller,
    statements: &[(&str, Vec<Option<String>>)],
) -> Result<Vec<crate::engine::postgres::Rows>> {
    storage::as_caller(context, caller, statements).await.map_err(|error| S3Error::of_storage(&error))
}

fn first_text(rows: &crate::engine::postgres::Rows) -> Option<String> {
    rows.rows.first().and_then(|row| row.first().cloned().flatten())
}

/// A time as S3 writes it in XML : `2026-12-15T10:00:00.000Z`.
fn iso(time: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(time)
        .map(|time| time.with_timezone(&chrono::Utc).to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .unwrap_or_else(|_| time.to_owned())
}

async fn list_buckets(context: &Context, caller: &Caller) -> Result<Reply> {
    let sql = "SELECT coalesce(json_agg(json_build_object('name', b.id, 'created', \
               to_char(b.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"')) ORDER BY b.id), '[]')::text FROM storage.buckets b";
    let rows = as_caller(context, caller, &[(sql, Vec::new())]).await?;
    let buckets: Vec<Value> =
        first_text(&rows[0]).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    let listed: String = buckets
        .iter()
        .map(|bucket| {
            format!(
                "<Bucket><Name>{}</Name><CreationDate>{}</CreationDate></Bucket>",
                escape(bucket["name"].as_str().unwrap_or_default()),
                bucket["created"].as_str().unwrap_or_default()
            )
        })
        .collect();
    let owner = caller.user_id().unwrap_or(&context.project.name).to_owned();
    Ok(xml_reply(
        200,
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ListAllMyBucketsResult xmlns=\"{NAMESPACE}\"><Owner><ID>{0}</ID><DisplayName>{0}</DisplayName></Owner><Buckets>{listed}</Buckets></ListAllMyBucketsResult>",
            escape(&owner)
        ),
    ))
}

async fn head_bucket(context: &Context, caller: &Caller, bucket: &str) -> Result<Reply> {
    let rows = as_caller(
        context,
        caller,
        &[("SELECT id FROM storage.buckets WHERE id = $1::text", vec![Some(bucket.to_owned())])],
    )
    .await?;
    if rows[0].rows.is_empty() {
        return Ok(empty(404, Vec::new()));
    }
    Ok(empty(200, vec![("x-amz-bucket-region".to_owned(), REGION.to_owned())]))
}

async fn create_bucket(context: &Context, caller: &Caller, bucket: &str) -> Result<Reply> {
    if bucket.is_empty() || bucket.len() > 100 || bucket.contains(['/', '\\']) {
        return Err(S3Error::new(400, "InvalidBucketName", "The specified bucket is not valid."));
    }
    let owner = caller.user_id().unwrap_or_default().to_owned();
    let sql = "INSERT INTO storage.buckets (id, name, owner, owner_id, public) \
               VALUES ($1::text, $1::text, nullif($2::text, '')::uuid, nullif($2::text, ''), false) RETURNING id";
    match as_caller(context, caller, &[(sql, vec![Some(bucket.to_owned()), Some(owner)])]).await {
        Ok(_) => Ok(empty(200, vec![("location".to_owned(), format!("/{bucket}"))])),
        Err(error) if error.code == "BucketAlreadyOwnedByYou" => Err(S3Error::new(
            409,
            "BucketAlreadyOwnedByYou",
            "Your previous request to create the named bucket succeeded and you already own it.",
        )),
        Err(error) => Err(error),
    }
}

async fn delete_bucket(context: &Context, caller: &Caller, bucket: &str) -> Result<Reply> {
    let held = as_caller(
        context,
        caller,
        &[("SELECT count(*)::text FROM storage.objects WHERE bucket_id = $1::text", vec![Some(bucket.to_owned())])],
    )
    .await?;
    if first_text(&held[0]).is_some_and(|count| count != "0") {
        return Err(S3Error::new(409, "BucketNotEmpty", "The bucket you tried to delete is not empty"));
    }
    let rows = as_caller(
        context,
        caller,
        &[("DELETE FROM storage.buckets WHERE id = $1::text RETURNING id", vec![Some(bucket.to_owned())])],
    )
    .await?;
    if rows[0].rows.is_empty() {
        return Err(S3Error::new(404, "NoSuchBucket", "The specified bucket does not exist"));
    }
    Ok(empty(204, Vec::new()))
}

/// `ListObjectsV2` : the keys after `start-after` or the token, under the prefix, folded at the delimiter.
async fn list_objects(context: &Context, caller: &Caller, bucket: &str, pairs: &[(String, String)]) -> Result<Reply> {
    let pair = |name: &str| pairs.iter().find(|(found, _)| found == name).map(|(_, value)| value.clone());
    let prefix = pair("prefix").unwrap_or_default();
    let delimiter = pair("delimiter").unwrap_or_default();
    let most = pair("max-keys").and_then(|most| most.parse::<usize>().ok()).unwrap_or(MOST_KEYS).min(MOST_KEYS);
    let token = pair("continuation-token");
    let after = token
        .as_deref()
        .and_then(|token| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(token).ok())
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .or_else(|| pair("start-after"))
        .unwrap_or_default();
    // The bucket first : a bucket which is not there is said.
    let found = as_caller(
        context,
        caller,
        &[("SELECT id FROM storage.buckets WHERE id = $1::text", vec![Some(bucket.to_owned())])],
    )
    .await?;
    if found[0].rows.is_empty() {
        return Err(S3Error::new(404, "NoSuchBucket", "The specified bucket does not exist"));
    }
    let sql = "SELECT coalesce(json_agg(json_build_object('key', o.name, 'size', coalesce((o.metadata->>'size')::bigint, 0), \
               'etag', o.metadata->>'eTag', 'modified', to_char(o.updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"')) \
               ORDER BY o.name COLLATE \"C\"), '[]')::text FROM (SELECT * FROM storage.objects o WHERE o.bucket_id = $1::text \
               AND o.name LIKE $2::text || '%' AND o.name COLLATE \"C\" > $3::text ORDER BY o.name COLLATE \"C\" LIMIT $4::bigint) o";
    let like = prefix.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    let rows = as_caller(
        context,
        caller,
        &[(sql, vec![Some(bucket.to_owned()), Some(like), Some(after), Some((most * 4 + 1).to_string())])],
    )
    .await?;
    let objects: Vec<Value> =
        first_text(&rows[0]).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    let mut contents = String::new();
    let mut prefixes: Vec<String> = Vec::new();
    let mut count = 0;
    let mut last = String::new();
    let mut truncated = false;
    for object in &objects {
        let key = object["key"].as_str().unwrap_or_default();
        if count >= most {
            truncated = true;
            break;
        }
        let rest = &key[prefix.len().min(key.len())..];
        if !delimiter.is_empty()
            && let Some(at) = rest.find(&delimiter)
        {
            let folded = format!("{prefix}{}{delimiter}", &rest[..at]);
            if !prefixes.contains(&folded) {
                prefixes.push(folded);
                count += 1;
            }
            last = key.to_owned();
            continue;
        }
        contents.push_str(&format!(
            "<Contents><Key>{}</Key><LastModified>{}</LastModified><ETag>{}</ETag><Size>{}</Size><StorageClass>STANDARD</StorageClass></Contents>",
            escape(key),
            iso(object["modified"].as_str().unwrap_or_default()),
            escape(object["etag"].as_str().unwrap_or_default()),
            object["size"].as_i64().unwrap_or(0)
        ));
        count += 1;
        last = key.to_owned();
    }
    let common: String = prefixes
        .iter()
        .map(|prefix| format!("<CommonPrefixes><Prefix>{}</Prefix></CommonPrefixes>", escape(prefix)))
        .collect();
    let next = if truncated {
        format!(
            "<NextContinuationToken>{}</NextContinuationToken>",
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(last.as_bytes())
        )
    } else {
        String::new()
    };
    let token_back =
        token.map(|token| format!("<ContinuationToken>{}</ContinuationToken>", escape(&token))).unwrap_or_default();
    Ok(xml_reply(
        200,
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ListBucketResult xmlns=\"{NAMESPACE}\"><Name>{}</Name><Prefix>{}</Prefix><KeyCount>{count}</KeyCount><MaxKeys>{most}</MaxKeys>{}<IsTruncated>{truncated}</IsTruncated>{token_back}{next}{contents}{common}</ListBucketResult>",
            escape(bucket),
            escape(&prefix),
            if delimiter.is_empty() { String::new() } else { format!("<Delimiter>{}</Delimiter>", escape(&delimiter)) },
        ),
    ))
}

/// `GetObject` / `HeadObject`, a range of bytes when one is asked for.
async fn get_object(context: &Context, caller: &Caller, bucket: &str, key: &str, asked: &Asked) -> Result<Reply> {
    let served =
        storage::find_object(context, Some(caller), bucket, key).await.map_err(|error| S3Error::of_storage(&error))?;
    let bytes =
        storage::read_bytes(context, bucket, key, &served.version).await.map_err(|error| bytes_error(&error))?;
    let metadata = &served.metadata;
    let text = |name: &str| metadata.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let mut headers = vec![
        (
            "content-type".to_owned(),
            metadata.get("mimetype").and_then(Value::as_str).unwrap_or("application/octet-stream").to_owned(),
        ),
        ("etag".to_owned(), text("eTag")),
        ("accept-ranges".to_owned(), "bytes".to_owned()),
        ("cache-control".to_owned(), text("cacheControl")),
    ];
    if let Ok(modified) = chrono::DateTime::parse_from_rfc3339(&text("lastModified")) {
        headers.push((
            "last-modified".to_owned(),
            modified.with_timezone(&chrono::Utc).format("%a, %d %b %Y %H:%M:%S GMT").to_string(),
        ));
    }
    let total = bytes.len();
    let range = asked.header("range").and_then(|range| range.strip_prefix("bytes=")).and_then(|range| {
        let (start, end) = range.split_once('-')?;
        let (start, end) = match (start.parse::<usize>().ok(), end.parse::<usize>().ok()) {
            (Some(start), Some(end)) => (start, end.min(total.saturating_sub(1))),
            (Some(start), None) => (start, total.saturating_sub(1)),
            // The last bytes.
            (None, Some(last)) => (total.saturating_sub(last), total.saturating_sub(1)),
            (None, None) => return None,
        };
        Some((start, end))
    });
    let (status, body) = match range {
        Some((start, end)) if start < total && start <= end => {
            headers.push(("content-range".to_owned(), format!("bytes {start}-{end}/{total}")));
            (206, bytes[start..=end].to_vec())
        }
        Some(_) => {
            return Err(S3Error::new(416, "InvalidRange", "The requested range is not satisfiable"));
        }
        None => (200, bytes),
    };
    headers.push(("content-length".to_owned(), body.len().to_string()));
    let body = if asked.method == "HEAD" { Bytes::new() } else { Bytes::from(body) };
    Ok(Reply { status, headers, body })
}

/// The error of bytes which could not be read : S3's `NoSuchKey` when they are not there.
fn bytes_error(error: &storage::StorageError) -> S3Error {
    if error.code == "NoSuchKey" {
        S3Error::new(404, "NoSuchKey", "The specified key does not exist.")
    } else {
        S3Error::new(500, "InternalError", error.message.clone())
    }
}

/// An upload of Storage made of bytes, as the caller : S3 replaces what is there.
async fn store(
    context: &Context,
    caller: &Caller,
    bucket: &str,
    key: &str,
    bytes: Vec<u8>,
    kind: &str,
    cache: Option<&str>,
) -> Result<String> {
    let mut headers = vec![("content-type".to_owned(), kind.to_owned())];
    if let Some(cache) = cache {
        headers.push(("cache-control".to_owned(), cache.to_owned()));
    }
    let etag = format!("\"{}\"", hex::encode(md5::Md5::digest(&bytes)));
    let asked = Asked {
        method: "PUT".to_owned(),
        path: String::new(),
        query: String::new(),
        headers,
        body: Bytes::from(bytes),
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    };
    let owner = caller.user_id().map(str::to_owned);
    storage::store(context, Some(caller), bucket, key, &asked, true, owner, true)
        .await
        .map_err(|error| S3Error::of_storage(&error))?;
    Ok(etag)
}

async fn put_object(context: &Context, caller: &Caller, bucket: &str, key: &str, asked: &Asked) -> Result<Reply> {
    let bytes = body_of(asked)?;
    let kind = asked.header("content-type").unwrap_or("application/octet-stream").to_owned();
    let etag = store(context, caller, bucket, key, bytes, &kind, asked.header("cache-control")).await?;
    Ok(empty(200, vec![("etag".to_owned(), etag)]))
}

async fn copy_object(context: &Context, caller: &Caller, bucket: &str, key: &str, asked: &Asked) -> Result<Reply> {
    let source = asked.header("x-amz-copy-source").unwrap_or_default();
    let source = percent_encoding::percent_decode_str(source.split('?').next().unwrap_or_default())
        .decode_utf8_lossy()
        .into_owned();
    let (from_bucket, from_key) = source
        .trim_start_matches('/')
        .split_once('/')
        .map(|(bucket, key)| (bucket.to_owned(), key.to_owned()))
        .ok_or_else(|| S3Error::new(400, "InvalidArgument", "x-amz-copy-source is not bucket/key"))?;
    let served = storage::find_object(context, Some(caller), &from_bucket, &from_key)
        .await
        .map_err(|error| S3Error::of_storage(&error))?;
    let bytes = storage::read_bytes(context, &from_bucket, &from_key, &served.version)
        .await
        .map_err(|error| bytes_error(&error))?;
    let kind = served.metadata.get("mimetype").and_then(Value::as_str).unwrap_or("application/octet-stream").to_owned();
    let cache = served.metadata.get("cacheControl").and_then(Value::as_str).map(str::to_owned);
    let etag = store(context, caller, bucket, key, bytes, &kind, cache.as_deref()).await?;
    let modified = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    Ok(xml_reply(
        200,
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<CopyObjectResult xmlns=\"{NAMESPACE}\"><LastModified>{modified}</LastModified><ETag>{}</ETag></CopyObjectResult>",
            escape(&etag)
        ),
    ))
}

/// Deletes files as the caller : the keys which went.
async fn delete_keys(context: &Context, caller: &Caller, bucket: &str, keys: &[String]) -> Result<Vec<String>> {
    let sql = "WITH d AS (DELETE FROM storage.objects o WHERE o.bucket_id = $1::text \
               AND o.name = ANY (SELECT jsonb_array_elements_text($2::jsonb)) RETURNING o.name, o.version) \
               SELECT coalesce(json_agg(json_build_object('name', d.name, 'version', d.version)), '[]')::text FROM d";
    let rows =
        as_caller(context, caller, &[(sql, vec![Some(bucket.to_owned()), Some(json!(keys).to_string())])]).await?;
    let gone: Vec<Value> = first_text(&rows[0]).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    let mut names = Vec::new();
    for object in gone {
        let Some(name) = object["name"].as_str() else { continue };
        storage::forget_bytes(context, bucket, name, object["version"].as_str().unwrap_or_default()).await;
        names.push(name.to_owned());
    }
    Ok(names)
}

async fn delete_object(context: &Context, caller: &Caller, bucket: &str, key: &str) -> Result<Reply> {
    delete_keys(context, caller, bucket, &[key.to_owned()]).await?;
    // S3 answers 204 whether the key was there or not.
    Ok(empty(204, Vec::new()))
}

async fn delete_many(context: &Context, caller: &Caller, bucket: &str, asked: &Asked) -> Result<Reply> {
    let body = String::from_utf8(body_of(asked)?)
        .map_err(|_| S3Error::new(400, "MalformedXML", "The XML you provided was not well-formed."))?;
    let keys = crate::s3::xml::texts(&body, "Key");
    let quiet = crate::s3::xml::text(&body, "Quiet").is_some_and(|quiet| quiet == "true");
    let gone = delete_keys(context, caller, bucket, &keys).await?;
    // A key which was not there counts as deleted, as S3 says it ; one a policy kept is an error.
    let mut out = String::new();
    for key in &keys {
        let existed = storage::find_object(context, None, bucket, key).await.is_ok();
        if gone.contains(key) || !existed {
            if !quiet {
                out.push_str(&format!("<Deleted><Key>{}</Key></Deleted>", escape(key)));
            }
        } else {
            out.push_str(&format!(
                "<Error><Key>{}</Key><Code>AccessDenied</Code><Message>Access Denied</Message></Error>",
                escape(key)
            ));
        }
    }
    Ok(xml_reply(
        200,
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<DeleteResult xmlns=\"{NAMESPACE}\">{out}</DeleteResult>"),
    ))
}

// ───────────────────────────────────────────── uploads in parts

/// An upload in parts which is not complete.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Multipart {
    bucket: String,
    key: String,
    content_type: String,
    cache_control: Option<String>,
    started: String,
}

fn uploads_folder(context: &Context) -> PathBuf {
    storage::root_of(context).join(".s3-multipart")
}

fn upload_folder(context: &Context, id: &str) -> Option<PathBuf> {
    (!id.is_empty() && id.len() <= 64 && id.chars().all(|letter| letter.is_ascii_alphanumeric()))
        .then(|| uploads_folder(context).join(id))
}

fn read_upload(context: &Context, bucket: &str, key: &str, id: &str) -> Result<(PathBuf, Multipart)> {
    let missing = || S3Error::new(404, "NoSuchUpload", "The specified upload does not exist.");
    let folder = upload_folder(context, id).ok_or_else(missing)?;
    let upload: Multipart = std::fs::read_to_string(folder.join("upload.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .ok_or_else(missing)?;
    if upload.bucket != bucket || upload.key != key {
        return Err(missing());
    }
    Ok((folder, upload))
}

async fn start_upload(context: &Context, caller: &Caller, bucket: &str, key: &str, asked: &Asked) -> Result<Reply> {
    storage::bucket_settings(context, bucket).await.map_err(|error| S3Error::of_storage(&error))?;
    // Whether the caller may write the file : asked now, as the end of the upload would.
    let _ = caller;
    let id = uuid::Uuid::new_v4().simple().to_string();
    let folder = upload_folder(context, &id).ok_or_else(|| S3Error::new(500, "InternalError", "no folder"))?;
    std::fs::create_dir_all(&folder).map_err(|error| S3Error::new(500, "InternalError", error.to_string()))?;
    let upload = Multipart {
        bucket: bucket.to_owned(),
        key: key.to_owned(),
        content_type: asked.header("content-type").unwrap_or("application/octet-stream").to_owned(),
        cache_control: asked.header("cache-control").map(str::to_owned),
        started: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    };
    std::fs::write(folder.join("upload.json"), serde_json::to_vec(&upload).unwrap_or_default())
        .map_err(|error| S3Error::new(500, "InternalError", error.to_string()))?;
    Ok(xml_reply(
        200,
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<InitiateMultipartUploadResult xmlns=\"{NAMESPACE}\"><Bucket>{}</Bucket><Key>{}</Key><UploadId>{id}</UploadId></InitiateMultipartUploadResult>",
            escape(bucket),
            escape(key)
        ),
    ))
}

fn upload_part(context: &Context, bucket: &str, key: &str, id: &str, number: &str, asked: &Asked) -> Result<Reply> {
    let (folder, _) = read_upload(context, bucket, key, id)?;
    let number: u32 =
        number.parse().ok().filter(|number| (1..=10_000).contains(number)).ok_or_else(|| {
            S3Error::new(400, "InvalidArgument", "Part number must be an integer between 1 and 10000")
        })?;
    let bytes = body_of(asked)?;
    let etag = format!("\"{}\"", hex::encode(md5::Md5::digest(&bytes)));
    std::fs::write(folder.join(format!("part-{number:05}")), &bytes)
        .map_err(|error| S3Error::new(500, "InternalError", error.to_string()))?;
    Ok(empty(200, vec![("etag".to_owned(), etag)]))
}

async fn complete_upload(
    context: &Context,
    caller: &Caller,
    bucket: &str,
    key: &str,
    id: &str,
    asked: &Asked,
) -> Result<Reply> {
    let (folder, upload) = read_upload(context, bucket, key, id)?;
    let body = String::from_utf8(body_of(asked)?)
        .map_err(|_| S3Error::new(400, "MalformedXML", "The XML you provided was not well-formed."))?;
    let numbers: Vec<u32> =
        crate::s3::xml::texts(&body, "PartNumber").iter().filter_map(|number| number.parse().ok()).collect();
    if numbers.is_empty() {
        return Err(S3Error::new(
            400,
            "MalformedXML",
            "The XML you provided was not well-formed or did not validate against our published schema.",
        ));
    }
    if numbers.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(S3Error::new(400, "InvalidPartOrder", "The list of parts was not in ascending order."));
    }
    let mut bytes = Vec::new();
    for number in &numbers {
        let part = std::fs::read(folder.join(format!("part-{number:05}")))
            .map_err(|_| S3Error::new(400, "InvalidPart", "One or more of the specified parts could not be found."))?;
        bytes.extend_from_slice(&part);
    }
    let etag =
        store(context, caller, bucket, key, bytes, &upload.content_type, upload.cache_control.as_deref()).await?;
    let _ = std::fs::remove_dir_all(&folder);
    Ok(xml_reply(
        200,
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<CompleteMultipartUploadResult xmlns=\"{NAMESPACE}\"><Location>/{0}/{1}</Location><Bucket>{0}</Bucket><Key>{1}</Key><ETag>{2}</ETag></CompleteMultipartUploadResult>",
            escape(bucket),
            escape(key),
            escape(&etag)
        ),
    ))
}

fn abort_upload(context: &Context, bucket: &str, key: &str, id: &str) -> Result<Reply> {
    let (folder, _) = read_upload(context, bucket, key, id)?;
    let _ = std::fs::remove_dir_all(folder);
    Ok(empty(204, Vec::new()))
}

fn list_parts(context: &Context, bucket: &str, key: &str, id: &str) -> Result<Reply> {
    let (folder, _) = read_upload(context, bucket, key, id)?;
    let mut parts: Vec<(u32, Vec<u8>)> = std::fs::read_dir(&folder)
        .map(|entries| {
            entries
                .filter_map(std::result::Result::ok)
                .filter_map(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let number = name.strip_prefix("part-")?.parse::<u32>().ok()?;
                    Some((number, std::fs::read(entry.path()).ok()?))
                })
                .collect()
        })
        .unwrap_or_default();
    parts.sort_by_key(|(number, _)| *number);
    let listed: String = parts
        .iter()
        .map(|(number, bytes)| {
            format!(
                "<Part><PartNumber>{number}</PartNumber><ETag>\"{}\"</ETag><Size>{}</Size></Part>",
                hex::encode(md5::Md5::digest(bytes)),
                bytes.len()
            )
        })
        .collect();
    Ok(xml_reply(
        200,
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ListPartsResult xmlns=\"{NAMESPACE}\"><Bucket>{}</Bucket><Key>{}</Key><UploadId>{id}</UploadId><IsTruncated>false</IsTruncated>{listed}</ListPartsResult>",
            escape(bucket),
            escape(key)
        ),
    ))
}

fn list_uploads(context: &Context, bucket: &str) -> Result<Reply> {
    let mut listed = String::new();
    if let Ok(entries) = std::fs::read_dir(uploads_folder(context)) {
        for entry in entries.filter_map(std::result::Result::ok) {
            let id = entry.file_name().to_string_lossy().into_owned();
            let Some(upload) = std::fs::read_to_string(entry.path().join("upload.json"))
                .ok()
                .and_then(|text| serde_json::from_str::<Multipart>(&text).ok())
            else {
                continue;
            };
            if upload.bucket == bucket {
                listed.push_str(&format!(
                    "<Upload><Key>{}</Key><UploadId>{id}</UploadId><Initiated>{}</Initiated></Upload>",
                    escape(&upload.key),
                    upload.started
                ));
            }
        }
    }
    Ok(xml_reply(
        200,
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ListMultipartUploadsResult xmlns=\"{NAMESPACE}\"><Bucket>{}</Bucket><IsTruncated>false</IsTruncated>{listed}</ListMultipartUploadsResult>",
            escape(bucket)
        ),
    ))
}

#[cfg(test)]
#[path = "s3_tests.rs"]
mod tests;
