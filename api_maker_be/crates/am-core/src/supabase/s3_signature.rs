//! Who sends a request of the S3 protocol : its signature (Signature Version 4), in its `Authorization`, in its address (a link which
//! signs itself), or in the fields of a form (a page which uploads, with a policy the server signed). It is read, checked and refused as
//! Storage does it.
//!
//! Two pairs of keys sign : the access keys of the project, which act as its server (no policy applies), and the ones of a user : the
//! name of the project, its anon key, and the token of their session.

use bytes::Bytes;
use percent_encoding::percent_decode_str;
use serde_json::Value;

use super::form::{self, Form};
use super::keys::{Caller, KeyKind};
use super::storage::{Result, StorageError};
use super::{Asked, Context};
use crate::s3::sign;

/// How far the clock of a client may be from the server's.
const SKEW: i64 = 15 * 60;
/// The longest a link is good for.
const LONGEST: i64 = 604_800;
/// The name of the project in a local Supabase, which its users sign with.
const LOCAL_PROJECT: &str = "stub";
/// The largest piece of a body which is sent in signed pieces.
const MOST_SIGNED: usize = 8 * 1024 * 1024;
/// The longest line before a piece, and the most bytes after the last one.
const MOST_LINE: usize = 256;
const MOST_TRAILER: usize = 8 * 1024;
/// The most fields a form has.
const MOST_FIELDS: usize = 20;
/// The fields of a form its policy does not have to name.
const NOT_IN_A_POLICY: [&str; 6] =
    ["policy", "x-amz-signature", "x-amz-algorithm", "x-amz-credential", "x-amz-date", "x-amz-security-token"];
/// The parameters of a link which sign it : the other ones of `x-amz-` are headers of the request.
const OF_A_LINK: [&str; 8] = [
    "x-amz-algorithm",
    "x-amz-content-sha256",
    "x-amz-credential",
    "x-amz-date",
    "x-amz-expires",
    "x-amz-security-token",
    "x-amz-signature",
    "x-amz-signedheaders",
];

fn refused(status: u16, code: &str, said: impl Into<String>) -> StorageError {
    StorageError::new(status, code, said, code)
}

pub(super) fn denied(said: impl Into<String>) -> StorageError {
    refused(403, "AccessDenied", said)
}

fn invalid(said: &str) -> StorageError {
    refused(400, "InvalidSignature", said)
}

/// A signature, as it came.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Signature {
    access_key: String,
    day: String,
    region: String,
    service: String,
    /// The names of the headers it signs.
    headers: Vec<String>,
    /// In hex.
    text: String,
    /// When it was made : `20130524T000000Z`.
    date: String,
    /// The SHA-256 of the body, or what is said of a body which is not signed.
    content: Option<String>,
    /// The token of a user's session.
    token: Option<String>,
}

/// Where a signature stands.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Place {
    Headers,
    Address,
    Form(Form),
}

/// A request whose signature is right.
#[derive(Debug)]
pub(super) struct Signed {
    /// Who asks.
    pub(super) caller: Caller,
    /// The names of the headers which are signed.
    headers: Vec<String>,
    /// The headers a link carries in its address.
    pub(super) of_the_link: Vec<(String, String)>,
    /// The form of a page which uploads, and how many bytes its policy lets a file have.
    pub(super) form: Option<(Form, Option<(u64, u64)>)>,
    /// What the pieces of the body are signed with : the key, the date, where it holds, and the signature of the request.
    chain: (Vec<u8>, String, String, String),
}

/// The time of a signature, in seconds.
fn time_of(date: &str) -> Result<i64> {
    let parsed = chrono::NaiveDateTime::parse_from_str(date, "%Y%m%dT%H%M%SZ").ok();
    parsed
        .filter(|time| time.format("%Y%m%dT%H%M%SZ").to_string() == date)
        .map(|time| time.and_utc().timestamp())
        .ok_or_else(|| invalid("Invalid request date"))
}

fn skewed() -> StorageError {
    refused(403, "RequestTimeTooSkewed", "The difference between the request time and the server's time is too large.")
}

