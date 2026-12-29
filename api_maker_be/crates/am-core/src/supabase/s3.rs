//! The S3 protocol of Storage : `/storage/v1/s3`, as AWS's SDKs, `aws s3`, rclone or boto3 speak it to a Supabase
//! project (`forcePathStyle`, the region `local`). The files are the ones of `/storage/v1` : the same tables
//! (`storage.buckets`, `storage.objects`), the same bytes, the same policies.
//!
//! - **Who calls** : a request is signed with Signature Version 4 ([`super::s3_signature`]). The access keys of the project
//!   (`S3_PROTOCOL_ACCESS_KEY_ID` and `…_SECRET`, `supabase status` prints them) act as the service role : no policy applies. A user's
//!   session : the access key is the name of the project, the secret its anon key, and `x-amz-security-token` the user's JWT : the
//!   policies of `storage.objects` decide, as for `/storage/v1`.
//! - **What it does** : the buckets (list, make, head, delete), the files (lists of both versions, get and head with a range and
//!   conditions, put, a form of a page, copy, delete one or many, attributes), uploads in parts ([`super::s3_parts`]).
//! - **What it answers** are Storage's documents ([`super::s3_document`]), its errors too : `<Error><Resource>…<Code>…<Message>…`.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::keys::Caller;
use super::s3_document::{Answer, Body, read};
use super::s3_signature::{Signed, check, denied};
use super::storage::{self, Content, Copy, Result, StorageError};
use super::storage_checks as checks;
use super::storage_form::Upload;
use super::storage_serve::{Given, HTTP_TIME, given, http_time, is_among};
use super::{Asked, Context, Reply};

/// The region the clients name : the one of a local Supabase.
pub const REGION: &str = "local";
/// The most keys of a page of a list.
const MOST_KEYS: i64 = 1000;
/// The most buckets of a page of their list.
const MOST_BUCKETS: i64 = 10_000;
/// The parameters which make another request of one to a bucket, and of one to a file.
const OF_A_BUCKET: [&str; 6] = ["lifecycle", "versioning", "uploads", "delete", "location", "list-type"];
const OF_A_FILE: [&str; 5] = ["partNumber", "uploadId", "uploads", "attributes", "tagging"];
/// What S3 has and Storage has not, of a bucket and of a file : a request which would write one is refused.
const NOT_OF_A_BUCKET: [&str; 28] = [
    "abac",
    "accelerate",
    "acl",
    "analytics",
    "cors",
    "default-storage-class",
    "encryption",
    "intelligent-tiering",
    "inventory",
    "logging",
    "metadataAnnotationTable",
    "metadataConfiguration",
    "metadataInventoryTable",
    "metadataJournalTable",
    "metadataTable",
    "metrics",
    "notification",
    "object-lock",
    "ownershipControls",
    "policy",
    "policyStatus",
    "publicAccessBlock",
    "replication",
    "requestPayment",
    "session",
    "tagging",
    "versions",
    "website",
];
const NOT_OF_A_FILE: [&str; 11] = [
    "acl",
    "annotation",
    "encryption",
    "legal-hold",
    "part",
    "renameObject",
    "restore",
    "retention",
    "select",
    "tagging",
    "torrent",
];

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

/// An error whose code is S3's.
pub(super) fn fault(status: u16, code: &str, said: impl Into<String>) -> StorageError {
    StorageError::new(status, code, said, code)
}

pub(super) fn missing_parameter(name: &str) -> StorageError {
    fault(400, "MissingParameter", format!("Missing Required Parameter {name}"))
}

/// A condition of the request which does not hold.
pub(super) fn not_held() -> StorageError {
    fault(412, "PreconditionFailed", "At least one of the pre-conditions you specified did not hold")
}

fn refusal(error: &StorageError, path: &str) -> Answer {
    let resource: Vec<&str> = path.split('/').filter(|piece| !piece.is_empty()).collect();
    let mut said = json!({ "Resource": resource.join("/"), "Code": error.code, "Message": error.message });
    if error.code == "RequestTimeTooSkewed" {
        said["ServerTime"] = json!(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true));
    }
    Answer { status: error.status.parse().unwrap_or(500), headers: Vec::new(), body: Body::Document("Error", said) }
}

/// Answers a request of `/storage/v1/s3`.
pub async fn handle(context: &Context, asked: &Asked, now: i64) -> Reply {
    let path = asked.path.strip_prefix("/storage/v1/s3").unwrap_or_default().to_owned();
    if !matches!(asked.method.as_str(), "GET" | "HEAD" | "PUT" | "POST" | "DELETE") {
        return storage::no_route(asked, &format!("/s3{path}"));
    }
    let answer = super::storage_told::of(context, asked, route(context, asked, &path, now)).await;
    let answer = answer.unwrap_or_else(|error| refusal(&error, &path));
    answer.reply(&asked.method, asked.header("accept"))
}

/// The pairs of a query, decoded.
fn pairs_of(query: &str) -> Vec<(String, String)> {
    am_supabase::rest::parse::pairs(query)
}

/// The bucket and the key of a path (`/bucket/a/b.txt`), decoded.
fn bucket_and_key(path: &str) -> (String, String) {
    let decoded = |text: &str| percent_encoding::percent_decode_str(text).decode_utf8_lossy().into_owned();
    let path = path.strip_prefix('/').unwrap_or(path);
    let (bucket, key) = path.split_once('/').unwrap_or((path, ""));
    (decoded(bucket), decoded(key))
}

/// A request, read.
pub(super) struct Request<'a> {
    /// It, with the headers a link carries in its address.
    pub(super) asked: &'a Asked,
    /// Its signature.
    pub(super) signed: &'a Signed,
    /// Who asks.
    pub(super) caller: &'a Caller,
    /// The bucket.
    pub(super) bucket: &'a str,
    /// The file, empty for the bucket itself.
    pub(super) key: &'a str,
    /// Its query.
    query: Value,
}

