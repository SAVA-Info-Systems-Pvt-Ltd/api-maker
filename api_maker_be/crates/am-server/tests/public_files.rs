//! The files of the public folder of an installation and the page of its process, over real sockets : what a browser
//! asks for, with the conditions and the ranges it sends.

#![expect(clippy::expect_used, reason = "test helpers state what they expect, like the tests themselves")]

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use am_meta::MetaStore;
use am_server::{AppState, Server};
use am_settings::{EnvMap, LoadOptions, RunMode, Settings};
use bytes::Bytes;
use http::{HeaderMap, Method, Request, StatusCode};
use http_body_util::{BodyExt as _, Full};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use tokio::sync::oneshot;

/// A server whose installation has a public folder, on a free port; stopped, and its folder removed, with the value.
struct Running {
    address: SocketAddr,
    root: tempfile::TempDir,
    _stop: oneshot::Sender<()>,
}

/// A store in memory : nothing these tests ask for reads API Maker's own data.
async fn start(files: &[(&str, &[u8])]) -> Running {
    let root = tempfile::tempdir().expect("a temporary folder");
    for (path, content) in files {
        let file = root.path().join("src/public").join(path);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder is made");
        std::fs::write(file, content).expect("the file is written");
    }
    let process_env: EnvMap = [
        ("am__dataStore", "sqlite::memory:"),
        ("am__passCommunication", "communication"),
        ("am__passJWT", "jwt"),
        ("am__passDBEncryptDecrypt", "db"),
        ("am__redisInternal", r#"{nodes: [{port: 1, host: "127.0.0.1", pass: ""}]}"#),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value.to_owned()))
    .collect();
    let options =
        LoadOptions { app_root: root.path().to_path_buf(), args: Vec::new(), process_env, run_mode: RunMode::ApiMaker };
    let settings = Arc::new(Settings::load(options).expect("settings load"));
    let meta = Arc::new(
        MetaStore::connect("sqlite::memory:", &am_internal_db::StoreOptions::default())
            .await
            .expect("a valid connection string"),
    );
    let state = Arc::new(AppState::new(settings, meta));
    let server = Server::bind_to(state, SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).expect("a free port binds");
    let address = server.local_addr().expect("bound address");
    let (stop, stopped) = oneshot::channel::<()>();
    tokio::spawn(server.serve(async move {
        let _ = stopped.await;
    }));
    Running { address, root, _stop: stop }
}

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl Answer {
    fn header(&self, name: &str) -> &str {
        self.headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or_default()
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

async fn ask(server: &Running, method: Method, path: &str, headers: &[(&str, &str)]) -> Answer {
    let client: Client<HttpConnector, Full<Bytes>> = Client::builder(TokioExecutor::new()).build_http();
    let mut request = Request::builder().method(method).uri(format!("http://{}{path}", server.address));
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = client
        .request(request.body(Full::new(Bytes::new())).expect("request builds"))
        .await
        .expect("the server answers");
    let (parts, body) = response.into_parts();
    let body = body.collect().await.map(|body| body.to_bytes().to_vec()).unwrap_or_default();
    Answer { status: parts.status, headers: parts.headers, body }
}

const STYLES: &[u8] = b"body { color: #1e293b; }\n";

#[tokio::test]
async fn a_file_of_the_public_folder_is_sent_with_what_a_browser_keeps_it_by() {
    let server =
        start(&[("css/styles.css", STYLES), ("data.bin", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]), ("notes", b"no extension")])
            .await;
    let styles = ask(&server, Method::GET, "/css/styles.css", &[]).await;
    assert_eq!(styles.status, StatusCode::OK);
    assert_eq!(styles.body, STYLES);
    assert_eq!(styles.header("content-type"), "text/css; charset=utf-8");
    assert_eq!(styles.header("content-length"), STYLES.len().to_string());
    assert_eq!((styles.header("accept-ranges"), styles.header("cache-control")), ("bytes", "public, max-age=0"));
    let (etag, modified) = (styles.header("etag").to_owned(), styles.header("last-modified").to_owned());
    assert!(etag.starts_with(&format!("W/\"{:x}-", STYLES.len())), "{etag}");
    assert!(modified.ends_with(" GMT"), "{modified}");
    // The query of the address is not part of the file; a kind nobody knows is bytes.
    assert_eq!(ask(&server, Method::GET, "/css/styles.css?v=4", &[]).await.body, STYLES);
    let bytes = ask(&server, Method::GET, "/data.bin", &[]).await;
    assert_eq!((bytes.header("content-type"), bytes.body.len()), ("application/octet-stream", 10));
    assert_eq!(ask(&server, Method::GET, "/notes", &[]).await.header("content-type"), "application/octet-stream");
    // `HEAD` : the same headers, no bytes.
    let head = ask(&server, Method::HEAD, "/css/styles.css", &[]).await;
    assert_eq!((head.status, head.body.len(), head.header("etag")), (StatusCode::OK, 0, etag.as_str()));
    assert_eq!(head.header("content-length"), STYLES.len().to_string());

    // The browser has the file already : it is told so, by its tag or by its time.
    for condition in
        [("if-none-match", etag.as_str()), ("if-none-match", "*"), ("if-modified-since", modified.as_str())]
    {
        let same = ask(&server, Method::GET, "/css/styles.css", &[condition]).await;
        assert_eq!((same.status, same.body.len()), (StatusCode::NOT_MODIFIED, 0), "{condition:?}");
        assert_eq!(same.header("etag"), etag);
        assert_eq!(same.header("content-type"), "", "what did not change has no kind");
    }
    // Another tag, an older time : the file is sent.
    for condition in [
        ("if-none-match", "W/\"other\""),
        ("if-modified-since", "Thu, 01 Jan 1970 00:00:00 GMT"),
        ("if-match", "*"),
        ("if-match", etag.as_str()),
    ] {
        assert_eq!(
            ask(&server, Method::GET, "/css/styles.css", &[condition]).await.status,
            StatusCode::OK,
            "{condition:?}"
        );
    }
    // A condition which does not hold : the file is not sent. It is answered as the error handler of the server
    // answers what is thrown while a file is sent (the Node.js backend does the same) : a 500 which names the error.
    for condition in [("if-match", "W/\"other\""), ("if-unmodified-since", "Thu, 01 Jan 1970 00:00:00 GMT")] {
        let failed = ask(&server, Method::GET, "/css/styles.css", &[condition]).await;
        assert_eq!(failed.status, StatusCode::INTERNAL_SERVER_ERROR, "{condition:?} : {}", failed.text());
        assert!(
            failed.text().contains("PreconditionFailedError") && !failed.text().contains("color"),
            "{}",
            failed.text()
        );
    }

    // A part of the file.
    for (range, part, said) in [
        ("bytes=0-3", vec![0, 1, 2, 3], "bytes 0-3/10"),
        ("bytes=7-", vec![7, 8, 9], "bytes 7-9/10"),
        ("bytes=-2", vec![8, 9], "bytes 8-9/10"),
        ("bytes=4-400", vec![4, 5, 6, 7, 8, 9], "bytes 4-9/10"),
    ] {
        let partial = ask(&server, Method::GET, "/data.bin", &[("range", range)]).await;
        assert_eq!(
            (partial.status, partial.body.clone(), partial.header("content-range")),
            (StatusCode::PARTIAL_CONTENT, part, said),
            "{range}"
        );
        assert_eq!(partial.header("content-length"), partial.body.len().to_string());
    }
    // Several parts, another unit : the whole file. A part which is not in the file : refused, with its size.
    for range in ["bytes=0-1,4-5", "items=0-1"] {
        let whole = ask(&server, Method::GET, "/data.bin", &[("range", range)]).await;
        assert_eq!((whole.status, whole.body.len()), (StatusCode::OK, 10), "{range}");
    }
    let outside = ask(&server, Method::GET, "/data.bin", &[("range", "bytes=40-50")]).await;
    assert_eq!(outside.status, StatusCode::INTERNAL_SERVER_ERROR, "{}", outside.text());
    assert!(
        outside.text().contains("RangeNotSatisfiableError") && outside.text().contains("bytes */10"),
        "{}",
        outside.text()
    );
    // A part of the file the browser has a version of : only when it is still that version.
    let of_data = ask(&server, Method::GET, "/data.bin", &[]).await;
    let still =
        ask(&server, Method::GET, "/data.bin", &[("range", "bytes=0-0"), ("if-range", of_data.header("etag"))]).await;
    assert_eq!(still.status, StatusCode::PARTIAL_CONTENT);
    let other = ask(&server, Method::GET, "/data.bin", &[("range", "bytes=0-0"), ("if-range", "W/\"other\"")]).await;
    assert_eq!((other.status, other.body.len()), (StatusCode::OK, 10));
    let by_time = ask(
        &server,
        Method::GET,
        "/data.bin",
        &[("range", "bytes=0-0"), ("if-range", of_data.header("last-modified"))],
    )
    .await;
    assert_eq!(by_time.status, StatusCode::PARTIAL_CONTENT);
    drop(server.root);
}

#[tokio::test]
async fn what_is_not_a_file_of_the_public_folder_is_not_sent() {
    let server = start(&[("css/styles.css", STYLES), ("docs/index.html", b"<h1>docs</h1>"), ("empty.txt", b"")]).await;
    // A folder with an index is its index, with or without the slash; a folder without one is nothing.
    for path in ["/docs/", "/docs"] {
        let index = ask(&server, Method::GET, path, &[]).await;
        assert_eq!(
            (index.status, index.text().as_str(), index.header("content-type")),
            (StatusCode::OK, "<h1>docs</h1>", "text/html; charset=utf-8"),
            "{path}"
        );
    }
    for path in ["/css", "/css/", "/no-such-file.css", "/css/styles.css/more"] {
        let nothing = ask(&server, Method::GET, path, &[]).await;
        assert_eq!(nothing.status, StatusCode::NOT_FOUND, "{path} : {}", nothing.text());
    }
    // An empty file is a file.
    let empty = ask(&server, Method::GET, "/empty.txt", &[]).await;
    assert_eq!((empty.status, empty.body.len(), empty.header("content-length")), (StatusCode::OK, 0, "0"));
    // Nothing above the folder is reached, however the address is written.
    std::fs::write(server.root.path().join("src/secret.txt"), b"not public").expect("a file");
    for path in
        ["/css/../../secret.txt", "/css/%2e%2e/%2e%2e/secret.txt", "/..%2fsecret.txt", "/css/..%5c..%5csecret.txt"]
    {
        let refused = ask(&server, Method::GET, path, &[]).await;
        assert_ne!(refused.status, StatusCode::OK, "{path}");
        assert!(!refused.text().contains("not public"), "{path}");
    }
    // An address which is no address, and one with a byte no file has.
    assert_ne!(ask(&server, Method::GET, "/css/%E0%A4%A", &[]).await.status, StatusCode::OK);
    assert_ne!(ask(&server, Method::GET, "/css/styles.css%00.png", &[]).await.status, StatusCode::OK);
    // Only reads are answered here.
    assert_ne!(ask(&server, Method::POST, "/css/styles.css", &[]).await.status, StatusCode::OK);
}

#[tokio::test]
async fn the_page_of_the_process_is_made_from_the_template_of_the_installation() {
    // An installation without a template has the page built into the program.
    let server = start(&[]).await;
    for path in ["/", "/index.html"] {
        let page = ask(&server, Method::GET, path, &[]).await;
        assert_eq!((page.status, page.header("content-type")), (StatusCode::OK, "text/html; charset=utf-8"), "{path}");
        assert!(page.text().to_lowercase().contains("<html"), "{path}");
    }
    // Its own template is filled with what the process is; one which can not be read as a template is an error.
    let own = start(&[("index.hbs", b"<p>port {{data.port}}</p>")]).await;
    let page = ask(&own, Method::GET, "/", &[]).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.text().starts_with("<p>port "), "{}", page.text());
    let broken = start(&[("index.hbs", b"{{#if}}")]).await;
    let failed = ask(&broken, Method::GET, "/", &[]).await;
    assert_eq!(failed.status, StatusCode::INTERNAL_SERVER_ERROR, "{}", failed.text());
}

/// The path of a request can not leave the public folder; a link inside the folder could, and whoever asked for it
/// was sent the file it leads to.
#[cfg(unix)]
#[tokio::test]
async fn a_link_which_leads_out_of_the_public_folder_is_not_a_way_out() {
    let server = start(&[("css/styles.css", STYLES), ("docs/index.html", b"<p>docs</p>")]).await;
    let public = server.root.path().join("src/public");
    // What is beside the public folder : the settings of the installation, and a folder of other files.
    let secrets = server.root.path().join(".env");
    std::fs::write(&secrets, b"am__passJWT=the secret of the tokens\n").expect("written");
    let private = server.root.path().join("private");
    std::fs::create_dir_all(&private).expect("made");
    std::fs::write(private.join("index.html"), b"<p>private</p>").expect("written");
    std::fs::write(private.join("keys.txt"), b"the keys").expect("written");
    let link = |to: &std::path::Path, name: &str| std::os::unix::fs::symlink(to, public.join(name)).expect("linked");
    link(&secrets, "settings.txt");
    link(&private, "more");
    link(std::path::Path::new("/etc/hosts"), "hosts");
    link(std::path::Path::new("../../../.env"), "css/relative.txt");
    // And links which stay inside : to a file, to a folder, and one which leads nowhere.
    link(&public.join("css/styles.css"), "same.css");
    link(&public.join("docs"), "manual");
    link(&public.join("not-there"), "broken");

    for path in ["/settings.txt", "/hosts", "/css/relative.txt", "/more/keys.txt", "/more/", "/more"] {
        let refused = ask(&server, Method::GET, path, &[]).await;
        assert_eq!(refused.status, StatusCode::INTERNAL_SERVER_ERROR, "{path}");
        let said = refused.text();
        assert!(said.contains("Forbidden"), "{path} : {said}");
        assert!(!said.contains("the secret") && !said.contains("the keys") && !said.contains("private<"), "{said}");
        assert!(!said.contains("localhost"), "{path} : {said}");
        // Nothing of it is sent for a part of it, or for its headers alone.
        let part = ask(&server, Method::GET, path, &[("range", "bytes=0-3")]).await;
        assert!(part.status != StatusCode::PARTIAL_CONTENT && !part.text().contains("am__"), "{path}");
        assert!(!(ask(&server, Method::HEAD, path, &[]).await.header("content-length") == "37"), "{path}");
    }
    // A link which stays in the folder is the file it leads to.
    let same = ask(&server, Method::GET, "/same.css", &[]).await;
    assert_eq!((same.status, same.body.as_slice()), (StatusCode::OK, STYLES));
    assert_eq!(same.header("content-type"), "text/css; charset=utf-8");
    assert_eq!(ask(&server, Method::GET, "/manual/", &[]).await.text(), "<p>docs</p>");
    assert_eq!(ask(&server, Method::GET, "/manual", &[]).await.text(), "<p>docs</p>");
    // One which leads nowhere is a file which is not there, as before.
    assert_eq!(ask(&server, Method::GET, "/broken", &[]).await.status, StatusCode::NOT_FOUND);
    // The files of the folder itself are sent as ever.
    assert_eq!(ask(&server, Method::GET, "/css/styles.css", &[]).await.body, STYLES);
    assert_eq!(ask(&server, Method::GET, "/docs/", &[]).await.text(), "<p>docs</p>");
}

/// The public folder of an installation can be a link itself (a folder of a release, a volume) : what is below
/// where it leads is its files.
#[cfg(unix)]
#[tokio::test]
async fn a_public_folder_which_is_a_link_serves_what_it_leads_to() {
    let server = start(&[]).await;
    let elsewhere = server.root.path().join("releases/7/public");
    std::fs::create_dir_all(elsewhere.join("css")).expect("made");
    std::fs::write(elsewhere.join("css/styles.css"), STYLES).expect("written");
    std::fs::write(server.root.path().join("releases/7/notes.txt"), b"not public").expect("written");
    std::fs::create_dir_all(server.root.path().join("src")).expect("made");
    std::os::unix::fs::symlink(&elsewhere, server.root.path().join("src/public")).expect("linked");
    std::os::unix::fs::symlink(server.root.path().join("releases/7/notes.txt"), elsewhere.join("notes.txt"))
        .expect("linked");
    let styles = ask(&server, Method::GET, "/css/styles.css", &[]).await;
    assert_eq!((styles.status, styles.body.as_slice()), (StatusCode::OK, STYLES));
    // What is beside where it leads is still outside.
    let refused = ask(&server, Method::GET, "/notes.txt", &[]).await;
    assert!(refused.status == StatusCode::INTERNAL_SERVER_ERROR && refused.text().contains("Forbidden"));
    assert!(!refused.text().contains("not public"));
}

/// The answers of the admin panel say what a browser may do with them; the APIs of the accounts are answered as
/// they are.
#[tokio::test]
async fn the_answers_of_the_panel_carry_what_a_browser_is_told_about_them() {
    let server = start(&[("css/styles.css", STYLES)]).await;
    for path in ["/css/styles.css", "/api/sites/users/captcha-of-nothing", "/nothing-here"] {
        let answer = ask(&server, Method::GET, path, &[]).await;
        assert_eq!(answer.header("x-content-type-options"), "nosniff", "{path}");
        assert_eq!(answer.header("referrer-policy"), "same-origin", "{path}");
        assert_eq!(answer.header("strict-transport-security"), "", "{path} : nothing of TLS without TLS");
        assert_eq!(answer.header("access-control-allow-origin"), "*", "{path}");
        // A proxy says the request came over TLS : the browser is told to stay with it.
        let over_tls = ask(&server, Method::GET, path, &[("x-forwarded-proto", "https")]).await;
        assert_eq!(over_tls.header("strict-transport-security"), "max-age=15552000", "{path}");
    }
    // (Asked as a browser asks before it calls an API : such a request reads nothing of an account.)
    for path in ["/api/gen/shop/mysql/inventory/customers", "/api/custom-api/shop/hello", "/api/system-api/shop/x"] {
        let answer = ask(&server, Method::OPTIONS, path, &[("x-forwarded-proto", "https")]).await;
        for name in
            ["x-content-type-options", "referrer-policy", "strict-transport-security", "content-security-policy"]
        {
            assert_eq!(answer.header(name), "", "{path} : {name}");
        }
        assert_eq!(answer.header("access-control-allow-origin"), "*", "{path}");
    }
}
