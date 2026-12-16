//! The engine webhooks of an account through the routes, on every machine : what a call checks, with a registry of npm of
//! the test ; a run which fails, and what it says ; the calls the page shows ; one run at a time ; what goes with the
//! account. A run which installs a version is in `api-maker-be/tests/deploy_in_place.rs`, on Linux. The refusals of a
//! person, of an address and of a developer are in the sheet ADMIN_PAGES of the API tests.
//!
//! The test needs what a server needs (`tests/common`) : it does nothing without it.

#![expect(clippy::expect_used, reason = "a test says what it expects")]

use std::time::{Duration, Instant};

use http::Method;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

mod common;

use common::{Installation, for_the_way, short};

/// The version this server says it runs : the one of the workspace.
const THIS_VERSION: &str = env!("CARGO_PKG_VERSION");
const NEWER: &str = "99.0.0";
const OLDER: &str = "0.0.1";
const TOKEN_OF_THE_HOOK: &str = "token_of_the_test";
const SECRET_OF_THE_HOOK: &str = "the secret of the test";

/// The message of the first error of an answer.
fn message(answer: &(u16, Value)) -> String {
    answer.1["errors"][0]["message"].as_str().unwrap_or_default().to_owned()
}

/// A registry of npm on a free port, with three versions of the package, whatever its name. Its package is no package :
/// this server says why it can not take it, as a run which fails says it.
async fn registry() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let address = format!("http://{}", listener.local_addr().expect("an address"));
    let dist = json!({ "dist": { "tarball": format!("{address}/package.tgz"), "integrity": "sha512-AAAA" } });
    let metadata = json!({
        "dist-tags": { "latest": NEWER },
        "versions": { NEWER: dist, THIS_VERSION: dist, OLDER: dist },
    })
    .to_string();
    tokio::spawn(async move {
        while let Ok((mut connection, _)) = listener.accept().await {
            let metadata = metadata.clone();
            tokio::spawn(async move {
                let mut asked = Vec::new();
                let mut buffer = [0_u8; 4096];
                while !asked.windows(4).any(|end| end == b"\r\n\r\n") {
                    match connection.read(&mut buffer).await {
                        Ok(0) | Err(_) => return,
                        Ok(read) => asked.extend_from_slice(&buffer[..read]),
                    }
                }
                let body = if asked.starts_with(b"GET /package.tgz") { "not a package".to_owned() } else { metadata };
                let head = format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
                let _ = connection.write_all(head.as_bytes()).await;
                let _ = connection.write_all(body.as_bytes()).await;
            });
        }
    });
    address
}

