//! The server over real sockets : what a client sees.

#![expect(clippy::expect_used, reason = "test helpers state what they expect, like the tests themselves")]

use std::cell::RefCell;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use am_meta::MetaStore;
use am_server::{AppState, Server};
use am_settings::{EnvMap, LoadOptions, RunMode, Settings};
use bytes::Bytes;
use http::header::{CONNECTION, CONTENT_TYPE};
use http::{HeaderMap, Method, Request, StatusCode};
use http_body_util::{BodyExt as _, Full};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use tokio::sync::oneshot;

/// A server on a free port, stopped when the value is dropped.
struct Running {
    address: SocketAddr,
    _stop: oneshot::Sender<()>,
}

fn settings() -> Arc<Settings> {
    settings_with(&[])
}

/// The settings of the tests, with more of them. The folder they name goes when the thread of the test ends, once its
/// server is gone (which makes the folder of the uploads in it). A test which looks at that folder has one of its own
/// ([`settings_in`]).
fn settings_with(more: &[(&str, &str)]) -> Arc<Settings> {
    thread_local! {
        static ROOTS: RefCell<Vec<tempfile::TempDir>> = const { RefCell::new(Vec::new()) };
    }
    let root = tempfile::tempdir().expect("temporary folder");
    let settings = settings_in(root.path(), more);
    ROOTS.with_borrow_mut(|roots| roots.push(root));
    settings
}

/// The settings of the tests, with more of them, for a server which runs in `root`.
fn settings_in(root: &std::path::Path, more: &[(&str, &str)]) -> Arc<Settings> {
    let process_env: EnvMap = [
        ("am__dataStore", "sqlite::memory:"),
        ("am__passCommunication", "communication"),
        ("am__passJWT", "jwt"),
        ("am__passDBEncryptDecrypt", "db"),
        ("am__redisInternal", r#"{nodes: [{port: 6379, host: "127.0.0.1", pass: ""}]}"#),
    ]
    .into_iter()
    .chain(more.iter().copied())
    .map(|(name, value)| (name.to_owned(), value.to_owned()))
    .collect();
    let options =
        LoadOptions { app_root: root.to_path_buf(), args: Vec::new(), process_env, run_mode: RunMode::ApiMaker };
    Arc::new(Settings::load(options).expect("settings load"))
}

/// A store in memory : nothing these tests ask for reads API Maker's own data.
async fn meta() -> Arc<MetaStore> {
    Arc::new(
        MetaStore::connect("sqlite::memory:", &am_internal_db::StoreOptions::default())
            .await
            .expect("a valid connection string"),
    )
}

async fn start() -> Running {
    start_with(settings()).await
}

async fn start_with(settings: Arc<Settings>) -> Running {
    start_taking(settings, None).await
}

/// A server which takes of its requests what `intake` says, where one is given.
async fn start_taking(settings: Arc<Settings>, intake: Option<am_server::intake::Intake>) -> Running {
    let mut state = AppState::new(settings, meta().await);
    if let Some(intake) = intake {
        state.intake = intake;
    }
    let state = Arc::new(state);
    let server = Server::bind_to(state, SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).expect("a free port binds");
    let address = server.local_addr().expect("bound address");
    let (stop, stopped) = oneshot::channel::<()>();
    tokio::spawn(server.serve(async move {
        let _ = stopped.await;
    }));
    Running { address, _stop: stop }
}

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: String,
}

async fn send(address: SocketAddr, method: Method, path: &str, headers: &[(&str, &str)], body: &'static str) -> Answer {
    let client: Client<HttpConnector, Full<Bytes>> = Client::builder(TokioExecutor::new()).build_http();
    let mut request = Request::builder().method(method).uri(format!("http://{address}{path}"));
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let request = request.body(Full::new(Bytes::from_static(body.as_bytes()))).expect("request builds");
    let response = client.request(request).await.expect("the server answers");
    let (parts, body) = response.into_parts();
    let body = body.collect().await.expect("body reads").to_bytes();
    Answer { status: parts.status, headers: parts.headers, body: String::from_utf8(body.to_vec()).expect("utf-8") }
}

