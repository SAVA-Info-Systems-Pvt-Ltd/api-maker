//! The folders the runners of this machine (`runOnNativeProcess`) work in : the one of the server, where the code finds
//! the packages installed there.
//!
//! A test does nothing on a machine without the runtimes it runs (`node`, `bun`, `deno`).

#![expect(clippy::expect_used, reason = "a test states what it expects")]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use am_sandbox::native::{Native, Options};
use am_sandbox::{Code, Job, NoCalls, Runtime, Runtimes};
use bson::{Bson, bson, doc};

const ADMIN: &str = "608ea15e890e0c4d20101a4d";

/// Whether this machine has the program of a runtime (`go version`, `cargo --version`…).
fn installed(runtime: &dyn Runtime) -> bool {
    ["--version", "version"].iter().any(|asked| {
        std::process::Command::new(runtime.native_program())
            .arg(asked)
            .output()
            .is_ok_and(|output| output.status.success())
    })
}

/// A folder of the test, removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("am-sandbox-native-folders-{}", uuid::Uuid::new_v4().simple())))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write(file: &Path, text: &str) {
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
    std::fs::write(file, text).expect("a file");
}

/// The runners of a server, laid out as the backend lays them out : what they write goes to a folder of the server
/// (`server`), and they work in the folder the server runs in (`app`).
fn runners(folder: &Path) -> Native {
    let options = Options {
        temp: Some(folder.join("server")),
        working_folder: Some(folder.join("app")),
        // As the server waits : a moment.
        patience: Duration::from_secs(20),
        ..Options::default()
    };
    Native::new(Runtimes::built_in(), folder.join("runners"), options)
}

/// What a piece of code answered, run on the runner of its runtime.
async fn answer(native: &Native, runtime: &str, code: &str) -> Bson {
    let job = Job {
        admin: ADMIN.to_owned(),
        admin_path: "test".to_owned(),
        codes: vec![Code { api_category: "CUSTOM_APIS".to_owned(), code: code.to_owned(), ..Code::default() }],
        res: doc! { "errors": [] },
        ..Job::default()
    };
    let ran = native
        .run(runtime, &[], &job, Arc::new(NoCalls), None)
        .await
        .unwrap_or_else(|error| panic!("the code of {runtime} did not run : {error}"));
    let errors = ran.res.get_array("errors").cloned().unwrap_or_default();
    assert!(errors.is_empty(), "{runtime} : {:?}", ran.res);
    ran.res.get("output").cloned().unwrap_or(Bson::Null)
}

#[tokio::test]
async fn the_code_of_a_runner_finds_the_packages_of_the_folder_of_the_server() {
    let folder = Folder::new();
    let app = folder.0.join("app");
    write(&app.join("node_modules").join("shared-package").join("index.js"), "module.exports = 'shared';\n");
    let native = runners(&folder.0);
    let codes = [
        (&am_sandbox::Node as &dyn Runtime, "module.exports = async g => require('shared-package');"),
        (&am_sandbox::Bun, "module.exports = async g => require('shared-package');"),
        (&am_sandbox::Deno, "module.exports = async g => require('shared-package');"),
    ];
    for (runtime, code) in codes {
        if installed(runtime) {
            assert_eq!(answer(&native, runtime.name(), code).await, bson!("shared"), "{}", runtime.name());
        }
    }
    // None of them works in a folder below the one of the server.
    let server = folder.0.join("server");
    for name in ["node", "bun", "deno"] {
        assert!(!server.join(name).exists(), "{name}");
    }
}