/// How old a signature is, in seconds : one of tomorrow is none.
fn age_of(date: &str, now: i64) -> Result<i64> {
    let age = now - time_of(date)?;
    if age < -SKEW { Err(skewed()) } else { Ok(age) }
}

/// The parts of a credential, `<access key>/<day>/<region>/<service>/aws4_request`.
fn credential_of(credential: &str) -> Result<[String; 4]> {
    let parts: Vec<&str> = credential.split('/').collect();
    match parts.as_slice() {
        [access_key, day, region, service, _] => Ok([access_key, day, region, service].map(|part| (*part).to_owned())),
        _ => Err(invalid("Invalid credentials")),
    }
}

/// The signature of a request, wherever it stands.
fn signature_of(asked: &Asked, pairs: &[(String, String)], now: i64) -> Result<(Signature, Place)> {
    let format = || invalid("Invalid signature format");
    if let Some(said) = asked.header("authorization").and_then(|said| said.strip_prefix("AWS4-HMAC-SHA256 ")) {
        let part = |name: &str| {
            said.split(',').find_map(|piece| {
                let (found, value) = piece.split_once('=')?;
                (found.trim() == name).then(|| value.trim().to_owned())
            })
        };
        let (credential, headers, text) = (part("Credential"), part("SignedHeaders"), part("Signature"));
        let date = asked.header("x-amz-date").map(str::to_owned);
        let (Some(credential), Some(headers), Some(text), Some(date)) = (credential, headers, text, date) else {
            return Err(format());
        };
        if age_of(&date, now)? > SKEW {
            return Err(skewed());
        }
        let [access_key, day, region, service] = credential_of(&credential)?;
        let headers = headers.split(';').map(str::to_owned).collect();
        let content = asked.header("x-amz-content-sha256").map(str::to_owned);
        let token = asked.header("x-amz-security-token").map(str::to_owned);
        let signature = Signature { access_key, day, region, service, headers, text, date, content, token };
        return Ok((signature, Place::Headers));
    }
    let pair = |name: &str| pairs.iter().find(|(found, _)| found == name).map(|(_, value)| value.clone());
    if let Some(credential) = pair("X-Amz-Credential") {
        let (headers, text, date) = (pair("X-Amz-SignedHeaders"), pair("X-Amz-Signature"), pair("X-Amz-Date"));
        let (Some(headers), Some(text), Some(date), Some(expires)) = (headers, text, date, pair("X-Amz-Expires"))
        else {
            return Err(format());
        };
        let seconds = expires.parse::<i64>().ok().filter(|seconds| seconds.to_string() == expires);
        let seconds = seconds.filter(|seconds| (1..=LONGEST).contains(seconds));
        let seconds = seconds.ok_or_else(|| invalid("Invalid expiration"))?;
        if age_of(&date, now)? > seconds {
            return Err(over());
        }
        let [access_key, day, region, service] = credential_of(&credential)?;
        let headers = headers.split(';').map(str::to_owned).collect();
        let (content, token) = (pair("X-Amz-Content-Sha256"), pair("X-Amz-Security-Token"));
        let signature = Signature { access_key, day, region, service, headers, text, date, content, token };
        return Ok((signature, Place::Address));
    }
    let kind = asked.header("content-type").unwrap_or_default();
    if kind.to_ascii_lowercase().starts_with("multipart/form-data") {
        let form = form::read(&asked.body, kind, MOST_FIELDS);
        if !form.is_whole {
            return Err(refused(400, "InvalidRequest", form.fault.unwrap_or("Invalid form")));
        }
        let field = |name: &str| form.texts().find(|(found, _)| *found == name).map(|(_, value)| value.clone());
        // (A form without a file has no fields to Storage, whatever came.)
        let (credential, text) = (field("X-Amz-Credential"), field("X-Amz-Signature").filter(|_| form.file.is_some()));
        let (Some(credential), Some(text), Some(_), Some(date)) =
            (credential, text, field("Policy"), field("X-Amz-Date"))
        else {
            return Err(format());
        };
        let mut names: Vec<String> = form.texts().map(|(name, _)| name.to_ascii_lowercase()).collect();
        names.sort_unstable();
        if names.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(invalid("Duplicate form field in POST policy request"));
        }
        let [access_key, day, region, service] = credential_of(&credential)?;
        let (content, token) = (field("X-Amz-Content-Sha256"), field("X-Amz-Security-Token"));
        let signature = Signature { access_key, day, region, service, headers: Vec::new(), text, date, content, token };
        return Ok((signature, Place::Form(form)));
    }
    Err(denied("Missing signature"))
}