fn assert_common_headers(answer: &Answer) {
    assert_eq!(answer.headers["access-control-allow-origin"], "*");
    assert_eq!(answer.headers["access-control-expose-headers"], "*");
    assert_eq!(answer.headers[CONNECTION], "keep-alive");
    assert_eq!(answer.headers["keep-alive"], "timeout=72");
    assert!(answer.headers.contains_key("date"));
}

#[tokio::test]
async fn ping() {
    let server = start().await;
    for path in ["/ping", "/ping/"] {
        let answer = send(server.address, Method::GET, path, &[], "").await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(answer.body, r#"{"ping":"pong"}"#);
        assert_eq!(answer.headers[CONTENT_TYPE], "application/json; charset=utf-8");
        assert_eq!(answer.headers["content-length"], "15");
        assert_common_headers(&answer);
    }
}

#[tokio::test]
async fn head_ping_has_the_headers_of_get_and_no_body() {
    let server = start().await;
    let answer = send(server.address, Method::HEAD, "/ping", &[], "").await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.headers["content-length"], "15");
    assert_eq!(answer.body, "");
}

#[tokio::test]
async fn options_is_a_preflight_on_every_url() {
    let server = start().await;
    let answer = send(
        server.address,
        Method::OPTIONS,
        "/api/sites/users",
        &[("origin", "http://localhost:4626"), ("access-control-request-headers", "content-type,x-am-authorization")],
        "",
    )
    .await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT);
    assert_eq!(answer.headers["access-control-allow-methods"], "GET, HEAD, POST, PUT, PATCH, DELETE, OPTIONS");
    assert_eq!(answer.headers["access-control-allow-headers"], "content-type,x-am-authorization");
    assert_eq!(answer.headers["vary"], "Access-Control-Request-Headers");
    assert_eq!(answer.body, "");
    assert_common_headers(&answer);
}

#[tokio::test]
async fn unknown_urls_are_not_found() {
    let server = start().await;

    let answer = send(server.address, Method::GET, "/api/nothing-here", &[], "").await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    assert_eq!(
        answer.body,
        r#"{"success":false,"statusCode":404,"data":null,"errors":[{"message":"API not found.","code":404}],"stackTraceErrors":[]}"#
    );
    assert_common_headers(&answer);

    let answer =
        send(server.address, Method::POST, "/api/nothing-here", &[("content-type", "application/json")], "{}").await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    assert_eq!(
        answer.body,
        r#"{"success":false,"statusCode":404,"data":null,"errors":[{"message":"Method not allowed.","code":404}],"stackTraceErrors":[]}"#
    );
}

/// A form of several parts with one file, in the field the page of the updates takes its package from.
const FORM: &str = "--form\r\ncontent-disposition: form-data; name=\"files\"; filename=\"package.tgz\"\r\ncontent-type: application/gzip\r\n\r\nno package\r\n--form--\r\n";

#[tokio::test]
async fn a_form_of_a_caller_a_page_does_not_let_through_is_not_written() {
    let root = tempfile::tempdir().expect("temporary folder");
    let settings = settings_in(root.path(), &[]);
    let uploads = am_core::files::folder_of(&settings.app_root);
    let server = start_with(Arc::clone(&settings)).await;
    let form = ("content-type", "multipart/form-data; boundary=form");
    // Nobody, then somebody whose token is none of the admin panel.
    for (headers, message) in [
        (vec![form], "Please provide 'authorization' header."),
        (
            vec![form, ("authorization", "no token of the panel")],
            "Please provide valid 'authorization' header. Provided token might be expired.",
        ),
    ] {
        let answer =
            send(server.address, Method::POST, "/api/sites/instances/any/deploy-api-maker", &headers, FORM).await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED, "{}", answer.body);
        assert!(answer.body.contains(message), "{}", answer.body);
    }
    let written = std::fs::read_dir(&uploads).map_or(0, Iterator::count);
    assert_eq!(written, 0, "the file of a form is written for a caller of the page only : {}", uploads.display());
}

/// [`raw`], for a request the server reads whole and answers on a connection it keeps : the request asks for the
/// connection to end with its answer.
async fn raw_then_close(address: SocketAddr, request: Vec<u8>) -> (String, String) {
    let text = String::from_utf8(request).expect("a request which is text");
    let (first, rest) = text.split_once("\r\n").expect("a request line");
    raw(address, format!("{first}\r\nconnection: close\r\n{rest}").into_bytes()).await
}

