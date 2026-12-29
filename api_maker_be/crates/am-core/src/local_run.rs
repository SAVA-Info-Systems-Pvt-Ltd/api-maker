//! The API of "API Maker Launchpad", the desktop app which runs API Maker and its databases on a developer machine
//! (`LocalRunUtils`, `/api/local-run/*`).
//!
//! It exists only when the app started API Maker with `AM_LOCAL_RUN_TOKEN` (24 characters at least), and it only
//! answers requests of this computer which carry that token (`x-am-local-run-token`). With it the app makes the
//! instance of a database it started in one click (the credentials go into a block of the default secret of the
//! administrator which the app manages, the instance names them like any other key of the secret), attaches a git
//! repository to an administrator, reads or makes the sync token of the local client, takes the files a folder of
//! the local client needs, and commits everything to the repository. API Maker Cloud makes the instances of the
//! databases it installs on its servers with it too.

use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use bson::{Bson, Document, doc, oid::ObjectId};
use futures_util::TryStreamExt as _;
use sha2::{Digest as _, Sha256};

use am_value::js::value::{is_truthy, to_text, trim};

use crate::app::{App, collection};
use crate::error::Thrown;
use crate::instance::Handled;
use crate::request::ApiRequest;
use crate::response::Answer;
use crate::sites::generic::{self, Call, Operation};
use crate::sites::models::Model;

/// The header of the token.
const TOKEN_HEADER: &str = "x-am-local-run-token";
/// The variable of the environment the app passes the token in (never written in `.env` : that file is copied into
/// the images of the sandboxes).
const TOKEN_ENV: &str = "AM_LOCAL_RUN_TOKEN";
/// The shortest token which enables the API.
const MIN_TOKEN_LENGTH: usize = 24;
/// The instances read `localRun.<name>.connectionString` from the default secret.
const SECRET_ROOT: &str = "localRun";
const BLOCK_START: &str = "// <api-maker-local-run>";
const BLOCK_END: &str = "// </api-maker-local-run>";
const BLOCK_VARIABLE: &str = "__amLocalRunDatabases";
/// The longest text of a request.
const MAX_VALUE_LENGTH: usize = 4_000;
/// The kinds of database the app starts.
const SUPPORTED_TYPES: [&str; 4] = ["MONGO_DB", "POSTGRE_SQL_DB", "MYSQL_DB", "MARIA_DB"];
/// What this server offers to the app : an older server lists fewer, the app then says to update.
const FEATURES: [&str; 4] = ["instances", "git", "sync-token", "local-client"];
const SYNC_TOKEN_CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
const DEFAULT_COMMIT_MESSAGE: &str = "Committed from Launchpad";

/// The headers in which reverse proxies, load balancers and tunnels pass on the address of the original client.
const FORWARDING_HEADERS: [&str; 9] = [
    "forwarded",
    "x-forwarded-for",
    "x-original-forwarded-for",
    "x-real-ip",
    "x-client-ip",
    "x-cluster-client-ip",
    "cf-connecting-ip",
    "true-client-ip",
    "fastly-client-ip",
];

/// API Maker makes its first administrator a few seconds after it starts : requests made meanwhile wait for it.
const ADMIN_WAIT: Duration = Duration::from_secs(30);
/// The default secret of an administrator is made once its code ran in a sandbox : waited for as long.
const DEFAULT_SECRET_WAIT: Duration = Duration::from_secs(180);
const POLL: Duration = Duration::from_secs(2);

/// Upserts and deletes read, change and write back the default secret : one at a time, or one would lose the
/// change of the other (`serialize`).
static QUEUE: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(|| tokio::sync::Mutex::new(()));

/// A route of the API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// `GET /info`
    Info,
    /// `GET /instances`
    Instances,
    /// `POST /instances`
    SaveInstance,
    /// `DELETE /instances/:name`
    DeleteInstance,
    /// `GET /git`
    Git,
    /// `PUT /git`
    SaveGit,
    /// `DELETE /git`
    DetachGit,
    /// `POST /git/branches`
    Branches,
    /// `POST /git/commit`
    Commit,
    /// `GET /sync-token`
    SyncToken,
    /// `POST /sync-token`
    MakeSyncToken,
    /// `GET /local-client`
    LocalClient,
}

impl Route {
    /// The route of a request, with its parameters.
    #[must_use]
    pub fn of(method: &str, path: &str) -> Option<(Self, Document)> {
        let rest = path.strip_prefix("/api/local-run/")?;
        let route = match (method, rest) {
            ("GET" | "HEAD", "info") => Self::Info,
            ("GET" | "HEAD", "instances") => Self::Instances,
            ("POST", "instances") => Self::SaveInstance,
            ("GET" | "HEAD", "git") => Self::Git,
            ("PUT", "git") => Self::SaveGit,
            ("DELETE", "git") => Self::DetachGit,
            ("POST", "git/branches") => Self::Branches,
            ("POST", "git/commit") => Self::Commit,
            ("GET" | "HEAD", "sync-token") => Self::SyncToken,
            ("POST", "sync-token") => Self::MakeSyncToken,
            ("GET" | "HEAD", "local-client") => Self::LocalClient,
            ("DELETE", rest) => {
                let name = rest.strip_prefix("instances/").filter(|name| !name.is_empty() && !name.contains('/'))?;
                let name = percent_encoding::percent_decode_str(name).decode_utf8().ok()?.into_owned();
                return Some((Self::DeleteInstance, doc! { "name": name }));
            }
            _ => return None,
        };
        Some((route, Document::new()))
    }

    /// The name the requests of the route are counted under.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Info => "GET /api/local-run/info",
            Self::Instances => "GET /api/local-run/instances",
            Self::SaveInstance => "POST /api/local-run/instances",
            Self::DeleteInstance => "DELETE /api/local-run/instances/:name",
            Self::Git => "GET /api/local-run/git",
            Self::SaveGit => "PUT /api/local-run/git",
            Self::DetachGit => "DELETE /api/local-run/git",
            Self::Branches => "POST /api/local-run/git/branches",
            Self::Commit => "POST /api/local-run/git/commit",
            Self::SyncToken => "GET /api/local-run/sync-token",
            Self::MakeSyncToken => "POST /api/local-run/sync-token",
            Self::LocalClient => "GET /api/local-run/local-client",
        }
    }
}

// ── the network ──

/// `normalizeIP` : the address of a client as a bare IP, without quotes, brackets, port or zone.
#[must_use]
pub fn normalize_ip(value: &str) -> String {
    let mut ip = trim(value);
    if ip.len() >= 2 && ip.starts_with('"') && ip.ends_with('"') {
        ip = trim(&ip[1..ip.len() - 1]);
    }
    let mut ip = ip.to_owned();
    if let Some(inner) = ip.strip_prefix('[') {
        ip = match inner.find(']') {
            Some(end) if end > 0 => inner[..end].to_owned(),
            _ => inner.to_owned(),
        };
    } else if let Some(colon) = ip.find(':')
        && ip.rfind(':') == Some(colon)
        && ip.contains('.')
    {
        ip.truncate(colon);
    }
    if let Some(zone) = ip.find('%') {
        ip.truncate(zone);
    }
    ip.to_lowercase()
}

/// Four numbers of an IPv4 address of up to 3 digits each, each up to 255.
fn dotted(text: &str) -> Option<[u8; 4]> {
    let parts: Vec<&str> = text.split('.').collect();
    if parts.len() != 4 {
        return None;
    }
    let mut bytes = [0_u8; 4];
    for (at, part) in parts.iter().enumerate() {
        if part.is_empty() || part.len() > 3 || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        bytes[at] = part.parse::<u8>().ok()?;
    }
    Some(bytes)
}

/// `ipv4Bytes` : the four bytes of an IPv4 address, an IPv4 mapped IPv6 address (`::ffff:a.b.c.d`) included.
#[must_use]
pub fn ipv4_bytes(value: &str) -> Option<[u8; 4]> {
    let ip = normalize_ip(value);
    if let Some(bytes) = dotted(&ip) {
        return Some(bytes);
    }
    let words = ipv6_words(&ip)?;
    if words[..5].iter().all(|word| *word == 0) && words[5] == 0xffff {
        let [a, b] = words[6].to_be_bytes();
        let [c, d] = words[7].to_be_bytes();
        return Some([a, b, c, d]);
    }
    None
}

/// `ipv6Words` : the eight groups of an IPv6 address, compressed (`::1`), with an IPv4 tail, or written in full.
#[must_use]
pub fn ipv6_words(value: &str) -> Option<[u16; 8]> {
    let ip = normalize_ip(value);
    if !ip.contains(':') {
        return None;
    }
    let halves: Vec<&str> = ip.split("::").collect();
    if halves.len() > 2 {
        return None;
    }
    let parse = |part: &str| -> Option<Vec<u16>> {
        if part.is_empty() {
            return Some(Vec::new());
        }
        let groups: Vec<&str> = part.split(':').collect();
        let mut words = Vec::new();
        for (at, group) in groups.iter().enumerate() {
            if at == groups.len() - 1 && group.contains('.') {
                let [a, b, c, d] = dotted(group)?;
                words.push(u16::from_be_bytes([a, b]));
                words.push(u16::from_be_bytes([c, d]));
            } else {
                if group.is_empty() || group.len() > 4 || !group.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                    return None;
                }
                words.push(u16::from_str_radix(group, 16).ok()?);
            }
        }
        Some(words)
    };
    let head = parse(halves[0])?;
    let tail = if halves.len() == 2 { parse(halves[1])? } else { Vec::new() };
    let words: Vec<u16> = if halves.len() == 1 {
        if head.len() != 8 {
            return None;
        }
        head
    } else {
        if head.len() + tail.len() > 7 {
            return None;
        }
        let zeros = 8 - head.len() - tail.len();
        head.into_iter().chain(std::iter::repeat_n(0, zeros)).chain(tail).collect()
    };
    words.try_into().ok()
}

/// `isLoopbackIP` : 127.0.0.0/8 and ::1.
#[must_use]
pub fn is_loopback_ip(value: &str) -> bool {
    if let Some(bytes) = ipv4_bytes(value) {
        return bytes[0] == 127;
    }
    ipv6_words(value).is_some_and(|words| words[..7].iter().all(|word| *word == 0) && words[7] == 1)
}

