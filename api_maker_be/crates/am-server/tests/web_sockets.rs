//! The web sockets over real sockets : what a client sees, from the handshake to the close.
//!
//! The first tests ask no database : a request which becomes a web socket, one which does not, a client without a
//! token, a session of the admin panel which is over. The others run on an installation of their own (its store in a
//! file of its own), when `AM_TEST_REDIS` (`host:port`) is set, and do nothing otherwise : an API user which registers
//! and is told, a tab of the panel inside the encrypted channel, the limits of what a client may send, a client which
//! vanishes, many clients at once, a server which stops, and one which is killed (it runs in a program of its own,
//! this one again) while Redis answers nobody for a while. Nothing here runs code of an account : no sandbox is
//! started.

#![expect(clippy::expect_used, reason = "a test says what it expects")]
#![allow(clippy::print_stderr, reason = "says why a test did nothing")]

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use am_crypto::channel::{SessionKey, Tickets};
use am_meta::MetaStore;
use am_server::intake::{Intake, MEMORY_PATIENCE, REQUEST_TIMEOUT};
use am_server::ws::Sessions;
use am_server::{AppState, Server};
use am_settings::{EnvMap, LoadOptions, RunMode, Settings};
use bson::oid::ObjectId;
use bson::{Document, doc};
use bytes::{Buf as _, Bytes, BytesMut};
use http_body_util::{BodyExt as _, Full};
use hyper_util::client::legacy::Client as HttpClient;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use serde_json::{Map, Value, json};
use sockudo_ws::error::CloseReason;
use sockudo_ws::handshake::{build_request, generate_key, parse_response, validate_accept_key};
use sockudo_ws::protocol::{Message, Protocol, Role};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;
use tokio::sync::oneshot;

/// The key the secrets of a test installation are encrypted for the database with : of the length the settings ask for.
const DB_KEY: &str = "0123456789abcdef0123456789abcdef";
/// What the tokens of the panel of a test installation are signed with.
const PASS_JWT: &str = "jwt-of-the-web-socket-tests";

/// The longest message a client of a test takes.
const MOST_TAKEN: usize = 64 * 1024 * 1024;

/// A client of the web sockets, as an application has one : the handshake and the frames of the library the server
/// reads its clients with, on the side of a client (it masks what it sends), over a connection of the machine. It
/// answers the pings of the server and its close, as the libraries of the applications do.
struct Socket {
    stream: TcpStream,
    protocol: Protocol,
    read: BytesMut,
    /// The messages which were read and not given yet.
    came: std::collections::VecDeque<Message>,
    /// What the server sent which is no frame : given once what came before it is.
    failed: Option<sockudo_ws::Error>,
    /// The client closed first : the close of the server is its answer.
    closed: bool,
    /// The connection is over : nothing more comes.
    over: bool,
}

impl Socket {
    /// Connects to `ws://host:port/path`, offering protocols when it has some : the socket, and the protocol the
    /// server gave it.
    async fn connect_offering(url: &str, offered: Option<&str>) -> (Self, Option<String>) {
        let address = url.strip_prefix("ws://").expect("the address of a web socket");
        let (host, path) = match address.split_once('/') {
            Some((host, path)) => (host, format!("/{path}")),
            None => (address, "/".to_owned()),
        };
        let mut stream = TcpStream::connect(host).await.expect("connected");
        stream.set_nodelay(true).expect("set");
        let key = generate_key();
        stream.write_all(&build_request(host, &path, &key, offered, None)).await.expect("sent");
        let mut read = BytesMut::new();
        let (protocol, answered) = loop {
            let came = stream.read_buf(&mut read).await.expect("the answer to the handshake");
            assert!(came > 0, "the server closed before it answered : {}", String::from_utf8_lossy(&read));
            if let Some((answer, length)) = parse_response(&read).expect("the handshake is taken") {
                assert_eq!(answer.status, 101);
                assert!(validate_accept_key(&key, answer.accept.expect("the key of the answer")));
                break (answer.protocol.map(str::to_owned), length);
            }
        };
        read.advance(answered);
        let mut socket = Self {
            stream,
            protocol: Protocol::new(Role::Client, MOST_TAKEN, MOST_TAKEN),
            read,
            came: std::collections::VecDeque::new(),
            failed: None,
            closed: false,
            over: false,
        };
        // What the server told behind its answer came with it.
        socket.reads_what_came();
        (socket, protocol)
    }

    /// The frames which were read become messages.
    fn reads_what_came(&mut self) {
        let mut messages = Vec::new();
        if let Err(error) = self.protocol.process_into(&mut self.read, &mut messages) {
            self.failed = Some(error);
        }
        self.came.extend(messages);
    }

    /// The next message of the server : `None` at the end of the connection. A ping is answered before it is
    /// given, and so is the close of the server.
    async fn next(&mut self) -> Option<Result<Message, sockudo_ws::Error>> {
        loop {
            if let Some(message) = self.came.pop_front() {
                let answer = match &message {
                    Message::Ping(payload) => Some(Message::Pong(payload.clone())),
                    Message::Close(_) => {
                        self.over = true;
                        self.came.clear();
                        (!self.closed).then(|| Message::Close(Some(CloseReason::new(1000, ""))))
                    }
                    _ => None,
                };
                if let Some(answer) = answer
                    && let Err(error) = self.send(answer).await
                    && !self.over
                {
                    self.over = true;
                    return Some(Err(error));
                }
                return Some(Ok(message));
            }
            if let Some(error) = self.failed.take() {
                self.over = true;
                return Some(Err(error));
            }
            if self.over {
                return None;
            }
            match self.stream.read_buf(&mut self.read).await {
                Ok(0) => {
                    self.over = true;
                    return None;
                }
                Ok(_) => {}
                Err(error) => {
                    self.over = true;
                    return Some(Err(error.into()));
                }
            }
            self.reads_what_came();
        }
    }

    async fn send(&mut self, message: Message) -> Result<(), sockudo_ws::Error> {
        let mut frame = BytesMut::new();
        self.protocol.encode_message(&message, &mut frame)?;
        self.stream.write_all(&frame).await?;
        Ok(())
    }

    /// Closes : the server answers the close, and ends the connection.
    async fn close(&mut self, code: u16, reason: &str) -> Result<(), sockudo_ws::Error> {
        self.closed = true;
        self.send(Message::Close(Some(CloseReason::new(code, reason)))).await
    }

    /// Sends bytes as they are : frames a test made by hand, the way a client masks them or not.
    async fn sends_raw(&mut self, bytes: &[u8]) {
        self.stream.write_all(bytes).await.expect("sent");
    }
}

/// One frame of a client, made by hand : whether it is the last one of its message, its kind (0 more of a message,
/// 1 a text, 2 bytes, 8 a close, 9 a ping), and what it holds, masked as a client masks it.
fn frame(last: bool, kind: u8, payload: &[u8]) -> Vec<u8> {
    let mask = [0x1f_u8, 0x2e, 0x3d, 0x4c];
    let mut frame = vec![if last { 0x80 } else { 0 } | kind];
    match payload.len() {
        short @ 0..=125 => frame.push(0x80 | u8::try_from(short).expect("short")),
        medium @ 126..=65_535 => {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&u16::try_from(medium).expect("two bytes").to_be_bytes());
        }
        long => {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(long as u64).to_be_bytes());
        }
    }
    frame.extend_from_slice(&mask);
    frame.extend(payload.iter().enumerate().map(|(at, byte)| byte ^ mask[at % 4]));
    frame
}

/// A server on a free port, stopped when the value goes or when it is asked to.
struct Running {
    address: SocketAddr,
    state: Arc<AppState>,
    stop: Option<oneshot::Sender<()>>,
    serving: Option<tokio::task::JoinHandle<()>>,
    _root: tempfile::TempDir,
}

impl Running {
    async fn start(state: AppState, root: tempfile::TempDir) -> Self {
        let state = Arc::new(state);
        let server =
            Server::bind_to(Arc::clone(&state), SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).expect("a free port binds");
        let address = server.local_addr().expect("bound address");
        let (stop, stopped) = oneshot::channel::<()>();
        let serving = tokio::spawn(server.serve(async move {
            let _ = stopped.await;
        }));
        Self { address, state, stop: Some(stop), serving: Some(serving), _root: root }
    }

    /// Stops the server, and waits until it is stopped.
    async fn stops(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(serving) = self.serving.take() {
            tokio::time::timeout(Duration::from_secs(20), serving)
                .await
                .expect("the server stops in time")
                .expect("the server stops cleanly");
        }
    }

    fn url(&self, path_and_query: &str) -> String {
        format!("ws://{}{path_and_query}", self.address)
    }
}

fn settings(root: &std::path::Path, store: &str, redis: (&str, u16)) -> Arc<Settings> {
    let nodes = format!(r#"{{nodes: [{{port: {}, host: "{}", pass: ""}}]}}"#, redis.1, redis.0);
    let process_env: EnvMap = [
        ("am__dataStore", store.to_owned()),
        ("am__passCommunication", "communication".to_owned()),
        ("am__passJWT", PASS_JWT.to_owned()),
        ("am__passDBEncryptDecrypt", DB_KEY.to_owned()),
        ("am__redisInternal", nodes),
        ("am__logs__enableLogs", "false".to_owned()),
        // What this server tells the other processes is its own : another server of the machine is another one.
        ("uniqueServerId", "AM_WS_TEST".to_owned()),
        ("uniqueProcessId", format!("AM_WS_TEST_{}", ObjectId::new().to_hex())),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value))
    .collect();
    let options =
        LoadOptions { app_root: root.to_path_buf(), args: Vec::new(), process_env, run_mode: RunMode::ApiMaker };
    Arc::new(Settings::load(options).expect("settings load"))
}

/// A server which reaches neither a database nor a Redis : nothing the first tests ask needs one.
async fn bare() -> Running {
    let root = tempfile::tempdir().expect("a temporary folder");
    let settings = settings(root.path(), "sqlite::memory:", ("127.0.0.1", 1));
    let meta = Arc::new(
        MetaStore::connect("sqlite::memory:", &am_internal_db::StoreOptions::default())
            .await
            .expect("a valid connection string"),
    );
    Running::start(AppState::new(settings, meta), root).await
}