fn over() -> StorageError {
    refused(400, "ExpiredToken", "The provided token has expired.")
}

/// Who may sign with these keys, and with which secrets.
fn secrets_of(context: &Context, signature: &Signature) -> Result<Vec<String>> {
    let wrong_key = || denied("Invalid Access Key");
    if signature.token.is_none() {
        let own = super::s3::keys(context);
        return if signature.access_key == own.access_key_id {
            Ok(vec![own.secret_access_key])
        } else {
            Err(wrong_key())
        };
    }
    // The token is what lets a user in : the secret is what everybody knows of the project.
    let is_local = context.project.is_local() && signature.access_key == LOCAL_PROJECT;
    if signature.access_key != context.project.name && !is_local {
        return Err(wrong_key());
    }
    let mut secrets = vec![context.keys.anon_key.clone(), signature.access_key.clone()];
    secrets.extend(context.keys.publishable.iter().cloned());
    Ok(secrets)
}

/// Checks the signature of a request.
///
/// # Errors
///
/// As Storage refuses one which is none, is over, of another project, or not right.
pub(super) fn check(
    context: &Context,
    asked: &Asked,
    pairs: &[(String, String)],
    bucket: &str,
    now: i64,
) -> Result<Signed> {
    let (signature, place) = signature_of(asked, pairs, now)?;
    let secrets = secrets_of(context, &signature)?;
    if signature.service != "s3" {
        return Err(denied("Invalid Service"));
    }
    if signature.date.get(..8) != Some(signature.day.as_str()) {
        return Err(invalid("Credential scope date does not match request date"));
    }
    let texts = match &place {
        Place::Form(form) => vec![form.text("policy").unwrap_or_default()],
        _ => texts_to_sign(asked, pairs, &signature),
    };
    let keys = secrets.iter().map(|secret| sign::key_of(secret, &signature.day, &signature.region, "s3"));
    let is_right = |key: &Vec<u8>| {
        texts.iter().any(|text| {
            let own = sign::signed(key, text);
            bool::from(subtle::ConstantTimeEq::ct_eq(own.as_bytes(), signature.text.as_bytes()))
        })
    };
    let Some(key) = keys.into_iter().find(is_right) else {
        let said = "The request signature we calculated does not match the signature you provided";
        return Err(refused(
            403,
            "SignatureDoesNotMatch",
            if signature.token.is_some() {
                format!("{said}, Check your credentials. The session token should be a valid JWT token")
            } else {
                format!("{said}. Check your key and signing method.")
            },
        ));
    };
    let form = match place {
        Place::Form(form) => {
            let range = policy_holds(&form, bucket, now)?;
            Some((form, range))
        }
        _ => {
            // A body which says its SHA-256 is that body.
            if signature.token.is_none() || asked.header("authorization").is_some() {
                is_the_body(asked, signature.content.as_deref())?;
            }
            None
        }
    };
    let scope = format!("{}/{}/s3/aws4_request", signature.day, signature.region);
    let is_link =
        form.is_none() && asked.header("authorization").is_none_or(|said| !said.starts_with("AWS4-HMAC-SHA256 "));
    let of_the_link: Vec<(String, String)> = pairs
        .iter()
        .filter(|_| is_link)
        .map(|(name, value)| (name.to_ascii_lowercase(), value.clone()))
        .filter(|(name, _)| name.starts_with("x-amz-") && !OF_A_LINK.contains(&name.as_str()))
        .collect();
    let mut headers: Vec<String> = signature.headers.iter().map(|name| name.to_ascii_lowercase()).collect();
    headers.extend(of_the_link.iter().map(|(name, _)| name.clone()));
    let chain = (key, signature.date.clone(), scope, signature.text.clone());
    let caller = caller_of(context, signature.token, now)?;
    Ok(Signed { caller, headers, of_the_link, form, chain })
}