/// `isPrivateIP` : addresses which can not come from the public internet : loopback, private (RFC 1918), shared
/// (RFC 6598), link local, benchmarking and unique local IPv6.
#[must_use]
pub fn is_private_ip(value: &str) -> bool {
    if let Some([a, b, _, _]) = ipv4_bytes(value) {
        return a == 0
            || a == 10
            || a == 127
            || (a == 100 && (b & 0xc0) == 64)
            || (a == 169 && b == 254)
            || (a == 172 && (b & 0xf0) == 16)
            || (a == 192 && b == 168)
            || (a == 198 && (b & 0xfe) == 18);
    }
    let Some(words) = ipv6_words(value) else { return false };
    if words[..7].iter().all(|word| *word == 0) && (words[7] == 0 || words[7] == 1) {
        return true;
    }
    (words[0] & 0xfe00) == 0xfc00 || (words[0] & 0xffc0) == 0xfe80
}

/// `forwardedIPs` : every client address the forwarding headers carry (what is no IP address is left out).
#[must_use]
pub fn forwarded_ips(headers: &Document) -> Vec<String> {
    let mut ips = Vec::new();
    for name in FORWARDING_HEADERS {
        let value = match headers.get(name) {
            None | Some(Bson::Null | Bson::Undefined) => continue,
            Some(Bson::Array(values)) => values.iter().map(to_text).collect::<Vec<_>>().join(","),
            Some(value) => to_text(value),
        };
        if value.is_empty() {
            continue;
        }
        for entry in value.split(',') {
            if name == "forwarded" {
                // `Forwarded: for=192.0.2.60;proto=http, for="[2001:db8::17]:4711"`
                for pair in entry.split(';') {
                    let Some(at) = pair.find('=') else { continue };
                    if trim(&pair[..at]).to_lowercase() != "for" {
                        continue;
                    }
                    let ip = normalize_ip(&pair[at + 1..]);
                    if ipv4_bytes(&ip).is_some() || ipv6_words(&ip).is_some() {
                        ips.push(ip);
                    }
                }
            } else {
                let ip = normalize_ip(entry);
                if ipv4_bytes(&ip).is_some() || ipv6_words(&ip).is_some() {
                    ips.push(ip);
                }
            }
        }
    }
    ips
}

/// `isPrivateRequest` : a request of a private network, its socket and every address it was forwarded for.
#[must_use]
pub fn is_private_request(remote: &str, headers: &Document) -> bool {
    !remote.is_empty() && is_private_ip(remote) && forwarded_ips(headers).iter().all(|ip| is_private_ip(ip))
}

/// `isLoopbackRequest` : a request of this computer itself, not relayed by a proxy.
#[must_use]
pub fn is_loopback_request(remote: &str, headers: &Document) -> bool {
    !remote.is_empty() && is_loopback_ip(remote) && FORWARDING_HEADERS.iter().all(|name| !headers.contains_key(*name))
}

// ── the answers ──

fn error(code: i32, message: impl Into<String>) -> Document {
    doc! { "code": code, "message": message.into() }
}

fn bad_request(message: impl Into<String>) -> Vec<Document> {
    vec![error(400, message)]
}

/// `toErrors` : what a step threw as the errors of the answer.
fn errors_of(thrown: Thrown) -> Vec<Document> {
    match thrown {
        Thrown::Errors(errors) if !errors.is_empty() => errors,
        Thrown::Exception(exception) if !exception.message.is_empty() => vec![error(500, exception.message)],
        _ => vec![error(500, "Unknown error occurred.")],
    }
}

/// `parseInt` of the code of an error : its leading number, `None` when it has none.
fn status_of(code: &Bson) -> Option<i64> {
    let text = to_text(code);
    let text = trim(&text);
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
    digits[..end].parse::<i64>().ok().map(|number| sign * number)
}

fn json_answer(status: u16, envelope: &Document) -> Handled {
    Handled::Answer(Answer {
        status,
        headers: vec![("content-type", "application/json; charset=utf-8".to_owned())],
        more: Vec::new(),
        body: am_value::json::document_to_string(envelope).into_bytes(),
        kept_as: None,
    })
}

/// `sendError` : `getErrorObject`, with the status of its first error.
fn failure(errors: Vec<Document>) -> Handled {
    let code = errors
        .first()
        .and_then(|first| first.get("code"))
        .map(|code| status_of(code).unwrap_or(500))
        .filter(|code| *code != 0)
        .unwrap_or(500);
    let status = u16::try_from(code).ok().filter(|status| (100..=999).contains(status)).unwrap_or(500);
    json_answer(
        status,
        &doc! { "success": false, "statusCode": code, "data": Bson::Null, "errors": errors, "stackTraceErrors": [] },
    )
}

/// `getSuccessObject(data)`
fn success(data: Bson) -> Handled {
    let data = if matches!(data, Bson::Undefined) { Bson::Null } else { data };
    json_answer(200, &doc! { "success": true, "statusCode": 200, "data": data })
}

/// What went wrong : the errors to answer, or what this server does not do.
enum Failed {
    Errors(Vec<Document>),
    NotDone(&'static str),
}

impl From<Thrown> for Failed {
    fn from(thrown: Thrown) -> Self {
        match thrown {
            Thrown::NotDone(what) => Self::NotDone(what),
            thrown => Self::Errors(errors_of(thrown)),
        }
    }
}

impl From<Vec<Document>> for Failed {
    fn from(errors: Vec<Document>) -> Self {
        Self::Errors(errors)
    }
}

type Done<T> = Result<T, Failed>;

/// Whether Launchpad started this server : it has the token of this API. API Maker Cloud hands its servers one too, and
/// they have its record : their people have no Launchpad.
#[must_use]
pub fn started_by_launchpad(app: &App) -> bool {
    app.settings.env.get(TOKEN_ENV).is_some_and(|token| token.encode_utf16().count() >= MIN_TOKEN_LENGTH)
        && crate::self_update::installed_by(&app.settings) != crate::self_update::InstalledBy::Cloud
}

/// `authorize` : the API is on, the request comes from this computer, and it carries the token.
fn refusal(app: &App, request: &ApiRequest) -> Option<Document> {
    let expected = app.settings.env.get(TOKEN_ENV).map(String::as_str).unwrap_or_default();
    if expected.encode_utf16().count() < MIN_TOKEN_LENGTH {
        return Some(error(403, "The local run API is disabled. Launchpad enables it when it starts the server."));
    }
    if !is_loopback_request(&request.remote_ip, &request.headers) {
        return Some(error(403, "The local run API only answers requests of this computer."));
    }
    let provided = request.headers.get(TOKEN_HEADER).and_then(Bson::as_str).unwrap_or_default();
    if !same_token(provided, expected) {
        return Some(error(401, "Invalid local run token."));
    }
    None
}

/// The answer of a request the API refuses before anything else (`onRequest` : before its body is read).
#[must_use]
pub fn refused(app: &App, request: &ApiRequest) -> Option<Handled> {
    refusal(app, request).map(|refused| failure(vec![refused]))
}

/// `isValidToken` : the two tokens compared in constant time, through their hashes.
fn same_token(provided: &str, expected: &str) -> bool {
    if provided.is_empty() {
        return false;
    }
    let left = Sha256::digest(provided.as_bytes());
    let right = Sha256::digest(expected.as_bytes());
    subtle::ConstantTimeEq::ct_eq(left.as_slice(), right.as_slice()).into()
}

/// Answers a request of the API.
#[am_boxed::boxed]
pub async fn handle(app: &Arc<App>, request: ApiRequest, route: Route) -> Handled {
    if let Some(refused) = refusal(app, &request) {
        return failure(vec![refused]);
    }
    let query =
        |key: &str| request.query.as_document().and_then(|query| query.get(key)).cloned().unwrap_or(Bson::Undefined);
    let done = match route {
        Route::Info => info(app).await,
        Route::Instances => instances(app, &query("apiPath")).await,
        Route::SaveInstance => save_instance(app, &request.body).await,
        Route::DeleteInstance => {
            delete_instance(app, &request.params.get("name").cloned().unwrap_or(Bson::Undefined), &query("apiPath"))
                .await
        }
        Route::Git => git_settings(app, &query("apiPath")).await.map(Bson::Document),
        Route::SaveGit => save_git(app, &request.body).await,
        Route::DetachGit => detach_git(app, &query("apiPath")).await,
        Route::Branches => branches_of(app, &request.body).await,
        Route::Commit => commit_all(app, &request.body).await,
        Route::SyncToken => sync_token(app, &query("apiPath")).await,
        Route::MakeSyncToken => make_sync_token(app, &request.body).await,
        Route::LocalClient => local_client_files(app, &query("apiPath"), wants_guides(&query("guides"))).await,
    };
    match done {
        Ok(data) => success(data),
        Err(Failed::Errors(errors)) => failure(errors),
        Err(Failed::NotDone(what)) => Handled::NotDone(what),
    }
}

// ── the administrators ──

/// The documents of a collection, by a filter, with only some fields, in an order (`MR.findFromDB`).
async fn find(
    app: &App,
    name: &str,
    filter: Document,
    select: Document,
    sort: Document,
) -> Result<Vec<Document>, Thrown> {
    let found = app
        .meta
        .database()
        .collection::<Document>(name)
        .find(filter)
        .projection(select)
        .sort(sort)
        .await
        .map_err(crate::engine::mongo::exception)?;
    found.try_collect().await.map_err(crate::engine::mongo::exception)
}

async fn find_one(app: &App, name: &str, filter: Document) -> Result<Option<Document>, Thrown> {
    app.meta.database().collection::<Document>(name).find_one(filter).await.map_err(crate::engine::mongo::exception)
}

/// `getAdmins` : the active administrators, the oldest first.
async fn admins(app: &App) -> Result<Vec<Document>, Thrown> {
    find(
        app,
        collection::USERS,
        doc! { "userType": "ADMIN", "active": true },
        doc! { "apiPath": 1, "name": 1, "email": 1, "createdAt": 1 },
        doc! { "createdAt": 1, "_id": 1 },
    )
    .await
}

/// `getAdmin` : the administrator of a path, the first one when the path is empty (waited for a while when there
/// is none yet).
async fn admin_of(app: &App, api_path: &Bson) -> Done<Document> {
    let api_path = match api_path {
        Bson::String(api_path) => api_path.clone(),
        Bson::Null | Bson::Undefined => String::new(),
        _ => return Err(bad_request("'apiPath' must be a string.").into()),
    };
    if !api_path.is_empty() {
        let found = find_one(
            app,
            collection::USERS,
            doc! { "apiPath": api_path.as_str(), "userType": "ADMIN", "active": true },
        )
        .await?;
        return found
            .ok_or_else(|| vec![error(404, format!("No active admin user has the API path '{api_path}'."))].into());
    }
    let deadline = Instant::now() + ADMIN_WAIT;
    loop {
        if let Some(first) = admins(app).await?.into_iter().next() {
            // The whole row, as `findFromDB` of the first one gives it to the callers which read more of it.
            let id = first.get("_id").cloned().unwrap_or(Bson::Null);
            return Ok(find_one(app, collection::USERS, doc! { "_id": id }).await?.unwrap_or(first));
        }
        if Instant::now() >= deadline {
            return Err(bad_request("There is no admin user yet. Please create one in the admin panel first.").into());
        }
        tokio::time::sleep(POLL).await;
    }
}

fn id_of(row: &Document) -> Bson {
    row.get("_id").cloned().unwrap_or(Bson::Null)
}

fn id_text(row: &Document) -> String {
    row.get("_id").map(|id| to_text(&crate::git::write::lean(id.clone()))).unwrap_or_default()
}

fn api_path_of(row: &Document) -> String {
    row.get("apiPath").map_or_else(|| "undefined".to_owned(), to_text)
}

/// `getInfo`
async fn info(app: &App) -> Done<Bson> {
    let admins = admins(app).await?;
    let list: Vec<Bson> = admins
        .iter()
        .map(|admin| {
            let mut out = Document::new();
            out.insert("apiPath", admin.get("apiPath").cloned().unwrap_or(Bson::Undefined));
            out.insert(
                "name",
                admin
                    .get("name")
                    .filter(|name| is_truthy(name))
                    .cloned()
                    .unwrap_or_else(|| Bson::String(String::new())),
            );
            out.insert(
                "email",
                admin
                    .get("email")
                    .filter(|email| is_truthy(email))
                    .cloned()
                    .unwrap_or_else(|| Bson::String(String::new())),
            );
            Bson::Document(out)
        })
        .collect();
    Ok(Bson::Document(doc! {
        "version": app.settings.am.version.as_str(),
        "admins": list,
        "features": FEATURES.to_vec(),
    }))
}

// ── instances ──

fn secret_path(name: &str, key: &str) -> String {
    format!("{SECRET_ROOT}.{name}.{key}")
}

/// `isManagedInstance` : an instance the app made reads its connection string from the block of the secret.
fn is_managed(instance: &Document) -> bool {
    let Some(name) = instance.get("name").filter(|name| is_truthy(name)) else { return false };
    matches!(instance.get("connectionString"), Some(Bson::String(text)) if *text == secret_path(&to_text(name), "connectionString"))
}

/// `listInstances`
async fn instances(app: &App, api_path: &Bson) -> Done<Bson> {
    let admin = admin_of(app, api_path).await?;
    let rows = find(
        app,
        collection::INSTANCES,
        doc! { "user": id_of(&admin), "active": true },
        doc! { "name": 1, "type": 1, "connectionString": 1 },
        doc! { "name": 1 },
    )
    .await?;
    Ok(Bson::Array(
        rows.iter()
            .map(|row| {
                let mut out = Document::new();
                for key in ["name", "type", "connectionString"] {
                    out.insert(key, row.get(key).cloned().unwrap_or(Bson::Undefined));
                }
                out.insert("managed", is_managed(row));
                Bson::Document(out)
            })
            .collect(),
    ))
}

/// What an upsert asks for (`ILocalRunInstanceRequest`).
struct InstanceRequest {
    api_path: String,
    name: String,
    kind: String,
    connection_string: String,
    /// The number the app asks for, when it says one.
    max_pool_connections: Option<i64>,
    test: bool,
}

impl InstanceRequest {
    /// The number of connections a new instance gets : the one the app asks for, else the usual one of its type.
    fn connections(&self) -> i64 {
        // The pool of MongoDB is no matter of this number.
        self.max_pool_connections.unwrap_or(if self.kind == "MONGO_DB" { 10_000 } else { 20 })
    }
}

/// A text of a body : nothing is an empty text, anything else which is no text is refused.
fn text_of(body: &Document, key: &str) -> Result<String, Vec<Document>> {
    match body.get(key) {
        None | Some(Bson::Null | Bson::Undefined) => Ok(String::new()),
        Some(Bson::String(text)) => {
            if text.encode_utf16().count() > MAX_VALUE_LENGTH {
                return Err(bad_request(format!("'{key}' must not be longer than {MAX_VALUE_LENGTH} characters.")));
            }
            Ok(text.clone())
        }
        Some(_) => Err(bad_request(format!("'{key}' must be a string."))),
    }
}

/// `namePattern` : `^[A-Za-z][A-Za-z0-9_]{1,62}$`
fn is_instance_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    (2..=63).contains(&bytes.len())
        && bytes[0].is_ascii_alphabetic()
        && bytes[1..].iter().all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
}

