//! A bucket of S3, or of a store which speaks its language : what a backup, or Storage, does with it. Every request
//! is signed ([`super::sign`]) and tried again when the store or the way failed for a moment (an answer 5xx or 429, a
//! connection which broke), up to [`TRIES`] times, a little later each time.
//!
//! - **A file is sent in parts** ([`Bucket::upload_file`]) : a part of [`PART_BYTES`] (more for a file of more than
//!   ten thousand of them) is read from the disk, its SHA-256 made (the store checks it), sent, and dropped. A few
//!   parts go at a time ([`UploadOptions::parallel`]) : what the upload holds in memory is those parts, whatever the
//!   size of the file. A file of one part is sent in one request. An upload which fails is aborted : the store keeps
//!   none of its parts.
//! - **A file is brought back in windows** ([`Bucket::download`]) : each window is a request of a range, written to
//!   the disk as it arrives ; a window cut on the way is asked again from where it stopped, and every window asks
//!   for the version of the object the first one had (`If-Match`).

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::Duration;

use http_body_util::BodyExt as _;
use hyper::body::Bytes;
use tokio_util::sync::CancellationToken;

use super::Driver;
use super::sign::{self, Keys};
use super::xml;

/// How many times a request is tried.
pub const TRIES: u32 = 6;
/// The bytes of a part of an upload.
pub const PART_BYTES: u64 = 8 * 1024 * 1024;
/// The fewest bytes of a part which is not the last (a rule of S3).
const LEAST_PART: u64 = 5 * 1024 * 1024;
/// The most parts of an upload (a rule of S3).
const MOST_PARTS: u64 = 10_000;
/// The bytes of a window of a download.
const WINDOW: u64 = 32 * 1024 * 1024;
/// The longest answer which is read whole (a list, an error, a small object).
const MOST_ANSWER: usize = 32 * 1024 * 1024;

/// What went wrong with a request : what the store said, or why it could not be reached (`status` 0).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct S3Error {
    /// The status of the answer, 0 when there was none.
    pub status: u16,
    /// The code the store gave (`AccessDenied`, `NoSuchBucket`…), or what happened on the way (`Connection`).
    pub code: String,
    /// What it said.
    pub message: String,
    /// The region the bucket is in, when the store said it was asked in another one.
    pub region: Option<String>,
}

impl S3Error {
    /// An error of the way : no answer.
    #[must_use]
    pub fn way(message: impl Into<String>) -> Self {
        Self { status: 0, code: "Connection".to_owned(), message: message.into(), region: None }
    }

    /// An error of this side : nothing was sent.
    #[must_use]
    pub fn local(message: impl Into<String>) -> Self {
        Self { status: 0, code: "Local".to_owned(), message: message.into(), region: None }
    }

    /// Whether another try may work : the store or the way failed for a moment.
    #[must_use]
    pub fn retryable(&self) -> bool {
        self.code == "Connection"
            || self.status == 429
            || self.status >= 500
            || matches!(self.code.as_str(), "RequestTimeout" | "SlowDown" | "InternalError" | "ServiceUnavailable")
    }
}

impl std::fmt::Display for S3Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let said = match self.code.as_str() {
            "AccessDenied" | "AllAccessDisabled" => {
                "The keys may not do this : give them s3:PutObject, s3:GetObject, s3:ListBucket, s3:DeleteObject and s3:AbortMultipartUpload on the bucket.".to_owned()
            }
            "NoSuchBucket" => "There is no such bucket at this address : check its name and the region.".to_owned(),
            "InvalidAccessKeyId" => "The store does not know this access key.".to_owned(),
            "SignatureDoesNotMatch" => "The secret key is not the one of this access key.".to_owned(),
            "RequestTimeTooSkewed" => "The clock of this server is too far from the clock of the store : set its time.".to_owned(),
            "AuthorizationHeaderMalformed" | "PermanentRedirect" | "IllegalLocationConstraintException" => match &self.region {
                Some(region) => format!("The bucket is in the region {region} : choose that one."),
                None => "The bucket is in another region : choose its region.".to_owned(),
            },
            "NoSuchKey" => "The store has no such file (any more).".to_owned(),
            "EntityTooLarge" => "The file is larger than the store takes.".to_owned(),
            "InvalidStorageClass" => "The store does not offer this storage class.".to_owned(),
            "Connection" | "Local" => self.message.clone(),
            _ => String::new(),
        };
        if said.is_empty() {
            let code = if self.code.is_empty() { format!("{}", self.status) } else { self.code.clone() };
            write!(formatter, "The store answered {code}")?;
            if !self.message.is_empty() {
                write!(formatter, " : {}", self.message)?;
            }
            Ok(())
        } else {
            write!(formatter, "{said}")
        }
    }
}

