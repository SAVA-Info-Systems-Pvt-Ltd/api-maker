//! Schedulers which run on every server, and the locks their runs share (`g.sys.system.getLock`), on two servers of one
//! installation : two servers of this process, on the same database and the same Redis, each with its sandboxes.
//!
//! - A scheduler of every server runs once on each server at each moment, and says where its run is among the runs of
//!   the moment (`g.req.scheduler`).
//! - A scheduler of every runner runs in each runner of the sandbox of its language on each server, and the lock of the
//!   moment is taken by one of all those runs.
//! - The agent of a runner takes the locks and the keys of Redis itself, on its own connection : the server answers
//!   none of those calls (when the cores of the agents are there : `AM_SANDBOX_CORE`, as in `data_types.rs`).
//!
//! Needs what every test of a whole installation needs (`tests/common`).

#![allow(clippy::expect_used, reason = "a test says what it expects")]
#![allow(clippy::print_stderr, reason = "says what was seen")]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use http::Method;
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};

use common::{Installation, Panel, Running};

/// The sandboxes of the test are made from images of their own : another server of the machine keeps its own.
const IMAGES: (&str, &str) = ("am__sandbox__imageName__sandboxNode", "am/sandbox-parallel-test-node");

/// A scheduler of the account, as the panel saves it : every second, in TypeScript.
fn scheduler(user: &str, name: &str, run_on: &str, every: &str, code: &str) -> Value {
    json!({
        "user": user, "name": name, "active": true, "isActive": true, "runOn": run_on,
        "intervalArr": [{ "timeZone": "UTC", "timeInterval": "CUSTOM", "customInterval": every, "active": true }],
        "schedulerCode": code, "codeLanguage": "typescript",
    })
}

/// The state of a scheduler and its last runs, as the panel reads them.
async fn run_info(panel: &Panel, id: &str) -> Value {
    panel
        .data(Method::POST, "/api/sites/schedulers/run-info", Some(&json!({ "schedulerId": id, "intervals": [] })))
        .await
}

/// The runs of a scheduler which ended, by the moment they were for.
fn runs_by_moment(info: &Value) -> BTreeMap<i64, Vec<Value>> {
    let mut moments: BTreeMap<i64, Vec<Value>> = BTreeMap::new();
    for run in info["recentRuns"].as_array().into_iter().flatten() {
        if let Some(moment) = run["firedAt"].as_i64() {
            moments.entry(moment).or_default().push(run.clone());
        }
    }
    moments
}

/// A second server of the installation : another port and another id, the same database and the same Redis.
async fn second_server(installation: &Installation, name: &str, id: &str) -> (Running, u16) {
    let needs = installation.needs(name);
    let root = installation.folder.path().join("second");
    std::fs::create_dir_all(&root).expect("a folder");
    let port = TcpListener::bind("127.0.0.1:0").await.expect("a port").local_addr().expect("an address").port();
    let mut server = Running::start(common::settings(&needs, &root, port, &[IMAGES, ("uniqueServerId", id)]));
    let started = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).await.is_err() {
        if let Some(why) = server.ended() {
            panic!("the second server did not start : {why}");
        }
        assert!(started.elapsed() < Duration::from_secs(120), "the second server did not answer within two minutes");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    (server, port)
}