/// `validateInstanceRequest`
fn instance_request(body: &Bson) -> Result<InstanceRequest, Vec<Document>> {
    let Bson::Document(body) = body else { return Err(bad_request("Please send the instance as a JSON object.")) };
    let name = trim(&text_of(body, "name")?).to_owned();
    if !is_instance_name(&name) {
        return Err(bad_request(
            "'name' must start with a letter and contain only letters, digits and '_' (2 to 63 characters).",
        ));
    }
    let kind = trim(&text_of(body, "type")?).to_owned();
    if !SUPPORTED_TYPES.contains(&kind.as_str()) {
        return Err(bad_request(format!("'type' must be one of {}.", SUPPORTED_TYPES.join(", "))));
    }
    let connection_string = trim(&text_of(body, "connectionString")?).to_owned();
    if connection_string.is_empty() {
        return Err(bad_request("Please provide 'connectionString'."));
    }
    let mut request = InstanceRequest {
        api_path: trim(&text_of(body, "apiPath")?).to_owned(),
        max_pool_connections: None,
        name,
        kind,
        connection_string,
        test: !matches!(body.get("test"), Some(Bson::Boolean(false))),
    };
    if let Some(max) = body.get("maxPoolConnections").filter(|max| !matches!(max, Bson::Null | Bson::Undefined)) {
        let whole = am_value::js::value::as_number(max)
            .filter(|_| !matches!(max, Bson::String(_) | Bson::Boolean(_)))
            .filter(|number| number.fract() == 0.0);
        match whole {
            #[expect(clippy::cast_possible_truncation, reason = "a whole number from 10 to 100000")]
            Some(number) if (10.0..=100_000.0).contains(&number) => request.max_pool_connections = Some(number as i64),
            _ => return Err(bad_request("'maxPoolConnections' must be a whole number from 10 to 100000.")),
        }
    }
    Ok(request)
}

/// `buildInstance`
fn instance_of(request: &InstanceRequest, user_id: &str) -> Document {
    doc! {
        "name": request.name.as_str(),
        "type": request.kind.as_str(),
        "connectionString": secret_path(&request.name, "connectionString"),
        "connectionStringSandbox": "",
        "username": "",
        "password": "",
        "privilege": "",
        "maxPoolConnections": request.connections(),
        "user": user_id,
        "active": true,
    }
}

/// `secretValues` : what goes into the block of the secret for the database.
fn secret_values(request: &InstanceRequest) -> Document {
    doc! { "connectionString": request.connection_string.as_str() }
}

/// What an update saves of an instance which is there, `whole` being what a new one gets : how its database is reached.
/// What a person set in the admin panel stays. The number of connections and the connection string of the sandboxes are
/// for a type of database : another type (not `same_type`) gets new ones.
fn changes_of(mut whole: Document, same_type: bool) -> Document {
    whole.remove("active");
    if same_type {
        whole.remove("connectionStringSandbox");
        whole.remove("maxPoolConnections");
    }
    whole
}

/// The number of connections an update brings, `None` when the one of the instance stays (`before` : what the block of
/// the secret held of the database). The apps say a number with every request, the one with a new password too : only
/// another one than the last time is meant, or it would undo what a person set. The last one is not known of an
/// instance an older server made : its number stays.
fn new_connections(request: &InstanceRequest, before: &Document) -> Option<i64> {
    let asked = request.max_pool_connections?;
    before.get("askedMaxPoolConnections").is_some_and(|last| to_text(last) != asked.to_string()).then_some(asked)
}

/// What the block of the secret holds of the database from now on (`before` : until now, nothing for a new one) : how
/// it is reached, and the number of connections the app asked for last (the usual one for a new database, when it said
/// none). What else is there stays : the Database Installer keeps the password of its demo customers next to them.
fn entry_after(request: &InstanceRequest, before: Document) -> Document {
    let says_a_number = before.is_empty() || request.max_pool_connections.is_some();
    let mut entry = before;
    entry.extend(secret_values(request));
    if says_a_number {
        entry.insert("askedMaxPoolConnections", request.connections());
    }
    entry
}

/// `assertSuccess` : the errors of an answer of the panel, or `message` when it has none.
pub(crate) fn succeeded(answer: &Document, message: &str) -> Result<(), Vec<Document>> {
    if answer.get("success").is_some_and(is_truthy) {
        return Ok(());
    }
    let errors: Vec<Document> = answer
        .get_array("errors")
        .map(|errors| errors.iter().filter_map(|error| error.as_document().cloned()).collect())
        .unwrap_or_default();
    Err(if errors.is_empty() { vec![error(500, message)] } else { errors })
}

/// A save of the panel, as API Maker makes it itself (`MongooseModelUtils.post / put / delete` of `EBackendType.AM`).
pub(crate) async fn panel_call(
    app: &Arc<App>,
    model: Model,
    operation: Operation,
    id: Option<String>,
    body: Bson,
) -> Document {
    let mut call = Call::new(model, operation);
    call.id = id;
    call.body = body;
    generic::run(app, &mut call).await
}

