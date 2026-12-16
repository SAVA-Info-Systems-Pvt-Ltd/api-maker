//! What custom APIs take of a request, through a whole server (`notes/mcp_implementation_plan.md`, 9.3) : a path which
//! holds values (`/users/:id`, the values in `g.req.params`), the method `PATCH`, an `Authorization` header which is the
//! caller's own (`ownAuthorizationHeader`), and the body as it came for the signature of a webhook (`keepRawBody`,
//! `g.req.rawBody`). A path written in full is found first, and an API without these settings answers as it always did.
//!
//! The test needs what a server needs (`tests/common`) and Node.js on this machine (the code runs on the native
//! process of the server) : it does nothing without them.

#![allow(clippy::expect_used, reason = "a test says what it expects")]
#![allow(clippy::print_stderr, reason = "says why the test did nothing")]

use bytes::Bytes;
use http::Method;
use http_body_util::{BodyExt as _, Full};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use serde_json::{Value, json};

mod common;

use common::{Installation, short};

/// The settings of a public custom API which runs on the native process of the server, with more settings.
fn info(name: &str, path: &str, method: &str, more: &str) -> String {
    format!(
        "import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = <any>{{\n    name: '{name}',\n    path: '{path}',\n    requestMethod: '{method}',\n    enableCaching: false,\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n    runOnNativeProcess: true,\n{more}}};\nmodule.exports = customApi;\n"
    )
}

/// Code which answers what it was given.
fn code(answer: &str) -> String {
    format!("async function main(g) {{\n    return {answer};\n}}\nmodule.exports = main;\n")
}