/// What the server answers a request written byte by byte : its status line with its headers, and its body.
async fn raw(address: SocketAddr, request: Vec<u8>) -> (String, String) {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    let mut stream = tokio::net::TcpStream::connect(address).await.expect("the server takes the connection");
    // The server may answer, and close, before it took everything.
    let _ = stream.write_all(&request).await;
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer).await;
    let answer = String::from_utf8_lossy(&answer).into_owned();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap_or((answer.as_str(), ""));
    (head.to_owned(), body.to_owned())
}

#[tokio::test]
async fn a_body_longer_than_the_limit_is_refused_and_not_kept() {
    let server = start_with(settings_with(&[("am__bodyLimit", "1000")])).await;
    let refused = r#"{"success":false,"statusCode":500,"data":null,"errors":[{"code":"FST_ERR_CTP_BODY_TOO_LARGE","name":"FastifyError","statusCode":413,"message":"Request body is too large","stack":"FastifyError: Request body is too large"}],"stackTraceErrors":[]}"#;
    let head = "POST /api/custom-api/any/orders HTTP/1.1\r\nhost: test\r\ncontent-type: application/json\r\n";

    // A body which says its length : refused before a byte of it is read (none is sent here). The connection ends
    // with the answer, which has the headers every answer has.
    let (answered, body) = raw(server.address, format!("{head}content-length: 1001\r\n\r\n").into_bytes()).await;
    assert!(answered.starts_with("HTTP/1.1 500 Internal Server Error\r\n"), "{answered}");
    assert!(
        answered.contains("\r\nconnection: close") && answered.contains("\r\naccess-control-allow-origin: *"),
        "{answered}"
    );
    assert_eq!(body, refused);
    // A length nobody could keep in memory : the same answer, at once.
    let (answered, body) =
        raw(server.address, format!("{head}content-length: 99999999999999\r\n\r\n").into_bytes()).await;
    assert!(answered.starts_with("HTTP/1.1 500 "), "{answered}");
    assert_eq!(body, refused);

    // A body which does not say its length (it comes in chunks) : refused at the byte which is one too many.
    let mut chunked = format!("{head}transfer-encoding: chunked\r\n\r\n").into_bytes();
    for _ in 0..40 {
        chunked.extend_from_slice(format!("40\r\n{}\r\n", "a".repeat(64)).as_bytes());
    }
    chunked.extend_from_slice(b"0\r\n\r\n");
    let (answered, body) = raw(server.address, chunked).await;
    assert!(answered.starts_with("HTTP/1.1 500 "), "{answered}");
    assert_eq!(body, refused);

    // The server goes on.
    assert_eq!(send(server.address, Method::GET, "/ping", &[], "").await.status, StatusCode::OK);
}

/// A form of several parts with these files (a field and a content each), of the boundary `form`.
fn form_of(files: &[(&str, &str)]) -> String {
    let mut form = String::new();
    for (field, content) in files {
        form.push_str(&format!(
            "--form\r\ncontent-disposition: form-data; name=\"{field}\"; filename=\"a.txt\"\r\n\
             content-type: text/plain\r\n\r\n{content}\r\n"
        ));
    }
    form.push_str("--form--\r\n");
    form
}

/// A body written in chunks of 512 bytes : it does not say its length.
fn chunked(body: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for chunk in body.as_bytes().chunks(512) {
        out.extend_from_slice(format!("{:x}\r\n", chunk.len()).as_bytes());
        out.extend_from_slice(chunk);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b"0\r\n\r\n");
    out
}