/// An instance which is there changed, as the admin panel changes it.
async fn change_instance(app: &Arc<App>, instance: &Document, changes: Document) -> Done<()> {
    let id = Some(id_text(instance));
    let answer = panel_call(app, Model::Instances, Operation::Change, id, Bson::Document(changes)).await;
    let name = instance.get_str("name").unwrap_or_default();
    succeeded(&answer, &format!("Unable to update the instance '{name}'."))?;
    Ok(())
}

/// `upsertInstance` : the instance of a database made, or changed when the app made it before. A change is about how
/// the database is reached, and leaves the rest as a person set it ([`changes_of`], [`new_connections`]).
async fn save_instance(app: &Arc<App>, body: &Bson) -> Done<Bson> {
    let request = instance_request(body)?;
    let _turn = QUEUE.lock().await;
    let admin = admin_of(app, &Bson::String(request.api_path.clone())).await?;
    let user_id = id_text(&admin);
    let api_path = api_path_of(&admin);
    let existing =
        find_one(app, collection::INSTANCES, doc! { "name": request.name.as_str(), "user": id_of(&admin) }).await?;
    if existing.as_ref().is_some_and(|existing| !is_managed(existing)) {
        return Err(bad_request(format!(
            "The admin '{api_path}' already has an instance named '{}' which Launchpad did not create. Please give the database another name.",
            request.name
        ))
        .into());
    }
    let instance = instance_of(&request, &user_id);
    if request.test {
        test_connection(app, &instance, &secret_values(&request), &user_id).await?;
    }
    // Another type under the same name is another database : what the block held of the one before does not count.
    let same_type = existing.as_ref().is_some_and(|existing| existing.get("type") == instance.get("type"));
    let before = if same_type { entry_of(app, &admin, &request.name).await? } else { Document::new() };
    if let (Some(existing), Some(connections)) = (&existing, new_connections(&request, &before)) {
        // Before the block says it : when a save after this one fails, the same request asks for it again.
        change_instance(app, existing, doc! { "maxPoolConnections": connections }).await?;
    }
    let name = request.name.clone();
    let entry = entry_after(&request, before);
    update_secret_databases(
        app,
        &admin,
        |databases| {
            databases.insert(name.as_str(), entry.clone());
        },
        true,
    )
    .await?;
    match &existing {
        Some(existing) => change_instance(app, existing, changes_of(instance, same_type)).await?,
        None => {
            let answer = panel_call(app, Model::Instances, Operation::Create, None, Bson::Document(instance)).await;
            succeeded(&answer, &format!("Unable to create the instance '{}'.", request.name))?;
        }
    }
    tracing::info!(
        "🔗 [LOCAL RUN] Instance '{}' {} for admin '{api_path}'.",
        request.name,
        if existing.is_some() { "updated" } else { "created" }
    );
    Ok(Bson::Document(doc! {
        "name": request.name.as_str(),
        "apiPath": admin.get("apiPath").cloned().unwrap_or(Bson::Undefined),
        "secretPath": secret_path(&request.name, "connectionString"),
        "created": existing.is_none(),
        "tested": request.test,
    }))
}

/// `deleteInstance` : an instance the app made removed, and its credentials from the secret. `false` when there was
/// no instance.
async fn delete_instance(app: &Arc<App>, name: &Bson, api_path: &Bson) -> Done<Bson> {
    let Some(name) = name.as_str().filter(|name| is_instance_name(name)) else {
        return Err(bad_request("Invalid instance name.").into());
    };
    let _turn = QUEUE.lock().await;
    let admin = admin_of(app, api_path).await?;
    let existing = find_one(app, collection::INSTANCES, doc! { "name": name, "user": id_of(&admin) }).await?;
    if existing.as_ref().is_some_and(|existing| !is_managed(existing)) {
        return Err(bad_request(format!(
            "Launchpad did not create the instance '{name}', please remove it from the admin panel."
        ))
        .into());
    }
    if let Some(existing) = &existing {
        let answer =
            panel_call(app, Model::Instances, Operation::Remove, Some(id_text(existing)), Bson::Undefined).await;
        succeeded(&answer, &format!("Unable to remove the instance '{name}'."))?;
        tracing::info!("🔗 [LOCAL RUN] Instance '{name}' removed from admin '{}'.", api_path_of(&admin));
    }
    update_secret_databases(
        app,
        &admin,
        |databases| {
            databases.remove(name);
        },
        false,
    )
    .await?;
    Ok(Bson::Boolean(existing.is_some()))
}

/// `testConnection` : the database reached as "Test instance" of the panel reaches it, with the values which are not
/// saved yet.
/// Whether a database answers with the values of an instance which is not saved yet ("Test instance" of the panel) :
/// what failed, in words.
pub(crate) async fn try_instance(
    app: &Arc<App>,
    instance: &Document,
    values: &Document,
    user_id: &str,
) -> Result<(), String> {
    test_connection(app, instance, values, user_id).await.map_err(|failed| match failed {
        Failed::Errors(errors) => {
            errors.iter().filter_map(|error| error.get("message").map(to_text)).collect::<Vec<_>>().join(" ")
        }
        Failed::NotDone(what) => what.to_owned(),
    })
}

async fn test_connection(app: &Arc<App>, instance: &Document, values: &Document, user_id: &str) -> Done<()> {
    let name = instance.get_str("name").unwrap_or_default().to_owned();
    let mut tried = instance.clone();
    // An instance being tried carries what it connects with (`connectionStringForTesting`).
    tried.insert("connectionStringForTesting", values.get_str("connectionString").unwrap_or_default());
    for key in ["username", "password"] {
        tried.insert(key, values.get_str(key).unwrap_or_default());
    }
    let Some(engine) = app.engines.of_instance(&tried).cloned() else { return Ok(()) };
    let user = Arc::new(ObjectId::parse_str(user_id).map_or_else(|_| Document::new(), |id| doc! { "_id": id }));
    let common = crate::instance::context::of_account(app, user).await?;
    let names = crate::system::tables::Named { instance: name.clone(), database: String::new(), table: String::new() };
    let kind = crate::consts::InstanceApi { kind: crate::consts::InstanceApiKind::GetAll, schema: false };
    let am = crate::system::tables::request_of_table(&common, names, Arc::new(tried), Arc::clone(&engine), kind, None);
    match engine.try_connection(app, &am).await {
        Ok(()) => Ok(()),
        Err(Thrown::NotDone(what)) => Err(Failed::NotDone(what)),
        Err(thrown) => {
            let reason = match &thrown {
                Thrown::Exception(exception) => exception.message.clone(),
                Thrown::Errors(errors) => {
                    errors.first().and_then(|first| first.get("message")).map(to_text).unwrap_or_default()
                }
                Thrown::NotDone(_) => String::new(),
            };
            let reason = if reason.is_empty() { "connection failed".to_owned() } else { reason };
            Err(bad_request(format!("Unable to connect to the database '{name}' : {reason}")).into())
        }
    }
}

// ── the block of the default secret ──

/// The default secret of an administrator (`findDefaultSecret`).
async fn default_secret(app: &App, admin: &Document) -> Result<Option<Document>, Thrown> {
    find_one(app, collection::SECRETS, doc! { "user": id_of(admin), "isDefault": true, "active": true }).await
}

/// The code of a secret as its person wrote it, empty when it can not be read.
fn code_of(app: &App, secret: &Document) -> String {
    let stored = secret.get("keysCode").filter(|code| is_truthy(code)).map(to_text).unwrap_or_default();
    am_crypto::fixed_iv::decrypt(&stored, &app.settings.am.pass_db_encrypt_decrypt).unwrap_or_default()
}

/// What the block of Launchpad holds of a database, nothing when it does not have it. Nothing too when the block can
/// not be read : its save says what is wrong.
async fn entry_of(app: &App, admin: &Document, name: &str) -> Result<Document, Thrown> {
    let Some(secret) = default_secret(app, admin).await? else { return Ok(Document::new()) };
    let databases = read_block_in(&LAUNCHPAD_BLOCK, &code_of(app, &secret)).unwrap_or_default();
    Ok(databases.get_document(name).cloned().unwrap_or_default())
}

/// A block of the default secret which a part of API Maker manages : the lines between its marks hold a JSON of the
/// databases it made, and the code of the block puts them under `root` of the secret (`localRun.<name>.connectionString`
/// for Launchpad). The instances name those keys like any other key of the secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Block {
    /// The line which opens the block.
    pub(crate) start: &'static str,
    /// The line which closes it.
    pub(crate) end: &'static str,
    /// The variable of its JSON.
    pub(crate) variable: &'static str,
    /// The key of the secret its databases go under.
    pub(crate) root: &'static str,
    /// Who manages it, in the messages : `Launchpad`.
    pub(crate) who: &'static str,
    /// The comment of its second line.
    pub(crate) comment: &'static str,
}

/// The block of Launchpad.
pub(crate) const LAUNCHPAD_BLOCK: Block = Block {
    start: BLOCK_START,
    end: BLOCK_END,
    variable: BLOCK_VARIABLE,
    root: SECRET_ROOT,
    who: "Launchpad",
    comment: "// Databases started by \"Launchpad\". The app manages this block, changes made in it are overwritten.",
};

impl Block {
    /// The key of the secret which holds `key` (`connectionString`) of the database `name`.
    pub(crate) fn path(&self, name: &str, key: &str) -> String {
        format!("{}.{name}.{key}", self.root)
    }
}

/// `updateSecretDatabases` : the databases of the block of the default secret changed and saved through the API
/// of the secrets, which runs the code again. A default secret which is not there yet is waited for, and made only
/// when API Maker did not make it in time.
async fn update_secret_databases(
    app: &Arc<App>,
    admin: &Document,
    change: impl Fn(&mut Document) + Send + Sync,
    create_if_missing: bool,
) -> Done<()> {
    update_block(app, &LAUNCHPAD_BLOCK, admin, change, create_if_missing).await.map_err(Failed::from_errors)
}

/// The turn of the changes of the default secrets : upserts and deletes read, change and write back the default secret,
/// one at a time. The caller of [`update_block`] holds it, across what it checks before (an instance there already).
pub(crate) async fn queue_turn() -> tokio::sync::MutexGuard<'static, ()> {
    QUEUE.lock().await
}

