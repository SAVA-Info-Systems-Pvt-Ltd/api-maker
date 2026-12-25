//! What a sandbox may take of its server (`settings.sandbox.resources`), through a whole server : what the tab Resources
//! of the Sandbox Settings saves and reads, and what code runs with on every runtime.
//!
//! - They are said for every runtime, for one of them (`environments.<family>.resources`, `runtimes.<name>.resources`) and
//!   for a group of separate sandboxes (`separateSandboxSettings.resources`), each over the one before ; saved and read
//!   back as the page edits them, and refused in words when no sandbox can have them.
//! - Code runs in a container which is held to them, and is never given less than its runtime needs.
//! - Code which needs more memory than it may take is told so in the answer of its API : the other requests of its sandbox
//!   go on, the next one is answered, and the page counts it.
//! - A change of them reaches every sandbox, and no request fails for it.
//!
//! The tests need what a server needs (`tests/common`) : they do nothing without it. The first call of a runtime builds
//! the image of its sandboxes, which this machine may have to build.

#![allow(clippy::expect_used, reason = "a test says what it expects")]
#![allow(clippy::print_stderr, reason = "says why a test did nothing, and what a call answered while it waited")]

use std::collections::BTreeSet;
use std::process::Command;
use std::time::{Duration, Instant};

use http::Method;
use serde_json::{Value, json};

mod common;

use common::{Installation, TOKEN, for_the_way, short, through_the_panel};

/// The images of the sandboxes of these tests are their own (see `separate_sandboxes.rs`).
const IMAGES: (&str, &str) = ("am__sandbox__imageName__sandboxNode", "am/sandbox-resources-test-node");
/// How long the first call of a runtime may wait for the image of its sandboxes.
const FIRST_CALL: Duration = Duration::from_secs(1500);
/// How long the sandboxes may take to follow a change of their resources.
const FOLLOWED: Duration = Duration::from_secs(120);

const DEFAULT_USERS: &str = include_str!("../../am-core/assets/standalone/default-users.json");

/// The token of the admin a new installation is made with, signed in with its password (the token of the process stands
/// for the captcha) : the pages of the sandboxes are the ones of a person.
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

/// The settings of a custom API open to everybody on `/<name>`, with more settings (`more`, lines of TypeScript).
fn info(name: &str, more: &str) -> String {
    format!(
        "import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = <any>{{\n    name: '{name}',\n    path: '/{name}',\n    requestMethod: T.ERequestMethod.POST,\n    enableCaching: false,\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n    {more}\n}};\nmodule.exports = customApi;\n"
    )
}

/// The account of a test, with the requests of its page and of its custom APIs.
struct Tenant {
    installation: Installation,
    user: String,
    api_path: String,
    token: String,
}

impl Tenant {
    async fn new(name: &str) -> Option<Self> {
        let mut installation = Installation::start(name, &[IMAGES]).await?;
        let admin = installation.first_admin().await;
        let text = |name: &str| admin[name].as_str().expect("a text").to_owned();
        let token = admin_token(&installation).await;
        Some(Self { user: text("_id"), api_path: text("apiPath"), token, installation })
    }

    /// Saves settings of the account by their paths, as the page of the sandboxes does.
    async fn set(&self, settings: Value) {
        self.installation.panel.data(Method::PUT, &format!("/api/sites/users/{}", self.user), Some(&settings)).await;
    }

    /// What the account is told when settings can not be saved.
    async fn refused(&self, settings: Value) -> String {
        let person = format!("/api/sites/users/{}", self.user);
        let (status, answer) = self.installation.panel.ask(Method::PUT, &person, Some(&settings)).await;
        assert_eq!(status, 400, "{settings} : {}", short(&answer));
        answer["errors"][0]["message"].as_str().unwrap_or_default().to_owned()
    }

