//! What the tests which need a whole installation share : a server of a new installation, started in the process of
//! the test on a database of its own, and the admin panel as the requests it sends.
//!
//! Such a test needs what a server needs, so it only runs when the machine is said to have it :
//!
//! - `AM_TEST_MONGODB` : a MongoDB, the connection string of a scratch database : the databases of the instances of
//!   the accounts of the tests (each test adds its name to the name of a database, and removes it at the end);
//! - `AM_TEST_STORE` (optional) : the store of API Maker's data. A MongoDB with transactions (a replica set) : a
//!   scratch database of each test there. Without it, an embedded store (SQLite) in the folder of the test;
//! - `AM_TEST_REDIS` : `host:port` of a Redis;
//! - `AM_TEST_SANDBOX_DOCKER` : Docker, for the sandboxes of the accounts (code which is compiled when it is saved,
//!   the sandbox which is warmed after a pull). The settings of the items need none : the server runs them itself.
//!
//! `AM_LOG=info` shows what the server says.

#![allow(dead_code, reason = "each test uses a part")]
#![allow(clippy::print_stderr, reason = "says why a test did nothing")]
#![allow(clippy::expect_used, reason = "a test says what it expects")]

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use am_settings::{EnvMap, LoadOptions, RunMode, Settings};
use bytes::Bytes;
use http::Method;
use http_body_util::{BodyExt as _, Full};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

/// The token the server is started with : the requests of the test are the installation's own.
pub(crate) const TOKEN: &str = "git-round-trip-token";
/// What secrets travel encrypted with (`passCommunication`).
pub(crate) const COMMUNICATION: &str = "communication-of-the-git-test";
/// The key the tokens of the installation are signed with (`passJWT`) : the tickets of the encrypted channel of the
/// panel are sealed with it too.
pub(crate) const JWT: &str = "jwt-of-the-git-test";

/// What the machine has to have.
pub(crate) struct Needs {
    /// The MongoDB of the instances of the accounts (`AM_TEST_MONGODB`), the database of the test named.
    pub(crate) mongodb: String,
    /// The store of API Maker's data : a scratch database of `AM_TEST_STORE`, else (`None`) an embedded store in the
    /// folder of the installation ([`Installation::needs`]).
    pub(crate) store: Option<String>,
    redis_host: String,
    redis_port: u16,
}

pub(crate) fn needs(name: &str) -> Option<Needs> {
    let said = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    let (Some(mongodb), Some(redis), Some(_)) =
        (said("AM_TEST_MONGODB"), said("AM_TEST_REDIS"), said("AM_TEST_SANDBOX_DOCKER"))
    else {
        eprintln!("AM_TEST_MONGODB, AM_TEST_REDIS and AM_TEST_SANDBOX_DOCKER are not all set : skipped");
        return None;
    };
    if !Command::new("git").arg("--version").output().is_ok_and(|output| output.status.success()) {
        eprintln!("git is not on this machine : skipped");
        return None;
    }
    let (host, port) = redis.split_once(':')?;
    let store =
        said("AM_TEST_STORE").filter(|store| store.starts_with("mongodb")).map(|store| scratch_database(&store, name));
    Some(Needs {
        mongodb: scratch_database(&mongodb, name),
        store,
        redis_host: host.to_owned(),
        redis_port: port.parse().ok()?,
    })
}

/// A connection string with `_<name>` added to the name of its database.
pub(crate) fn scratch_database(connection: &str, name: &str) -> String {
    match connection.split_once('?') {
        Some((address, options)) => format!("{address}_{name}?{options}"),
        None => format!("{connection}_{name}"),
    }
}