/// [`update_secret_databases`] for any block : the errors of a failure in the shapes of the panel, or the work which
/// could not be done. The caller holds [`queue_turn`].
///
/// # Errors
///
/// The default secret could not be read or saved, or its block was edited by hand.
pub(crate) async fn update_block(
    app: &Arc<App>,
    block: &Block,
    admin: &Document,
    change: impl Fn(&mut Document) + Send + Sync,
    create_if_missing: bool,
) -> Result<(), BlockFailed> {
    let deadline = Instant::now() + DEFAULT_SECRET_WAIT;
    let mut told = false;
    loop {
        if let Some(secret) = default_secret(app, admin).await.map_err(BlockFailed::of)? {
            return save_secret_databases(app, block, admin, &secret, &change).await.map_err(BlockFailed::of);
        }
        if !create_if_missing {
            return Ok(());
        }
        if Instant::now() < deadline {
            if !told {
                tracing::info!(
                    "⏳ [{}] Waiting for the default secret of admin '{}' to be created.",
                    block.who,
                    api_path_of(admin)
                );
                told = true;
            }
            tokio::time::sleep(POLL).await;
            continue;
        }
        let answer = create_default_secret(app, block, admin, &change).await.map_err(BlockFailed::of)?;
        if answer.get("success").is_some_and(is_truthy) {
            return Ok(());
        }
        if default_secret(app, admin).await.map_err(BlockFailed::of)?.is_some() {
            continue;
        }
        succeeded(&answer, &format!("Unable to save the default secret of '{}'.", api_path_of(admin)))
            .map_err(BlockFailed::Errors)?;
    }
}

/// Why a block could not be changed : errors in the shapes of the panel, or work which could not be done.
#[derive(Debug)]
pub(crate) enum BlockFailed {
    /// The errors.
    Errors(Vec<Document>),
    /// The work which could not be done.
    NotDone(&'static str),
}

impl BlockFailed {
    fn of(failed: impl Into<Failed>) -> Self {
        match failed.into() {
            Failed::Errors(errors) => Self::Errors(errors),
            Failed::NotDone(what) => Self::NotDone(what),
        }
    }

    /// The failure in words.
    pub(crate) fn message(&self) -> String {
        match self {
            Self::Errors(errors) => {
                errors.iter().filter_map(|error| error.get("message").map(to_text)).collect::<Vec<_>>().join(" ")
            }
            Self::NotDone(what) => (*what).to_owned(),
        }
    }
}

impl Failed {
    fn from_errors(failed: BlockFailed) -> Self {
        match failed {
            BlockFailed::Errors(errors) => Self::Errors(errors),
            BlockFailed::NotDone(what) => Self::NotDone(what),
        }
    }
}

/// `encryptForTransfer` : the codes as the admin panel sends them.
pub(crate) fn for_transfer(app: &App, text: &str) -> Result<String, Thrown> {
    am_crypto::passphrase::encrypt(am_crypto::passphrase::Cipher::Aes, text, &app.settings.am.pass_communication)
        .map_err(|error| Thrown::exception(error.to_string()))
}

/// `saveSecretDatabases`
async fn save_secret_databases(
    app: &Arc<App>,
    block: &Block,
    admin: &Document,
    secret: &Document,
    change: &(impl Fn(&mut Document) + Sync),
) -> Done<()> {
    let code = code_of(app, secret);
    if code.is_empty() {
        return Err(vec![error(500, format!("Unable to read the default secret of '{}'.", api_path_of(admin)))].into());
    }
    let mut databases = read_block_in(block, &code)?;
    let before = am_value::json::document_to_string(&databases);
    change(&mut databases);
    if am_value::json::document_to_string(&databases) == before {
        return Ok(());
    }
    let user = secret.get("user").map(|id| to_text(&crate::git::write::lean(id.clone()))).unwrap_or_default();
    let body = doc! { "user": user, "keysCode": for_transfer(app, &write_block_in(block, &code, &databases)?)? };
    let answer = panel_call(app, Model::Secrets, Operation::Change, Some(id_text(secret)), Bson::Document(body)).await;
    succeeded(&answer, &format!("Unable to save the default secret of '{}'.", api_path_of(admin)))?;
    Ok(())
}

/// `createDefaultSecret` : the default content of a secret with the block.
async fn create_default_secret(
    app: &Arc<App>,
    block: &Block,
    admin: &Document,
    change: &(impl Fn(&mut Document) + Sync),
) -> Done<Document> {
    let mut databases = Document::new();
    change(&mut databases);
    let default = crate::sites::defaults::code_of("SECRET_JSON", None, &app.settings.am.default_creation.api_user_pass)
        .unwrap_or_default();
    let code = write_block_in(block, &default, &databases)?;
    let body =
        doc! { "user": id_text(admin), "name": "Default", "keysCode": for_transfer(app, &code)?, "isDefault": true };
    Ok(panel_call(app, Model::Secrets, Operation::Create, None, Bson::Document(body)).await)
}

fn broken_block(block: &Block) -> Vec<Document> {
    bad_request(format!(
        "The {} block of the default secret was edited and can not be read anymore. Please remove the lines from '{}' to '{}' from the default secret, then create the instances again.",
        block.who, block.start, block.end
    ))
}

/// `findManagedBlock` : where the block is in the code of a secret (its end line included), `None` without one.
fn find_block_in(block: &Block, code: &str) -> Result<Option<(usize, usize)>, Vec<Document>> {
    let Some(start) = code.find(block.start) else { return Ok(None) };
    let Some(end_marker) = code[start..].find(block.end).map(|at| start + at) else { return Err(broken_block(block)) };
    let mut end = end_marker + block.end.len();
    if code[end..].starts_with('\r') {
        end += 1;
    }
    if code[end..].starts_with('\n') {
        end += 1;
    }
    Ok(Some((start, end)))
}

/// `readManagedBlock` : the databases of the block of Launchpad.
#[cfg(test)]
fn read_block(code: &str) -> Result<Document, Vec<Document>> {
    read_block_in(&LAUNCHPAD_BLOCK, code)
}

/// The databases of a block.
pub(crate) fn read_block_in(block: &Block, code: &str) -> Result<Document, Vec<Document>> {
    let Some((start, end)) = find_block_in(block, code)? else { return Ok(Document::new()) };
    let text = &code[start..end];
    let prefix = format!("const {}: any = ", block.variable);
    // `/const __amLocalRunDatabases: any = ([\s\S]*?);\r?\n\(\(secret/`
    let mut json: Option<&str> = None;
    for (at, _) in text.match_indices(&prefix) {
        let rest = &text[at + prefix.len()..];
        let found = rest.match_indices(';').find(|(semi, _)| {
            let after = &rest[semi + 1..];
            after.starts_with("\n((secret") || after.starts_with("\r\n((secret")
        });
        if let Some((semi, _)) = found {
            json = Some(&rest[..semi]);
            break;
        }
    }
    let Some(json) = json else { return Err(broken_block(block)) };
    match am_value::json::parse(json) {
        Ok(Bson::Document(databases)) => Ok(databases),
        _ => Err(broken_block(block)),
    }
}

/// `writeManagedBlock` : the code with the block of Launchpad written again at its end, or without it when no
/// database is left.
#[cfg(test)]
fn write_block(code: &str, databases: &Document) -> Result<String, Vec<Document>> {
    write_block_in(&LAUNCHPAD_BLOCK, code, databases)
}

/// The code with a block written again at its end, or without it when no database is left.
pub(crate) fn write_block_in(block: &Block, code: &str, databases: &Document) -> Result<String, Vec<Document>> {
    let mut rest = code.to_owned();
    if let Some((start, end)) = find_block_in(block, &rest)? {
        rest = format!("{}{}", &rest[..start], &rest[end..]);
    }
    let rest = rest.trim_end_matches(am_value::js::value::is_space);
    if databases.is_empty() {
        return Ok(format!("{rest}\n"));
    }
    let json = am_value::json::to_string_pretty(&Bson::Document(databases.clone()), 4);
    let (variable, root) = (block.variable, block.root);
    Ok([
        rest.to_owned(),
        String::new(),
        block.start.to_owned(),
        block.comment.to_owned(),
        format!("const {variable}: any = {json};"),
        format!(
            "((secret: any) => {{ if (secret && typeof secret === 'object') secret.{root} = Object.assign({{}}, secret.{root}, {variable}); }})(module.exports);"
        ),
        block.end.to_owned(),
        String::new(),
    ]
    .join("\n"))
}

// ── git ──

/// `gitSettingsOf` : the repository of an administrator, its credentials hidden.
fn settings_of(app: &App, admin: &Document) -> Document {
    let url = match admin.get("gitUrlWithCredentials").filter(|url| is_truthy(url)) {
        Some(stored) => {
            am_crypto::fixed_iv::decrypt(&to_text(stored), &app.settings.am.pass_db_encrypt_decrypt).unwrap_or_default()
        }
        None => String::new(),
    };
    let text = |key: &str| admin.get(key).filter(|value| is_truthy(value)).cloned();
    let mut out = Document::new();
    out.insert("apiPath", admin.get("apiPath").cloned().unwrap_or(Bson::Undefined));
    out.insert("configured", !url.is_empty());
    out.insert("url", mask_git_url(&url));
    out.insert(
        "branch",
        if url.is_empty() {
            Bson::String(String::new())
        } else {
            text("gitBranch").unwrap_or_else(|| Bson::String(String::new()))
        },
    );
    out.insert(
        "commitUserEmail",
        text("gitCommitUserEmail").or_else(|| text("email")).unwrap_or_else(|| Bson::String(String::new())),
    );
    out
}

/// `maskGitUrl` : `https://user:token@github.com/org/repo.git` is `https://user:***@github.com/org/repo.git`.
#[must_use]
pub fn mask_git_url(url: &str) -> String {
    // `/^([a-z][a-z0-9+.-]*:\/\/[^/@]*?):([^@/]*)@/i`
    let Some(scheme_end) = url.find("://") else { return url.to_owned() };
    let scheme = &url[..scheme_end];
    let valid_scheme = scheme.chars().next().is_some_and(|first| first.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'));
    if !valid_scheme {
        return url.to_owned();
    }
    let after = scheme_end + 3;
    let Some(stop) = url[after..].find(['/', '@']).map(|at| after + at) else { return url.to_owned() };
    if !url[stop..].starts_with('@') {
        return url.to_owned();
    }
    let Some(colon) = url[after..stop].find(':').map(|at| after + at) else { return url.to_owned() };
    format!("{}:***{}", &url[..colon], &url[stop..])
}

/// `getGitSettings`
async fn git_settings(app: &App, api_path: &Bson) -> Done<Document> {
    let admin = admin_of(app, api_path).await?;
    Ok(settings_of(app, &admin))
}

/// What a request about a repository asks for (`ILocalRunGitRequest`).
struct GitRequest {
    api_path: String,
    url: String,
    branch: String,
    commit_user_email: String,
}

/// `gitBranchPattern` : a name of a branch git takes, without the forms which reach outside `refs/heads`.
fn is_branch_name(name: &str) -> bool {
    (1..=200).contains(&name.len())
        && !name.starts_with('-')
        && !name.contains("..")
        && !name.contains("//")
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'/' | b'-'))
}