impl Request<'_> {
    /// Whether a parameter is there, with a value or without one.
    fn has(&self, name: &str) -> bool {
        self.query.get(name).is_some()
    }

    fn text(&self, name: &str) -> Option<&str> {
        self.query.get(name).and_then(Value::as_str)
    }

    /// The query, as its shape says it.
    pub(super) fn query(&self, shape: &checks::Shape) -> Result<Map<String, Value>> {
        checks::checked("Querystring", self.query.clone(), shape).map_err(listed)
    }

    /// The document of the request, as its shape says it.
    pub(super) fn document(&self, shape: &checks::Shape, lists: &[&str]) -> Result<Map<String, Value>> {
        let body = self.signed.body(self.asked)?;
        let document = read(&body, self.asked.header("content-type"), lists)?;
        let document = document.ok_or_else(|| fault(400, "InvalidRequest", " must have required property 'Body'"))?;
        checks::checked("Body", document, shape).map_err(listed)
    }

    /// Whether every header of S3 which came is signed (one which somebody added on the way would change what is done).
    pub(super) fn is_covered(&self) -> Result<()> {
        let is_guarded = |name: &str| {
            name.starts_with("x-amz-") && !matches!(name, "x-amz-content-sha256" | "x-amz-cf-id" | "x-amz-request-id")
        };
        self.signed.covers(self.asked, is_guarded)
    }

    /// The first parameter which is one of these.
    fn one_of(&self, names: &[&str]) -> Option<&str> {
        self.query.as_object()?.keys().map(String::as_str).find(|name| names.contains(name))
    }

    /// Whether a request which writes carries nothing which would make another one of it.
    fn is_only(&self, own: &[&str]) -> Result<()> {
        let all: &[&str] = if self.key.is_empty() { &OF_A_BUCKET } else { &OF_A_FILE };
        let others: Vec<&str> = all.iter().copied().filter(|name| !own.contains(name)).collect();
        self.one_of(&others).map_or(Ok(()), |name| {
            Err(fault(405, "MethodNotAllowed", format!("The request contains an incompatible query parameter: {name}")))
        })
    }
}

/// An error of a check as this door says it : `Querystring, max-keys must be integer`.
fn listed(mut error: StorageError) -> StorageError {
    if let Some((place, said)) = error.message.split_once(" must ") {
        error.message = format!("{} must {said}", place.replace('/', ", "));
    }
    error
}

#[am_boxed::boxed]
async fn route(context: &Context, asked: &Asked, path: &str, now: i64) -> Result<Answer> {
    let pairs = pairs_of(&asked.query);
    let (bucket, key) = bucket_and_key(path);
    let signed = check(context, asked, &pairs, &bucket, now)?;
    // The headers a link carries in its address are the ones of the request.
    let mut asked = asked.clone();
    for (name, value) in &signed.of_the_link {
        asked.headers.retain(|(found, _)| found != name);
        asked.headers.push((name.clone(), value.clone()));
    }
    let caller = &signed.caller;
    let query = checks::query_of(&asked.query);
    let request = Request { asked: &asked, signed: &signed, caller, bucket: &bucket, key: &key, query };
    let is_write = !matches!(asked.method.as_str(), "GET" | "HEAD");
    if asked.method == "PUT" && !key.is_empty() {
        signed.covers(&asked, |name| name == "x-amz-copy-source")?;
    }
    if is_write {
        let names: &[&str] = if key.is_empty() { &NOT_OF_A_BUCKET } else { &NOT_OF_A_FILE };
        if let Some(name) = request.one_of(names) {
            return Err(fault(501, "NotImplemented", format!("The {name} subresource is not implemented")));
        }
    }
    if key.is_empty() { of_a_bucket(context, &request).await } else { of_a_file(context, &request).await }
}

fn no_forms(request: &Request<'_>) -> Result<()> {
    let kind = request.asked.header("content-type").unwrap_or_default();
    if kind.to_ascii_lowercase().starts_with("multipart/form-data") {
        return Err(fault(400, "InvalidRequest", "Multipart form data not supported"));
    }
    Ok(())
}

async fn of_a_bucket(context: &Context, request: &Request<'_>) -> Result<Answer> {
    let caller = request.caller;
    let bucket = request.bucket;
    match request.asked.method.as_str() {
        "GET" if bucket.is_empty() => list_buckets(context, request).await,
        "GET" | "PUT" | "DELETE" if request.has("lifecycle") => Err(StorageError::no_feature("object lifecycles")),
        "GET" if request.has("versioning") => versioning_of(context, caller, bucket).await,
        "GET" if request.has("uploads") => super::s3_parts::uploads(context, request).await,
        "GET" if request.has("location") => {
            head_bucket(context, caller, bucket).await?;
            Ok(Answer::document("LocationConstraint", json!(REGION)))
        }
        "GET" => list_files(context, request).await,
        "HEAD" => {
            head_bucket(context, caller, bucket).await?;
            Ok(Answer::empty(200).with("x-amz-bucket-region", REGION))
        }
        "PUT" if request.has("versioning") => {
            request.is_only(&["versioning"])?;
            change_versioning(context, request).await
        }
        "PUT" => {
            request.is_only(&[])?;
            no_forms(request)?;
            request.signed.covers(request.asked, |name| name == "x-amz-acl")?;
            create_bucket(context, request).await
        }
        "DELETE" => {
            request.is_only(&[])?;
            delete_bucket(context, caller, bucket).await
        }
        "POST" if request.signed.form.is_some() => {
            request.is_only(&[])?;
            put_form(context, request).await
        }
        "POST" if request.has("delete") => {
            request.is_only(&["delete"])?;
            delete_many(context, request).await
        }
        _ => Ok(Answer::empty(404)),
    }
}

