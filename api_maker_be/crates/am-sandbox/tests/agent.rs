//! The sandboxes, as the backend meets them : a port which hands out runners, and the pools of sandboxes of the
//! accounts.
//!
//! The first tests run the agent (crate `am_agent`) on a thread of this process, with a real Node.js (they do
//! nothing on a machine without `node`). The pools are tested on a [`LocalHost`] : every sandbox is an agent of this
//! process, so the sandbox count, the oldest sandboxes, timeouts, changed environments and idle sandboxes are checked
//! without Docker. The last ones run the agent where it belongs, in containers of every runtime of JavaScript : only
//! when `AM_TEST_SANDBOX_DOCKER` says so and Docker answers. The agent for the containers is found or built the way
//! the backend finds it (`am_sandbox::agent::Supply`) : `AM_TEST_SANDBOX_AGENT` can name one.
//!
//! ```sh
//! AM_TEST_SANDBOX_DOCKER=1 cargo test -p am-sandbox --test agent
//! AM_TEST_SANDBOX_DOCKER=1 AM_TEST_SANDBOX_NPM=1 cargo test -p am-sandbox --test agent packages
//! ```

#![expect(clippy::expect_used, reason = "a test states what it expects")]

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use am_agent::{Agent, Options};
use am_sandbox::agent::{Program, Supply};
use am_sandbox::docker::{self, Docker, DockerHost};
use am_sandbox::{
    Account, Called, Calls, Code, Config, Environment, Error, Fresh, Host, Job, LocalHost, NoCalls, Package, Place,
    Runtime, Runtimes, Sandbox, Sandboxes, Start, Starting, There, native,
};
use bson::{Bson, bson, doc};
use futures_util::future::BoxFuture;

mod common;

const ADMIN: &str = "608ea15e890e0c4d20101a4d";
const OTHER_ADMIN: &str = "608ea15e890e0c4d20101a3d";
const PATIENCE: Duration = Duration::from_secs(20);

fn has(program: &str) -> bool {
    std::process::Command::new(program).arg("--version").output().is_ok_and(|output| output.status.success())
}

fn has_node() -> bool {
    has("node")
}

/// A folder of a test ([`common::folder`]) goes once the thread of the test ends, with all that is in it.
#[test]
fn a_folder_of_a_test_goes_with_the_test() {
    let test = std::thread::spawn(|| {
        let folder = common::folder("goes");
        std::fs::create_dir_all(folder.join("a").join("b")).expect("a folder");
        std::fs::write(folder.join("a").join("file"), "text").expect("a file");
        assert!(folder.is_dir());
        folder
    });
    let folder = test.join().expect("the thread of a test");
    assert!(!folder.exists(), "{} is left", folder.display());
}

/// The variable which has the runners of an agent write in this folder : a runner which is ended takes nothing away.
fn runners_write_in(folder: &std::path::Path) -> (String, String) {
    ("AM_RUNNER_TEMP_IN".to_owned(), folder.display().to_string())
}

/// An agent on a thread of this process, on a free port, with the runners of the built-in runtimes. Gives its
/// address and the thread it serves on.
fn agent(linger: Duration, token: Option<&str>) -> (SocketAddr, std::thread::JoinHandle<()>) {
    let home = common::folder("agent");
    Runtimes::built_in().install(&home).expect("the files of the runners");
    let options = Options {
        address: SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
        socket: None,
        env: vec![runners_write_in(&home)],
        home,
        work: None,
        token: token.map(str::to_owned),
        wait_for_first: Duration::from_secs(30),
        linger,
        ..Options::default()
    };
    let agent = Agent::bind(options).expect("a free port");
    let address = agent.local_addr().expect("its address");
    (address, std::thread::spawn(move || agent.serve()))
}