/// `/^[^\s@]+@[^\s@]+$/`
fn is_email(text: &str) -> bool {
    let Some((name, host)) = text.split_once('@') else { return false };
    let fine = |part: &str| !part.is_empty() && !part.contains('@') && !part.chars().any(am_value::js::value::is_space);
    fine(name) && fine(host)
}

/// `validateGitRequest`
fn git_request(body: &Bson, needs_branch: bool) -> Result<GitRequest, Vec<Document>> {
    let Bson::Document(body) = body else { return Err(bad_request("Please send the git settings as a JSON object.")) };
    let text = |key: &str| text_of(body, key).map(|text| trim(&text).to_owned());
    let url = text("url")?;
    if url.is_empty() {
        return Err(bad_request(
            "Please provide 'url', the address of the git repository with its credentials (https://user:token@host/repo.git).",
        ));
    }
    let Ok(parsed) = url::Url::parse(&url) else { return Err(bad_request("'url' is not a valid URL.")) };
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err(bad_request(
            "'url' must start with http:// or https:// : git repositories are reached over HTTP, with the credentials in the URL.",
        ));
    }
    if url.chars().any(am_value::js::value::is_space) {
        return Err(bad_request("'url' must not contain spaces."));
    }
    let branch = text("branch")?;
    if needs_branch && branch.is_empty() {
        return Err(bad_request("Please provide 'branch'."));
    }
    if !branch.is_empty() && !is_branch_name(&branch) {
        return Err(bad_request("'branch' is not a valid branch name."));
    }
    let commit_user_email = text("commitUserEmail")?;
    if !commit_user_email.is_empty() && !is_email(&commit_user_email) {
        return Err(bad_request("'commitUserEmail' is not a valid email address."));
    }
    Ok(GitRequest { api_path: text("apiPath")?, url, branch, commit_user_email })
}

/// `listRemoteBranches` : the branches of a repository, from its refs (no clone).
async fn remote_branches(url: &str) -> Done<Vec<String>> {
    match am_git::remote::branches(&crate::git::clone::GitHttp, &am_git::Remote::of(url)).await {
        Ok(names) => Ok(names),
        Err(error) => Err(bad_request(format!("Unable to reach the git repository : {error}")).into()),
    }
}

/// `saveGitSettings` : a repository attached to an administrator, as the panel attaches it. The branch has to be
/// there : API Maker clones it before every commit.
async fn save_git(app: &Arc<App>, body: &Bson) -> Done<Bson> {
    let request = git_request(body, true)?;
    let _turn = QUEUE.lock().await;
    let admin = admin_of(app, &Bson::String(request.api_path.clone())).await?;
    let branches = remote_branches(&request.url).await?;
    if !branches.contains(&request.branch) {
        return Err(bad_request(if branches.is_empty() {
            format!(
                "The repository is empty : it needs a first commit on the branch '{}' before it can be attached.",
                request.branch
            )
        } else {
            format!(
                "The branch '{}' does not exist in the repository. Its branches : {}.",
                request.branch,
                branches.join(", ")
            )
        })
        .into());
    }
    let email = if request.commit_user_email.is_empty() {
        admin
            .get("gitCommitUserEmail")
            .filter(|value| is_truthy(value))
            .or_else(|| admin.get("email"))
            .cloned()
            .unwrap_or(Bson::Undefined)
    } else {
        Bson::String(request.commit_user_email.clone())
    };
    let mut changed =
        doc! { "gitUrlWithCredentials": for_transfer(app, &request.url)?, "gitBranch": request.branch.as_str() };
    changed.insert("gitCommitUserEmail", email);
    let answer = panel_call(app, Model::Users, Operation::Change, Some(id_text(&admin)), Bson::Document(changed)).await;
    succeeded(&answer, &format!("Unable to save the git settings of '{}'.", api_path_of(&admin)))?;
    tracing::info!(
        "🔗 [LOCAL RUN] Git repository {} (branch '{}') attached to admin '{}'.",
        mask_git_url(&request.url),
        request.branch,
        api_path_of(&admin)
    );
    let admin = admin_of(app, admin.get("apiPath").unwrap_or(&Bson::Undefined)).await?;
    Ok(Bson::Document(settings_of(app, &admin)))
}

/// `detachGit` : the repository of an administrator detached. Nothing is deleted from it.
async fn detach_git(app: &Arc<App>, api_path: &Bson) -> Done<Bson> {
    let _turn = QUEUE.lock().await;
    let admin = admin_of(app, api_path).await?;
    if admin.get("gitUrlWithCredentials").is_some_and(is_truthy) {
        let body = doc! { "gitUrlWithCredentials": "", "gitBranch": "" };
        let answer =
            panel_call(app, Model::Users, Operation::Change, Some(id_text(&admin)), Bson::Document(body)).await;
        succeeded(&answer, &format!("Unable to detach the git repository of '{}'.", api_path_of(&admin)))?;
        tracing::info!("🔗 [LOCAL RUN] Git repository detached from admin '{}'.", api_path_of(&admin));
    }
    let admin = admin_of(app, admin.get("apiPath").unwrap_or(&Bson::Undefined)).await?;
    Ok(Bson::Document(settings_of(app, &admin)))
}

/// `listBranchesOf` : the branches of a repository about to be attached.
async fn branches_of(_app: &App, body: &Bson) -> Done<Bson> {
    let request = git_request(body, false)?;
    let branches = remote_branches(&request.url).await?;
    Ok(Bson::Document(doc! { "url": mask_git_url(&request.url), "branches": branches }))
}

/// A value of a body which is an object, `undefined` for what has none (`body?.key`).
fn optional(body: &Bson, key: &str) -> Bson {
    body.as_document().and_then(|body| body.get(key)).cloned().unwrap_or(Bson::Undefined)
}

/// Whether a body is no object (`undefined` and `null` are none).
fn is_not_object(body: &Bson) -> bool {
    !matches!(body, Bson::Undefined | Bson::Null | Bson::Document(_))
}

/// `commitAll` : every item of the account committed and pushed, as "commit everything" of the panel does.
async fn commit_all(app: &Arc<App>, body: &Bson) -> Done<Bson> {
    if is_not_object(body) {
        return Err(bad_request("Please send the commit as a JSON object.").into());
    }
    let api_path = optional(body, "apiPath");
    let message = optional(body, "message");
    if !matches!(api_path, Bson::Undefined | Bson::Null | Bson::String(_)) {
        return Err(bad_request("'apiPath' must be a string.").into());
    }
    if !matches!(message, Bson::Undefined | Bson::Null | Bson::String(_)) {
        return Err(bad_request("'message' must be a string.").into());
    }
    let admin = admin_of(app, &Bson::String(api_path.as_str().unwrap_or_default().to_owned())).await?;
    if !admin.get("gitUrlWithCredentials").is_some_and(is_truthy) {
        return Err(
            bad_request(format!("No git repository is attached to the admin '{}'.", api_path_of(&admin))).into()
        );
    }
    // `(message || '').trim().slice(0, 500) || default`
    let written: Vec<u16> = trim(message.as_str().unwrap_or_default()).encode_utf16().take(500).collect();
    let written = String::from_utf16_lossy(&written);
    let message = if written.is_empty() { DEFAULT_COMMIT_MESSAGE.to_owned() } else { written };
    let result =
        crate::git::status::commit(app, &admin, &Bson::String(message), &Bson::Array(Vec::new()), &Bson::Undefined)
            .await?;
    if let Bson::Document(result) = &result
        && let Some(refused) = result.get("error").filter(|error| is_truthy(error))
    {
        return Err(bad_request(format!("The push to the repository was refused : {}", to_text(refused))).into());
    }
    let pushed = !matches!(&result, Bson::String(text) if text == "No changes found.");
    let branch = admin
        .get("gitBranch")
        .filter(|branch| is_truthy(branch))
        .cloned()
        .unwrap_or_else(|| Bson::String(String::new()));
    tracing::info!(
        "🔗 [LOCAL RUN] {} for admin '{}' (branch '{}').",
        if pushed { "Committed & pushed" } else { "Nothing to commit" },
        api_path_of(&admin),
        admin.get("gitBranch").map_or_else(|| "undefined".to_owned(), to_text)
    );
    Ok(Bson::Document(doc! {
        "apiPath": admin.get("apiPath").cloned().unwrap_or(Bson::Undefined),
        "branch": branch,
        "pushed": pushed,
        "message": if pushed { "Committed & pushed." } else { "No changes found." },
    }))
}

// ── the local client ──

/// The sync token of an administrator (`findSyncToken`).
async fn sync_token_row(app: &App, admin: &Document) -> Result<Option<Document>, Thrown> {
    find_one(app, Model::LocalClientSyncTokens.spec().collection, doc! { "user": id_of(admin), "active": true }).await
}

/// `decryptSyncToken` : the token as the local client uses it.
fn plain_token(app: &App, row: &Document) -> String {
    let stored = row.get("syncToken").map(to_text).unwrap_or_default();
    am_crypto::fixed_iv::decrypt(&stored, &app.settings.am.pass_db_encrypt_decrypt).unwrap_or_default()
}

/// `getSyncToken`
async fn sync_token(app: &App, api_path: &Bson) -> Done<Bson> {
    let admin = admin_of(app, api_path).await?;
    let row = sync_token_row(app, &admin).await?;
    Ok(Bson::Document(doc! {
        "apiPath": admin.get("apiPath").cloned().unwrap_or(Bson::Undefined),
        "exists": row.is_some(),
        "syncToken": row.as_ref().map(|row| plain_token(app, row)).unwrap_or_default(),
        "created": false,
    }))
}