async fn of_a_file(context: &Context, request: &Request<'_>) -> Result<Answer> {
    let method = request.asked.method.as_str();
    let in_parts = request.has("uploadId");
    let is_part = in_parts && request.has("partNumber");
    let is_copy = request.asked.header("x-amz-copy-source").is_some();
    if matches!(method, "PUT" | "POST" | "DELETE") {
        no_forms(request)?;
    }
    match method {
        "PUT" if is_part => {
            request.is_only(&["uploadId", "partNumber"])?;
            request.is_covered()?;
            if is_copy {
                super::s3_parts::part_of_a_file(context, request).await
            } else {
                super::s3_parts::part(context, request).await
            }
        }
        "PUT" => {
            request.is_only(&[])?;
            request.is_covered()?;
            if is_copy { copy_file(context, request).await } else { put_file(context, request).await }
        }
        "POST" if in_parts => {
            request.is_only(&["uploadId"])?;
            super::s3_parts::complete(context, request).await
        }
        "POST" if request.has("uploads") => {
            request.is_only(&["uploads"])?;
            request.is_covered()?;
            super::s3_parts::begin(context, request).await
        }
        "POST" => Ok(Answer::empty(404)),
        "DELETE" if in_parts => {
            request.is_only(&["uploadId"])?;
            super::s3_parts::abort(context, request).await
        }
        "DELETE" => {
            request.is_only(&[])?;
            delete_file(context, request).await
        }
        "GET" if in_parts => super::s3_parts::parts(context, request).await,
        "GET" if request.has("attributes") => attributes(context, request).await,
        "GET" if request.has("tagging") => {
            storage::find_object(context, Some(request.caller), request.bucket, request.key).await?;
            Ok(Answer::document("Tagging", json!({ "TagSet": null })))
        }
        "GET" => get_file(context, request).await,
        _ => head_file(context, request).await,
    }
}

// ───────────────────────────────────────────── buckets

/// `GET /` : the buckets ; page by page when a parameter asks for some of them.
async fn list_buckets(context: &Context, request: &Request<'_>) -> Result<Answer> {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    let query = request.query(&checks::S3_BUCKETS)?;
    let text = |name: &str| query.get(name).and_then(Value::as_str);
    if text("bucket-region").is_some_and(|region| !region.eq_ignore_ascii_case(REGION)) {
        let said = "Requests with bucket-region specified must be made to the corresponding regional endpoint";
        return Err(fault(400, "InvalidArgument", said));
    }
    let is_paged =
        ["prefix", "continuation-token", "max-buckets", "bucket-region"].iter().any(|name| query.contains_key(*name));
    let after = match text("continuation-token").filter(|token| !token.is_empty()) {
        Some(token) => {
            let name = STANDARD.decode(token).ok().and_then(|bytes| String::from_utf8(bytes).ok());
            let name = name.filter(|name| !name.contains('\0'));
            Some(name.ok_or_else(|| fault(400, "InvalidParameter", "Invalid Parameter continuation token"))?)
        }
        None => None,
    };
    let most = query.get("max-buckets").and_then(Value::as_i64).or(is_paged.then_some(MOST_BUCKETS));
    let sql = format!(
        "SELECT coalesce(json_agg(json_build_object('Name', b.name, 'CreationDate', {}) ORDER BY b.name), '[]')::text FROM \
         (SELECT name, created_at FROM storage.buckets WHERE ($1::text IS NULL OR name COLLATE \"C\" LIKE $1::text) \
         AND ($2::text IS NULL OR name > $2::text) ORDER BY name ASC LIMIT $3::bigint) b",
        storage::js_time("b.created_at")
    );
    let prefix =
        text("prefix").filter(|prefix| !prefix.is_empty()).map(|prefix| format!("{}%", storage::like_literal(prefix)));
    let values = vec![prefix, after, most.map(|most| (most + 1).to_string())];
    let rows = storage::as_caller(context, request.caller, &[(&sql, values)]).await?;
    let mut buckets = storage::json_of(&rows[0]).and_then(|rows| rows.as_array().cloned()).unwrap_or_default();
    let whole = most.and_then(|most| usize::try_from(most).ok()).unwrap_or(usize::MAX);
    let more = buckets.len() > whole;
    buckets.truncate(whole);
    let last =
        buckets.last().filter(|_| more).and_then(|bucket| bucket["Name"].as_str()).map(|name| STANDARD.encode(name));
    if is_paged {
        buckets.iter_mut().for_each(|bucket| bucket["BucketRegion"] = json!(REGION));
    }
    let mut inside = json!({ "Buckets": { "Bucket": buckets } });
    if let Some(token) = last {
        inside["ContinuationToken"] = json!(token);
    }
    if let Some(prefix) = text("prefix") {
        inside["Prefix"] = json!(prefix);
    }
    Ok(Answer::document("ListAllMyBucketsResult", inside))
}

/// A bucket the caller may see.
async fn head_bucket(context: &Context, caller: &Caller, bucket: &str) -> Result<()> {
    let sql = "SELECT id FROM storage.buckets WHERE id = $1::text";
    let rows = storage::as_caller(context, caller, &[(sql, vec![Some(bucket.to_owned())])]).await?;
    if rows[0].rows.is_empty() { Err(StorageError::no_bucket()) } else { Ok(()) }
}

/// `PUT /{bucket}` : a new bucket, for everybody to read with `x-amz-acl: public-read`.
async fn create_bucket(context: &Context, request: &Request<'_>) -> Result<Answer> {
    let bucket = request.bucket;
    let is_public = request.asked.header("x-amz-acl") == Some("public-read");
    let body = json!({ "id": bucket, "name": bucket, "public": is_public });
    let made = storage::create_bucket(context, request.caller, body.as_object().unwrap_or(&Map::new())).await;
    match made {
        Ok(_) => Ok(Answer::empty(200).with("location", format!("/{bucket}"))),
        Err(error) if error.code == "BucketAlreadyExists" => {
            Err(fault(409, "BucketAlreadyOwnedByYou", "The bucket you tried to create already exists, and you own it"))
        }
        Err(error) => Err(error),
    }
}

async fn delete_bucket(context: &Context, caller: &Caller, bucket: &str) -> Result<Answer> {
    match storage::delete_bucket(context, caller, bucket.to_owned()).await {
        Ok(_) => Ok(Answer::empty(204)),
        Err(error) if error.code == "ResourceNotEmpty" => Err(fault(409, "BucketNotEmpty", error.message)),
        Err(error) => Err(error),
    }
}