    /// What a page answers the admin.
    async fn page(&self, path: &str) -> Value {
        let (status, mut answer) = self.installation.panel.ask_as(Some(&self.token), Method::GET, path, None).await;
        assert!(status == 200 && answer["success"] == json!(true), "{path} : {status} {}", short(&answer));
        answer["data"].take()
    }

    /// The settings of the sandboxes, as the page reads them.
    async fn settings(&self) -> Value {
        self.page(&format!("/api/sites/users/settings/get-settings?adminId={}", self.user)).await["sandbox"].clone()
    }

    /// What the page shows of the sandboxes.
    async fn overview(&self) -> Value {
        self.page("/api/sites/sandbox/overview").await
    }

    /// What the server offers of every runtime.
    async fn runtimes(&self) -> Vec<Value> {
        let catalog = self.installation.panel.data(Method::GET, "/api/sites/sandbox/catalog", None).await;
        let families = catalog["families"].as_array().cloned().unwrap_or_default();
        families.iter().flat_map(|family| family["runtimes"].as_array().cloned().unwrap_or_default()).collect()
    }

    /// What the page shows of an environment (`node`), or of a group of separate sandboxes (`group:reports`).
    async fn environment(&self, key: &str) -> Value {
        let overview = self.overview().await;
        let list = if key.starts_with("group:") { "groups" } else { "environments" };
        let found = overview[list].as_array().into_iter().flatten().find(|one| one["key"] == json!(key));
        found.cloned().unwrap_or_else(|| panic!("the environment {key} : {}", short(&overview[list])))
    }

    /// Saves a custom API (`runtime` : the one which runs it when it is not the default one).
    async fn api(&self, name: &str, more: &str, runtime: Option<&str>, code: &str) {
        let mut api = json!({
            "user": self.user, "apiDocs": "", "functionBasicInfo": info(name, more), "functionCode": code, "codeLanguage": "typescript",
        });
        if let Some(runtime) = runtime {
            api["codeRuntime"] = json!(runtime);
        }
        self.installation.panel.data(Method::POST, "/api/sites/functions", Some(&api)).await;
    }

    /// The answer of a custom API to the page of API testing, which is told where its code ran.
    async fn call(&self, name: &str, body: &Value) -> (u16, Value) {
        let path = format!("/api/custom-api/{}/{name}", self.api_path);
        let meta = [("x-am-meta", "true")];
        through_the_panel(self.installation.port, Method::POST, &path, &meta, Some(TOKEN), Some(body)).await
    }

