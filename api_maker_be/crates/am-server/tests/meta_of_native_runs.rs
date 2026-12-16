//! What ran the code of a custom API, through a whole server : the admin panel which asks with `x-am-meta` is told in
//! `runBy` of the meta data of the answer, also when the code runs on the native process of the server
//! (`runOnNativeProcess`), not in a sandbox : this server, the runtime, `runOnNativeProcess: true` and no port. The
//! panel which does not ask is told nothing, and neither is any other caller, who asks or not : the header is the
//! panel's only (its page of API testing, inside its encrypted channel, with the token of an administrator).
//!
//! The test needs what a server needs (`tests/common`) and Node.js on this machine : it does nothing without them.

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

use common::{Installation, TOKEN, short, through_the_panel};

/// The settings of the custom API : open to everybody, on `/native-meta`, on the native process of the server.
const INFO: &str = "import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = <any>{\n    name: 'native_meta',\n    path: '/native-meta',\n    requestMethod: T.ERequestMethod.POST,\n    enableCaching: false,\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n    runOnNativeProcess: true,\n};\nmodule.exports = customApi;\n";

/// Its code : what it answers says it ran.
const CODE: &str = "async function main(g) {\n    return 'ran';\n}\nmodule.exports = main;\n";

/// A call of the custom API by an outside caller, with `x-am-meta` when it is given.
async fn call(port: u16, api_path: &str, meta: Option<&str>) -> (u16, Value) {
    let client: Client<HttpConnector, Full<Bytes>> = Client::builder(TokioExecutor::new()).build_http();
    let mut request = http::Request::builder()
        .method(Method::POST)
        .uri(format!("http://127.0.0.1:{port}/api/custom-api/{api_path}/native-meta"))
        .header("content-type", "application/json");
    if let Some(meta) = meta {
        request = request.header("x-am-meta", meta);
    }
    let request = request.body(Full::new(Bytes::from_static(b"{}"))).expect("a request");
    let response = client.request(request).await.expect("the server answers");
    let status = response.status().as_u16();
    let bytes = response.into_body().collect().await.expect("a body").to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn code_on_the_native_process_says_what_ran_it_when_the_panel_asks_for_the_meta() {
    if !std::process::Command::new("node").arg("--version").output().is_ok_and(|output| output.status.success()) {
        eprintln!("Node.js is not on this machine : skipped");
        return;
    }
    let Some(mut installation) = Installation::start("meta_of_native_runs", &[]).await else { return };
    let admin = installation.first_admin().await;
    let (user, api_path) =
        (admin["_id"].as_str().expect("an id").to_owned(), admin["apiPath"].as_str().expect("a path").to_owned());
    let port = installation.port;
    installation
        .panel
        .data(
            Method::POST,
            "/api/sites/functions",
            Some(&json!({ "user": user, "apiDocs": "", "functionBasicInfo": INFO, "functionCode": CODE })),
        )
        .await;

    // The page of API testing of the panel asks. The header takes `true` and `false` only, in small letters : the
    // server refuses any other value.
    let path = format!("/api/custom-api/{api_path}/native-meta");
    let of_the_panel = |meta: Option<&'static str>, token: Option<&'static str>| {
        let path = path.clone();
        async move {
            let headers: Vec<(&str, &str)> = meta.map(|meta| vec![("x-am-meta", meta)]).unwrap_or_default();
            through_the_panel(port, Method::POST, &path, &headers, token, Some(&json!({}))).await
        }
    };
    let (status, answer) = of_the_panel(Some("true"), Some(TOKEN)).await;
    assert_eq!((status, &answer["data"]), (200, &json!("ran")), "{}", short(&answer));
    let ran_by = answer["meta"]["runBy"].as_array().cloned().unwrap_or_default();
    assert_eq!(ran_by.len(), 1, "one piece of code ran : {}", short(&answer));
    let by = &ran_by[0];
    for (key, value) in [
        ("apiCategory", json!("CUSTOM_APIS")),
        ("port", Value::Null),
        ("runtime", json!("node")),
        ("runOnNativeProcess", json!(true)),
        ("publishToRedis", json!(false)),
        ("allowAllPackagesOfAdmin", json!(false)),
    ] {
        assert_eq!(by.get(key), Some(&value), "{key} of {}", short(by));
    }
    for key in ["serverId", "serverName", "processId"] {
        assert!(by[key].as_str().is_some_and(|text| !text.is_empty()), "{key} of {}", short(by));
    }
    assert!(answer["meta"]["executionTimeMS"].is_number(), "{}", short(&answer));

    // The panel which does not ask is told nothing of it.
    for not_asked in [None, Some("false")] {
        let (status, answer) = of_the_panel(not_asked, Some(TOKEN)).await;
        assert_eq!((status, &answer["data"]), (200, &json!("ran")), "{not_asked:?} : {}", short(&answer));
        assert_eq!(answer.get("meta"), None, "{not_asked:?} : {}", short(&answer));
    }
    // Nor is any other caller, who asks or not : over HTTP, or inside the channel without the token of an
    // administrator. Its value is still checked.
    for meta in [None, Some("true"), Some("false")] {
        let (status, answer) = call(port, &api_path, meta).await;
        assert_eq!((status, &answer["data"]), (200, &json!("ran")), "{meta:?} : {}", short(&answer));
        assert_eq!(answer.get("meta"), None, "{meta:?} : {}", short(&answer));
        let (status, answer) = of_the_panel(meta, None).await;
        assert_eq!((status, &answer["data"]), (200, &json!("ran")), "{meta:?} without a token : {}", short(&answer));
        assert_eq!(answer.get("meta"), None, "{meta:?} without a token : {}", short(&answer));
    }
    let (status, answer) = call(port, &api_path, Some("TRUE")).await;
    assert_eq!(status, 400, "{}", short(&answer));
    installation.end().await;
}
