//! What a sandbox may take of its machine ([`Resources`]), with code on every runtime :
//!
//! - its container is held to the memory, the processors and the shared memory its account says ;
//! - code runs in the least sandbox its runtime is given, and code which makes a lot of garbage runs on in it : the runtime
//!   was told how much memory it has ;
//! - code which keeps more than its sandbox has ends with an error which says so, within seconds, and only its runner
//!   does : a run on another runner of the same sandbox goes on, and the next run finds a sandbox which works ;
//! - a change of the resources gives every sandbox its place to a new one, and no run fails for it.
//!
//! ```sh
//! AM_TEST_SANDBOX_DOCKER=1 cargo test -p am-sandbox --test resources
//! ```
//!
//! Without Docker only the tests of the sandboxes of this machine run (Node.js) : no container holds those, their runtime
//! is told its memory all the same.

#![expect(clippy::expect_used, reason = "a test states what it expects")]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use am_sandbox::agent::Supply;
use am_sandbox::docker::{Docker, DockerHost};
use am_sandbox::{
    Account, Code, Config, Environment, Error, Host, Job, LocalHost, NoCalls, OutOfMemory, Place, Resources, Runtime,
    Runtimes, Sandboxes, native,
};
use bson::{Bson, Document, doc};

mod common;

const ADMIN: &str = "608ea15e890e0c4d20101a4d";
/// How long a run may take, on a machine the other tests keep busy : its sandbox starts first.
const PATIENCE: Duration = Duration::from_secs(180);

/// The code of the tests, whose body says how many MB (`mb`) : it answers at once ; it keeps that many MB at a time ; it makes
/// that many and keeps none ; it waits three seconds without holding its runner.
const HELLO: &str = "module.exports = async g => ({ hello: 'world' });";
const KEEPS: &str = "module.exports = async g => { const kept = []; for (let i = 0; i < g.req.body.mb; i++) kept.push(new Array(131072).fill(i + 0.5)); return kept.length; };";
const DROPS: &str = "module.exports = async g => { let made = 0; for (let i = 0; i < g.req.body.mb; i++) { const piece = new Array(131072).fill(i + 0.5); made += piece.length > 5 ? 1 : 0; } return made; };";
const WAITS: &str =
    "module.exports = async g => { await new Promise(done => setTimeout(done, 3000)); return 'waited'; };";

fn job(code: &str, mb: u32) -> Job {
    Job {
        admin: ADMIN.to_owned(),
        admin_path: "test".to_owned(),
        codes: vec![Code { api_category: "CUSTOM_APIS".to_owned(), code: code.into(), ..Code::default() }],
        req: doc! { "body": { "mb": i64::from(mb) } },
        res: doc! { "errors": [] },
        plain: true,
        ..Job::default()
    }
}

fn runtime_of(name: &str) -> Arc<dyn Runtime> {
    Arc::clone(Runtimes::built_in().get(name).unwrap_or_else(|| panic!("a runtime '{name}'")))
}

fn account(runtime: &str, resources: Resources) -> Account {
    let mut environment = Environment::plain(runtime_of(runtime));
    environment.version = common::version_of(environment.runtime.as_ref());
    environment.resources = resources;
    Account { id: ADMIN.to_owned(), max: 1, environment, among_oldest: None, restart: None }
}

/// The variables a server gives every sandbox (`sandbox_config` of `am-core`) : the heap of a server of many GB.
fn variables() -> Vec<String> {
    ["IS_INSIDE_SANDBOX=true", "NODE_OPTIONS=--max-old-space-size=2500", "DENO_V8_FLAGS=--max-old-space-size=2500"]
        .map(str::to_owned)
        .to_vec()
}

fn sandboxes_on(host: Arc<dyn Host>, root: &std::path::Path, prefix: &str, runners: usize) -> Arc<Sandboxes> {
    Sandboxes::shared(Config {
        runtimes: Runtimes::built_in(),
        home: root.join("runners"),
        native: native::Options { temp: Some(root.join("server")), ..native::Options::default() },
        host,
        container_prefix: prefix.to_owned(),
        binds: Vec::new(),
        own_binds: Vec::new(),
        env: variables(),
        start_patience: PATIENCE,
        idle: Duration::MAX,
        runners,
        output: None,
    })
}