/// Whether a body is the one its SHA-256 is of, for a body whose SHA-256 is said.
fn is_the_body(asked: &Asked, said: Option<&str>) -> Result<()> {
    let hash = said.filter(|said| said.len() == 64 && said.bytes().all(|letter| letter.is_ascii_hexdigit()));
    if hash.is_none_or(|hash| hash.eq_ignore_ascii_case(&sign::sha256_hex(&asked.body))) {
        return Ok(());
    }
    let said = "The provided 'x-amz-content-sha256' header does not match what was computed.";
    Err(refused(400, "XAmzContentSHA256Mismatch", said))
}

/// The server of the project, or the user of a token.
fn caller_of(context: &Context, token: Option<String>, now: i64) -> Result<Caller> {
    if let Some(token) = token {
        let claims = context.keys.storage_claims(&token, now).map_err(denied)?;
        let role = claims.get("role").and_then(Value::as_str).unwrap_or_default().to_owned();
        return Ok(Caller { role, claims, user_token: Some(token), key: KeyKind::Public, has_token: true });
    }
    let claims = am_crypto::jws::read_unchecked(&context.keys.service_role_key).map(|(_, claims)| claims);
    Ok(Caller {
        role: "service_role".to_owned(),
        claims: claims.unwrap_or_default(),
        user_token: None,
        key: KeyKind::Secret,
        has_token: true,
    })
}

/// The path of a request as Signature Version 4 signs it for S3 : each piece decoded, then encoded once.
fn canonical_path(path: &str) -> String {
    let encoded = |piece: &str| sign::uri_encode(&percent_decode_str(piece).decode_utf8_lossy(), false);
    path.split('/').map(encoded).collect::<Vec<_>>().join("/")
}

/// The hosts a client may have signed : the one a proxy in front of the server says it was asked for, and the one the server was.
fn hosts_of(asked: &Asked) -> Vec<String> {
    let mut hosts = Vec::new();
    if let Some(host) = asked.header("x-forwarded-host") {
        let host = host.trim().to_ascii_lowercase();
        hosts.push(match asked.header("x-forwarded-port").filter(|port| !matches!(*port, "443" | "80" | "")) {
            Some(port) => match host.rsplit_once(':') {
                Some((name, digits)) if digits.bytes().all(|digit| digit.is_ascii_digit()) => format!("{name}:{port}"),
                _ => format!("{host}:{port}"),
            },
            None => host,
        });
    }
    hosts.extend(asked.header("host").map(str::to_owned));
    hosts.dedup();
    hosts
}

/// What a client may have signed of a request. (Some clients sign the path as they send it, some as S3 writes it.)
fn texts_to_sign(asked: &Asked, pairs: &[(String, String)], signature: &Signature) -> Vec<String> {
    let is_link = pairs.iter().any(|(name, _)| name == "X-Amz-Signature");
    let payload = match &signature.content {
        _ if is_link && asked.method == "GET" => sign::UNSIGNED,
        Some(content) => content,
        None => sign::UNSIGNED,
    };
    let query: Vec<(String, String)> = pairs.iter().filter(|(name, _)| name != "X-Amz-Signature").cloned().collect();
    let query = sign::canonical_query(&query);
    let mut names: Vec<String> = signature.headers.iter().map(|name| name.to_ascii_lowercase()).collect();
    names.sort_unstable();
    let mut paths = vec![asked.path.clone(), canonical_path(&asked.path)];
    paths.dedup();
    let mut texts = Vec::new();
    for host in hosts_of(asked) {
        // (A signed header which is not there is left out : the signature is not right then. A proxy may drop a length of nothing.)
        let lines: String = names
            .iter()
            .filter_map(|name| {
                let value = match name.as_str() {
                    "host" => host.clone(),
                    _ => {
                        let values: Vec<&str> = asked.headers_named(name).collect();
                        if values.is_empty() && name != "content-length" {
                            return None;
                        }
                        if values.is_empty() { "0".to_owned() } else { values.join(",") }
                    }
                };
                Some(format!("{name}:{}\n", value.split_whitespace().collect::<Vec<_>>().join(" ")))
            })
            .collect();
        for path in &paths {
            let canonical = format!("{}\n{path}\n{query}\n{lines}\n{}\n{payload}", asked.method, names.join(";"));
            texts.push(format!(
                "{}\n{}\n{}/{}/s3/aws4_request\n{}",
                sign::ALGORITHM,
                signature.date,
                signature.day,
                signature.region,
                sign::sha256_hex(canonical.as_bytes())
            ));
        }
    }
    texts
}