/// `GET /{bucket}?versioning` : nothing, for a bucket which never had one.
async fn versioning_of(context: &Context, caller: &Caller, bucket: &str) -> Result<Answer> {
    let sql = "SELECT coalesce(to_json(to_jsonb(b) ->> 'versioning_status'), '\"DISABLED\"')::text FROM storage.buckets b WHERE b.id = $1::text";
    let rows = storage::as_caller(context, caller, &[(sql, vec![Some(bucket.to_owned())])]).await?;
    let status = storage::json_of(&rows[0]).ok_or_else(StorageError::no_bucket)?;
    let inside = match status.as_str() {
        Some("ENABLED") => json!({ "Status": "Enabled" }),
        Some("SUSPENDED") => json!({ "Status": "Suspended" }),
        _ => json!(""),
    };
    Ok(Answer::document("VersioningConfiguration", inside))
}

/// `PUT /{bucket}?versioning` : what is asked for is read, and older versions of files are not kept.
async fn change_versioning(context: &Context, request: &Request<'_>) -> Result<Answer> {
    let malformed = || {
        let said = "The XML you provided was not well-formed or did not validate against our published schema";
        fault(400, "MalformedXML", said)
    };
    let body = request.document(&checks::S3_VERSIONING, &[])?;
    let configuration = body.get("VersioningConfiguration").cloned().unwrap_or_default();
    let (mut status, mut mfa) = (None, None);
    match &configuration {
        Value::String(text) if text.trim().is_empty() => {}
        Value::Object(fields) => {
            for (name, value) in fields {
                match name.as_str() {
                    "Status" => status = Some(value.as_str().unwrap_or_default()),
                    "MfaDelete" => mfa = Some(value.as_str().unwrap_or_default()),
                    _ => return Err(malformed()),
                }
            }
        }
        _ => return Err(malformed()),
    }
    match mfa {
        None | Some("Disabled") => {}
        Some("Enabled") => return Err(not_supported("MFA delete")),
        Some(_) => return Err(malformed()),
    }
    match status {
        None => Err(fault(400, "IllegalVersioningConfigurationException", "The Versioning element must be specified")),
        Some("Enabled" | "Suspended") => {
            head_bucket(context, request.caller, request.bucket).await?;
            Err(StorageError::no_feature("object versioning"))
        }
        Some(_) => Err(malformed()),
    }
}

fn not_supported(name: &str) -> StorageError {
    super::unmet::note(|| name.to_owned());
    fault(409, "NotSupported", format!("The feature {name} is not enabled for this resource"))
}

// ───────────────────────────────────────────── lists

/// A text as a list writes it : encoded when that is asked for (`encoding-type=url`).
pub(super) fn written(text: &str, encoding: Option<&Value>) -> Value {
    if encoding.is_some() { json!(crate::s3::sign::uri_encode(text, false)) } else { json!(text) }
}

/// `GET /{bucket}` : the files of a bucket, as both versions of the list tell them.
async fn list_files(context: &Context, request: &Request<'_>) -> Result<Answer> {
    let is_second = request.text("list-type") == Some("2");
    let query = request.query(if is_second { &checks::S3_PAGES } else { &checks::S3_LIST })?;
    let text = |name: &str| query.get(name).and_then(Value::as_str);
    let encoding = query.get("encoding-type");
    let most = query.get("max-keys").and_then(Value::as_i64).unwrap_or(MOST_KEYS).min(MOST_KEYS);
    storage::bucket_settings(context, request.bucket).await?;
    let (prefix, delimiter) = (text("prefix").unwrap_or_default(), text("delimiter"));
    let (after, token) =
        if is_second { (text("start-after"), text("continuation-token")) } else { (text("marker"), None) };
    let found =
        super::storage_pages::of_s3(context, request.caller, request.bucket, (prefix, delimiter), (after, token), most)
            .await?;
    let name = |entry: &Value| written(entry["name"].as_str().unwrap_or_default(), encoding);
    let mut contents = Vec::with_capacity(found.files.len());
    for file in &found.files {
        let mut said = json!({ "Key": name(file) });
        if let Some(updated) = file["updated_at"].as_str() {
            said["LastModified"] = json!(updated);
        }
        if let Some(etag) = file["metadata"]["eTag"].as_str() {
            said["ETag"] = json!(etag);
        }
        said["Size"] = json!(file["metadata"]["size"].as_u64().unwrap_or(0));
        said["StorageClass"] = json!("STANDARD");
        contents.push(said);
    }
    let folders: Vec<Value> = found.folders.iter().map(|folder| json!({ "Prefix": name(folder) })).collect();
    let count = contents.len() + folders.len();
    let mut inside = Map::new();
    let mut say = |name: &str, value: Option<Value>| {
        if let Some(value) = value {
            inside.insert(name.to_owned(), value);
        }
    };
    say("Name", Some(json!(request.bucket)));
    say("Prefix", Some(written(prefix, encoding)));
    let is_truncated = json!(found.next.is_some());
    let after = after.map(|after| written(after, encoding));
    let shown_delimiter = delimiter.map(|delimiter| written(delimiter, encoding));
    if is_second {
        say("ContinuationToken", token.map(|token| json!(token)));
        say("StartAfter", after);
        say("Contents", Some(Value::Array(contents)));
        say("IsTruncated", Some(is_truncated));
        say("MaxKeys", Some(json!(most)));
        say("Delimiter", shown_delimiter);
        say("EncodingType", encoding.cloned());
        say("KeyCount", Some(json!(count)));
        say("CommonPrefixes", Some(Value::Array(folders)));
        say("NextContinuationToken", found.next.map(|(token, _)| json!(token)));
    } else {
        say("Delimiter", shown_delimiter);
        say("Marker", after);
        // (S3 says where the next page begins for folders alone : else it is the last file of this one.)
        let next = found.next.filter(|_| delimiter.is_some_and(|delimiter| !delimiter.is_empty()));
        say("NextMarker", next.map(|(_, name)| written(&name, encoding)));
        say("MaxKeys", Some(json!(most)));
        say("IsTruncated", Some(is_truncated));
        say("Contents", Some(Value::Array(contents)));
        say("CommonPrefixes", Some(Value::Array(folders)));
        say("EncodingType", encoding.cloned());
    }
    Ok(Answer::document("ListBucketResult", Value::Object(inside)))
}

