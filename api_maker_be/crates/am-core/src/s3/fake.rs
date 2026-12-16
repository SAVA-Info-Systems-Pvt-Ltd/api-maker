//! A store of S3 in the memory of a test, on a port of this machine : it checks the signature of every request as
//! S3 checks it (the same canonical request made again from what arrived, and the SHA-256 of the body), keeps the
//! objects it is given, answers lists, ranges and uploads in parts with S3's rules (a part which is not the last has
//! five MiB at least), and fails the requests a test tells it to fail.

#![allow(clippy::expect_used, reason = "a store of the tests says what it expects")]

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use http_body_util::BodyExt as _;
use hyper::body::Bytes;
use hyper_util::rt::TokioIo;
use tokio_util::sync::CancellationToken;

use super::sign::{self, Keys};
use super::xml;

/// An object kept.
#[derive(Debug, Clone)]
struct Stored {
    bytes: Vec<u8>,
    etag: String,
    metadata: Vec<(String, String)>,
    modified: i64,
}

/// An upload in parts going on.
#[derive(Debug, Default)]
struct Upload {
    key: String,
    parts: BTreeMap<u32, (Vec<u8>, String)>,
    metadata: Vec<(String, String)>,
}

/// A failure a test asked for : the requests whose `METHOD path?query` hold `pattern`, `times` times.
#[derive(Debug)]
struct Failure {
    pattern: String,
    status: u16,
    times: u32,
}

#[derive(Debug)]
struct State {
    bucket: String,
    region: String,
    keys: Keys,
    objects: parking_lot::Mutex<BTreeMap<String, Stored>>,
    uploads: parking_lot::Mutex<HashMap<String, Upload>>,
    failures: parking_lot::Mutex<Vec<Failure>>,
    requests: parking_lot::Mutex<Vec<String>>,
    next_id: AtomicU64,
    /// The objects of a page of a list.
    page: AtomicUsize,
}

/// The store of a test : gone when it is dropped.
#[derive(Debug)]
pub struct Fake {
    /// Its address, `http://127.0.0.1:<port>`.
    pub address: String,
    state: Arc<State>,
    stop: CancellationToken,
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

/// The keys the store takes.
#[must_use]
pub fn keys() -> Keys {
    Keys {
        access_key: "AKIAFAKEFAKEFAKE".to_owned(),
        secret_key: "fake/secret/key/of/a/test".to_owned(),
        session_token: None,
    }
}

impl Fake {
    /// A store with one bucket, listening.
    ///
    /// # Panics
    ///
    /// No port could be taken.
    pub async fn start(bucket: &str) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let address = format!("http://{}", listener.local_addr().expect("an address"));
        let state = Arc::new(State {
            bucket: bucket.to_owned(),
            region: "us-east-1".to_owned(),
            keys: keys(),
            objects: parking_lot::Mutex::new(BTreeMap::new()),
            uploads: parking_lot::Mutex::new(HashMap::new()),
            failures: parking_lot::Mutex::new(Vec::new()),
            requests: parking_lot::Mutex::new(Vec::new()),
            next_id: AtomicU64::new(1),
            page: AtomicUsize::new(1000),
        });
        let stop = CancellationToken::new();
        let (served, stopped) = (Arc::clone(&state), stop.clone());
        tokio::spawn(async move {
            loop {
                let accepted = tokio::select! {
                    () = stopped.cancelled() => return,
                    accepted = listener.accept() => accepted,
                };
                let Ok((stream, _)) = accepted else { continue };
                let state = Arc::clone(&served);
                tokio::spawn(async move {
                    let service = hyper::service::service_fn(move |request| {
                        let state = Arc::clone(&state);
                        async move { Ok::<_, std::convert::Infallible>(answer(&state, request).await) }
                    });
                    let _ = hyper::server::conn::http1::Builder::new()
                        .serve_connection(TokioIo::new(stream), service)
                        .await;
                });
            }
        });
        Self { address, state, stop }
    }

