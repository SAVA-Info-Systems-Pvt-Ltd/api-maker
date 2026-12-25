//! The versions of a runtime installed for the native code of the accounts (the native languages of the Sandbox
//! Settings) : a runner started with one runs its program, with its folders first on its PATH and its variables. The
//! accounts which chose the same version share a runner, the others have runners of their own, and the program of the
//! PATH of the server keeps its runner.
//!
//! A version here is a folder whose program is a link to the one of this machine : what is proven is which runner, which
//! program, which PATH and which folders. The installs from the publishers are proven by the tests of am-core. A test
//! does nothing on a machine without the runtime it runs (`node`).

#![expect(clippy::expect_used, reason = "a test states what it expects")]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use am_sandbox::native::{Native, Options, Toolchain};
use am_sandbox::{Code, Job, NoCalls, Runtimes};
use bson::{Bson, doc};

const ADMIN: &str = "608ea15e890e0c4d20101a4d";

/// The program of a name on the PATH of this process, as the system names it.
fn program_of_this_machine(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|folder| folder.join(name))
        .find(|file| file.is_file())
        .and_then(|file| std::fs::canonicalize(file).ok())
}

/// A folder of the test, removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("am-sandbox-native-toolchains-{}", uuid::Uuid::new_v4().simple())))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A version of a runtime in `folder` : its `bin` holds a link named `program` to the program of this machine.
#[cfg(unix)]
fn toolchain(folder: &Path, key: &str, program: &Path) -> Toolchain {
    let bin = folder.join(key.replace(' ', "-")).join("bin");
    std::fs::create_dir_all(&bin).expect("a folder");
    let name = program.file_name().expect("a name");
    std::os::unix::fs::symlink(program, bin.join(name)).expect("a link");
    Toolchain { key: key.to_owned(), label: key.to_owned(), paths: vec![bin] }
}

/// The runners of a server, laid out as the backend lays them out.
fn runners(folder: &Path) -> Native {
    let options = Options {
        temp: Some(folder.join("server")),
        working_folder: Some(folder.join("app")),
        patience: Duration::from_secs(20),
        ..Options::default()
    };
    Native::new(Runtimes::built_in(), folder.join("runners"), options)
}

/// What a piece of code answered, run on the runner of its runtime and toolchain.
async fn answer(native: &Native, runtime: &str, toolchain: Option<&Toolchain>, code: &str) -> Bson {
    let job = Job {
        admin: ADMIN.to_owned(),
        admin_path: "test".to_owned(),
        codes: vec![Code { api_category: "CUSTOM_APIS".to_owned(), code: code.to_owned(), ..Code::default() }],
        res: doc! { "errors": [] },
        ..Job::default()
    };
    let ran = native
        .run_with(runtime, am_sandbox::native::Kit { toolchain, ..Default::default() }, &job, Arc::new(NoCalls), None)
        .await
        .unwrap_or_else(|error| panic!("the code of {runtime} did not run : {error}"));
    let errors = ran.res.get_array("errors").cloned().unwrap_or_default();
    assert!(errors.is_empty(), "{runtime} : {:?}", ran.res);
    ran.res.get("output").cloned().unwrap_or(Bson::Null)
}

/// A text of what a piece of code answered.
fn text_of(answer: &Bson, name: &str) -> String {
    answer.as_document().and_then(|answer| answer.get_str(name).ok()).unwrap_or_default().to_owned()
}

#[cfg(unix)]
#[tokio::test]
async fn the_code_of_each_toolchain_runs_on_a_runner_started_with_it() {
    let Some(node) = program_of_this_machine("node") else { return };
    let folder = Folder::new();
    let native = runners(&folder.0);
    let first = toolchain(&folder.0.join("languages"), "node 24.11.1", &node);
    let second = toolchain(&folder.0.join("languages"), "node 22.21.0", &node);
    let code = "module.exports = async g => ({ first: process.env.PATH.split(require('path').delimiter)[0], pid: String(process.pid) });";

    let plain = answer(&native, "node", None, code).await;
    let of_first = answer(&native, "node", Some(&first), code).await;
    let again = answer(&native, "node", Some(&first), code).await;
    let of_second = answer(&native, "node", Some(&second), code).await;

    // Each toolchain has a runner of its own, with its folders first on its PATH ; the code of the accounts which chose
    // the same toolchain meets the same runner ; the program of the PATH keeps its runner.
    assert_ne!(PathBuf::from(text_of(&plain, "first")), first.paths[0]);
    assert_eq!(PathBuf::from(text_of(&of_first, "first")), first.paths[0]);
    assert_eq!(PathBuf::from(text_of(&of_second, "first")), second.paths[0]);
    assert_eq!(text_of(&again, "pid"), text_of(&of_first, "pid"));
    let pids = [text_of(&plain, "pid"), text_of(&of_first, "pid"), text_of(&of_second, "pid")];
    assert!(pids[0] != pids[1] && pids[1] != pids[2] && pids[0] != pids[2], "{pids:?}");

    // The toolchains the runners use are not removed from the machine ; once a runner of one ended, it is not in use.
    assert_eq!(native.toolchains_in_use(), ["node 22.21.0", "node 24.11.1"]);
    assert!(native.end_toolchain("node 24.11.1"));
    let mut left = native.toolchains_in_use();
    for _ in 0..50 {
        if left == ["node 22.21.0"] {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        left = native.toolchains_in_use();
    }
    assert_eq!(left, ["node 22.21.0"]);
    // The next code of that toolchain meets a new runner.
    let after = answer(&native, "node", Some(&first), code).await;
    assert_eq!(PathBuf::from(text_of(&after, "first")), first.paths[0]);
    assert_ne!(text_of(&after, "pid"), text_of(&of_first, "pid"));
}