// ───────────────────────────────────────────── files which are read

/// One version of a file is asked for : there is one, and it has no name.
fn no_versions(request: &Request<'_>) -> Result<()> {
    if request.text("versionId").is_some_and(|version| !version.is_empty()) {
        return Err(not_supported("S3 object versioning (versionId)"));
    }
    Ok(())
}

/// Whether a text may be the value of a header.
fn is_header(value: &str) -> bool {
    value.len() <= 8192
        && value.chars().all(|letter| letter == '\t' || (letter >= ' ' && letter != '\u{7f}' && letter <= '\u{ff}'))
}

/// What the app says of a file, as headers (`x-amz-meta-…`) ; what no header can carry is counted.
fn said_by_the_app(row: &Value) -> Vec<(String, String)> {
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut missing = 0;
    for (name, value) in row["user_metadata"].as_object().into_iter().flatten() {
        let is_name = !name.is_empty()
            && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte));
        match value.as_str().filter(|value| is_name && value.is_ascii() && is_header(value)) {
            Some(value) => {
                let name = format!("x-amz-meta-{}", name.to_ascii_lowercase());
                match headers.iter_mut().find(|(found, _)| *found == name) {
                    Some((_, before)) => *before = format!("{before},{value}"),
                    None => headers.push((name, value.to_owned())),
                }
            }
            None => missing += 1,
        }
    }
    if missing > 0 {
        headers.push(("x-amz-missing-meta".to_owned(), missing.to_string()));
    }
    headers
}

/// A time of a row or of a file's metadata.
fn time_of(text: Option<&str>) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    chrono::DateTime::parse_from_rfc3339(text?).ok()
}

fn http_date(time: chrono::DateTime<chrono::FixedOffset>) -> String {
    time.with_timezone(&chrono::Utc).format(HTTP_TIME).to_string()
}

/// A date of `Expires`, as HTTP writes one : a browser's, one of a mail, one of ISO 8601. None : it is no date.
pub(super) fn expires_of(text: Option<&str>) -> Option<String> {
    let text = text?.trim();
    let seconds = http_time(text)
        .or_else(|| chrono::DateTime::parse_from_rfc2822(text).ok().map(|time| time.timestamp()))
        .or_else(|| chrono::DateTime::parse_from_rfc3339(text).ok().map(|time| time.timestamp()))
        .or_else(|| {
            let day = chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()?;
            Some(day.and_hms_opt(0, 0, 0)?.and_utc().timestamp())
        })?;
    chrono::DateTime::from_timestamp(seconds, 0).map(|time| time.format(HTTP_TIME).to_string())
}

/// `GET /{bucket}/{key}`.
async fn get_file(context: &Context, request: &Request<'_>) -> Result<Answer> {
    let (bucket, key) = (request.bucket, request.key);
    let expires = request.text("response-expires").filter(|text| !text.is_empty());
    let expires = match expires {
        Some(text) => Some(
            expires_of(Some(text))
                .ok_or_else(|| fault(400, "InvalidParameter", "Invalid Parameter response-expires"))?,
        ),
        None => None,
    };
    no_versions(request)?;
    let row = storage::whole_row(context, request.caller, bucket, key).await?;
    let version = row["version"].as_str().unwrap_or_default();
    let text = |name: &str| row["metadata"][name].as_str().filter(|text| is_header(text)).unwrap_or_default();
    let modified = time_of(row["metadata"]["lastModified"].as_str()).or_else(|| time_of(row["updated_at"].as_str()));
    // The row says how long the file is. One which does not : the file is read.
    let mut whole = None;
    let size = match row["metadata"]["size"].as_u64() {
        Some(size) => size,
        None => whole.insert(storage::read_bytes(context, bucket, key, version).await?).len() as u64,
    };
    let given = given(request.asked, text("eTag"), modified.map(|time| time.timestamp()), size)?;
    let mut answer = match given {
        Given::Unchanged => Answer::empty(304).with("content-length", size.to_string()),
        Given::Part(first, last) => {
            let part = match whole {
                Some(bytes) => bytes[first as usize..=last as usize].to_vec(),
                None => storage::read_part(context, bucket, key, version, (first, last)).await?,
            };
            let answer = Answer { status: 206, body: Body::Bytes(part.into()), ..Answer::default() };
            answer
                .with("content-range", format!("bytes {first}-{last}/{size}"))
                .with("content-length", (last - first + 1).to_string())
        }
        Given::Whole => {
            let bytes = match whole {
                Some(bytes) => bytes,
                None => storage::read_bytes(context, bucket, key, version).await?,
            };
            let length = bytes.len().to_string();
            Answer { status: 200, body: Body::Bytes(bytes.into()), ..Answer::default() }.with("content-length", length)
        }
    };
    let or = |text: &str, other: &str| if text.is_empty() { other.to_owned() } else { text.to_owned() };
    let mut told = vec![
        ("content-type", or(text("mimetype"), "application/octet-stream")),
        ("cache-control", or(text("cacheControl"), "no-cache")),
        ("content-encoding", text("contentEncoding").to_owned()),
        ("content-disposition", String::new()),
        ("content-language", String::new()),
        ("expires", text("expires").to_owned()),
    ];
    for (name, value) in &mut told {
        if let Some(said) = request.text(&format!("response-{name}")).filter(|said| !said.is_empty() && is_header(said))
        {
            said.clone_into(value);
        }
        match (*name, &expires) {
            ("expires", Some(expires)) => expires.clone_into(value),
            ("content-type", _) if answer.status == 304 => value.clear(),
            _ => {}
        }
    }
    for (name, value) in told {
        answer = answer.with(name, value);
    }
    answer = answer.with("accept-ranges", "bytes").with("etag", text("eTag"));
    answer = answer.with("last-modified", modified.map(http_date).unwrap_or_default());
    answer.headers.extend(said_by_the_app(&row));
    Ok(answer)
}