/// Where a bucket is, and the keys it is reached with.
#[derive(Debug, Clone)]
pub struct Bucket {
    /// The address of the S3 API of the store (`https://s3.eu-central-1.amazonaws.com`).
    pub endpoint: String,
    /// The region the requests are signed for.
    pub region: String,
    /// The name of the bucket.
    pub name: String,
    /// Whether the bucket is in the path of the address (`<host>/<bucket>/<key>`) rather than in its host.
    pub path_style: bool,
    /// The keys.
    pub keys: Keys,
}

/// An object of a bucket, as a list or a look at it gives it.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectInfo {
    /// Its key.
    pub key: String,
    /// Its size.
    pub size: u64,
    /// When it was last written, in milliseconds since 1970.
    pub last_modified: i64,
    /// Its `ETag`, without its quotes.
    pub etag: String,
    /// Its storage class, when the store says it.
    pub storage_class: String,
}

/// A page of a list of objects.
#[derive(Debug, Clone, Default)]
pub struct Listing {
    /// The objects of the page.
    pub objects: Vec<ObjectInfo>,
    /// The folders, when a delimiter was given.
    pub folders: Vec<String>,
    /// What asks for the next page, when there is one.
    pub next: Option<String>,
}

/// An object looked at (`HEAD`) : its size, its version, and what was written with it (`x-amz-meta-*`).
#[derive(Debug, Clone, Default)]
pub struct Head {
    /// Its size.
    pub size: u64,
    /// Its `ETag`, without its quotes.
    pub etag: String,
    /// When it was last written, in milliseconds since 1970.
    pub last_modified: i64,
    /// What was written with it, by names in small letters without `x-amz-meta-`.
    pub metadata: Vec<(String, String)>,
}

/// How a file is sent.
#[derive(Debug, Clone)]
pub struct UploadOptions {
    /// The bytes of a part ; 0 for [`PART_BYTES`].
    pub part_bytes: u64,
    /// The parts sent at a time.
    pub parallel: usize,
    /// More headers of the object : its type, its storage class, its encryption by the store, `x-amz-meta-*`.
    pub headers: Vec<(String, String)>,
    /// The most bytes a second sent, on average : 0 for as fast as the way goes.
    pub bytes_per_second: u64,
}

impl Default for UploadOptions {
    fn default() -> Self {
        Self { part_bytes: 0, parallel: 2, headers: Vec::new(), bytes_per_second: 0 }
    }
}

/// What is told while a file goes or comes : the bytes done and the bytes there are.
pub type Progress<'a> = &'a (dyn Fn(u64, u64) + Send + Sync);

/// The `ETag` of an answer or a list, without its quotes.
fn bare_etag(etag: &str) -> String {
    etag.trim().trim_matches('"').to_owned()
}

/// A time of ISO 8601 (`2026-10-31T02:00:05.000Z`), in milliseconds since 1970 : 0 when it is none.
fn iso_millis(text: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(text.trim()).map(|moment| moment.timestamp_millis()).unwrap_or(0)
}

/// A date of HTTP (`Fri, 31 Oct 2026 02:00:05 GMT`), in milliseconds since 1970 : 0 when it is none.
fn http_millis(text: &str) -> i64 {
    httpdate::parse_http_date(text.trim())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(0))
}

/// The bytes of each part of a file of `size` bytes, parts of `wanted` bytes asked for : larger when the file would
/// have more than ten thousand of them, never fewer than five MiB.
#[must_use]
pub fn part_size(size: u64, wanted: u64) -> u64 {
    let wanted = if wanted == 0 { PART_BYTES } else { wanted.max(LEAST_PART) };
    let least = size.div_ceil(MOST_PARTS);
    // Whole MiB, so the parts of a file are the same whatever the file.
    let mib = 1024 * 1024;
    wanted.max(least.div_ceil(mib) * mib)
}

/// How long a request may take : a minute, and a second for every 100 KB of its body.
fn patience_for(bytes: u64) -> Duration {
    Duration::from_secs(60 + bytes / 100_000)
}

/// What a request is made of, before it is signed.
struct Asked<'a> {
    method: &'a str,
    key: Option<&'a str>,
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    body: Bytes,
    /// The SHA-256 of the body in hex.
    payload: String,
}

/// What a request was answered, its body read whole.
struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Answer {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(known, _)| known == name).map(|(_, value)| value.as_str())
    }
}

/// The parts of the address of the store.
#[derive(Debug, Clone)]
pub(super) struct Origin {
    pub(super) secure: bool,
    pub(super) host: String,
    pub(super) port: u16,
}

impl Origin {
    /// The host as a request names it : with its port when it is not the one of its scheme.
    pub(super) fn authority(&self) -> String {
        let default = if self.secure { 443 } else { 80 };
        let host = if self.host.contains(':') { format!("[{}]", self.host) } else { self.host.clone() };
        if self.port == default { host } else { format!("{host}:{}", self.port) }
    }

    /// What names the connections to it.
    pub(super) fn name(&self) -> String {
        format!("{}://{}", if self.secure { "https" } else { "http" }, self.authority())
    }
}