    /// The bucket of the store, as a client reaches it.
    #[must_use]
    pub fn bucket(&self) -> super::Bucket {
        super::Bucket {
            endpoint: self.address.clone(),
            region: self.state.region.clone(),
            name: self.state.bucket.clone(),
            path_style: true,
            keys: keys(),
        }
    }

    /// The bytes of an object.
    #[must_use]
    pub fn object(&self, key: &str) -> Option<Vec<u8>> {
        self.state.objects.lock().get(key).map(|stored| stored.bytes.clone())
    }

    /// The metadata an object was written with.
    #[must_use]
    pub fn metadata(&self, key: &str) -> Vec<(String, String)> {
        self.state.objects.lock().get(key).map(|stored| stored.metadata.clone()).unwrap_or_default()
    }

    /// Writes an object, as another program would.
    pub fn put_object(&self, key: &str, bytes: &[u8], modified: i64) {
        let etag = etag_of(bytes);
        self.state
            .objects
            .lock()
            .insert(key.to_owned(), Stored { bytes: bytes.to_vec(), etag, metadata: Vec::new(), modified });
    }

    /// The keys of the objects, in their order.
    #[must_use]
    pub fn keys_stored(&self) -> Vec<String> {
        self.state.objects.lock().keys().cloned().collect()
    }

    /// The uploads in parts which were neither ended nor aborted.
    #[must_use]
    pub fn uploads_open(&self) -> usize {
        self.state.uploads.lock().len()
    }

    /// Fails the next `times` requests whose `METHOD path?query` holds `pattern`, with `status`.
    pub fn fail_next(&self, pattern: &str, status: u16, times: u32) {
        self.state.failures.lock().push(Failure { pattern: pattern.to_owned(), status, times });
    }

    /// Lists `objects` objects a page.
    pub fn set_page(&self, objects: usize) {
        self.state.page.store(objects.max(1), Ordering::Relaxed);
    }

    /// Every request which arrived, as `METHOD path?query`.
    #[must_use]
    pub fn requests(&self) -> Vec<String> {
        self.state.requests.lock().clone()
    }
}

/// The `ETag` of bytes : a hash of them, as S3 gives one (quoted).
fn etag_of(bytes: &[u8]) -> String {
    format!("\"{}\"", &sign::sha256_hex(bytes)[..32])
}

/// An answer.
fn reply(status: u16, headers: &[(&str, String)], body: Vec<u8>) -> hyper::Response<http_body_util::Full<Bytes>> {
    let mut builder = hyper::Response::builder().status(status);
    for (name, value) in headers {
        builder = builder.header(*name, value.as_str());
    }
    builder.body(http_body_util::Full::new(Bytes::from(body))).unwrap_or_default()
}

/// An error, as S3 writes them.
fn error(status: u16, code: &str, message: &str) -> hyper::Response<http_body_util::Full<Bytes>> {
    let body = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Error><Code>{code}</Code><Message>{}</Message></Error>",
        xml::escape(message)
    );
    reply(status, &[("content-type", "application/xml".to_owned())], body.into_bytes())
}

/// A text of a query, decoded.
fn decoded(text: &str) -> String {
    percent_encoding::percent_decode_str(text).decode_utf8_lossy().into_owned()
}