pub(crate) fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git").args(args).current_dir(dir).output().expect("git runs");
    assert!(output.status.success(), "git {args:?} : {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// A bare repository with one commit on `main` (a push needs a branch to push to), in a folder `git http-backend`
/// serves.
pub(crate) fn seeded_repository(root: &Path) -> PathBuf {
    let served = root.join("served");
    let bare = served.join("account.git");
    std::fs::create_dir_all(&bare).expect("a folder");
    git(&bare, &["init", "--bare", "--initial-branch=main", "."]);
    git(&bare, &["config", "http.receivepack", "true"]);
    let work = root.join("seed");
    std::fs::create_dir_all(&work).expect("a folder");
    git(&work, &["init", "--initial-branch=main", "."]);
    std::fs::write(work.join("README.md"), "# The items of an account\n").expect("a file");
    git(&work, &["add", "."]);
    git(&work, &["-c", "user.name=Seed", "-c", "user.email=seed@example.com", "commit", "-m", "seed"]);
    git(&work, &["push", bare.to_str().expect("a path"), "main"]);
    served
}

/// Serves `git http-backend` for the repositories of a folder on a free port.
pub(crate) async fn serve_git(root: PathBuf) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let port = listener.local_addr().expect("an address").port();
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else { return };
            let root = root.clone();
            tokio::spawn(async move { Box::pin(answer_git(stream, &root)).await });
        }
    });
    port
}

