//! The packages of the Sandbox Settings of an account for its code on the machine of the server
//! (`runOnNativeProcess`), through a whole server : the code of TypeScript on Node.js, on Bun and on Deno finds the
//! packages of npm of the account, and the code of a group of separate sandboxes the packages of its group. The code
//! which runs in the sandboxes of the account finds them too, as before.
//!
//! The test needs what a server needs (`tests/common`), and Node.js and Bun on this machine : it does nothing without
//! them.

#![allow(clippy::expect_used, reason = "a test says what it expects")]
#![allow(clippy::print_stderr, reason = "says why the test did nothing, and what a call answered while it waited")]

use std::time::{Duration, Instant};

use http::Method;
use serde_json::{Value, json};

mod common;

use common::{Installation, TOKEN, short, through_the_panel};

/// The images of the sandboxes of this test are its own (see `separate_sandboxes.rs`).
const IMAGES: (&str, &str) = ("am__sandbox__imageName__sandboxNode", "am/sandbox-native-pkg-test-node");

/// The settings of a custom API open to everybody on `/<name>`, with more settings (lines of TypeScript).
fn info(name: &str, more: &str) -> String {
    format!(
        "import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = <any>{{\n    name: '{name}',\n    path: '/{name}',\n    requestMethod: T.ERequestMethod.POST,\n    enableCaching: false,\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n    {more}\n}};\nmodule.exports = customApi;\n"
    )
}

/// Code of JavaScript which says which packages it finds, and where it runs.
const JAVASCRIPT: &str = "async function main(g) {\n    const has = (name) => { try { require(name); return true; } catch (e) { return false; } };\n    return { isOdd: has('is-odd'), leftPad: has('left-pad'), bun: process.versions.bun || null, inSandbox: process.env.IS_INSIDE_SANDBOX === 'true' };\n}\nmodule.exports = main;\n";

/// A call of a custom API by the page of API testing of the admin panel, asking what ran it (`x-am-meta` is answered
/// to the panel only).
async fn call(port: u16, api_path: &str, name: &str) -> (u16, Value) {
    let path = format!("/api/custom-api/{api_path}/{name}");
    through_the_panel(port, Method::POST, &path, &[("x-am-meta", "true")], Some(TOKEN), Some(&json!({}))).await
}

/// The answer of a custom API once it answers : its first call waits for its packages to be installed.
async fn answer(port: u16, api_path: &str, name: &str) -> Value {
    let started = Instant::now();
    loop {
        let (status, said) = call(port, api_path, name).await;
        if status == 200 {
            return said;
        }
        assert!(
            started.elapsed() < Duration::from_secs(900),
            "{name} did not answer in time : {status} {}",
            short(&said)
        );
        eprintln!("{name} : {status} {}", short(&said));
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

fn installed(program: &str) -> bool {
    std::process::Command::new(program).arg("--version").output().is_ok_and(|output| output.status.success())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_code_on_the_machine_of_the_server_finds_the_packages_of_the_sandbox_settings() {
    if !["node", "bun"].iter().all(|program| installed(program)) {
        eprintln!("Node.js or Bun is not on this machine : skipped");
        return;
    }
    let Some(mut installation) = Installation::start("native_packages", &[IMAGES]).await else { return };
    let admin = installation.first_admin().await;
    let (user, api_path) =
        (admin["_id"].as_str().expect("an id").to_owned(), admin["apiPath"].as_str().expect("a path").to_owned());
    let port = installation.port;
    // The packages of the account : one of npm.
    let person = installation.panel.data(Method::GET, &format!("/api/sites/users/{user}"), None).await;
    let mut settings = person["settings"].clone();
    if !settings.is_object() {
        settings = json!({});
    }
    settings["sandbox"] = json!({ "environments": {
        "javascript": { "runtime": "node", "packages": [{ "name": "is-odd", "version": "3.0.1", "active": true }] },
    } });
    installation
        .panel
        .data(Method::PUT, &format!("/api/sites/users/{user}"), Some(&json!({ "settings": settings })))
        .await;

    let save = |name: &str, more: &str, code: &str, written: (&str, Option<&str>)| {
        let mut body = json!({ "user": user, "apiDocs": "", "functionBasicInfo": info(name, more), "functionCode": code, "codeLanguage": written.0 });
        if let Some(runtime) = written.1 {
            body["codeRuntime"] = json!(runtime);
        }
        body
    };
    let native = "runOnNativeProcess: true,";
    for body in [
        save("native_node", native, JAVASCRIPT, ("typescript", None)),
        save("native_bun", native, JAVASCRIPT, ("typescript", Some("bun"))),
        save("native_deno", native, JAVASCRIPT, ("typescript", Some("deno"))),
        // A group with packages of its own only : on this machine too, the packages of the group.
        save(
            "native_group",
            "runOnNativeProcess: true,\n    separateSandboxSettings: { enableSeparateSandboxForThis: 'evens', packages: { sandboxPackages: [{ name: 'left-pad', version: '1.3.0' }] } },",
            JAVASCRIPT,
            ("typescript", None),
        ),
        // The same code in a sandbox of the account : the packages of the account there, as before.
        save("in_sandbox", "", JAVASCRIPT, ("typescript", None)),
    ] {
        installation.panel.data(Method::POST, "/api/sites/functions", Some(&body)).await;
    }

    let on_the_machine = |said: &Value, runtime: &str| {
        let ran_by = said["meta"]["runBy"].as_array().cloned().unwrap_or_default();
        assert_eq!(ran_by.len(), 1, "{}", short(said));
        assert_eq!(
            (&ran_by[0]["runOnNativeProcess"], &ran_by[0]["port"], &ran_by[0]["runtime"]),
            (&json!(true), &Value::Null, &json!(runtime)),
            "{}",
            short(said)
        );
    };
    let node = answer(port, &api_path, "native_node").await;
    assert_eq!(
        node["data"],
        json!({ "isOdd": true, "leftPad": false, "bun": null, "inSandbox": false }),
        "{}",
        short(&node)
    );
    on_the_machine(&node, "node");
    let bun = answer(port, &api_path, "native_bun").await;
    assert_eq!((&bun["data"]["isOdd"], &bun["data"]["leftPad"]), (&json!(true), &json!(false)), "{}", short(&bun));
    assert!(bun["data"]["bun"].is_string(), "{}", short(&bun));
    on_the_machine(&bun, "bun");
    // (Deno too, where it is on this machine.)
    if installed("deno") {
        let deno = answer(port, &api_path, "native_deno").await;
        assert_eq!(
            (&deno["data"]["isOdd"], &deno["data"]["leftPad"]),
            (&json!(true), &json!(false)),
            "{}",
            short(&deno)
        );
        on_the_machine(&deno, "deno");
    }
    let group = answer(port, &api_path, "native_group").await;
    assert_eq!(
        (&group["data"]["isOdd"], &group["data"]["leftPad"]),
        (&json!(false), &json!(true)),
        "{}",
        short(&group)
    );
    on_the_machine(&group, "node");
    let sandboxed = answer(port, &api_path, "in_sandbox").await;
    assert_eq!(
        sandboxed["data"],
        json!({ "isOdd": true, "leftPad": false, "bun": null, "inSandbox": true }),
        "{}",
        short(&sandboxed)
    );
    installation.end().await;
}