/// The range of a `HEAD`, as S3 reads one : what is no range of bytes says nothing.
fn range_of_a_head(range: &str, size: u64) -> Result<Option<(u64, u64)>> {
    let Some((start, end)) = range.strip_prefix("bytes=").and_then(|range| range.split_once('-')) else {
        return Ok(None);
    };
    let number = |text: &str| {
        let digits = text.bytes().all(|byte| byte.is_ascii_digit());
        digits
            .then(|| {
                if text.is_empty() {
                    Some(None)
                } else {
                    text.parse::<i64>().ok().map(|number| Some(number.unsigned_abs()))
                }
            })
            .flatten()
    };
    let (Some(start), Some(end)) = (number(start), number(end)) else { return Ok(None) };
    let first = match (start, end) {
        (None, None) => return Ok(None),
        (Some(start), Some(end)) if start > end => return Ok(None),
        (None, Some(last)) if size == 0 && last > 0 => return Ok(None),
        (Some(start), _) => start,
        (None, Some(last)) => size - last.min(size),
    };
    if first >= size {
        return Err(StorageError::of_http(416, "invalid_range", "invalid range provided", "InvalidRange"));
    }
    let last = match (start, end) {
        (Some(_), Some(end)) => end.min(size - 1),
        _ => size - 1,
    };
    Ok(Some((first, last)))
}

/// `HEAD /{bucket}/{key}`.
async fn head_file(context: &Context, request: &Request<'_>) -> Result<Answer> {
    no_versions(request)?;
    let row = storage::whole_row(context, request.caller, request.bucket, request.key).await?;
    let text = |name: &str| row["metadata"][name].as_str().filter(|text| is_header(text)).unwrap_or_default();
    let updated = time_of(row["updated_at"].as_str());
    // (A row changes later than its bytes do : a condition of time holds when it does for either.)
    let holds = |time: Option<chrono::DateTime<chrono::FixedOffset>>| {
        let without_range = Asked {
            headers: request.asked.headers.iter().filter(|(name, _)| name != "range").cloned().collect(),
            ..request.asked.clone()
        };
        given(&without_range, text("eTag"), time.map(|time| time.timestamp()), 1)
    };
    let given = holds(updated).or_else(|_| holds(time_of(row["metadata"]["lastModified"].as_str())));
    let is_unchanged = given.map_err(|_| not_held())? == Given::Unchanged;
    let size = row["metadata"]["size"].as_u64();
    let range = match request.asked.header("range").zip(size) {
        Some((range, size)) if !is_unchanged => range_of_a_head(range, size)?,
        _ => None,
    };
    let mut answer = Answer::empty(match (is_unchanged, range) {
        (true, _) => 304,
        (false, Some(_)) => 206,
        (false, None) => 200,
    });
    if let Some((first, last)) = range {
        answer = answer.with("content-range", format!("bytes {first}-{last}/{}", size.unwrap_or_default()));
    }
    if !is_unchanged {
        let length = range.map(|(first, last)| last - first + 1).or(size);
        answer = answer.with("content-length", length.map(|length| length.to_string()).unwrap_or_default());
        answer = answer.with("content-type", text("mimetype"));
        let made = time_of(row["created_at"].as_str());
        let made = made.map(|time| {
            time.with_timezone(&chrono::Utc).format("%a %b %d %Y %H:%M:%S GMT+0000 (Coordinated Universal Time)")
        });
        answer = answer.with("created-at", made.map(|made| made.to_string()).unwrap_or_default());
        answer.headers.extend(said_by_the_app(&row));
    }
    Ok(answer
        .with("accept-ranges", "bytes")
        .with("cache-control", text("cacheControl"))
        .with("content-encoding", text("contentEncoding"))
        .with("expires", text("expires"))
        .with("etag", text("eTag"))
        .with("last-modified", updated.map(http_date).unwrap_or_default()))
}

/// `GET /{bucket}/{key}?attributes`.
async fn attributes(context: &Context, request: &Request<'_>) -> Result<Answer> {
    const KNOWN: [&str; 5] = ["ETag", "ObjectSize", "StorageClass", "Checksum", "ObjectParts"];
    request.signed.covers(request.asked, |name| name == "x-amz-object-attributes")?;
    let wanted = request.asked.header("x-amz-object-attributes").filter(|wanted| !wanted.is_empty());
    let wanted: Vec<&str> =
        wanted.ok_or_else(|| missing_parameter("x-amz-object-attributes"))?.split(',').map(str::trim).collect();
    if request.has("versionId") {
        return Err(not_supported("S3 object versioning (versionId)"));
    }
    if wanted.iter().any(|name| !KNOWN.contains(name)) {
        return Err(fault(400, "InvalidArgument", "Invalid object attribute"));
    }
    let row = storage::whole_row(context, request.caller, request.bucket, request.key).await?;
    let mut inside = json!({});
    if let Some(etag) = row["metadata"]["eTag"].as_str().filter(|_| wanted.contains(&"ETag")) {
        let etag = etag.strip_prefix('"').unwrap_or(etag);
        inside["ETag"] = json!(etag.strip_suffix('"').unwrap_or(etag));
    }
    if wanted.contains(&"StorageClass") {
        inside["StorageClass"] = json!("STANDARD");
    }
    if let Some(size) = row["metadata"]["size"].as_u64().filter(|_| wanted.contains(&"ObjectSize")) {
        inside["ObjectSize"] = json!(size);
    }
    let modified = time_of(row["updated_at"].as_str()).map(http_date).unwrap_or_default();
    Ok(Answer::document("GetObjectAttributesResponse", inside).with("last-modified", modified))
}

// ───────────────────────────────────────────── files which are written