async fn answer_git(mut stream: TcpStream, root: &Path) {
    let mut buffer = Vec::new();
    let mut chunk = [0_u8; 16384];
    let head_end = loop {
        let Ok(read) = stream.read(&mut chunk).await else { return };
        if read == 0 {
            return;
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(at) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break at;
        }
    };
    let head = String::from_utf8_lossy(&buffer[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (method, target) = (first.next().unwrap_or_default().to_owned(), first.next().unwrap_or_default().to_owned());
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(": ").map(|(name, value)| (name.to_lowercase(), value.to_owned())))
        .collect();
    let header =
        |name: &str| headers.iter().find(|(key, _)| key == name).map(|(_, value)| value.clone()).unwrap_or_default();
    let length: usize = header("content-length").parse().unwrap_or(0);
    let mut body = buffer[head_end + 4..].to_vec();
    while body.len() < length {
        let Ok(read) = stream.read(&mut chunk).await else { return };
        if read == 0 {
            return;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let mut child = tokio::process::Command::new("git")
        .arg("http-backend")
        .env("GIT_PROJECT_ROOT", root)
        .env("GIT_HTTP_EXPORT_ALL", "1")
        .env("REQUEST_METHOD", &method)
        .env("PATH_INFO", path)
        .env("QUERY_STRING", query)
        .env("CONTENT_TYPE", header("content-type"))
        .env("CONTENT_LENGTH", body.len().to_string())
        .env("HTTP_CONTENT_ENCODING", header("content-encoding"))
        .env("REMOTE_USER", "tester")
        .env("REMOTE_ADDR", "127.0.0.1")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        // What git says there stays out of the output the test runner shares with an IDE.
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("git http-backend");
    if let Some(mut input) = child.stdin.take() {
        let _ = input.write_all(&body).await;
    }
    let Ok(output) = child.wait_with_output().await else { return };
    let out = output.stdout;
    let cut = out
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|at| (at, 4))
        .or_else(|| out.windows(2).position(|window| window == b"\n\n").map(|at| (at, 2)));
    let (cgi_head, cgi_body) = match cut {
        Some((at, size)) => (String::from_utf8_lossy(&out[..at]).into_owned(), out[at + size..].to_vec()),
        None => (String::new(), out),
    };
    let mut status = "200 OK".to_owned();
    let mut answered = String::new();
    for line in cgi_head.lines() {
        if let Some(value) = line.strip_prefix("Status: ") {
            value.clone_into(&mut status);
        } else if !line.is_empty() {
            answered.push_str(line);
            answered.push_str("\r\n");
        }
    }
    let head =
        format!("HTTP/1.1 {status}\r\n{answered}Content-Length: {}\r\nConnection: close\r\n\r\n", cgi_body.len());
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(&cgi_body).await;
}

/// The folders a server keeps by its port, among the ones of the servers of this machine : what its runners write, the
/// sandboxes which are processes of this machine, the sockets of the ones which are containers.
struct FoldersOf(u16);

impl Drop for FoldersOf {
    fn drop(&mut self) {
        for name in ["server", "sandboxes", "links"] {
            let folder = std::env::temp_dir().join("api-maker").join(format!("{name}-{}", self.0));
            // What a runner started may outlive it for a moment and write there meanwhile : tried again.
            for _ in 0..50 {
                match std::fs::remove_dir_all(&folder) {
                    Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    _ => break,
                }
            }
        }
    }
}

/// The folders of the server on `port`, one the system gave the test, go when the thread of the test ends : its servers are
/// stopped then.
fn folders_go_with_the_test(port: u16) {
    thread_local! {
        static PORTS: RefCell<Vec<FoldersOf>> = const { RefCell::new(Vec::new()) };
    }
    PORTS.with_borrow_mut(|ports| {
        if ports.iter().all(|one| one.0 != port) {
            ports.push(FoldersOf(port));
        }
    });
}

/// The settings of a server of a new installation on `port`, in the folder `root`.
pub(crate) fn settings(needs: &Needs, root: &Path, port: u16, more: &[(&str, &str)]) -> Arc<Settings> {
    folders_go_with_the_test(port);
    let mut process_env: EnvMap = std::env::vars().filter(|(name, _)| !name.starts_with("am__")).collect();
    let redis = format!(r#"{{nodes: [{{port: {}, host: "{}", pass: ""}}]}}"#, needs.redis_port, needs.redis_host);
    let own = [
        ("am__dataStore", needs.store.clone().expect("the store of the installation")),
        ("am__passCommunication", COMMUNICATION.to_owned()),
        ("am__passJWT", JWT.to_owned()),
        ("am__passDBEncryptDecrypt", "0123456789abcdef0123456789abcdef".to_owned()),
        ("am__redisInternal", redis),
        ("am__port", port.to_string()),
        ("am__BE_HOST_PORT", format!("http://__ip_address__:{port}")),
        ("am__logs__enableLogs", "false".to_owned()),
        // The sandboxes and the events of this server are its own : another server of the machine does not see them.
        ("uniqueServerId", "AM_GIT_TEST".to_owned()),
        ("uniqueProcessId", format!("AM_GIT_TEST_{port}")),
        ("isMaster", "false".to_owned()),
    ];
    for (name, value) in own {
        process_env.insert(name.to_owned(), value);
    }
    for (name, value) in more {
        process_env.insert((*name).to_owned(), (*value).to_owned());
    }
    // The program of the sandboxes built for development (scripts/dev/sandbox-agent.sh), when it is there :
    // without it the server builds one itself.
    let target = if cfg!(target_arch = "aarch64") { "aarch64-unknown-linux-musl" } else { "x86_64-unknown-linux-musl" };
    let agent = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../target/{target}/release/am_agent"));
    if agent.is_file() {
        process_env.entry("AM_SANDBOX_AGENT".to_owned()).or_insert_with(|| agent.to_string_lossy().into_owned());
    }
    let args = vec![format!("--ACCESS_TOKEN={TOKEN}")];
    let options = LoadOptions { app_root: root.to_path_buf(), args, process_env, run_mode: RunMode::ApiMaker };
    Arc::new(Settings::load(options).expect("the settings load"))
}

/// A server which runs in this process, on a thread and a runtime of its own; stopped when the value goes.
pub(crate) struct Running {
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<Result<(), String>>>,
}

impl Running {
    pub(crate) fn start(settings: Arc<Settings>) -> Self {
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        // The stacks of the server's own threads (`main.rs`) : a call the server makes inside a call, built without
        // optimisation, takes more than the 2 MiB a thread has unless it is told.
        let thread = std::thread::Builder::new()
            .name("git-test-server".to_owned())
            .stack_size(am_server::WORKER_STACK)
            .spawn(move || -> Result<(), String> {
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .thread_stack_size(am_server::WORKER_STACK)
                    .build()
                    .map_err(|error| error.to_string())?;
                let stop = async move {
                    let _ = stopped.await;
                };
                runtime.block_on(am_server::boot::serve(settings, stop)).map(|_| ()).map_err(|error| error.to_string())
            })
            .expect("a thread");
        Self { stop: Some(stop), thread: Some(thread) }
    }

    /// Why the server ended, when it did.
    pub(crate) fn ended(&mut self) -> Option<String> {
        if !self.thread.as_ref().is_some_and(std::thread::JoinHandle::is_finished) {
            return None;
        }
        Some(match self.thread.take().map(std::thread::JoinHandle::join) {
            Some(Ok(Err(error))) => error,
            _ => "the server ended".to_owned(),
        })
    }
}

impl Running {
    /// Stops the server and waits for its end.
    pub(crate) fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The admin panel, as the requests it sends : with the token of the process.
pub(crate) struct Panel {
    base: String,
    client: Client<HttpConnector, Full<Bytes>>,
}

impl Panel {
    pub(crate) fn new(port: u16) -> Self {
        Self { base: format!("http://127.0.0.1:{port}"), client: Client::builder(TokioExecutor::new()).build_http() }
    }

    /// The status and the answer of a request, with the token of the process.
    pub(crate) async fn ask(&self, method: Method, path: &str, body: Option<&Value>) -> (u16, Value) {
        self.ask_as(Some(TOKEN), method, path, body).await
    }

    /// The status and the answer of a request of who has a token : a person of the panel, or nobody.
    pub(crate) async fn ask_as(
        &self,
        token: Option<&str>,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> (u16, Value) {
        let bytes = body.map(|body| serde_json::to_vec(body).expect("JSON")).unwrap_or_default();
        self.sent(token, method, path, "application/json", bytes).await
    }

    /// The status and the answer of a form of several parts with one file (in the field `files`), sent by who has a
    /// token, or by nobody.
    pub(crate) async fn upload_as(
        &self,
        token: Option<&str>,
        path: &str,
        file_name: &str,
        content: &str,
    ) -> (u16, Value) {
        let form = format!(
            "--form\r\ncontent-disposition: form-data; name=\"files\"; filename=\"{file_name}\"\r\ncontent-type: application/octet-stream\r\n\r\n{content}\r\n--form--\r\n"
        );
        self.sent(token, Method::POST, path, "multipart/form-data; boundary=form", form.into_bytes()).await
    }

    /// The status and the answer of a form of several parts ([`form_of`]), sent by who has a token, or by nobody.
    pub(crate) async fn form_as(
        &self,
        token: Option<&str>,
        path: &str,
        fields: &[(&str, &str)],
        file: Option<(&str, &[u8])>,
    ) -> (u16, Value) {
        self.sent(token, Method::POST, path, FORM_KIND, form_of(fields, file)).await
    }

    /// The status and the answer of a request of an outside caller : its own headers (`x-am-authorization`…), without
    /// the token of the process.
    pub(crate) async fn ask_with(
        &self,
        method: Method,
        path: &str,
        headers: &[(&str, &str)],
        body: Option<&Value>,
    ) -> (u16, Value) {
        let bytes = body.map(|body| serde_json::to_vec(body).expect("JSON")).unwrap_or_default();
        let mut request = http::Request::builder()
            .method(method)
            .uri(format!("{}{path}", self.base))
            .header("content-type", "application/json");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let request = request.body(Full::new(Bytes::from(bytes))).expect("a request");
        let response = self.client.request(request).await.expect("the server answers");
        let status = response.status().as_u16();
        let bytes = response.into_body().collect().await.expect("a body").to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    async fn sent(&self, token: Option<&str>, method: Method, path: &str, kind: &str, bytes: Vec<u8>) -> (u16, Value) {
        let mut request =
            http::Request::builder().method(method).uri(format!("{}{path}", self.base)).header("content-type", kind);
        if let Some(token) = token {
            request = request.header("authorization", token);
        }
        let request = request.body(Full::new(Bytes::from(bytes))).expect("a request");
        let response = self.client.request(request).await.expect("the server answers");
        let status = response.status().as_u16();
        let bytes = response.into_body().collect().await.expect("a body").to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    /// The data of a request which has to work.
    pub(crate) async fn data(&self, method: Method, path: &str, body: Option<&Value>) -> Value {
        let (status, mut answer) = self.ask(method.clone(), path, body).await;
        assert!(status == 200 && answer["success"] == json!(true), "{method} {path} : {status} {}", short(&answer));
        answer["data"].take()
    }

    /// The rows of a model of an account, in the order of their names.
    pub(crate) async fn rows(&self, model: &str, user: &str) -> Vec<Value> {
        let body = json!({ "find": { "user": user }, "limit": 100_000 });
        let found = self.data(Method::POST, &format!("/api/sites/{model}/query"), Some(&body)).await;
        found.as_array().cloned().unwrap_or_default()
    }

    /// The instance `mongodb` of an account, reading `common.connectionString.mongodb` of its default secret : a new
    /// account gets no instance, the tests which use this one make it.
    pub(crate) async fn mongodb_instance(&self, user: &str) {
        let instance = json!({
            "user": user, "name": "mongodb", "type": "MONGO_DB", "connectionString": "common.connectionString.mongodb",
            "connectionStringSandbox": "common.connectionString.mongodb", "maxPoolConnections": 10, "active": true,
        });
        self.data(Method::POST, "/api/sites/instances", Some(&instance)).await;
    }

    /// The items the default data of a database gave an account, on its instance `mongodb` (made here too) : an event,
    /// a migration script, a schema, and a hook of the instance, of a database and of a collection. A new account gets none of
    /// them, the tests which need items of these kinds make them.
    pub(crate) async fn sample_items(&self, user: &str) {
        self.mongodb_instance(user).await;
        let code = "import * as T from 'types';\nasync function main(g: T.IAMGlobal) {\n    return 1;\n}\nmodule.exports = main;";
        let hook = |name: &str| json!([{ "_id": bson::oid::ObjectId::new().to_hex(), "name": name, "isActive": false, "runOnNativeProcess": false, "hookCode": code }]);
        let items = [
            (
                "am-events",
                json!({ "name": "Sample event", "isAutomaticallyTriggerOnApiHit": false, "triggerOnApis": [], "active": true, "eventListeners": [{ "name": "All Events", "runOnNativeProcess": false, "id": 1, "apiCodeStr": code }] }),
            ),
            (
                "databases-migration",
                json!({ "name": "mongodb_sample_migration", "label": "Sample data migration", "dbMigrationScriptCode": code, "order": 1, "isScriptExecutedCalculated": true, "dbMigrationTimeoutInMinutes": 10, "active": true }),
            ),
            (
                "schemas",
                json!({ "guid": uuid::Uuid::new_v4().to_string(), "instanceName": "mongodb", "databaseName": "shop", "collectionName": "orders", "active": true, "propertiesCode": "import { EType, ISchemaType, ISchemaProperty } from 'types';\n\nconst schema: ISchemaType = {\n    _id: <ISchemaProperty>{\n        __type: EType.objectId,\n        isPrimaryKey: true,\n    },\n};\n\nmodule.exports = { schema };" }),
            ),
            (
                "instance-hooks",
                json!({ "instanceName": "mongodb", "preHooks": hook("restrictToOwnerInstance"), "postHooks": [] }),
            ),
            (
                "database-hooks",
                json!({ "instanceName": "mongodb", "databaseName": "shop", "preHooks": hook("restrictToOwnerDatabase"), "postHooks": [] }),
            ),
            (
                "collection-hooks",
                json!({ "instanceName": "mongodb", "databaseName": "shop", "collectionName": "orders", "preHooks": hook("restrictToOwnerOrders"), "postHooks": [] }),
            ),
        ];
        for (model, mut item) in items {
            item["user"] = json!(user);
            self.data(Method::POST, &format!("/api/sites/{model}"), Some(&item)).await;
        }
    }

    /// A route of the Git page.
    pub(crate) async fn git(&self, api_path: &str, name: &str, body: &Value) -> (u16, Value) {
        self.ask(Method::POST, &format!("/api/sites/git/{api_path}/{name}"), Some(body)).await
    }
}

/// A request inside the encrypted channel of the admin panel (`/api/secure/request`), as its page of API testing sends
/// one : in a session of its own (a new key, its ticket sealed with the key of the tokens of the installation), with
/// `token` as its `authorization` (the panel sends the token of its administrator there). The status and the answer
/// inside the sealed answer.
pub(crate) async fn through_the_panel(
    port: u16,
    method: Method,
    path: &str,
    headers: &[(&str, &str)],
    token: Option<&str>,
    body: Option<&Value>,
) -> (u16, Value) {
    use am_crypto::channel::{NONCE_LEN, SessionKey, Tickets};

    let mut bytes = [0_u8; 32];
    bytes[..16].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    bytes[16..].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    let key = SessionKey::from_bytes(bytes).expect("a key");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("a clock");
    let ticket = Tickets::new(JWT.as_bytes()).expect("tickets").issue(&key, now.as_secs() + 600).expect("a ticket");
    let mut sent = serde_json::Map::new();
    sent.insert("content-type".to_owned(), json!("application/json"));
    if let Some(token) = token {
        sent.insert("authorization".to_owned(), json!(token));
    }
    for (name, value) in headers {
        sent.insert((*name).to_owned(), json!(value));
    }
    // The first request of its session : its place is 1, its time the one of now.
    let millis = u64::try_from(now.as_millis()).expect("a time");
    let head = json!({ "m": method.as_str(), "u": path, "h": sent, "t": millis, "c": 1 }).to_string().into_bytes();
    let mut plain = u32::try_from(head.len()).expect("a short head").to_be_bytes().to_vec();
    plain.extend_from_slice(&head);
    plain.extend_from_slice(&body.map(|body| serde_json::to_vec(body).expect("JSON")).unwrap_or_default());
    let sealed = key.seal(b"am-sc1 request", &plain).expect("sealed");

    let client: Client<HttpConnector, Full<Bytes>> = Client::builder(TokioExecutor::new()).build_http();
    let request = http::Request::builder()
        .method(Method::POST)
        .uri(format!("http://127.0.0.1:{port}/api/secure/request"))
        .header("content-type", "application/octet-stream")
        .header("x-am-secure", ticket)
        .body(Full::new(Bytes::from(sealed.clone())))
        .expect("a request");
    let response = client.request(request).await.expect("the server answers");
    let refused =
        response.headers().get("x-am-secure-error").map(|error| error.to_str().unwrap_or_default().to_owned());
    let status = response.status().as_u16();
    let answer = response.into_body().collect().await.expect("a body").to_bytes().to_vec();
    assert!(refused.is_none() && status == 200, "the channel refused the request : {status} {refused:?}");
    // The answer names the nonce of its request.
    let mut aad = b"am-sc1 response".to_vec();
    aad.extend_from_slice(&sealed[..NONCE_LEN]);
    let opened = key.open(&aad, answer).expect("the answer opens with the key of the session").plain;
    let length = usize::try_from(u32::from_be_bytes([opened[0], opened[1], opened[2], opened[3]])).expect("a length");
    let head: Value = serde_json::from_slice(&opened[4..4 + length]).expect("a head");
    let status = u16::try_from(head["s"].as_u64().expect("a status")).expect("a status of HTTP");
    (status, serde_json::from_slice(&opened[4 + length..]).unwrap_or(Value::Null))
}

/// The type of a form of [`form_of`].
pub(crate) const FORM_KIND: &str = "multipart/form-data; boundary=form";

/// A form of several parts : its fields, then a file of bytes (in the field `files`).
pub(crate) fn form_of(fields: &[(&str, &str)], file: Option<(&str, &[u8])>) -> Vec<u8> {
    let mut form = Vec::new();
    for (name, value) in fields {
        form.extend(format!("--form\r\ncontent-disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").bytes());
    }
    if let Some((file_name, content)) = file {
        form.extend(
            format!(
                "--form\r\ncontent-disposition: form-data; name=\"files\"; filename=\"{file_name}\"\r\ncontent-type: application/octet-stream\r\n\r\n"
            )
            .bytes(),
        );
        form.extend_from_slice(content);
        form.extend(b"\r\n");
    }
    form.extend(b"--form--\r\n");
    form
}

/// The start of an answer : enough to say what went wrong.
pub(crate) fn short(value: &Value) -> String {
    let text = value.to_string();
    text.chars().take(1500).collect()
}

/// What a secret is sent as : encrypted for the way.
pub(crate) fn for_the_way(plain: &str) -> String {
    am_crypto::passphrase::encrypt(am_crypto::passphrase::Cipher::Aes, plain, COMMUNICATION).expect("encrypted")
}

/// A new installation : a server on an empty database of its own, and the admin panel.
pub(crate) struct Installation {
    /// The store of the installation, for what a test checks or prepares behind the back of the server.
    pub(crate) store: am_meta::MetaStore,
    /// Where the store of the installation is (`am__dataStore`).
    pub(crate) store_url: String,
    /// A folder of the test : the folder the server runs in is `app` in it.
    pub(crate) folder: tempfile::TempDir,
    pub(crate) server: Running,
    pub(crate) panel: Panel,
    pub(crate) port: u16,
}

impl Installation {
    /// Starts the server of a new installation whose database is the scratch database with `name` added to its name.
    /// `None` when the machine does not have what a server needs : the test then does nothing.
    pub(crate) async fn start(name: &str, more: &[(&str, &str)]) -> Option<Self> {
        let mut needs = needs(name)?;
        // What the server says is shown when `AM_LOG` names what to show (`AM_LOG=info`).
        if let Ok(filter) = tracing_subscriber::EnvFilter::try_from_env("AM_LOG") {
            let _ = tracing_subscriber::fmt().with_env_filter(filter).with_writer(std::io::stderr).try_init();
        }
        let folder = tempfile::tempdir().expect("a temporary folder");
        let store_url = needs
            .store
            .clone()
            .unwrap_or_else(|| format!("sqlite:{}", folder.path().join("data").join("api_maker.db").display()));
        needs.store = Some(store_url.clone());
        let options = am_internal_db::StoreOptions { create: true, ..am_internal_db::StoreOptions::default() };
        let store =
            am_meta::MetaStore::connect(&store_url, &options).await.expect("a store URL which names a database");
        store.database().drop().await.expect("the scratch database is emptied");
        let port = TcpListener::bind("127.0.0.1:0").await.expect("a port").local_addr().expect("an address").port();
        let app_root = folder.path().join("app");
        std::fs::create_dir_all(&app_root).expect("a folder");
        let mut server = Running::start(settings(&needs, &app_root, port, more));
        let started = Instant::now();
        while TcpStream::connect(("127.0.0.1", port)).await.is_err() {
            if let Some(why) = server.ended() {
                panic!("the server did not start : {why}");
            }
            assert!(started.elapsed() < Duration::from_secs(120), "the server did not answer within two minutes");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        Some(Self { store, store_url, folder, server, panel: Panel::new(port), port })
    }

    /// What another server of the installation needs : the same store.
    pub(crate) fn needs(&self, name: &str) -> Needs {
        let mut needs = needs(name).expect("what the server needs, as when it started");
        needs.store = Some(self.store_url.clone());
        needs
    }

    /// The MongoDB of the instances of the tests (`AM_TEST_MONGODB`).
    pub(crate) async fn mongodb(&self) -> mongodb::Client {
        let server = std::env::var("AM_TEST_MONGODB").expect("AM_TEST_MONGODB");
        mongodb::Client::with_uri_str(&server).await.expect("a client of the MongoDB of the instances")
    }

    /// Stops the server and starts it again, on the same database, folder and port : a later start of the
    /// installation. `name` is the one it was started with.
    pub(crate) async fn restart(&mut self, name: &str, more: &[(&str, &str)]) {
        let needs = self.needs(name);
        self.server.stop();
        let app_root = self.folder.path().join("app");
        self.server = Running::start(settings(&needs, &app_root, self.port, more));
        let started = Instant::now();
        while TcpStream::connect(("127.0.0.1", self.port)).await.is_err() {
            if let Some(why) = self.server.ended() {
                panic!("the server did not start again : {why}");
            }
            assert!(started.elapsed() < Duration::from_secs(120), "the server did not answer within two minutes");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// The first administrator of the installation, once it has everything a new account gets : the last of it is the
    /// utility class of the sample data.
    pub(crate) async fn first_admin(&mut self) -> Value {
        let started = Instant::now();
        loop {
            if let Some(why) = self.server.ended() {
                panic!("the server ended before its first administrator was made : {why}");
            }
            let (_, found) = self
                .panel
                .ask(Method::POST, "/api/sites/users/query", Some(&json!({ "find": { "userType": "ADMIN" } })))
                .await;
            if let Some(person) = found["data"].as_array().and_then(|people| people.first()).cloned()
                && !self.panel.rows("utility-classes", person["_id"].as_str().unwrap_or_default()).await.is_empty()
            {
                return person;
            }
            assert!(
                started.elapsed() < Duration::from_secs(900),
                "the first administrator and its items : not within 15 minutes"
            );
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    /// The root user of the installation.
    pub(crate) async fn root(&self) -> Value {
        let started = Instant::now();
        loop {
            let (_, found) = self
                .panel
                .ask(Method::POST, "/api/sites/users/query", Some(&json!({ "find": { "userType": "ROOT" } })))
                .await;
            if let Some(person) = found["data"].as_array().and_then(|people| people.first()).cloned() {
                return person;
            }
            assert!(started.elapsed() < Duration::from_secs(60), "the root user was not made within a minute");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Stops the server and removes the database of the installation.
    pub(crate) async fn end(self) {
        let Self { store, server, folder, .. } = self;
        drop(server);
        store.database().drop().await.expect("the scratch database is removed");
        drop(folder);
    }
}