impl Signed {
    /// Whether every header of a kind which came is signed too : one which somebody added on the way changes nothing.
    ///
    /// # Errors
    ///
    /// The first one which is not.
    pub(super) fn covers(&self, asked: &Asked, is_guarded: impl Fn(&str) -> bool) -> Result<()> {
        let added = asked.headers.iter().find(|(name, _)| is_guarded(name) && !self.headers.contains(name));
        added.map_or(Ok(()), |(name, _)| {
            Err(denied(format!("The \"{name}\" header must be included in the request's SignedHeaders")))
        })
    }

    /// The body of a request : as it came, or read out of its pieces (`aws-chunked`).
    ///
    /// # Errors
    ///
    /// A piece whose signature is not right, pieces which are none, another length than the one which was said.
    pub(super) fn body(&self, asked: &Asked) -> Result<Bytes> {
        let content = asked.header("x-amz-content-sha256").unwrap_or_default();
        let is_signed = content.starts_with("STREAMING-AWS4-HMAC-SHA256-PAYLOAD");
        let in_pieces = is_signed || content.starts_with("STREAMING-UNSIGNED-PAYLOAD");
        // (Some clients say it in the encoding alone.)
        let is_said = asked.header("content-encoding").is_some_and(|encoding| encoding.contains("aws-chunked"));
        if !in_pieces && !is_said {
            return Ok(asked.body.clone());
        }
        let length = asked.header("x-amz-decoded-content-length").and_then(|length| length.parse::<usize>().ok());
        if in_pieces && length.is_none() {
            return Err(refused(411, "MissingContentLength", "You must provide the Content-Length HTTP header."));
        }
        let read = self.pieces(&asked.body, is_signed, content.ends_with("-TRAILER") || !in_pieces)?;
        match length {
            Some(length) if read.len() > length => Err(StorageError::too_large()),
            Some(length) if read.len() < length => {
                Err(refused(400, "EntityTooSmall", "The object is smaller than the minimum allowed size"))
            }
            _ => Ok(Bytes::from(read)),
        }
    }