/// `generateSyncToken` : four groups of ten letters and digits, as the panel makes it.
fn generated_token() -> String {
    let group = || {
        let mut text = String::with_capacity(10);
        while text.len() < 10 {
            let mut byte = [0_u8; 1];
            if getrandom::fill(&mut byte).is_err() {
                byte[0] = bson::oid::ObjectId::new().bytes()[11];
            }
            // Uniform : the bytes past the last whole round of the letters are drawn again.
            if usize::from(byte[0]) < 256 - 256 % SYNC_TOKEN_CHARS.len() {
                text.push(char::from(SYNC_TOKEN_CHARS[usize::from(byte[0]) % SYNC_TOKEN_CHARS.len()]));
            }
        }
        text
    };
    format!("{}-{}-{}-{}", group(), group(), group(), group())
}

/// `createSyncToken` : the sync token of an administrator, made when it has none, kept otherwise (`rotate` makes a
/// new one).
async fn make_sync_token(app: &Arc<App>, body: &Bson) -> Done<Bson> {
    if is_not_object(body) {
        return Err(bad_request("Please send the request as a JSON object.").into());
    }
    let api_path = optional(body, "apiPath");
    if !matches!(api_path, Bson::Undefined | Bson::Null | Bson::String(_)) {
        return Err(bad_request("'apiPath' must be a string.").into());
    }
    let rotate = matches!(optional(body, "rotate"), Bson::Boolean(true));
    let _turn = QUEUE.lock().await;
    let admin = admin_of(app, &Bson::String(api_path.as_str().unwrap_or_default().to_owned())).await?;
    let existing = sync_token_row(app, &admin).await?;
    if let Some(existing) = existing.as_ref().filter(|_| !rotate) {
        return Ok(Bson::Document(doc! {
            "apiPath": admin.get("apiPath").cloned().unwrap_or(Bson::Undefined),
            "exists": true,
            "syncToken": plain_token(app, existing),
            "created": false,
        }));
    }
    let token = generated_token();
    let row = doc! { "user": id_text(&admin), "syncToken": for_transfer(app, &token)?, "active": true };
    let answer = match &existing {
        Some(existing) => {
            panel_call(
                app,
                Model::LocalClientSyncTokens,
                Operation::Change,
                Some(id_text(existing)),
                Bson::Document(row),
            )
            .await
        }
        None => panel_call(app, Model::LocalClientSyncTokens, Operation::Create, None, Bson::Document(row)).await,
    };
    succeeded(&answer, &format!("Unable to save the sync token of '{}'.", api_path_of(&admin)))?;
    tracing::info!(
        "🔗 [LOCAL RUN] Sync token {} for admin '{}'.",
        if existing.is_some() { "rotated" } else { "created" },
        api_path_of(&admin)
    );
    Ok(Bson::Document(doc! {
        "apiPath": admin.get("apiPath").cloned().unwrap_or(Bson::Undefined),
        "exists": true,
        "syncToken": token,
        "created": true,
    }))
}

/// Whether a request for the files of the local client asks for the guides for AI agents too (`guides=true`).
fn wants_guides(value: &Bson) -> bool {
    matches!(value.as_str().map(str::trim), Some("true" | "1"))
}

/// The guides for AI agents of this version of the server, for a folder which is no clone of a repository (a "just a
/// folder" of Launchpad) : the block of `AGENTS.md` and every file of the skills in both folders of skills, by their
/// paths in the folder. Launchpad puts the block in its place in `AGENTS.md` (the rules of [`crate::git::agents_md`])
/// and writes the folders of the skills of the server. A repository gets them with its commits instead.
fn guides_for_a_folder() -> Document {
    let mut guides = Document::new();
    guides.insert(crate::git::kinds::SyncType::AgentsMd.name(), crate::git::agents_md::block());
    for (path, text) in crate::skills::for_a_folder() {
        guides.insert(path, text);
    }
    guides
}

