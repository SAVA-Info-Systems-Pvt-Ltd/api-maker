//! The call external API system API over real sockets : a caller of the APIs asks this server to call another one,
//! and gets what that one answered, or the file it sent.
//!
//! The tests run on an installation of their own (its store in a file of its own), when `AM_TEST_REDIS` (`host:port`)
//! is set, and do nothing otherwise. The other server is a server of the test. Nothing here runs code of an account :
//! no sandbox is started, the requests leave from this server.

#![expect(clippy::expect_used, reason = "a test says what it expects")]
#![allow(clippy::print_stderr, reason = "says why a test did nothing")]

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use am_meta::MetaStore;
use am_server::{AppState, Server};
use am_settings::{EnvMap, LoadOptions, RunMode, Settings};
use bson::oid::ObjectId;
use bson::{Document, doc};
use bytes::Bytes;
use http_body_util::{BodyExt as _, Full};
use hyper_util::client::legacy::Client as HttpClient;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use serde_json::{Map, Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::oneshot;

/// The key the secrets of a test installation are encrypted for the database with : of the length the settings ask for.
const DB_KEY: &str = "0123456789abcdef0123456789abcdef";
/// What the file of the other server holds : bytes which are no text.
const PDF: &[u8] = b"%PDF-1.7\n\xE2\xE3\xCF\xD3 the invoice";

/// A request the other server was sent.
#[derive(Debug, Clone, Default)]
struct Request {
    /// `POST /orders?a=1 HTTP/1.1`
    line: String,
    /// The headers, their names in small letters.
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(written, _)| written == name).map(|(_, value)| value.as_str())
    }
}

/// The bytes of an answer of HTTP.
fn http_answer(status: &str, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
    let mut answer = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
    for (name, value) in headers {
        answer.push_str(&format!("{name}: {value}\r\n"));
    }
    answer.push_str("\r\n");
    let mut answer = answer.into_bytes();
    answer.extend_from_slice(body);
    answer
}