impl Bucket {
    /// Where a request of an object (or of the bucket, `None`) goes : the origin and the path, encoded.
    fn place(&self, key: Option<&str>) -> Result<(Origin, String), S3Error> {
        let url = url::Url::parse(self.endpoint.trim())
            .map_err(|_| S3Error::local(format!("'{}' is no address of a store.", self.endpoint)))?;
        let secure = match url.scheme() {
            "https" => true,
            "http" => false,
            _ => return Err(S3Error::local("The address of the store begins with https:// or http://.")),
        };
        let host = url.host_str().ok_or_else(|| S3Error::local("The address of the store names no host."))?;
        let host = host.trim_start_matches('[').trim_end_matches(']').to_owned();
        let port = url.port().unwrap_or(if secure { 443 } else { 80 });
        // An address may have a path of its own (a store behind a proxy) : the bucket and the key go below it.
        let base = url.path().trim_end_matches('/').to_owned();
        let encoded_key = key.map(|key| sign::uri_encode(key, true)).unwrap_or_default();
        let (host, path) = if self.path_style {
            (host, format!("{base}/{}/{encoded_key}", sign::uri_encode(&self.name, false)))
        } else {
            (format!("{}.{host}", self.name), format!("{base}/{encoded_key}"))
        };
        Ok((Origin { secure, host, port }, path))
    }

    /// Sends a request once.
    async fn once(&self, driver: &Driver, asked: &Asked<'_>) -> Result<Answer, S3Error> {
        let (origin, path) = self.place(asked.key)?;
        let host = origin.authority();
        let signed: Vec<(String, String)> =
            asked.headers.iter().map(|(name, value)| (name.to_ascii_lowercase(), value.trim().to_owned())).collect();
        let request = sign::Request {
            method: asked.method,
            path: &path,
            query: &asked.query,
            headers: &signed,
            payload: &asked.payload,
        };
        let added = sign::headers(&self.keys, &self.region, &host, &request, crate::instance::now_millis());
        let query = sign::canonical_query(&asked.query);
        let target = if query.is_empty() { path.clone() } else { format!("{path}?{query}") };
        let mut builder = hyper::Request::builder().method(asked.method).uri(target).header(hyper::header::HOST, host);
        for (name, value) in signed.iter().chain(added.iter()) {
            builder = builder.header(name.as_str(), value.as_str());
        }
        if !asked.body.is_empty() || matches!(asked.method, "PUT" | "POST") {
            builder = builder.header(hyper::header::CONTENT_LENGTH, asked.body.len());
        }
        let request = builder
            .body(http_body_util::Full::new(asked.body.clone()))
            .map_err(|error| S3Error::local(error.to_string()))?;
        let patience = patience_for(asked.body.len() as u64);
        let work = async {
            let (response, sender) = driver.send(&origin, request).await?;
            let status = response.status().as_u16();
            let headers = header_pairs(response.headers());
            let limited = http_body_util::Limited::new(response.into_body(), MOST_ANSWER);
            let body = limited
                .collect()
                .await
                .map_err(|error| S3Error::way(format!("The answer of the store could not be read : {error}")))?
                .to_bytes()
                .to_vec();
            // The answer was read whole : the connection serves the next request.
            driver.keep(&origin, sender);
            Ok::<_, S3Error>(Answer { status, headers, body })
        };
        tokio::time::timeout(patience, work)
            .await
            .map_err(|_| S3Error::way(format!("The store did not answer within {} seconds.", patience.as_secs())))?
    }

    /// Sends a request until it works, or fails in a way another try would not mend : the answer of a status from 200
    /// to 299.
    async fn send(
        &self,
        driver: &Driver,
        asked: &Asked<'_>,
        cancel: Option<&CancellationToken>,
    ) -> Result<Answer, S3Error> {
        let mut wait = Duration::from_millis(500);
        let mut tried = 0;
        loop {
            tried += 1;
            let error = match self.once(driver, asked).await {
                Ok(answer) if (200..300).contains(&answer.status) => {
                    // The end of an upload in parts may fail after its 200 : the error is in the body.
                    match xml::error_of(&String::from_utf8_lossy(&answer.body)) {
                        Some((code, message)) if asked.method == "POST" => {
                            S3Error { status: 500, code, message, region: None }
                        }
                        _ => return Ok(answer),
                    }
                }
                Ok(answer) => error_of_answer(&answer),
                Err(error) => error,
            };
            if !error.retryable() || tried >= TRIES {
                return Err(error);
            }
            tracing::debug!(%error, tried, "a request of S3 is tried again");
            if let Some(cancel) = cancel {
                tokio::select! {
                    () = cancel.cancelled() => return Err(S3Error::local(super::STOPPED)),
                    () = tokio::time::sleep(wait) => {}
                }
            } else {
                tokio::time::sleep(wait).await;
            }
            wait = (wait * 2).min(Duration::from_secs(20));
        }
    }

