//! How many sandboxes an account runs on the servers, and how long an idle one stays, through a whole server : what
//! the card of the sandboxes of the Sandbox Settings saves and reads, and what the server runs with.
//!
//! - Nothing said : the sandboxes of each language are automatic (one sandbox, whose runners grow to the cores of the
//!   server), and an idle one stays the time of the installation.
//! - What every server and each server say (`sandboxCount`, `removeSandboxInactiveSinceMinutes`, `servers`) is saved
//!   with the admin user, read back as the page edits it, and refused in words when it is no count or no minutes.
//! - The overview names every server with its cores (the most runners of each sandbox there) and its automatic count,
//!   and says the count and the minutes this server runs the account with.
//! - The sandboxes follow a change of their count without being made anew : one more starts while the account may
//!   have more, the newest go once it may have fewer, and the oldest keeps its port. They go once idle for the
//!   minutes of the account, read every minute.
//!
//! The tests need what a server needs (`tests/common`) : they do nothing without it. The first call builds the image
//! of the sandboxes of JavaScript, which this machine may have to build.

#![allow(clippy::expect_used, reason = "a test says what it expects")]
#![allow(clippy::print_stderr, reason = "says why a test did nothing, and what a call answered while it waited")]

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use http::Method;
use serde_json::{Value, json};

mod common;

use common::{Installation, TOKEN, for_the_way, short, through_the_panel};

/// The images of the sandboxes of this test are its own (see `separate_sandboxes.rs`).
const IMAGES: (&str, &str) = ("am__sandbox__imageName__sandboxNode", "am/sandbox-capacity-test-node");
/// The installation keeps an idle sandbox for an hour : what goes sooner goes for the minutes of the account.
const INSTALLATION_IDLE: (&str, &str) = ("am__sandbox__removeSandboxInactiveSinceMinutes", "60");
/// How long the first call may wait for the image of the sandboxes.
const FIRST_CALL: Duration = Duration::from_secs(1500);

const DEFAULT_USERS: &str = include_str!("../../am-core/assets/standalone/default-users.json");

/// Code which needs a sandbox (it reads a file) and says its process.
const PROBE: &str = "async function main(g) {\n    require('fs').existsSync('/');\n    return { pid: process.pid };\n}\nmodule.exports = main;\n";

/// The token of the admin a new installation is made with, signed in with its password (the token of the process
/// stands for the captcha).
async fn admin_token(installation: &Installation) -> String {
    let users: Value = serde_json::from_str(DEFAULT_USERS).expect("the default users");
    let admin = users
        .as_array()
        .and_then(|users| users.iter().find(|user| user["userType"] == json!("ADMIN")))
        .cloned()
        .expect("an admin");
    let body = json!({ "email": admin["email"], "password": for_the_way(admin["password"].as_str().expect("a password")), "captcha": TOKEN });
    let (status, answer) = installation.panel.ask_as(None, Method::POST, "/api/sites/users/login", Some(&body)).await;
    assert_eq!(status, 200, "{}", short(&answer));
    answer["data"]["accessToken"].as_str().map(str::to_owned).unwrap_or_else(|| panic!("a token : {}", short(&answer)))
}

/// What a page of the Sandbox Settings answers the admin.
async fn page(installation: &Installation, token: &str, path: &str) -> Value {
    let (status, mut answer) = installation.panel.ask_as(Some(token), Method::GET, path, None).await;
    assert!(status == 200 && answer["success"] == json!(true), "{path} : {status} {}", short(&answer));
    answer["data"].take()
}

/// The settings of the sandboxes of the account, as the page reads them.
async fn sandbox_settings(installation: &Installation, token: &str, user: &str) -> Value {
    let settings = page(installation, token, &format!("/api/sites/users/settings/get-settings?adminId={user}")).await;
    settings["sandbox"].clone()
}

/// The settings of a custom API open to everybody on `/<name>`.
fn info(name: &str) -> String {
    format!(
        "import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = <any>{{\n    name: '{name}',\n    path: '/{name}',\n    requestMethod: T.ERequestMethod.POST,\n    enableCaching: false,\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n}};\nmodule.exports = customApi;\n"
    )
}

/// A call of the custom API by the page of API testing of the admin panel, with the meta data of its run (`x-am-meta`
/// is answered to the panel only) : its status, and the port of the sandbox which ran it.
async fn call(port: u16, api_path: &str) -> (u16, Option<u64>, Value) {
    let path = format!("/api/custom-api/{api_path}/probe");
    let (status, said) =
        through_the_panel(port, Method::POST, &path, &[("x-am-meta", "true")], Some(TOKEN), Some(&json!({}))).await;
    let port = said["meta"]["runBy"].as_array().into_iter().flatten().find_map(|by| by["port"].as_u64());
    (status, port, said)
}

/// The port of the sandbox of a call which has to work at once.
async fn ran_on(port: u16, api_path: &str) -> u64 {
    let (status, ran_on, said) = call(port, api_path).await;
    assert_eq!(status, 200, "{}", short(&said));
    ran_on.unwrap_or_else(|| panic!("a sandbox ran it : {}", short(&said)))
}

