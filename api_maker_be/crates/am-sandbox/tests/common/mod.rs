//! What the tests of the runners of the languages share : reaching the runner of a language, on this machine or in a
//! sandbox of its image.

#![allow(dead_code, reason = "each test uses a part")]

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use am_sandbox::agent::Supply;
use am_sandbox::docker::{Docker, DockerHost};
use am_sandbox::native::{Options, Runner};
use am_sandbox::{Environment, Host, Link, Runtime, Runtimes, Sandbox, Start};

const ADMIN: &str = "608ea15e890e0c4d20101a4d";
const PATIENCE: Duration = Duration::from_secs(60);

/// A folder of the test which calls this, with a name of its own (`am-sandbox-<name>-…`). It is not made yet. It goes
/// when the test ends, however it ends : [`goes_with_the_test`].
pub(crate) fn folder(name: &str) -> PathBuf {
    goes_with_the_test(std::env::temp_dir().join(format!("am-sandbox-{name}-{}", uuid::Uuid::new_v4().simple())))
}

/// Takes a folder away when the thread of the test ends : its runtime is gone then, with everything of the test which
/// could still write there (its sandboxes, its runners). Gives the folder back.
pub(crate) fn goes_with_the_test(folder: PathBuf) -> PathBuf {
    thread_local! {
        static FOLDERS: RefCell<Vec<Goes>> = const { RefCell::new(Vec::new()) };
    }
    FOLDERS.with_borrow_mut(|folders| folders.push(Goes(folder.clone())));
    folder
}

/// A folder which goes with this value.
struct Goes(PathBuf);

impl Drop for Goes {
    fn drop(&mut self) {
        // What a runner started may outlive it for a moment and write there meanwhile : tried again.
        for _ in 0..50 {
            match std::fs::remove_dir_all(&self.0) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    std::thread::sleep(Duration::from_millis(100));
                }
                _ => return,
            }
        }
    }
}

/// Where the runner of a language is : on this machine, or in a sandbox which goes with this value.
pub(crate) struct Reached {
    in_sandbox: Option<Arc<Link>>,
    /// What the code printed : only a sandbox sends it on.
    pub(crate) printed: Arc<parking_lot::Mutex<String>>,
    runner: Option<Runner>,
    /// The sandbox the runner is in, when it is in one.
    pub(crate) sandbox: Option<Sandbox>,
}

/// A test which fails does not leave its sandbox behind.
impl Drop for Reached {
    fn drop(&mut self) {
        if let Some(sandbox) = &self.sandbox {
            let _ = std::process::Command::new("docker").args(["rm", "-f", &sandbox.name]).output();
        }
    }
}

impl Reached {
    pub(crate) fn link(&self) -> &Link {
        match (&self.in_sandbox, &self.runner) {
            (Some(link), _) => link,
            (None, Some(runner)) => runner.link(),
            (None, None) => unreachable!("a runner or a sandbox"),
        }
    }

    pub(crate) async fn leave(self) {
        if let Some(sandbox) = &self.sandbox {
            sandbox.remove().await;
            // The folder a sandbox was given for its socket goes with it.
            if let Some(folder) = sandbox.socket.as_deref().and_then(std::path::Path::parent) {
                assert!(!folder.exists(), "{} is left of a sandbox which was removed", folder.display());
            }
        }
    }
}

/// The version of the image a runner is tried in, in a sandbox : the default one of its runtime, or what
/// `AM_TEST_SANDBOX_VERSION` says (`oldest` : the oldest version API Maker runs each runtime in).
pub(crate) fn version_of(runtime: &dyn Runtime) -> String {
    match std::env::var("AM_TEST_SANDBOX_VERSION").ok().as_deref() {
        Some("oldest") => runtime.oldest_version().to_owned(),
        Some(version) if !version.is_empty() => version.to_owned(),
        _ => runtime.default_version().to_owned(),
    }
}

