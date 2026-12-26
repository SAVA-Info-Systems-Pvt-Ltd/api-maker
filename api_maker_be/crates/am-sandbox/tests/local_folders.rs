//! The folders the sandboxes of this machine work in (`AM_SANDBOX_HOST=local`, [`LocalHost`]). Each sandbox works in a
//! folder of its own, as a container does, and the folder this process works in is left as it was. The code of a
//! sandbox finds there what it shares with the server : the packages installed in the folder of the server, and the
//! uploads.
//!
//! A test does nothing on a machine without the runtimes it runs (`node`, `bun`, `deno`).
//!
//! Each test moves this process into a folder of its own first, which holds what the folder of API Maker holds when it
//! runs from its sources : the manifest of cargo of a workspace. A test runs in the folder of this crate otherwise, and
//! a sandbox which worked in the folder of this process would write over the manifest of the crate.

#![expect(clippy::expect_used, reason = "a test states what it expects")]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use am_sandbox::{
    Account, Code, Config, Environment, Host, Job, LocalHost, NoCalls, Place, Runtime, Runtimes, Sandboxes, native,
};
use bson::{Bson, bson, doc};

const ADMIN: &str = "608ea15e890e0c4d20101a4d";

/// The manifest of cargo of the folder of the server : a workspace, as the folder of API Maker has it.
const MANIFEST: &str = "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n";

/// How long a sandbox may take to start its runner, and a run.
const PATIENCE: Duration = Duration::from_secs(900);

/// One test at a time moves this process : there is one folder a process works in.
static MOVING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Whether this machine has the program of a runtime (`node --version`, `bun --version`).
fn installed(runtime: &dyn Runtime) -> bool {
    ["--version", "version"].iter().any(|asked| {
        std::process::Command::new(runtime.native_program())
            .arg(asked)
            .output()
            .is_ok_and(|output| output.status.success())
    })
}

fn write(file: &Path, text: &str) {
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
    std::fs::write(file, text).expect("a file");
}

fn entries(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .expect("the folder")
        .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort_unstable();
    names
}

/// This process, moved into the folder `app` of a folder of the test for as long as this value lives. Then it is
/// back in the folder it was in, and the folder of the test goes.
struct Moved {
    root: PathBuf,
    before: PathBuf,
    _turn: tokio::sync::MutexGuard<'static, ()>,
}

impl Moved {
    /// Moves this process, once its folder holds the manifest of a workspace of cargo and what `more` writes.
    async fn away(more: impl FnOnce(&Path)) -> Self {
        let turn = MOVING.lock().await;
        let root = std::env::temp_dir().join(format!("am-sandbox-local-folders-{}", uuid::Uuid::new_v4().simple()));
        let app = root.join("app");
        write(&app.join("Cargo.toml"), MANIFEST);
        more(&app);
        let before = std::env::current_dir().expect("the folder of this process");
        std::env::set_current_dir(&app).expect("moved");
        Self { root, before, _turn: turn }
    }

    fn app(&self) -> PathBuf {
        self.root.join("app")
    }
}

