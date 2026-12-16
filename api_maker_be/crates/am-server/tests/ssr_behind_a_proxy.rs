//! An SSR website shown at the root of an address of its own, over HTTP, as a reverse proxy asks for it : the path with
//! `/ssr/<apiPath>/<name>` in front of it, and the headers which say the address of the visitor. What each reverse proxy
//! sends is tested by Launchpad (`TestRealSSRWebsite`, `internal/cloud/install`).
//!
//! `AM_TEST_SSR_SERVER_FILE` names a file : the test writes the port of its server and the website there, and keeps the
//! server up until the file is gone (`TestRealSSRWebsiteOnAPIMaker` puts the real reverse proxies in front of it).
//!
//! ```sh
//! AM_TEST_MONGODB='mongodb://…/am_test?replicaSet=rs0' AM_TEST_REDIS=127.0.0.1:6391 \
//!     cargo test -p am-server --test ssr_behind_a_proxy -- --nocapture
//! ```

#![expect(clippy::expect_used, reason = "a test says what it expects")]

use std::time::Duration;

use http::Method;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

mod common;

use common::{Installation, Panel};

/// An answer, as it came over the connection.
struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

impl Answer {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(known, _)| known == name).map(|(_, value)| value.as_str())
    }

    fn cookies(&self) -> Vec<&str> {
        self.headers.iter().filter(|(known, _)| known == "set-cookie").map(|(_, value)| value.as_str()).collect()
    }
}

/// A request over a connection of its own.
async fn ask(port: u16, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Answer {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.expect("the server");
    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    if !body.is_empty() {
        request.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    request.push_str("\r\n");
    request.push_str(body);
    stream.write_all(request.as_bytes()).await.expect("written");
    let mut read = Vec::new();
    stream.read_to_end(&mut read).await.expect("an answer");
    let text = String::from_utf8_lossy(&read).into_owned();
    let (head, rest) = text.split_once("\r\n\r\n").expect("a head");
    let mut lines = head.split("\r\n");
    let status =
        lines.next().and_then(|line| line.split(' ').nth(1)).and_then(|code| code.parse().ok()).expect("a status");
    let headers = lines
        .filter_map(|line| line.split_once(": "))
        .map(|(name, value)| (name.to_ascii_lowercase(), value.to_owned()))
        .collect();
    Answer { status, headers, body: rest.to_owned() }
}

async fn ssr(panel: &Panel, api_path: &str, name: &str, body: &Value) -> Value {
    panel.data(Method::POST, &format!("/api/sites/ssr/{api_path}/{name}"), Some(body)).await
}

const ON_A_DOMAIN: &[(&str, &str)] =
    &[("X-AM-SSR-Host", "shop.example.com"), ("X-AM-SSR-Proto", "https"), ("X-Forwarded-Proto", "http")];
const ON_A_PORT: &[(&str, &str)] = &[("X-AM-SSR-Host", "203.0.113.42:8090"), ("X-AM-SSR-Proto", "http")];

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_website_is_shown_at_the_root_of_an_address_of_its_own() {
    let Some(mut installation) = Installation::start("ssr_behind_a_proxy", &[]).await else { return };
    let admin = installation.first_admin().await;
    let api_path = admin["apiPath"].as_str().expect("a path").to_owned();
    let port = installation.port;
    let made = ssr(
        &installation.panel,
        &api_path,
        "create",
        &json!({ "name": "starter", "title": "Starter", "template": "starter" }),
    )
    .await;
    assert!(made["_id"].is_string(), "{made}");
    let base = format!("/ssr/{api_path}/starter");

    // Over the address on the server, as it always was.
    let direct = ask(port, "GET", &format!("{base}/"), &[], "").await;
    assert_eq!(direct.status, 200, "{}", direct.body);
    assert!(direct.body.contains(&format!("href=\"{base}/examples\"")), "{}", direct.body);
    assert!(direct.cookies().iter().all(|cookie| cookie.contains(&format!("Path={base};"))), "{:?}", direct.cookies());

    // Over a domain with HTTPS : the headers of the proxy win over what a gateway on the way wrote in X-Forwarded-Proto.
    let home = ask(port, "GET", &format!("{base}/"), ON_A_DOMAIN, "").await;
    assert_eq!(home.status, 200, "{}", home.body);
    assert!(home.body.contains("href=\"/examples\""), "{}", home.body);
    assert!(!home.body.contains("/ssr/"), "{}", home.body);
    assert!(home.body.contains("window.__AM_SSR__={\"base\":\"\","), "{}", home.body);
    assert!(
        home.cookies().iter().all(|cookie| cookie.contains("Path=/;") && cookie.contains("Secure")),
        "{:?}",
        home.cookies()
    );
    assert!(home.header("strict-transport-security").is_some(), "{:?}", home.headers);

    // Over a port of the address of a server : plain HTTP.
    let on_port = ask(port, "GET", &format!("{base}/about"), ON_A_PORT, "").await;
    assert_eq!(on_port.status, 200, "{}", on_port.body);
    assert!(!on_port.body.contains("/ssr/"), "{}", on_port.body);
    assert!(
        on_port.cookies().iter().all(|cookie| cookie.contains("Path=/;") && !cookie.contains("Secure")),
        "{:?}",
        on_port.cookies()
    );
    assert!(on_port.header("strict-transport-security").is_none(), "{:?}", on_port.headers);

    // The whole addresses of the website.
    let sitemap = ask(port, "GET", &format!("{base}/sitemap.xml"), ON_A_PORT, "").await;
    assert!(sitemap.body.contains("<loc>http://203.0.113.42:8090/about</loc>"), "{}", sitemap.body);

    // A form, from its page to its redirect.
    let form = ask(port, "GET", &format!("{base}/examples/form"), ON_A_PORT, "").await;
    let cookie =
        form.cookies().iter().map(|cookie| cookie.split(';').next().unwrap_or_default()).collect::<Vec<_>>().join("; ");
    let token = form
        .body
        .split("name=\"_csrf\"")
        .nth(1)
        .and_then(|rest| rest.split("value=\"").nth(1))
        .and_then(|rest| rest.split('"').next())
        .expect("a token");
    let fields = format!("_csrf={token}&name=Ann&email=ann%40example.com&topic=question&message=A+question+of+mine.");
    let mut sent_headers = ON_A_PORT.to_vec();
    sent_headers.push(("Cookie", cookie.as_str()));
    sent_headers.push(("Content-Type", "application/x-www-form-urlencoded"));
    let sent = ask(port, "POST", &format!("{base}/examples/form"), &sent_headers, &fields).await;
    assert!(matches!(sent.status, 302 | 303), "{} : {}", sent.status, sent.body);
    let location = sent.header("location").expect("a redirect");
    assert!(location.starts_with('/') && !location.contains("/ssr/"), "{location}");

    // A link people kept.
    let kept = ask(port, "GET", &format!("{base}{base}/about?a=1"), ON_A_PORT, "").await;
    assert_eq!((kept.status, kept.header("location")), (308, Some("/about?a=1")));

    // The real reverse proxies, when something runs them.
    if let Ok(file) = std::env::var("AM_TEST_SSR_SERVER_FILE") {
        std::fs::write(&file, format!("{port} {api_path}/starter\n")).expect("the file");
        for _ in 0..1200 {
            if !std::path::Path::new(&file).exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }
    installation.end().await;
}