    /// `<size in hex>[;chunk-signature=<signature>]\r\n<bytes>\r\n`, again and again, the last one of size 0 ; the headers which come
    /// after it (`x-amz-checksum-crc32:…`) end with an empty line.
    fn pieces(&self, body: &[u8], is_signed: bool, with_trailer: bool) -> Result<Vec<u8>> {
        let fault = |said: &str| refused(400, "InvalidRequest", said);
        let (key, date, scope, first) = &self.chain;
        let mut before = first.clone();
        let mut out = Vec::with_capacity(body.len());
        let mut at = 0;
        loop {
            let rest = &body[at..];
            let end = memchr::memmem::find(rest, b"\r\n");
            if end.unwrap_or(rest.len()) > MOST_LINE {
                return Err(too_long("chunk header", MOST_LINE));
            }
            let Some(end) = end else {
                let said = if rest.is_empty() { "Missing final chunk" } else { "Incomplete chunk header" };
                return Err(fault(said));
            };
            let line = String::from_utf8_lossy(&rest[..end]).into_owned();
            let (size, signature) = match line.split_once(";chunk-signature=") {
                Some((size, signature)) => (size, Some(signature)),
                None if is_signed => return Err(invalid("Missing chunk signature")),
                None => (line.as_str(), None),
            };
            let is_hex = |text: &str| !text.is_empty() && text.bytes().all(|letter| letter.is_ascii_hexdigit());
            if signature.is_some_and(|signature| signature.len() != 64 || !is_hex(signature)) {
                return Err(fault("Invalid chunk header"));
            }
            let size = Some(size)
                .filter(|size| is_hex(size))
                .and_then(|size| usize::from_str_radix(size, 16).ok())
                .ok_or_else(|| fault("Invalid chunk size"))?;
            if is_signed && size > MOST_SIGNED {
                return Err(too_long("chunk", MOST_SIGNED));
            }
            let start = at + end + 2;
            let piece =
                body.get(start..start.saturating_add(size)).ok_or_else(|| fault("Unexpected end of chunk data"))?;
            if is_signed {
                let own = [sign::EMPTY_SHA256.to_owned(), sign::sha256_hex(piece)];
                let text = format!("AWS4-HMAC-SHA256-PAYLOAD\n{date}\n{scope}\n{before}\n{}\n{}", own[0], own[1]);
                let own = sign::signed(key, &text);
                let said = signature.unwrap_or_default();
                if !bool::from(subtle::ConstantTimeEq::ct_eq(own.as_bytes(), said.as_bytes())) {
                    let said = "The request signature we calculated does not match the signature you provided. Check your key and signing method.";
                    return Err(refused(403, "SignatureDoesNotMatch", said));
                }
                before = own;
            }
            out.extend_from_slice(piece);
            at = start + size;
            if size == 0 && with_trailer {
                return trailer_ends(&body[at..]).map(|()| out);
            }
            if body.get(at..at + 2) != Some(b"\r\n") {
                return Err(fault("Missing CRLF after chunk data"));
            }
            at += 2;
            if size == 0 {
                return if at == body.len() { Ok(out) } else { Err(fault("Unexpected data after final chunk")) };
            }
        }
    }
}

fn too_long(what: &str, most: usize) -> StorageError {
    let said = format!("The {what} exceeded {most} bytes");
    StorageError::new(413, "Payload too large", said, "EntityTooLarge")
}

/// The headers after the last piece : lines, and an empty one at the end. (Some clients send none at all.)
fn trailer_ends(rest: &[u8]) -> Result<()> {
    let end = if rest == b"\r\n" { Some(0) } else { memchr::memmem::find(rest, b"\r\n\r\n") };
    match end {
        Some(end) if end > MOST_TRAILER => Err(too_long("chunk trailer", MOST_TRAILER)),
        Some(end) if end == 0 || end + 4 == rest.len() => Ok(()),
        Some(_) => Err(refused(400, "InvalidRequest", "Unexpected data after final chunk")),
        None => Err(refused(400, "InvalidRequest", "Incomplete trailer section")),
    }
}

// ───────────────────────────────────────────── the policy of a form