/// `getLocalClientFiles` : the files a folder needs to run the local client, from this server so they match its
/// version : the local client itself, the `package.json` with the packages of the account, the sample config. With
/// `guides`, the guides for AI agents too ([`guides_for_a_folder`]), apart from the files : a Launchpad which does not
/// know them writes the files as before.
async fn local_client_files(app: &Arc<App>, api_path: &Bson, guides: bool) -> Done<Bson> {
    let admin = admin_of(app, api_path).await?;
    let local_client = crate::standalone::local_client(&app.settings.app_root).await?;
    let sample = crate::standalone::local_client_sample(&app.settings.app_root).await;
    let mut writer = crate::git::write::Writer {
        app,
        fs: crate::git::memfs::MemFs::new(),
        status: std::collections::HashMap::new(),
        user: crate::git::write::lean_document(admin.clone()),
        admin: crate::git::write::lean_document(admin.clone()),
        old_admin_user: None,
    };
    writer.fs.mkdir_all(crate::git::kinds::REPO);
    writer.write_package_json().await?;
    let package_json = writer
        .fs
        .read_text(&crate::git::memfs::join(&[
            crate::git::kinds::REPO,
            crate::git::kinds::SyncType::PackageJson.name(),
        ]))
        .unwrap_or_default();
    let mut files = Document::new();
    files.insert(crate::git::kinds::SyncType::LocalClient.name(), local_client);
    files.insert(crate::git::kinds::SyncType::PackageJson.name(), package_json);
    files.insert(crate::git::kinds::SyncType::LocalClientConfigSample.name(), sample);
    let mut answer = doc! {
        "apiPath": admin.get("apiPath").cloned().unwrap_or(Bson::Undefined),
        "version": app.settings.am.version.as_str(),
        "files": files,
    };
    if guides {
        answer.insert("guides", guides_for_a_folder());
    }
    Ok(Bson::Document(answer))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_asks_for_the_guides_for_ai_agents_with_the_files_of_the_local_client() {
        for (value, asked) in [
            (Bson::String("true".to_owned()), true),
            (Bson::String(" 1 ".to_owned()), true),
            (Bson::String("false".to_owned()), false),
            (Bson::String("yes".to_owned()), false),
            (Bson::Undefined, false),
            (Bson::Boolean(true), false),
        ] {
            assert_eq!(wants_guides(&value), asked, "{value:?}");
        }
        let guides = guides_for_a_folder();
        // The block of the map, as a commit puts it in AGENTS.md : Launchpad puts it in its place the same way.
        assert_eq!(guides.get_str("AGENTS.md").ok(), Some(crate::git::agents_md::block().as_str()));
        // Every file of every skill, in both folders, by its path in the folder : never out of it.
        assert_eq!(guides.len(), 1 + crate::skills::FILES.len() * 2);
        for (path, text) in crate::skills::FILES {
            for folder in [crate::skills::AGENTS_FOLDER, crate::skills::CLAUDE_FOLDER] {
                assert_eq!(guides.get_str(format!("{folder}/{path}")).ok(), Some(*text), "{folder}/{path}");
            }
        }
        for (path, _) in &guides {
            assert!(!path.starts_with('/') && !path.contains("..") && !path.contains('\\'), "{path}");
            assert!(path == "AGENTS.md" || crate::skills::is_in_a_skills_folder(path), "{path}");
        }
    }

    #[test]
    fn addresses_are_read_as_the_node_backend_reads_them() {
        assert_eq!(normalize_ip("\"[2001:DB8::1]:4711\""), "2001:db8::1");
        assert_eq!(normalize_ip("1.2.3.4:5678"), "1.2.3.4");
        assert_eq!(normalize_ip("fe80::1%en0"), "fe80::1");
        assert_eq!(ipv4_bytes("::ffff:127.0.0.1"), Some([127, 0, 0, 1]));
        assert_eq!(ipv4_bytes("0000:0000:0000:0000:0000:ffff:7f00:0001"), Some([127, 0, 0, 1]));
        assert_eq!(ipv4_bytes("256.1.1.1"), None);
        assert!(is_loopback_ip("::1") && is_loopback_ip("127.9.9.9") && !is_loopback_ip("10.0.0.1"));
        assert!(
            is_private_ip("100.64.0.1")
                && is_private_ip("172.31.0.1")
                && is_private_ip("fd00::1")
                && is_private_ip("fe80::1")
        );
        assert!(!is_private_ip("8.8.8.8") && !is_private_ip("172.32.0.1") && !is_private_ip("2001:db8::1"));
        let headers =
            doc! { "forwarded": "for=192.0.2.60;proto=http, for=\"[2001:db8::17]:4711\"", "x-real-ip": "nope" };
        assert_eq!(forwarded_ips(&headers), ["192.0.2.60", "2001:db8::17"]);
        assert!(!is_private_request("127.0.0.1", &headers));
        assert!(is_private_request("127.0.0.1", &doc! { "x-forwarded-for": "10.1.1.1, 192.168.0.2" }));
        assert!(!is_loopback_request("127.0.0.1", &doc! { "x-forwarded-for": "127.0.0.1" }));
        assert!(is_loopback_request("::ffff:127.0.0.1", &doc! {}));
    }

    #[test]
    fn git_addresses_are_masked() {
        assert_eq!(
            mask_git_url("https://user:token@github.com/org/repo.git"),
            "https://user:***@github.com/org/repo.git"
        );
        assert_eq!(mask_git_url("https://user@github.com/org/repo.git"), "https://user@github.com/org/repo.git");
        assert_eq!(mask_git_url("https://github.com/a:b@c"), "https://github.com/a:b@c");
        assert_eq!(mask_git_url("HTTP://u:p:q@h/x"), "HTTP://u:***@h/x");
        assert_eq!(mask_git_url(""), "");
    }

    #[test]
    fn the_block_of_the_secret_is_written_and_read_back() {
        let code = "module.exports = { a: 1 };\n";
        let databases = doc! { "pg": { "connectionString": "postgresql://x" } };
        let written = write_block(code, &databases).expect("written");
        assert!(written.starts_with("module.exports = { a: 1 };\n\n// <api-maker-local-run>\n"));
        assert!(written.ends_with("// </api-maker-local-run>\n"));
        assert_eq!(read_block(&written).expect("read"), databases);
        // Written again : one block, at the end.
        let again = write_block(&written, &doc! {}).expect("removed");
        assert_eq!(again, "module.exports = { a: 1 };\n");
        assert!(read_block("// <api-maker-local-run>\nnothing").is_err());
    }

    #[test]
    fn names_and_tokens_are_checked() {
        assert!(
            is_instance_name("ab")
                && is_instance_name("shop_pg2")
                && !is_instance_name("a")
                && !is_instance_name("1ab")
                && !is_instance_name("a-b")
        );
        assert!(
            is_branch_name("feature/x-1")
                && !is_branch_name("-x")
                && !is_branch_name("a..b")
                && !is_branch_name("a//b")
                && !is_branch_name("a b")
        );
        assert!(is_email("a@b") && !is_email("a@b@c") && !is_email("a b@c"));
        let token = generated_token();
        assert_eq!(token.len(), 43);
        assert!(
            token.split('-').all(|group| group.len() == 10 && group.bytes().all(|byte| byte.is_ascii_alphanumeric()))
        );
        assert!(same_token("abc", "abc") && !same_token("abd", "abc") && !same_token("", ""));
        assert_eq!(status_of(&Bson::Int32(404)), Some(404));
        assert_eq!(status_of(&Bson::String("401abc".to_owned())), Some(401));
        assert_eq!(status_of(&Bson::Boolean(true)), None);
    }

    #[test]
    fn a_number_of_connections_counts_when_it_is_another_one_than_the_last_time() {
        let request = |kind: &str, number: Bson| {
            let body = doc! { "name": "shop", "type": kind, "connectionString": "x://y", "maxPoolConnections": number };
            instance_request(&Bson::Document(body)).expect("a request")
        };
        let of_a_shop = |number: Bson| request("POSTGRE_SQL_DB", number);
        // A new one : the number of the app, else the usual one of the type.
        assert_eq!(of_a_shop(Bson::Int32(12)).connections(), 12);
        assert_eq!(of_a_shop(Bson::Null).connections(), 20);
        assert_eq!(request("MONGO_DB", Bson::Null).connections(), 10_000);
        let entry = entry_after(&of_a_shop(Bson::Int32(20)), Document::new());
        assert_eq!(entry, doc! { "connectionString": "x://y", "askedMaxPoolConnections": 20_i64 });

        // As the block gives it back.
        let block = write_block("", &doc! { "shop": entry }).expect("written");
        let before = read_block(&block).expect("read").get_document("shop").cloned().expect("the database");
        assert_eq!(new_connections(&of_a_shop(Bson::Int32(20)), &before), None);
        assert_eq!(new_connections(&of_a_shop(Bson::Int32(11)), &before), Some(11));
        assert_eq!(new_connections(&of_a_shop(Bson::Null), &before), None);
        // An older server did not write it down.
        let older = doc! { "connectionString": "x://y", "demoCustomerPassword": "demo" };
        assert_eq!(new_connections(&of_a_shop(Bson::Int32(11)), &older), None);
        // A request which says none leaves the last one, and what else is there.
        assert_eq!(entry_after(&of_a_shop(Bson::Null), before.clone()), before);
        assert_eq!(entry_after(&of_a_shop(Bson::Null), older.clone()), older);
    }

    /// An administrator with a default secret, on a server of its own. `None` without a Redis (`AM_TEST_REDIS`).
    async fn with_an_administrator(name: &str) -> Option<(Arc<App>, tempfile::TempDir)> {
        let (app, root) = crate::testing::installation(name).await?;
        let person = crate::testing::person(&app, "ADMIN", "owner@shop.io", "secret-1").await;
        let code = for_transfer(&app, "module.exports = { common: { word: 'mine' } };\n").expect("encrypted");
        let mut secret = doc! { "name": "Default", "isDefault": true, "active": true, "keysCode": code };
        secret.insert("user", person.get_str("_id").expect("an id"));
        let made = panel_call(&app, Model::Secrets, Operation::Create, None, Bson::Document(secret)).await;
        assert!(succeeded(&made, "").is_ok(), "{made}");
        Some((app, root))
    }

    /// Asks for the instance `shop` as Launchpad and API Maker Cloud do : each request says a number of connections.
    async fn ask(app: &Arc<App>, more: Document) -> Result<Document, Vec<Document>> {
        let mut body = doc! {
            "name": "shop", "type": "POSTGRE_SQL_DB", "connectionString": "postgresql://shop:first@db:5432",
            "maxPoolConnections": 20, "test": false,
        };
        body.extend(more);
        match save_instance(app, &Bson::Document(body)).await {
            Ok(Bson::Document(answer)) => Ok(answer),
            Ok(other) => panic!("{other}"),
            Err(Failed::Errors(errors)) => Err(errors),
            Err(Failed::NotDone(what)) => panic!("{what}"),
        }
    }

    /// The instance `shop` as it is kept, but for the time of its last change.
    async fn kept(app: &App) -> Document {
        let found = find_one(app, collection::INSTANCES, doc! { "name": "shop" }).await.expect("a read");
        let mut instance = found.expect("the instance");
        instance.remove("updatedAt");
        instance
    }

    /// The number of connections of an instance, and the instance without it.
    fn apart(mut instance: Document) -> (Option<f64>, Document) {
        let number = instance.remove("maxPoolConnections").as_ref().and_then(am_value::js::value::as_number);
        (number, instance)
    }

    /// What code of the account finds under `localRun.shop` of its default secret.
    async fn in_the_secret(app: &App) -> Document {
        let secret = find_one(app, collection::SECRETS, doc! { "isDefault": true }).await.expect("a read");
        let secret = Arc::new(secret.expect("the default secret"));
        let keys = app.keys_of_secret(&secret).expect("its keys");
        let keys = keys.as_ref().as_ref().expect("its keys");
        keys.get_document(SECRET_ROOT).and_then(|all| all.get_document("shop")).cloned().expect("the database")
    }

    /// What a person sets in the instance `shop`, saved as the admin panel saves it.
    async fn set(app: &Arc<App>, change: Document) {
        let id = Some(id_text(&kept(app).await));
        let saved = panel_call(app, Model::Instances, Operation::Change, id, Bson::Document(change)).await;
        assert!(succeeded(&saved, "").is_ok(), "{saved}");
    }

    #[tokio::test]
    async fn an_update_keeps_what_a_person_set_in_the_instance() {
        let Some((app, _root)) = with_an_administrator("local_run_update").await else { return };
        let made = ask(&app, doc! {}).await.expect("made");
        assert_eq!(made.get_bool("created").ok(), Some(true));
        let (number, instance) = apart(kept(&app).await);
        assert_eq!((number, instance.get_bool("active").ok()), (Some(20.0), Some(true)));

        let of_a_person = doc! {
            "maxPoolConnections": 100, "connectionStringSandbox": "common.shopOfTheSandboxes", "active": false,
        };
        set(&app, of_a_person).await;
        let theirs = kept(&app).await;
        let (number, rest) = apart(theirs.clone());
        assert_eq!((number, rest.get_bool("active").ok()), (Some(100.0), Some(false)));

        // A new password, another port, and the number of connections every request says.
        let moved = "postgresql://shop:second@db:5433";
        let changed = ask(&app, doc! { "connectionString": moved }).await.expect("changed");
        assert_eq!(changed.get_bool("created").ok(), Some(false));
        assert_eq!(kept(&app).await, theirs);
        assert_eq!(in_the_secret(&app).await.get_str("connectionString").ok(), Some(moved));

        // Another number than the last time is meant : the database allows fewer connections now. Only once it answers.
        let nowhere =
            doc! { "connectionString": "postgresql://shop:x@127.0.0.1:1", "maxPoolConnections": 11, "test": true };
        ask(&app, nowhere).await.expect_err("nothing answers there");
        assert_eq!(kept(&app).await, theirs);
        let fewer = doc! { "connectionString": moved, "maxPoolConnections": 11 };
        ask(&app, fewer.clone()).await.expect("changed");
        assert_eq!(apart(kept(&app).await), (Some(11.0), rest.clone()));

        // The person has another one again : the same request leaves it, and so does one which says none.
        set(&app, doc! { "maxPoolConnections": 15 }).await;
        ask(&app, fewer).await.expect("changed");
        ask(&app, doc! { "maxPoolConnections": Bson::Null }).await.expect("changed");
        assert_eq!(apart(kept(&app).await), (Some(15.0), rest.clone()));

        // A database of another type under the name : its number, and no connection string of the one before.
        let other = doc! { "type": "MYSQL_DB", "connectionString": "mysql://shop:third@db:3306" };
        ask(&app, other).await.expect("changed");
        let mut wanted = rest;
        wanted.insert("type", "MYSQL_DB");
        wanted.insert("connectionStringSandbox", "");
        assert_eq!(apart(kept(&app).await), (Some(20.0), wanted));
        crate::testing::drop_database(&app).await;
    }

    #[tokio::test]
    async fn an_instance_of_an_older_server_keeps_its_number_and_the_block_what_it_holds() {
        let Some((app, _root)) = with_an_administrator("local_run_older").await else { return };
        ask(&app, doc! {}).await.expect("made");
        // Older servers do not write down the number they gave. The Database Installer keeps a password in the block.
        let admin = find_one(&app, collection::USERS, doc! {}).await.expect("a read").expect("the administrator");
        let older = doc! { "connectionString": "postgresql://shop:first@db:5432", "demoCustomerPassword": "demo" };
        let write = |databases: &mut Document| drop(databases.insert("shop", older.clone()));
        assert!(update_secret_databases(&app, &admin, write, false).await.is_ok());
        set(&app, doc! { "maxPoolConnections": 100 }).await;

        let moved = "postgresql://shop:second@db:5432";
        ask(&app, doc! { "connectionString": moved }).await.expect("changed");
        assert_eq!(apart(kept(&app).await).0, Some(100.0));
        let values = in_the_secret(&app).await;
        assert_eq!(values.get_str("connectionString").ok(), Some(moved));
        assert_eq!(values.get_str("demoCustomerPassword").ok(), Some("demo"));
        // From now on it is known.
        ask(&app, doc! { "maxPoolConnections": 11 }).await.expect("changed");
        assert_eq!(apart(kept(&app).await).0, Some(11.0));
        crate::testing::drop_database(&app).await;
    }
}