/// Checks the signature of a request : `None` when it is the one S3 would make, else the error.
fn checked(
    state: &State,
    method: &str,
    path: &str,
    query: &[(String, String)],
    headers: &hyper::HeaderMap,
    body: &[u8],
) -> Option<hyper::Response<http_body_util::Full<Bytes>>> {
    let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or_default().to_owned();
    let host = header("host");
    if let Some((_, signature)) = query.iter().find(|(name, _)| name == "X-Amz-Signature") {
        // A link which signs itself.
        let date =
            query.iter().find(|(name, _)| name == "X-Amz-Date").map(|(_, date)| date.clone()).unwrap_or_default();
        let seconds = query
            .iter()
            .find(|(name, _)| name == "X-Amz-Expires")
            .and_then(|(_, seconds)| seconds.parse().ok())
            .unwrap_or(0);
        let own: Vec<(String, String)> =
            query.iter().filter(|(name, _)| !name.starts_with("X-Amz-")).cloned().collect();
        let millis = chrono::NaiveDateTime::parse_from_str(&date, "%Y%m%dT%H%M%SZ")
            .map_or(0, |time| time.and_utc().timestamp_millis());
        let link = sign::Link { method, path, pairs: &own, seconds };
        let made = sign::presigned_query(&state.keys, &state.region, &host, &link, millis);
        let wanted = made.rsplit("X-Amz-Signature=").next().unwrap_or_default();
        return (wanted != signature).then(|| error(403, "SignatureDoesNotMatch", "the signature of the link"));
    }
    let authorization = header("authorization");
    let payload = header("x-amz-content-sha256");
    if payload != sign::UNSIGNED && payload != sign::sha256_hex(body) {
        return Some(error(400, "XAmzContentSHA256Mismatch", "the body is not the one which was signed"));
    }
    let signed_names =
        authorization.split("SignedHeaders=").nth(1).and_then(|rest| rest.split(',').next()).unwrap_or_default();
    let own: Vec<(String, String)> = signed_names
        .split(';')
        .filter(|name| !matches!(*name, "host" | "x-amz-content-sha256" | "x-amz-date" | "x-amz-security-token"))
        .map(|name| (name.to_owned(), header(name)))
        .collect();
    let millis = chrono::NaiveDateTime::parse_from_str(&header("x-amz-date"), "%Y%m%dT%H%M%SZ")
        .map_or(0, |time| time.and_utc().timestamp_millis());
    let request = sign::Request { method, path, query, headers: &own, payload: &payload };
    let made = sign::headers(&state.keys, &state.region, &host, &request, millis);
    let wanted =
        made.iter().find(|(name, _)| name == "authorization").map(|(_, value)| value.clone()).unwrap_or_default();
    (wanted != authorization)
        .then(|| error(403, "SignatureDoesNotMatch", "the request is not the one which was signed"))
}

