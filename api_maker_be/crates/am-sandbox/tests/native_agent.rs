//! The runners of this machine (`runOnNativeProcess`) with an agent, as the backend meets them : a runner is handed
//! the library of its kind built for this machine, its agent is started once and told that it runs the code of every
//! account, every run of every account says that the agent may answer its calls (no call reaches the backend), and the
//! agent is told what changes. A runner whose agent is of another build, or does not start, works without one, and so
//! does every runner of a backend which starts no agents : the backend answers their calls.
//!
//! The runner here is a program of Node.js which speaks the frames the way a runner with an agent does, and says in
//! each answer what it was told : what a real agent does with the frames is tested in `am-embed` and `am-core`, and
//! with real libraries in `am-core` (`native_agent_tests.rs`). Nothing is done on a machine without `node`, nor on a
//! system whose runners have no agent.

#![expect(clippy::expect_used, reason = "a test states what it expects")]

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use am_sandbox::agent::CoreKind;
use am_sandbox::native::{self, Cores};
use am_sandbox::{
    Account, Agents, Brief, Called, Calls, Code, Config, Environment, Family, Host, Job, Launch, Nowhere, Package,
    Place, Registry, Runtime, Runtimes, Sandboxes, There,
};
use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;

const ADMIN: &str = "608ea15e890e0c4d20101a4d";
const OTHER_ADMIN: &str = "608ea15e890e0c4d20101a3d";
const BUILD: &str = "0123456789abcdef";
const OTHER_BUILD: &str = "fedcba9876543210";

/// A runner which speaks the frames as one with an agent does : it says the build of its agent in its `hello` (none
/// without `PRETEND_BUILD`), starts its agent when it is told to (or says why not, with `PRETEND_START=fail`), and
/// answers each run with what it was told so far, and the library the backend named.
const PRETEND: &str = r#"'use strict';
const fs = require('node:fs');
const path = require('node:path');
const build = process.env.PRETEND_BUILD || '';
const starts = process.env.PRETEND_START !== 'fail';
const told = { agent: [], changed: [], settled: 0, evicted: [] };
if (process.env.AM_RUNNER_TEMP) {
    fs.mkdirSync(process.env.AM_RUNNER_TEMP, { recursive: true });
    fs.appendFileSync(path.join(process.env.AM_RUNNER_TEMP, 'started'), 'a runner started\n');
}
function send(message) {
    const text = Buffer.from(JSON.stringify(message), 'utf8');
    const head = Buffer.alloc(4);
    head.writeUInt32BE(text.length, 0);
    process.stdout.write(Buffer.concat([head, text]));
}
function receive(message) {
    switch (message.t) {
        case 'hello': {
            const hello = { t: 'hello', v: 1, runtime: 'pretend 1' };
            if (build) hello.agent = build;
            send(hello);
            break;
        }
        case 'agent':
            told.agent.push({ brief: message.brief, sandbox: message.sandbox });
            send(starts ? { t: 'agent', ok: true } : { t: 'agent', ok: false, message: 'the pretend agent does not start' });
            break;
        case 'run':
            send({ t: 'done', id: message.id, req: {}, res: { errors: [], output: {
                admin: message.admin,
                category: message.category === undefined ? null : message.category,
                library: process.env.AM_AGENT_ADDON || null,
                core: process.env.AM_AGENT_LIBRARY || null,
                agent: told.agent,
                changed: told.changed,
                settled: told.settled,
                evicted: told.evicted,
            } } });
            break;
        case 'changed':
            told.changed.push(message.collection === undefined ? null : message.collection);
            break;
        case 'settle':
            told.settled += 1;
            send({ t: 'settled', id: message.id });
            break;
        case 'evict':
            told.evicted.push(message.admin);
            break;
    }
}
let buffered = Buffer.alloc(0);
process.stdin.on('data', chunk => {
    buffered = Buffer.concat([buffered, chunk]);
    while (buffered.length >= 4) {
        const length = buffered.readUInt32BE(0);
        if (buffered.length < 4 + length) break;
        const text = buffered.toString('utf8', 4, 4 + length);
        buffered = buffered.subarray(4 + length);
        receive(JSON.parse(text));
    }
});
process.stdin.on('end', () => process.exit(0));
"#;

/// The runtime of the pretend runner : a runtime of JavaScript whose runners load the addon of Node-API.
#[derive(Debug)]
struct Pretend {
    /// The build its agent says it is of : none for a runner without an agent.
    build: Option<&'static str>,
    /// Whether its agent starts when it is told to.
    starts: bool,
}