/// The other server : an API which answers JSON, sends a file, redirects to it, and takes what it is sent. Every
/// request is kept.
async fn other_server() -> (SocketAddr, Arc<parking_lot::Mutex<Vec<Request>>>) {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.expect("a free port");
    let address = listener.local_addr().expect("an address");
    let kept: Arc<parking_lot::Mutex<Vec<Request>>> = Arc::default();
    let seen = Arc::clone(&kept);
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let seen = Arc::clone(&seen);
            tokio::spawn(async move {
                let mut read = Vec::new();
                let mut piece = [0_u8; 16 * 1024];
                // The head, then as much of the body as its length says.
                let head_ends = loop {
                    if let Some(at) = read.windows(4).position(|window| window == b"\r\n\r\n") {
                        break at;
                    }
                    match socket.read(&mut piece).await {
                        Ok(count) if count > 0 => read.extend_from_slice(&piece[..count]),
                        _ => return,
                    }
                };
                let head = String::from_utf8_lossy(&read[..head_ends]).into_owned();
                let mut lines = head.split("\r\n");
                let line = lines.next().unwrap_or_default().to_owned();
                let headers: Vec<(String, String)> = lines
                    .filter_map(|line| line.split_once(':'))
                    .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
                    .collect();
                let length: usize = headers
                    .iter()
                    .find(|(name, _)| name == "content-length")
                    .and_then(|(_, length)| length.parse().ok())
                    .unwrap_or(0);
                let mut body = read[head_ends + 4..].to_vec();
                while body.len() < length {
                    match socket.read(&mut piece).await {
                        Ok(count) if count > 0 => body.extend_from_slice(&piece[..count]),
                        _ => break,
                    }
                }
                let request = Request { line, headers, body };
                seen.lock().push(request.clone());
                let path = request.line.split(' ').nth(1).unwrap_or_default();
                let answer = match path.split('?').next().unwrap_or_default() {
                    "/customers/42" => {
                        http_answer("200 OK", &[("Content-Type", "application/json")], br#"{"id":42,"name":"Ada"}"#)
                    }
                    "/invoices/42/pdf" => http_answer(
                        "200 OK",
                        &[
                            ("Content-Type", "application/pdf"),
                            ("Content-Disposition", "attachment; filename=\"invoice 42.pdf\""),
                        ],
                        PDF,
                    ),
                    "/moved" => http_answer("302 Found", &[("Location", "/invoices/42/pdf")], b""),
                    "/documents" => {
                        http_answer("201 Created", &[("Content-Type", "application/json")], br#"{"stored":true}"#)
                    }
                    _ => http_answer(
                        "404 Not Found",
                        &[("Content-Type", "application/json")],
                        br#"{"error":"no such file"}"#,
                    ),
                };
                let _ = socket.write_all(&answer).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    (address, kept)
}

fn settings(root: &std::path::Path, store: &str, redis: (&str, u16)) -> Arc<Settings> {
    let nodes = format!(r#"{{nodes: [{{port: {}, host: "{}", pass: ""}}]}}"#, redis.1, redis.0);
    let process_env: EnvMap = [
        ("am__dataStore", store.to_owned()),
        ("am__passCommunication", "communication".to_owned()),
        ("am__passJWT", "jwt-of-the-call-external-api-tests".to_owned()),
        ("am__passDBEncryptDecrypt", DB_KEY.to_owned()),
        ("am__redisInternal", nodes),
        ("am__logs__enableLogs", "false".to_owned()),
        // What this server tells the other processes is its own : another server of the machine is another one.
        ("uniqueServerId", "AM_EXTERNAL_TEST".to_owned()),
        ("uniqueProcessId", format!("AM_EXTERNAL_TEST_{}", ObjectId::new().to_hex())),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value))
    .collect();
    let options =
        LoadOptions { app_root: root.to_path_buf(), args: Vec::new(), process_env, run_mode: RunMode::ApiMaker };
    Arc::new(Settings::load(options).expect("settings load"))
}

/// A server of an installation of its own, with an account `shop` whose API users may call the API.
struct Installed {
    address: SocketAddr,
    state: Arc<AppState>,
    stop: Option<oneshot::Sender<()>>,
    serving: Option<tokio::task::JoinHandle<()>>,
    root: tempfile::TempDir,
    /// The token of an API user of `shop`.
    token: String,
    /// The account `shop`.
    account: ObjectId,
}

impl Installed {
    /// `None` when the machine is not said to have a Redis for tests : the test then does nothing.
    async fn start(name: &str) -> Option<Self> {
        let Some(redis) = std::env::var("AM_TEST_REDIS").ok().filter(|value| !value.is_empty()) else {
            eprintln!("AM_TEST_REDIS is not set : skipped");
            return None;
        };
        let (host, port) = redis.split_once(':')?;
        let root = tempfile::tempdir().expect("a temporary folder");
        let connection = format!("sqlite:{}", root.path().join(format!("am_{name}.db")).display());
        let settings = settings(root.path(), &connection, (host, port.parse().ok()?));
        let meta = Arc::new(
            // A store of the test's own : its file is made, as a setting naming it makes it.
            MetaStore::connect(&connection, &am_internal_db::StoreOptions { create: true, ..Default::default() })
                .await
                .expect("a store of its own"),
        );
        meta.database().drop().await.expect("the scratch database is emptied");
        let state = AppState::new(settings, meta);
        am_core::sites::settings::ensure(&state.core).await.expect("the settings of the root user");
        let root_settings = state
            .meta
            .database()
            .collection::<Document>("am_root_user_settings")
            .find_one(doc! { "active": true })
            .await
            .expect("read")
            .expect("the settings of the root user");
        let secret =
            am_crypto::fixed_iv::decrypt(root_settings.get_str("passJWTOfAPIUsers").expect("a secret"), DB_KEY)
                .expect("decrypted");

        // The account `shop` : a group which opens every system API, the call external API open to its API users,
        // and one of them.
        let insert = |collection: &'static str, row: Document| {
            let state = &state;
            async move {
                state.meta.database().collection::<Document>(collection).insert_one(row).await.expect("stored");
                state.meta.cache().invalidate(collection);
            }
        };
        let account = ObjectId::new();
        let password = am_crypto::fixed_iv::encrypt("the password of shop", DB_KEY).expect("encrypted");
        insert("am_users", doc! { "_id": account, "guid": account.to_hex(), "name": "shop", "email": "shop@example.com", "password": password, "userType": "ADMIN", "apiPath": "shop", "active": true }).await;
        insert("am_groups", doc! { "_id": ObjectId::new(), "guid": "group-1", "name": "everything", "user": account, "active": true, "apisRegex": { "allSystemApis": true } }).await;
        insert("am_system_api_settings", doc! { "_id": ObjectId::new(), "guid": "settings-1", "apiId": "CALL_EXTERNAL_API", "apiAccessType": "TOKEN_ACCESS", "user": account, "active": true }).await;
        let changed = bson::DateTime::from_millis(1_791_080_503_959);
        insert("am_api_users", doc! { "_id": ObjectId::new(), "guid": "guid-web", "username": "web", "user": account, "active": true, "groupNames": ["everything"], "apiUserPasswordChangedAt": changed }).await;
        let mut claims = Map::new();
        claims.insert("username".to_owned(), json!("web"));
        // The moment as `JSON.stringify` writes it, which is how a token carries it.
        claims.insert("apiUserPasswordChangedAt".to_owned(), json!("2026-10-04T02:21:43.959Z"));
        claims.insert("user".to_owned(), json!(account.to_hex()));
        claims.insert("guid".to_owned(), json!("guid-web"));
        let options = &state.settings.am.jwt_options;
        let sign = am_crypto::jwt::SignOptions {
            expires_in: Some(3600.0),
            audience: options.audience.clone(),
            issuer: Some(options.issuer.clone()).filter(|issuer| !issuer.is_empty()),
            subject: options.subject.clone(),
            ..am_crypto::jwt::SignOptions::default()
        };
        let now = bson::DateTime::now().timestamp_millis() / 1000;
        let token = am_crypto::jwt::sign(&claims, secret.as_bytes(), &sign, now).expect("signed");

        let state = Arc::new(state);
        let server =
            Server::bind_to(Arc::clone(&state), SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).expect("a free port binds");
        let address = server.local_addr().expect("bound address");
        let (stop, stopped) = oneshot::channel::<()>();
        let serving = tokio::spawn(server.serve(async move {
            let _ = stopped.await;
        }));
        Some(Self { address, state, stop: Some(stop), serving: Some(serving), root, token, account })
    }

    /// The folder of the uploads of the account `shop`.
    fn uploads(&self) -> std::path::PathBuf {
        am_core::files::own_folder(&am_core::files::folder_of(self.root.path()), self.account)
    }

    /// What is in the folder of the uploads, in order.
    fn uploaded(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.uploads())
            .map(|entries| entries.flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default();
        names.sort();
        names
    }

    /// Asks the API of the account `shop`, as a client of the APIs does : the status, the headers and the body of
    /// the answer.
    async fn asks(&self, token: Option<&str>, body: &Value) -> (u16, http::HeaderMap, Vec<u8>) {
        let client: HttpClient<HttpConnector, Full<Bytes>> = HttpClient::builder(TokioExecutor::new()).build_http();
        let mut request = http::Request::builder()
            .method(http::Method::POST)
            .uri(format!("http://{}/api/system-api/shop/call-external-api", self.address))
            .header("content-type", "application/json");
        if let Some(token) = token {
            request = request.header("x-am-authorization", token);
        }
        let request = request.body(Full::new(Bytes::from(serde_json::to_vec(body).expect("JSON")))).expect("a request");
        let response = client.request(request).await.expect("the server answers");
        let (status, headers) = (response.status().as_u16(), response.headers().clone());
        let body = response.into_body().collect().await.expect("a body").to_bytes().to_vec();
        (status, headers, body)
    }

    /// Asks another system API of the account `shop` (`/api/system-api/shop/<path>`) : the status and the JSON of the
    /// answer.
    async fn asks_at(&self, path: &str, token: Option<&str>, body: &Value) -> (u16, Value) {
        let client: HttpClient<HttpConnector, Full<Bytes>> = HttpClient::builder(TokioExecutor::new()).build_http();
        let mut request = http::Request::builder()
            .method(http::Method::POST)
            .uri(format!("http://{}/api/system-api/shop/{path}", self.address))
            .header("content-type", "application/json");
        if let Some(token) = token {
            request = request.header("x-am-authorization", token);
        }
        let request = request.body(Full::new(Bytes::from(serde_json::to_vec(body).expect("JSON")))).expect("a request");
        let response = client.request(request).await.expect("the server answers");
        let status = response.status().as_u16();
        let body = response.into_body().collect().await.expect("a body").to_bytes().to_vec();
        (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
    }

    /// Keeps settings of a system API of the account `shop`.
    async fn keeps_system_api_settings(&self, settings: Document) {
        let users = self.state.meta.database().collection::<Document>("am_users");
        let shop = users.find_one(doc! { "apiPath": "shop" }).await.expect("read").expect("the account shop");
        let mut settings = settings;
        settings.insert("_id", ObjectId::new());
        settings.insert("guid", ObjectId::new().to_hex());
        settings.insert("user", shop.get_object_id("_id").expect("an id"));
        let collection = self.state.meta.database().collection::<Document>("am_system_api_settings");
        collection.insert_one(settings).await.expect("stored");
        self.state.meta.cache().invalidate("am_system_api_settings");
    }

    /// The same, for an answer which is JSON.
    async fn asks_for_json(&self, body: &Value) -> (u16, Value) {
        let (status, headers, answer) = self.asks(Some(&self.token), body).await;
        let kind = headers.get("content-type").and_then(|kind| kind.to_str().ok()).unwrap_or_default().to_owned();
        assert!(kind.starts_with("application/json"), "{status} {kind} : {}", String::from_utf8_lossy(&answer));
        (status, serde_json::from_slice(&answer).expect("JSON"))
    }

    /// Stops the server and removes the database of the installation.
    async fn ends(mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(serving) = self.serving.take() {
            tokio::time::timeout(Duration::from_secs(20), serving)
                .await
                .expect("the server stops in time")
                .expect("the server stops cleanly");
        }
        self.state.meta.database().drop().await.expect("the scratch database is removed");
    }
}

/// Waits until something holds.
async fn until(what: &str, mut holds: impl FnMut() -> bool) {
    let started = Instant::now();
    while !holds() {
        assert!(started.elapsed() < Duration::from_secs(15), "not within fifteen seconds : {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// A system API answers nobody outside the admin panel without settings in use : settings which are switched off
/// (`active` false) open it to nobody, whatever they say. They used to describe the API as open to tokens while the
/// request took it as closed, and a closed API is let through once it passed the refusal of the closed ones.
#[tokio::test(flavor = "multi_thread")]
async fn a_system_api_whose_settings_are_switched_off_stays_closed() {
    let Some(installed) = Installed::start("settings_switched_off").await else { return };
    // Without settings : closed to every caller outside the admin panel.
    let (status, answer) = installed.asks_at("hash-data", None, &json!("a text")).await;
    assert_eq!(status, 401, "{answer}");
    // Settings which are switched off : closed all the same, with a token or without.
    installed
        .keeps_system_api_settings(doc! { "apiId": "HASH_DATA", "apiAccessType": "TOKEN_ACCESS", "active": false })
        .await;
    let (status, answer) = installed.asks_at("hash-data", None, &json!("a text")).await;
    assert_eq!(status, 401, "nobody is let in by settings which are off : {answer}");
    let (status, answer) = installed.asks_at("hash-data", Some(&installed.token), &json!("a text")).await;
    assert_eq!(status, 401, "{answer}");
    installed
        .keeps_system_api_settings(doc! { "apiId": "ENCRYPT_DATA", "apiAccessType": "IS_PUBLIC", "active": false })
        .await;
    let (status, answer) = installed.asks_at("encrypt-data", None, &json!({ "data": "a text" })).await;
    assert_eq!(status, 401, "{answer}");
    // Settings in use which ask for a token : the API user of the account reaches the API (which answers what it
    // needs, the default secret this account has none of), nobody else does.
    installed
        .keeps_system_api_settings(doc! { "apiId": "HASH_DATA", "apiAccessType": "TOKEN_ACCESS", "active": true })
        .await;
    let (status, answer) = installed.asks_at("hash-data", Some(&installed.token), &json!("a text")).await;
    assert_eq!(status, 400, "{answer}");
    assert!(answer["errors"][0]["message"].as_str().is_some_and(|said| said.contains("default secret")), "{answer}");
    let (status, answer) = installed.asks_at("hash-data", None, &json!("a text")).await;
    assert_eq!(status, 401, "{answer}");
    installed.ends().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_caller_gets_what_the_other_server_answered() {
    let Some(installed) = Installed::start("external_answers").await else { return };
    let (other, seen) = other_server().await;

    // One call : the answer of the other server is the data of the answer.
    let (status, answer) = installed
        .asks_for_json(&json!({
            "url": format!("http://{other}/customers/:id"), "pathParams": { "id": 42 },
            "queryParams": { "fields": ["id", "name"] }, "queryArrayFormat": "comma",
            "auth": { "type": "apiKey", "name": "X-Api-Key", "value": "k1" },
        }))
        .await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["success"], json!(true), "{answer}");
    assert_eq!(answer["data"]["statusCode"], json!(200), "{answer}");
    assert_eq!(answer["data"]["ok"], json!(true), "{answer}");
    assert_eq!(answer["data"]["body"], json!({ "id": 42, "name": "Ada" }), "{answer}");
    assert_eq!(answer["data"]["headers"]["content-type"], json!("application/json"), "{answer}");
    {
        let seen = seen.lock();
        assert_eq!(seen[0].line, "GET /customers/42?fields=id%2Cname HTTP/1.1");
        assert_eq!(seen[0].header("x-api-key"), Some("k1"));
        assert_eq!(seen[0].body, b"", "a request which reads is sent without a body");
    }

    // Bytes come as bytes are carried in JSON : their Base64.
    let (_, answer) = installed
        .asks_for_json(&json!({ "url": format!("http://{other}/invoices/42/pdf"), "responseType": "base64" }))
        .await;
    assert_eq!(answer["data"]["body"], json!(am_value::base64::encode(PDF)), "{answer}");
    let (_, answer) = installed.asks_for_json(&json!({ "url": format!("http://{other}/invoices/42/pdf") })).await;
    assert_eq!(answer["data"]["body"], json!(am_value::base64::encode(PDF)), "{answer}");

    // A form of several parts, with a file of the folder of the uploads.
    std::fs::create_dir_all(installed.uploads().join("scans")).expect("a folder");
    std::fs::write(installed.uploads().join("scans/scan.png"), [0x89, b'P', b'N', b'G', 0xFF]).expect("a file");
    let (status, answer) = installed
        .asks_for_json(&json!({
            "url": format!("http://{other}/documents"), "method": "POST", "bodyType": "multipart",
            "body": { "title": "Scan", "file": { "file": "scans/scan.png" } }, "throwOnError": true,
        }))
        .await;
    assert_eq!(
        (status, &answer["data"]["statusCode"], &answer["data"]["body"]),
        (200, &json!(201), &json!({ "stored": true })),
        "{answer}"
    );
    {
        let seen = seen.lock();
        let sent = seen.last().expect("a request");
        let boundary = sent
            .header("content-type")
            .and_then(|kind| kind.strip_prefix("multipart/form-data; boundary="))
            .expect("a form of several parts")
            .to_owned();
        let mut form = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\nScan\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"scan.png\"\r\nContent-Type: image/png\r\n\r\n").into_bytes();
        form.extend([0x89, b'P', b'N', b'G', 0xFF]);
        form.extend(format!("\r\n--{boundary}--\r\n").into_bytes());
        assert_eq!(sent.body, form);
    }

    // What is wrong with a call, a status which is thrown, and a caller who is nobody.
    let (status, answer) =
        installed.asks_for_json(&json!({ "url": format!("http://{other}/customers/42"), "responseType": "xml" })).await;
    assert_eq!(status, 400, "{answer}");
    assert_eq!(
        answer["errors"][0]["message"],
        json!("Invalid value for responseType. Allowed values are [auto, json, text, base64, buffer]."),
        "{answer}"
    );
    let (status, answer) = installed
        .asks_for_json(&json!({ "url": format!("http://{other}/nothing"), "method": "POST", "throwOnError": true }))
        .await;
    assert_eq!((status, &answer["success"]), (404, &json!(false)), "{answer}");
    assert_eq!(
        answer["errors"][0]["message"],
        json!(format!("POST http://{other}/nothing answered with the status 404.")),
        "{answer}"
    );
    assert_eq!(answer["errors"][0]["body"], json!({ "error": "no such file" }), "{answer}");
    let (status, answer) = installed
        .asks_for_json(&json!({ "url": "http://127.0.0.1:1/down", "allowFailure": true, "timeout": 5000 }))
        .await;
    assert_eq!(
        (status, &answer["data"]["statusCode"], &answer["data"]["ok"]),
        (200, &json!(0), &json!(false)),
        "{answer}"
    );
    assert_eq!(answer["data"]["error"]["message"], json!("connect ECONNREFUSED 127.0.0.1:1"), "{answer}");
    let (status, _, _) = installed.asks(None, &json!({ "url": format!("http://{other}/customers/42") })).await;
    assert_eq!(status, 401);
    installed.ends().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_file_a_caller_asks_for_is_the_answer_itself() {
    let Some(installed) = Installed::start("external_download").await else { return };
    let (other, seen) = other_server().await;

    // One call which downloads : the answer is the file, under its name and as what it is. The redirect is followed.
    let (status, headers, body) = installed
        .asks(Some(&installed.token), &json!({ "url": format!("http://{other}/moved"), "download": true }))
        .await;
    let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or_default().to_owned();
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    assert_eq!(header("content-type"), "application/pdf");
    assert_eq!(header("content-disposition"), "attachment; filename=\"invoice 42.pdf\"");
    assert_eq!(header("content-filename"), "invoice 42.pdf");
    assert_eq!(body, PDF);
    assert_eq!(
        seen.lock().iter().map(|request| request.line.clone()).collect::<Vec<_>>(),
        ["GET /moved HTTP/1.1", "GET /invoices/42/pdf HTTP/1.1"]
    );
    // The file was downloaded for this answer : nothing of it stays on the server.
    until("the file which went out is removed", || installed.uploaded().is_empty()).await;

    // An answer which did not go well is no file : it is the answer it is.
    let (status, answer) =
        installed.asks_for_json(&json!({ "url": format!("http://{other}/nothing"), "download": "nothing.pdf" })).await;
    assert_eq!(
        (status, &answer["data"]["statusCode"], &answer["data"]["body"]),
        (200, &json!(404), &json!({ "error": "no such file" })),
        "{answer}"
    );
    assert!(answer["data"].get("file").is_none(), "{answer}");
    assert!(installed.uploaded().is_empty());
    // A place which leads out of the folder of the uploads is refused before anything is asked.
    let asked = seen.lock().len();
    let (status, answer) = installed
        .asks_for_json(&json!({ "url": format!("http://{other}/invoices/42/pdf"), "download": "../outside.pdf" }))
        .await;
    assert_eq!(
        (status, &answer["errors"][0]["message"]),
        (400, &json!("'../outside.pdf' is not in the folder of the uploads.")),
        "{answer}"
    );
    assert_eq!(seen.lock().len(), asked);
    assert!(!installed.root.path().join("outside.pdf").exists());

    // A list of calls answers what each call gave : its file stays in the folder of the uploads, where it says.
    let (status, answer) = installed
        .asks_for_json(&json!([{ "url": format!("http://{other}/invoices/42/pdf"), "download": { "path": "invoices/42.pdf", "fileName": "Invoice.pdf" } }]))
        .await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(
        answer["data"][0]["file"],
        json!({ "path": "invoices/42.pdf", "name": "Invoice.pdf", "size": PDF.len(), "contentType": "application/pdf" }),
        "{answer}"
    );
    assert_eq!(answer["data"][0]["body"], Value::Null, "{answer}");
    assert_eq!(std::fs::read(installed.uploads().join("invoices/42.pdf")).expect("the file"), PDF);
    installed.ends().await;
}
