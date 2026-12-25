//! Separate sandboxes of custom APIs (`separateSandboxSettings`), through a whole server : the sandboxes of a group
//! are made of what its custom APIs say of it together (runtime, version, Dockerfile, packages, sandbox count,
//! restart) ; the hooks of the versions of an API run in them ; the admin panel which asks with
//! `x-am-meta` is told the group (the calls of these tests are the ones of its page of API testing) ; `x-am-run-in-sandbox` pins the calls to the oldest sandboxes of the group, also once they gave
//! their place to new ones (`autoRestart`) ; code on the machine of the server (`runOnNativeProcess`) runs on the
//! runtime of its group ; and settings which can not be made, or which say otherwise than the group, are refused.
//!
//! The tests need what a server needs (`tests/common`) : they do nothing without it. The first call of a group builds
//! the image of its sandboxes.

#![allow(clippy::expect_used, reason = "a test says what it expects")]
#![allow(clippy::print_stderr, reason = "says why a test did nothing, and what a call answered while it waited")]

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use http::Method;
use serde_json::{Value, json};

mod common;

use common::{Installation, TOKEN, short, through_the_panel};

/// The images of the sandboxes of these tests are their own : the removal of the images no account of its database
/// asks for leaves the images of the other servers of the machine alone.
const IMAGES: (&str, &str) = ("am__sandbox__imageName__sandboxNode", "am/sandbox-sep-test-node");

/// How long the first call of a group may wait for the image of its sandboxes and for the first build of its code.
const FIRST_CALL: Duration = Duration::from_secs(1500);

/// The settings of a custom API open to everybody on `/<name>`, with more settings (`more`, lines of TypeScript).
fn info(name: &str, more: &str) -> String {
    format!(
        "import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = <any>{{\n    name: '{name}',\n    path: '/{name}',\n    requestMethod: T.ERequestMethod.POST,\n    enableCaching: false,\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n    {more}\n}};\nmodule.exports = customApi;\n"
    )
}

/// A Dockerfile of a group which leaves a file named after it in the image, after everything API Maker puts there :
/// the steps before it are the ones of every image of the runtime, which this machine may have built already.
fn marked(group: &str) -> String {
    format!(r"FROM {{{{AM_BASE_IMAGE}}}}\n{{{{AM_PACKAGES}}}}\n{{{{AM_RUNNER}}}}\nRUN echo {group} > /opt/am-group")
}

/// Code of JavaScript which says where it runs : the runtime, the file the Dockerfile of a group writes, the packages
/// it finds, its process, and the process the hook before it ran in.
const PROBE: &str = "async function main(g) {\n    const fs = require('fs');\n    const read = (path) => { try { return fs.readFileSync(path, 'utf8').trim(); } catch (e) { return null; } };\n    const load = (name) => { try { return typeof require(name); } catch (e) { return null; } };\n    return {\n        bun: process.versions.bun || null,\n        node: process.versions.node,\n        marker: read('/opt/am-group'),\n        isOdd: load('is-odd'),\n        leftPad: load('left-pad'),\n        pid: process.pid,\n        hookPid: (g.req.body || {}).hookPid || null,\n    };\n}\nmodule.exports = main;\n";

/// A hook before the code of an API : it says the process it ran in.
const HOOK: &str = "import * as T from 'types';\nasync function main(g: T.IAMGlobal) {\n    g.req.body.hookPid = process.pid;\n};\nmodule.exports = main;\n";

/// A call of a custom API by the page of API testing of the admin panel, with these headers : `x-am-meta` is
/// answered to the panel only.
async fn call(port: u16, api_path: &str, name: &str, headers: &[(&str, &str)]) -> (u16, Value) {
    let path = format!("/api/custom-api/{api_path}/{name}");
    through_the_panel(port, Method::POST, &path, headers, Some(TOKEN), Some(&json!({}))).await
}