/// Waits until `seen` finds what it looks for in the state of a scheduler, within `patience`.
async fn until<T>(panel: &Panel, id: &str, patience: Duration, mut seen: impl FnMut(&Value) -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        let info = run_info(panel, id).await;
        if let Some(found) = seen(&info) {
            return found;
        }
        assert!(started.elapsed() < patience, "not seen within {patience:?} : {}", common::short(&info));
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn schedulers_run_on_every_server_and_their_runs_share_one_lock() {
    let name = "parallel_schedulers";
    let first_id = "AM_PARALLEL_A";
    let Some(mut installation) = Installation::start(name, &[IMAGES, ("uniqueServerId", first_id)]).await else {
        return;
    };
    let admin = installation.first_admin().await;
    let user = admin["_id"].as_str().expect("an id").to_owned();
    let second_id = "AM_PARALLEL_B";
    let (mut second, _) = second_server(&installation, name, second_id).await;
    let panel = &installation.panel;

    // Once on each server : two runs at each moment, one on each server, numbered alike on both.
    let code = "import * as T from 'types';\nasync function main(g: T.IAMGlobal) {\n    return g.req.scheduler;\n}\nmodule.exports = main;\n";
    let saved = panel
        .data(
            Method::POST,
            "/api/sites/schedulers",
            Some(&scheduler(&user, "on every server", "EVERY_SERVER", "*/2 * * * * *", code)),
        )
        .await;
    let id = saved["_id"].as_str().expect("the id of the scheduler").to_owned();
    let servers: BTreeSet<String> = [first_id.to_owned(), second_id.to_owned()].into();
    let (info, moment) = until(panel, &id, Duration::from_secs(180), |info| {
        let moment = runs_by_moment(info).into_iter().rev().find(|(_, runs)| runs.len() == 2)?;
        Some((info.clone(), moment))
    })
    .await;
    assert_eq!(info["runOn"], json!("EVERY_SERVER"));
    assert_eq!(info["isRunning"], json!(true));
    let running_on: BTreeSet<String> = info["runningOnServers"]
        .as_array()
        .expect("the servers which run it")
        .iter()
        .map(|server| server["serverId"].as_str().unwrap_or_default().to_owned())
        .collect();
    assert_eq!(running_on, servers, "both servers say they run it");
    let ran_on: BTreeSet<String> =
        moment.1.iter().map(|run| run["serverId"].as_str().unwrap_or_default().to_owned()).collect();
    assert_eq!(ran_on, servers, "one run on each server at the moment {}", moment.0);
    assert!(moment.1.iter().all(|run| run["success"] == json!(true) && run["runOn"] == json!("EVERY_SERVER")));
    // The list of schedulers says where it runs.
    let listed = panel.data(Method::GET, "/api/sites/schedulers/running-on", None).await;
    assert_eq!(listed[&id]["runOn"], json!("EVERY_SERVER"));
    assert_eq!(listed[&id]["servers"].as_array().map(Vec::len), Some(2));

    // Once in every runner of each server : of all the runs of a moment, on both servers, one takes the lock of the
    // moment ; the others are refused it and say so.
    let lock = "import * as T from 'types';\nasync function main(g: T.IAMGlobal) {\n    const lock = await g.sys.system.getLock({ name: `moment-${g.req.scheduler.firedAt}`, ttlSeconds: 60 });\n    if (!lock.acquired) throw new Error('another run holds the lock of this moment');\n    return g.req.scheduler.worker;\n}\nmodule.exports = main;\n";
    let mut changed = scheduler(&user, "on every server", "EVERY_RUNNER", "*/3 * * * * *", lock);
    changed["_id"] = json!(id);
    // The code runs from the version in use : an empty list of versions makes the code of the save the one in use.
    changed["versions"] = json!([]);
    panel.data(Method::PUT, &format!("/api/sites/schedulers/{id}"), Some(&changed)).await;
    let runners = am_settings::machine_cores();
    let (info, moment) = until(panel, &id, Duration::from_secs(300), |info| {
        let moment = runs_by_moment(info).into_iter().rev().find(|(_, runs)| {
            runs.len() == 2 * runners && runs.iter().all(|run| run["runOn"] == json!("EVERY_RUNNER"))
        })?;
        Some((info.clone(), moment))
    })
    .await;
    assert_eq!(info["runOn"], json!("EVERY_RUNNER"));
    let (moment, runs) = moment;
    let won: Vec<&Value> = runs.iter().filter(|run| run["success"] == json!(true)).collect();
    assert_eq!(won.len(), 1, "one run of the moment {moment} took its lock : {runs:?}");
    for run in runs.iter().filter(|run| run["success"] != json!(true)) {
        assert_eq!(run["errorMessage"], json!("another run holds the lock of this moment"), "{run}");
    }
    // Each server ran it in each of its runners, once.
    for server in &servers {
        let mut indexes: Vec<i64> = runs
            .iter()
            .filter(|run| run["serverId"].as_str() == Some(server.as_str()))
            .map(|run| run["runnerIndex"].as_i64().expect("the runner of the run"))
            .collect();
        indexes.sort_unstable();
        let expected: Vec<i64> = (0..i64::try_from(runners).expect("a count")).collect();
        assert_eq!(indexes, expected, "the runners of {server}");
        assert!(runs.iter().all(|run| run["runners"].as_u64() == Some(runners as u64)));
    }

    // Switched off : no server runs it any more.
    let mut off = changed.clone();
    off["isActive"] = json!(false);
    panel.data(Method::PUT, &format!("/api/sites/schedulers/{id}"), Some(&off)).await;
    until(panel, &id, Duration::from_secs(60), |info| (info["isRunning"] == json!(false)).then_some(())).await;
    // A value it does not take is refused.
    let mut wrong = off.clone();
    wrong["runOn"] = json!("SOMEWHERE");
    let (status, answer) = panel.ask(Method::PUT, &format!("/api/sites/schedulers/{id}"), Some(&wrong)).await;
    assert_eq!(status, 400, "{}", common::short(&answer));
    assert!(answer.to_string().contains("ONE_SERVER, EVERY_SERVER or EVERY_RUNNER"), "{}", common::short(&answer));

    second.stop();
    installation.end().await;
}

/// The settings of a custom API open to everybody.
fn settings_of(name: &str) -> String {
    format!(
        "import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = <any>{{\n    name: '{name}',\n    path: '/{name}',\n    requestMethod: T.ERequestMethod.POST,\n    enableCaching: false,\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n    customApiTimeoutInSeconds: 300,\n}};\nmodule.exports = customApi;\n"
    )
}

/// The Redis the keys of the code are kept in (`redisExternal`, the Redis for cache and code) : the one of the test.
fn redis_for_the_keys() -> String {
    let (host, port) = std::env::var("AM_TEST_REDIS")
        .unwrap_or_default()
        .rsplit_once(':')
        .map_or_else(|| ("127.0.0.1".to_owned(), "6379".to_owned()), |(host, port)| (host.to_owned(), port.to_owned()));
    format!(r#"{{nodes: [{{port: {port}, host: "{host}", pass: ""}}]}}"#)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn the_agent_of_a_runner_takes_the_locks_and_the_keys_of_redis_itself() {
    let keys = redis_for_the_keys();
    let Some(mut installation) =
        Installation::start("parallel_locks", &[IMAGES, ("am__redisExternal", keys.as_str())]).await
    else {
        return;
    };
    let admin = installation.first_admin().await;
    let user = admin["_id"].as_str().expect("an id").to_owned();
    let api_path = admin["apiPath"].as_str().expect("a path").to_owned();
    let panel = &installation.panel;
    // The names are of this run : a lock of an earlier run of the test may still be held in the Redis of the test.
    let code = "import * as T from 'types';\nasync function main(g: T.IAMGlobal) {\n    const run = g.req.body.run;\n    const lock = await g.sys.system.getLock({ name: `stock-${run}`, ttlSeconds: 30 });\n    const busy = await g.sys.system.getLock(`stock-${run}`);\n    const kept = await g.sys.system.getLock({ name: `stock-${run}`, token: lock.token, ttlSeconds: 60 });\n    const released = await g.sys.system.releaseLock(lock);\n    const again = await g.sys.system.releaseLock(lock.token);\n    const four = await Promise.all([1, 2, 3, 4].map(() => g.sys.system.getLock({ name: `calls-${run}`, maxHolders: 3 })));\n    const holders = four.filter(held => held.acquired);\n    for (const held of holders) await g.sys.system.releaseLock(held);\n    await g.sys.cache.setKey(`key-${run}`, 'kept', 60);\n    const value = await g.sys.cache.getKey(`key-${run}`);\n    const removed = await g.sys.cache.removeKey(`key-${run}`);\n    return { acquired: lock.acquired, busy: busy.acquired, kept: kept.acquired && kept.token === lock.token, released, again, holders: holders.length, value, removed };\n}\nmodule.exports = main;\n";
    panel
        .data(
            Method::POST,
            "/api/sites/functions",
            Some(&json!({ "user": user, "apiDocs": "", "functionBasicInfo": settings_of("locks"), "functionCode": code })),
        )
        .await;
    let run = uuid::Uuid::new_v4().simple().to_string();
    let before = am_core::sys::calls_answered();
    let (status, answer) = panel
        .ask_as(None, Method::POST, &format!("/api/custom-api/{api_path}/locks"), Some(&json!({ "run": run })))
        .await;
    assert_eq!(status, 200, "{}", common::short(&answer));
    assert_eq!(
        answer["data"],
        json!({ "acquired": true, "busy": false, "kept": true, "released": true, "again": false, "holders": 3, "value": "kept", "removed": true }),
    );
    // With the cores of the agents, the agent of the runner answered every call : the server none.
    if std::env::var_os("AM_SANDBOX_CORE").is_some() {
        assert_eq!(am_core::sys::calls_answered(), before, "the agent of the runner answered every call");
    } else {
        eprintln!("AM_SANDBOX_CORE is not set : the server answered the calls of the sandbox, which has no agent");
    }
    installation.end().await;
}