    /// The answer of a custom API once it answers : its first call waits for the image of its sandboxes and for one of
    /// them to start.
    async fn first(&self, name: &str) -> Value {
        let started = Instant::now();
        loop {
            let (status, said) = self.call(name, &json!({})).await;
            if status == 200 {
                return said;
            }
            assert!(started.elapsed() < FIRST_CALL, "{name} did not answer in time : {status} {}", short(&said));
            eprintln!("{name} : {status} {}", short(&said));
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    }
}

/// The port of the sandbox which ran the code of an answer.
fn port_of(said: &Value) -> u64 {
    let port = said["meta"]["runBy"].as_array().into_iter().flatten().find_map(|by| by["port"].as_u64());
    port.unwrap_or_else(|| panic!("a sandbox ran it : {}", short(said)))
}

/// What Docker holds the container of a sandbox to, by its port : MB of memory, thousandths of a processor, MB of shared
/// memory (what the engine gives when nothing is said : 64 MB, unless its machine is set to give more).
fn held_to(port: u64) -> (u64, u64, u64) {
    limits_of(port).unwrap_or_else(|| panic!("the container of the port {port}"))
}

/// [`held_to`] of a sandbox which may be gone meanwhile.
fn limits_of(port: u64) -> Option<(u64, u64, u64)> {
    let docker = |args: &[&str]| {
        let output = Command::new("docker").args(args).output().expect("docker runs");
        Some(String::from_utf8_lossy(&output.stdout).trim().to_owned()).filter(|said| !said.is_empty())
    };
    let id = docker(&["ps", "-q", "--filter", &format!("publish={port}")])?;
    assert!(!id.contains('\n'), "one container on the port {port} : {id:?}");
    let format = "{{.HostConfig.Memory}} {{.HostConfig.NanoCpus}} {{.HostConfig.ShmSize}}";
    let said = docker(&["inspect", "--format", format, &id])?;
    let numbers: Vec<u64> = said.split(' ').map(|number| number.parse().expect("a number")).collect();
    Some((numbers[0] >> 20, numbers[1] / 1_000_000, numbers[2] >> 20))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_a_sandbox_may_take_is_saved_read_back_shown_and_refused_in_words() {
    let Some(tenant) = Tenant::new("sandbox_resources_settings").await else { return };

    // What the page offers : what each runtime needs at the least.
    let runtimes = tenant.runtimes().await;
    assert_eq!(runtimes.len(), 3, "{runtimes:?}");
    for runtime in &runtimes {
        let needs = |name: &str| runtime["needs"][name].as_u64().unwrap_or_default();
        assert!(
            needs("memoryMb") >= 128 && needs("runnerMemoryMb") >= 64 && needs("eachMb") >= 128,
            "{}",
            short(runtime)
        );
    }

    // Nothing said : nothing is held to anything, and a sandbox opens a runner for each core of the server.
    assert!(tenant.settings().await.get("resources").is_none_or(Value::is_null));
    let overview = tenant.overview().await;
    let here = overview["server"].as_str().expect("the server which answered").to_owned();
    let cores = overview["cores"].as_u64().expect("its cores");
    assert!(overview["servers"][&here]["memoryMb"].as_u64().is_some_and(|mb| mb > 512), "{}", short(&overview));
    let nothing = json!({ "memoryMb": null, "processors": null, "runners": null, "runnerMemoryMb": null, "sharedMemoryMb": null });
    let node = tenant.environment("node").await;
    assert_eq!((&node["resources"], node["mostRunners"].as_u64()), (&nothing, Some(cores)), "{}", short(&node));
    assert_eq!(node["outOfMemory"], json!({}));

    // For every runtime, for the default one beside its version, and for another one under its name : as the page saves
    // them, and reads them back.
    let every = json!({ "memoryMb": 1024, "processors": 1.5 });
    let environments = json!({
        "javascript": {
            "runtime": "node", "version": "", "packages": [], "dockerfile": "", "resources": { "memoryMb": 2048, "runners": 3 },
            "runtimes": {
                "bun": { "version": "", "dockerfile": "", "resources": { "processors": 0, "runnerMemoryMb": 512 } },
                "deno": { "version": "", "dockerfile": "", "permissions": { "run": false } },
            },
        },
    });
    tenant.set(json!({ "settings.sandbox.resources": every, "settings.sandbox.environments": environments })).await;
    let settings = tenant.settings().await;
    assert_eq!(settings["resources"], every, "{settings}");
    let javascript = &settings["environments"]["javascript"];
    assert_eq!(javascript["resources"], environments["javascript"]["resources"], "{javascript}");
    assert_eq!(javascript["runtimes"], environments["javascript"]["runtimes"], "{javascript}");

    // What each has in the end.
    let shown = |memory: Value, processors: Value, runners: Value, runner: Value, shared: Value| json!({ "memoryMb": memory, "processors": processors, "runners": runners, "runnerMemoryMb": runner, "sharedMemoryMb": shared });
    let node = tenant.environment("node").await;
    assert_eq!(node["resources"], shown(json!(2048), json!(1.5), json!(3), Value::Null, Value::Null));
    assert_eq!(node["mostRunners"], json!(3), "as many as it says");
    let bun = tenant.environment("bun").await;
    assert_eq!(bun["resources"], shown(json!(1024), Value::Null, Value::Null, json!(512), Value::Null));
    assert_eq!(bun["mostRunners"].as_u64(), Some(cores.min(2)), "a runner for each 512 MB");
    let deno = tenant.environment("deno").await;
    assert_eq!(deno["resources"], shown(json!(1024), json!(1.5), Value::Null, Value::Null, Value::Null));
    assert_eq!(deno["mostRunners"].as_u64(), Some(cores.min(4)), "a runner for each 256 MB, two for each processor");
    // A runner which needs more than every one was given has what it needs.
    tenant.set(json!({ "settings.sandbox.resources": { "memoryMb": 128, "runnerMemoryMb": 64 } })).await;
    let deno = tenant.environment("deno").await;
    assert_eq!(
        (&deno["resources"]["runnerMemoryMb"], &deno["mostRunners"]),
        (&json!(96), &json!(1)),
        "{}",
        short(&deno)
    );
    tenant.set(json!({ "settings.sandbox.resources": every })).await;

    // A save of the page of the account, which sends all of its settings, loses none of it.
    let person = format!("/api/sites/users/{}", tenant.user);
    let whole = tenant.installation.panel.data(Method::GET, &person, None).await["settings"].clone();
    tenant.set(json!({ "settings": whole })).await;
    assert_eq!(tenant.settings().await, settings);

    // What no sandbox can have is refused in words, at every level, and nothing changes.
    for (wrong, said) in [
        (
            json!({ "settings.sandbox.resources": { "memoryMb": 64 } }),
            "The memory of a sandbox (memoryMb) is a whole number of MB from 128",
        ),
        (
            json!({ "settings.sandbox.resources": { "processors": "all" } }),
            "The processors of a sandbox (processors) are a number from 0.1",
        ),
        (json!({ "settings.sandbox.resources": { "runners": 300 } }), "a whole number from 1 to 256"),
        (json!({ "settings.sandbox.resources": { "memory": 512 } }), "'memory' is no resource of a sandbox"),
        (
            json!({ "settings.sandbox.resources": { "memoryMb": 512, "runnerMemoryMb": 1024 } }),
            "A runner can not have more memory (1024 MB) than its sandbox (512 MB).",
        ),
        (json!({ "settings.sandbox.resources": 512 }), "The resources of the sandboxes are an object"),
        (
            json!({ "settings.sandbox.environments": { "javascript": { "runtime": "node", "resources": { "runnerMemoryMb": 64 } } } }),
            "A runner of Node.js needs 96 MB of memory at the least, not 64.",
        ),
        (
            json!({ "settings.sandbox.environments": { "javascript": { "runtime": "node", "runtimes": { "bun": { "resources": { "sharedMemoryMb": 1 } } } } } }),
            "The shared memory of a sandbox (sharedMemoryMb)",
        ),
    ] {
        let message = tenant.refused(wrong.clone()).await;
        assert!(message.contains(said), "{wrong} : {message}");
    }
    assert_eq!(tenant.settings().await, settings, "nothing changed");

    // Of a group : with its name, as its runtime can run in them, and the same in each of its custom APIs.
    let code = "module.exports = async (g) => 1;\n";
    let body = |name: &str, separate: &str| json!({ "user": tenant.user, "apiDocs": "", "functionBasicInfo": info(name, &format!("separateSandboxSettings: {{ {separate} }},")), "functionCode": code });
    let first =
        body("pages", "enableSeparateSandboxForThis: 'browser', resources: { memoryMb: 2048, sharedMemoryMb: 1024 }");
    tenant.installation.panel.data(Method::POST, "/api/sites/functions", Some(&first)).await;
    let group = tenant.environment("group:browser").await;
    assert_eq!((&group["name"], &group["runtime"]), (&json!("browser"), &json!("node")), "{}", short(&group));
    assert_eq!(group["own"], json!({ "memoryMb": 2048, "sharedMemoryMb": 1024 }));
    assert_eq!(
        group["resources"],
        shown(json!(2048), json!(1.5), json!(3), Value::Null, json!(1024)),
        "over the ones of its runtime"
    );
    for (separate, said) in [
        ("resources: { memoryMb: 512 }", "names its resources but no group"),
        ("enableSeparateSandboxForThis: 'other', resources: { memoryMb: 1 }", "The memory of a sandbox (memoryMb)"),
        (
            "enableSeparateSandboxForThis: 'browser', resources: { memoryMb: 4096 }",
            "names another memory of its sandboxes (2048)",
        ),
    ] {
        let (status, answer) =
            tenant.installation.panel.ask(Method::POST, "/api/sites/functions", Some(&body("refused", separate))).await;
        let message = answer["errors"][0]["message"].as_str().unwrap_or_default();
        assert!(status != 200 && message.contains(said), "{separate} : {status} {message}");
    }

    // Nothing again : the page sends null for what says nothing.
    tenant.set(json!({ "settings.sandbox.resources": null, "settings.sandbox.environments": {} })).await;
    assert_eq!(tenant.environment("node").await["resources"], nothing);
    tenant.installation.end().await;
}

/// Code of each runtime which says which one it is, and the most memory it was told (`most`) when it can say it : the
/// runtime, the one the code names (`codeRuntime`).
const HELLO: [(&str, Option<&str>, &str); 3] = [
    (
        "node",
        None,
        "module.exports = async (g) => ({ hello: 'node', most: Math.round(require('v8').getHeapStatistics().heap_size_limit / 1048576) });\n",
    ),
    ("bun", Some("bun"), "module.exports = async (g) => ({ hello: process.versions.bun ? 'bun' : 'not bun' });\n"),
    (
        "deno",
        Some("deno"),
        "module.exports = async (g) => ({ hello: (globalThis as any).Deno ? 'deno' : 'not deno' });\n",
    ),
];

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn code_on_every_runtime_runs_in_a_sandbox_which_is_held_to_what_its_account_says() {
    let Some(tenant) = Tenant::new("sandbox_resources_runtimes").await else { return };
    // 384 MB for every runtime ; Bun has its own.
    let environments = json!({
        "javascript": {
            "runtime": "node", "version": "", "packages": [], "dockerfile": "",
            "runtimes": { "bun": { "version": "", "dockerfile": "", "resources": { "memoryMb": 640, "sharedMemoryMb": 256 } } },
        },
    });
    let every = json!({ "memoryMb": 384, "processors": 1.5 });
    tenant.set(json!({ "settings.sandbox.resources": every, "settings.sandbox.environments": environments })).await;

    for (runtime, named, code) in &HELLO {
        let name = format!("hello_{runtime}");
        tenant.api(&name, "", *named, code).await;
        let said = tenant.first(&name).await;
        assert_eq!(said["data"]["hello"], json!(runtime), "{}", short(&said));
        let port = port_of(&said);
        let wanted = if *runtime == "bun" { (640, 1500) } else { (384, 1500) };
        let held = held_to(port);
        assert_eq!((held.0, held.1), wanted, "{runtime}");
        assert!(*runtime != "bun" || held.2 == 256, "{runtime} : its own shared memory, not {}", held.2);
        // Its runtime was told its heap : less than the sandbox, and enough for its code.
        if let Some(most) = said["data"]["most"].as_u64() {
            assert!((wanted.0 / 4..wanted.0).contains(&most), "{runtime} : {most} MB of {}", wanted.0);
        }
        // The page shows the sandbox beside what it may take, and what it takes.
        let shown = tenant.environment(runtime).await;
        let sandbox =
            shown["sandboxes"].as_array().and_then(|sandboxes| sandboxes.first()).cloned().unwrap_or_default();
        assert_eq!(sandbox["port"].as_u64(), Some(port), "{}", short(&shown));
        assert_eq!(sandbox["resources"], shown["resources"], "{}", short(&shown));
        assert_eq!(sandbox["resources"]["memoryMb"].as_u64(), Some(wanted.0), "{}", short(&shown));
        let taken = &sandbox["taken"];
        assert!(taken["memoryMb"].as_u64().is_some_and(|mb| mb > 0 && mb < wanted.0), "{runtime} : {taken}");
        assert!(taken["peakMb"].as_u64() >= taken["memoryMb"].as_u64(), "{runtime} : {taken}");
        assert!(taken["processors"].as_f64().is_some_and(|count| (0.0..=2.0).contains(&count)), "{runtime} : {taken}");
        assert_eq!(taken["outOfMemory"], json!(0), "{runtime} : {taken}");
        eprintln!("{runtime} : {wanted:?}, takes {taken}, its runtime was told {}", said["data"]["most"]);
    }

    // A group has what its runtime has, with what it says itself over it.
    let separate = "separateSandboxSettings: { enableSeparateSandboxForThis: 'browser', sandboxCount: 1, resources: { memoryMb: 1024, sharedMemoryMb: 512 } },";
    tenant.api("pages", separate, HELLO[0].1, HELLO[0].2).await;
    let said = tenant.first("pages").await;
    assert_eq!(held_to(port_of(&said)), (1024, 1500, 512), "{}", short(&said));
    let group = tenant.environment("group:browser").await;
    let sandbox = &group["sandboxes"][0];
    assert_eq!(sandbox["port"].as_u64(), Some(port_of(&said)), "{}", short(&group));
    assert!(sandbox["taken"]["memoryMb"].as_u64().is_some_and(|mb| mb > 0 && mb < 1024), "{}", short(&group));

    // The least there is for every one of them : each gets what its runtime needs, and its code runs in it. No call fails
    // while the sandboxes are made anew.
    let least = json!({ "memoryMb": 128, "processors": 1 });
    tenant.set(json!({ "settings.sandbox.resources": least, "settings.sandbox.environments": {} })).await;
    let (account, began) = (&tenant, Instant::now());
    let runtimes = tenant.runtimes().await;
    let anew = HELLO.iter().map(|(runtime, ..)| {
        let of = runtimes.iter().find(|one| one["name"] == json!(runtime)).expect("the runtime");
        let needs = of["needs"]["memoryMb"].as_u64().expect("what it needs");
        async move {
            loop {
                let (status, said) = account.call(&format!("hello_{runtime}"), &json!({})).await;
                assert_eq!(status, 200, "{runtime} : {}", short(&said));
                // (The sandbox of before may be gone by now.)
                if limits_of(port_of(&said)).is_some_and(|held| held.0 == needs) {
                    let shown = account.environment(runtime).await;
                    let taken =
                        shown["sandboxes"].as_array().and_then(|all| all.last()).map(|one| one["taken"].clone());
                    eprintln!("{runtime} : in {needs} MB, takes {}", taken.unwrap_or_default());
                    break;
                }
                assert!(began.elapsed() < FOLLOWED, "{runtime} : not in {needs} MB");
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
        }
    });
    futures_util::future::join_all(anew).await;
    tenant.installation.end().await;
}

/// Code which answers its process at once, after waiting (`waitMs`), or which keeps memory (`mb`).
const WORKS: &str = "async function main(g) {\n    const { waitMs, mb } = g.req.body;\n    if (waitMs) await new Promise(done => setTimeout(done, waitMs));\n    const kept = [];\n    for (let i = 0; i < (mb || 0); i++) kept.push(new Array(131072).fill(i + 0.5));\n    return { pid: process.pid, kept: kept.length };\n}\nmodule.exports = main;\n";

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn code_which_runs_out_of_memory_is_told_so_and_no_request_fails_for_a_change() {
    let Some(tenant) = Tenant::new("sandbox_resources_runs").await else { return };
    let one_sandbox = |memory: u32| json!({ "settings.sandbox.sandboxCount": 1, "settings.sandbox.resources": { "memoryMb": memory, "runners": 2 } });
    tenant.set(one_sandbox(512)).await;
    tenant.api("works", "", None, WORKS).await;
    let port = port_of(&tenant.first("works").await);
    assert_eq!(held_to(port).0, 512);

    // Two runners : a request waits on one of them while the code of the other one keeps more than the sandbox has.
    let mut processes = BTreeSet::new();
    let began = Instant::now();
    while processes.len() < 2 {
        let busy = json!({ "waitMs": 50 });
        let (one, two, three) =
            tokio::join!(tenant.call("works", &busy), tenant.call("works", &busy), tenant.call("works", &busy));
        for (status, said) in [one, two, three] {
            assert_eq!(status, 200, "{}", short(&said));
            processes.insert(said["data"]["pid"].as_u64().expect("a process"));
        }
        assert!(began.elapsed() < FOLLOWED, "no second runner : {processes:?}");
    }
    let (waits, fills) = (json!({ "waitMs": 4000 }), json!({ "waitMs": 500, "mb": 2000 }));
    let (waited, filled) = tokio::join!(tenant.call("works", &waits), tenant.call("works", &fills));
    let message = filled.1["errors"][0]["message"].as_str().unwrap_or_default();
    assert_eq!(filled.0, 500, "{}", short(&filled.1));
    assert_eq!(
        message,
        "The code ran out of memory : its sandbox may take 512 MB. Give it more in Sandbox Settings, on the tab Resources, or keep less in memory at a time."
    );
    assert_eq!(waited.0, 200, "the request on the other runner goes on : {}", short(&waited.1));
    assert_eq!(port_of(&waited.1), port);
    let (status, next) = tenant.call("works", &json!({})).await;
    assert_eq!((status, port_of(&next)), (200, port), "and so does the sandbox : {}", short(&next));

    // The page counts it, for a week : by server, with the words of the last one.
    let began = Instant::now();
    let told = loop {
        let node = tenant.environment("node").await;
        let told = node["outOfMemory"].as_object().and_then(|servers| servers.values().next()).cloned();
        if let Some(told) = told {
            assert_eq!(node["sandboxes"][0]["taken"]["outOfMemory"], json!(1), "{}", short(&node));
            break told;
        }
        assert!(began.elapsed() < Duration::from_secs(20), "not counted : {}", short(&node));
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    assert_eq!((told["times"].as_f64(), told["why"].as_str()), (Some(1.0), Some(message)), "{told}");
    assert!(told["at"].as_f64().is_some_and(|at| at > 1.7e12), "{told}");

    // More memory, while requests come all the time : each is answered, the last ones by a sandbox which has it.
    let began = Instant::now();
    tenant.set(one_sandbox(1024)).await;
    let (mut answered, briefly) = (0, json!({ "waitMs": 60 }));
    let followed = loop {
        let calls = futures_util::future::join_all((0..4).map(|_| tenant.call("works", &briefly))).await;
        for (status, said) in &calls {
            assert_eq!(*status, 200, "a request failed for the change after {answered} : {}", short(said));
            answered += 1;
        }
        let ports: BTreeSet<u64> = calls.iter().map(|(_, said)| port_of(said)).collect();
        if !ports.contains(&port) {
            break *ports.first().expect("a port");
        }
        assert!(began.elapsed() < FOLLOWED, "the sandbox of before still takes the requests : {ports:?}");
    };
    eprintln!("{answered} requests until the new sandbox took them, {:?}", began.elapsed());
    assert_eq!(held_to(followed).0, 1024);
    // What did not fit fits now.
    let (status, said) = tenant.call("works", &json!({ "mb": 600 })).await;
    assert_eq!((status, &said["data"]["kept"]), (200, &json!(600)), "{}", short(&said));
    // The one of before is gone once its requests are over.
    let began = Instant::now();
    loop {
        let node = tenant.environment("node").await;
        let ports: Vec<u64> =
            node["sandboxes"].as_array().into_iter().flatten().filter_map(|sandbox| sandbox["port"].as_u64()).collect();
        if ports == [followed] {
            break;
        }
        assert!(began.elapsed() < FOLLOWED, "{ports:?}");
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    tenant.installation.end().await;
}