/// What an app says of a file it uploads (`x-amz-meta-…`), of its headers or of the fields of a form.
pub(super) fn of_the_app<'a>(said: impl Iterator<Item = (&'a String, &'a String)>) -> Map<String, Value> {
    let named = |(name, value): (&String, &String)| {
        Some((name.to_ascii_lowercase().strip_prefix("x-amz-meta-")?.to_owned(), Value::String(value.clone())))
    };
    said.filter_map(named).collect()
}

/// Whether a file may take the place of another one : with `If-None-Match: *` it may not.
pub(super) fn may_replace(asked: &Asked) -> Result<bool> {
    match asked.header("if-none-match") {
        None => Ok(true),
        Some("*") => Ok(false),
        Some(_) => Err(fault(400, "InvalidArgument", "If-None-Match only accepts * on writes")),
    }
}

/// An error of a file which may not take the place of another one : the condition does not hold.
pub(super) fn held(error: StorageError, may_replace: bool) -> StorageError {
    if !may_replace && error.code == "KeyAlreadyExists" { not_held() } else { error }
}

/// The name a file is kept with : an empty one whose name ends with a `/` is a folder, as Storage keeps one.
fn name_of(key: &str, size: usize) -> String {
    if key.ends_with('/') && size == 0 { format!("{key}.emptyFolderPlaceholder") } else { key.to_owned() }
}

/// `PUT /{bucket}/{key}` : a file, which takes the place of the one of its name.
async fn put_file(context: &Context, request: &Request<'_>) -> Result<Answer> {
    let asked = request.asked;
    let bytes = request.signed.body(asked)?;
    let name = name_of(request.key, bytes.len());
    storage::bucket_settings(context, request.bucket).await?;
    let sent = Upload {
        kind: asked
            .header("content-type")
            .filter(|kind| !kind.is_empty())
            .unwrap_or("application/octet-stream")
            .to_owned(),
        cache: asked.header("cache-control").unwrap_or("no-cache").to_owned(),
        encoding: checks::encoding(asked.header("content-encoding").unwrap_or_default())?,
        metadata: Some(of_the_app(asked.headers.iter().map(|(name, value)| (name, value)))),
        robots: None,
        expires: expires_of(asked.header("expires")),
        bytes,
    };
    let replaces = may_replace(asked)?;
    let kept = keep(context, request, &name, &sent, replaces).await.map_err(|error| held(error, replaces))?;
    Ok(Answer::empty(200).with("etag", kept.etag))
}

async fn keep(
    context: &Context,
    request: &Request<'_>,
    name: &str,
    sent: &Upload,
    replaces: bool,
) -> Result<storage::Kept> {
    let caller = request.caller;
    let place = (request.bucket, name);
    storage::keep(context, Some(caller), place, sent, Content::Bytes(&sent.bytes), replaces, caller.user_id()).await
}

/// `POST /{bucket}` : the form of a page which uploads, with the policy the server signed.
async fn put_form(context: &Context, request: &Request<'_>) -> Result<Answer> {
    let Some((form, range)) = &request.signed.form else { return Err(denied("Missing signature")) };
    let field = |name: &str| form.text(name);
    let file = form.file.as_ref().ok_or_else(|| denied("Missing signature"))?;
    storage::bucket_settings(context, request.bucket).await?;
    let size = file.bytes.len() as u64;
    match range {
        Some((_, most)) if size > *most => return Err(StorageError::too_large()),
        Some((least, _)) if size < *least => {
            return Err(fault(400, "EntityTooSmall", "The object is smaller than the minimum allowed size"));
        }
        _ => {}
    }
    let sent = Upload {
        kind: field("content-type")
            .filter(|kind| !kind.is_empty())
            .unwrap_or_else(|| "application/octet-stream".to_owned()),
        cache: field("cache-control").filter(|cache| !cache.is_empty()).unwrap_or_else(|| "no-cache".to_owned()),
        encoding: checks::encoding(&field("content-encoding").unwrap_or_default())?,
        metadata: Some(of_the_app(form.texts())),
        robots: None,
        expires: expires_of(field("expires").as_deref()),
        bytes: file.bytes.clone(),
    };
    let key = field("key").unwrap_or_default();
    let kept = keep(context, request, &key, &sent, true).await?;
    let answer = match field("success_action_status").as_deref() {
        Some("201") => {
            let inside = json!({ "Location": format!("{}/{key}", request.bucket), "Bucket": request.bucket, "Key": key, "ETag": kept.etag });
            Answer { status: 201, ..Answer::document("PostResponse", inside) }
        }
        Some("200") => Answer::empty(200),
        _ => Answer::empty(204),
    };
    Ok(answer.with("etag", kept.etag))
}

/// The bucket and the key of `x-amz-copy-source`.
///
/// # Errors
///
/// It names a version.
pub(super) fn source_of(asked: &Asked) -> Result<(String, String)> {
    let source = asked.header("x-amz-copy-source").unwrap_or_default();
    if source.contains("?versionId=") {
        return Err(not_supported("S3 object versioning (versionId)"));
    }
    let decode = |piece: &str| {
        let decoded = percent_encoding::percent_decode_str(piece).decode_utf8();
        decoded.map_or_else(|_| piece.to_owned(), std::borrow::Cow::into_owned)
    };
    let path = source.split('/').map(decode).collect::<Vec<_>>().join("/");
    let path = path.strip_prefix('/').unwrap_or(&path);
    let (bucket, key) = path.split_once('/').unwrap_or((path, ""));
    Ok((bucket.to_owned(), key.to_owned()))
}

/// Whether the conditions of a copy hold for its source.
pub(super) fn may_be_copied(asked: &Asked, etag: &str, modified: Option<i64>) -> Result<()> {
    let header = |name: &str| asked.header(&format!("x-amz-copy-source-{name}"));
    let since = |name: &str| modified.zip(header(name).and_then(http_time));
    let is_listed = |list: &str, strong: bool| list.trim() == "*" || is_among(list, etag, strong);
    let mut fails = match header("if-match") {
        Some(list) => !is_listed(list, true),
        None => since("if-unmodified-since").is_some_and(|(modified, since)| modified > since),
    };
    fails |= match header("if-none-match") {
        Some(list) => is_listed(list, false),
        None => since("if-modified-since").is_some_and(|(modified, since)| modified <= since),
    };
    if fails { Err(fault(412, "PreconditionFailed", "PreconditionFailed")) } else { Ok(()) }
}