#[tokio::test]
async fn a_form_which_is_more_than_a_form_may_be_is_refused_and_leaves_no_file() {
    let root = tempfile::tempdir().expect("temporary folder");
    let settings = settings_in(
        root.path(),
        &[("am__uploadLimit", "4000"), ("am__uploadMaxFiles", "2"), ("am__bodyLimit", "1000")],
    );
    let uploads = am_core::files::folder_of(&settings.app_root);
    let left = || std::fs::read_dir(&uploads).map_or(0, Iterator::count);
    let server = start_with(Arc::clone(&settings)).await;
    let too_large = r#"{"success":false,"statusCode":500,"data":null,"errors":[{"code":"FST_ERR_CTP_BODY_TOO_LARGE","name":"FastifyError","statusCode":413,"message":"Request body is too large","stack":"FastifyError: Request body is too large"}],"stackTraceErrors":[]}"#;
    let head = "POST /api/custom-api/any/orders HTTP/1.1\r\nhost: test\r\ncontent-type: multipart/form-data; boundary=form\r\n";

    // A form which says it is longer than a form may be : refused before a byte of it is read. A form is not held
    // to the limit of a body which is kept in memory : it has one of its own.
    let (answered, body) = raw(server.address, format!("{head}content-length: 4001\r\n\r\n").into_bytes()).await;
    assert!(answered.starts_with("HTTP/1.1 500 ") && answered.contains("\r\nconnection: close"), "{answered}");
    assert_eq!(body, too_large);

    // One which does not say its length : refused while its second file arrives, and the first one, which was
    // written, is removed.
    let long = form_of(&[("files", "first"), ("files1", &"x".repeat(6000))]);
    let mut request = format!("{head}transfer-encoding: chunked\r\n\r\n").into_bytes();
    request.extend_from_slice(&chunked(&long));
    let (answered, body) = raw(server.address, request).await;
    assert!(answered.starts_with("HTTP/1.1 500 "), "{answered}");
    assert_eq!(body, too_large);
    assert_eq!(left(), 0, "{}", uploads.display());

    // More files than a form may have : the answer of multer, and nothing of the form is left.
    let many = form_of(&[("files", "1"), ("files1", "2"), ("files2", "3")]);
    let request = format!("{head}content-length: {}\r\n\r\n{many}", many.len()).into_bytes();
    let (answered, body) = raw_then_close(server.address, request).await;
    assert!(answered.starts_with("HTTP/1.1 400 "), "{answered}");
    assert!(body.contains(r#""systemMessage":"Too many files""#), "{body}");
    assert_eq!(left(), 0, "{}", uploads.display());

    // A file in a field files are not sent in, after one which was written.
    let other = form_of(&[("files", "1"), ("attachment", "2")]);
    let request = format!("{head}content-length: {}\r\n\r\n{other}", other.len()).into_bytes();
    let (answered, body) = raw_then_close(server.address, request).await;
    assert!(answered.starts_with("HTTP/1.1 400 "), "{answered}");
    assert!(body.contains(r#""systemMessage":"Unexpected field""#), "{body}");
    assert_eq!(left(), 0, "{}", uploads.display());

    // A form for an API which reads no files is thrown away as it arrives, and has the limit of a form too.
    let head = "POST /api/gen/any/mongodb/shop/orders/query HTTP/1.1\r\nhost: test\r\ncontent-type: multipart/form-data; boundary=form\r\n";
    let mut request = format!("{head}transfer-encoding: chunked\r\n\r\n").into_bytes();
    request.extend_from_slice(&chunked(&long));
    let (answered, body) = raw(server.address, request).await;
    assert!(answered.starts_with("HTTP/1.1 500 "), "{answered}");
    assert_eq!(body, too_large);
    assert_eq!(left(), 0, "{}", uploads.display());

    // The server goes on.
    assert_eq!(send(server.address, Method::GET, "/ping", &[], "").await.status, StatusCode::OK);
}

#[tokio::test]
async fn a_body_which_does_not_arrive_in_time_is_answered_408_and_its_connection_ends() {
    use am_server::intake::Intake;
    use std::time::Duration;

    let intake = Intake::with(None, None, Duration::from_millis(300), Duration::from_secs(1));
    let root = tempfile::tempdir().expect("temporary folder");
    let settings = settings_in(root.path(), &[]);
    let uploads = am_core::files::folder_of(&settings.app_root);
    let server = start_taking(settings, Some(intake)).await;
    // A body which is kept in memory, and a form whose files are written as they come : each says how long it is,
    // sends a part of it, and nothing more.
    let form = form_of(&[("files", &"x".repeat(2000))]);
    for (kind, begun) in [("application/json", "{\"a\":"), ("multipart/form-data; boundary=form", &form[..800])] {
        let request = format!(
            "POST /api/custom-api/any/orders HTTP/1.1\r\nhost: test\r\ncontent-type: {kind}\r\ncontent-length: 5000\r\n\r\n{begun}"
        );
        let started = std::time::Instant::now();
        let (answered, body) = raw(server.address, request.into_bytes()).await;
        assert!(answered.starts_with("HTTP/1.1 408 Request Timeout\r\n"), "{kind} : {answered}");
        assert!(answered.contains("\r\nconnection: close"), "{kind} : {answered}");
        assert_eq!(body, "", "{kind}");
        let took = started.elapsed();
        assert!(took >= Duration::from_millis(300) && took < Duration::from_secs(5), "{kind} : {took:?}");
    }
    // Nothing of the form which was given up is left : the folder of the uploads of this very server was made for it,
    // and is empty.
    assert!(uploads.is_dir(), "{}", uploads.display());
    assert_eq!(std::fs::read_dir(&uploads).map_or(0, Iterator::count), 0);
    assert_eq!(send(server.address, Method::GET, "/ping", &[], "").await.status, StatusCode::OK);
}

#[tokio::test]
async fn a_body_which_finds_no_memory_is_answered_that_the_server_is_busy() {
    use am_server::intake::Intake;
    use std::time::Duration;
    use tokio::io::AsyncWriteExt as _;

    // One mebibyte for all the bodies, and a body waits a moment only.
    let intake = Intake::with(Some(1 << 20), None, Duration::from_secs(60), Duration::from_millis(300));
    let server = start_taking(settings(), Some(intake)).await;
    let head = "POST /api/custom-api/any/orders HTTP/1.1\r\nhost: test\r\ncontent-type: application/json\r\n";

    // A body of 800 KiB which arrives slowly : it holds its memory from the moment it says how long it is.
    let mut slow = tokio::net::TcpStream::connect(server.address).await.expect("the server takes the connection");
    slow.write_all(format!("{head}content-length: 819200\r\n\r\n[1,").as_bytes()).await.expect("sent");
    tokio::time::sleep(Duration::from_millis(100)).await;

    // A second one of 600 KiB finds none : it waits as long as a body waits, and is told so. Nothing of it was read.
    let body = format!("[{}]", "1,".repeat(307_199) + "1");
    let request = format!("{head}content-length: {}\r\n\r\n{body}", body.len());
    let (answered, said) = raw_then_close(server.address, request.into_bytes()).await;
    assert!(answered.starts_with("HTTP/1.1 503 Service Unavailable\r\n"), "{answered}");
    assert!(answered.contains("\r\nretry-after: 5") && answered.contains("\r\nconnection: close"), "{answered}");
    assert!(said.contains("The server is busy with the bodies of other requests."), "{said}");

    // A small body is not counted : it is read whatever the others hold (its API then fails for want of a database,
    // which is no matter of this test : it is not refused as busy, nor as too large).
    drop(slow);
    assert_eq!(send(server.address, Method::GET, "/ping", &[], "").await.status, StatusCode::OK);
}

#[tokio::test]
async fn no_more_connections_are_open_than_the_server_takes() {
    use am_server::intake::Intake;
    use std::time::Duration;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    let intake = Intake::with(None, Some(2), Duration::from_secs(60), Duration::from_secs(1));
    let server = start_taking(settings(), Some(intake)).await;
    let ping = b"GET /ping HTTP/1.1\r\nhost: test\r\n\r\n";
    let pong = |answer: &[u8]| String::from_utf8_lossy(answer).contains(r#"{"ping":"pong"}"#);
    // Two connections which stay open, each answered.
    let mut open = Vec::new();
    for _ in 0..2 {
        let mut stream = tokio::net::TcpStream::connect(server.address).await.expect("the server takes the connection");
        stream.write_all(ping).await.expect("sent");
        let mut answer = vec![0_u8; 4096];
        let read = stream.read(&mut answer).await.expect("answered");
        assert!(pong(&answer[..read]));
        open.push(stream);
    }
    // A third one waits : the operating system holds it, and the server does not answer it.
    let mut third = tokio::net::TcpStream::connect(server.address).await.expect("the operating system takes it");
    third.write_all(ping).await.expect("sent");
    let mut answer = vec![0_u8; 4096];
    let waited = tokio::time::timeout(Duration::from_millis(300), third.read(&mut answer)).await;
    assert!(waited.is_err(), "a connection more than the server takes is answered only when one closes");
    // One of the two closes : the third is taken and answered.
    drop(open.pop());
    let read = tokio::time::timeout(Duration::from_secs(5), third.read(&mut answer)).await;
    let read = read.expect("answered when there is room").expect("read");
    assert!(pong(&answer[..read]));
}

/// A session of the encrypted channel, as a browser has one : its key, its ticket, and how many requests it sent.
struct Session {
    key: am_crypto::channel::SessionKey,
    ticket: String,
}

impl Session {
    /// A session of the installation of the tests (its tokens are signed with `jwt`), whose key is these bytes.
    fn of(byte: u8) -> Self {
        let key = am_crypto::channel::SessionKey::from_bytes([byte; 32]).expect("a key");
        let ticket = am_crypto::channel::Tickets::new(b"jwt").expect("tickets").issue(&key, now_seconds() + 600);
        Self { key, ticket: ticket.expect("a ticket") }
    }

    /// `GET /ping` sealed with this head, besides its method and its path.
    fn sealed(&self, more: &serde_json::Value) -> Vec<u8> {
        let mut head = serde_json::json!({ "m": "GET", "u": "/ping", "h": {} });
        if let (Some(head), Some(more)) = (head.as_object_mut(), more.as_object()) {
            head.extend(more.clone());
        }
        let head = head.to_string().into_bytes();
        let mut plain = u32::try_from(head.len()).expect("a short head").to_be_bytes().to_vec();
        plain.extend_from_slice(&head);
        self.key.seal(b"am-sc1 request", &plain).expect("sealed")
    }

    /// What the channel answers a sealed request : the status inside its sealed answer, or what it refused the
    /// request for in the clear (its status, with `x-am-secure-error`).
    async fn answer(&self, address: SocketAddr, sealed: Vec<u8>) -> Result<u64, (u16, String)> {
        let client: Client<HttpConnector, Full<Bytes>> = Client::builder(TokioExecutor::new()).build_http();
        let request = Request::builder()
            .method(Method::POST)
            .uri(format!("http://{address}/api/secure/request"))
            .header("content-type", "application/octet-stream")
            .header("x-am-secure", &self.ticket)
            .body(Full::new(Bytes::from(sealed.clone())))
            .expect("request builds");
        let response = client.request(request).await.expect("the server answers");
        let (parts, body) = response.into_parts();
        let body = body.collect().await.expect("body reads").to_bytes().to_vec();
        if let Some(problem) = parts.headers.get("x-am-secure-error") {
            return Err((parts.status.as_u16(), problem.to_str().expect("a word").to_owned()));
        }
        assert_eq!(parts.status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        // The answer names the nonce of its request : no answer is taken for the one of another request.
        let mut aad = b"am-sc1 response".to_vec();
        aad.extend_from_slice(&sealed[..am_crypto::channel::NONCE_LEN]);
        let opened = self.key.open(&aad, body).expect("the answer opens with the key of the session").plain;
        let length = u32::from_be_bytes([opened[0], opened[1], opened[2], opened[3]]) as usize;
        let head: serde_json::Value = serde_json::from_slice(&opened[4..4 + length]).expect("a head");
        assert_eq!(&opened[4 + length..], br#"{"ping":"pong"}"#);
        Ok(head["s"].as_u64().expect("a status"))
    }
}

fn now_seconds() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("a clock").as_secs()
}

#[tokio::test]
async fn a_sealed_request_is_taken_once_by_its_place_in_its_session() {
    let server = start().await;
    let session = Session::of(7);
    let now = || now_seconds() * 1000;
    let nonce = |byte: u8| am_crypto::channel::encode(&[byte; 16]);
    let replay = Err((400, "replay".to_owned()));

    // The first request of a session, and the same bytes once more : whoever caught them sends them in vain.
    let first = session.sealed(&serde_json::json!({ "t": now(), "c": 1, "n": nonce(1) }));
    assert_eq!(session.answer(server.address, first.clone()).await, Ok(200));
    assert_eq!(session.answer(server.address, first).await, replay);
    // Requests which arrive out of their order are each taken, once : a browser sends several at the same time.
    for count in [3, 2, 5, 4] {
        let sealed = session.sealed(&serde_json::json!({ "t": now(), "c": count, "n": nonce(1) }));
        assert_eq!(session.answer(server.address, sealed).await, Ok(200), "{count}");
    }
    // A place which was taken is taken, sealed anew or not.
    for count in [1, 2, 5] {
        let sealed = session.sealed(&serde_json::json!({ "t": now(), "c": count, "n": nonce(9) }));
        assert_eq!(session.answer(server.address, sealed).await, replay, "{count}");
    }
    // Another session counts for itself.
    let other = Session::of(8);
    let sealed = other.sealed(&serde_json::json!({ "t": now(), "c": 1 }));
    assert_eq!(other.answer(server.address, sealed).await, Ok(200));

    // A panel which does not count its requests yet : each is taken once by its random bytes.
    let uncounted = session.sealed(&serde_json::json!({ "t": now(), "n": nonce(2) }));
    assert_eq!(session.answer(server.address, uncounted.clone()).await, Ok(200));
    assert_eq!(session.answer(server.address, uncounted).await, replay);
    let again = session.sealed(&serde_json::json!({ "t": now(), "n": nonce(2) }));
    assert_eq!(session.answer(server.address, again).await, replay);

    // What says no place and no nonce, or a place which is none, is not taken ; nor is a request of another time.
    for head in [
        serde_json::json!({ "t": now() }),
        serde_json::json!({ "t": now(), "c": 0, "n": nonce(3) }),
        serde_json::json!({ "t": now(), "c": "6", "n": nonce(3) }),
        serde_json::json!({ "t": now(), "c": 6.5, "n": nonce(3) }),
    ] {
        let sealed = session.sealed(&head);
        assert_eq!(session.answer(server.address, sealed).await, Err((400, "invalid".to_owned())), "{head}");
    }
    let late = session.sealed(&serde_json::json!({ "t": now() - 6 * 60 * 1000, "c": 6 }));
    assert_eq!(session.answer(server.address, late).await, Err((400, "clock".to_owned())));
    // A request which was refused for its time took no place : the place is still free.
    let sealed = session.sealed(&serde_json::json!({ "t": now(), "c": 6 }));
    assert_eq!(session.answer(server.address, sealed).await, Ok(200));
    // A ticket of no session of this installation.
    let stranger = Session { key: session.key.clone(), ticket: "no-ticket".to_owned() };
    let sealed = stranger.sealed(&serde_json::json!({ "t": now(), "c": 7 }));
    assert_eq!(stranger.answer(server.address, sealed).await, Err((401, "session".to_owned())));
}

#[test]
fn the_limit_of_a_body_is_the_one_of_the_settings() {
    assert_eq!(am_server::intake::body_limit(1000), 1000);
    // No limit at all is the limit of the Node.js backend : 512 MiB.
    assert_eq!(am_server::intake::body_limit(0), 536_870_912);
    // Without the setting, a body which is kept in memory is 16 MiB at most, and a form with files 512 MiB.
    assert_eq!(settings().am.body_limit, 16_777_216);
    assert_eq!(settings().am.upload_limit, 536_870_912);
    assert_eq!(settings().am.upload_max_files, 1000);
    assert_eq!(settings().am.body_memory_limit, 1_073_741_824);
    assert_eq!(settings().am.max_connections, 0);
}

#[tokio::test]
async fn the_server_stops_when_asked() {
    let state = Arc::new(AppState::new(settings(), meta().await));
    let server = Server::bind_to(state, SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).expect("a free port binds");
    let address = server.local_addr().expect("bound address");
    let (stop, stopped) = oneshot::channel::<()>();
    let serving = tokio::spawn(server.serve(async move {
        let _ = stopped.await;
    }));

    assert_eq!(send(address, Method::GET, "/ping", &[], "").await.status, StatusCode::OK);
    stop.send(()).expect("the server is running");
    serving.await.expect("the server stops cleanly");
    assert!(tokio::net::TcpStream::connect(address).await.is_err(), "the port is closed");
}