    /// Whether the bucket is there and the keys may read it (`HEAD` of the bucket).
    ///
    /// # Errors
    ///
    /// What the store said : no bucket, no right, another region.
    pub async fn check(&self, driver: &Driver) -> Result<(), S3Error> {
        let asked = Asked {
            method: "GET",
            key: None,
            query: vec![("list-type".to_owned(), "2".to_owned()), ("max-keys".to_owned(), "1".to_owned())],
            headers: Vec::new(),
            body: Bytes::new(),
            payload: sign::EMPTY_SHA256.to_owned(),
        };
        self.send(driver, &asked, None).await.map(|_| ())
    }

    /// Writes an object of a few bytes in one request : gives its `ETag`.
    ///
    /// # Errors
    ///
    /// What the store said.
    pub async fn put(
        &self,
        driver: &Driver,
        key: &str,
        bytes: Vec<u8>,
        headers: Vec<(String, String)>,
    ) -> Result<String, S3Error> {
        let payload = sign::sha256_hex(&bytes);
        let asked =
            Asked { method: "PUT", key: Some(key), query: Vec::new(), headers, body: Bytes::from(bytes), payload };
        let answer = self.send(driver, &asked, None).await?;
        Ok(bare_etag(answer.header("etag").unwrap_or_default()))
    }