/// A server of an installation of its own : a store of its own, named after `name`, and a Redis.
struct Installed {
    running: Running,
    /// The secret the tokens of API users are signed with.
    secret: String,
    /// The store of the installation (`sqlite:<file>`) : another server of it opens the same file ([`Installed::joins`]).
    store: String,
}

/// The Redis (`host:port`) the machine is said to have for tests. `None` when it is not said : the test then does
/// nothing.
fn services() -> Option<String> {
    let redis = std::env::var("AM_TEST_REDIS").ok().filter(|value| !value.is_empty());
    if redis.is_none() {
        eprintln!("AM_TEST_REDIS is not set : skipped");
    }
    redis
}

/// The state of a server of the installation `name`, on a Redis (`host:port`), and the folder of its settings. Its
/// store is a file of that folder, or the store of a server of the installation which runs already (`store`).
async fn state_of(name: &str, redis: &str, store: Option<&str>) -> Option<(AppState, tempfile::TempDir, String)> {
    services()?;
    let (host, port) = redis.split_once(':')?;
    let root = tempfile::tempdir().expect("a temporary folder");
    let connection =
        store.map_or_else(|| format!("sqlite:{}", root.path().join(format!("am_{name}.db")).display()), str::to_owned);
    let settings = settings(root.path(), &connection, (host, port.parse().ok()?));
    // A store of the test's own : its file is made, as a setting naming it makes it.
    let options = am_internal_db::StoreOptions { create: true, ..am_internal_db::StoreOptions::default() };
    let meta = Arc::new(MetaStore::connect(&connection, &options).await.expect("a store of its own"));
    Some((AppState::new(settings, meta), root, connection))
}

impl Installed {
    /// `None` when the machine is not said to have a Redis for tests : the test then does nothing.
    async fn start(name: &str, sessions: Option<Sessions>) -> Option<Self> {
        let redis = services()?;
        let (state, root, store) = state_of(name, &redis, None).await?;
        state.meta.database().drop().await.expect("the scratch database is emptied");
        Some(Self::serve(state, root, store, sessions).await)
    }

    /// Another server of the installation `name`, which another server made : on its store (`store`), and on Redis
    /// at `redis` (`host:port`).
    async fn joins(name: &str, store: &str, redis: &str) -> Option<Self> {
        let (state, root, store) = state_of(name, redis, Some(store)).await?;
        Some(Self::serve(state, root, store, None).await)
    }

    /// A server of the state, on a free port, with the settings of the root user of its installation.
    async fn serve(mut state: AppState, root: tempfile::TempDir, store: String, sessions: Option<Sessions>) -> Self {
        if let Some(sessions) = sessions {
            state.ws = sessions;
        }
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
        Self { running: Running::start(state, root).await, secret, store }
    }

    fn state(&self) -> &Arc<AppState> {
        &self.running.state
    }

    /// A document of one of API Maker's own collections, stored behind the routes.
    async fn insert(&self, collection: &str, row: Document) {
        self.state().meta.database().collection::<Document>(collection).insert_one(row).await.expect("stored");
        self.state().meta.cache().invalidate(collection);
    }

    async fn change(&self, collection: &str, filter: Document, set: Document) {
        let changed = self
            .state()
            .meta
            .database()
            .collection::<Document>(collection)
            .update_one(filter, doc! { "$set": set })
            .await
            .expect("changed");
        assert_eq!(changed.matched_count, 1, "a document of {collection} to change");
        self.state().meta.cache().invalidate(collection);
    }

    /// An account `shop` : a group which opens everything, an event `orders` of its own, the emit API open to its
    /// API users. Gives its id.
    async fn shop(&self) -> ObjectId {
        let id = ObjectId::new();
        let password = am_crypto::fixed_iv::encrypt("the password of shop", DB_KEY).expect("encrypted");
        self.insert("am_users", doc! { "_id": id, "guid": id.to_hex(), "name": "shop", "email": "shop@example.com", "password": password, "userType": "ADMIN", "apiPath": "shop", "active": true }).await;
        let everything = doc! { "allWebSocketEvents": true, "allSystemApis": true };
        self.insert("am_groups", doc! { "_id": ObjectId::new(), "guid": "group-1", "name": "everything", "user": id, "active": true, "apisRegex": everything }).await;
        self.insert("am_web_socket_events", doc! { "_id": ObjectId::new(), "guid": "event-1", "name": "orders", "apiCategory": "WEB_SOCKET_EVENT", "user": id, "active": true }).await;
        self.insert("am_system_api_settings", doc! { "_id": ObjectId::new(), "guid": "settings-1", "apiId": "EMIT_EVENT_WS", "apiAccessType": "TOKEN_ACCESS", "user": id, "active": true }).await;
        id
    }

    /// An API user of an account, in the group which opens everything, and its token.
    async fn api_user(&self, account: ObjectId, name: &str) -> (ObjectId, String) {
        let id = ObjectId::new();
        let changed = bson::DateTime::from_millis(1_791_080_503_959);
        self.insert("am_api_users", doc! { "_id": id, "guid": format!("guid-{name}"), "username": name, "user": account, "active": true, "groupNames": ["everything"], "apiUserPasswordChangedAt": changed }).await;
        (id, self.api_user_token(account, name, 3600.0))
    }

    /// A token of an API user [`Installed::api_user`] made, which runs out `lifetime` seconds from now.
    fn api_user_token(&self, account: ObjectId, name: &str, lifetime: f64) -> String {
        let mut claims = Map::new();
        claims.insert("username".to_owned(), json!(name));
        // The moment as `JSON.stringify` writes it, which is how a token carries it.
        claims.insert("apiUserPasswordChangedAt".to_owned(), json!("2026-10-04T02:21:43.959Z"));
        claims.insert("user".to_owned(), json!(account.to_hex()));
        claims.insert("guid".to_owned(), json!(format!("guid-{name}")));
        self.signed_for(&claims, &self.secret, lifetime)
    }

    /// The token of the person of the account `shop`, as a sign in gives one.
    async fn person_token(&self, account: ObjectId) -> String {
        self.person_token_for(account, 3600.0).await
    }

    /// The same, which runs out `lifetime` seconds from now.
    async fn person_token_for(&self, account: ObjectId, lifetime: f64) -> String {
        let person = self
            .state()
            .meta
            .database()
            .collection::<Document>("am_users")
            .find_one(doc! { "_id": account })
            .await
            .expect("read")
            .expect("the person");
        let mut claims = Map::new();
        claims.insert("_id".to_owned(), json!(account.to_hex()));
        claims.insert("email".to_owned(), json!(person.get_str("email").expect("an email")));
        claims.insert("userType".to_owned(), json!("ADMIN"));
        claims.insert("active".to_owned(), json!(true));
        claims.insert("password".to_owned(), json!(person.get_str("password").expect("a password")));
        self.signed_for(&claims, PASS_JWT, lifetime)
    }

    /// Signs claims as the tokens of the installation are signed, for `lifetime` seconds.
    fn signed_for(&self, claims: &Map<String, Value>, secret: &str, lifetime: f64) -> String {
        let options = &self.state().settings.am.jwt_options;
        let sign = am_crypto::jwt::SignOptions {
            expires_in: Some(lifetime),
            audience: options.audience.clone(),
            issuer: Some(options.issuer.clone()).filter(|issuer| !issuer.is_empty()),
            subject: options.subject.clone(),
            ..am_crypto::jwt::SignOptions::default()
        };
        let now = bson::DateTime::now().timestamp_millis() / 1000;
        am_crypto::jwt::sign(claims, secret.as_bytes(), &sign, now).expect("signed")
    }

    /// Emits the event `orders` of the account `shop` over HTTP, as a client of the APIs does : how many clients
    /// were told.
    async fn emits(&self, token: &str, data: Value) -> i64 {
        emits_on(self.running.address, token, data).await
    }

    /// Stops the server and removes the database of the installation.
    async fn ends(mut self) {
        self.running.stops().await;
        self.state().meta.database().drop().await.expect("the scratch database is removed");
    }
}

async fn connect(url: &str) -> Socket {
    Socket::connect_offering(url, None).await.0
}

/// The next message of the server which is no ping, as JSON : a text frame.
async fn next_json(socket: &mut Socket) -> Value {
    next_json_within(socket, Duration::from_secs(10)).await
}

/// The same, which may take up to `patience`.
async fn next_json_within(socket: &mut Socket, patience: Duration) -> Value {
    loop {
        match tokio::time::timeout(patience, socket.next()).await.expect("a message in time") {
            Some(Ok(Message::Text(text))) => return serde_json::from_slice(&text).expect("JSON"),
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
            other => panic!("no message : {other:?}"),
        }
    }
}

/// The close the server sends : its code and its reason. Messages before it are passed over.
async fn close_of(socket: &mut Socket) -> (u16, String) {
    loop {
        match tokio::time::timeout(Duration::from_secs(10), socket.next()).await.expect("a close in time") {
            Some(Ok(Message::Close(Some(close)))) => return (close.code, close.reason),
            Some(Ok(Message::Close(None))) => return (1005, String::new()),
            Some(Ok(_)) => {}
            other => panic!("no close : {other:?}"),
        }
    }
}

/// Registers for the event `orders`, and gives the id of the registration.
async fn registers(socket: &mut Socket, more: Value) -> String {
    let registration = registration(socket, more, Duration::from_secs(10)).await;
    registration["eventId"].as_str().unwrap_or_else(|| panic!("an id : {registration}")).to_owned()
}

/// Registers for the event `orders`, and gives the registration as the server tells it back : its id, and the id
/// of its client (`wsClientId`). The answer may take up to `patience`.
async fn registration(socket: &mut Socket, more: Value, patience: Duration) -> Value {
    let mut on_event = json!({ "eventType": "CUSTOM_WS_EVENTS", "apiName": "orders" });
    for (name, value) in more.as_object().expect("an object") {
        on_event[name] = value.clone();
    }
    socket
        .send(Message::text(json!({ "objType": "REGISTER", "onEvents": [on_event] }).to_string()))
        .await
        .expect("sent");
    let answer = next_json_within(socket, patience).await;
    assert_eq!(answer["type"], json!("REGISTER"), "{answer}");
    assert_eq!(answer["response"]["invalidOnEvents"], json!([]), "{answer}");
    answer["response"]["validOnEvents"][0].clone()
}