impl Runtime for Pretend {
    fn name(&self) -> &'static str {
        "pretend"
    }

    fn family(&self) -> Family {
        Family::JavaScript
    }

    fn label(&self) -> &'static str {
        "Pretend"
    }

    fn default_version(&self) -> &'static str {
        "1"
    }

    fn suggested_versions(&self) -> &'static [&'static str] {
        &["1"]
    }

    fn oldest_version(&self) -> &'static str {
        "1"
    }

    fn image_template(&self) -> &'static str {
        "scratch"
    }

    fn docker_hub(&self) -> (&'static str, &'static str) {
        ("library/scratch", "{version}")
    }

    fn registry(&self) -> Registry {
        Registry::Npm
    }

    fn files(&self) -> Vec<(&'static str, Cow<'static, [u8]>)> {
        vec![("pretend.js", Cow::Borrowed(PRETEND.as_bytes()))]
    }

    fn launch(&self, folder: &Path) -> Launch {
        let mut env = vec![("PRETEND_START".to_owned(), if self.starts { "ok" } else { "fail" }.to_owned())];
        env.extend(self.build.map(|build| ("PRETEND_BUILD".to_owned(), build.to_owned())));
        Launch { program: "node".to_owned(), args: vec![folder.join("pretend.js").display().to_string()], env }
    }

    fn install(&self, _packages: &[Package]) -> Vec<String> {
        Vec::new()
    }

    fn refuse_package(&self, _package: &Package) -> Option<String> {
        None
    }

    fn core(&self) -> Option<CoreKind> {
        Some(CoreKind::Napi)
    }
}

fn has_node() -> bool {
    std::process::Command::new("node").arg("--version").output().is_ok_and(|output| output.status.success())
}

/// The first bytes of a library of this machine, built from the sources `build` names : what the backend looks at
/// before it hands a runner the file. `None` on a system whose runners have no agent.
fn library_of_this_machine(build: &str) -> Option<Vec<u8>> {
    let mut bytes = vec![0_u8; 64];
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", arch) => {
            bytes[..4].copy_from_slice(b"\x7fELF");
            bytes[4] = 2;
            bytes[5] = 1;
            bytes[16..18].copy_from_slice(&3_u16.to_le_bytes());
            let machine: u16 = match arch {
                "x86_64" => 62,
                "aarch64" => 183,
                _ => return None,
            };
            bytes[18..20].copy_from_slice(&machine.to_le_bytes());
        }
        ("macos", arch) => {
            bytes[..4].copy_from_slice(&0xfeed_facf_u32.to_le_bytes());
            let cpu: u32 = match arch {
                "aarch64" => 0x0100_000c,
                "x86_64" => 0x0100_0007,
                _ => return None,
            };
            bytes[4..8].copy_from_slice(&cpu.to_le_bytes());
            bytes[12..16].copy_from_slice(&6_u32.to_le_bytes());
        }
        _ => return None,
    }
    bytes.extend_from_slice(format!("AM-BUILD-NAME:{build}:").as_bytes());
    assert!(native::is_library_of_this_machine(&bytes));
    Some(bytes)
}

/// The backend of a test : its runners of this machine are of the pretend runtime, and find their library in a folder
/// of the test. The folder goes with the value.
struct Backend {
    sandboxes: Arc<Sandboxes>,
    runtime: Arc<dyn Runtime>,
    folder: PathBuf,
}