/// Waits until a thread ended, at most `patience`.
async fn ended(thread: &std::thread::JoinHandle<()>, patience: Duration) -> bool {
    let deadline = tokio::time::Instant::now() + patience;
    while tokio::time::Instant::now() < deadline {
        if thread.is_finished() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    thread.is_finished()
}

fn job(text: &str, body: Bson) -> Job {
    Job {
        admin: ADMIN.to_owned(),
        admin_path: "test".to_owned(),
        codes: vec![Code { api_category: "INSTANCES".to_owned(), code: text.into(), ..Code::default() }],
        req: doc! { "body": body },
        res: doc! { "errors": [] },
        classes: None,
        classes_version: None,
        plain: false,
        kept: Vec::new(),
        keeps_output: false,
    }
}

/// Answers `db.getById` with the id it was asked for, twice.
struct Doubles;

impl Calls for Doubles {
    fn call<'a>(&'a self, api: &'a str, args: Vec<Bson>, _there: Arc<dyn There>) -> BoxFuture<'a, Called> {
        Box::pin(async move {
            let id = args.first().and_then(Bson::as_document).and_then(|asked| asked.get_i32("id").ok()).unwrap_or(0);
            Called {
                outcome: Ok(bson!({ "api": api, "twice": id * 2 })),
                logs: vec!["called".to_owned()],
                written: None,
            }
        })
    }
}

#[tokio::test]
async fn a_connection_gets_the_runner_of_its_runtime_and_the_code_reaches_the_backend_through_it() {
    if !has_node() {
        return;
    }
    let (address, serving) = agent(Duration::from_millis(200), None);
    // What the code prints comes over the pipe too, before the answer of its run.
    let printed: Arc<parking_lot::Mutex<String>> = Arc::default();
    let takes = Arc::clone(&printed);
    let sink: am_sandbox::Printed = Arc::new(move |text: &str| takes.lock().push_str(text));
    let link = docker::connect(address, "node", None, PATIENCE, Some(sink)).await.expect("a runner");
    assert!(link.hello().runtime.starts_with("node v"), "{}", link.hello().runtime);
    let prints = "module.exports = async g => { console.log('printed', { a: 1 }); console.error('too'); return 1; };";
    let ran = link.run(&job(prints, Bson::Null), Arc::new(NoCalls), Some(PATIENCE)).await.expect("a run");
    assert_eq!(ran.res.get("output"), Some(&bson!(1)));
    assert_eq!(printed.lock().as_str(), "printed { a: 1 }\ntoo\n");

    let asks = "module.exports = async g => ({ found: await g.sys.db.getById({ id: g.req.body.id }) });";
    let ran = link.run(&job(asks, bson!({ "id": 21 })), Arc::new(Doubles), Some(PATIENCE)).await.expect("a run");
    assert_eq!(ran.res.get("output"), Some(&bson!({ "found": { "api": "db.getById", "twice": 42 } })));
    assert_eq!(ran.res.get_array("logs").ok().map(Vec::len), Some(1));

    // One sandbox has the runners of every runtime its image has : Bun next to Node.js, when this machine has it.
    if has("bun") {
        let bun = docker::connect(address, "bun", None, PATIENCE, None).await.expect("a runner of Bun");
        assert!(bun.hello().runtime.starts_with("bun "), "{}", bun.hello().runtime);
        let ran = bun.run(&job(asks, bson!({ "id": 2 })), Arc::new(Doubles), Some(PATIENCE)).await.expect("a run");
        assert_eq!(ran.res.get("output"), Some(&bson!({ "found": { "api": "db.getById", "twice": 4 } })));
    }
    let second = docker::connect(address, "node", None, PATIENCE, None).await.expect("a runner");
    let ran = second
        .run(&job("module.exports = async () => 'two';", Bson::Null), Arc::new(NoCalls), Some(PATIENCE))
        .await
        .expect("a run");
    assert_eq!(ran.res.get("output"), Some(&bson!("two")));

    // The backend goes : its runners end, and the sandbox with them.
    drop(link);
    drop(second);
    assert!(ended(&serving, Duration::from_secs(10)).await, "the agent ended");
}

#[tokio::test]
async fn a_runner_which_ends_closes_its_connection() {
    if !has_node() {
        return;
    }
    let (address, _serving) = agent(Duration::from_secs(5), None);
    let link = docker::connect(address, "node", None, PATIENCE, None).await.expect("a runner");
    // The code ends the process of its runner : the backend learns it, the run does not wait for its timeout.
    let exits =
        "module.exports = async () => { setTimeout(() => process.exit(3), 10); return new Promise(() => {}); };";
    let started = std::time::Instant::now();
    let ran = link.run(&job(exits, Bson::Null), Arc::new(NoCalls), Some(PATIENCE)).await;
    assert!(matches!(ran, Err(Error::Gone)), "{ran:?}");
    assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
    assert!(link.is_gone());
}

#[tokio::test]
async fn an_agent_says_that_it_is_there_to_who_knows_its_token() {
    let (address, _serving) = agent(Duration::from_secs(5), Some("t0k"));
    assert!(am_sandbox::agent::is_up(address, Some("t0k")).await);
    assert!(!am_sandbox::agent::is_up(address, Some("other")).await);
    assert!(!am_sandbox::agent::is_up(address, None).await);
    // A port which takes connections without an agent behind it is not one which is up.
    let silent = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.expect("a free port");
    let address = silent.local_addr().expect("its address");
    tokio::spawn(async move {
        while let Ok((socket, _)) = silent.accept().await {
            drop(socket);
        }
    });
    assert!(!am_sandbox::agent::is_up(address, None).await);
}

#[tokio::test]
async fn a_connection_without_the_token_of_the_sandbox_gets_no_runner() {
    let (address, _serving) = agent(Duration::from_secs(5), Some("t0k"));
    match docker::connect(address, "node", Some("wrong"), PATIENCE, None).await {
        Err(Error::Start(message)) => {
            assert_eq!(message, "This connection is not from the backend which started the sandbox.");
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[tokio::test]
async fn a_runtime_without_a_runner_is_refused_in_words() {
    let (address, _serving) = agent(Duration::from_secs(5), None);
    match docker::connect(address, "cobol", None, PATIENCE, None).await {
        Err(Error::Start(message)) => assert_eq!(message, "No runner for the runtime 'cobol' in this sandbox."),
        other => panic!("expected a refusal, got {other:?}"),
    }
    match docker::connect(address, "../node", None, PATIENCE, None).await {
        Err(Error::Start(message)) => assert_eq!(message, "'../node' is no name of a runtime."),
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// An agent which listens on a Unix socket beside its port, in a folder of its own : its socket, its address, and
/// the thread it serves on.
#[cfg(unix)]
fn agent_at_a_socket(linger: Duration, token: Option<&str>) -> (PathBuf, SocketAddr, std::thread::JoinHandle<()>) {
    let home = common::folder("agent");
    Runtimes::built_in().install(&home).expect("the files of the runners");
    // (A short name : the path of a socket has little room.)
    let short = format!("am-s-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let folder = common::goes_with_the_test(std::env::temp_dir().join(short));
    std::fs::create_dir_all(&folder).expect("a folder for the socket");
    let socket = folder.join("s");
    let options = Options {
        address: SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
        socket: Some(socket.clone()),
        env: vec![runners_write_in(&home)],
        home,
        work: None,
        token: token.map(str::to_owned),
        wait_for_first: Duration::from_secs(30),
        linger,
        ..Options::default()
    };
    let agent = Agent::bind(options).expect("a free port");
    assert_eq!(agent.socket(), Some(socket.as_path()), "the agent listens at its socket");
    let address = agent.local_addr().expect("its address");
    (socket, address, std::thread::spawn(move || agent.serve()))
}

#[cfg(unix)]
#[tokio::test]
async fn an_agent_answers_at_its_socket_as_on_its_port() {
    let (socket, address, serving) = agent_at_a_socket(Duration::from_millis(200), Some("t0k"));
    // The same rules both ways : who knows the token is answered.
    assert!(am_sandbox::agent::is_up_at(&socket, Some("t0k")).await);
    assert!(!am_sandbox::agent::is_up_at(&socket, Some("other")).await);
    assert!(!am_sandbox::agent::is_up_at(&socket, None).await);
    assert!(am_sandbox::agent::is_up(address, Some("t0k")).await);
    match docker::connect_at(&socket, "node", Some("wrong"), PATIENCE, None).await {
        Some(Err(Error::Start(message))) => {
            assert_eq!(message, "This connection is not from the backend which started the sandbox.");
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
    if has_node() {
        // A runner reads and writes the socket as it does the connection of the port : nothing of a runner knows
        // which of the two it was given.
        let printed: Arc<parking_lot::Mutex<String>> = Arc::default();
        let takes = Arc::clone(&printed);
        let sink: am_sandbox::Printed = Arc::new(move |text: &str| takes.lock().push_str(text));
        let link = docker::connect_at(&socket, "node", Some("t0k"), PATIENCE, Some(sink))
            .await
            .expect("something answers at the socket")
            .expect("a runner");
        assert!(link.hello().runtime.starts_with("node v"), "{}", link.hello().runtime);
        let prints = "module.exports = async g => { console.log('printed'); return 1; };";
        let ran = link.run(&job(prints, Bson::Null), Arc::new(NoCalls), Some(PATIENCE)).await.expect("a run");
        assert_eq!(ran.res.get("output"), Some(&bson!(1)));
        assert_eq!(printed.lock().as_str(), "printed\n");
        let asks = "module.exports = async g => ({ found: await g.sys.db.getById({ id: g.req.body.id }) });";
        let ran = link.run(&job(asks, bson!({ "id": 21 })), Arc::new(Doubles), Some(PATIENCE)).await.expect("a run");
        assert_eq!(ran.res.get("output"), Some(&bson!({ "found": { "api": "db.getById", "twice": 42 } })));
        // Frames far longer than what a socket holds at once pass whole, both ways.
        let long = "x".repeat(700_000);
        let echoes = "module.exports = async g => g.req.body.text + g.req.body.text;";
        let ran =
            link.run(&job(echoes, bson!({ "text": &long })), Arc::new(NoCalls), Some(PATIENCE)).await.expect("a run");
        assert_eq!(ran.res.get_str("output").map(str::len).ok(), Some(1_400_000));
        // Several runners at one socket, as at one port.
        let second = docker::connect_at(&socket, "node", Some("t0k"), PATIENCE, None)
            .await
            .expect("something answers at the socket")
            .expect("a runner");
        let ran = second
            .run(&job("module.exports = async () => 'two';", Bson::Null), Arc::new(NoCalls), Some(PATIENCE))
            .await
            .expect("a run");
        assert_eq!(ran.res.get("output"), Some(&bson!("two")));
        // A runner which ends closes its socket as it closes a connection of the port : the backend learns it at once.
        let exits =
            "module.exports = async () => { setTimeout(() => process.exit(3), 10); return new Promise(() => {}); };";
        let started = std::time::Instant::now();
        let ran = second.run(&job(exits, Bson::Null), Arc::new(NoCalls), Some(PATIENCE)).await;
        assert!(matches!(ran, Err(Error::Gone)), "{ran:?}");
        assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
        drop(link);
    } else {
        // (An agent ends once it served a runner : here it is asked for one it does not have.)
        match docker::connect_at(&socket, "cobol", Some("t0k"), PATIENCE, None).await {
            Some(Err(Error::Start(message))) => {
                assert_eq!(message, "No runner for the runtime 'cobol' in this sandbox.");
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
    }
    // The backend goes : the agent ends, and nothing is left where its socket was.
    assert!(ended(&serving, Duration::from_secs(10)).await, "the agent ended");
    assert!(!socket.exists(), "the socket is gone with its agent");
}

#[cfg(unix)]
#[tokio::test]
async fn what_an_agent_refuses_is_said_through_its_socket_as_through_its_port() {
    // The backend writes what it asks of the runner right after it asked for one : an agent which refuses closes a
    // connection the backend still writes to. Whatever the order of the two, the backend reads why it was refused :
    // through the socket (a write to one which was closed fails at once) and through the port (a connection which is
    // closed with something unread is reset).
    let (socket, address, serving) = agent_at_a_socket(Duration::from_secs(3), Some("t0k"));
    let no_runner = "No runner for the runtime 'cobol' in this sandbox.";
    let not_the_backend = "This connection is not from the backend which started the sandbox.";
    let said = |opened: Result<am_sandbox::Link, Error>| match opened {
        Err(Error::Start(message)) => message,
        other => panic!("expected a refusal, got {other:?}"),
    };
    for round in 0..25 {
        let through_socket = docker::connect_at(&socket, "cobol", Some("t0k"), PATIENCE, None)
            .await
            .expect("something answers at the socket");
        assert_eq!(said(through_socket), no_runner, "through the socket, round {round}");
        assert_eq!(
            said(docker::connect(address, "cobol", Some("t0k"), PATIENCE, None).await),
            no_runner,
            "through the port, round {round}"
        );
        let through_socket = docker::connect_at(&socket, "node", Some("wrong"), PATIENCE, None)
            .await
            .expect("something answers at the socket");
        assert_eq!(said(through_socket), not_the_backend, "through the socket, round {round}");
        assert_eq!(
            said(docker::connect(address, "node", Some("wrong"), PATIENCE, None).await),
            not_the_backend,
            "through the port, round {round}"
        );
    }
    assert!(ended(&serving, Duration::from_secs(15)).await, "the agent ended");
}

#[cfg(unix)]
#[tokio::test]
async fn an_agent_which_can_not_listen_at_its_socket_serves_its_port_alone() {
    // A folder which is not there, and a path longer than the path of a socket may be.
    let too_long = std::env::temp_dir().join("x".repeat(120)).join("s");
    for socket in [PathBuf::from("/nowhere/at/all/s"), too_long] {
        let options = Options {
            address: SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
            socket: Some(socket.clone()),
            home: common::folder("agent"),
            work: None,
            token: None,
            wait_for_first: Duration::from_millis(300),
            linger: Duration::from_millis(50),
            ..Options::default()
        };
        let agent = Agent::bind(options).expect("its port is enough");
        assert_eq!(agent.socket(), None, "{}", socket.display());
        let address = agent.local_addr().expect("its address");
        let serving = std::thread::spawn(move || agent.serve());
        assert!(am_sandbox::agent::is_up(address, None).await);
        // Nothing answers at such a socket : whoever looks there is left the way to the port.
        assert!(!am_sandbox::agent::is_up_at(&socket, None).await);
        assert!(docker::connect_at(&socket, "node", None, PATIENCE, None).await.is_none());
        assert!(ended(&serving, Duration::from_secs(5)).await, "the agent ended");
    }
}

/// A host whose one sandbox is where a test says it is : what `Sandbox` does with a socket, an address and a port is
/// seen without a container.
#[cfg(unix)]
#[derive(Debug)]
struct Placed(am_sandbox::Started);

#[cfg(unix)]
impl Host for Placed {
    fn image<'a>(&'a self, _environment: &'a Environment, _account: &'a str) -> BoxFuture<'a, Result<String, Error>> {
        Box::pin(async { Ok("image".to_owned()) })
    }

    fn image_name<'a>(&'a self, _environment: &'a Environment) -> BoxFuture<'a, Result<String, Error>> {
        Box::pin(async { Ok("image".to_owned()) })
    }

    fn start<'a>(&'a self, _start: &'a Start) -> BoxFuture<'a, Result<am_sandbox::Started, Error>> {
        Box::pin(async { Ok(self.0.clone()) })
    }

    fn remove<'a>(&'a self, _id: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }

    fn names<'a>(&'a self, _prefix: &'a str) -> BoxFuture<'a, Vec<String>> {
        Box::pin(async { Vec::new() })
    }

    fn keep_images<'a>(&'a self, _kept: &'a [String]) -> BoxFuture<'a, Vec<String>> {
        Box::pin(async { Vec::new() })
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_sandbox_is_reached_through_its_socket_and_through_its_port_where_nothing_answers_there() {
    let (socket, address, serving) = agent_at_a_socket(Duration::from_millis(200), Some("t0k"));
    let start = Start {
        name: "placed".to_owned(),
        image: "image".to_owned(),
        binds: Vec::new(),
        env: Vec::new(),
        port: None,
        patience: PATIENCE,
        token: "t0k".to_owned(),
        limits: am_sandbox::house::Limits::default(),
    };
    // What the agent answers a runtime it has no runner for : who gets these words reached the agent.
    let no_runner = "No runner for the runtime 'cobol' in this sandbox.";
    let reached = |opened: Result<am_sandbox::Link, Error>| match opened {
        Err(Error::Start(message)) => message,
        other => panic!("expected a refusal, got {other:?}"),
    };
    // The socket is the way, also when nothing listens on the port the sandbox says it has.
    let nothing_listens = docker::free_port().expect("a port nothing listens on");
    let host: Arc<dyn Host> = Arc::new(Placed(am_sandbox::Started {
        id: "placed".to_owned(),
        port: nothing_listens,
        address: None,
        socket: Some(socket.clone()),
    }));
    let sandbox = Sandbox::start(&host, &start).await.expect("a sandbox");
    assert_eq!(reached(sandbox.connect("cobol", PATIENCE, None).await), no_runner);
    // A socket nothing answers at leaves the way to the port.
    let host: Arc<dyn Host> = Arc::new(Placed(am_sandbox::Started {
        id: "placed".to_owned(),
        port: address.port(),
        address: None,
        socket: Some(PathBuf::from("/nowhere/at/all/s")),
    }));
    let sandbox = Sandbox::start(&host, &start).await.expect("a sandbox");
    assert_eq!(reached(sandbox.connect("cobol", PATIENCE, None).await), no_runner);
    // And a sandbox without a socket is reached as it always was.
    let host: Arc<dyn Host> = Arc::new(Placed(am_sandbox::Started {
        id: "placed".to_owned(),
        port: address.port(),
        address: None,
        socket: None,
    }));
    let sandbox = Sandbox::start(&host, &start).await.expect("a sandbox");
    assert_eq!(reached(sandbox.connect("cobol", PATIENCE, None).await), no_runner);
    assert!(ended(&serving, Duration::from_secs(10)).await, "the agent ended");
}

#[tokio::test]
async fn an_agent_nobody_connects_to_ends() {
    let home = common::folder("agent");
    let options = Options {
        address: SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
        socket: None,
        home,
        work: None,
        token: None,
        wait_for_first: Duration::from_millis(150),
        linger: Duration::from_millis(50),
        ..Options::default()
    };
    let agent = Agent::bind(options).expect("a free port");
    let serving = std::thread::spawn(move || agent.serve());
    assert!(ended(&serving, Duration::from_secs(5)).await, "the agent ended");
}

// ─────────────────────────────── the pools, on sandboxes of this process ───────────────────────────────

/// Sandboxes whose every sandbox is an agent of this process, and that host to look at.
fn local_sandboxes(idle: Duration) -> (Arc<Sandboxes>, Arc<LocalHost>, String) {
    local_sandboxes_with(idle, 1)
}

/// [`local_sandboxes`] whose sandboxes have up to `runners` runners each.
fn local_sandboxes_with(idle: Duration, runners: usize) -> (Arc<Sandboxes>, Arc<LocalHost>, String) {
    let folder = common::folder("local");
    let host = Arc::new(LocalHost::new(Runtimes::built_in(), folder.join("sandbox")).expect("the runners of the host"));
    let prefix =
        format!("AM____l{}____user____", uuid::Uuid::new_v4().simple().to_string().get(..6).unwrap_or_default());
    let sandboxes = Sandboxes::shared(Config {
        runtimes: Runtimes::built_in(),
        home: folder.join("runners"),
        native: native::Options { temp: Some(folder.join("work")), ..native::Options::default() },
        host: Arc::clone(&host) as Arc<dyn Host>,
        container_prefix: prefix.clone(),
        binds: Vec::new(),
        own_binds: Vec::new(),
        env: Vec::new(),
        start_patience: Duration::from_secs(20),
        idle,
        runners,
        output: None,
    });
    (sandboxes, host, prefix)
}

fn node() -> Arc<dyn Runtime> {
    Arc::new(am_sandbox::Node)
}

fn account(max: usize, among_oldest: Option<usize>) -> Account {
    Account { id: ADMIN.to_owned(), max, environment: Environment::plain(node()), among_oldest, restart: None }
}

/// Waits until a condition holds, at most `patience`.
async fn until(patience: Duration, mut holds: impl FnMut() -> bool) -> bool {
    let deadline = tokio::time::Instant::now() + patience;
    while tokio::time::Instant::now() < deadline {
        if holds() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    holds()
}

#[tokio::test]
async fn the_sandbox_count_is_the_most_sandboxes_an_environment_has_at_a_time() {
    if !has_node() {
        return;
    }
    let (sandboxes, host, prefix) = local_sandboxes(Duration::from_secs(300));
    let two = account(2, None);
    // Many runs at once, each a while : the environment gets its two sandboxes, never a third.
    let slow =
        "module.exports = async () => { await new Promise(done => setTimeout(done, 250)); return process.pid; };";
    let runs = (0..8).map(|_| {
        let (sandboxes, two) = (Arc::clone(&sandboxes), two.clone());
        async move { sandboxes.run(Place::Sandbox, &two, &job(slow, Bson::Null), Arc::new(NoCalls), PATIENCE).await }
    });
    let ran = futures_util::future::join_all(runs).await;
    let mut ports = Vec::new();
    for outcome in ran {
        let (ran, by) = outcome.expect("a run");
        assert!(
            ran.res.get("output").is_some_and(|pid| matches!(pid, Bson::Int32(_) | Bson::Int64(_))),
            "{:?}",
            ran.res
        );
        ports.push(by.port.expect("a sandbox"));
    }
    ports.sort_unstable();
    ports.dedup();
    assert!(ports.len() <= 2, "{ports:?}");
    assert!(until(Duration::from_secs(10), || sandboxes.ports_of(ADMIN, "node").len() == 2).await);
    assert_eq!(host.running().len(), 2);
    // The names say which server and port each sandbox has, and whose it is.
    for (name, port) in host.running().iter().zip(sandboxes.ports_of(ADMIN, "node")) {
        assert!(name.starts_with(&prefix) && name.ends_with(&format!("____{ADMIN}")), "{name}");
        let _ = port;
    }
    // The runs after are spread over both : each sandbox takes runs.
    let mut used = std::collections::HashSet::new();
    for _ in 0..6 {
        let (_, by) = sandboxes
            .run(Place::Sandbox, &two, &job(slow, Bson::Null), Arc::new(NoCalls), PATIENCE)
            .await
            .expect("a run");
        used.insert(by.port.expect("a sandbox"));
    }
    assert_eq!(used.len(), 2, "{used:?}");
    assert_eq!(host.running().len(), 2);

    // An account with a sandbox count of one gets one, however many runs come at once.
    let one = Account { id: OTHER_ADMIN.to_owned(), ..account(1, None) };
    let runs = (0..5).map(|_| {
        let (sandboxes, one) = (Arc::clone(&sandboxes), one.clone());
        async move { sandboxes.run(Place::Sandbox, &one, &job(slow, Bson::Null), Arc::new(NoCalls), PATIENCE).await }
    });
    for outcome in futures_util::future::join_all(runs).await {
        outcome.expect("a run");
    }
    assert_eq!(sandboxes.ports_of(OTHER_ADMIN, "node").len(), 1);

    // The admin panel sees every sandbox of an account.
    let seen = sandboxes.snapshot(Some(ADMIN)).await;
    assert_eq!(seen.len(), 2);
    assert!(
        seen.iter().all(|sandbox| sandbox.account == ADMIN && sandbox.environment == "node" && sandbox.runners == 1)
    );
    assert_eq!(sandboxes.snapshot(None).await.len(), 3);

    sandboxes.shutdown().await;
    assert!(host.running().is_empty());
}

#[tokio::test]
async fn a_request_can_stay_with_the_oldest_sandbox() {
    if !has_node() {
        return;
    }
    let (sandboxes, _host, _) = local_sandboxes(Duration::from_secs(300));
    let oldest = account(3, Some(1));
    // What one piece of code leaves in `g.shared` is there for the next one in the same sandbox.
    let counts = "module.exports = async g => { g.shared.n = (g.shared.n || 0) + 1; return g.shared.n; };";
    let mut ports = Vec::new();
    for expected in 1..=4 {
        let (ran, by) = sandboxes
            .run(Place::Sandbox, &oldest, &job(counts, Bson::Null), Arc::new(NoCalls), PATIENCE)
            .await
            .expect("a run");
        assert_eq!(ran.res.get("output"), Some(&bson!(expected)));
        // The first run started the sandbox, the next ones were handed to the oldest one, which was there.
        assert_eq!(by.handed, expected > 1);
        ports.push(by.port.expect("a sandbox"));
    }
    assert!(ports.iter().all(|port| *port == ports[0]), "{ports:?}");
    // A request which asks for the oldest sandbox starts no more of them.
    assert_eq!(sandboxes.ports_of(ADMIN, "node"), [ports[0]]);

    // The same code on this machine : another runner, another `g.shared`, no port.
    let (ran, by) = sandboxes
        .run(Place::Native, &oldest, &job(counts, Bson::Null), Arc::new(NoCalls), PATIENCE)
        .await
        .expect("a run");
    assert_eq!((by.port, by.handed), (None, false));
    assert_eq!(ran.res.get("output"), Some(&bson!(1)));
    sandboxes.shutdown().await;
}

#[tokio::test]
async fn code_which_does_not_end_takes_its_sandbox_with_it() {
    if !has_node() {
        return;
    }
    let (sandboxes, host, _) = local_sandboxes(Duration::from_secs(300));
    let one = account(1, None);
    let (_, first) = sandboxes
        .run(Place::Sandbox, &one, &job("module.exports = async () => 1;", Bson::Null), Arc::new(NoCalls), PATIENCE)
        .await
        .expect("a run");
    let never = "module.exports = async () => { for (;;) {} };";
    let stuck = sandboxes
        .run(Place::Sandbox, &one, &job(never, Bson::Null), Arc::new(NoCalls), Duration::from_millis(400))
        .await;
    assert!(matches!(stuck, Err(Error::TimedOut(400))), "{stuck:?}");
    assert!(sandboxes.ports_of(ADMIN, "node").is_empty());
    assert!(host.running().is_empty(), "{:?}", host.running());
    // The next run gets a new sandbox.
    let (ran, again) = sandboxes
        .run(Place::Sandbox, &one, &job("module.exports = async () => 'new';", Bson::Null), Arc::new(NoCalls), PATIENCE)
        .await
        .expect("a run");
    assert_eq!(ran.res.get("output"), Some(&bson!("new")));
    assert_ne!(again.port, first.port);
    sandboxes.shutdown().await;
}

#[tokio::test]
async fn a_changed_environment_gets_new_sandboxes_and_the_old_ones_go() {
    if !has_node() {
        return;
    }
    let (sandboxes, host, _) = local_sandboxes(Duration::from_secs(300));
    let before = account(1, None);
    let asks = job("module.exports = async () => process.env.AM_TEST || 'none';", Bson::Null);
    let (_, first) = sandboxes.run(Place::Sandbox, &before, &asks, Arc::new(NoCalls), PATIENCE).await.expect("a run");
    // A package more : another image, so other sandboxes.
    let mut after = before.clone();
    after.environment.packages.push(Package::new("left-pad", "1.3.0"));
    let (_, second) = sandboxes.run(Place::Sandbox, &after, &asks, Arc::new(NoCalls), PATIENCE).await.expect("a run");
    assert_ne!(first.port, second.port);
    assert_eq!(sandboxes.ports_of(ADMIN, "node"), [second.port.expect("a sandbox")]);
    assert!(until(Duration::from_secs(5), || host.running().len() == 1).await, "{:?}", host.running());
    // Both images were asked for once : the second run of an environment finds its image ready.
    let asked = host.images_asked();
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert!(asked.values().all(|count| *count == 1), "{asked:?}");
    sandboxes.run(Place::Sandbox, &after, &asks, Arc::new(NoCalls), PATIENCE).await.expect("a run");
    assert!(host.images_asked().values().all(|count| *count == 1));

    // Only the image in use stays when the images of the accounts are tidied.
    let in_use = host.image_name(&after.environment).await.expect("its name");
    let removed = sandboxes.keep_images(std::slice::from_ref(&in_use)).await;
    assert_eq!(removed.len(), 1, "{removed:?}");
    assert_eq!(host.images_asked().keys().cloned().collect::<Vec<_>>(), [in_use]);

    // The sandboxes of an account go when what they are made of changed.
    sandboxes.remove_account(ADMIN).await;
    assert!(sandboxes.ports_of(ADMIN, "node").is_empty());
    assert!(host.running().is_empty());
    sandboxes.shutdown().await;
}

#[tokio::test]
async fn an_environment_of_its_own_has_sandboxes_of_its_own() {
    if !has_node() {
        return;
    }
    let (sandboxes, _host, _) = local_sandboxes(Duration::from_secs(300));
    let shared = account(1, None);
    let mut separate = shared.clone();
    separate.environment.key = "group:reports".to_owned();
    let asks = job("module.exports = async () => 1;", Bson::Null);
    let (_, by_shared) =
        sandboxes.run(Place::Sandbox, &shared, &asks, Arc::new(NoCalls), PATIENCE).await.expect("a run");
    let (_, by_separate) =
        sandboxes.run(Place::Sandbox, &separate, &asks, Arc::new(NoCalls), PATIENCE).await.expect("a run");
    assert_ne!(by_shared.port, by_separate.port);
    assert_eq!(sandboxes.ports_of(ADMIN, "node").len(), 1);
    assert_eq!(sandboxes.ports_of(ADMIN, "group:reports").len(), 1);
    sandboxes.shutdown().await;
}

#[tokio::test]
async fn a_sandbox_nothing_used_goes() {
    if !has_node() {
        return;
    }
    let (sandboxes, host, _) = local_sandboxes(Duration::from_millis(300));
    let one = account(1, None);
    sandboxes
        .run(Place::Sandbox, &one, &job("module.exports = async () => 1;", Bson::Null), Arc::new(NoCalls), PATIENCE)
        .await
        .expect("a run");
    // Used a moment ago : it stays.
    sandboxes.sweep().await;
    assert_eq!(host.running().len(), 1);
    tokio::time::sleep(Duration::from_millis(400)).await;
    sandboxes.sweep().await;
    assert!(host.running().is_empty());
    assert!(sandboxes.ports_of(ADMIN, "node").is_empty());
    sandboxes.shutdown().await;
}

#[tokio::test]
async fn each_account_keeps_its_idle_sandboxes_for_as_long_as_it_says() {
    if !has_node() {
        return;
    }
    // The installation removes a sandbox nothing used for 300 ms ; the Sandbox settings of an account say otherwise.
    let (sandboxes, host, _) = local_sandboxes(Duration::from_millis(300));
    let code = job("module.exports = async () => 1;", Bson::Null);
    let mine = account(1, None);
    let theirs = Account { id: OTHER_ADMIN.to_owned(), ..account(1, None) };
    let third = Account { id: "608ea15e890e0c4d20101a5d".to_owned(), ..account(1, None) };
    for account in [&mine, &theirs, &third] {
        sandboxes.run(Place::Sandbox, account, &code, Arc::new(NoCalls), PATIENCE).await.expect("a run");
    }
    let mut accounts = vec![ADMIN.to_owned(), OTHER_ADMIN.to_owned(), third.id.clone()];
    accounts.sort_unstable();
    assert_eq!(sandboxes.accounts(), accounts, "each account once, sorted");
    tokio::time::sleep(Duration::from_millis(400)).await;
    // Mine are never removed for being idle (0 minutes : `Duration::MAX`), the third keeps them an hour, theirs go
    // after the time of the installation.
    let idle = std::collections::HashMap::from([
        (ADMIN.to_owned(), Duration::MAX),
        (third.id.clone(), Duration::from_secs(3600)),
    ]);
    sandboxes.sweep_with(&idle).await;
    assert_eq!(sandboxes.ports_of(ADMIN, "node").len(), 1);
    assert_eq!(sandboxes.ports_of(&third.id, "node").len(), 1);
    assert!(sandboxes.ports_of(OTHER_ADMIN, "node").is_empty());
    assert_eq!(host.running().len(), 2);
    // A sweep which knows nothing of an account gives it the time of the installation.
    sandboxes.sweep().await;
    assert!(host.running().is_empty());
    // An account whose time is shorter than the installation's loses its sandbox sooner.
    let (_, by) = sandboxes.run(Place::Sandbox, &mine, &code, Arc::new(NoCalls), PATIENCE).await.expect("a run");
    let port = by.port.expect("a sandbox");
    tokio::time::sleep(Duration::from_millis(60)).await;
    sandboxes.sweep_with(&std::collections::HashMap::from([(ADMIN.to_owned(), Duration::from_secs(3600))])).await;
    assert_eq!(sandboxes.ports_of(ADMIN, "node"), [port]);
    sandboxes.sweep_with(&std::collections::HashMap::from([(ADMIN.to_owned(), Duration::from_millis(50))])).await;
    assert!(sandboxes.ports_of(ADMIN, "node").is_empty());
    assert!(host.running().is_empty());
    sandboxes.shutdown().await;
}

#[tokio::test]
async fn a_lower_sandbox_count_lets_the_newest_sandboxes_go_once_their_runs_are_over() {
    if !has_node() {
        return;
    }
    let (sandboxes, host, _) = local_sandboxes(Duration::from_secs(300));
    let slow =
        "module.exports = async () => { await new Promise(done => setTimeout(done, 250)); return process.pid; };";
    let busy = |account: Account| {
        let sandboxes = Arc::clone(&sandboxes);
        async move {
            let runs = (0..8).map(|_| {
                let (sandboxes, account) = (Arc::clone(&sandboxes), account.clone());
                async move {
                    sandboxes.run(Place::Sandbox, &account, &job(slow, Bson::Null), Arc::new(NoCalls), PATIENCE).await
                }
            });
            for outcome in futures_util::future::join_all(runs).await {
                outcome.expect("a run");
            }
        }
    };
    busy(account(3, None)).await;
    assert!(until(Duration::from_secs(10), || sandboxes.ports_of(ADMIN, "node").len() == 3).await);
    let ports = sandboxes.ports_of(ADMIN, "node");
    // The count of the account goes down to one while a run is on the newest sandbox : the next run of the account
    // sees it, the two newest take no more runs, and the one with a run on it goes once that run is over.
    let three = account(3, Some(3));
    let on_newest = {
        let sandboxes = Arc::clone(&sandboxes);
        tokio::spawn(async move {
            let mut ran_on = Vec::new();
            for _ in 0..6 {
                let (_, by) = sandboxes
                    .run(Place::Sandbox, &three, &job(slow, Bson::Null), Arc::new(NoCalls), PATIENCE)
                    .await
                    .expect("a run");
                ran_on.push(by.port.expect("a sandbox"));
            }
            ran_on
        })
    };
    tokio::time::sleep(Duration::from_millis(100)).await;
    let one = account(1, None);
    for _ in 0..3 {
        let (ran, by) = sandboxes
            .run(Place::Sandbox, &one, &job(slow, Bson::Null), Arc::new(NoCalls), PATIENCE)
            .await
            .expect("a run");
        assert!(ran.res.get("output").is_some(), "{:?}", ran.res);
        assert_eq!(by.port, Some(ports[0]), "the oldest sandbox stays and takes the runs");
    }
    assert_eq!(sandboxes.ports_of(ADMIN, "node"), [ports[0]]);
    // No run failed for it : the runs which were on the sandboxes which go ended on them.
    let ran_on = on_newest.await.expect("the runs");
    assert_eq!(ran_on.len(), 6);
    assert!(until(Duration::from_secs(10), || host.running().len() == 1).await, "{:?}", host.running());
    // Up again : the sandboxes start again as the runs come.
    busy(account(2, None)).await;
    assert!(until(Duration::from_secs(10), || sandboxes.ports_of(ADMIN, "node").len() == 2).await);
    assert_eq!(sandboxes.ports_of(ADMIN, "node")[0], ports[0]);
    sandboxes.shutdown().await;
}

#[tokio::test]
async fn a_runtime_this_backend_does_not_have_is_said() {
    let folder = common::folder("local");
    // A host with no runtime of JavaScript but Bun.
    let host = LocalHost::new(Runtimes::of([Arc::new(am_sandbox::Bun) as Arc<dyn Runtime>]), folder).expect("a host");
    let missing = Environment::plain(node());
    assert!(matches!(host.image(&missing, ADMIN).await, Err(Error::Language(name)) if name == "node"));
}

#[tokio::test]
async fn sandboxes_an_earlier_process_left_behind_are_removed() {
    if !has_node() {
        return;
    }
    let (sandboxes, host, prefix) = local_sandboxes(Duration::from_secs(300));
    // A sandbox of this server, started by a process before this one.
    let left = Start {
        name: format!("{prefix}1234____{ADMIN}"),
        image: "local".to_owned(),
        binds: Vec::new(),
        env: Vec::new(),
        port: None,
        patience: PATIENCE,
        token: "t".to_owned(),
        limits: am_sandbox::house::Limits::default(),
    };
    host.start(&left).await.expect("a sandbox");
    // One of another server stays.
    let other = Start { name: format!("AM____other____user____1____{ADMIN}"), ..left.clone() };
    host.start(&other).await.expect("a sandbox");
    sandboxes.remove_leftovers().await;
    assert_eq!(host.running(), std::slice::from_ref(&other.name));
    host.remove(&other.name).await;
}

/// What runs in a runner when it started (the process initializers of an account), as a test sees it : each time it
/// runs, the port of the sandbox, its runtime, which runner of the sandbox it ran in and the process of that runner,
/// which it leaves a mark in (`g.shared.initialized` : how many times it ran there).
#[derive(Debug, Default)]
struct Initialized(parking_lot::Mutex<Vec<Initializing>>);

/// One time what runs in a runner when it started ran ([`Initialized`]).
#[derive(Debug, Clone)]
struct Initializing {
    port: u16,
    runtime: String,
    runner: usize,
    process: i64,
}

impl Initialized {
    fn runs(&self) -> Vec<Initializing> {
        self.0.lock().clone()
    }
}

impl Starting for Initialized {
    fn started<'a>(&'a self, account: &'a Account, sandbox: &'a Fresh) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let marks = "module.exports = async g => { g.shared.initialized = (g.shared.initialized || 0) + 1; return process.pid; };";
            let ran = sandbox.run(&job(marks, Bson::Null), Arc::new(NoCalls), PATIENCE).await.expect("it ran");
            let process = ran.res.get("output").and_then(whole).expect("the process of its runner");
            let runtime = account.environment.runtime.name().to_owned();
            self.0.lock().push(Initializing { port: sandbox.port(), runtime, runner: sandbox.runner(), process });
        })
    }
}

/// A whole number the runner sent.
fn whole(value: &Bson) -> Option<i64> {
    match value {
        Bson::Int32(number) => Some(i64::from(*number)),
        Bson::Int64(number) => Some(*number),
        _ => None,
    }
}

/// The runners of the sandboxes of an environment of the account of the tests, by sandbox.
async fn runners_of(sandboxes: &Sandboxes, environment: &str) -> Vec<usize> {
    let seen = sandboxes.snapshot(Some(ADMIN)).await;
    seen.iter().filter(|sandbox| sandbox.environment == environment).map(|sandbox| sandbox.runners).collect()
}

/// Code which answers, after `wait` milliseconds, the process of its runner and the mark it finds there
/// ([`Initialized`]).
fn marks_after(wait: u32) -> Job {
    let code = format!(
        "module.exports = async g => {{ await new Promise(done => setTimeout(done, {wait})); return [process.pid, g.shared.initialized || 0]; }};"
    );
    job(&code, Bson::Null)
}

/// What a run of [`marks_after`] answered : the process of its runner, and the mark it found there.
fn process_and_mark(ran: &am_sandbox::Ran) -> (i64, i64) {
    let said = ran.res.get_array("output").expect("the process and its mark");
    (whole(&said[0]).expect("a process"), whole(&said[1]).expect("a mark"))
}

/// Runs `job` eight times at once : what each run answered ([`process_and_mark`]).
async fn eight_at_once(sandboxes: &Sandboxes, account: &Account, job: &Job) -> Vec<(i64, i64)> {
    let runs = (0..8).map(|_| sandboxes.run(Place::Sandbox, account, job, Arc::new(NoCalls), PATIENCE));
    futures_util::future::join_all(runs)
        .await
        .iter()
        .map(|outcome| process_and_mark(&outcome.as_ref().expect("a run").0))
        .collect()
}

#[tokio::test]
async fn what_runs_when_a_runner_started_runs_once_in_every_runner() {
    let bun: Arc<dyn Runtime> = Arc::new(am_sandbox::Bun);
    let deno: Arc<dyn Runtime> = Arc::new(am_sandbox::Deno);
    for (runtime, installed) in [(node(), has_node()), (bun, has("bun")), (deno, has("deno"))] {
        if !installed {
            continue;
        }
        let name = runtime.name();
        let (sandboxes, _host, _) = local_sandboxes_with(Duration::from_secs(300), 4);
        let initialized = Arc::new(Initialized::default());
        sandboxes.when_started(Arc::clone(&initialized) as Arc<dyn Starting>);
        let one = Account { environment: Environment::plain(Arc::clone(&runtime)), ..account(1, None) };
        let slow = marks_after(200);
        // Runs at once, twice : the first ones keep the first runner busy and the sandbox opens its other runners
        // meanwhile, the next ones are spread over all four.
        eight_at_once(&sandboxes, &one, &slow).await;
        let deadline = tokio::time::Instant::now() + PATIENCE;
        while runners_of(&sandboxes, name).await != [4] && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let seen = eight_at_once(&sandboxes, &one, &slow).await;
        assert_eq!(runners_of(&sandboxes, name).await, [4], "{name} : the sandbox opened its runners");
        // Once in each runner, before it took runs : in the first one when the sandbox started, in each of the three
        // others when it opened.
        let runs = initialized.runs();
        let port = sandboxes.ports_of(ADMIN, name).first().copied().expect("the sandbox");
        assert!(runs.iter().all(|run| run.port == port && run.runtime == name), "{name} : {runs:?}");
        let mut runners: Vec<usize> = runs.iter().map(|run| run.runner).collect();
        runners.sort_unstable();
        assert_eq!(runners, [1, 2, 3, 4], "{name} : {runs:?}");
        let mut processes: Vec<i64> = runs.iter().map(|run| run.process).collect();
        processes.sort_unstable();
        processes.dedup();
        assert_eq!(processes.len(), 4, "{name} : a process of its own each : {runs:?}");
        // Every run met a runner which ran it, once ; the runs met more than one runner.
        assert!(seen.iter().all(|(process, mark)| *mark == 1 && processes.contains(process)), "{name} : {seen:?}");
        let mut met: Vec<i64> = seen.iter().map(|(process, _)| *process).collect();
        met.sort_unstable();
        met.dedup();
        assert!(met.len() > 1, "{name} : {seen:?}");

        // A sandbox more, for an account which may have two : its first runner runs it too.
        let two = Account { max: 2, ..one.clone() };
        sandboxes.run(Place::Sandbox, &two, &slow, Arc::new(NoCalls), PATIENCE).await.expect("a run");
        assert!(until(PATIENCE, || sandboxes.ports_of(ADMIN, name).len() == 2).await);
        let other = sandboxes.ports_of(ADMIN, name).into_iter().find(|there| *there != port).expect("the new sandbox");
        let runs = initialized.runs();
        let in_other: Vec<usize> = runs.iter().filter(|run| run.port == other).map(|run| run.runner).collect();
        assert_eq!(in_other, [1], "{name} : {runs:?}");
        sandboxes.shutdown().await;
    }
}

#[tokio::test]
async fn a_sandbox_whose_runners_all_ended_is_not_used_any_more() {
    if !has_node() {
        return;
    }
    let (sandboxes, _host, _) = local_sandboxes(Duration::from_secs(300));
    let initialized = Arc::new(Initialized::default());
    sandboxes.when_started(Arc::clone(&initialized) as Arc<dyn Starting>);
    let one = account(1, None);
    // Code which ends the process of its runner once it answered : its sandbox is left without a runner, and its agent
    // waits a moment for the next connection.
    let ends = job(
        "module.exports = async g => { setTimeout(() => process.exit(0), 20); return [process.pid, g.shared.initialized || 0]; };",
        Bson::Null,
    );
    let (ran, first) = sandboxes.run(Place::Sandbox, &one, &ends, Arc::new(NoCalls), PATIENCE).await.expect("a run");
    let (ended, mark) = process_and_mark(&ran);
    assert_eq!(mark, 1);
    // The runner of a sandbox of this machine is a process of this machine : it is waited for until it is gone, then
    // a moment more for its connection to close.
    let gone = || {
        !std::process::Command::new("kill")
            .args(["-0", &ended.to_string()])
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };
    assert!(until(PATIENCE, gone).await, "the runner {ended} ended");
    tokio::time::sleep(Duration::from_millis(200)).await;
    // A runner opened in that sandbox now would take runs without what runs in a runner when it started : the run
    // gets a new sandbox instead, whose runner ran it.
    let (ran, again) =
        sandboxes.run(Place::Sandbox, &one, &marks_after(0), Arc::new(NoCalls), PATIENCE).await.expect("a run");
    let (process, mark) = process_and_mark(&ran);
    assert_ne!(process, ended);
    assert_eq!(mark, 1);
    assert_ne!(again.port, first.port);
    assert_eq!(sandboxes.ports_of(ADMIN, "node"), [again.port.expect("a sandbox")]);
    let runs: Vec<(u16, usize)> = initialized.runs().iter().map(|run| (run.port, run.runner)).collect();
    assert_eq!(runs, [(first.port.expect("a sandbox"), 1), (again.port.expect("a sandbox"), 1)]);
    sandboxes.shutdown().await;
}

/// Runs a job in a sandbox of an account, in a task of its own : the run may take `patience`.
fn run_aside(
    sandboxes: &Arc<Sandboxes>,
    account: &Account,
    job: Job,
    patience: Duration,
) -> tokio::task::JoinHandle<Result<(am_sandbox::Ran, am_sandbox::RanBy), Error>> {
    let (sandboxes, account) = (Arc::clone(sandboxes), account.clone());
    tokio::spawn(async move { sandboxes.run(Place::Sandbox, &account, &job, Arc::new(NoCalls), patience).await })
}

/// Waits until the sandboxes of the account of the tests, as the admin panel sees them, are what `holds` looks for, at
/// most [`PATIENCE`].
async fn until_seen(sandboxes: &Sandboxes, holds: impl Fn(&[am_sandbox::SandboxInfo]) -> bool) -> bool {
    let deadline = tokio::time::Instant::now() + PATIENCE;
    loop {
        if holds(&sandboxes.snapshot(Some(ADMIN)).await) {
            return true;
        }
        if tokio::time::Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// One sandbox, with this many runners ([`until_seen`]).
fn one_sandbox_with(seen: &[am_sandbox::SandboxInfo], runners: usize) -> bool {
    seen.len() == 1 && seen[0].runners == runners
}

/// The runs which are not over, in every sandbox ([`until_seen`]).
fn running(seen: &[am_sandbox::SandboxInfo]) -> usize {
    seen.iter().map(|sandbox| sandbox.running).sum()
}

/// The process of a runner of a sandbox, by the number of the runner, as what ran in it when it started says
/// ([`Initialized`]).
fn process_of(initialized: &Initialized, runner: usize) -> i64 {
    initialized.runs().iter().find(|run| run.runner == runner).map(|run| run.process).expect("it ran in the runner")
}

/// Whether a process of this machine is there.
fn is_there(process: i64) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &process.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Sandboxes of up to two runners, which run what runs in a runner when it started ([`Initialized`]), and one sandbox
/// of the account of the tests which opened both of its runners : its port, and the processes of its two runners.
async fn a_sandbox_with_two_runners() -> (Arc<Sandboxes>, Arc<LocalHost>, Arc<Initialized>, u16, [i64; 2]) {
    let (sandboxes, host, _) = local_sandboxes_with(Duration::from_secs(300), 2);
    let initialized = Arc::new(Initialized::default());
    sandboxes.when_started(Arc::clone(&initialized) as Arc<dyn Starting>);
    // Runs at once : the first ones keep the first runner busy, and the sandbox opens its second one meanwhile.
    eight_at_once(&sandboxes, &account(1, None), &marks_after(200)).await;
    assert!(until_seen(&sandboxes, |seen| one_sandbox_with(seen, 2)).await, "the sandbox opened its second runner");
    let port = sandboxes.ports_of(ADMIN, "node").first().copied().expect("the sandbox");
    let processes = [process_of(&initialized, 1), process_of(&initialized, 2)];
    (sandboxes, host, initialized, port, processes)
}

#[tokio::test]
async fn code_which_does_not_end_takes_only_its_runner_while_its_sandbox_has_others() {
    if !has_node() {
        return;
    }
    let (sandboxes, host, initialized, port, [first, second]) = a_sandbox_with_two_runners().await;
    let one = account(1, None);
    // Code which never ends takes a runner (both are free : the oldest one), and a slow run the other one. A run which
    // comes after them finds both as busy as each other : it waits behind the stuck code, in the oldest runner.
    let never = job("module.exports = async () => { for (;;) {} };", Bson::Null);
    let stuck = run_aside(&sandboxes, &one, never, Duration::from_millis(800));
    assert!(until_seen(&sandboxes, |seen| running(seen) == 1).await);
    let slow = run_aside(&sandboxes, &one, marks_after(1500), PATIENCE);
    assert!(until_seen(&sandboxes, |seen| running(seen) == 2).await);
    let behind = run_aside(&sandboxes, &one, marks_after(0), Duration::from_millis(1500));
    let stuck = stuck.await.expect("the run");
    assert!(matches!(stuck, Err(Error::TimedOut(800))), "{stuck:?}");
    // The runner of the stuck code takes no more runs. The run behind the stuck code is given its own time : the stuck
    // code never lets it run, so it ends when that time is over, and the runner is ended once it did. The slow run
    // ends all the same, in the same sandbox.
    let behind = behind.await.expect("the run");
    assert!(matches!(behind, Err(Error::TimedOut(1500))), "{behind:?}");
    let (ran, by) = slow.await.expect("the run").expect("the slow run");
    assert_eq!((process_and_mark(&ran), by.port), ((second, 1), Some(port)));
    assert!(until(PATIENCE, || !is_there(first)).await, "the runner {first} of the stuck code ended");
    assert!(is_there(second));
    assert_eq!(sandboxes.ports_of(ADMIN, "node"), [port]);
    assert_eq!(host.running().len(), 1, "{:?}", host.running());
    assert!(until_seen(&sandboxes, |seen| one_sandbox_with(seen, 1)).await);

    // The next run takes the runner which is left.
    let (ran, by) =
        sandboxes.run(Place::Sandbox, &one, &marks_after(0), Arc::new(NoCalls), PATIENCE).await.expect("a run");
    assert_eq!((process_and_mark(&ran), by.port), ((second, 1), Some(port)));

    // Busy again, the sandbox opens a runner in place of the one which ended : what runs in a runner when it started
    // ran in it before it took runs, once.
    eight_at_once(&sandboxes, &one, &marks_after(200)).await;
    assert!(until_seen(&sandboxes, |seen| one_sandbox_with(seen, 2)).await, "the sandbox opened a new runner");
    let runs = initialized.runs();
    assert!(runs.iter().all(|run| run.port == port), "{runs:?}");
    let mut runners: Vec<usize> = runs.iter().map(|run| run.runner).collect();
    runners.sort_unstable();
    assert_eq!(runners, [1, 2, 3], "{runs:?}");
    let third = process_of(&initialized, 3);
    assert!(![first, second].contains(&third), "{runs:?}");
    let seen = eight_at_once(&sandboxes, &one, &marks_after(200)).await;
    assert!(seen.iter().all(|(process, mark)| *mark == 1 && [second, third].contains(process)), "{seen:?}");
    let mut met: Vec<i64> = seen.iter().map(|(process, _)| *process).collect();
    met.sort_unstable();
    met.dedup();
    assert_eq!(met.len(), 2, "{seen:?}");
    sandboxes.shutdown().await;
}

#[tokio::test]
async fn a_runner_set_aside_finishes_the_runs_it_has_each_in_its_own_time() {
    if !has_node() {
        return;
    }
    let (sandboxes, _host, _, port, [first, second]) = a_sandbox_with_two_runners().await;
    let one = account(1, None);
    // Code which waits for what never comes takes a runner (both are free : the oldest one), and a slow run the other
    // one. A run which comes after them finds both as busy as each other : it waits in the oldest runner, beside the
    // stuck code, which lets it run.
    let never = job("module.exports = async () => { await new Promise(() => {}); };", Bson::Null);
    let stuck = run_aside(&sandboxes, &one, never, Duration::from_millis(800));
    assert!(until_seen(&sandboxes, |seen| running(seen) == 1).await);
    let slow = run_aside(&sandboxes, &one, marks_after(2000), PATIENCE);
    assert!(until_seen(&sandboxes, |seen| running(seen) == 2).await);
    let behind = run_aside(&sandboxes, &one, marks_after(1500), PATIENCE);
    let stuck = stuck.await.expect("the run");
    assert!(matches!(stuck, Err(Error::TimedOut(800))), "{stuck:?}");
    // The runner of the stuck code takes no more runs : a run which comes now goes to the other one.
    let (ran, by) =
        sandboxes.run(Place::Sandbox, &one, &marks_after(0), Arc::new(NoCalls), PATIENCE).await.expect("a run");
    assert_eq!((process_and_mark(&ran), by.port), ((second, 1), Some(port)));
    // The run behind the stuck code ends in its own time, in the runner which was set aside ; the slow run in the
    // other one.
    let (ran, by) = behind.await.expect("the run").expect("the run beside the stuck code");
    assert_eq!((process_and_mark(&ran), by.port), ((first, 1), Some(port)));
    let (ran, _) = slow.await.expect("the run").expect("the slow run");
    assert_eq!(process_and_mark(&ran), (second, 1));
    // Its runs over, the runner which was set aside is ended ; the other one goes on.
    assert!(until(PATIENCE, || !is_there(first)).await, "the runner {first} set aside ended");
    assert!(is_there(second));
    assert_eq!(sandboxes.ports_of(ADMIN, "node"), [port]);
    sandboxes.shutdown().await;
}

#[tokio::test]
async fn a_sandbox_whose_last_runner_was_set_aside_finishes_its_runs_before_it_goes() {
    if !has_node() {
        return;
    }
    // Sandboxes of one runner : the run which comes after the stuck code waits in the same runner.
    let (sandboxes, host, _) = local_sandboxes(Duration::from_secs(300));
    let one = account(1, None);
    let (_, by) = sandboxes
        .run(Place::Sandbox, &one, &job("module.exports = async () => 1;", Bson::Null), Arc::new(NoCalls), PATIENCE)
        .await
        .expect("a run");
    let port = by.port.expect("a sandbox");
    let never = job("module.exports = async () => { await new Promise(() => {}); };", Bson::Null);
    let stuck = run_aside(&sandboxes, &one, never, Duration::from_millis(600));
    assert!(until_seen(&sandboxes, |seen| running(seen) == 1).await);
    let behind = run_aside(&sandboxes, &one, marks_after(1500), PATIENCE);
    assert!(until_seen(&sandboxes, |seen| running(seen) == 2).await);
    let stuck = stuck.await.expect("the run");
    assert!(matches!(stuck, Err(Error::TimedOut(600))), "{stuck:?}");
    // The sandbox takes no more runs : the next run gets a new sandbox, while the old one finishes the run it has.
    let (ran, again) = sandboxes
        .run(Place::Sandbox, &one, &job("module.exports = async () => 'new';", Bson::Null), Arc::new(NoCalls), PATIENCE)
        .await
        .expect("a run");
    assert_eq!(ran.res.get("output"), Some(&bson!("new")));
    assert_ne!(again.port, Some(port));
    assert_eq!(host.running().len(), 2, "{:?}", host.running());
    let (_, by) = behind.await.expect("the run").expect("the run beside the stuck code");
    assert_eq!(by.port, Some(port), "it ended in its own time, in the sandbox set aside");
    // Its runs over, the old sandbox goes.
    assert!(until(PATIENCE, || host.running().len() == 1).await, "{:?}", host.running());
    assert_eq!(sandboxes.ports_of(ADMIN, "node"), [again.port.expect("a sandbox")]);
    sandboxes.shutdown().await;
}

#[tokio::test]
async fn the_runner_of_this_machine_set_aside_finishes_the_runs_it_has() {
    if !has_node() {
        return;
    }
    let (sandboxes, _host, _) = local_sandboxes(Duration::from_secs(300));
    let one = account(1, None);
    let pid = job("module.exports = async () => process.pid;", Bson::Null);
    let process = |ran: &am_sandbox::Ran| whole(ran.res.get("output").expect("a process")).expect("a process");
    let (ran, _) = sandboxes.run(Place::Native, &one, &pid, Arc::new(NoCalls), PATIENCE).await.expect("a run");
    let before = process(&ran);
    // Code which waits for what never comes, and a slow run beside it, on the one runner of the runtime.
    let native = |job: Job, patience: Duration| {
        let (sandboxes, one) = (Arc::clone(&sandboxes), one.clone());
        tokio::spawn(async move { sandboxes.run(Place::Native, &one, &job, Arc::new(NoCalls), patience).await })
    };
    let stuck = native(
        job("module.exports = async () => { await new Promise(() => {}); };", Bson::Null),
        Duration::from_millis(800),
    );
    let slow = native(
        job(
            "module.exports = async () => { await new Promise(done => setTimeout(done, 2000)); return process.pid; };",
            Bson::Null,
        ),
        PATIENCE,
    );
    let stuck = stuck.await.expect("the run");
    assert!(matches!(stuck, Err(Error::TimedOut(800))), "{stuck:?}");
    // The next code meets a new runner.
    let (ran, _) = sandboxes.run(Place::Native, &one, &pid, Arc::new(NoCalls), PATIENCE).await.expect("a run after");
    assert_ne!(process(&ran), before);
    // The slow run ends in its own time, on the runner which was set aside ; that runner is ended then.
    let (ran, _) = slow.await.expect("the run").expect("the slow run");
    assert_eq!(process(&ran), before);
    assert!(until(PATIENCE, || !is_there(before)).await, "the runner {before} set aside ended");
    sandboxes.shutdown().await;
}

#[tokio::test]
async fn a_runner_gives_each_run_it_takes_the_time_of_that_run() {
    if !has_node() {
        return;
    }
    let (sandboxes, _host, _, port, [first, second]) = a_sandbox_with_two_runners().await;
    let one = account(1, None);
    // The same code, which takes 600 ms, sent as the code of items which give it other times : each run is given its
    // own, by the runner which takes it (both are free : the oldest one).
    let waits = marks_after(600);
    let (ran, by) = sandboxes
        .run(Place::Sandbox, &one, &waits, Arc::new(NoCalls), Duration::from_secs(5))
        .await
        .expect("a run in its time");
    assert_eq!((process_and_mark(&ran), by.port), ((first, 1), Some(port)));
    let late = sandboxes.run(Place::Sandbox, &one, &waits, Arc::new(NoCalls), Duration::from_millis(200)).await;
    assert!(matches!(late, Err(Error::TimedOut(200))), "{late:?}");
    // The runner which held the code is ended. The other runner of the sandbox gives the next runs their own times.
    assert!(until(PATIENCE, || !is_there(first)).await, "the runner {first} ended");
    let (ran, by) = sandboxes
        .run(Place::Sandbox, &one, &waits, Arc::new(NoCalls), Duration::from_secs(5))
        .await
        .expect("a run in its time");
    assert_eq!((process_and_mark(&ran), by.port), ((second, 1), Some(port)));
    let late = sandboxes.run(Place::Sandbox, &one, &waits, Arc::new(NoCalls), Duration::from_millis(300)).await;
    assert!(matches!(late, Err(Error::TimedOut(300))), "{late:?}");
    sandboxes.shutdown().await;
}

#[tokio::test]
async fn the_runner_of_this_machine_gives_each_run_the_time_of_that_run() {
    if !has_node() {
        return;
    }
    let (sandboxes, _host, _) = local_sandboxes(Duration::from_secs(300));
    let one = account(1, None);
    let pid = job("module.exports = async () => process.pid;", Bson::Null);
    let process = |ran: &am_sandbox::Ran| whole(ran.res.get("output").expect("a process")).expect("a process");
    let (ran, by) = sandboxes.run(Place::Native, &one, &pid, Arc::new(NoCalls), PATIENCE).await.expect("a run");
    assert_eq!(by.port, None, "no sandbox");
    let before = process(&ran);
    // Code which takes longer than its item gives it (`runOnNativeProcess`) : the run ends when its time is over, as in
    // a sandbox, and the runner which holds the code is ended.
    let slow = job(
        "module.exports = async () => { await new Promise(done => setTimeout(done, 5000)); return 'late'; };",
        Bson::Null,
    );
    let started = std::time::Instant::now();
    let late = sandboxes.run(Place::Native, &one, &slow, Arc::new(NoCalls), Duration::from_millis(300)).await;
    assert!(matches!(late, Err(Error::TimedOut(300))), "{late:?}");
    assert!(started.elapsed() < Duration::from_secs(4), "{:?}", started.elapsed());
    assert!(until(PATIENCE, || !is_there(before)).await, "the runner {before} ended");
    // Code which never gives its runner back : the same.
    let never = job("module.exports = async () => { for (;;) {} };", Bson::Null);
    let stuck = sandboxes.run(Place::Native, &one, &never, Arc::new(NoCalls), Duration::from_millis(300)).await;
    assert!(matches!(stuck, Err(Error::TimedOut(300))), "{stuck:?}");
    // The next code meets a new runner, and is given its own time.
    let (ran, _) = sandboxes.run(Place::Native, &one, &pid, Arc::new(NoCalls), PATIENCE).await.expect("a run after");
    assert_ne!(process(&ran), before);
    sandboxes.shutdown().await;
}

#[tokio::test]
async fn a_runner_given_up_on_is_ended_and_its_sandbox_goes_with_its_last_runner() {
    if !has_node() {
        return;
    }
    let (sandboxes, host, _, port, [first, second]) = a_sandbox_with_two_runners().await;
    let one = account(1, None);
    // A runner which did not do in time what it was asked (a function of a schema which did not come back) is ended,
    // and the other one goes on in the same sandbox. (Both are free : the oldest one is reached.)
    let reached = sandboxes.reach(&one).await.expect("a runner");
    assert_eq!(reached.port(), port);
    sandboxes.give_up(&reached).await;
    assert!(until(PATIENCE, || !is_there(first)).await, "the runner {first} given up on ended");
    assert!(is_there(second));
    assert_eq!(sandboxes.ports_of(ADMIN, "node"), [port]);
    let (ran, by) =
        sandboxes.run(Place::Sandbox, &one, &marks_after(0), Arc::new(NoCalls), PATIENCE).await.expect("a run");
    assert_eq!((process_and_mark(&ran), by.port), ((second, 1), Some(port)));

    // The last runner of the sandbox takes the sandbox with it : the next run gets a new one.
    let reached = sandboxes.reach(&one).await.expect("a runner");
    sandboxes.give_up(&reached).await;
    assert!(sandboxes.ports_of(ADMIN, "node").is_empty());
    assert!(host.running().is_empty(), "{:?}", host.running());
    assert!(until(PATIENCE, || !is_there(second)).await, "the runner {second} given up on ended");
    let (_, by) =
        sandboxes.run(Place::Sandbox, &one, &marks_after(0), Arc::new(NoCalls), PATIENCE).await.expect("a run");
    assert_ne!(by.port, Some(port));
    sandboxes.shutdown().await;
}

// ─────────────────────────────── in containers ───────────────────────────────

/// Whether the tests which need Docker run : when they are asked for and Docker answers.
async fn docker() -> Option<Docker> {
    std::env::var_os("AM_TEST_SANDBOX_DOCKER")?;
    let docker = Docker::local();
    docker.is_there().await.then_some(docker)
}

/// Where the tests get the agent for the containers : as the backend gets it.
fn supply() -> Supply {
    Supply {
        named: std::env::var_os("AM_TEST_SANDBOX_AGENT").map(PathBuf::from),
        beside: None,
        cache: std::env::temp_dir().join("am-sandbox-test-agent"),
        builder: String::new(),
    }
}

/// Sandboxes in containers whose images have a repository of their own.
fn docker_sandboxes(docker: &Docker, repository: &str) -> (Arc<Sandboxes>, Arc<DockerHost>, String) {
    let folder = common::folder("docker");
    let prefix =
        format!("AM____t{}____user____", uuid::Uuid::new_v4().simple().to_string().get(..6).unwrap_or_default());
    let host = Arc::new(DockerHost::new(docker.clone(), repository, supply(), None));
    let sandboxes = Sandboxes::shared(Config {
        runtimes: Runtimes::built_in(),
        home: folder.join("runners"),
        native: native::Options { temp: Some(folder.join("work")), ..native::Options::default() },
        host: Arc::clone(&host) as Arc<dyn Host>,
        container_prefix: prefix.clone(),
        binds: Vec::new(),
        own_binds: Vec::new(),
        env: Vec::new(),
        start_patience: Duration::from_secs(60),
        idle: Duration::from_secs(300),
        runners: 1,
        output: None,
    });
    (sandboxes, host, prefix)
}

/// Removes the images of a repository.
async fn remove_images(docker: &Docker, repository: &str) {
    for image in docker.images_of(repository).await.unwrap_or_default() {
        docker.remove_image(&image).await;
    }
}

#[tokio::test]
async fn the_agent_for_the_containers_is_built_for_their_machine() {
    let Some(docker) = docker().await else { return };
    let machine = docker.machine().await.expect("the machine of Docker");
    match supply().program(&docker).await.expect("an agent") {
        Program::File(program) => assert!(machine.runs(&program), "a program of {}", machine.target()),
        Program::Image(image) => assert!(docker.has_image(&image).await.expect("asked"), "{image}"),
    }
}

#[tokio::test]
async fn code_runs_in_a_container_of_its_own() {
    let Some(docker) = docker().await else { return };
    let host: Arc<dyn Host> = Arc::new(DockerHost::new(docker.clone(), "am/sandbox-test-own", supply(), None));
    let environment = Environment::plain(node());
    let image = host.image(&environment, ADMIN).await.expect("an image");
    // Built once : the second time the image is found by its name.
    assert_eq!(host.image(&environment, ADMIN).await.expect("the same image"), image);
    assert_eq!(host.image_name(&environment).await.expect("its name"), image);

    let name = format!("AM____test____{}", uuid::Uuid::new_v4().simple());
    let start = Start {
        name: name.clone(),
        image,
        binds: Vec::new(),
        env: Vec::new(),
        port: None,
        patience: Duration::from_secs(30),
        token: "a token".to_owned(),
        limits: am_sandbox::house::Limits::default(),
    };
    let sandbox = Sandbox::start(&host, &start).await.expect("a sandbox");
    assert_eq!(host.names(&name).await, std::slice::from_ref(&name));
    // What Docker made of it : a container with every rule, which shares nothing of the machine, which nobody but this server
    // starts again, and which goes before a database when the machine has no memory left.
    let (status, about) =
        docker.api(http::Method::GET, &format!("/containers/{name}/json"), None).await.expect("Docker answers");
    let Ok(Bson::Document(about)) = am_value::json::parse(&String::from_utf8_lossy(&about)) else {
        panic!("Docker answered {status}")
    };
    let config = about.get_document("HostConfig").expect("its config");
    assert_eq!(config.get_bool("Privileged").ok(), Some(false));
    assert_eq!((config.get_str("NetworkMode").ok(), config.get_str("PidMode").ok()), (Some("bridge"), Some("")));
    let restarts = config.get_document("RestartPolicy").ok().and_then(|policy| policy.get_str("Name").ok());
    assert_eq!(restarts, Some("no"));
    assert_eq!(config.get("OomScoreAdj").and_then(am_value::js::value::as_number), Some(700.0));
    let said = format!("{config:?}");
    assert!(said.contains("no-new-privileges") && !said.contains("SYS_PTRACE"), "{said}");
    // Only who started the sandbox opens runners in it.
    let stranger = docker::connect(("127.0.0.1", sandbox.port), "node", None, PATIENCE, None).await;
    assert!(matches!(stranger, Err(Error::Start(_))), "{stranger:?}");

    let link = sandbox.link(&am_sandbox::Node, PATIENCE, None).await.expect("a runner");
    let code = "module.exports = async g => ({ os: process.platform, sum: g.req.body.a + 1, cwd: process.cwd(), token: process.env.AM_SANDBOX_TOKEN });";
    let ran = link.run(&job(code, bson!({ "a": 1 })), Arc::new(NoCalls), Some(PATIENCE)).await.expect("a run");
    // The token is the agent's : the code does not see it.
    assert_eq!(
        ran.res.get("output"),
        Some(&bson!({ "os": "linux", "sum": 2, "cwd": "/opt/am/work", "token": Bson::Undefined }))
    );
    assert_eq!(sandbox.running().await, 0);
    assert!(!sandbox.is_broken().await);

    // Without the container its runs are over.
    sandbox.remove().await;
    for _ in 0..200 {
        if link.is_gone() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(link.is_gone());
    assert!(host.names(&name).await.is_empty());
}

/// The same code on every runtime of JavaScript, each in its own image.
#[tokio::test]
async fn every_runtime_of_javascript_runs_in_its_own_image() {
    let Some(docker) = docker().await else { return };
    let repository = "am/sandbox-test-runtimes";
    let (sandboxes, _host, _) = docker_sandboxes(&docker, repository);
    let code = concat!(
        "module.exports = async g => ({\n",
        " runtime: process.versions.bun ? 'bun' : process.versions.deno ? 'deno' : 'node',\n",
        " found: await g.sys.db.getById({ id: g.req.body.id }), shared: (g.shared.n = (g.shared.n || 0) + 1),\n",
        "});",
    );
    for runtime in [node(), Arc::new(am_sandbox::Bun) as Arc<dyn Runtime>, Arc::new(am_sandbox::Deno)] {
        let name = runtime.name();
        let on = Account {
            id: ADMIN.to_owned(),
            max: 1,
            environment: Environment::plain(runtime),
            among_oldest: None,
            restart: None,
        };
        let (ran, by) = sandboxes
            .run(Place::Sandbox, &on, &job(code, bson!({ "id": 5 })), Arc::new(Doubles), Duration::from_secs(300))
            .await
            .unwrap_or_else(|error| panic!("a run on {name} : {error}"));
        assert_eq!(
            ran.res.get("output"),
            Some(&bson!({ "runtime": name, "found": { "api": "db.getById", "twice": 10 }, "shared": 1 })),
            "{name}"
        );
        assert!(by.port.is_some());
        assert!(
            sandboxes.runtime(name).is_some_and(|said| said.starts_with(name)),
            "{name} : {:?}",
            sandboxes.runtime(name)
        );
        sandboxes.remove_account(ADMIN).await;
    }
    sandboxes.shutdown().await;
    remove_images(&docker, repository).await;
}

/// The second sandbox of an environment, which starts in the background while the first one takes runs, takes runs
/// once it is there : the runs are spread over both, and the ones which ask for the oldest sandbox
/// (`x-am-run-in-sandbox`) meet the first one. The same in containers as with the sandboxes of this machine.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_second_sandbox_of_an_environment_takes_runs_in_containers() {
    let Some(docker) = docker().await else { return };
    let (sandboxes, host, prefix) = docker_sandboxes(&docker, "am/sandbox-test-own");
    let two = account(2, None);
    let pid = "module.exports = async () => process.pid;";
    let run = |account: Account| {
        let sandboxes = Arc::clone(&sandboxes);
        async move {
            let (_, by) = sandboxes
                .run(Place::Sandbox, &account, &job(pid, Bson::Null), Arc::new(NoCalls), Duration::from_secs(300))
                .await
                .expect("a run");
            (by.port.expect("a sandbox"), by.handed)
        }
    };
    let (oldest, _) = run(two.clone()).await;
    let started = std::time::Instant::now();
    let mut met = std::collections::BTreeSet::from([oldest]);
    while met.len() < 2 {
        met.insert(run(two.clone()).await.0);
        assert!(
            started.elapsed() < Duration::from_secs(120),
            "the second sandbox took no run : {met:?}, in the pool {:?}, running {:?}",
            sandboxes.ports_of(ADMIN, "node"),
            host.names(&prefix).await
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(sandboxes.ports_of(ADMIN, "node").len(), 2);
    for _ in 0..6 {
        assert_eq!(run(Account { among_oldest: Some(1), ..two.clone() }).await, (oldest, true));
    }
    sandboxes.shutdown().await;
}

/// What an account writes in its Dockerfile is in its sandboxes : a file, and a variable its code reads.
#[tokio::test]
async fn the_dockerfile_of_an_environment_is_in_its_sandboxes() {
    let Some(docker) = docker().await else { return };
    let repository = "am/sandbox-test-dockerfile";
    let (sandboxes, _host, _) = docker_sandboxes(&docker, repository);
    let mut environment = Environment::plain(node());
    environment.dockerfile = Some(format!(
        "FROM {}\nRUN echo made-by-the-account > /opt/made.txt\nENV GREETING=\"it's here\"\n{}\n{}\n",
        am_sandbox::MARK_BASE_IMAGE,
        am_sandbox::MARK_PACKAGES,
        am_sandbox::MARK_RUNNER
    ));
    assert_eq!(environment.refusal(), None);
    let own = Account { id: ADMIN.to_owned(), max: 1, environment, among_oldest: None, restart: None };
    let reads = "module.exports = async () => ({ made: require('fs').readFileSync('/opt/made.txt', 'utf8').trim(), greeting: process.env.GREETING });";
    let (ran, _) = sandboxes
        .run(Place::Sandbox, &own, &job(reads, Bson::Null), Arc::new(NoCalls), Duration::from_secs(300))
        .await
        .expect("a run");
    assert_eq!(ran.res.get("output"), Some(&bson!({ "made": "made-by-the-account", "greeting": "it's here" })));
    sandboxes.remove_account(ADMIN).await;
    sandboxes.shutdown().await;
    remove_images(&docker, repository).await;
}

#[tokio::test]
async fn an_image_someone_removed_is_built_again() {
    let Some(docker) = docker().await else { return };
    let repository = "am/sandbox-test-gone";
    let (sandboxes, host, _) = docker_sandboxes(&docker, repository);
    let mut environment = Environment::plain(node());
    // An image of its own, which no other test uses.
    environment.dockerfile = Some(format!(
        "FROM {}\nLABEL am.test.tag=\"{}\"\n{}\n{}\n",
        am_sandbox::MARK_BASE_IMAGE,
        uuid::Uuid::new_v4().simple(),
        am_sandbox::MARK_PACKAGES,
        am_sandbox::MARK_RUNNER
    ));
    let own = Account { id: ADMIN.to_owned(), max: 1, environment, among_oldest: None, restart: None };
    let asked = job("module.exports = async () => process.platform;", Bson::Null);
    let run = || sandboxes.run(Place::Sandbox, &own, &asked, Arc::new(NoCalls), PATIENCE);

    let (ran, _) = run().await.expect("a run");
    assert_eq!(ran.res.get("output"), Some(&bson!("linux")));
    let image = host.image_name(&own.environment).await.expect("its name");
    assert!(docker.has_image(&image).await.expect("asked"));

    // Whoever tidies the machine removes the image once no container uses it : the next sandbox needs it again.
    sandboxes.remove_account(ADMIN).await;
    assert!(docker.remove_image(&image).await);
    assert!(!docker.has_image(&image).await.expect("asked"));
    let (ran, _) = run().await.expect("a run after the image was built again");
    assert_eq!(ran.res.get("output"), Some(&bson!("linux")));
    assert!(docker.has_image(&image).await.expect("asked"));

    sandboxes.remove_account(ADMIN).await;
    sandboxes.shutdown().await;
    remove_images(&docker, repository).await;
}

/// The packages an account asks for are part of its image : its code finds them, and its sandboxes are replaced
/// when the list changes. Needs the registry of npm, so it only runs when `AM_TEST_SANDBOX_NPM` says so.
#[tokio::test]
async fn the_packages_of_an_account_are_in_its_sandboxes_on_every_runtime() {
    let Some(docker) = docker().await else { return };
    if std::env::var_os("AM_TEST_SANDBOX_NPM").is_none() {
        return;
    }
    let repository = "am/sandbox-test-packages";
    let (sandboxes, _host, _) = docker_sandboxes(&docker, repository);
    let looks = job(
        "module.exports = async () => { const found = name => { try { return typeof require(name); } catch (e) { return e.code || 'missing'; } }; let imported; try { imported = typeof (await import('left-pad')).default; } catch (e) { imported = 'missing'; } return { own: found('is-even'), other: found('left-pad'), imported, built_in: found('node:fs'), types: typeof require('types') }; };",
        Bson::Null,
    );
    let patience = Duration::from_secs(600);
    for runtime in [node(), Arc::new(am_sandbox::Bun) as Arc<dyn Runtime>, Arc::new(am_sandbox::Deno)] {
        let name = runtime.name();
        // No package unless the account adds it : nothing is installed by default.
        let plain = Account {
            id: ADMIN.to_owned(),
            max: 2,
            environment: Environment::plain(Arc::clone(&runtime)),
            among_oldest: None,
            restart: None,
        };
        let (ran, first) =
            sandboxes.run(Place::Sandbox, &plain, &looks, Arc::new(NoCalls), patience).await.expect("a run");
        let output = ran.res.get_document("output").unwrap_or_else(|_| panic!("{name} : {:?}", ran.res));
        assert_ne!(output.get_str("own").ok(), Some("function"), "{name} : {output}");
        // Nothing is fetched from a registry while code runs, by `require` or by `import`.
        assert_eq!(output.get_str("imported").ok(), Some("missing"), "{name} : {output}");
        assert_eq!(output.get_str("built_in").ok(), Some("object"), "{name}");
        assert_eq!(output.get_str("types").ok(), Some("object"), "{name}");

        let mut with_package = plain.clone();
        with_package.environment.packages = vec![Package::new("is-even", "1.0.0")];
        let (ran, second) =
            sandboxes.run(Place::Sandbox, &with_package, &looks, Arc::new(NoCalls), patience).await.expect("a run");
        let output = ran.res.get_document("output").unwrap_or_else(|_| panic!("{name} : {:?}", ran.res));
        assert_eq!(output.get_str("own").ok(), Some("function"), "{name}");
        assert_ne!(output.get_str("other").ok(), Some("function"), "{name}");
        assert_ne!(first.port, second.port);
        assert_eq!(sandboxes.ports_of(ADMIN, name).len(), 1, "{name}");
        sandboxes.remove_account(ADMIN).await;
    }
    sandboxes.shutdown().await;
    remove_images(&docker, repository).await;
}

/// A program of Linux linked dynamically, as the server is, for the machine of the containers.
fn linked_dynamically(machine: am_sandbox::agent::Machine) -> Vec<u8> {
    let mut program = vec![0_u8; 64 + 56 * 2];
    program[..4].copy_from_slice(b"\x7fELF");
    program[4] = 2;
    program[5] = 1;
    program[16..18].copy_from_slice(&3_u16.to_le_bytes());
    let elf_machine: u16 = if machine == am_sandbox::agent::Machine::Arm64 { 183 } else { 62 };
    program[18..20].copy_from_slice(&elf_machine.to_le_bytes());
    program[32..40].copy_from_slice(&64_u64.to_le_bytes());
    program[54..56].copy_from_slice(&56_u16.to_le_bytes());
    program[56..58].copy_from_slice(&2_u16.to_le_bytes());
    program[64..68].copy_from_slice(&6_u32.to_le_bytes());
    program[64 + 56..64 + 56 + 4].copy_from_slice(&3_u32.to_le_bytes());
    program.extend_from_slice(b"/lib/ld-linux.so\0");
    program
}

/// The launcher named for the containers is taken as it is ; the server, named in its place or found next to the
/// backend, never is : the backend goes on to the next way to a launcher.
#[tokio::test]
async fn the_server_is_never_taken_for_the_program_of_the_containers() {
    let Some(docker) = docker().await else { return };
    let machine = docker.machine().await.expect("the machine of Docker");
    if let Some(named) = std::env::var_os("AM_TEST_SANDBOX_AGENT") {
        let bytes = std::fs::read(&named).expect("the launcher named");
        assert_eq!(supply().program(&docker).await.expect("an agent"), Program::File(Arc::new(bytes)));
    }
    let folder = common::folder("server-as-agent");
    std::fs::create_dir_all(&folder).expect("a folder");
    let server = folder.join("api_maker_be");
    let bytes = linked_dynamically(machine);
    std::fs::write(&server, &bytes).expect("written");
    assert!(machine.runs(&bytes), "a program for the machine of the containers");
    let wrong = Supply {
        named: Some(server.clone()),
        beside: Some(server),
        cache: std::env::temp_dir().join("am-sandbox-test-agent"),
        builder: String::new(),
    };
    match wrong.program(&docker).await.expect("a launcher all the same") {
        Program::File(program) => {
            assert_ne!(program.as_slice(), bytes.as_slice());
            assert_eq!(am_sandbox::agent::refusal(&program, machine), None, "the launcher");
        }
        Program::Image(image) => assert!(docker.has_image(&image).await.expect("asked"), "{image}"),
    }
}