impl Drop for Moved {
    fn drop(&mut self) {
        let _ = std::env::set_current_dir(&self.before);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The sandboxes of a server whose every sandbox is a process of this machine, below `root`, and that host. The
/// sandboxes see the folders `binds` names, as containers would.
fn local_sandboxes(root: &Path, binds: Vec<String>) -> (Arc<Sandboxes>, Arc<LocalHost>) {
    let host = Arc::new(LocalHost::new(Runtimes::built_in(), root.join("home")).expect("the runners of the host"));
    let sandboxes = Sandboxes::shared(Config {
        runtimes: Runtimes::built_in(),
        home: root.join("runners"),
        native: native::Options { temp: Some(root.join("server")), ..native::Options::default() },
        host: Arc::clone(&host) as Arc<dyn Host>,
        container_prefix: "AM____local____user____".to_owned(),
        binds,
        own_binds: Vec::new(),
        env: Vec::new(),
        start_patience: PATIENCE,
        idle: PATIENCE,
        runners: 1,
        output: None,
    });
    (sandboxes, host)
}

/// What a piece of code answered, run in the sandbox of its runtime.
async fn answer(sandboxes: &Sandboxes, runtime: Arc<dyn Runtime>, code: &str) -> Bson {
    let name = runtime.name();
    let account = Account {
        id: ADMIN.to_owned(),
        max: 1,
        environment: Environment::plain(runtime),
        among_oldest: None,
        restart: None,
    };
    let job = Job {
        admin: ADMIN.to_owned(),
        admin_path: "test".to_owned(),
        codes: vec![Code { api_category: "CUSTOM_APIS".to_owned(), code: code.to_owned(), ..Code::default() }],
        res: doc! { "errors": [] },
        ..Job::default()
    };
    let (ran, _) = sandboxes
        .run(Place::Sandbox, &account, &job, Arc::new(NoCalls), PATIENCE)
        .await
        .unwrap_or_else(|error| panic!("the code of {name} did not run : {error}"));
    let errors = ran.res.get_array("errors").cloned().unwrap_or_default();
    assert!(errors.is_empty(), "{name} : {:?}", ran.res);
    ran.res.get("output").cloned().unwrap_or(Bson::Null)
}

#[tokio::test]
async fn the_code_of_a_sandbox_of_this_machine_finds_the_packages_of_the_server_and_the_uploads() {
    let moved = Moved::away(|app| {
        write(&app.join("node_modules").join("shared-package").join("index.js"), "module.exports = 'shared';\n");
    })
    .await;
    // The folder of the uploads, which the sandboxes see as `uploads` in the folder they work in.
    let uploads = moved.root.join("uploads");
    write(&uploads.join("note.txt"), "noted");
    let binds = vec![format!("{}:{}/uploads", uploads.display(), am_sandbox::agent::WORK)];
    let (sandboxes, host) = local_sandboxes(&moved.root, binds);
    let javascript = "module.exports = async g => { const fs = require('fs'); fs.writeFileSync(`uploads/from-${typeof Bun !== 'undefined' ? 'bun' : typeof Deno !== 'undefined' ? 'deno' : 'node'}.txt`, 'written'); return [require('shared-package'), fs.readFileSync('uploads/note.txt', 'utf8')]; };";
    let codes = [
        (Arc::new(am_sandbox::Node) as Arc<dyn Runtime>, javascript, bson!(["shared", "noted"])),
        (Arc::new(am_sandbox::Bun), javascript, bson!(["shared", "noted"])),
        (Arc::new(am_sandbox::Deno), javascript, bson!(["shared", "noted"])),
    ];
    let mut written = Vec::new();
    for (runtime, code, expected) in codes {
        if installed(runtime.as_ref()) {
            let name = runtime.name();
            assert_eq!(answer(&sandboxes, runtime, code).await, expected, "{name}");
            written.push(format!("from-{name}.txt"));
        }
    }
    // What the code wrote in the uploads is in the folder of the uploads.
    for file in &written {
        assert_eq!(std::fs::read_to_string(uploads.join(file)).expect("written"), "written", "{file}");
    }
    // What a runner of JavaScript writes of its own is in the folder of its sandbox.
    let folders: Vec<PathBuf> = host.running().iter().map(|name| host.folder_of(name).expect("a folder")).collect();
    let has_own = |folder: &&PathBuf| entries(folder).iter().any(|entry| entry.starts_with("am-runner-"));
    assert_eq!(folders.iter().filter(has_own).count(), written.len(), "{folders:?}");
    // It goes with the sandbox. The folder of the server is as it was, and so are the packages and the uploads.
    sandboxes.shutdown().await;
    assert!(host.running().is_empty());
    assert!(folders.iter().all(|folder| !folder.exists()), "{folders:?}");
    assert_eq!(entries(&moved.app()), ["Cargo.toml", "node_modules"]);
    assert!(moved.app().join("node_modules").join("shared-package").join("index.js").is_file());
    assert_eq!(std::fs::read_to_string(uploads.join("note.txt")).expect("the uploads"), "noted");
}