impl Drop for Backend {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Backend {
    /// A backend whose libraries are of `library` (the sources it names), and whose agents are of `agents` (none :
    /// it starts no agents).
    fn new(pretend: Pretend, library: Option<&str>, agents: Option<&str>) -> Option<Self> {
        let folder = std::env::temp_dir().join(format!("am-sandbox-native-agent-{}", uuid::Uuid::new_v4().simple()));
        let cores = folder.join("cores");
        std::fs::create_dir_all(&cores).expect("a folder");
        if let Some(build) = library {
            // The door of the runner and the core it opens on, of one build.
            let library = library_of_this_machine(build)?;
            std::fs::write(cores.join(CoreKind::Napi.delivered()), &library).expect("a library");
            std::fs::write(cores.join(CoreKind::Ffi.delivered()), &library).expect("a library");
        }
        let runtime: Arc<dyn Runtime> = Arc::new(pretend);
        let sandboxes = Sandboxes::shared(Config {
            runtimes: Runtimes::of([Arc::clone(&runtime)]),
            home: folder.join("runners"),
            native: native::Options {
                temp: Some(folder.join("work")),
                cores: Some(Arc::new(Cores::new(vec![cores], Some(BUILD.to_owned()), folder.join("copies")))),
                ..native::Options::default()
            },
            host: Arc::new(Nowhere) as Arc<dyn Host>,
            container_prefix: "AM____test____user____".to_owned(),
            binds: Vec::new(),
            own_binds: Vec::new(),
            env: Vec::new(),
            start_patience: Duration::from_secs(20),
            idle: Duration::from_secs(300),
            runners: 1,
            output: None,
        });
        if let Some(build) = agents {
            sandboxes.with_agents(Agents {
                brief: Brief::new(br#"{"am":{"port":48246},"accessToken":"the token"}"#.to_vec()),
                build: Some(build.to_owned()),
                patience: Duration::from_secs(10),
                asks: None,
            });
        }
        Some(Self { sandboxes, runtime, folder })
    }

    fn account(&self, id: &str) -> Account {
        Account {
            id: id.to_owned(),
            max: 1,
            environment: Environment::plain(Arc::clone(&self.runtime)),
            among_oldest: None,
            restart: None,
        }
    }

    /// Runs code of an account on the machine : what the runner said it was told, and how many calls the backend
    /// answered.
    async fn run(&self, admin: &str) -> (Document, usize) {
        let calls = Arc::new(Counted::default());
        let job = Job {
            admin: admin.to_owned(),
            admin_path: "test".to_owned(),
            codes: vec![Code {
                api_category: "CUSTOM_API".to_owned(),
                code: "module.exports = 1;".to_owned(),
                ..Code::default()
            }],
            req: doc! {},
            res: doc! { "errors": [] },
            classes: None,
            classes_version: None,
            plain: false,
            kept: Vec::new(),
            keeps_output: false,
        };
        let (ran, by) = self
            .sandboxes
            .run(
                Place::Native,
                &self.account(admin),
                &job,
                Arc::clone(&calls) as Arc<dyn Calls>,
                Duration::from_secs(20),
            )
            .await
            .expect("a run");
        // A runner of this machine has no port.
        assert_eq!(by.port, None);
        let output = ran.res.get_document("output").cloned().expect("what the runner was told");
        (output, calls.answered.load(Ordering::Acquire))
    }

    /// How many runners of the pretend runtime started.
    fn started(&self) -> usize {
        std::fs::read_to_string(self.folder.join("work").join("started")).map_or(0, |text| text.lines().count())
    }
}

/// Calls of the code a backend answers, counted. Their category says that the agent of a runner may answer them in
/// its place.
#[derive(Default)]
struct Counted {
    answered: AtomicUsize,
}

impl Calls for Counted {
    fn call<'a>(&'a self, _api: &'a str, _args: Vec<Bson>, _there: Arc<dyn There>) -> BoxFuture<'a, Called> {
        self.answered.fetch_add(1, Ordering::AcqRel);
        Box::pin(async { Called { outcome: Ok(Bson::Null), logs: Vec::new(), written: None } })
    }