/// The engine of Docker of this machine, when the tests may use it.
async fn docker() -> Option<Docker> {
    std::env::var_os("AM_TEST_SANDBOX_DOCKER")?;
    let docker = Docker::local();
    docker.is_there().await.then_some(docker)
}

/// Sandboxes in containers, from the images the other tests use, and what takes them away in the end.
fn in_containers(docker: Docker, name: &str, runners: usize) -> (Arc<Sandboxes>, Goes) {
    let supply = Supply {
        named: std::env::var_os("AM_TEST_SANDBOX_AGENT").map(PathBuf::from),
        beside: None,
        cache: std::env::temp_dir().join("am-sandbox-test-agent"),
        builder: String::new(),
    };
    let host = DockerHost::new(docker, "am/sandbox-test-languages", supply, None);
    let host = match std::env::var_os("AM_TEST_SANDBOX_CORE") {
        Some(core) => host.with_core(vec![PathBuf::from(core)], None),
        None => host,
    };
    let prefix = format!("AM____res{name}{}____user____", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    (sandboxes_on(Arc::new(host), &common::folder("resources"), &prefix, runners), Goes(prefix))
}

/// The containers of a test, by what their names start with : they go with it, also when it fails.
struct Goes(String);

impl Drop for Goes {
    fn drop(&mut self) {
        let left = std::process::Command::new("docker")
            .args(["ps", "-aq", "--filter", &format!("name={}", self.0)])
            .output()
            .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
            .unwrap_or_default();
        for id in left.split_whitespace() {
            let _ = std::process::Command::new("docker").args(["rm", "-f", id]).output();
        }
    }
}

async fn run(sandboxes: &Sandboxes, account: &Account, code: &str, mb: u32) -> Result<Document, Error> {
    let ran = sandboxes.run(Place::Sandbox, account, &job(code, mb), Arc::new(NoCalls), PATIENCE).await;
    ran.map(|(ran, _)| ran.res)
}

fn message(res: &Document) -> String {
    let errors = res.get_array("errors").map(Vec::as_slice).unwrap_or_default();
    let first = errors.first().and_then(Bson::as_document).and_then(|error| error.get_str("message").ok());
    first.unwrap_or_default().to_owned()
}

fn number(value: Option<&Bson>) -> Option<f64> {
    value.and_then(am_value::js::value::as_number)
}

/// Everything of a runtime, in one container with room for a few runners.
async fn runs_within_its_limits(name: &str) {
    let Some(engine) = docker().await else { return };
    let needs = runtime_of(name).needs();
    let memory_mb = (needs.each * 2).max(needs.sandbox);
    let resources = Resources {
        memory_mb: Some(memory_mb),
        processors: Some(1.5),
        shared_memory_mb: Some(128),
        ..Resources::default()
    };
    let (sandboxes, _goes) = in_containers(engine.clone(), name, 10);
    let account = account(name, resources);
    // As many runners as the memory has room for, whatever the cores of the machine ; two for each processor, no more.
    let room = usize::try_from(memory_mb / needs.each).expect("a few").min(4);
    assert_eq!(sandboxes.most_runners_of(&account.environment), room, "{name}");
    let first = run(&sandboxes, &account, HELLO, 0).await.unwrap_or_else(|error| panic!("{name} : {error}"));
    assert_eq!(message(&first), "", "{name}");
    assert_eq!(first.get_document("output").and_then(|output| output.get_str("hello")).ok(), Some("world"), "{name}");
    let seen = sandboxes.snapshot(Some(ADMIN)).await;

    // The container is held to it, and its launcher sees the same.
    let (status, described) =
        engine.api(http::Method::GET, &format!("/containers/{}/json", seen[0].name), None).await.expect("described");
    assert_eq!(status, 200, "{name}");
    let described: serde_json::Value = serde_json::from_slice(&described).expect("JSON");
    let held = &described["HostConfig"];
    let bytes = u64::from(memory_mb) << 20;
    assert_eq!((held["Memory"].as_u64(), held["MemorySwap"].as_u64()), (Some(bytes), Some(bytes)), "{name}");
    assert_eq!((held["NanoCpus"].as_u64(), held["ShmSize"].as_u64()), (Some(1_500_000_000), Some(128 << 20)), "{name}");
    let usage = seen[0].usage.clone().unwrap_or_else(|| panic!("{name} : its launcher says what it takes"));
    let memory = usage.memory.unwrap_or_else(|| panic!("{name} : {usage:?}"));
    assert_eq!(memory.most, Some(bytes), "{name}");
    assert!(memory.now > 1 << 20 && memory.peak >= memory.now && memory.peak < bytes, "{name} : {memory:?}");
    assert!(seen[0].processors.is_some_and(|taken| (0.0..=2.0).contains(&taken)), "{name} : {:?}", seen[0].processors);
    assert_eq!((seen[0].resources, usage.full, usage.runners.len()), (resources, 0, 1), "{name}");

    // Many times its memory, a piece at a time : nothing of it is kept, and nothing ends.
    let made = run(&sandboxes, &account, DROPS, memory_mb * 5).await.unwrap_or_else(|error| panic!("{name} : {error}"));
    assert_eq!(number(made.get("output")), Some(f64::from(memory_mb * 5)), "{name} : {}", message(&made));

    // A run waits on one runner while the code of another one keeps more than the sandbox has.
    // (Linux ends both runners now and then : what the first one held is not given back yet when another process of the sandbox
    // needs memory. Both are told why then, the sandbox goes, and the next one is asked the same.)
    let mut both = 0;
    let seen = loop {
        run(&sandboxes, &account, HELLO, 0).await.unwrap_or_else(|error| panic!("{name} : {error}"));
        let seen = sandboxes.snapshot(Some(ADMIN)).await;
        let waiting = {
            let (sandboxes, account) = (Arc::clone(&sandboxes), account.clone());
            tokio::spawn(async move { run(&sandboxes, &account, WAITS, 0).await })
        };
        // (The first run after it opens the second runner.)
        let deadline = Instant::now() + PATIENCE;
        while sandboxes.snapshot(Some(ADMIN)).await[0].runners < 2 && Instant::now() < deadline {
            run(&sandboxes, &account, HELLO, 0).await.unwrap_or_else(|error| panic!("{name} : {error}"));
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let waiting = if waiting.is_finished() {
            waiting.await.expect("ended").unwrap_or_else(|error| panic!("{name} : {error}"));
            let (sandboxes, account) = (Arc::clone(&sandboxes), account.clone());
            let again = tokio::spawn(async move { run(&sandboxes, &account, WAITS, 0).await });
            tokio::time::sleep(Duration::from_millis(300)).await;
            again
        } else {
            waiting
        };
        let began = Instant::now();
        let kept = run(&sandboxes, &account, KEEPS, memory_mb * 2).await;
        let took = began.elapsed();
        // The runner ends : its heap was full, or the sandbox was, with what the other runners hold.
        let Err(Error::OutOfMemory(why)) = kept else { panic!("{name} : {kept:?}") };
        assert_eq!(why, OutOfMemory::Sandbox(Some(memory_mb)), "{name}");
        assert!(why.to_string().contains("its sandbox may take"), "{why}");
        assert!(took < Duration::from_secs(60), "{name} : a sandbox which is full stood still for {took:?}");
        // The run on the other runner ended as if nothing had been, in the same sandbox.
        match waiting.await.expect("ended") {
            Err(Error::OutOfMemory(why)) if both < 2 => {
                assert_eq!(why, OutOfMemory::Sandbox(Some(memory_mb)), "{name}");
                both += 1;
            }
            waited => {
                let waited = waited.unwrap_or_else(|error| panic!("{name} : {error}"));
                assert_eq!(waited.get_str("output").ok(), Some("waited"), "{name} : {}", message(&waited));
                break seen;
            }
        }
    };
    let after = sandboxes.snapshot(Some(ADMIN)).await;
    assert_eq!((after.len(), &after[0].name), (1, &seen[0].name), "{name} : the sandbox goes on");
    let usage = after[0].usage.clone().expect("its launcher says what it takes");
    assert_eq!(usage.full, 1, "{name} : {usage:?}");
    // And the next code runs in it.
    let next = run(&sandboxes, &account, HELLO, 0).await.unwrap_or_else(|error| panic!("{name} : {error}"));
    assert_eq!(message(&next), "", "{name}");

    // One runner may take less than its sandbox : the limit is its own, and the error names it. (Its launcher looks at it
    // many times a second : what is kept for a moment only may pass it.)
    let runner_mb = needs.runner.max(needs.beside + 64);
    let much = runner_mb * 2 + 2000;
    let mut less = account.clone();
    less.environment.resources =
        Resources { runner_memory_mb: Some(runner_mb), memory_mb: None, runners: Some(1), ..Resources::default() };
    let ended = loop {
        // (The sandbox of before takes the runs until the new one is there.)
        run(&sandboxes, &less, HELLO, 0).await.unwrap_or_else(|error| panic!("{name} : {error}"));
        if sandboxes.snapshot(Some(ADMIN)).await.iter().all(|sandbox| sandbox.name != seen[0].name) {
            break run(&sandboxes, &less, KEEPS, much).await;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let Err(Error::OutOfMemory(why)) = ended else { panic!("{name} : {ended:?}") };
    assert_eq!(why, OutOfMemory::Runner(runner_mb), "{name}");
    sandboxes.shutdown().await;
}

#[tokio::test]
async fn node_runs_within_its_limits() {
    runs_within_its_limits("node").await;
}

#[tokio::test]
async fn bun_runs_within_its_limits() {
    runs_within_its_limits("bun").await;
}

#[tokio::test]
async fn deno_runs_within_its_limits() {
    runs_within_its_limits("deno").await;
}

/// Every runtime runs in the least sandbox it is given : what an account says for every runtime is raised to it.
#[tokio::test]
async fn every_runtime_runs_in_the_least_sandbox_it_is_given() {
    let Some(engine) = docker().await else { return };
    let (sandboxes, _goes) = in_containers(engine, "least", 10);
    let runs = ["node", "bun", "deno"].map(|name| {
        let sandboxes = Arc::clone(&sandboxes);
        async move {
            let needs = runtime_of(name).needs();
            let every = Resources { memory_mb: Some(1), processors: Some(0.5), ..Resources::default() };
            let account = account(name, every.within(needs));
            assert_eq!(account.environment.resources.memory_mb, Some(needs.sandbox), "{name}");
            assert_eq!(sandboxes.most_runners_of(&account.environment), 1, "{name}");
            let ran = run(&sandboxes, &account, HELLO, 0).await;
            let ran = ran.unwrap_or_else(|error| panic!("{name} in {} MB : {error}", needs.sandbox));
            assert_eq!(message(&ran), "", "{name}");
            let made = run(&sandboxes, &account, DROPS, 500).await;
            let made = made.unwrap_or_else(|error| panic!("{name} in {} MB : {error}", needs.sandbox));
            assert_eq!(number(made.get("output")), Some(500.0), "{name} : {}", message(&made));
        }
    });
    futures_util::future::join_all(runs).await;
    sandboxes.shutdown().await;
}

/// Whether this machine has Node.js.
fn has_node() -> bool {
    std::process::Command::new(am_sandbox::Node.native_program())
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

fn on_this_machine(runners: usize) -> (Arc<Sandboxes>, Arc<LocalHost>) {
    let folder = common::folder("resources");
    let host = LocalHost::new(Runtimes::built_in(), folder.join("host")).expect("the runners of the host");
    let host = Arc::new(host);
    let there = Arc::clone(&host) as Arc<dyn Host>;
    (sandboxes_on(there, &folder, "AM____reslocal____user____", runners), host)
}

/// The heap a runner of Node.js has, and its process.
const HEAP: &str = "module.exports = async g => ({ heap: Math.round(require('v8').getHeapStatistics().heap_size_limit / 1048576), pid: process.pid });";

/// An account gives its sandboxes less, or more, while its code runs : the sandbox there takes the runs until a new one
/// is, and the runs in it end in their time.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_of_the_resources_makes_every_sandbox_anew_and_no_run_fails() {
    if !has_node() {
        return;
    }
    let (sandboxes, host) = on_this_machine(1);
    let small = account("node", Resources { memory_mb: Some(512), ..Resources::default() });
    let large = account("node", Resources { memory_mb: Some(2048), ..Resources::default() });
    let heap = |res: &Document| number(res.get_document("output").expect("an answer").get("heap")).expect("a heap");
    let first = run(&sandboxes, &small, HEAP, 0).await.expect("a run");
    let told = f64::from(small.environment.resources.heap_mb(runtime_of("node").needs()).expect("a heap"));
    // (V8 adds the room of its young values to the heap it is told.)
    assert!(heap(&first) >= told && heap(&first) < told + 256.0, "{first}");
    assert_eq!(host.running().len(), 1);

    // A run which waits in the sandbox of before, while the runs which follow ask for the new resources.
    let waiting = {
        let (sandboxes, small) = (Arc::clone(&sandboxes), small.clone());
        tokio::spawn(async move { run(&sandboxes, &small, WAITS, 0).await })
    };
    tokio::time::sleep(Duration::from_millis(200)).await;
    let began = Instant::now();
    let mut answers = 0;
    let more = loop {
        let ran = run(&sandboxes, &large, HEAP, 0).await.expect("no run fails for it");
        answers += 1;
        if heap(&ran) > 1024.0 {
            break heap(&ran);
        }
        assert!(began.elapsed() < PATIENCE, "no new sandbox");
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    assert!(answers > 1, "the sandbox of before took the runs until the new one was there");
    assert!(
        more >= f64::from(large.environment.resources.heap_mb(runtime_of("node").needs()).expect("a heap")),
        "{more}"
    );
    assert_eq!(
        waiting.await.expect("ended").expect("its run ended in its time").get_str("output").ok(),
        Some("waited")
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    while host.running().len() > 1 && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(host.running().len(), 1, "the sandbox of before went once its run was over");
    // The same resources again : nothing changes any more.
    let (one, two) = (run(&sandboxes, &large, HEAP, 0).await, run(&sandboxes, &large, HEAP, 0).await);
    assert_eq!(one.expect("a run").get("output"), two.expect("a run").get("output"));
    // Nothing said again : the heap is the one of the server.
    let quiet = account("node", Resources::default());
    let began = Instant::now();
    while heap(&run(&sandboxes, &quiet, HEAP, 0).await.expect("a run")) < 2500.0 {
        assert!(began.elapsed() < PATIENCE, "no new sandbox");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    sandboxes.shutdown().await;
}

/// Code which ends its runner takes the runs of that runner with it, and no other : the sandbox goes on with the others.
/// Once its last runner ended, the next run gets a new sandbox.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_runner_which_ends_takes_only_its_own_runs_with_it() {
    if !has_node() {
        return;
    }
    let (sandboxes, host) = on_this_machine(8);
    let three = account("node", Resources { runners: Some(3), ..Resources::default() });
    // Three runs at a time open three runners, and never more, though the machine would have eight.
    let busy = async || {
        let runs = (0..9).map(|_| run(&sandboxes, &three, "module.exports = async g => { const until = Date.now() + 150; while (Date.now() < until); return process.pid; };", 0));
        futures_util::future::join_all(runs).await
    };
    let began = Instant::now();
    while sandboxes.snapshot(Some(ADMIN)).await.first().is_none_or(|sandbox| sandbox.runners < 3) {
        assert!(busy().await.iter().all(Result::is_ok));
        assert!(began.elapsed() < PATIENCE, "no three runners");
    }
    assert!(busy().await.iter().all(Result::is_ok));
    let before = sandboxes.snapshot(Some(ADMIN)).await;
    assert_eq!((before.len(), before[0].runners), (1, 3));

    // Three runs, one on each runner : the one in the middle ends its process.
    let waits =
        "module.exports = async g => { await new Promise(done => setTimeout(done, 1500)); return process.pid; };";
    let ends = "module.exports = async g => { await new Promise(done => setTimeout(done, 300)); process.kill(process.pid, 'SIGKILL'); await new Promise(() => {}); };";
    let runs = [waits, ends, waits].map(|code| run(&sandboxes, &three, code, 0));
    let ran = futures_util::future::join_all(runs).await;
    assert!(matches!(ran[1], Err(Error::Gone)), "ended by itself, not for memory : {:?}", ran[1]);
    for other in [&ran[0], &ran[2]] {
        assert!(number(other.as_ref().expect("the others go on").get("output")).is_some(), "{other:?}");
    }
    let after = sandboxes.snapshot(Some(ADMIN)).await;
    assert_eq!((after.len(), &after[0].name), (1, &before[0].name), "the sandbox goes on");
    let ended = &after[0].usage.as_ref().expect("its launcher says it").ended;
    assert_eq!((ended.len(), ended[0].how.as_str(), ended[0].why.as_str()), (1, "signal 9", ""));
    // The sweep of the minute does not take a sandbox which lost a runner for one which is broken.
    sandboxes.sweep().await;
    assert_eq!(sandboxes.snapshot(Some(ADMIN)).await.len(), 1);

    // The last runner of a sandbox ends : the sandbox goes, and the next run gets a new one.
    let one = Account {
        id: "608ea15e890e0c4d20101a5d".to_owned(),
        ..account("node", Resources { runners: Some(1), ..Resources::default() })
    };
    let ended = run(&sandboxes, &one, ends, 0).await;
    assert!(matches!(ended, Err(Error::Gone)), "{ended:?}");
    assert!(run(&sandboxes, &one, HEAP, 0).await.is_ok());
    sandboxes.shutdown().await;
    assert!(host.running().is_empty());
}

/// Code which needs more than the heap of its runtime is told so in words, also where no container holds it, and also
/// when the account says nothing : the heap is the one of the server then.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn code_which_fills_the_heap_of_its_runtime_is_told_so() {
    if !has_node() {
        return;
    }
    let (sandboxes, _host) = on_this_machine(1);
    let small = account("node", Resources { memory_mb: Some(256), ..Resources::default() });
    let ended = run(&sandboxes, &small, KEEPS, 600).await;
    assert!(matches!(&ended, Err(Error::OutOfMemory(OutOfMemory::Sandbox(Some(256))))), "{ended:?}");
    let of_runner = account("node", Resources { runner_memory_mb: Some(192), ..Resources::default() });
    let ended = run(&sandboxes, &of_runner, KEEPS, 600).await;
    assert!(matches!(&ended, Err(Error::OutOfMemory(OutOfMemory::Runner(192)))), "{ended:?}");
    // The heap the server gives : what V8 says of it is what the person is told.
    let quiet = Account { id: "608ea15e890e0c4d20101a5e".to_owned(), ..account("node", Resources::default()) };
    let ended = run(&sandboxes, &quiet, KEEPS, 4000).await;
    let Err(Error::OutOfMemory(OutOfMemory::Heap(said))) = &ended else { panic!("{ended:?}") };
    assert!(said.contains("heap out of memory"), "{said}");
    assert!(ended.expect_err("ended").to_string().starts_with("The code ran out of memory : "));
    // The code which follows runs.
    assert!(run(&sandboxes, &small, HELLO, 0).await.is_ok());
    sandboxes.shutdown().await;
}