/// The ports of the sandboxes of JavaScript of the account on this server, as the overview shows them : the same
/// under the id of this server among the sandboxes of every server (`sandboxesOn`).
async fn sandboxes_here(installation: &Installation, token: &str) -> Vec<u64> {
    let overview = page(installation, token, "/api/sites/sandbox/overview").await;
    let here = overview["server"].as_str().expect("the server which answered").to_owned();
    let ports_of = |field: &dyn Fn(&Value) -> Value| {
        let mut ports: Vec<u64> = overview["environments"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|environment| environment["runtime"] == json!("node"))
            .flat_map(|environment| field(environment).as_array().cloned().unwrap_or_default())
            .filter_map(|sandbox| sandbox["port"].as_u64())
            .collect();
        ports.sort_unstable();
        ports
    };
    let ports = ports_of(&|environment| environment["sandboxes"].clone());
    assert_eq!(ports_of(&|environment| environment["sandboxesOn"][&here].clone()), ports, "{}", short(&overview));
    ports
}

/// Waits until a condition on the sandboxes of the account holds, at most `patience`.
async fn sandboxes_when(
    installation: &Installation,
    token: &str,
    patience: Duration,
    holds: impl Fn(&[u64]) -> bool,
) -> Vec<u64> {
    let started = Instant::now();
    loop {
        let ports = sandboxes_here(installation, token).await;
        if holds(&ports) {
            return ports;
        }
        assert!(started.elapsed() < patience, "the sandboxes did not get there : {ports:?}");
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_sandboxes_of_every_server_and_of_each_are_saved_read_and_followed() {
    let Some(mut installation) = Installation::start("sandbox_capacity", &[IMAGES, INSTALLATION_IDLE]).await else {
        return;
    };
    let admin = installation.first_admin().await;
    let (user, api_path) =
        (admin["_id"].as_str().expect("an id").to_owned(), admin["apiPath"].as_str().expect("a path").to_owned());
    let person = format!("/api/sites/users/{user}");
    let token = admin_token(&installation).await;

    // Nothing said : automatic on every server, the idle minutes of the installation, no server of its own.
    let sandbox = sandbox_settings(&installation, &token, &user).await;
    assert_eq!(sandbox["sandboxCount"], json!(0), "{sandbox}");
    assert_eq!(sandbox["removeSandboxInactiveSinceMinutes"], Value::Null);
    assert_eq!(sandbox["servers"], json!([]));
    let overview = page(&installation, &token, "/api/sites/sandbox/overview").await;
    let here = overview["server"].as_str().expect("the server which answered").to_owned();
    let cores = overview["cores"].as_u64().expect("its cores");
    // Automatic : one sandbox of each language, whose runners grow to the cores of the server.
    let automatic = 1;
    assert_eq!(overview["automaticCount"], json!(automatic));
    assert_eq!(overview["sandboxCount"], json!(automatic));
    assert_eq!((overview["idleMinutes"].as_f64(), overview["defaultIdleMinutes"].as_f64()), (Some(60.0), Some(60.0)));
    let this_one = &overview["servers"][&here];
    assert_eq!(this_one["live"], json!(true), "{this_one}");
    assert_eq!((this_one["cores"].as_u64(), this_one["automaticCount"].as_u64()), (Some(cores), Some(automatic)));
    assert_eq!(this_one["defaultIdleMinutes"].as_f64(), Some(60.0));

    // A count of every server.
    installation.panel.data(Method::PUT, &person, Some(&json!({ "settings.sandbox.sandboxCount": 3 }))).await;
    assert_eq!(sandbox_settings(&installation, &token, &user).await["sandboxCount"], json!(3));
    assert_eq!(page(&installation, &token, "/api/sites/sandbox/overview").await["sandboxCount"], json!(3));

    // What the page saves : automatic on every server, idle ones removed after half an hour ; this server runs 4 and
    // keeps its idle ones, another one 9.
    let servers = json!([
        { "server": here, "name": "this one", "sandboxCount": 4, "removeSandboxInactiveSinceMinutes": 0 },
        { "server": "elsewhere:48246", "name": "server2", "sandboxCount": 9, "removeSandboxInactiveSinceMinutes": null },
    ]);
    let saved = json!({
        "settings.sandbox.sandboxCount": 0,
        "settings.sandbox.removeSandboxInactiveSinceMinutes": 30,
        "settings.sandbox.servers": servers,
    });
    installation.panel.data(Method::PUT, &person, Some(&saved)).await;
    let sandbox = sandbox_settings(&installation, &token, &user).await;
    assert_eq!(sandbox["sandboxCount"], json!(0), "the count saved : {sandbox}");
    assert_eq!(sandbox["removeSandboxInactiveSinceMinutes"].as_f64(), Some(30.0));
    assert_eq!(sandbox["servers"][0]["sandboxCount"], json!(4));
    assert_eq!(sandbox["servers"][0]["removeSandboxInactiveSinceMinutes"].as_f64(), Some(0.0));
    assert_eq!(sandbox["servers"][1]["removeSandboxInactiveSinceMinutes"], Value::Null);
    let stored = installation.panel.data(Method::GET, &person, None).await;
    assert_eq!(stored["settings"]["sandbox"]["servers"][1]["name"], json!("server2"), "{}", short(&stored));
    let overview = page(&installation, &token, "/api/sites/sandbox/overview").await;
    assert_eq!(overview["sandboxCount"], json!(4), "this server's own");
    assert_eq!(overview["idleMinutes"].as_f64(), Some(0.0), "never : this server's own");
    let elsewhere = &overview["servers"]["elsewhere:48246"];
    assert_eq!((elsewhere["live"].clone(), elsewhere["name"].clone()), (json!(false), json!("server2")));
    assert_eq!(elsewhere["cores"], Value::Null, "not known while it is away");

    // What can not be saved is refused in words, and nothing changes.
    for (body, said) in [
        (json!({ "settings.sandbox.sandboxCount": 51 }), "0 for automatic"),
        (json!({ "settings.sandbox.sandboxCount": 2.5 }), "0 for automatic"),
        (json!({ "settings.sandbox.removeSandboxInactiveSinceMinutes": -1 }), "Idle sandboxes are removed after"),
        (json!({ "settings.sandbox.servers": [{ "sandboxCount": 2 }] }), "The settings of a server name it"),
        (json!({ "settings.sandbox.servers": [{ "server": "a" }, { "server": "a" }] }), "has settings twice"),
        (json!({ "settings.sandbox.servers": [{ "server": "a", "sandboxCount": 99 }] }), "The server 'a' : "),
        (json!({ "settings.sandbox.servers": "every one" }), "are a list"),
    ] {
        let (status, answer) = installation.panel.ask(Method::PUT, &person, Some(&body)).await;
        let message = answer["errors"][0]["message"].as_str().unwrap_or_default().to_owned();
        assert!(status == 400 && message.contains(said), "{body} : {status} {}", short(&answer));
    }
    assert_eq!(sandbox_settings(&installation, &token, &user).await, sandbox);

    // A sandbox of the account, one at a time.
    let one = json!({ "settings.sandbox.sandboxCount": 1, "settings.sandbox.servers": [], "settings.sandbox.removeSandboxInactiveSinceMinutes": null });
    installation.panel.data(Method::PUT, &person, Some(&one)).await;
    let api = json!({ "user": user, "apiDocs": "", "functionBasicInfo": info("probe"), "functionCode": PROBE });
    installation.panel.data(Method::POST, "/api/sites/functions", Some(&api)).await;
    let port = installation.port;
    let started = Instant::now();
    let first = loop {
        let (status, ran_on, said) = call(port, &api_path).await;
        if status == 200
            && let Some(ran_on) = ran_on
        {
            break ran_on;
        }
        assert!(started.elapsed() < FIRST_CALL, "the API did not answer in time : {status} {}", short(&said));
        eprintln!("probe : {status} {}", short(&said));
        tokio::time::sleep(Duration::from_secs(3)).await;
    };
    for _ in 0..4 {
        assert_eq!(ran_on(port, &api_path).await, first);
    }
    assert_eq!(sandboxes_here(&installation, &token).await, [first]);

    // Two at a time : the sandbox there stays (a change of the count makes none anew), one more starts as the calls
    // come, and the calls are spread over both.
    installation.panel.data(Method::PUT, &person, Some(&json!({ "settings.sandbox.sandboxCount": 2 }))).await;
    assert_eq!(ran_on(port, &api_path).await, first, "the sandbox which was there takes the first call");
    let started = Instant::now();
    let mut met = BTreeSet::new();
    while met.len() < 2 {
        met.insert(ran_on(port, &api_path).await);
        assert!(started.elapsed() < Duration::from_secs(120), "no second sandbox : {met:?}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(met.contains(&first), "{met:?}");
    let two = sandboxes_here(&installation, &token).await;
    assert_eq!(two.len(), 2, "{two:?}");

    // One again, on this server only : the newest goes once its calls are over, the oldest takes the calls.
    let this_server =
        json!({ "settings.sandbox.servers": [{ "server": here, "name": "this one", "sandboxCount": 1 }] });
    installation.panel.data(Method::PUT, &person, Some(&this_server)).await;
    for _ in 0..4 {
        assert_eq!(ran_on(port, &api_path).await, first, "the oldest sandbox stays");
    }
    sandboxes_when(&installation, &token, Duration::from_secs(60), |ports| ports == [first]).await;

    // Idle for half a minute : the sandbox goes at the next look of the minute, though the installation keeps idle
    // sandboxes for an hour.
    let briefly = json!({ "settings.sandbox.removeSandboxInactiveSinceMinutes": 0.5 });
    installation.panel.data(Method::PUT, &person, Some(&briefly)).await;
    assert_eq!(ran_on(port, &api_path).await, first, "the minutes of the account make no sandbox anew");
    sandboxes_when(&installation, &token, Duration::from_secs(150), <[u64]>::is_empty).await;
    // The next call starts one again.
    let again = ran_on(port, &api_path).await;
    assert_eq!(sandboxes_here(&installation, &token).await, [again]);
    installation.end().await;
}