/// Answers a request of the store.
async fn answer(
    state: &State,
    request: hyper::Request<hyper::body::Incoming>,
) -> hyper::Response<http_body_util::Full<Bytes>> {
    let method = request.method().as_str().to_owned();
    let path = request.uri().path().to_owned();
    let raw_query = request.uri().query().unwrap_or_default().to_owned();
    let headers = request.headers().clone();
    let body = request.into_body().collect().await.map(|collected| collected.to_bytes().to_vec()).unwrap_or_default();
    let line = if raw_query.is_empty() { format!("{method} {path}") } else { format!("{method} {path}?{raw_query}") };
    state.requests.lock().push(line.clone());
    {
        let mut failures = state.failures.lock();
        if let Some(failure) = failures.iter_mut().find(|failure| failure.times > 0 && line.contains(&failure.pattern))
        {
            failure.times -= 1;
            let code = if failure.status == 503 { "SlowDown" } else { "InternalError" };
            return error(failure.status, code, "a failure the test asked for");
        }
    }
    let query: Vec<(String, String)> = raw_query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            (decoded(name), decoded(value))
        })
        .collect();
    if let Some(refused) = checked(state, &method, &path, &query, &headers, &body) {
        return refused;
    }
    let value = |name: &str| query.iter().find(|(key, _)| key == name).map(|(_, value)| value.clone());
    let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or_default().to_owned();
    let Some(rest) = path.strip_prefix(&format!("/{}", state.bucket)) else {
        return error(404, "NoSuchBucket", "The specified bucket does not exist");
    };
    let key = decoded(rest.strip_prefix('/').unwrap_or(rest));
    let metadata: Vec<(String, String)> = headers
        .iter()
        .filter_map(|(name, value)| {
            name.as_str()
                .strip_prefix("x-amz-meta-")
                .map(|name| (name.to_owned(), value.to_str().unwrap_or_default().to_owned()))
        })
        .collect();
    let now = crate::instance::now_millis();
    match (method.as_str(), key.is_empty()) {
        ("GET", true) => {
            let prefix = value("prefix").unwrap_or_default();
            let after = value("continuation-token").unwrap_or_default();
            let most: usize = value("max-keys")
                .and_then(|most| most.parse().ok())
                .unwrap_or_else(|| state.page.load(Ordering::Relaxed));
            let delimiter = value("delimiter");
            let objects = state.objects.lock();
            let mut contents = String::new();
            let mut folders: Vec<String> = Vec::new();
            let mut count = 0;
            let mut last = String::new();
            let mut truncated = false;
            for (key, stored) in
                objects.range(after.clone()..).filter(|(key, _)| key.starts_with(&prefix) && **key != after)
            {
                if count == most {
                    truncated = true;
                    break;
                }
                if let Some(delimiter) = &delimiter
                    && let Some(at) = key[prefix.len()..].find(delimiter.as_str())
                {
                    let folder = key[..prefix.len() + at + delimiter.len()].to_owned();
                    if !folders.contains(&folder) {
                        folders.push(folder);
                    }
                    continue;
                }
                let modified = chrono::DateTime::from_timestamp_millis(stored.modified)
                    .unwrap_or_default()
                    .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
                contents.push_str(&format!(
                    "<Contents><Key>{}</Key><LastModified>{modified}</LastModified><ETag>{}</ETag><Size>{}</Size><StorageClass>STANDARD</StorageClass></Contents>",
                    xml::escape(key),
                    xml::escape(&stored.etag),
                    stored.bytes.len()
                ));
                count += 1;
                last.clone_from(key);
            }
            let next = if truncated {
                format!("<NextContinuationToken>{}</NextContinuationToken>", xml::escape(&last))
            } else {
                String::new()
            };
            let folders: String = folders
                .iter()
                .map(|folder| format!("<CommonPrefixes><Prefix>{}</Prefix></CommonPrefixes>", xml::escape(folder)))
                .collect();
            let body = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><ListBucketResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"><Name>{}</Name><Prefix>{}</Prefix><KeyCount>{count}</KeyCount><IsTruncated>{truncated}</IsTruncated>{next}{contents}{folders}</ListBucketResult>",
                state.bucket,
                xml::escape(&prefix)
            );
            reply(200, &[("content-type", "application/xml".to_owned())], body.into_bytes())
        }
        ("POST", false) if value("uploads").is_some() => {
            let id = format!("upload-{}", state.next_id.fetch_add(1, Ordering::Relaxed));
            state.uploads.lock().insert(id.clone(), Upload { key: key.clone(), parts: BTreeMap::new(), metadata });
            let body = format!(
                "<InitiateMultipartUploadResult><Bucket>{}</Bucket><Key>{}</Key><UploadId>{id}</UploadId></InitiateMultipartUploadResult>",
                state.bucket,
                xml::escape(&key)
            );
            reply(200, &[], body.into_bytes())
        }
        ("PUT", false) if value("uploadId").is_some() => {
            let id = value("uploadId").unwrap_or_default();
            let number: u32 = value("partNumber").and_then(|number| number.parse().ok()).unwrap_or(0);
            let mut uploads = state.uploads.lock();
            let Some(upload) = uploads.get_mut(&id) else { return error(404, "NoSuchUpload", "no such upload") };
            let etag = etag_of(&body);
            upload.parts.insert(number, (body, etag.clone()));
            reply(200, &[("etag", etag)], Vec::new())
        }
        ("POST", false) if value("uploadId").is_some() => {
            let id = value("uploadId").unwrap_or_default();
            let Some(upload) = state.uploads.lock().remove(&id) else {
                return error(404, "NoSuchUpload", "no such upload");
            };
            let text = String::from_utf8_lossy(&body).into_owned();
            let listed: Vec<(u32, String)> = xml::blocks(&text, "Part")
                .into_iter()
                .map(|part| {
                    (
                        xml::text(part, "PartNumber").and_then(|number| number.parse().ok()).unwrap_or(0),
                        xml::text(part, "ETag").unwrap_or_default(),
                    )
                })
                .collect();
            let mut whole = Vec::new();
            for (at, (number, etag)) in listed.iter().enumerate() {
                let Some((bytes, kept)) = upload.parts.get(number) else {
                    return error(400, "InvalidPart", "a part is missing");
                };
                if kept != etag {
                    return error(400, "InvalidPart", "the ETag of a part is not the one it was given");
                }
                if at + 1 < listed.len() && bytes.len() < 5 * 1024 * 1024 {
                    return error(400, "EntityTooSmall", "a part which is not the last has less than 5 MiB");
                }
                whole.extend_from_slice(bytes);
            }
            let etag = format!("\"{}-{}\"", &sign::sha256_hex(&whole)[..32], listed.len());
            state.objects.lock().insert(
                upload.key.clone(),
                Stored { bytes: whole, etag: etag.clone(), metadata: upload.metadata, modified: now },
            );
            let body = format!(
                "<CompleteMultipartUploadResult><Key>{}</Key><ETag>{}</ETag></CompleteMultipartUploadResult>",
                xml::escape(&upload.key),
                xml::escape(&etag)
            );
            reply(200, &[], body.into_bytes())
        }
        ("DELETE", false) if value("uploadId").is_some() => {
            state.uploads.lock().remove(&value("uploadId").unwrap_or_default());
            reply(204, &[], Vec::new())
        }
        ("PUT", false) => {
            let etag = etag_of(&body);
            state.objects.lock().insert(key, Stored { bytes: body, etag: etag.clone(), metadata, modified: now });
            reply(200, &[("etag", etag)], Vec::new())
        }
        ("HEAD" | "GET", false) => {
            let Some(stored) = state.objects.lock().get(&key).cloned() else {
                return if method == "HEAD" {
                    reply(404, &[], Vec::new())
                } else {
                    error(404, "NoSuchKey", "The specified key does not exist.")
                };
            };
            let wanted = header("if-match");
            if !wanted.is_empty() && wanted != stored.etag {
                return error(
                    412,
                    "PreconditionFailed",
                    "At least one of the pre-conditions you specified did not hold",
                );
            }
            let modified = httpdate::fmt_http_date(
                std::time::UNIX_EPOCH + std::time::Duration::from_millis(u64::try_from(stored.modified).unwrap_or(0)),
            );
            let mut out: Vec<(&str, String)> = vec![("etag", stored.etag.clone()), ("last-modified", modified)];
            let meta: Vec<(String, String)> =
                stored.metadata.iter().map(|(name, value)| (format!("x-amz-meta-{name}"), value.clone())).collect();
            if method == "HEAD" {
                out.push(("content-length", stored.bytes.len().to_string()));
                let mut response = reply(200, &out, Vec::new());
                for (name, value) in meta {
                    if let (Ok(name), Ok(value)) = (
                        hyper::header::HeaderName::from_bytes(name.as_bytes()),
                        hyper::header::HeaderValue::from_str(&value),
                    ) {
                        response.headers_mut().insert(name, value);
                    }
                }
                // The length of the object, not of this empty body.
                return response;
            }
            let range = header("range");
            if let Some((start, end)) = range.strip_prefix("bytes=").and_then(|range| range.split_once('-')) {
                let start: usize = start.parse().unwrap_or(0);
                let end: usize = end
                    .parse::<usize>()
                    .unwrap_or(stored.bytes.len().saturating_sub(1))
                    .min(stored.bytes.len().saturating_sub(1));
                if start > end {
                    return error(416, "InvalidRange", "The requested range is not satisfiable");
                }
                return reply(206, &out, stored.bytes[start..=end].to_vec());
            }
            reply(200, &out, stored.bytes)
        }
        ("DELETE", false) => {
            state.objects.lock().remove(&key);
            reply(204, &[], Vec::new())
        }
        _ => error(400, "NotImplemented", "the fake store does not do this"),
    }
}