    fn category(&self) -> Option<&str> {
        Some("CUSTOM_API")
    }
}

/// The frames which started the agent of the runner, as it was told them.
fn agent_frames(output: &Document) -> Vec<Document> {
    output.get_array("agent").expect("a list").iter().filter_map(Bson::as_document).cloned().collect()
}

fn texts(output: &Document, key: &str) -> Vec<Bson> {
    output.get_array(key).cloned().expect("a list")
}

#[tokio::test]
async fn the_runner_of_a_runtime_is_handed_its_library_and_its_agent_runs_the_code_of_every_account() {
    if !has_node() {
        return;
    }
    let Some(backend) = Backend::new(Pretend { build: Some(BUILD), starts: true }, Some(BUILD), Some(BUILD)) else {
        return;
    };
    // Nothing starts a runner before code of its runtime arrives : not even what the utility classes of an account
    // which changed are forgotten by.
    backend.sandboxes.evict(ADMIN).await;
    assert_eq!(backend.started(), 0, "no runner is started to forget what it never had");

    let (first, answered) = backend.run(ADMIN).await;
    // The runner was handed the library of its kind, found for this machine, by the variable its language reads.
    let library = backend.folder.join("cores").join(CoreKind::Napi.delivered());
    assert_eq!(first.get_str("library").ok(), Some(library.to_str().expect("a path")));
    // It is a door, and is told where the core is : a copy of it under another name would have none next to it.
    let core = backend.folder.join("cores").join(CoreKind::Ffi.delivered());
    assert_eq!(first.get_str("core").ok(), Some(core.to_str().expect("a path")));
    // Its agent was started before the run, with the brief of the backend, and told that it is the one of a runner
    // of this machine : no account, no environment, no port.
    let started = agent_frames(&first);
    assert_eq!(started.len(), 1);
    assert_eq!(
        started[0].get_document("brief").ok(),
        Some(&doc! { "am": { "port": 48246 }, "accessToken": "the token" })
    );
    assert_eq!(
        started[0].get_document("sandbox").ok(),
        Some(&doc! { "account": "", "environment": "", "runtime": "pretend", "port": 0, "native": true })
    );
    // The run says that the agent may answer its calls : none reaches the backend.
    assert_eq!((first.get_str("category").ok(), answered), (Some("CUSTOM_API"), 0));
    assert_eq!(first.get_str("admin").ok(), Some(ADMIN));

    // The code of another account runs in the same runner, whose agent is not started again.
    let (second, answered) = backend.run(OTHER_ADMIN).await;
    assert_eq!(agent_frames(&second).len(), 1);
    assert_eq!(
        (second.get_str("category").ok(), second.get_str("admin").ok(), answered),
        (Some("CUSTOM_API"), Some(OTHER_ADMIN), 0)
    );
    assert_eq!(backend.started(), 1, "one runner for every account");

    // What changes is told to the agent, before the next run it is sent ; what its calls left behind is waited for ;
    // the utility classes of an account which changed are forgotten.
    backend.sandboxes.changed(Some("am_schemas"));
    backend.sandboxes.changed(None);
    tokio::time::timeout(Duration::from_secs(10), backend.sandboxes.settle(Duration::from_secs(5)))
        .await
        .expect("the agent says when it settled");
    backend.sandboxes.evict(ADMIN).await;
    let (third, _) = backend.run(ADMIN).await;
    assert_eq!(texts(&third, "changed"), [Bson::String("am_schemas".to_owned()), Bson::Null]);
    assert_eq!(third.get_i32("settled").ok(), Some(1));
    assert_eq!(texts(&third, "evicted"), [Bson::String(ADMIN.to_owned())]);
}

#[tokio::test]
async fn a_runner_whose_agent_is_of_another_build_or_does_not_start_works_without_it() {
    if !has_node() {
        return;
    }
    // Of another build than the backend : the agent is never started, and the runs do not say that it may answer.
    let Some(other) = Backend::new(Pretend { build: Some(OTHER_BUILD), starts: true }, Some(BUILD), Some(BUILD)) else {
        return;
    };
    let (output, _) = other.run(ADMIN).await;
    assert!(agent_frames(&output).is_empty());
    assert_eq!(output.get("category"), Some(&Bson::Null));
    // Nor are the agents of the runners told what changes, which only a started agent reads.
    other.sandboxes.changed(Some("am_schemas"));
    other.sandboxes.settle(Duration::from_secs(5)).await;
    let (output, _) = other.run(ADMIN).await;
    assert!(texts(&output, "changed").is_empty());
    assert_eq!(output.get_i32("settled").ok(), Some(0));

    // An agent which does not start : the runner works without it.
    let refusing =
        Backend::new(Pretend { build: Some(BUILD), starts: false }, Some(BUILD), Some(BUILD)).expect("a backend");
    let (output, _) = refusing.run(ADMIN).await;
    assert_eq!(agent_frames(&output).len(), 1, "it was asked to start");
    assert_eq!(output.get("category"), Some(&Bson::Null));
}

#[tokio::test]
async fn a_backend_which_starts_no_agents_or_has_no_library_for_this_machine_hands_its_runners_none() {
    if !has_node() {
        return;
    }
    // No agents : no library either, whatever there is for this machine.
    let Some(without) = Backend::new(Pretend { build: Some(BUILD), starts: true }, Some(BUILD), None) else { return };
    let (output, _) = without.run(ADMIN).await;
    assert_eq!(output.get("library"), Some(&Bson::Null));
    assert!(agent_frames(&output).is_empty());
    assert_eq!(output.get("category"), Some(&Bson::Null));

    // A library of other sources than the backend is no library for its runners : the runner is handed none. (One
    // whose agent says the right build all the same, as a library the environment of the backend names, is started.)
    let other =
        Backend::new(Pretend { build: Some(BUILD), starts: true }, Some(OTHER_BUILD), Some(BUILD)).expect("a backend");
    let (output, answered) = other.run(ADMIN).await;
    assert_eq!(output.get("library"), Some(&Bson::Null));
    assert_eq!(agent_frames(&output).len(), 1);
    assert_eq!((output.get_str("category").ok(), answered), (Some("CUSTOM_API"), 0));
}