    /// Sends a file into an object : in one request when it is small, else in parts, a few at a time. Gives the
    /// `ETag` of the object.
    ///
    /// # Errors
    ///
    /// The file could not be read, the store refused it, or the upload was stopped (it is aborted then).
    pub async fn upload_file(
        &self,
        driver: &Driver,
        key: &str,
        path: &Path,
        options: &UploadOptions,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<String, S3Error> {
        let size = tokio::fs::metadata(path)
            .await
            .map_err(|error| S3Error::local(format!("{} could not be read : {error}", path.display())))?
            .len();
        let part = part_size(size, options.part_bytes);
        if size <= part {
            let bytes = read_range(path, 0, size).await?;
            let etag = self.put(driver, key, bytes.1.to_vec(), options.headers.clone()).await?;
            progress(size, size);
            return Ok(etag);
        }
        let asked = Asked {
            method: "POST",
            key: Some(key),
            query: vec![("uploads".to_owned(), String::new())],
            headers: options.headers.clone(),
            body: Bytes::new(),
            payload: sign::EMPTY_SHA256.to_owned(),
        };
        let started = self.send(driver, &asked, Some(cancel)).await?;
        let upload_id = xml::text(&String::from_utf8_lossy(&started.body), "UploadId")
            .filter(|id| !id.is_empty())
            .ok_or_else(|| S3Error::way("The store gave no id to the upload in parts."))?;
        let sent = self.send_parts(driver, key, path, size, part, &upload_id, options, progress, cancel).await;
        let parts = match sent {
            Ok(parts) => parts,
            Err(error) => {
                self.abort(driver, key, &upload_id).await;
                return Err(error);
            }
        };
        let body = xml::complete_body(&parts).into_bytes();
        let asked = Asked {
            method: "POST",
            key: Some(key),
            query: vec![("uploadId".to_owned(), upload_id.clone())],
            headers: vec![("content-type".to_owned(), "application/xml".to_owned())],
            payload: sign::sha256_hex(&body),
            body: Bytes::from(body),
        };
        match self.send(driver, &asked, Some(cancel)).await {
            Ok(answer) => {
                let text = String::from_utf8_lossy(&answer.body).into_owned();
                Ok(bare_etag(&xml::text(&text, "ETag").unwrap_or_default()))
            }
            Err(error) => {
                self.abort(driver, key, &upload_id).await;
                Err(error)
            }
        }
    }

    /// Sends every part of a file, `options.parallel` at a time : their numbers and `ETag`s, in their order.
    #[expect(
        clippy::too_many_arguments,
        reason = "the parts of one upload, passed once to the workers which send them"
    )]
    async fn send_parts(
        &self,
        driver: &Driver,
        key: &str,
        path: &Path,
        size: u64,
        part: u64,
        upload_id: &str,
        options: &UploadOptions,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<Vec<(u32, String)>, S3Error> {
        let count = u32::try_from(size.div_ceil(part)).map_err(|_| S3Error::local("The file has too many parts."))?;
        let next = AtomicU32::new(1);
        let sent = AtomicU64::new(0);
        let stop = cancel.child_token();
        let done = parking_lot::Mutex::new(Vec::<(u32, String)>::with_capacity(count as usize));
        let failed = parking_lot::Mutex::new(None::<S3Error>);
        let started = std::time::Instant::now();
        let worker = || async {
            loop {
                if stop.is_cancelled() {
                    return;
                }
                let number = next.fetch_add(1, Ordering::Relaxed);
                if number > count {
                    return;
                }
                let offset = u64::from(number - 1) * part;
                let length = part.min(size - offset);
                let outcome = async {
                    let (payload, bytes) = read_range(path, offset, length).await?;
                    let asked = Asked {
                        method: "PUT",
                        key: Some(key),
                        query: vec![
                            ("partNumber".to_owned(), number.to_string()),
                            ("uploadId".to_owned(), upload_id.to_owned()),
                        ],
                        headers: Vec::new(),
                        body: bytes,
                        payload,
                    };
                    let answer = self.send(driver, &asked, Some(&stop)).await?;
                    let etag = answer.header("etag").map(bare_etag).filter(|etag| !etag.is_empty());
                    etag.map(|etag| format!("\"{etag}\""))
                        .ok_or_else(|| S3Error::way("The store gave no ETag to a part."))
                }
                .await;
                match outcome {
                    Ok(etag) => {
                        done.lock().push((number, etag));
                        let total = sent.fetch_add(length, Ordering::Relaxed) + length;
                        progress(total, size);
                        if options.bytes_per_second > 0 {
                            // As many bytes a second as the person allowed, on average.
                            let due = Duration::from_secs_f64(total as f64 / options.bytes_per_second as f64);
                            let spent = started.elapsed();
                            if due > spent {
                                tokio::select! {
                                    () = stop.cancelled() => return,
                                    () = tokio::time::sleep(due - spent) => {}
                                }
                            }
                        }
                    }
                    Err(error) => {
                        failed.lock().get_or_insert(error);
                        stop.cancel();
                        return;
                    }
                }
            }
        };
        let workers: Vec<_> = (0..options.parallel.clamp(1, 8)).map(|_| worker()).collect();
        futures_util::future::join_all(workers).await;
        if let Some(error) = failed.into_inner() {
            return Err(error);
        }
        if cancel.is_cancelled() {
            return Err(S3Error::local(super::STOPPED));
        }
        let mut parts = done.into_inner();
        parts.sort_by_key(|(number, _)| *number);
        if parts.len() != count as usize {
            return Err(S3Error::way("Some parts of the file did not reach the store."));
        }
        Ok(parts)
    }

    /// Aborts an upload in parts : the store lets go of its parts. What fails here is said in the log only.
    async fn abort(&self, driver: &Driver, key: &str, upload_id: &str) {
        let asked = Asked {
            method: "DELETE",
            key: Some(key),
            query: vec![("uploadId".to_owned(), upload_id.to_owned())],
            headers: Vec::new(),
            body: Bytes::new(),
            payload: sign::EMPTY_SHA256.to_owned(),
        };
        if let Err(error) = self.send(driver, &asked, None).await {
            tracing::warn!(%error, key, "an upload in parts of S3 could not be aborted : the store keeps its parts until its rules remove them");
        }
    }

    /// A page of the objects whose keys begin with `prefix` (the folders below it too, with a `delimiter`).
    ///
    /// # Errors
    ///
    /// What the store said.
    pub async fn list(
        &self,
        driver: &Driver,
        prefix: &str,
        delimiter: Option<&str>,
        after: Option<&str>,
    ) -> Result<Listing, S3Error> {
        let mut query = vec![("list-type".to_owned(), "2".to_owned()), ("prefix".to_owned(), prefix.to_owned())];
        if let Some(delimiter) = delimiter {
            query.push(("delimiter".to_owned(), delimiter.to_owned()));
        }
        if let Some(after) = after {
            query.push(("continuation-token".to_owned(), after.to_owned()));
        }
        let asked = Asked {
            method: "GET",
            key: None,
            query,
            headers: Vec::new(),
            body: Bytes::new(),
            payload: sign::EMPTY_SHA256.to_owned(),
        };
        let answer = self.send(driver, &asked, None).await?;
        let text = String::from_utf8_lossy(&answer.body).into_owned();
        let objects = xml::blocks(&text, "Contents")
            .into_iter()
            .map(|block| ObjectInfo {
                key: xml::text(block, "Key").unwrap_or_default(),
                size: xml::text(block, "Size").and_then(|size| size.trim().parse().ok()).unwrap_or(0),
                last_modified: xml::text(block, "LastModified").map_or(0, |at| iso_millis(&at)),
                etag: bare_etag(&xml::text(block, "ETag").unwrap_or_default()),
                storage_class: xml::text(block, "StorageClass").unwrap_or_default(),
            })
            .filter(|object| !object.key.is_empty())
            .collect();
        let folders =
            xml::blocks(&text, "CommonPrefixes").into_iter().filter_map(|block| xml::text(block, "Prefix")).collect();
        let truncated = xml::text(&text, "IsTruncated").is_some_and(|truncated| truncated.trim() == "true");
        let next = xml::text(&text, "NextContinuationToken").filter(|token| truncated && !token.is_empty());
        Ok(Listing { objects, folders, next })
    }

    /// Every object whose key begins with `prefix`, `most` at most, page after page.
    ///
    /// # Errors
    ///
    /// What the store said.
    pub async fn list_all(&self, driver: &Driver, prefix: &str, most: usize) -> Result<Vec<ObjectInfo>, S3Error> {
        let mut all = Vec::new();
        let mut after: Option<String> = None;
        loop {
            let page = self.list(driver, prefix, None, after.as_deref()).await?;
            all.extend(page.objects);
            match page.next {
                Some(next) if all.len() < most => after = Some(next),
                _ => break,
            }
        }
        all.truncate(most);
        Ok(all)
    }

    /// An object looked at, `None` when there is none of that key.
    ///
    /// # Errors
    ///
    /// What the store said, besides that there is none.
    pub async fn head(&self, driver: &Driver, key: &str) -> Result<Option<Head>, S3Error> {
        let asked = Asked {
            method: "HEAD",
            key: Some(key),
            query: Vec::new(),
            headers: Vec::new(),
            body: Bytes::new(),
            payload: sign::EMPTY_SHA256.to_owned(),
        };
        match self.send(driver, &asked, None).await {
            Ok(answer) => Ok(Some(Head {
                size: answer.header("content-length").and_then(|size| size.trim().parse().ok()).unwrap_or(0),
                etag: bare_etag(answer.header("etag").unwrap_or_default()),
                last_modified: answer.header("last-modified").map_or(0, http_millis),
                metadata: answer
                    .headers
                    .iter()
                    .filter_map(|(name, value)| {
                        name.strip_prefix("x-amz-meta-").map(|name| (name.to_owned(), value.clone()))
                    })
                    .collect(),
            })),
            Err(error) if error.status == 404 => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// The bytes of a small object, `most` at most.
    ///
    /// # Errors
    ///
    /// What the store said, or an object larger than `most`.
    pub async fn get_bytes(&self, driver: &Driver, key: &str, most: usize) -> Result<Vec<u8>, S3Error> {
        let asked = Asked {
            method: "GET",
            key: Some(key),
            query: Vec::new(),
            headers: Vec::new(),
            body: Bytes::new(),
            payload: sign::EMPTY_SHA256.to_owned(),
        };
        let answer = self.send(driver, &asked, None).await?;
        if answer.body.len() > most {
            return Err(S3Error::local(format!("The object {key} is larger than {most} bytes.")));
        }
        Ok(answer.body)
    }

    /// The bytes of an object from one place to another, both read.
    ///
    /// # Errors
    ///
    /// What the store said : no such object, no such bytes.
    pub async fn get_part(&self, driver: &Driver, key: &str, first: u64, last: u64) -> Result<Vec<u8>, S3Error> {
        let asked = Asked {
            method: "GET",
            key: Some(key),
            query: Vec::new(),
            headers: vec![("range".to_owned(), format!("bytes={first}-{last}"))],
            body: Bytes::new(),
            payload: sign::EMPTY_SHA256.to_owned(),
        };
        Ok(self.send(driver, &asked, None).await?.body)
    }

    /// Brings an object into a file, window after window, each one asked again from where it stopped when it was cut.
    /// Gives the bytes written.
    ///
    /// # Errors
    ///
    /// No such object, an object which changed while it came, a file which could not be written, the work stopped.
    pub async fn download(
        &self,
        driver: &Driver,
        key: &str,
        target: &Path,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<u64, S3Error> {
        use tokio::io::AsyncWriteExt as _;
        let head = self.head(driver, key).await?.ok_or_else(|| S3Error {
            status: 404,
            code: "NoSuchKey".to_owned(),
            message: key.to_owned(),
            region: None,
        })?;
        let failed =
            |error: std::io::Error| S3Error::local(format!("{} could not be written : {error}", target.display()));
        let mut file = tokio::fs::File::create(target).await.map_err(failed)?;
        let mut written = 0_u64;
        let mut tried = 0;
        while written < head.size {
            if cancel.is_cancelled() {
                return Err(S3Error::local(super::STOPPED));
            }
            let end = (written + WINDOW).min(head.size) - 1;
            match self.window(driver, key, &head.etag, written, end, &mut file, cancel).await {
                Ok(got) => {
                    written += got;
                    tried = 0;
                    progress(written, head.size);
                }
                Err((got, error)) => {
                    // What arrived of the window stays : the next try asks for the rest.
                    written += got;
                    tried += 1;
                    if !error.retryable() || tried >= TRIES {
                        return Err(error);
                    }
                    tokio::time::sleep(Duration::from_millis(500 * u64::from(tried))).await;
                }
            }
        }
        file.flush().await.map_err(failed)?;
        Ok(written)
    }

    /// Asks for bytes `start` to `end` of an object of version `etag`, written to `file` as they arrive : how many.
    /// An error gives how many arrived before it.
    #[expect(clippy::too_many_arguments, reason = "one window of one download")]
    async fn window(
        &self,
        driver: &Driver,
        key: &str,
        etag: &str,
        start: u64,
        end: u64,
        file: &mut tokio::fs::File,
        cancel: &CancellationToken,
    ) -> Result<u64, (u64, S3Error)> {
        use tokio::io::AsyncWriteExt as _;
        let (origin, path) = self.place(Some(key)).map_err(|error| (0, error))?;
        let host = origin.authority();
        let mut wanted = vec![("range".to_owned(), format!("bytes={start}-{end}"))];
        if !etag.is_empty() {
            wanted.push(("if-match".to_owned(), format!("\"{etag}\"")));
        }
        let request =
            sign::Request { method: "GET", path: &path, query: &[], headers: &wanted, payload: sign::EMPTY_SHA256 };
        let added = sign::headers(&self.keys, &self.region, &host, &request, crate::instance::now_millis());
        let mut builder = hyper::Request::builder().method("GET").uri(path.as_str()).header(hyper::header::HOST, host);
        for (name, value) in wanted.iter().chain(added.iter()) {
            builder = builder.header(name.as_str(), value.as_str());
        }
        let request = builder
            .body(http_body_util::Full::new(Bytes::new()))
            .map_err(|error| (0, S3Error::local(error.to_string())))?;
        let (response, sender) = driver.send(&origin, request).await.map_err(|error| (0, error))?;
        let status = response.status().as_u16();
        if status != 206 && status != 200 {
            let headers = header_pairs(response.headers());
            let body = http_body_util::Limited::new(response.into_body(), MOST_ANSWER)
                .collect()
                .await
                .map(|collected| collected.to_bytes().to_vec())
                .unwrap_or_default();
            let error = error_of_answer(&Answer { status, headers, body });
            let error = if status == 412 {
                S3Error { message: "The object changed while it was downloaded.".to_owned(), ..error }
            } else {
                error
            };
            return Err((0, error));
        }
        let mut body = response.into_body();
        let mut got = 0_u64;
        let patience = patience_for(end - start + 1);
        let read = async {
            while let Some(frame) = body.frame().await {
                let frame = frame.map_err(|error| S3Error::way(format!("The download was cut : {error}")))?;
                let Ok(data) = frame.into_data() else { continue };
                file.write_all(&data)
                    .await
                    .map_err(|error| S3Error::local(format!("The file could not be written : {error}")))?;
                got += data.len() as u64;
            }
            Ok::<(), S3Error>(())
        };
        let outcome = tokio::select! {
            outcome = tokio::time::timeout(patience, read) => outcome.unwrap_or_else(|_| Err(S3Error::way("The download did not move for too long."))),
            () = cancel.cancelled() => Err(S3Error::local(super::STOPPED)),
        };
        match outcome {
            Ok(()) if got == end - start + 1 => {
                driver.keep(&origin, sender);
                Ok(got)
            }
            Ok(()) => Err((got, S3Error::way("The store sent less than it was asked."))),
            Err(error) => Err((got, error)),
        }
    }

    /// Removes an object. An object which is not there is no error.
    ///
    /// # Errors
    ///
    /// What the store said.
    pub async fn delete(&self, driver: &Driver, key: &str) -> Result<(), S3Error> {
        let asked = Asked {
            method: "DELETE",
            key: Some(key),
            query: Vec::new(),
            headers: Vec::new(),
            body: Bytes::new(),
            payload: sign::EMPTY_SHA256.to_owned(),
        };
        match self.send(driver, &asked, None).await {
            Ok(_) => Ok(()),
            Err(error) if error.status == 404 => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// A link which downloads an object for `seconds`, the browser naming the file `name`.
    ///
    /// # Errors
    ///
    /// The address of the store can not be read.
    pub fn link(&self, key: &str, name: &str, seconds: u64, millis: i64) -> Result<String, S3Error> {
        let (origin, path) = self.place(Some(key))?;
        let disposition = format!("attachment; filename=\"{}\"", name.replace(['"', '\\'], "_"));
        let pairs = [("response-content-disposition".to_owned(), disposition)];
        let link = sign::Link { method: "GET", path: &path, pairs: &pairs, seconds };
        let query = sign::presigned_query(&self.keys, &self.region, &origin.authority(), &link, millis);
        Ok(format!("{}{path}?{query}", origin.name()))
    }
}

/// The headers of an answer, by their names in small letters.
fn header_pairs(headers: &hyper::HeaderMap) -> Vec<(String, String)> {
    headers
        .iter()
        .map(|(name, value)| (name.as_str().to_owned(), String::from_utf8_lossy(value.as_bytes()).into_owned()))
        .collect()
}

/// The error of an answer which is no success : its body of XML, or its status alone (a `HEAD` has no body).
fn error_of_answer(answer: &Answer) -> S3Error {
    let text = String::from_utf8_lossy(&answer.body).into_owned();
    let region = xml::text(&text, "Region").or_else(|| answer.header("x-amz-bucket-region").map(str::to_owned));
    match xml::error_of(&text) {
        Some((code, message)) => S3Error { status: answer.status, code, message, region },
        None => {
            let code = match answer.status {
                301 => "PermanentRedirect",
                400 => "BadRequest",
                403 => "AccessDenied",
                404 => "NoSuchKey",
                _ => "",
            };
            S3Error { status: answer.status, code: code.to_owned(), message: String::new(), region }
        }
    }
}

/// Reads bytes `offset` to `offset + length` of a file, on a thread which may wait : their SHA-256 in hex, and them.
async fn read_range(path: &Path, offset: u64, length: u64) -> Result<(String, Bytes), S3Error> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || -> std::io::Result<(String, Bytes)> {
        use std::io::{Read as _, Seek as _};
        let mut file = std::fs::File::open(&path)?;
        file.seek(std::io::SeekFrom::Start(offset))?;
        let mut bytes = vec![0_u8; usize::try_from(length).unwrap_or(usize::MAX)];
        file.read_exact(&mut bytes)?;
        Ok((sign::sha256_hex(&bytes), Bytes::from(bytes)))
    })
    .await
    .map_err(|error| S3Error::local(error.to_string()))?
    .map_err(|error| S3Error::local(format!("The file to send could not be read : {error}")))
}

/// The bucket of a storage, shared by the requests of one backup.
pub type SharedBucket = Arc<Bucket>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_cut_in_parts_s3_takes() {
        assert_eq!(part_size(1024, 0), PART_BYTES);
        assert_eq!(part_size(100 * 1024 * 1024 * 1024, 0), 11 * 1024 * 1024, "100 GiB in fewer than 10 000 parts");
        assert_eq!(part_size(10, 1024), LEAST_PART, "never fewer than 5 MiB");
        for size in [5 * 1024 * 1024 * 1024 * 1024_u64, 64 * 1024 * 1024 * 1024, 80_001 * 1024 * 1024] {
            assert!(size.div_ceil(part_size(size, 0)) <= MOST_PARTS, "{size}");
        }
    }

    #[test]
    fn a_bucket_is_reached_in_its_host_or_its_path() {
        let keys = Keys { access_key: "a".to_owned(), secret_key: "b".to_owned(), session_token: None };
        let mut bucket = Bucket {
            endpoint: "https://s3.eu-central-1.amazonaws.com".to_owned(),
            region: "eu-central-1".to_owned(),
            name: "backups".to_owned(),
            path_style: false,
            keys,
        };
        let (origin, path) = bucket.place(Some("shop/a b.zip")).expect("a place");
        assert_eq!(
            (origin.authority(), path.as_str()),
            ("backups.s3.eu-central-1.amazonaws.com".to_owned(), "/shop/a%20b.zip")
        );
        bucket.path_style = true;
        bucket.endpoint = "http://127.0.0.1:9000/".to_owned();
        let (origin, path) = bucket.place(Some("x.zip")).expect("a place");
        assert_eq!((origin.name(), path.as_str()), ("http://127.0.0.1:9000".to_owned(), "/backups/x.zip"));
        assert_eq!(bucket.place(None).expect("a place").1, "/backups/");
        bucket.endpoint = "ftp://x".to_owned();
        assert!(bucket.place(None).is_err());
        let link = Bucket { endpoint: "https://s3.amazonaws.com".to_owned(), path_style: false, ..bucket }
            .link("a.zip", "a \"b\".zip", 600, 1_369_353_600_000)
            .expect("a link");
        assert!(link.starts_with("https://backups.s3.amazonaws.com/a.zip?"), "{link}");
        assert!(link.contains("response-content-disposition=attachment%3B%20filename%3D%22a%20_b_.zip%22"), "{link}");
    }

    #[test]
    fn the_errors_of_the_store_are_said_in_words() {
        let denied = error_of_answer(&Answer {
            status: 403,
            headers: Vec::new(),
            body: b"<Error><Code>AccessDenied</Code><Message>Access Denied</Message></Error>".to_vec(),
        });
        assert_eq!(denied.code, "AccessDenied");
        assert!(denied.to_string().contains("s3:PutObject"), "{denied}");
        assert!(!denied.retryable());
        let moved = error_of_answer(&Answer {
            status: 400,
            headers: Vec::new(),
            body: b"<Error><Code>AuthorizationHeaderMalformed</Code><Message>x</Message><Region>eu-west-1</Region></Error>".to_vec(),
        });
        assert_eq!(moved.to_string(), "The bucket is in the region eu-west-1 : choose that one.");
        let head = error_of_answer(&Answer { status: 404, headers: Vec::new(), body: Vec::new() });
        assert_eq!(head.code, "NoSuchKey");
        assert!(S3Error { status: 503, code: "SlowDown".to_owned(), message: String::new(), region: None }.retryable());
        assert!(S3Error::way("cut").retryable());
        assert_eq!(iso_millis("2026-10-31T02:00:05.000Z"), 1_793_412_005_000);
        assert_eq!(http_millis("Sat, 31 Oct 2026 02:00:05 GMT"), 1_793_412_005_000);
    }
}