/// A connection to the Redis of the test.
async fn redis_of_the_test() -> redis::aio::MultiplexedConnection {
    let address = std::env::var("AM_TEST_REDIS").expect("the Redis of the test");
    let client = redis::Client::open(format!("redis://{address}")).expect("a Redis");
    client.get_multiplexed_async_connection().await.expect("a connection to Redis")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_engine_webhook_checks_what_it_is_asked_runs_one_at_a_time_and_keeps_its_calls() {
    // The registry this server asks : the one a process names in its environment, as npm has it.
    let address = registry().await;
    #[expect(unsafe_code, reason = "before the server of this test starts, and this file has this one test")]
    unsafe {
        std::env::set_var("npm_config_registry", &address);
    }
    let Some(mut installation) = Installation::start("engine_hooks", &[]).await else { return };
    // What a new installation makes by itself (its first administrator, with its sample data and its secrets) is done
    // before the first call : a secret saved flushes the caches, and the calls of the webhook are kept with them. On a
    // busy machine it ended after the first calls, and they were gone (seen 2026-11-08).
    installation.first_admin().await;
    let root = installation.root().await;
    let user = root["_id"].as_str().expect("an id").to_owned();
    let api_path = root["apiPath"].as_str().expect("the path of the account").to_owned();
    let panel = &installation.panel;

    let hook_row = |allow_downgrade: bool| {
        json!({
            "name": "Release pipeline", "hookUrl": "release_of_the_test", "hookAccessToken": TOKEN_OF_THE_HOOK,
            "allowedIPs": [], "allowDowngrade": allow_downgrade, "active": true, "user": user,
        })
    };
    let mut new_hook = hook_row(false);
    new_hook["hookSecret"] = json!(for_the_way(SECRET_OF_THE_HOOK));
    let made = panel.data(Method::POST, "/api/sites/engine-hooks", Some(&new_hook)).await;
    assert!(made["hookSecret"].is_null(), "a secret is never answered : {}", short(&made));
    let hook_id = made["_id"].as_str().expect("an id").to_owned();
    let row_route = format!("/api/sites/engine-hooks/{hook_id}");

    // A call as a pipeline sends it : none of the tokens of the panel.
    let call_route = format!("/api/sites/engine-update/{api_path}/release_of_the_test");
    let call = |version: &str, dry_run: bool| {
        let (route, mut body) = (
            call_route.clone(),
            json!({ "token": TOKEN_OF_THE_HOOK, "secret": SECRET_OF_THE_HOOK, "version": version }),
        );
        if dry_run {
            body["dryRun"] = json!(true);
        }
        async move { panel.ask_as(None, Method::POST, &route, Some(&body)).await }
    };

    // ---- what a dry run says

    let upgrade = call(NEWER, true).await;
    assert_eq!(upgrade.0, 200, "{}", short(&upgrade.1));
    let answer = &upgrade.1["data"];
    assert_eq!(answer["state"], "CHECKED");
    assert_eq!(answer["direction"], "UPGRADE");
    assert_eq!(answer["version"], NEWER);
    assert_eq!(answer["from"], THIS_VERSION);
    assert!(answer["message"].as_str().is_some_and(|said| said.contains("Nothing was installed")), "{answer}");
    assert!(answer["caller"].is_null(), "who calls knows where it calls from : {answer}");

    let latest = call("latest", true).await;
    assert_eq!(latest.1["data"]["asked"], "latest", "{}", short(&latest.1));
    assert_eq!(latest.1["data"]["version"], NEWER, "latest is what the registry tags");

    // The quiet mark of the admin panel reads the same tag : a new version is out.
    let engine_version = panel.data(Method::GET, "/api/sites/instances/settings/engine-version", None).await;
    assert_eq!(engine_version, json!({ "current": THIS_VERSION, "latest": NEWER, "newer": true }));

    let same = call(THIS_VERSION, true).await;
    assert_eq!(same.1["data"]["direction"], "NONE", "{}", short(&same.1));
    assert!(
        same.1["data"]["message"].as_str().is_some_and(|said| said.contains("every server runs")),
        "{}",
        short(&same.1)
    );

    // In the query, by GET, for a tool which can only open an address.
    let query = format!(
        "{call_route}?token={TOKEN_OF_THE_HOOK}&secret=the%20secret%20of%20the%20test&version={NEWER}&dryRun=true"
    );
    let by_get = panel.ask_as(None, Method::GET, &query, None).await;
    assert_eq!(by_get.0, 200, "{}", short(&by_get.1));
    assert_eq!(by_get.1["data"]["state"], "CHECKED");

    // `dryRun` said false is no dry run : this version runs already, so nothing has to start for it.
    let not_dry =
        json!({ "token": TOKEN_OF_THE_HOOK, "secret": SECRET_OF_THE_HOOK, "version": THIS_VERSION, "dryRun": "false" });
    let unchanged = panel.ask_as(None, Method::POST, &call_route, Some(&not_dry)).await;
    assert_eq!(unchanged.1["data"]["state"], "UNCHANGED", "{}", short(&unchanged.1));

    // ---- what a call may not do

    let missing = call("7.7.7", true).await;
    assert_eq!(missing.0, 400, "{}", short(&missing.1));
    assert!(message(&missing).contains("has no version '7.7.7'"), "{}", short(&missing.1));

    let downgrade = call(OLDER, true).await;
    assert_eq!(downgrade.0, 403, "{}", short(&downgrade.1));
    assert!(message(&downgrade).contains("does not downgrade"), "{}", short(&downgrade.1));

    // Downgrades allowed on the page : the same call goes through. Edited without a secret, as the page does it.
    panel.data(Method::PUT, &format!("{row_route}?select=_id"), Some(&hook_row(true))).await;
    let downgrade = call(OLDER, true).await;
    assert_eq!(downgrade.0, 200, "the secret stays when an edit names none : {}", short(&downgrade.1));
    assert_eq!(downgrade.1["data"]["direction"], "DOWNGRADE");

    // A new secret on the page : the old one is refused at once.
    let mut new_secret = hook_row(true);
    new_secret["hookSecret"] = json!(for_the_way("another secret"));
    panel.data(Method::PUT, &format!("{row_route}?select=_id"), Some(&new_secret)).await;
    let old_secret = call(NEWER, true).await;
    assert_eq!(old_secret.0, 401, "{}", short(&old_secret.1));
    let with_new = json!({ "token": TOKEN_OF_THE_HOOK, "secret": "another secret", "version": NEWER, "dryRun": true });
    let with_new = panel.ask_as(None, Method::POST, &call_route, Some(&with_new)).await;
    assert_eq!(with_new.0, 200, "{}", short(&with_new.1));
    let mut back = hook_row(true);
    back["hookSecret"] = json!(for_the_way(SECRET_OF_THE_HOOK));
    panel.data(Method::PUT, &format!("{row_route}?select=_id"), Some(&back)).await;

    // A secret which can not be read is no secret : no webhook is made that nobody could ever call.
    let mut unreadable = hook_row(false);
    unreadable["hookUrl"] = json!("another_hook_of_the_test");
    unreadable["hookSecret"] = json!("not encrypted for the way");
    let refused = panel.ask(Method::POST, "/api/sites/engine-hooks", Some(&unreadable)).await;
    assert_eq!(refused.0, 400, "{}", short(&refused.1));
    assert_eq!(message(&refused), "Please provide hook secret.");

    // ---- one run at a time

    let status_route = format!("{call_route}/status");
    let credentials = json!({ "token": TOKEN_OF_THE_HOOK, "secret": SECRET_OF_THE_HOOK });
    let none_yet = panel.ask_as(None, Method::POST, &status_route, Some(&credentials)).await;
    assert_eq!(none_yet.0, 404, "the calls so far started nothing : {}", short(&none_yet.1));

    let mut redis = redis_of_the_test().await;
    let lock = "AM:temp:internal:engine-hook-running";
    let () = redis::cmd("SET")
        .arg(lock)
        .arg("another run")
        .arg("PX")
        .arg(60_000)
        .query_async(&mut redis)
        .await
        .expect("set");
    let busy = call(NEWER, false).await;
    assert_eq!(busy.0, 400, "{}", short(&busy.1));
    assert!(message(&busy).contains("runs already"), "{}", short(&busy.1));
    let () = redis::cmd("DEL").arg(lock).query_async(&mut redis).await.expect("deleted");

    // ---- a run which fails : answered at once, and the status says why

    let started = call(NEWER, false).await;
    assert_eq!(started.0, 200, "{}", short(&started.1));
    assert_eq!(started.1["data"]["state"], "RUNNING");
    let deploy_id = started.1["data"]["deployId"].as_str().expect("the name of the run").to_owned();

    let with_id = json!({ "token": TOKEN_OF_THE_HOOK, "secret": SECRET_OF_THE_HOOK, "deployId": deploy_id });
    let waited = Instant::now();
    let finished = loop {
        let (status, answer) = panel.ask_as(None, Method::POST, &status_route, Some(&with_id)).await;
        assert_eq!(status, 200, "{}", short(&answer));
        if answer["data"]["state"] != "RUNNING" {
            break answer["data"].clone();
        }
        assert!(waited.elapsed() < Duration::from_secs(120), "the run did not end : {}", short(&answer));
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    assert_eq!(finished["state"], "FAILED", "this server can not update itself : {finished}");
    assert!(finished["message"].as_str().is_some_and(|said| !said.is_empty()), "it says why : {finished}");
    assert!(finished["finishedAt"].is_number(), "{finished}");
    assert_eq!(finished["servers"][0]["version"], THIS_VERSION, "and what the servers run : {finished}");

    // Without its name, the status is the one of the last run : a refused call is no run.
    let wrong = json!({ "token": TOKEN_OF_THE_HOOK, "secret": "not the secret", "version": NEWER });
    assert_eq!(panel.ask_as(None, Method::POST, &call_route, Some(&wrong)).await.0, 401);
    let last = panel.ask_as(None, Method::POST, &status_route, Some(&credentials)).await;
    assert_eq!(last.1["data"]["deployId"], json!(deploy_id), "{}", short(&last.1));
    let unknown =
        json!({ "token": TOKEN_OF_THE_HOOK, "secret": SECRET_OF_THE_HOOK, "deployId": "1000000000000-00000000" });
    assert_eq!(panel.ask_as(None, Method::POST, &status_route, Some(&unknown)).await.0, 404);

    // The lock went with the end of the run : another one can start.
    let again = call(NEWER, false).await;
    assert_eq!(again.1["data"]["state"], "RUNNING", "{}", short(&again.1));
    let again_id =
        json!({ "token": TOKEN_OF_THE_HOOK, "secret": SECRET_OF_THE_HOOK, "deployId": again.1["data"]["deployId"] });
    let waited = Instant::now();
    while panel.ask_as(None, Method::POST, &status_route, Some(&again_id)).await.1["data"]["state"] == "RUNNING" {
        assert!(waited.elapsed() < Duration::from_secs(120), "the second run did not end");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    // ---- what the page shows : every call, the newest first, with where it came from, without a secret

    let calls_route = format!("/api/sites/engine-hooks/{api_path}/recent-calls");
    let of_the_hook = json!({ "hookId": hook_id });
    let calls = panel.data(Method::POST, &calls_route, Some(&of_the_hook)).await;
    let calls = calls.as_array().cloned().expect("a list");
    let states: Vec<&str> = calls.iter().map(|call| call["state"].as_str().unwrap_or_default()).collect();
    for state in ["CHECKED", "UNCHANGED", "REFUSED", "FAILED"] {
        assert!(states.contains(&state), "{state} is not among {states:?}");
    }
    let times: Vec<i64> = calls.iter().map(|call| call["at"].as_i64().unwrap_or_default()).collect();
    assert!(times.windows(2).all(|pair| pair[0] >= pair[1]), "the newest first : {times:?}");
    assert!(calls.iter().all(|call| call["caller"].is_string()), "{calls:?}");
    let text = Value::Array(calls).to_string();
    assert!(!text.contains(SECRET_OF_THE_HOOK) && !text.contains("not the secret"), "{text}");

    // Only the last ones stay, however many come.
    for _ in 0..60 {
        assert_eq!(panel.ask_as(None, Method::POST, &call_route, Some(&wrong)).await.0, 401);
    }
    let kept = panel.data(Method::POST, &calls_route, Some(&of_the_hook)).await;
    assert_eq!(kept.as_array().map(Vec::len), Some(50));
    assert!(kept[0]["message"] == "A wrong secret.", "{}", short(&kept[0]));

    let cleared = panel
        .data(Method::POST, &format!("/api/sites/engine-hooks/{api_path}/clear-recent-calls"), Some(&of_the_hook))
        .await;
    assert_eq!(cleared, json!([]));
    assert_eq!(panel.data(Method::POST, &calls_route, Some(&of_the_hook)).await, json!([]));

    // ---- what goes with the account

    let second = json!({
        "name": "Second", "email": "second-of-the-hooks@example.com", "password": for_the_way("the password of the second"),
        "apiPath": "secondofthehooks", "userType": "ADMIN", "active": true,
    });
    let second = panel.data(Method::POST, "/api/sites/users", Some(&second)).await;
    let second_id = second["_id"].as_str().expect("an id").to_owned();
    let mut of_second = hook_row(false);
    of_second["user"] = json!(second_id);
    of_second["hookSecret"] = json!(for_the_way(SECRET_OF_THE_HOOK));
    panel.data(Method::POST, "/api/sites/engine-hooks", Some(&of_second)).await;
    let second_route = "/api/sites/engine-update/secondofthehooks/release_of_the_test";
    let dry = json!({ "token": TOKEN_OF_THE_HOOK, "secret": SECRET_OF_THE_HOOK, "version": NEWER, "dryRun": true });
    assert_eq!(
        panel.ask_as(None, Method::POST, second_route, Some(&dry)).await.0,
        200,
        "the same address, in another account"
    );

    panel.data(Method::DELETE, &format!("/api/sites/users/{second_id}"), None).await;
    assert!(panel.rows("engine-hooks", &second_id).await.is_empty(), "its webhooks go with an account");
    assert_eq!(panel.ask_as(None, Method::POST, second_route, Some(&dry)).await.0, 401);
    assert_eq!(panel.rows("engine-hooks", &user).await.len(), 1, "the ones of another account stay");

    // ---- a webhook removed

    panel.data(Method::DELETE, &row_route, None).await;
    let removed = call(NEWER, true).await;
    assert_eq!(removed.0, 401, "{}", short(&removed.1));

    installation.end().await;
}
