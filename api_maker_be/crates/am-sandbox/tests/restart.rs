//! Which sandbox of an environment takes a run, over time :
//!
//! - a sandbox gives its place to a new one once it took runs for as long as its account says ([`Account::restart`] :
//!   `autoRestart` of a group of separate sandboxes, `automaticSandboxRestartInSeconds` of an account) : the new one
//!   starts while the old one still takes the runs, then the old one takes no more and goes once its runs are over. No
//!   run fails for it ;
//! - a run which asks for the oldest sandboxes of its environment ([`Account::among_oldest`], `x-am-run-in-sandbox`)
//!   meets them, and only them, also once the oldest one gave its place to a new one.
//!
//! The sandboxes are processes of this machine ([`LocalHost`]) : a test does nothing on a machine without Node.js.

#![expect(clippy::expect_used, reason = "a test states what it expects")]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use am_sandbox::{
    Account, Code, Config, Environment, Host, Job, LocalHost, NoCalls, Place, Runtime, Runtimes, Sandboxes, native,
};
use bson::{Bson, doc};

const ADMIN: &str = "608ea15e890e0c4d20101a4d";

/// How long a sandbox may take to start, and a run.
const PATIENCE: Duration = Duration::from_secs(120);

/// The code of a run : the process of the runner which ran it.
const PID: &str = "module.exports = async g => process.pid;";