/// Whether what a form carries is what its policy lets it : how many bytes the file may have.
///
/// # Errors
///
/// A policy which is none or is over, a field which is not as it says, one it does not name.
fn policy_holds(form: &Form, bucket: &str, now: i64) -> Result<Option<(u64, u64)>> {
    use base64::Engine as _;
    let encoded = form.text("policy").unwrap_or_default();
    let policy: Value = super::storage_form::lenient_base64(&encoded)
        .or_else(|| base64::engine::general_purpose::STANDARD.decode(&encoded).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .filter(|policy: &Value| policy.is_object() || policy.is_array())
        .ok_or_else(|| invalid("Invalid POST policy"))?;
    let until = policy.get("expiration").and_then(Value::as_str).filter(|until| !until.is_empty());
    let until = until.ok_or_else(|| invalid("Missing policy expiration"))?;
    let until = chrono::DateTime::parse_from_rfc3339(until).map_err(|_| invalid("Invalid policy expiration"))?;
    if until.timestamp() < now {
        return Err(over());
    }
    let conditions = policy.get("conditions").and_then(Value::as_array);
    let conditions = conditions.ok_or_else(|| invalid("Invalid policy conditions"))?;
    let mut fields: Vec<(String, String)> =
        form.texts().map(|(name, value)| (name.to_ascii_lowercase(), value.clone())).collect();
    fields.retain(|(name, _)| name != "bucket");
    fields.push(("bucket".to_owned(), bucket.to_owned()));
    let mut named = Vec::new();
    let mut range = None;
    for condition in conditions {
        named.extend(condition_holds(condition, &fields, &mut range)?);
    }
    let free = |name: &str| NOT_IN_A_POLICY.contains(&name) || name.starts_with("x-ignore-");
    match fields.iter().find(|(name, _)| !free(name) && !named.contains(name)) {
        Some((name, _)) => {
            Err(denied(format!("Policy condition failed: field \"{name}\" is not covered by the policy")))
        }
        None => Ok(range),
    }
}

/// One condition of a policy : the field it is about.
fn condition_holds(
    condition: &Value,
    fields: &[(String, String)],
    range: &mut Option<(u64, u64)>,
) -> Result<Option<String>> {
    let text = |value: &Value| value.as_str().map_or_else(|| value.to_string(), str::to_owned);
    let actual = |name: &str| fields.iter().find(|(found, _)| found == name).map(|(_, value)| value.as_str());
    let equals = |name: String, wanted: String| {
        if actual(&name) == Some(wanted.as_str()) {
            Ok(Some(name))
        } else {
            Err(denied(format!("Policy condition failed: \"{name}\" does not match")))
        }
    };
    match condition {
        Value::Object(one) => match one.iter().next() {
            Some((name, wanted)) if one.len() == 1 => equals(name.to_ascii_lowercase(), text(wanted)),
            _ => Err(invalid("Invalid policy condition")),
        },
        Value::Array(parts) => {
            let operator = parts.first().and_then(Value::as_str).unwrap_or_default();
            if operator.eq_ignore_ascii_case("content-length-range") {
                *range = Some(range_of(parts)?);
                return Ok(None);
            }
            let target = parts.get(1).and_then(Value::as_str).filter(|_| matches!(operator, "eq" | "starts-with"));
            let target = target.ok_or_else(|| invalid("Unsupported policy condition"))?;
            let name =
                target.strip_prefix('$').ok_or_else(|| invalid("Invalid policy condition"))?.to_ascii_lowercase();
            let wanted = parts.get(2).map(text).unwrap_or_default();
            if operator == "eq" {
                return equals(name, wanted);
            }
            // (A list of types : each of them.)
            let begins = |value: &str| match name.as_str() {
                "content-type" => {
                    value.trim_end_matches(',').split(',').all(|kind| kind.trim().starts_with(wanted.as_str()))
                }
                _ => value.starts_with(wanted.as_str()),
            };
            if actual(&name).is_some_and(begins) {
                Ok(Some(name))
            } else {
                Err(denied(format!("Policy condition failed: \"{name}\" does not start with \"{wanted}\"")))
            }
        }
        _ => Err(invalid("Unsupported policy condition")),
    }
}

/// `["content-length-range", least, most]`, as numbers or as texts of digits.
fn range_of(parts: &[Value]) -> Result<(u64, u64)> {
    let bound = |value: Option<&Value>| match value? {
        Value::Number(number) => number.as_u64(),
        Value::String(digits) if digits.bytes().all(|digit| digit.is_ascii_digit()) => digits.parse().ok(),
        _ => None,
    };
    match (parts.len(), bound(parts.get(1)), bound(parts.get(2))) {
        (3, Some(least), Some(most)) if least <= most => Ok((least, most)),
        _ => Err(invalid("Invalid content-length-range condition")),
    }
}

#[cfg(test)]
#[path = "s3_signature_tests.rs"]
mod tests;