/// The answer of a custom API once it answers : its first call waits for the image of its sandboxes, which this
/// machine may have to build, and for a sandbox to start.
async fn answer(port: u16, api_path: &str, name: &str, headers: &[(&str, &str)]) -> Value {
    let started = Instant::now();
    loop {
        let (status, said) = call(port, api_path, name, headers).await;
        if status == 200 {
            return said;
        }
        assert!(started.elapsed() < FIRST_CALL, "{name} did not answer in time : {status} {}", short(&said));
        eprintln!("{name} : {status} {}", short(&said));
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

/// The answer of a call which has to work at once : the sandboxes of its group are there.
async fn answered(port: u16, api_path: &str, name: &str, headers: &[(&str, &str)]) -> Value {
    let (status, said) = call(port, api_path, name, headers).await;
    assert_eq!(status, 200, "{name} : {}", short(&said));
    said
}

/// The ports of the sandboxes which ran the code of an answer (`runBy` of its meta data).
fn ports_of(said: &Value) -> Vec<u64> {
    said["meta"]["runBy"].as_array().into_iter().flatten().filter_map(|by| by["port"].as_u64()).collect()
}

/// The body of a custom API as the panel saves it.
fn body_of(user: &str, name: &str, more: &str, code: &str) -> Value {
    json!({ "user": user, "apiDocs": "", "functionBasicInfo": info(name, more), "functionCode": code })
}

/// The account of a new installation : its id and its path.
async fn account(installation: &mut Installation) -> (String, String) {
    let admin = installation.first_admin().await;
    (admin["_id"].as_str().expect("an id").to_owned(), admin["apiPath"].as_str().expect("a path").to_owned())
}

/// Sets the settings of the sandboxes of an account (`settings.sandbox`), as the page of the sandboxes saves them.
async fn set_sandbox_settings(installation: &Installation, user: &str, sandbox: Value) {
    let person = installation.panel.data(Method::GET, &format!("/api/sites/users/{user}"), None).await;
    let mut settings = person["settings"].clone();
    if !settings.is_object() {
        settings = json!({});
    }
    settings["sandbox"] = sandbox;
    installation
        .panel
        .data(Method::PUT, &format!("/api/sites/users/{user}"), Some(&json!({ "settings": settings })))
        .await;
}

/// What the server answers a save of a custom API it refuses : the status and the message.
async fn refused(installation: &Installation, body: &Value) -> (u16, String) {
    let (status, said) = installation.panel.ask(Method::POST, "/api/sites/functions", Some(body)).await;
    let message = said["errors"][0]["message"].as_str().unwrap_or_default().to_owned();
    (status, message)
}

/// The JSON a runtime prints of its version : `bun --version`.
fn version_of(program: &str) -> Option<String> {
    let output = std::process::Command::new(program).arg("--version").output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().trim_start_matches('v').to_owned())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_custom_apis_of_a_group_on_bun_share_its_sandboxes() {
    let Some(mut installation) = Installation::start("separate_sandboxes_bun", &[IMAGES]).await else { return };
    let (user, api_path) = account(&mut installation).await;
    let port = installation.port;
    // The JavaScript of the account runs on Node.js 22 : the group on Bun does not take that version (its image was
    // built from `oven/bun:22-slim`, which is none).
    set_sandbox_settings(
        &installation,
        &user,
        json!({ "environments": { "javascript": { "runtime": "node", "version": "22" } } }),
    )
    .await;
    let reports = format!(
        "separateSandboxSettings: {{ enableSeparateSandboxForThis: 'reports', runtime: 'bun', version: '1', sandboxCount: 1, packages: {{ sandboxPackages: [{{ name: 'is-odd', version: '3.0.1' }}] }}, dockerFileOfSandbox: '{}' }},",
        marked("reports")
    );
    installation
        .panel
        .data(Method::POST, "/api/sites/functions", Some(&body_of(&user, "bun_reports", &reports, PROBE)))
        .await;
    // A second API of the group, which names nothing of it but the group and a package, with a hook in its version.
    let mut more = body_of(
        &user,
        "bun_reports_more",
        "separateSandboxSettings: { enableSeparateSandboxForThis: 'reports', packages: { sandboxPackages: [{ name: 'left-pad', version: '1.3.0' }] } },",
        PROBE,
    );
    more["versions"] = json!([{
        "version": "-1", "name": "Original", "apiCodeStr": PROBE, "isActive": true,
        "preHooks": [{ "_id": bson::oid::ObjectId::new().to_hex(), "name": "where", "isActive": true, "hookCode": HOOK }],
        "postHooks": [],
    }]);
    installation.panel.data(Method::POST, "/api/sites/functions", Some(&more)).await;

    // One runner of one sandbox of the group takes every call which asks for the oldest sandbox. (The call which
    // starts the sandbox is handed to none : it waited for it.)
    let pinned = [("x-am-meta", "true"), ("x-am-run-in-sandbox", "1")];
    answer(port, &api_path, "bun_reports", &pinned).await;
    let first = answered(port, &api_path, "bun_reports", &pinned).await;
    let data = &first["data"];
    // On Bun in the version of the group, in its image, with the packages of every API of the group.
    assert!(data["bun"].as_str().is_some_and(|version| version.starts_with("1.")), "{}", short(&first));
    assert_eq!(data["marker"], json!("reports"), "{}", short(&first));
    assert_eq!((&data["isOdd"], &data["leftPad"]), (&json!("function"), &json!("function")), "{}", short(&first));
    // The caller who asks is told the group, the runtime, the sandbox.
    let ran_by = first["meta"]["runBy"].as_array().cloned().unwrap_or_default();
    assert_eq!(ran_by.len(), 2, "the one which ran it and the one which handed it on : {}", short(&first));
    for by in &ran_by {
        assert_eq!(by["enableSeparateSandboxForThis"], json!("reports"), "{}", short(by));
        assert_eq!(by["runtime"], json!("bun"), "{}", short(by));
        assert_eq!(by["runOnNativeProcess"], json!(false), "{}", short(by));
        assert_eq!(by["allowAllPackagesOfAdmin"], json!(false), "{}", short(by));
    }
    let sandbox = ports_of(&first);
    assert!(sandbox.len() == 2 && sandbox[0] == sandbox[1], "{}", short(&first));

    // The other API of the group, and the hook of its version, run in the same sandbox, in the same runner.
    let other = answered(port, &api_path, "bun_reports_more", &pinned).await;
    assert_eq!(other["data"]["pid"], data["pid"], "{}", short(&other));
    assert_eq!(other["data"]["hookPid"], data["pid"], "the hook ran where the API runs : {}", short(&other));
    assert_eq!(other["data"]["bun"], data["bun"], "{}", short(&other));
    let ports = ports_of(&other);
    assert!(ports.len() >= 2 && ports.iter().all(|port| *port == sandbox[0]), "{}", short(&other));
    for by in other["meta"]["runBy"].as_array().into_iter().flatten() {
        assert_eq!(
            (&by["enableSeparateSandboxForThis"], &by["runtime"]),
            (&json!("reports"), &json!("bun")),
            "{}",
            short(by)
        );
    }
    // A caller who does not ask is told nothing ; the code runs in the group all the same.
    let quiet = answered(port, &api_path, "bun_reports_more", &[]).await;
    assert_eq!((quiet.get("meta"), &quiet["data"]["marker"]), (None, &json!("reports")), "{}", short(&quiet));

    // An API of the group which says otherwise than the group is refused, in words.
    let said = "the custom APIs of a group share its sandboxes, and so what they are made of. Name it in one of them only, or the same in each.";
    let other_version = body_of(
        &user,
        "bun_reports_old",
        "separateSandboxSettings: { enableSeparateSandboxForThis: 'reports', version: '1.2' },",
        PROBE,
    );
    assert_eq!(
        refused(&installation, &other_version).await,
        (400, format!("The custom API 'bun_reports' of the group 'reports' names the version '1' : {said}"))
    );
    let other_package = body_of(
        &user,
        "bun_reports_odd",
        "separateSandboxSettings: { enableSeparateSandboxForThis: 'reports', packages: { sandboxPackages: [{ name: 'is-odd', version: '3.0.0' }] } },",
        PROBE,
    );
    assert_eq!(
        refused(&installation, &other_package).await,
        (
            400,
            format!(
                "The custom API 'bun_reports' of the group 'reports' names the package 'is-odd' in version '3.0.1' : {said}"
            )
        )
    );
    // Settings which can not be made : a runtime API Maker does not know, a runtime without a group.
    let python = body_of(
        &user,
        "bun_python",
        "separateSandboxSettings: { enableSeparateSandboxForThis: 'x', runtime: 'python' },",
        PROBE,
    );
    assert_eq!(
        refused(&installation, &python).await,
        (400, "'python' is no known runtime. The runtimes of JavaScript / TypeScript : node, bun, deno.".to_owned())
    );
    let alone = body_of(&user, "bun_alone", "separateSandboxSettings: { runtime: 'bun' },", PROBE);
    let (status, message) = refused(&installation, &alone).await;
    assert_eq!(status, 400);
    assert!(message.starts_with("separateSandboxSettings names its runtime but no group"), "{message}");
    // The same API saved again with what it said is one more save of the group.
    let mut again = body_of(
        &user,
        "bun_reports_more",
        "separateSandboxSettings: { enableSeparateSandboxForThis: 'reports', packages: { sandboxPackages: [{ name: 'left-pad', version: '1.3.0' }] } },",
        PROBE,
    );
    let stored = installation.panel.rows("functions", &user).await;
    let id = stored
        .iter()
        .find(|api| api["name"] == json!("bun_reports_more"))
        .and_then(|api| api["_id"].as_str())
        .expect("the API");
    again["_id"] = json!(id);
    let (status, said) = installation.panel.ask(Method::PUT, &format!("/api/sites/functions/{id}"), Some(&again)).await;
    assert_eq!(status, 200, "{}", short(&said));

    // The code of the account outside the group runs on Node.js 22, as its settings say.
    installation.panel.data(Method::POST, "/api/sites/functions", Some(&body_of(&user, "plain_node", "", PROBE))).await;
    let plain = answer(port, &api_path, "plain_node", &[("x-am-meta", "true")]).await;
    assert!(plain["data"]["node"].as_str().is_some_and(|version| version.starts_with("22.")), "{}", short(&plain));
    assert_eq!((&plain["data"]["bun"], &plain["data"]["marker"]), (&Value::Null, &Value::Null), "{}", short(&plain));
    installation.end().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_group_has_its_sandbox_count_and_its_oldest_sandboxes() {
    let Some(mut installation) = Installation::start("separate_sandboxes_count", &[IMAGES]).await else { return };
    let (user, api_path) = account(&mut installation).await;
    let port = installation.port;
    let busy = "separateSandboxSettings: { enableSeparateSandboxForThis: 'busy', sandboxCount: 2 },";
    installation.panel.data(Method::POST, "/api/sites/functions", Some(&body_of(&user, "busy", busy, PROBE))).await;
    let single = "separateSandboxSettings: { enableSeparateSandboxForThis: 'single', sandboxCount: 1 },";
    installation.panel.data(Method::POST, "/api/sites/functions", Some(&body_of(&user, "single", single, PROBE))).await;
    let meta = [("x-am-meta", "true")];

    // The group may have two sandboxes : while the first takes calls, the second starts, and the calls meet both.
    let oldest = ports_of(&answer(port, &api_path, "busy", &meta).await)[0];
    let started = Instant::now();
    let mut met = BTreeSet::new();
    while met.len() < 2 {
        met.extend(ports_of(&answered(port, &api_path, "busy", &meta).await));
        assert!(started.elapsed() < Duration::from_secs(180), "the second sandbox of the group : {met:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(met.contains(&oldest), "{met:?}");
    for _ in 0..10 {
        let said = answered(port, &api_path, "busy", &meta).await;
        assert!(
            ports_of(&said).iter().all(|port| met.contains(port)),
            "never more than two : {met:?} {}",
            short(&said)
        );
    }
    // `x-am-run-in-sandbox: 1` : every call meets the oldest sandbox of the group, and says it was handed to it.
    let pinned = [("x-am-meta", "true"), ("x-am-run-in-sandbox", "1")];
    for _ in 0..10 {
        let said = answered(port, &api_path, "busy", &pinned).await;
        assert_eq!(ports_of(&said), [oldest, oldest], "{}", short(&said));
        let handed: Vec<&Value> =
            said["meta"]["runBy"].as_array().into_iter().flatten().map(|by| &by["publishToRedis"]).collect();
        assert_eq!(handed, [&json!(false), &json!(true)], "{}", short(&said));
    }
    // `x-am-run-in-sandbox: 2` : the calls meet the two oldest ones ; more than there are : the ones there are.
    for asked in ["2", "5"] {
        let mut both = BTreeSet::new();
        for _ in 0..12 {
            both.extend(ports_of(
                &answered(port, &api_path, "busy", &[("x-am-meta", "true"), ("x-am-run-in-sandbox", asked)]).await,
            ));
        }
        assert_eq!(both, met, "{asked}");
    }
    // `0`, or what is no number : any sandbox, as without the header.
    for any in ["0", "x"] {
        let said = answered(port, &api_path, "busy", &[("x-am-meta", "true"), ("x-am-run-in-sandbox", any)]).await;
        assert_eq!(ports_of(&said).len(), 1, "handed to none : {}", short(&said));
    }
    // A group of one sandbox has one, however many calls it takes, and its sandboxes are its own.
    let mut alone = BTreeSet::new();
    alone.extend(ports_of(&answer(port, &api_path, "single", &meta).await));
    for _ in 0..10 {
        alone.extend(ports_of(&answered(port, &api_path, "single", &meta).await));
    }
    assert_eq!(alone.len(), 1, "{alone:?}");
    assert!(alone.is_disjoint(&met), "the sandboxes of a group are its own : {alone:?} {met:?}");
    // Two calls at once in the group of one sandbox : the second does not start another one.
    let (left, right) =
        tokio::join!(answered(port, &api_path, "single", &meta), answered(port, &api_path, "single", &meta));
    assert_eq!(ports_of(&left), ports_of(&right));
    installation.end().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_sandboxes_of_a_group_and_of_an_account_give_their_place_after_their_restart() {
    let Some(mut installation) = Installation::start("separate_sandboxes_restart", &[IMAGES]).await else { return };
    let (user, api_path) = account(&mut installation).await;
    let port = installation.port;
    // The least there is : a restart costs the start of a sandbox.
    let restart = Duration::from_secs(60);
    let renewed = format!(
        "separateSandboxSettings: {{ enableSeparateSandboxForThis: 'renewed', sandboxCount: 2, autoRestart: {{ afterTheseMuchSeconds: {} }} }},",
        restart.as_secs()
    );
    installation
        .panel
        .data(Method::POST, "/api/sites/functions", Some(&body_of(&user, "renewed", &renewed, PROBE)))
        .await;
    let kept = "separateSandboxSettings: { enableSeparateSandboxForThis: 'kept', sandboxCount: 1 },";
    installation.panel.data(Method::POST, "/api/sites/functions", Some(&body_of(&user, "kept", kept, PROBE))).await;
    let meta = [("x-am-meta", "true")];
    let pinned = [("x-am-meta", "true"), ("x-am-run-in-sandbox", "1")];

    // The sandboxes of the group before their time is over, and the one of the group without a restart.
    let mut before = BTreeSet::new();
    before.extend(ports_of(&answer(port, &api_path, "renewed", &meta).await));
    let started = Instant::now();
    let kept_port = ports_of(&answer(port, &api_path, "kept", &meta).await)[0];
    while started.elapsed() < restart {
        before.extend(ports_of(&answered(port, &api_path, "renewed", &meta).await));
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    // Once their time is over they give their place to new ones : no call fails meanwhile (`answered`), and the
    // calls which ask for the oldest sandbox meet a new one in the end.
    let waiting = Instant::now();
    let newest = loop {
        let ports = ports_of(&answered(port, &api_path, "renewed", &pinned).await);
        if !ports.iter().any(|port| before.contains(port)) {
            break ports[0];
        }
        assert!(waiting.elapsed() < Duration::from_secs(180), "the sandboxes did not give their place : {before:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    for _ in 0..5 {
        assert_eq!(ports_of(&answered(port, &api_path, "renewed", &pinned).await), [newest, newest]);
    }
    // The group without a restart keeps its sandbox.
    assert_eq!(ports_of(&answered(port, &api_path, "kept", &meta).await), [kept_port]);

    // The sandboxes of the account restart after its own time (`automaticSandboxRestartInSeconds`), the ones of a
    // group after the time of the group only.
    set_sandbox_settings(&installation, &user, json!({ "automaticSandboxRestartInSeconds": restart.as_secs() })).await;
    installation.panel.data(Method::POST, "/api/sites/functions", Some(&body_of(&user, "of_account", "", PROBE))).await;
    let of_account = ports_of(&answer(port, &api_path, "of_account", &meta).await)[0];
    let kept_now = ports_of(&answer(port, &api_path, "kept", &meta).await)[0];
    tokio::time::sleep(restart).await;
    let waiting = Instant::now();
    loop {
        let ports = ports_of(&answered(port, &api_path, "of_account", &meta).await);
        if !ports.contains(&of_account) {
            break;
        }
        assert!(waiting.elapsed() < Duration::from_secs(180), "the sandbox of the account did not give its place");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(ports_of(&answered(port, &api_path, "kept", &meta).await), [kept_now]);
    installation.end().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn code_on_the_machine_of_the_server_runs_on_the_runtime_of_its_group() {
    let (Some(bun), Some(node)) = (version_of("bun"), version_of("node")) else {
        eprintln!("Bun or Node.js is not on this machine : skipped");
        return;
    };
    let Some(mut installation) = Installation::start("separate_sandboxes_native", &[IMAGES]).await else { return };
    let (user, api_path) = account(&mut installation).await;
    let port = installation.port;
    let on_bun = format!(
        "runOnNativeProcess: true,\n    separateSandboxSettings: {{ enableSeparateSandboxForThis: 'native', runtime: 'bun', version: '1', sandboxCount: 2, dockerFileOfSandbox: '{}' }},",
        marked("native")
    );
    installation
        .panel
        .data(Method::POST, "/api/sites/functions", Some(&body_of(&user, "native_bun", &on_bun, PROBE)))
        .await;
    let on_node = "runOnNativeProcess: true,\n    separateSandboxSettings: { enableSeparateSandboxForThis: 'native_node', runtime: 'node' },";
    installation
        .panel
        .data(Method::POST, "/api/sites/functions", Some(&body_of(&user, "native_node", on_node, PROBE)))
        .await;

    for (name, runtime, version) in [("native_bun", "bun", &bun), ("native_node", "node", &node)] {
        let said = answer(port, &api_path, name, &[("x-am-meta", "true"), ("x-am-run-in-sandbox", "1")]).await;
        // The runtime of the machine, in its own version : no image of the group is anything to it.
        let field = if runtime == "bun" { "bun" } else { "node" };
        assert_eq!(said["data"][field], json!(version), "{name} : {}", short(&said));
        assert_eq!(said["data"]["marker"], Value::Null, "{name} : {}", short(&said));
        let ran_by = said["meta"]["runBy"].as_array().cloned().unwrap_or_default();
        assert_eq!(ran_by.len(), 1, "{name} : no sandbox, nothing handed on : {}", short(&said));
        let by = &ran_by[0];
        assert_eq!(
            (&by["port"], &by["runtime"], &by["runOnNativeProcess"]),
            (&Value::Null, &json!(runtime), &json!(true)),
            "{}",
            short(by)
        );
        assert!(
            by.get("enableSeparateSandboxForThis").is_none_or(Value::is_null),
            "in no sandbox of its group : {}",
            short(by)
        );
    }
    installation.end().await;
}