/// One test at a time moves this process : there is one folder a process works in.
static MOVING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Whether this machine has Node.js.
fn has_node() -> bool {
    std::process::Command::new(am_sandbox::Node.native_program())
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

/// This process, moved into a folder of the test for as long as this value lives : a sandbox of this machine works
/// below the folder of the process. Then it is back in the folder it was in, and the folder of the test goes.
struct Moved {
    root: PathBuf,
    before: PathBuf,
    _turn: tokio::sync::MutexGuard<'static, ()>,
}

impl Moved {
    async fn away() -> Self {
        let turn = MOVING.lock().await;
        let root = std::env::temp_dir().join(format!("am-sandbox-restart-{}", uuid::Uuid::new_v4().simple()));
        let app = root.join("app");
        std::fs::create_dir_all(&app).expect("a folder");
        let before = std::env::current_dir().expect("the folder of this process");
        std::env::set_current_dir(&app).expect("moved");
        Self { root, before, _turn: turn }
    }
}

impl Drop for Moved {
    fn drop(&mut self) {
        let _ = std::env::set_current_dir(&self.before);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The sandboxes of a server whose every sandbox is a process of this machine, below `root`, and that host.
fn local_sandboxes(root: &std::path::Path) -> (Arc<Sandboxes>, Arc<LocalHost>) {
    let host = Arc::new(LocalHost::new(Runtimes::built_in(), root.join("home")).expect("the runners of the host"));
    let sandboxes = Sandboxes::shared(Config {
        runtimes: Runtimes::built_in(),
        home: root.join("runners"),
        native: native::Options { temp: Some(root.join("server")), ..native::Options::default() },
        host: Arc::clone(&host) as Arc<dyn Host>,
        container_prefix: "AM____restart____user____".to_owned(),
        binds: Vec::new(),
        own_binds: Vec::new(),
        env: Vec::new(),
        start_patience: PATIENCE,
        idle: PATIENCE,
        runners: 1,
        output: None,
    });
    (sandboxes, host)
}

/// The account of the tests : Node.js, with these sandboxes at most, restarted after this long.
fn account(max: usize, restart: Option<Duration>) -> Account {
    Account {
        id: ADMIN.to_owned(),
        max,
        environment: Environment::plain(Arc::new(am_sandbox::Node)),
        among_oldest: None,
        restart,
    }
}

/// What a piece of code answered, the port of the sandbox which ran it, and whether the run was handed to one of the
/// oldest sandboxes.
async fn run(sandboxes: &Sandboxes, account: &Account, code: &str) -> (Bson, u16, bool) {
    let job = Job {
        admin: ADMIN.to_owned(),
        admin_path: "test".to_owned(),
        codes: vec![Code { api_category: "CUSTOM_APIS".to_owned(), code: code.to_owned(), ..Code::default() }],
        res: doc! { "errors": [] },
        ..Job::default()
    };
    let (ran, by) = sandboxes
        .run(Place::Sandbox, account, &job, Arc::new(NoCalls), PATIENCE)
        .await
        .unwrap_or_else(|error| panic!("a run failed : {error}"));
    let errors = ran.res.get_array("errors").cloned().unwrap_or_default();
    assert!(errors.is_empty(), "{:?}", ran.res);
    (ran.res.get("output").cloned().unwrap_or(Bson::Null), by.port.expect("a sandbox ran it"), by.handed)
}

/// Waits until the host runs this many sandboxes.
async fn until_running(host: &LocalHost, count: usize) {
    let started = Instant::now();
    while host.running().len() != count {
        assert!(started.elapsed() < PATIENCE, "{} sandboxes, not {count} : {:?}", host.running().len(), host.running());
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sandbox_gives_its_place_to_a_new_one_without_a_run_failing() {
    if !has_node() {
        return;
    }
    let moved = Moved::away().await;
    let (sandboxes, host) = local_sandboxes(&moved.root);
    let restart = Duration::from_secs(3);
    let account = account(1, Some(restart));

    let (first, port, _) = run(&sandboxes, &account, PID).await;
    assert_eq!(
        run(&sandboxes, &account, PID).await,
        (first.clone(), port, false),
        "the same sandbox until its time is over"
    );
    // A long run, still running in the sandbox when its time is over.
    let long = tokio::spawn({
        let (sandboxes, account) = (Arc::clone(&sandboxes), account.clone());
        async move {
            let slow = "module.exports = async g => { await new Promise(done => setTimeout(done, 5000)); return process.pid; };";
            run(&sandboxes, &account, slow).await
        }
    });
    tokio::time::sleep(restart).await;
    // Its time is over : a new sandbox starts, and meanwhile the old one takes the runs. None fails.
    let started = Instant::now();
    let (second, new_port) = loop {
        let (said, at, _) = run(&sandboxes, &account, PID).await;
        if at != port {
            break (said, at);
        }
        assert_eq!(said, first, "the old sandbox takes the runs while the new one starts");
        assert!(started.elapsed() < PATIENCE, "no new sandbox within {PATIENCE:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_ne!(second, first);
    // The long run ends where it ran, without failing ; then the old sandbox goes.
    let (said, at, _) = long.await.expect("the long run");
    assert_eq!((said, at), (first.clone(), port));
    until_running(&host, 1).await;
    // The new one takes the runs, until its own time is over.
    assert_eq!(run(&sandboxes, &account, PID).await, (second.clone(), new_port, false));
    // Without a restart a sandbox takes the runs for as long as it is there.
    tokio::time::sleep(restart).await;
    let steady = Account { restart: None, ..account.clone() };
    assert_eq!(run(&sandboxes, &steady, PID).await, (second, new_port, false));
    sandboxes.shutdown().await;
    assert!(host.running().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_run_which_asks_for_the_oldest_sandboxes_meets_them_also_once_the_oldest_gave_its_place() {
    if !has_node() {
        return;
    }
    let moved = Moved::away().await;
    let (sandboxes, host) = local_sandboxes(&moved.root);
    let any = account(2, None);
    // The account may have two sandboxes : the second one starts in the background while the first one takes runs.
    let (_, oldest, handed) = run(&sandboxes, &any, PID).await;
    assert!(!handed, "a run which asks for no sandbox is handed to none");
    let started = Instant::now();
    let youngest = loop {
        let (_, at, _) = run(&sandboxes, &any, PID).await;
        if at != oldest {
            break at;
        }
        assert!(started.elapsed() < PATIENCE, "no second sandbox within {PATIENCE:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    until_running(&host, 2).await;
    // What the server tells the other servers of the installation : the two sandboxes of the pool, the oldest first.
    let taking = sandboxes.taking_runs_of(&any);
    assert_eq!(taking.iter().map(|sandbox| sandbox.port).collect::<Vec<u16>>(), [oldest, youngest]);
    assert!(taking[0].since <= taking[1].since, "{taking:?}");
    assert_eq!(sandboxes.taking_runs(), [(any.pool_key(), taking)]);

    // `x-am-run-in-sandbox: 1` : every run meets the oldest sandbox, and it says it was handed to it.
    let first_one = Account { among_oldest: Some(1), ..any.clone() };
    for _ in 0..8 {
        let (_, at, handed) = run(&sandboxes, &first_one, PID).await;
        assert_eq!((at, handed), (oldest, true));
    }
    // `x-am-run-in-sandbox: 2` : the runs are spread over the two oldest ones.
    let first_two = Account { among_oldest: Some(2), ..any.clone() };
    let mut met = std::collections::BTreeSet::new();
    for _ in 0..8 {
        met.insert(run(&sandboxes, &first_two, PID).await.1);
    }
    assert_eq!(met, [oldest, youngest].into_iter().collect());
    // More than there are : the ones there are, and none more starts for it.
    for _ in 0..8 {
        let (_, at, _) = run(&sandboxes, &Account { among_oldest: Some(5), ..any.clone() }, PID).await;
        assert!([oldest, youngest].contains(&at), "{at}");
    }
    assert_eq!(host.running().len(), 2);

    // Once their time is over the sandboxes give their place : a new one starts while the oldest one still takes the
    // runs which ask for it, then those runs meet the new one, the oldest there is now.
    let restarted = Account { restart: Some(Duration::from_secs(2)), ..first_one.clone() };
    tokio::time::sleep(Duration::from_secs(2)).await;
    let started = Instant::now();
    let newest = loop {
        let (_, at, _) = run(&sandboxes, &restarted, PID).await;
        if at != oldest {
            break at;
        }
        assert!(started.elapsed() < PATIENCE, "the oldest sandbox did not give its place within {PATIENCE:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert!(![oldest, youngest].contains(&newest), "{newest} : a new sandbox");
    for _ in 0..4 {
        assert_eq!(run(&sandboxes, &restarted, PID).await.1, newest);
    }
    until_running(&host, 1).await;
    // The ones which gave their place are not told any more.
    assert_eq!(sandboxes.taking_runs_of(&any).iter().map(|sandbox| sandbox.port).collect::<Vec<u16>>(), [newest]);
    sandboxes.shutdown().await;
    assert!(sandboxes.taking_runs().is_empty());
}