/// Emits the event `orders` of the account `shop` over HTTP to the server at `address`, as a client of the APIs
/// does : how many clients were told.
async fn emits_on(address: SocketAddr, token: &str, data: Value) -> i64 {
    let client: HttpClient<HttpConnector, Full<Bytes>> = HttpClient::builder(TokioExecutor::new()).build_http();
    let body = serde_json::to_vec(&json!({ "name": "orders", "eventData": data })).expect("JSON");
    let request = http::Request::builder()
        .method(http::Method::POST)
        .uri(format!("http://{address}/api/system-api/shop/emit-event-ws"))
        .header("content-type", "application/json")
        .header("x-am-authorization", token)
        .body(Full::new(Bytes::from(body)))
        .expect("a request");
    let response = client.request(request).await.expect("the server answers");
    let status = response.status();
    let answer: Value =
        serde_json::from_slice(&response.into_body().collect().await.expect("a body").to_bytes()).expect("JSON");
    assert!(status == 200 && answer["success"] == json!(true), "{status} {answer}");
    answer["data"].as_i64().unwrap_or_else(|| panic!("a number of clients : {answer}"))
}

/// Waits until something holds.
async fn until(what: &str, mut holds: impl FnMut() -> bool) {
    let started = Instant::now();
    while !holds() {
        assert!(started.elapsed() < Duration::from_secs(15), "not within fifteen seconds : {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

// ───────────────────────────────── without a database ─────────────────────────────────

#[tokio::test]
async fn any_path_becomes_a_web_socket_and_a_client_without_a_token_is_closed() {
    let mut server = bare().await;
    for path in ["/", "/any/path?x=1", "/api/sites/users?authProviders=x", "/?authorization=a-token"] {
        let (mut socket, protocol) = Socket::connect_offering(&server.url(path), Some("json, xml")).await;
        assert_eq!(protocol.as_deref(), Some("json"), "the first protocol the client offers : {path}");
        // Nothing it could be : closed as the Node.js backend closes it, without a word before.
        assert_eq!(close_of(&mut socket).await, (1000, "Invalid client".to_owned()), "{path}");
    }
    // Every one of them is forgotten.
    let state = Arc::clone(&server.state);
    until("the sockets are closed", || state.ws.count() == 0).await;
    assert_eq!(state.core.ws_clients.count(), 0);
    server.stops().await;
}

#[tokio::test]
async fn what_is_no_handshake_is_refused() {
    let server = bare().await;
    let client: HttpClient<HttpConnector, Full<Bytes>> = HttpClient::builder(TokioExecutor::new()).build_http();
    let key = ("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==");
    for (method, headers) in [
        (http::Method::GET, vec![("sec-websocket-version", "13")]),
        (http::Method::GET, vec![key]),
        (http::Method::GET, vec![key, ("sec-websocket-version", "8")]),
        (http::Method::POST, vec![key, ("sec-websocket-version", "13")]),
    ] {
        let mut request = http::Request::builder()
            .method(method.clone())
            .uri(format!("http://{}/anything", server.address))
            .header("upgrade", "websocket")
            .header("connection", "Upgrade");
        for (name, value) in &headers {
            request = request.header(*name, *value);
        }
        let response = client
            .request(request.body(Full::new(Bytes::new())).expect("a request"))
            .await
            .expect("the server answers");
        assert_eq!(response.status(), 400, "{method} {headers:?}");
        assert_eq!(response.headers()["sec-websocket-version"], "13", "the version which is spoken here");
        assert_eq!(response.into_body().collect().await.expect("a body").to_bytes(), "Bad Request");
    }
    // A request which does not ask to become a web socket is a request like any other.
    let request = http::Request::builder()
        .uri(format!("http://{}/ping", server.address))
        .body(Full::new(Bytes::new()))
        .expect("a request");
    assert_eq!(client.request(request).await.expect("the server answers").status(), 200);
    assert_eq!(server.state.ws.count(), 0, "nothing was served as a web socket");
}

#[tokio::test]
async fn the_web_sockets_leave_connections_for_the_calls_of_the_apis() {
    // A server which takes 8 connections holds 4 web sockets at the most. Its clients wait for a turn it never gives,
    // so they stay, as the clients of web socket events stay for hours.
    let root = tempfile::tempdir().expect("a temporary folder");
    let settings = settings(root.path(), "sqlite::memory:", ("127.0.0.1", 1));
    let meta = Arc::new(
        MetaStore::connect("sqlite::memory:", &am_internal_db::StoreOptions::default())
            .await
            .expect("a valid connection string"),
    );
    let mut state = AppState::new(settings, meta);
    state.ws = Sessions::default().letting_in(0);
    state.intake = Intake::with(None, Some(8), REQUEST_TIMEOUT, MEMORY_PATIENCE);
    assert_eq!(state.intake.most_web_sockets(), Some(4));
    let mut server = Running::start(state, root).await;
    let mut held = Vec::new();
    for _ in 0..4 {
        held.push(raw_handshake(server.address, "/").await);
    }
    until("the four wait", || server.state.ws.count() == 4).await;

    // One more client is told to come back : it is no web socket, and holds no connection.
    let client: HttpClient<HttpConnector, Full<Bytes>> = HttpClient::builder(TokioExecutor::new()).build_http();
    for _ in 0..3 {
        let request = http::Request::builder()
            .uri(format!("http://{}/", server.address))
            .header("upgrade", "websocket")
            .header("connection", "Upgrade")
            .header("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==")
            .header("sec-websocket-version", "13")
            .body(Full::new(Bytes::new()))
            .expect("a request");
        let refused = client.request(request).await.expect("the server answers");
        assert_eq!(refused.status(), 503);
        assert_eq!(refused.headers()["retry-after"], "5");
        assert_eq!(refused.into_body().collect().await.expect("a body").to_bytes(), "Service Unavailable");
    }
    assert_eq!(server.state.ws.count(), 4);

    // The calls of the APIs still find a connection : the ones the web sockets may not take.
    for _ in 0..5 {
        let request = http::Request::builder()
            .uri(format!("http://{}/ping", server.address))
            .body(Full::new(Bytes::new()))
            .expect("a request");
        assert_eq!(client.request(request).await.expect("the server answers").status(), 200);
    }

    // A client goes : the next one is taken again.
    drop(held.pop());
    until("the one which went is forgotten", || server.state.ws.count() == 3).await;
    held.push(raw_handshake(server.address, "/").await);
    until("four wait again", || server.state.ws.count() == 4).await;
    drop(held);
    until("they all went", || server.state.ws.count() == 0).await;
    server.stops().await;
}

#[tokio::test]
async fn a_session_of_the_panel_which_is_over_is_closed_with_its_own_code() {
    let server = bare().await;
    let key = SessionKey::from_bytes([7; 32]).expect("a key");
    let now = u64::try_from(bson::DateTime::now().timestamp_millis() / 1000).expect("after 1970");
    let sealed = |key: &SessionKey, aad: &[u8], text: &str| {
        am_crypto::channel::encode(&key.seal(aad, text.as_bytes()).expect("sealed"))
    };
    let q = sealed(&key, b"am-sc1 ws query", "authTokenInfo=ws-browser-client-sync&authorization=t&user-path=shop");
    let of_another_installation =
        Tickets::new(b"another secret").expect("tickets").issue(&key, now + 60).expect("a ticket");
    let over = Tickets::new(PASS_JWT.as_bytes()).expect("tickets").issue(&key, now - 60).expect("a ticket");
    for query in [
        format!("amsc=no-ticket&q={q}"),
        format!("amsc={of_another_installation}&q={q}"),
        format!("amsc={over}&q={q}"),
        "amsc=x".to_owned(),
    ] {
        let mut socket = connect(&server.url(&format!("/?{query}"))).await;
        assert_eq!(close_of(&mut socket).await, (4001, "Secure session expired".to_owned()), "{query}");
    }
    // A session which is not over, with a query which is no token of anybody : refused as any client is, in the clear.
    let ticket = Tickets::new(PASS_JWT.as_bytes()).expect("tickets").issue(&key, now + 60).expect("a ticket");
    let mut socket =
        connect(&server.url(&format!("/?amsc={ticket}&q={}", sealed(&key, b"am-sc1 ws query", "nothing=1")))).await;
    assert_eq!(close_of(&mut socket).await, (1000, "Invalid client".to_owned()));
    // Sealed for something else than the query of a socket : no session.
    let mut socket =
        connect(&server.url(&format!("/?amsc={ticket}&q={}", sealed(&key, b"am-sc1 request", "nothing=1")))).await;
    assert_eq!(close_of(&mut socket).await.0, 4001);
}

// ───────────────────────────────── on an installation ─────────────────────────────────

#[tokio::test]
async fn an_api_user_is_told_over_its_socket_what_happens() {
    let Some(installed) = Installed::start("ws_socket_api_user", None).await else { return };
    let shop = installed.shop().await;
    let (_, token) = installed.api_user(shop, "app").await;
    let state = Arc::clone(installed.state());

    let mut socket = connect(&installed.running.url(&format!("/?x-am-authorization={token}"))).await;
    assert_eq!(next_json(&mut socket).await, json!({ "type": "CONNECTED", "response": { "connected": true } }));
    assert_eq!(state.core.ws_clients.count(), 1);
    let everything = registers(&mut socket, json!({ "getEventData": true })).await;
    let paid = registers(
        &mut socket,
        json!({ "getEventData": true, "select": { "total": 1 }, "condition": { "criteria": { "status": "paid" } } }),
    )
    .await;

    // An API which is called over HTTP tells the socket, with what each registration asked for.
    assert_eq!(installed.emits(&token, json!({ "status": "paid", "total": 9, "customer": "A" })).await, 2);
    let mut told = [next_json(&mut socket).await, next_json(&mut socket).await];
    told.sort_by_key(|message| message["response"]["eventId"] != json!(everything));
    assert_eq!(
        told[0],
        json!({ "type": "NOTIFICATION", "response": { "eventId": everything, "eventData": { "status": "paid", "total": 9, "customer": "A" } } })
    );
    assert_eq!(
        told[1],
        json!({ "type": "NOTIFICATION", "response": { "eventId": paid, "eventData": { "total": 9 } } })
    );
    assert_eq!(installed.emits(&token, json!({ "status": "open", "total": 1 })).await, 1);
    assert_eq!(next_json(&mut socket).await["response"]["eventId"], json!(everything));

    // A message which is no request, as a text and as bytes : both are read as text.
    socket.send(Message::text("no json")).await.expect("sent");
    assert_eq!(
        next_json(&mut socket).await,
        json!({ "type": "UNKNOWN", "errors": [{ "message": "Please provide JSON object." }] })
    );
    socket.send(Message::binary(br#"{"objType":"UNREGISTER","onEvents":[5]}"#.to_vec())).await.expect("sent");
    assert_eq!(
        next_json(&mut socket).await["errors"][0]["message"],
        json!("Please provide onEvents as array of string. Received number.")
    );
    assert_eq!(next_json(&mut socket).await["type"], json!("UNREGISTER"));
    // What the local client asks is not for an API user.
    socket
        .send(Message::text(
            json!({ "objType": "LC_DATA_REQ_RES", "localClientWSReqRes": { "eventType": "LC_SEND_ALL_DATA" } })
                .to_string(),
        ))
        .await
        .expect("sent");
    assert_eq!(next_json(&mut socket).await["errors"][0]["code"], json!(403));
    // The answer to a ping of the client comes back, as the protocol asks.
    socket.send(Message::Ping(Bytes::from_static(b"are you there"))).await.expect("sent");
    loop {
        match tokio::time::timeout(Duration::from_secs(10), socket.next()).await.expect("a pong in time") {
            Some(Ok(Message::Pong(payload))) => {
                assert_eq!(payload.as_ref(), b"are you there");
                break;
            }
            Some(Ok(Message::Ping(_))) => {}
            other => panic!("no pong : {other:?}"),
        }
    }

    // A registration which is taken back is not told any more.
    socket
        .send(Message::text(json!({ "objType": "UNREGISTER", "onEvents": [everything] }).to_string()))
        .await
        .expect("sent");
    assert_eq!(next_json(&mut socket).await["type"], json!("UNREGISTER"));
    assert_eq!(installed.emits(&token, json!({ "status": "open" })).await, 0);
    assert_eq!(installed.emits(&token, json!({ "status": "paid", "total": 3 })).await, 1);
    assert_eq!(next_json(&mut socket).await["response"], json!({ "eventId": paid, "eventData": { "total": 3 } }));

    // The client leaves : its close is answered, and it is forgotten with what it registered.
    socket.close(1000, "").await.expect("closed");
    until("the client is forgotten", || state.core.ws_clients.count() == 0 && state.ws.count() == 0).await;
    assert_eq!(installed.emits(&token, json!({ "status": "paid" })).await, 0);
    assert_eq!(state.core.ws_hub.channels(), 0);
    installed.ends().await;
}

#[tokio::test]
async fn a_client_which_may_not_connect_is_told_why_and_closed() {
    let Some(installed) = Installed::start("ws_socket_refused", None).await else { return };
    let shop = installed.shop().await;
    let (api_user, token) = installed.api_user(shop, "app").await;
    let state = Arc::clone(installed.state());

    let mut socket = connect(&installed.running.url("/?x-am-authorization=not-a-token")).await;
    assert_eq!(
        next_json(&mut socket).await,
        json!({ "type": "TOKEN_VALIDATION", "errors": [{ "message": "Please provide valid 'x-am-authorization' token value." }] })
    );
    assert_eq!(close_of(&mut socket).await, (1000, "Invalid client".to_owned()));
    // A person of the panel in the clear, for an account which is not its own : there is none.
    let person = installed.person_token(shop).await;
    let mut socket = connect(
        &installed
            .running
            .url(&format!("/?authTokenInfo=ws-browser-client-sync&authorization={person}&user-path[$ne]=nobody")),
    )
    .await;
    assert_eq!(close_of(&mut socket).await, (1000, "Invalid client".to_owned()));
    assert_eq!(state.core.ws_clients.count(), 0);

    // A client which was let in, and whose API user is deactivated while it is connected : told, and closed the same.
    let mut socket = connect(&installed.running.url(&format!("/?x-am-authorization={token}"))).await;
    assert_eq!(next_json(&mut socket).await["type"], json!("CONNECTED"));
    registers(&mut socket, json!({})).await;
    installed.change("am_api_users", doc! { "_id": api_user }, doc! { "active": false }).await;
    assert_eq!(
        next_json(&mut socket).await,
        json!({ "type": "TOKEN_VALIDATION", "errors": [{ "message": "The API user of this connection is not active any more, or its password changed." }] })
    );
    assert_eq!(close_of(&mut socket).await, (1000, "Invalid client".to_owned()));
    until("the client is forgotten", || {
        state.core.ws_clients.count() == 0 && state.ws.count() == 0 && state.core.ws_hub.channels() == 0
    })
    .await;
    installed.ends().await;
}

#[tokio::test]
async fn a_client_whose_token_runs_out_is_told_and_closed_and_comes_back_with_a_new_one() {
    let Some(installed) = Installed::start("ws_socket_token_runs_out", None).await else { return };
    let shop = installed.shop().await;
    let (_, lasting) = installed.api_user(shop, "app").await;
    let state = Arc::clone(installed.state());
    let ran_out = |token: &str| json!({ "type": "TOKEN_VALIDATION", "errors": [{ "code": 401, "message": format!("The token of '{token}' expired : connect again with a new token.") }] });
    let milliseconds_now = || bson::DateTime::now().timestamp_millis();
    // When a token says it runs out (`exp`), in milliseconds.
    let end_of = |token: &str| {
        am_crypto::jwt::payload_of(token)
            .and_then(|payload| payload["exp"].as_i64())
            .expect("a token which says its end")
            * 1000
    };

    // Two clients of one API user : the token of the first lasts an hour, the one of the second a few seconds.
    let mut stays = connect(&installed.running.url(&format!("/?x-am-authorization={lasting}"))).await;
    assert_eq!(next_json(&mut stays).await["type"], json!("CONNECTED"));
    let stays_id = registers(&mut stays, json!({})).await;
    let short = installed.api_user_token(shop, "app", 4.0);
    let mut socket = connect(&installed.running.url(&format!("/?x-am-authorization={short}"))).await;
    assert_eq!(next_json(&mut socket).await["type"], json!("CONNECTED"));
    registers(&mut socket, json!({})).await;
    assert_eq!((state.core.ws_clients.count(), state.core.ws_clients.ending()), (2, 2));
    assert_eq!(installed.emits(&lasting, json!({ "n": 1 })).await, 2);
    assert_eq!(next_json(&mut socket).await["type"], json!("NOTIFICATION"));
    assert_eq!(next_json(&mut stays).await["type"], json!("NOTIFICATION"));

    // Its token runs out : the client is told which one, and closed as one whose token does not let it in. Not
    // before, and not long after.
    assert_eq!(next_json(&mut socket).await, ran_out("x-am-authorization"));
    let late = milliseconds_now() - end_of(&short);
    assert!((0..5000).contains(&late), "told {late} ms after its token ran out");
    assert_eq!(close_of(&mut socket).await, (1000, "Invalid client".to_owned()));
    drop(socket);
    until("the client is forgotten", || {
        state.core.ws_clients.count() == 1 && state.ws.count() == 1 && state.core.ws_hub.channels() == 1
    })
    .await;
    assert_eq!(state.core.ws_clients.ending(), 1);
    // The other client of the API user stays, and is the only one which is told.
    assert_eq!(installed.emits(&lasting, json!({ "n": 2 })).await, 1);
    assert_eq!(next_json(&mut stays).await["response"]["eventId"], json!(stays_id));

    // The token which ran out lets nobody in ; with a new one the client is back, and registers again.
    let mut socket = connect(&installed.running.url(&format!("/?x-am-authorization={short}"))).await;
    assert_eq!(
        next_json(&mut socket).await,
        json!({ "type": "TOKEN_VALIDATION", "errors": [{ "message": "Please provide valid 'x-am-authorization' token value." }] })
    );
    assert_eq!(close_of(&mut socket).await, (1000, "Invalid client".to_owned()));
    drop(socket);
    let anew = installed.api_user_token(shop, "app", 3600.0);
    let mut socket = connect(&installed.running.url(&format!("/?x-am-authorization={anew}"))).await;
    assert_eq!(next_json(&mut socket).await["type"], json!("CONNECTED"));
    registers(&mut socket, json!({})).await;
    assert_eq!(installed.emits(&lasting, json!({ "n": 3 })).await, 2);
    assert_eq!(next_json(&mut socket).await["type"], json!("NOTIFICATION"));
    assert_eq!(next_json(&mut stays).await["type"], json!("NOTIFICATION"));

    // A tab of the panel, inside its encrypted channel : told the same in a sealed message, and closed.
    let person = installed.person_token_for(shop, 4.0).await;
    let mut tab = Tab::connect(
        &installed,
        &format!("authTokenInfo=ws-browser-client-sync&authorization={person}&user-path=shop"),
    )
    .await;
    assert_eq!(tab.next().await["type"], json!("CONNECTED"));
    tab.says(&json!({ "objType": "REGISTER", "onEvents": [{ "eventType": "BROWSER_CLIENT_SYNC_EVENTS" }] })).await;
    assert_eq!(tab.next().await["response"]["invalidOnEvents"], json!([]));
    // It is told who syncs the account with its local clients : nobody here.
    assert_eq!(tab.next().await["response"]["eventType"], json!("BROWSER_LOCAL_CLIENTS"));
    assert_eq!(state.core.ws_clients.ending(), 3);
    assert_eq!(tab.next().await, ran_out("authorization"));
    let late = milliseconds_now() - end_of(&person);
    assert!((0..5000).contains(&late), "told {late} ms after its token ran out");
    assert_eq!(close_of(&mut tab.socket).await, (1000, "Invalid client".to_owned()));
    drop(tab);
    until("the tab is forgotten", || state.core.ws_clients.count() == 2 && state.ws.count() == 2).await;
    assert!(am_core::ws::registry::tabs_of(&state.core, &shop.to_hex()).await.is_empty());

    // The clients which stayed leave : nothing waits for their tokens any more.
    socket.close(1000, "").await.expect("closed");
    stays.close(1000, "").await.expect("closed");
    until("everybody is forgotten", || {
        state.core.ws_clients.count() == 0 && state.ws.count() == 0 && state.core.ws_hub.channels() == 0
    })
    .await;
    assert_eq!(state.core.ws_clients.ending(), 0);
    installed.ends().await;
}

#[tokio::test]
async fn a_client_is_told_and_closed_when_the_root_user_changes_the_secret_of_its_token() {
    let Some(mut installed) = Installed::start("ws_socket_secret_changes", None).await else { return };
    let shop = installed.shop().await;
    let (_, token) = installed.api_user(shop, "app").await;
    let state = Arc::clone(installed.state());
    let refused = json!({ "type": "TOKEN_VALIDATION", "errors": [{ "message": "Please provide valid 'x-am-authorization' token value." }] });

    // An API user, and a tab of the panel inside its encrypted channel.
    let mut socket = connect(&installed.running.url(&format!("/?x-am-authorization={token}"))).await;
    assert_eq!(next_json(&mut socket).await["type"], json!("CONNECTED"));
    registers(&mut socket, json!({})).await;
    let person = installed.person_token(shop).await;
    let mut tab = Tab::connect(
        &installed,
        &format!("authTokenInfo=ws-browser-client-sync&authorization={person}&user-path=shop"),
    )
    .await;
    assert_eq!(tab.next().await["type"], json!("CONNECTED"));
    tab.says(&json!({ "objType": "REGISTER", "onEvents": [{ "eventType": "BROWSER_CLIENT_SYNC_EVENTS" }] })).await;
    assert_eq!(tab.next().await["response"]["invalidOnEvents"], json!([]));
    // It is told who syncs the account with its local clients : nobody here.
    assert_eq!(tab.next().await["response"]["eventType"], json!("BROWSER_LOCAL_CLIENTS"));
    assert_eq!(installed.emits(&token, json!({ "n": 1 })).await, 1);
    assert_eq!(next_json(&mut socket).await["type"], json!("NOTIFICATION"));
    assert_eq!((state.core.ws_clients.count(), state.ws.count()), (2, 2));

    // The secret the tokens of API users are signed with changes : nobody asks, the client is told within a few
    // seconds, and closed as one whose token does not let it in.
    let another = "another secret of the root user";
    let stored = am_crypto::fixed_iv::encrypt(another, DB_KEY).expect("encrypted");
    installed.change("am_root_user_settings", doc! { "active": true }, doc! { "passJWTOfAPIUsers": stored }).await;
    let changed = Instant::now();
    let told = json!({ "type": "TOKEN_VALIDATION", "errors": [{ "code": 401, "message": "The secret the token of 'x-am-authorization' is signed with changed : connect again with a new token." }] });
    assert_eq!(next_json(&mut socket).await, told);
    assert!(changed.elapsed() < Duration::from_secs(5), "told {:?} after the secret changed", changed.elapsed());
    assert_eq!(close_of(&mut socket).await, (1000, "Invalid client".to_owned()));
    drop(socket);
    // The tab stays : the token of its person is not signed with that secret.
    until("the client is forgotten", || state.core.ws_clients.count() == 1 && state.ws.count() == 1).await;

    // The token of the secret before lets nobody in ; with one of the new secret the client is back, registers
    // again and is told.
    let mut socket = connect(&installed.running.url(&format!("/?x-am-authorization={token}"))).await;
    assert_eq!(next_json(&mut socket).await, refused);
    assert_eq!(close_of(&mut socket).await, (1000, "Invalid client".to_owned()));
    drop(socket);
    installed.secret = another.to_owned();
    let anew = installed.api_user_token(shop, "app", 3600.0);
    let mut socket = connect(&installed.running.url(&format!("/?x-am-authorization={anew}"))).await;
    assert_eq!(next_json(&mut socket).await["type"], json!("CONNECTED"));
    registers(&mut socket, json!({})).await;
    assert_eq!(installed.emits(&anew, json!({ "n": 2 })).await, 1);
    assert_eq!(next_json(&mut socket).await["type"], json!("NOTIFICATION"));
    // The tab still answers on the connection it had all along.
    tab.says(&json!({ "objType": "REGISTER", "onEvents": [{ "eventType": "BROWSER_CLIENT_SYNC_EVENTS" }] })).await;
    assert_eq!(tab.next().await["type"], json!("REGISTER"));
    // It is told who syncs the account with its local clients : nobody here.
    assert_eq!(tab.next().await["response"]["eventType"], json!("BROWSER_LOCAL_CLIENTS"));
    assert_eq!((state.core.ws_clients.count(), state.ws.count()), (2, 2));

    socket.close(1000, "").await.expect("closed");
    tab.socket.close(1000, "").await.expect("closed");
    until("everybody is forgotten", || {
        state.core.ws_clients.count() == 0 && state.ws.count() == 0 && state.core.ws_hub.channels() == 0
    })
    .await;
    installed.ends().await;
}

/// A tab of the admin panel inside the encrypted channel : what seals and opens its messages.
struct Tab {
    socket: Socket,
    key: SessionKey,
    sent: u64,
    received: u64,
}

impl Tab {
    async fn connect(installed: &Installed, inner_query: &str) -> Self {
        let key = SessionKey::from_bytes([9; 32]).expect("a key");
        let now = u64::try_from(bson::DateTime::now().timestamp_millis() / 1000).expect("after 1970");
        let ticket = Tickets::new(PASS_JWT.as_bytes()).expect("tickets").issue(&key, now + 60).expect("a ticket");
        let q = am_crypto::channel::encode(&key.seal(b"am-sc1 ws query", inner_query.as_bytes()).expect("sealed"));
        let socket = connect(&installed.running.url(&format!("/?amsc={ticket}&q={q}"))).await;
        Self { socket, key, sent: 0, received: 0 }
    }

    async fn says(&mut self, message: &Value) {
        let sealed = self
            .key
            .seal(format!("am-sc1 ws c2s {}", self.sent).as_bytes(), message.to_string().as_bytes())
            .expect("sealed");
        self.sent += 1;
        self.socket.send(Message::binary(sealed)).await.expect("sent");
    }

    /// The next message of the server : a binary frame, which opens as the next one of its direction.
    async fn next(&mut self) -> Value {
        loop {
            match tokio::time::timeout(Duration::from_secs(10), self.socket.next()).await.expect("a message in time") {
                Some(Ok(Message::Binary(sealed))) => {
                    let opened = self
                        .key
                        .open(format!("am-sc1 ws s2c {}", self.received).as_bytes(), sealed.to_vec())
                        .expect("the next message of the server");
                    self.received += 1;
                    return serde_json::from_slice(&opened.plain).expect("JSON");
                }
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                other => panic!("no sealed message : {other:?}"),
            }
        }
    }
}

#[tokio::test]
async fn a_tab_of_the_panel_talks_inside_the_encrypted_channel() {
    let Some(installed) = Installed::start("ws_socket_tab", None).await else { return };
    let shop = installed.shop().await;
    let person = installed.person_token(shop).await;
    let state = Arc::clone(installed.state());
    let query = format!("authTokenInfo=ws-browser-client-sync&authorization={person}&user-path=shop");

    let mut tab = Tab::connect(&installed, &query).await;
    assert_eq!(tab.next().await, json!({ "type": "CONNECTED", "response": { "connected": true } }));
    tab.says(&json!({ "objType": "REGISTER", "onEvents": [{ "eventType": "BROWSER_CLIENT_SYNC_EVENTS" }] })).await;
    let answer = tab.next().await;
    assert_eq!(answer["response"]["invalidOnEvents"], json!([]), "{answer}");
    assert_eq!(answer["response"]["validOnEvents"][0]["eventType"], json!("BROWSER_CLIENT_SYNC_EVENTS"));
    // It is told who syncs the account with its local clients, sealed too : nobody here.
    assert_eq!(
        tab.next().await,
        json!({ "type": "BROWSER_DATA_REQ_RES", "response": { "eventType": "BROWSER_LOCAL_CLIENTS", "eventData": { "clients": [] } } })
    );
    // What the panel of the account is told reaches the tab, sealed.
    let core = Arc::clone(&state.core);
    until("the tab is listened for", || core.ws_hub.channels() == 1).await;
    am_core::git::files::publish_to_browser_tabs(
        &state.core,
        &shop.to_hex(),
        "BROWSER_GIT_PULL_HAPPENED",
        bson::Bson::Null,
    )
    .await;
    assert_eq!(
        tab.next().await,
        json!({ "type": "BROWSER_DATA_REQ_RES", "response": { "eventType": "BROWSER_GIT_PULL_HAPPENED", "eventData": null } })
    );
    // The events of the APIs are not for a tab, and neither is what the local client asks.
    tab.says(&json!({ "objType": "REGISTER", "onEvents": [{ "eventType": "CUSTOM_WS_EVENTS", "apiName": "orders" }, { "eventType": "LOCAL_CLIENT_SYNC_EVENTS" }] })).await;
    let answer = tab.next().await;
    assert_eq!(answer["response"]["validOnEvents"], json!([]), "{answer}");
    assert_eq!(answer["response"]["invalidOnEvents"].as_array().map(Vec::len), Some(2), "{answer}");
    tab.says(&json!({ "objType": "LC_DATA_REQ_RES", "localClientWSReqRes": { "eventType": "LC_SEND_ALL_DATA" } }))
        .await;
    assert_eq!(tab.next().await["errors"][0]["code"], json!(403));

    // A message which is not the next one of the tab (the same one again) ends the connection.
    let again = tab.key.seal(b"am-sc1 ws c2s 0", b"{}").expect("sealed");
    tab.socket.send(Message::binary(again)).await.expect("sent");
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(10), tab.socket.next()).await.expect("an end in time"),
        None | Some(Ok(Message::Close(_)) | Err(_))
    ));
    until("the tab is forgotten", || state.core.ws_clients.count() == 0).await;
    // So does a message in the clear.
    let mut tab = Tab::connect(&installed, &query).await;
    assert_eq!(tab.next().await["type"], json!("CONNECTED"));
    tab.socket.send(Message::text(r#"{"objType":"REGISTER","onEvents":[]}"#)).await.expect("sent");
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(10), tab.socket.next()).await.expect("an end in time"),
        None | Some(Ok(Message::Close(_)) | Err(_))
    ));
    until("the tab is forgotten", || state.core.ws_clients.count() == 0 && state.ws.count() == 0).await;
    installed.ends().await;
}

#[tokio::test]
async fn a_client_sends_no_more_than_its_kind_may() {
    let Some(installed) = Installed::start("ws_socket_limits", None).await else { return };
    let shop = installed.shop().await;
    let (_, token) = installed.api_user(shop, "app").await;
    let state = Arc::clone(installed.state());
    let mut socket = connect(&installed.running.url(&format!("/?x-am-authorization={token}"))).await;
    assert_eq!(next_json(&mut socket).await["type"], json!("CONNECTED"));
    // A megabyte is taken, and answered for what it is.
    socket.send(Message::text("x".repeat(1024 * 1024))).await.expect("sent");
    assert_eq!(next_json(&mut socket).await["type"], json!("UNKNOWN"));
    // More than an API user may send : its connection ends, and it is forgotten.
    let too_long = "x".repeat(am_core::ws::server::MOST_RECEIVED_OF_EVENTS + 1);
    let _ = socket.send(Message::text(too_long)).await;
    let ended = async {
        loop {
            match socket.next().await {
                None | Some(Err(_) | Ok(Message::Close(_))) => break,
                Some(Ok(_)) => {}
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(20), ended).await.expect("the connection ends");
    until("the client is forgotten", || state.core.ws_clients.count() == 0 && state.ws.count() == 0).await;
    installed.ends().await;
}

#[tokio::test]
async fn a_client_speaks_the_protocol_in_whatever_parts_and_is_told_its_faults() {
    let Some(installed) = Installed::start("ws_socket_protocol", None).await else { return };
    let shop = installed.shop().await;
    let (_, token) = installed.api_user(shop, "app").await;
    let state = Arc::clone(installed.state());
    let url = installed.running.url(&format!("/?x-am-authorization={token}"));
    let connected = async || {
        let mut socket = connect(&url).await;
        assert_eq!(next_json(&mut socket).await["type"], json!("CONNECTED"));
        socket
    };
    let register = br#"{"objType":"REGISTER","onEvents":[{"eventType":"CUSTOM_WS_EVENTS","apiName":"orders"}]}"#;
    let unknown = json!({ "type": "UNKNOWN", "errors": [{ "message": "Please provide JSON object." }] });

    // A message in three frames, with a ping between two of them : it is one message, and the ping is answered
    // where it came.
    let mut socket = connected().await;
    let mut parts = frame(false, 1, &register[..10]);
    parts.extend(frame(false, 0, &register[10..40]));
    parts.extend(frame(true, 9, b"in between"));
    parts.extend(frame(true, 0, &register[40..]));
    socket.sends_raw(&parts).await;
    let mut answers = Vec::new();
    while answers.len() < 2 {
        match tokio::time::timeout(Duration::from_secs(10), socket.next()).await.expect("an answer in time") {
            Some(Ok(Message::Pong(payload))) => answers.push(String::from_utf8_lossy(&payload).into_owned()),
            Some(Ok(Message::Text(text))) => {
                let answer: Value = serde_json::from_slice(&text).expect("JSON");
                assert_eq!(answer["response"]["validOnEvents"].as_array().map(Vec::len), Some(1), "{answer}");
                answers.push("registered".to_owned());
            }
            Some(Ok(Message::Ping(_))) => {}
            other => panic!("neither the answer to the ping nor to the message : {other:?}"),
        }
    }
    answers.sort();
    assert_eq!(answers, ["in between", "registered"]);
    assert_eq!(state.core.ws_hub.channels(), 1);
    // A message which comes a byte at a time, and several messages which come in one piece : each is handled, in
    // the order it came.
    for byte in frame(true, 1, b"no json, slowly") {
        socket.sends_raw(&[byte]).await;
        tokio::task::yield_now().await;
    }
    assert_eq!(next_json(&mut socket).await, unknown);
    let mut together = Vec::new();
    for at in 0..40 {
        together.extend(frame(true, 2, format!(r#"{{"objType":"UNREGISTER","onEvents":[{at}]}}"#).as_bytes()));
    }
    socket.sends_raw(&together).await;
    for _ in 0..40 {
        // Each of them is answered twice : what is no id, then the message back.
        let refused = next_json(&mut socket).await;
        assert_eq!(
            refused["errors"][0]["message"],
            json!("Please provide onEvents as array of string. Received number.")
        );
        assert_eq!(next_json(&mut socket).await["type"], json!("UNREGISTER"));
    }
    // A long message which comes in pieces of every size is one message too.
    let long = format!(r#"{{"objType":"NOTHING","text":"{}"}}"#, "x".repeat(300_000));
    for piece in frame(true, 1, long.as_bytes()).chunks(7001) {
        socket.sends_raw(piece).await;
    }
    socket.send(Message::text("behind the long one")).await.expect("sent");
    assert_eq!(next_json(&mut socket).await, unknown, "a message of no kind is answered nothing, the next one is");
    // A close with a code of the client's own is answered with that code, and the client is forgotten.
    socket.close(4321, "done here").await.expect("closed");
    assert_eq!(close_of(&mut socket).await.0, 4321);
    until("the client is forgotten", || {
        state.core.ws_clients.count() == 0 && state.ws.count() == 0 && state.core.ws_hub.channels() == 0
    })
    .await;

    // What is no frame of a client : the client is told its fault with the code of the protocol for it, and
    // forgotten.
    let not_masked = {
        let mut frame = vec![0x81, 5];
        frame.extend_from_slice(b"plain");
        frame
    };
    let a_ping_too_long = frame(true, 9, &[b'p'; 126]);
    let a_ping_in_parts = frame(false, 9, b"half");
    let more_of_nothing = frame(true, 0, b"more of no message");
    let of_no_kind = frame(true, 3, b"reserved");
    let a_frame_too_long = {
        // Only its head : a frame of 17 MiB is refused before any of it is read.
        let mut head = vec![0x82, 0x80 | 127];
        head.extend_from_slice(&(17_u64 * 1024 * 1024).to_be_bytes());
        head.extend_from_slice(&[1, 2, 3, 4]);
        head
    };
    let no_text = frame(true, 1, &[b'a', 0xff, 0xfe]);
    let a_close_of_no_code = frame(true, 8, &1005_u16.to_be_bytes());
    for (fault, sent, code) in [
        ("a frame which is not masked", &not_masked, 1002),
        ("a ping which is too long", &a_ping_too_long, 1002),
        ("a ping in parts", &a_ping_in_parts, 1002),
        ("more of a message which never began", &more_of_nothing, 1002),
        ("a frame of no kind", &of_no_kind, 1002),
        ("a frame longer than an API user may send", &a_frame_too_long, 1009),
        ("a text which is no UTF-8", &no_text, 1007),
        ("a close with a code nobody may send", &a_close_of_no_code, 1002),
    ] {
        let mut socket = connected().await;
        // The client speaks the protocol at first, and is answered.
        socket.send(Message::text("no json")).await.expect("sent");
        assert_eq!(next_json(&mut socket).await, unknown, "{fault}");
        socket.sends_raw(sent).await;
        assert_eq!(close_of(&mut socket).await.0, code, "{fault}");
        drop(socket);
        until("the client is forgotten", || state.core.ws_clients.count() == 0 && state.ws.count() == 0).await;
    }
    installed.ends().await;
}

/// The handshake of a web socket over a plain connection, for a client which then does nothing a web socket client
/// does : it answers no ping. What the server sent after its answer is given back.
async fn raw_handshake(address: SocketAddr, path_and_query: &str) -> (TcpStream, Vec<u8>) {
    let mut stream = TcpStream::connect(address).await.expect("connected");
    let request = format!(
        "GET {path_and_query} HTTP/1.1\r\nHost: {address}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).await.expect("sent");
    let mut read = Vec::new();
    let mut chunk = [0_u8; 4096];
    loop {
        let size = tokio::time::timeout(Duration::from_secs(10), stream.read(&mut chunk))
            .await
            .expect("an answer in time")
            .expect("read");
        assert!(size > 0, "the server closed before it answered");
        read.extend_from_slice(&chunk[..size]);
        if let Some(end) = read.windows(4).position(|window| window == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&read[..end]).into_owned();
            assert!(head.starts_with("HTTP/1.1 101"), "{head}");
            assert!(head.to_lowercase().contains("sec-websocket-accept: s3pplmbitxaq9kygzzhzrbk+xoo="), "{head}");
            return (stream, read[end + 4..].to_vec());
        }
    }
}

#[tokio::test]
async fn a_client_which_vanished_is_forgotten_and_one_which_answers_its_pings_stays() {
    // A server which pings ten times a second, and takes a client from which nothing came for half a second for gone.
    let sessions = Sessions::with_heartbeat(Duration::from_millis(100), Duration::from_millis(500));
    let Some(installed) = Installed::start("ws_socket_silence", Some(sessions)).await else { return };
    let shop = installed.shop().await;
    let (_, token) = installed.api_user(shop, "app").await;
    let state = Arc::clone(installed.state());

    // A client which is there : it says nothing for two seconds, and stays, because it answers its pings.
    let mut alive = connect(&installed.running.url(&format!("/?x-am-authorization={token}"))).await;
    assert_eq!(next_json(&mut alive).await["type"], json!("CONNECTED"));
    let paid = registers(&mut alive, json!({ "getEventData": true })).await;
    // A client whose machine went : the connection is there, and nothing comes from it any more.
    let (mut gone, _) = raw_handshake(installed.running.address, &format!("/?x-am-authorization={token}")).await;
    until("both are connected", || state.core.ws_clients.count() == 2).await;

    let started = Instant::now();
    let mut pings = 0;
    while started.elapsed() < Duration::from_secs(2) {
        match tokio::time::timeout(Duration::from_millis(100), alive.next()).await {
            Ok(Some(Ok(Message::Ping(_)))) => pings += 1,
            Ok(other) => panic!("only pings were to come : {other:?}"),
            Err(_) => {}
        }
    }
    assert!(pings >= 10, "{pings} pings in two seconds");
    assert_eq!(state.core.ws_clients.count(), 1, "the one which is there stays, the one which is gone is forgotten");
    // The socket of the one which is gone was closed by the server : its end is read, after what it was sent.
    let mut rest = Vec::new();
    tokio::time::timeout(Duration::from_secs(10), gone.read_to_end(&mut rest))
        .await
        .expect("closed in time")
        .expect("read to its end");
    // The one which stayed is still told.
    assert_eq!(installed.emits(&token, json!({ "a": 1 })).await, 1);
    assert_eq!(next_json(&mut alive).await["response"]["eventId"], json!(paid));
    alive.close(1000, "").await.expect("closed");
    until("everybody is forgotten", || state.core.ws_clients.count() == 0 && state.ws.count() == 0).await;
    installed.ends().await;
}

#[tokio::test]
async fn clients_are_let_in_in_their_turn_and_one_which_goes_while_it_waits_is_forgotten() {
    // A server which lets nobody in until it is given turns : every client waits, as the clients of a server which
    // was restarted wait when they all come back at once.
    let sessions = Sessions::default().letting_in(0);
    let Some(installed) = Installed::start("ws_socket_turns", Some(sessions)).await else { return };
    let shop = installed.shop().await;
    let (_, token) = installed.api_user(shop, "app").await;
    let state = Arc::clone(installed.state());
    let path = format!("/?x-am-authorization={token}");

    // Three clients come : the handshake of each is answered, and none is let in.
    let (mut first, read) = raw_handshake(installed.running.address, &path).await;
    assert!(read.is_empty(), "nothing is told to a client which waits");
    let (gone, _) = raw_handshake(installed.running.address, &path).await;
    let mut patient = connect(&installed.running.url(&path)).await;
    until("the three wait", || state.ws.count() == 3).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(state.core.ws_clients.count(), 0, "nobody was let in");

    // One goes while it waits : it is forgotten there, and takes no turn.
    drop(gone);
    until("the one which went is forgotten", || state.ws.count() == 2).await;
    assert_eq!(state.core.ws_clients.count(), 0);

    // One does not wait for CONNECTED to register : what it sent meanwhile is read once it is let in. (A masked
    // text frame, as a client sends it.)
    let register = br#"{"objType":"REGISTER","onEvents":[{"eventType":"CUSTOM_WS_EVENTS","apiName":"orders"}]}"#;
    assert!(register.len() < 126, "a short message");
    let mut frame = vec![0x81, 0x80 | u8::try_from(register.len()).expect("a short message")];
    frame.extend_from_slice(&[0, 0, 0, 0]);
    frame.extend_from_slice(register);
    first.write_all(&frame).await.expect("sent");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(state.core.ws_clients.count(), 0, "it is still not let in");

    // Their turn comes : both are let in, and the one which registered early is registered.
    state.ws.more_turns(1);
    assert_eq!(next_json(&mut patient).await["type"], json!("CONNECTED"));
    until("both are let in, one after the other", || state.core.ws_clients.count() == 2).await;
    let mut told = Vec::new();
    let mut chunk = [0_u8; 4096];
    while !String::from_utf8_lossy(&told).contains(r#""type":"REGISTER""#) {
        let size = tokio::time::timeout(Duration::from_secs(10), first.read(&mut chunk))
            .await
            .expect("an answer in time")
            .expect("read");
        assert!(size > 0, "closed : {}", String::from_utf8_lossy(&told));
        told.extend_from_slice(&chunk[..size]);
    }
    let told = String::from_utf8_lossy(&told).into_owned();
    assert!(told.contains(r#""type":"CONNECTED""#) && told.contains(r#""validOnEvents":[{"#), "{told}");
    assert_eq!(installed.emits(&token, json!({ "a": 1 })).await, 1);

    drop(first);
    patient.close(1000, "").await.expect("closed");
    until("everybody is forgotten", || state.core.ws_clients.count() == 0 && state.ws.count() == 0).await;
    installed.ends().await;
}

#[tokio::test]
async fn the_clients_of_a_server_which_stops_are_told_that_it_goes_away() {
    let Some(mut installed) = Installed::start("ws_socket_stop", None).await else { return };
    let shop = installed.shop().await;
    let (_, token) = installed.api_user(shop, "app").await;
    let state = Arc::clone(installed.state());
    let mut sockets = Vec::new();
    for _ in 0..25 {
        let mut socket = connect(&installed.running.url(&format!("/?x-am-authorization={token}"))).await;
        assert_eq!(next_json(&mut socket).await["type"], json!("CONNECTED"));
        registers(&mut socket, json!({})).await;
        sockets.push(socket);
    }
    assert_eq!((state.core.ws_clients.count(), state.core.ws_hub.channels()), (25, 25));

    let stopping = tokio::spawn(async move {
        installed.running.stops().await;
        installed
    });
    // No refusal : a client which reads `1001` comes back, here once the server is up or on another server.
    for socket in &mut sockets {
        assert_eq!(close_of(socket).await, (1001, "Server is going away".to_owned()));
    }
    let installed = stopping.await.expect("stopped");
    assert_eq!((state.core.ws_clients.count(), state.core.ws_hub.channels(), state.ws.count()), (0, 0, 0));
    assert!(TcpStream::connect(installed.running.address).await.is_err(), "the port is closed");
    // Nothing of them is left in Redis : another server which is called finds nobody to tell.
    let tabs = am_core::ws::registry::tabs_of(&state.core, &shop.to_hex()).await;
    assert!(tabs.is_empty());
    installed.ends().await;
}

#[tokio::test]
async fn a_broadcast_to_many_clients_reaches_each_once_and_in_the_order_of_the_calls() {
    // More clients than one batch of messages (256) : the whole batches are written by other tasks, side by side,
    // the last one by the telling itself. Every client is told once, and a call answers once all are told : the
    // next call is told after it, to every client.
    const CLIENTS: usize = 700;
    let Some(installed) = Installed::start("ws_socket_broadcast", None).await else { return };
    let shop = installed.shop().await;
    let (_, token) = installed.api_user(shop, "app").await;
    let url = installed.running.url(&format!("/?x-am-authorization={token}"));
    let mut connecting = tokio::task::JoinSet::new();
    for at in 0..CLIENTS {
        let url = url.clone();
        connecting.spawn(async move {
            let mut socket = connect(&url).await;
            assert_eq!(next_json(&mut socket).await["type"], json!("CONNECTED"));
            // No condition : every call of the event is for all of them.
            let id = registers(&mut socket, json!({ "getEventData": true })).await;
            (at, id, socket)
        });
    }
    let mut sockets = Vec::with_capacity(CLIENTS);
    while let Some(joined) = connecting.join_next().await {
        sockets.push(joined.expect("connected and registered"));
    }
    let count = i64::try_from(CLIENTS).expect("a small number");
    assert_eq!(installed.emits(&token, json!({ "round": 1 })).await, count);
    assert_eq!(installed.emits(&token, json!({ "round": 2 })).await, count);
    for (at, id, socket) in &mut sockets {
        for round in [1, 2] {
            assert_eq!(
                next_json(socket).await,
                json!({ "type": "NOTIFICATION", "response": { "eventId": id, "eventData": { "round": round } } }),
                "client {at}, round {round}"
            );
        }
        let nothing = tokio::time::timeout(Duration::from_millis(1), socket.next()).await;
        assert!(nothing.is_err() || matches!(nothing, Ok(Some(Ok(Message::Ping(_))))), "client {at} : {nothing:?}");
    }
    drop(sockets);
    installed.ends().await;
}

#[tokio::test]
async fn many_clients_connect_register_and_are_told_at_once() {
    const CLIENTS: usize = 400;
    let Some(installed) = Installed::start("ws_socket_many", None).await else { return };
    let shop = installed.shop().await;
    let (_, token) = installed.api_user(shop, "app").await;
    let state = Arc::clone(installed.state());
    let url = installed.running.url(&format!("/?x-am-authorization={token}"));

    // All of them at the same time : each connects, registers for its own person, and waits.
    let mut connecting = tokio::task::JoinSet::new();
    for at in 0..CLIENTS {
        let url = url.clone();
        connecting.spawn(async move {
            let mut socket = connect(&url).await;
            assert_eq!(next_json(&mut socket).await["type"], json!("CONNECTED"));
            let id = registers(
                &mut socket,
                json!({ "getEventData": true, "condition": { "criteria": { "person": at % 4 } } }),
            )
            .await;
            (at, id, socket)
        });
    }
    let mut sockets = Vec::with_capacity(CLIENTS);
    while let Some(joined) = connecting.join_next().await {
        sockets.push(joined.expect("connected and registered"));
    }
    assert_eq!(
        (state.core.ws_clients.count(), state.core.ws_hub.channels(), state.ws.count()),
        (CLIENTS, CLIENTS, CLIENTS)
    );

    // One call : the hundred of person 1 are told, each with its own registration, and nobody else.
    assert_eq!(
        installed.emits(&token, json!({ "person": 1, "total": 5 })).await,
        i64::try_from(CLIENTS / 4).expect("a small number")
    );
    for (at, id, socket) in &mut sockets {
        if *at % 4 == 1 {
            assert_eq!(
                next_json(socket).await,
                json!({ "type": "NOTIFICATION", "response": { "eventId": id, "eventData": { "person": 1, "total": 5 } } })
            );
        }
    }
    for (at, _, socket) in &mut sockets {
        if *at % 4 != 1 {
            let nothing = tokio::time::timeout(Duration::from_millis(1), socket.next()).await;
            assert!(
                nothing.is_err() || matches!(nothing, Ok(Some(Ok(Message::Ping(_))))),
                "client {at} was told : {nothing:?}"
            );
        }
    }
    // They all leave at once, and nothing of them is left.
    drop(sockets);
    until("everybody is forgotten", || {
        state.core.ws_clients.count() == 0 && state.ws.count() == 0 && state.core.ws_hub.channels() == 0
    })
    .await;
    assert_eq!(installed.emits(&token, json!({ "person": 1 })).await, 0);
    installed.ends().await;
}

// ───────────────────────────────── a server which is killed ─────────────────────────────────

/// What makes the program of these tests the server a test kills : the name of the installation it serves.
const KILLED_SERVER: &str = "AM_WS_TEST_KILLED_SERVER";
/// What that program says once its server takes clients, before the address of the server, its account and the
/// token of an API user of the account.
const TAKES_CLIENTS: &str = "the server which is killed takes clients :";

/// A Redis which answers nobody for a while : the connections made to it wait, unread, and are passed on to the
/// Redis at `redis` (`host:port`) once it is let go (`true` is sent).
async fn stalled(redis: &str) -> (SocketAddr, tokio::sync::watch::Sender<bool>) {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.expect("a free port binds");
    let address = listener.local_addr().expect("bound address");
    let (release, released) = tokio::sync::watch::channel(false);
    let redis = redis.to_owned();
    tokio::spawn(async move {
        while let Ok((mut asked, _)) = listener.accept().await {
            let (mut released, redis) = (released.clone(), redis.clone());
            tokio::spawn(async move {
                if released.wait_for(|go| *go).await.is_err() {
                    return;
                }
                let Ok(mut answering) = TcpStream::connect(&redis).await else { return };
                let _ = tokio::io::copy_bidirectional(&mut asked, &mut answering).await;
            });
        }
    });
    (address, release)
}

#[tokio::test]
async fn the_clients_of_a_server_which_was_killed_are_let_in_by_the_one_which_starts_in_its_place() {
    use tokio::io::AsyncBufReadExt as _;
    const NAME: &str = "ws_socket_killed";
    const CLIENTS: usize = 30;
    // How long Redis answers nobody once the first server is gone : longer than a process waits for its first
    // connection to Redis, and than a registration is given to Redis again before its client is told.
    const STALL: Duration = Duration::from_secs(16);
    // The program the test kills : the first server, with an account, serves until it is killed.
    if std::env::var(KILLED_SERVER).is_ok_and(|name| name == NAME) {
        let Some(installed) = Installed::start(NAME, None).await else { return };
        let shop = installed.shop().await;
        let (_, token) = installed.api_user(shop, "app").await;
        let address = installed.running.address.to_string();
        let store = &installed.store;
        println!(
            "{TAKES_CLIENTS} {}",
            json!({ "address": address, "shop": shop.to_hex(), "token": token, "store": store })
        );
        std::future::pending::<()>().await;
    }
    let Some(redis) = services() else { return };
    let count = i64::try_from(CLIENTS).expect("a small number");
    // (A process which is killed leaves its temporary files : they are in a folder of this test, and go with it.)
    let temporary = tempfile::tempdir().expect("a temporary folder");
    let mut killed = tokio::process::Command::new(std::env::current_exe().expect("the program of the tests"))
        .args([
            "the_clients_of_a_server_which_was_killed_are_let_in_by_the_one_which_starts_in_its_place",
            "--exact",
            "--nocapture",
        ])
        .env(KILLED_SERVER, NAME)
        .env("TMPDIR", temporary.path())
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("the program of the first server starts");
    let mut said = tokio::io::BufReader::new(killed.stdout.take().expect("what it says")).lines();
    let first: Value = loop {
        let line = tokio::time::timeout(Duration::from_secs(60), said.next_line())
            .await
            .expect("said in time")
            .expect("read")
            .expect("a line before its end");
        if let Some(first) = line.strip_prefix(TAKES_CLIENTS) {
            break serde_json::from_str(first.trim()).expect("JSON");
        }
    };
    tokio::spawn(async move { while let Ok(Some(_)) = said.next_line().await {} });
    let address: SocketAddr = first["address"].as_str().and_then(|address| address.parse().ok()).expect("an address");
    let shop = first["shop"].as_str().expect("an account").to_owned();
    let token = first["token"].as_str().expect("a token").to_owned();
    // The store of the installation : the file of the killed server, which the one in its place opens.
    let store = first["store"].as_str().expect("the store of the installation").to_owned();
    let path = format!("/?x-am-authorization={token}");
    let tag_of = |registration: &Value| {
        let client = registration["wsClientId"].as_str().expect("the id of a client");
        client.get(8..18).expect("the id of a client names its process").to_owned()
    };
    // Redis is read beside the servers, as it is.
    let (reader, _root, _) = state_of(NAME, &redis, Some(&store)).await.expect("a reader of Redis");
    let registrations = async || am_core::kv::listed(&reader.core, &format!("AM:important:ws:cli:{shop}:*")).await;

    // Its clients : connected, registered, and told what the server is asked to tell.
    let mut sockets = Vec::with_capacity(CLIENTS);
    for _ in 0..CLIENTS {
        let mut socket = connect(&format!("ws://{address}{path}")).await;
        assert_eq!(next_json(&mut socket).await["type"], json!("CONNECTED"));
        let registration = registration(&mut socket, json!({ "getEventData": true }), Duration::from_secs(10)).await;
        sockets.push((socket, registration));
    }
    let killed_tag = tag_of(&sockets[0].1);
    assert_eq!(emits_on(address, &token, json!({ "round": 0 })).await, count);
    for (socket, registration) in &mut sockets {
        let told = json!({ "type": "NOTIFICATION", "response": { "eventId": registration["eventId"], "eventData": { "round": 0 } } });
        assert_eq!(next_json(socket).await, told);
    }

    // It is killed : its process ends where it is, its clients lose their connection without a close, and what it
    // kept of them stays in Redis.
    killed.kill().await.expect("killed");
    for (socket, _) in &mut sockets {
        let end = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                match socket.next().await {
                    Some(Ok(Message::Ping(_))) => {}
                    other => return other,
                }
            }
        })
        .await
        .expect("the connection ends");
        assert!(matches!(end, None | Some(Err(_))), "a server which is killed closes nobody : {end:?}");
    }
    let left = registrations().await;
    assert_eq!(left.len(), CLIENTS, "what the killed server kept of its clients : {left:?}");
    assert!(left.iter().all(|key| key.contains(&killed_tag)), "{left:?}");
    // Its word that it is alive lasts 45 seconds : the test does not wait for it to run out.
    am_core::kv::remove(&reader.core, &[am_core::ws::watch::alive_key(&killed_tag).as_str()]).await;

    // Redis answers nobody for a while, as it does when it takes back the channels of a killed server which held a
    // million clients (seconds), and the server which takes the place of the killed one starts meanwhile : on the
    // same installation, with the same server id.
    let (stalled, release) = stalled(&redis).await;
    let started = Instant::now();
    let Some(installed) = Installed::joins(NAME, &store, &stalled.to_string()).await else { return };
    let back = installed.running.address;
    // The clients come back, all at once : each is let in and registered.
    let mut coming = tokio::task::JoinSet::new();
    for _ in 0..CLIENTS {
        let url = format!("ws://{back}{path}");
        coming.spawn(async move {
            let mut socket = connect(&url).await;
            let connected = next_json_within(&mut socket, Duration::from_secs(60)).await;
            assert_eq!(connected["type"], json!("CONNECTED"));
            let registration =
                registration(&mut socket, json!({ "getEventData": true }), Duration::from_secs(60)).await;
            (socket, registration)
        });
    }
    // Redis answers again.
    tokio::time::sleep(STALL.saturating_sub(started.elapsed())).await;
    release.send_replace(true);
    let mut sockets = Vec::with_capacity(CLIENTS);
    while let Some(came) = coming.join_next().await {
        sockets.push(came.expect("let in and registered"));
    }
    let back_tag = tag_of(&sockets[0].1);
    assert_ne!(back_tag, killed_tag, "another process names its clients otherwise");

    // Redis keeps the registrations of the clients which came back, and nothing of what the killed server left.
    let ends: Vec<String> = sockets
        .iter()
        .map(|(_, registration)| {
            let (client, id) = (registration["wsClientId"].as_str(), registration["eventId"].as_str());
            format!(":{}:{}", client.expect("a client"), id.expect("an id"))
        })
        .collect();
    let started = Instant::now();
    loop {
        let kept = registrations().await;
        let processes = am_core::kv::members(&reader.core, am_core::ws::watch::PROCESSES).await;
        let theirs = kept.len() == CLIENTS && ends.iter().all(|end| kept.iter().any(|key| key.ends_with(end)));
        if theirs && !processes.contains(&killed_tag) {
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(40),
            "Redis keeps the {CLIENTS} clients which came back to {back_tag}, and nothing of {killed_tag} : {kept:?}, \
             processes {processes:?}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    // And each of them is told what the new server is asked to tell.
    assert_eq!(emits_on(back, &token, json!({ "round": 1 })).await, count);
    for (socket, registration) in &mut sockets {
        let told = json!({ "type": "NOTIFICATION", "response": { "eventId": registration["eventId"], "eventData": { "round": 1 } } });
        assert_eq!(next_json(socket).await, told);
    }
    drop(sockets);
    installed.ends().await;
    // The killed server left the folder of its store behind.
    if let Some(folder) = store.strip_prefix("sqlite:").and_then(|file| std::path::Path::new(file).parent()) {
        let _ = std::fs::remove_dir_all(folder);
    }
}