/// `PUT /{bucket}/{key}` with `x-amz-copy-source`.
async fn copy_file(context: &Context, request: &Request<'_>) -> Result<Answer> {
    let asked = request.asked;
    let directive = asked.header("x-amz-metadata-directive");
    if directive.is_some_and(|directive| !matches!(directive, "COPY" | "REPLACE")) {
        let said = "Headers, x-amz-metadata-directive must be equal to one of the allowed values";
        return Err(fault(400, "InvalidRequest", said));
    }
    let (bucket, key) = source_of(asked)?;
    if bucket.is_empty() {
        return Err(StorageError::new(400, "Invalid Input", "Bucket name invalid", "InvalidBucketName"));
    }
    if key.is_empty() {
        return Err(missing_parameter("CopySource"));
    }
    if super::storage_backend::place(request.bucket, request.key, "v").is_none() {
        return Err(storage::invalid_key(request.key));
    }
    let row = storage::whole_row(context, request.caller, &bucket, &key).await?;
    let source = storage::Served {
        version: row["version"].as_str().unwrap_or_default().to_owned(),
        metadata: row["metadata"].clone(),
    };
    let mut metadata = source.metadata.clone();
    if !metadata.is_object() {
        metadata = json!({});
    }
    let mut said = row["user_metadata"].as_object().cloned();
    if directive == Some("REPLACE") {
        let said_now = [
            ("cacheControl", asked.header("cache-control").map(str::to_owned)),
            ("contentEncoding", checks::encoding(asked.header("content-encoding").unwrap_or_default())?),
            ("expires", expires_of(asked.header("expires"))),
            ("mimetype", asked.header("content-type").map(str::to_owned)),
        ];
        for (name, value) in said_now {
            match value {
                Some(value) => metadata[name] = json!(value),
                None => {
                    metadata.as_object_mut().map(|metadata| metadata.remove(name));
                }
            }
        }
        said =
            Some(of_the_app(asked.headers.iter().map(|(name, value)| (name, value)))).filter(|said| !said.is_empty());
    }
    let etag = metadata["eTag"].as_str().unwrap_or_default().to_owned();
    may_be_copied(asked, &etag, time_of(source.metadata["lastModified"].as_str()).map(|time| time.timestamp()))?;
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    metadata["lastModified"] = json!(now);
    let copy = Copy {
        from: (&bucket, &key, &source),
        to: (request.bucket, request.key),
        metadata: &metadata,
        of_the_app: said.as_ref(),
        upsert: true,
    };
    storage::copy_as_caller(context, request.caller, &copy, &uuid::Uuid::new_v4().to_string()).await?;
    Ok(Answer::document("CopyObjectResult", json!({ "ETag": etag, "LastModified": now })))
}

// ───────────────────────────────────────────── files which go

/// `DELETE /{bucket}/{key}` : `204` whether the file was there or not.
async fn delete_file(context: &Context, request: &Request<'_>) -> Result<Answer> {
    no_versions(request)?;
    let entry = vec![(request.key.to_owned(), None)];
    let gone = storage::delete_as_caller(context, request.caller, request.bucket, entry).await?;
    if gone.is_empty() {
        if storage::find_object(context, None, request.bucket, request.key).await.is_ok() {
            return Err(denied("Access denied"));
        }
        storage::bucket_settings(context, request.bucket).await?;
    }
    Ok(Answer::empty(204))
}

/// `POST /{bucket}?delete` : a file which was not there counts as gone, one no policy lets the caller delete is an error.
async fn delete_many(context: &Context, request: &Request<'_>) -> Result<Answer> {
    let body = request.document(&checks::S3_DELETE, &["Object"])?;
    let wanted = &body["Delete"];
    let objects = wanted["Object"].as_array().map(Vec::as_slice).unwrap_or_default();
    if objects.iter().any(|object| object["VersionId"].as_str().is_some_and(|version| !version.is_empty())) {
        return Err(not_supported("S3 object versioning (versionId)"));
    }
    let keys: Vec<String> = objects.iter().filter_map(|object| object["Key"].as_str().map(str::to_owned)).collect();
    let entries = keys.iter().map(|key| (key.clone(), None)).collect();
    let gone = storage::delete_as_caller(context, request.caller, request.bucket, entries).await?;
    let gone: Vec<&str> = gone.iter().filter_map(|object| object["name"].as_str()).collect();
    let left: Vec<&String> = keys.iter().filter(|key| !gone.contains(&key.as_str())).collect();
    let sql = "SELECT coalesce(json_agg(name), '[]')::text FROM storage.objects WHERE bucket_id = $1::text \
               AND name = ANY (SELECT jsonb_array_elements_text($2::jsonb))";
    let values = [Some(request.bucket.to_owned()), Some(json!(left).to_string())];
    let there = if left.is_empty() {
        None
    } else {
        context.read_json(sql, &values).await.map_err(|error| StorageError::unexpected(error.to_string()))?
    };
    let there: Vec<&str> =
        there.as_ref().and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    if gone.is_empty() && there.is_empty() {
        storage::bucket_settings(context, request.bucket).await?;
    }
    let is_quiet = wanted["Quiet"].as_bool().unwrap_or(false);
    let (kept, deleted): (Vec<&String>, Vec<&String>) = keys.iter().partition(|key| there.contains(&key.as_str()));
    let deleted: Vec<Value> = deleted.iter().filter(|_| !is_quiet).map(|key| json!({ "Key": key })).collect();
    let refused = |key: &&String| json!({ "Key": key, "Code": "AccessDenied", "Message": "Access Denied" });
    let errors: Vec<Value> = kept.iter().map(refused).collect();
    Ok(Answer::document("DeleteResult", json!({ "Deleted": deleted, "Error": errors })))
}

#[cfg(test)]
#[path = "s3_tests.rs"]
mod tests;