/// The runner of a language : on this machine when its program is here, else in a sandbox of its image.
pub(crate) async fn reach(runtime: &Arc<dyn Runtime>) -> Option<Reached> {
    let printed: Arc<parking_lot::Mutex<String>> = Arc::default();
    let takes = Arc::clone(&printed);
    let sink: am_sandbox::Printed = Arc::new(move |text: &str| takes.lock().push_str(text));
    // `node --version`, `bun --version`.
    let installed = ["--version", "version"].iter().any(|asked| {
        std::process::Command::new(runtime.native_program())
            .arg(asked)
            .output()
            .is_ok_and(|output| output.status.success())
    });
    if installed && std::env::var_os("AM_TEST_LANGUAGES_IN_DOCKER").is_none() {
        // What is printed goes to the log of a runner of this machine : only a sandbox sends it on.
        let folder = folder(runtime.name());
        let home = folder.join("runners");
        Runtimes::built_in().install(&home).expect("the files of the runners");
        // A compiled language builds its runner first, in a folder of its own.
        let options = Options {
            temp: Some(folder.join("work")),
            working_folder: Some(folder.join("work")),
            patience: Duration::from_secs(600),
            ..Options::default()
        };
        let runner = Runner::start(runtime.as_ref(), &home, &options).await.expect("a runner");
        return Some(Reached { in_sandbox: None, printed, runner: Some(runner), sandbox: None });
    }
    std::env::var_os("AM_TEST_SANDBOX_DOCKER")?;
    let docker = Docker::local();
    if !docker.is_there().await {
        return None;
    }
    let supply = Supply {
        named: std::env::var_os("AM_TEST_SANDBOX_AGENT").map(PathBuf::from),
        beside: None,
        cache: std::env::temp_dir().join("am-sandbox-test-agent"),
        builder: String::new(),
    };
    // With the core of API Maker (`AM_TEST_SANDBOX_CORE` : the folder `scripts/dev/sandbox-core.sh` builds it into) the
    // image has the agent of its runner : the runner hands it its pipe, and every frame of these tests passes through
    // it. No test here starts the core itself : that needs the databases of a server.
    let host = DockerHost::new(docker, "am/sandbox-test-languages", supply, None);
    // With `AM_TEST_SANDBOX_UNIX` (a folder of this machine which the containers of the engine see as the same folder :
    // on Linux, with the engine of this machine) each sandbox is given a Unix socket, and its runner is reached
    // through it : every test of the languages then passes through the socket.
    let sockets = std::env::var_os("AM_TEST_SANDBOX_UNIX").map(PathBuf::from);
    let host = match &sockets {
        Some(folder) => host.with_sockets(folder.clone()),
        None => host,
    };
    let host: Arc<dyn Host> = Arc::new(match std::env::var_os("AM_TEST_SANDBOX_CORE") {
        Some(core) => host.with_core(vec![PathBuf::from(core)], None),
        None => host,
    });
    let mut environment = Environment::plain(Arc::clone(runtime));
    environment.version = version_of(runtime.as_ref());
    assert_eq!(environment.refusal(), None, "{} {}", runtime.name(), environment.version);
    let image = host.image(&environment, ADMIN).await.expect("an image");
    let start = Start {
        name: format!("AM____test____{}____{}", runtime.name(), uuid::Uuid::new_v4().simple()),
        image,
        binds: Vec::new(),
        // `AM_RUNNER_PARTS=0` (a runner which takes no run in parts) reaches the runner of a sandbox as it reaches a
        // runner of this machine : the two ways a run is sent are held against each other with it.
        env: std::env::var("AM_RUNNER_PARTS").map(|said| vec![format!("AM_RUNNER_PARTS={said}")]).unwrap_or_default(),
        port: None,
        patience: Duration::from_secs(120),
        token: uuid::Uuid::new_v4().simple().to_string(),
        limits: am_sandbox::house::Limits::default(),
    };
    let sandbox = Sandbox::start(&host, &start).await.expect("a sandbox");
    if sockets.is_some() {
        assert!(
            sandbox.socket.as_deref().is_some_and(std::path::Path::exists),
            "the sandbox of {} answers at no socket : {:?}",
            runtime.name(),
            sandbox.socket
        );
    }
    let link = sandbox.link(runtime.as_ref(), PATIENCE, Some(sink)).await.expect("a runner");
    // An image which was built with the core has a runner which handed its pipe to its agent, and says so.
    if std::env::var_os("AM_TEST_SANDBOX_CORE").is_some() && runtime.core().is_some() {
        let build = link
            .hello()
            .agent
            .as_deref()
            .unwrap_or_else(|| panic!("the runner of {} did not hand its pipe to its agent", runtime.name()));
        assert!(build.len() == 16 && build.bytes().all(|digit| digit.is_ascii_hexdigit()), "{build}");
        assert!(link.hello().refs, "a runner with an agent keeps the code it is sent");
    }
    Some(Reached { in_sandbox: Some(link), printed, runner: None, sandbox: Some(sandbox) })
}