/// A call of a custom API by an outside caller : its status and its answer.
async fn call(port: u16, method: Method, path: &str, headers: &[(&str, &str)], body: &[u8]) -> (u16, Value) {
    let client: Client<HttpConnector, Full<Bytes>> = Client::builder(TokioExecutor::new()).build_http();
    let mut request = http::Request::builder().method(method).uri(format!("http://127.0.0.1:{port}{path}"));
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let request = request.body(Full::new(Bytes::copy_from_slice(body))).expect("a request");
    let response = client.request(request).await.expect("the server answers");
    let status = response.status().as_u16();
    let bytes = response.into_body().collect().await.expect("a body").to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// Bytes in Base64 with padding, as code reads `g.req.rawBody`.
fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for chunk in bytes.chunks(3) {
        let three = [chunk[0], chunk.get(1).copied().unwrap_or(0), chunk.get(2).copied().unwrap_or(0)];
        let joined = (u32::from(three[0]) << 16) | (u32::from(three[1]) << 8) | u32::from(three[2]);
        for (at, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if at <= chunk.len() {
                text.push(char::from(LETTERS[usize::try_from((joined >> shift) & 63).expect("six bits")]));
            } else {
                text.push('=');
            }
        }
    }
    text
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn custom_apis_take_path_values_patch_their_own_tokens_and_raw_bodies() {
    if !std::process::Command::new("node").arg("--version").output().is_ok_and(|output| output.status.success()) {
        eprintln!("Node.js is not on this machine : skipped");
        return;
    }
    let Some(mut installation) = Installation::start("custom_api_requests", &[]).await else { return };
    let admin = installation.first_admin().await;
    let (user, api_path) =
        (admin["_id"].as_str().expect("an id").to_owned(), admin["apiPath"].as_str().expect("a path").to_owned());
    let port = installation.port;
    let panel = &installation.panel;
    let save = |info: String, code: String| {
        let user = user.clone();
        async move {
            let body = json!({ "user": user, "apiDocs": "", "functionBasicInfo": info, "functionCode": code });
            panel.ask(Method::POST, "/api/sites/functions", Some(&body)).await
        }
    };
    for (info, code) in [
        (info("user_by_id", "/users/:id", "GET", ""), code("{ id: g.req.params.id, method: g.req.params.reqMethod }")),
        (info("me", "/users/me", "GET", ""), code("'me'")),
        (info("card", "/users/:id/cards/:card", "GET", ""), code("[g.req.params.id, g.req.params.card]")),
        (info("patch_user", "/users/:id", "PATCH", ""), code("{ patched: g.req.params.id, body: g.req.body }")),
        (info("webhook", "/webhook", "POST", "    keepRawBody: true,\n"), code("g.req.rawBody")),
        (info("plain_post", "/plain", "POST", ""), code("typeof g.req.rawBody")),
        (
            info("own_auth", "/own-auth", "GET", "    ownAuthorizationHeader: true,\n"),
            code("g.req.headers.authorization || 'none'"),
        ),
        (info("panel_auth", "/panel-auth", "GET", ""), code("'ran'")),
    ] {
        let (status, answer) = save(info, code).await;
        assert!(status == 200 && answer["success"] == json!(true), "{status} {}", short(&answer));
    }
    let base = format!("/api/custom-api/{api_path}");
    let json_body = [("content-type", "application/json")];

    // E1 : the values of a path, and a path written in full first.
    let (status, answer) = call(port, Method::GET, &format!("{base}/users/5"), &[], b"").await;
    assert_eq!((status, &answer["data"]), (200, &json!({ "id": "5", "method": "GET" })), "{}", short(&answer));
    let (_, answer) = call(port, Method::GET, &format!("{base}/users/me"), &[], b"").await;
    assert_eq!(answer["data"], json!("me"), "the text wins : {}", short(&answer));
    let (_, answer) = call(port, Method::GET, &format!("{base}/users/a%20b/cards/7"), &[], b"").await;
    assert_eq!(answer["data"], json!(["a b", "7"]), "{}", short(&answer));
    let (status, _) = call(port, Method::GET, &format!("{base}/users/5/other"), &[], b"").await;
    assert_eq!(status, 404, "no API fits");

    // E2 : PATCH, with its body.
    let (status, answer) =
        call(port, Method::PATCH, &format!("{base}/users/9"), &json_body, br#"{"name":"Ann"}"#).await;
    assert_eq!(
        (status, &answer["data"]),
        (200, &json!({ "patched": "9", "body": { "name": "Ann" } })),
        "{}",
        short(&answer)
    );

    // E4 : the body as it came, byte for byte ; an API which did not ask gets none.
    let sent = br#"{ "id": "evt_1",  "amount": 12.50 }"#;
    let (status, answer) = call(port, Method::POST, &format!("{base}/webhook"), &json_body, sent).await;
    assert_eq!((status, answer["data"].as_str()), (200, Some(base64(sent).as_str())), "{}", short(&answer));
    let (_, answer) = call(port, Method::POST, &format!("{base}/plain"), &json_body, sent).await;
    assert_eq!(answer["data"], json!("undefined"), "{}", short(&answer));

    // E3 : an Authorization header which is no token of the panel is the caller's own for an API which says so ; any
    // other API still refuses it.
    let bearer = [("authorization", "Bearer own-sign-in-token")];
    let (status, answer) = call(port, Method::GET, &format!("{base}/own-auth"), &bearer, b"").await;
    assert_eq!((status, &answer["data"]), (200, &json!("Bearer own-sign-in-token")), "{}", short(&answer));
    let (status, _) = call(port, Method::GET, &format!("{base}/panel-auth"), &bearer, b"").await;
    assert_eq!(status, 401, "the header belongs to the panel");
    let (status, answer) = call(port, Method::GET, &format!("{base}/own-auth"), &[], b"").await;
    assert_eq!((status, &answer["data"]), (200, &json!("none")), "{}", short(&answer));

    // A path which takes the same requests as another, and a value without a name, are refused when saved.
    let (status, answer) = save(info("user_by_name", "/users/:name", "GET", ""), code("1")).await;
    assert!(status != 200 && short(&answer).contains("takes the same requests"), "{status} {}", short(&answer));
    let (status, answer) = save(info("bad_name", "/orders/:9", "GET", ""), code("1")).await;
    assert!(status != 200 && short(&answer).contains("letters, digits and _"), "{status} {}", short(&answer));
    installation.end().await;
}
