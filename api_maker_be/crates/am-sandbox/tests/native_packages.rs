//! The packages of the settings of an account for its code which runs on the machine of the server
//! (`runOnNativeProcess`) : they are installed in a folder of their own, with the tool of the registry of the runtime,
//! and a runner of the runtime works there for every account with the same packages ; the code of the accounts which
//! name none runs on the runner which works in the folder of the server, as before.
//!
//! - On this machine, for each runtime it has (`node`, `bun`, `deno`) : the code finds its packages, and the packages of the
//!   folder of the server too, the code of an account without packages does not find them, two accounts with the same
//!   packages share a runner, a runner nothing ran on ends and the next one finds the packages where they were
//!   installed, and a package the registry does not have is said in words.
//! - In the image of each runtime (with `AM_TEST_SANDBOX_DOCKER`) : what installs the packages on a machine installs
//!   them, with the tools of a Linux of that runtime.

#![expect(clippy::expect_used, reason = "a test states what it expects")]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use am_sandbox::native::{INSTALLED_MARK, Native, Options};
use am_sandbox::{Code, Error, Job, NoCalls, Package, Runtime, Runtimes};
use bson::{Bson, doc};

const ADMIN: &str = "608ea15e890e0c4d20101a4d";

/// Whether this machine has the program of a runtime (`node --version`, `bun --version`).
fn installed(program: &str) -> bool {
    ["--version", "version"].iter().any(|asked| {
        std::process::Command::new(program).arg(asked).output().is_ok_and(|output| output.status.success())
    })
}

/// A folder of the test, removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        Self(std::env::temp_dir().join(format!("am-sandbox-native-packages-{name}-{}", uuid::Uuid::new_v4().simple())))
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

/// The runners of a server as the backend lays them out : what they write goes to a folder of the server (`server`),
/// and the ones without packages work in the folder the server runs in (`app`), which holds a package of npm.
fn runners(folder: &Path) -> Native {
    write(&folder.join("app/node_modules/shared-package/index.js"), "module.exports = 'shared';\n");
    let options = Options {
        temp: Some(folder.join("server")),
        working_folder: Some(folder.join("app")),
        patience: Duration::from_secs(20),
        ..Options::default()
    };
    Native::new(Runtimes::built_in(), folder.join("runners"), options)
}

/// What a piece of code answered on the runner of its runtime with these packages.
async fn answer(native: &Native, runtime: &str, packages: &[Package], code: &str) -> Result<Bson, Error> {
    let job = Job {
        admin: ADMIN.to_owned(),
        admin_path: "test".to_owned(),
        codes: vec![Code { api_category: "CUSTOM_APIS".to_owned(), code: code.to_owned(), ..Code::default() }],
        res: doc! { "errors": [] },
        ..Job::default()
    };
    let ran = native.run(runtime, packages, &job, Arc::new(NoCalls), None).await?;
    let errors = ran.res.get_array("errors").cloned().unwrap_or_default();
    assert!(errors.is_empty(), "{runtime} : {:?}", ran.res);
    Ok(ran.res.get("output").cloned().unwrap_or(Bson::Null))
}

/// The code of JavaScript of the test : whether it finds a package, the package of the folder of the server, its
/// process.
const JAVASCRIPT: &str = "module.exports = async g => { const has = (name) => { try { require(name); return true; } catch (e) { return false; } }; return [has('is-odd'), require('shared-package'), process.pid]; };";

/// Code which names a package as Deno and the Edge Functions of Supabase do (`npm:is-odd@3`) finds the one which is
/// installed, on every runtime ; a package of JSR is there on Deno alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_code_of_javascript_names_a_package_with_its_registry() {
    const CODE: &str = "module.exports = async g => { const get = (name) => { try { return typeof require(name); } catch (e) { return e.message.split('\\n')[0]; } }; return { npm: get('npm:is-odd@3.0.1'), any: get('npm:/is-odd'), plain: get('is-odd'), below: get('npm:is-odd@3/package.json'), resolved: require.resolve('npm:is-odd@3') === require.resolve('is-odd'), jsr: get('jsr:@std/encoding@1/hex'), absent: get('npm:lodash@4') }; };";
    for runtime in ["node", "bun", "deno"] {
        if !installed(runtime) {
            continue;
        }
        let folder = Folder::new(&format!("{runtime}-named"));
        let native = runners(&folder.0);
        let packages = vec![Package::new("is-odd", "3.0.1"), Package::new("jsr:@std/encoding", "^1.0.0")];
        let said = answer(&native, runtime, &packages, CODE).await.expect("the code ran");
        let said = said.as_document().expect("an object").clone();
        for name in ["npm", "any", "plain"] {
            assert_eq!(said.get_str(name).ok(), Some("function"), "{runtime} {name} : {said}");
        }
        assert_eq!(said.get_str("below").ok(), Some("object"), "{runtime} : {said}");
        assert_eq!(said.get_bool("resolved").ok(), Some(true), "{runtime} : {said}");
        assert_eq!(said.get_str("jsr").ok() == Some("object"), runtime == "deno", "{runtime} : {said}");
        assert!(said.get_str("absent").is_ok_and(|said| said.contains("'lodash'")), "{runtime} : {said}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_code_of_javascript_on_this_machine_finds_the_packages_of_its_account() {
    for runtime in ["node", "bun", "deno"] {
        if !installed(runtime) {
            continue;
        }
        let folder = Folder::new(runtime);
        let native = runners(&folder.0);
        let packages = vec![Package::new("is-odd", "3.0.1")];
        // With the packages of its account, and the ones of the folder of the server.
        let with = answer(&native, runtime, &packages, JAVASCRIPT).await.expect("the code ran");
        let with = with.as_array().expect("a list").clone();
        assert_eq!((&with[0], &with[1]), (&Bson::Boolean(true), &Bson::String("shared".to_owned())), "{runtime}");
        // Another account with the same packages, named in another order with one npm does not take : the same runner.
        let same = vec![Package::new("bad name!", "1"), Package::new("is-odd", "3.0.1")];
        let again = answer(&native, runtime, &same, JAVASCRIPT).await.expect("the code ran");
        assert_eq!(again.as_array().expect("a list")[2], with[2], "{runtime} : the runner of these packages");
        // An account which names none : the runner of the folder of the server, which has not its packages.
        let none = answer(&native, runtime, &[], JAVASCRIPT).await.expect("the code ran");
        let none = none.as_array().expect("a list").clone();
        assert_eq!((&none[0], &none[1]), (&Bson::Boolean(false), &Bson::String("shared".to_owned())), "{runtime}");
        assert_ne!(none[2], with[2], "{runtime} : another runner");
        // The packages are in a folder of their own, listed there once installed.
        let key =
            am_sandbox::native::packages_key(Runtimes::built_in().get(runtime).expect("a runtime").as_ref(), &packages);
        let installed_in = folder.0.join("server").join("packages").join(format!("{runtime}-{key}"));
        assert!(
            installed_in.join("node_modules").join("is-odd").join("package.json").is_file(),
            "{}",
            installed_in.display()
        );
        assert_eq!(std::fs::read_to_string(installed_in.join(INSTALLED_MARK)).expect("the list"), "is-odd@3.0.1\n");
        // A runner nothing ran on for a while ends ; the next one works in the same folder, installed already.
        let mark = std::fs::metadata(installed_in.join(INSTALLED_MARK)).expect("the list").modified().expect("a time");
        native.sweep(Duration::ZERO);
        let later = answer(&native, runtime, &packages, JAVASCRIPT).await.expect("the code ran");
        let later = later.as_array().expect("a list").clone();
        assert_eq!(later[0], Bson::Boolean(true), "{runtime}");
        assert_ne!(later[2], with[2], "{runtime} : a new runner");
        let after = std::fs::metadata(installed_in.join(INSTALLED_MARK)).expect("the list").modified().expect("a time");
        assert_eq!(after, mark, "{runtime} : not installed again");
        // The runner of the folder of the server, which nothing ran on either, ended too : the next code starts another.
        let again = answer(&native, runtime, &[], JAVASCRIPT).await.expect("the code ran");
        let again = again.as_array().expect("a list").clone();
        assert_eq!((&again[0], &again[1]), (&none[0], &none[1]), "{runtime}");
        assert_ne!(again[2], none[2], "{runtime} : a new runner");
        // One which ran within the time stays.
        native.sweep(Duration::from_secs(3600));
        let still = answer(&native, runtime, &[], JAVASCRIPT).await.expect("the code ran");
        assert_eq!(still.as_array().expect("a list")[2], again[2], "{runtime}");
        // A package npm does not have : said in words, nothing is left of the install, and the next run tries again.
        let missing = vec![Package::new("am-no-such-package-0b5e7c", "1.0.0")];
        match answer(&native, runtime, &missing, JAVASCRIPT).await {
            Err(Error::Start(said)) => {
                let label = Runtimes::built_in().get(runtime).expect("a runtime").label();
                assert!(
                    said.starts_with(&format!("the packages of {label} could not be installed on this server : ")),
                    "{said}"
                );
            }
            other => panic!("{runtime} : the install fails : {other:?}"),
        }
        let key =
            am_sandbox::native::packages_key(Runtimes::built_in().get(runtime).expect("a runtime").as_ref(), &missing);
        let left = folder.0.join("server").join("packages").join(format!("{runtime}-{key}"));
        assert!(!left.join(INSTALLED_MARK).exists(), "{runtime}");
    }
}

/// Runs what installs packages on a machine (`install_natively`) in a container of an image of the runtime : the folder
/// of the packages is `/work` there, the folder of the tools `/tools`. What the image does not have, the install does
/// not have either.
fn install_in(image: &str, runtime: &dyn Runtime, packages: &[Package], work: &Path, tools: &Path) {
    let install = runtime.install_natively(packages, Path::new("/work"), Path::new("/tools"));
    let on_this_machine = |inside: &Path| match inside.strip_prefix("/tools") {
        Ok(below) => tools.join(below),
        Err(_) => work.join(inside.strip_prefix("/work").unwrap_or(inside)),
    };
    for made in &install.folders {
        std::fs::create_dir_all(on_this_machine(made)).expect("a folder");
    }
    for (path, text) in &install.files {
        write(&work.join(path), text);
    }
    for step in &install.steps {
        if step.unless.as_deref().is_some_and(|file| on_this_machine(file).exists()) {
            continue;
        }
        let mut docker = std::process::Command::new("docker");
        docker.args(["run", "--rm", "-w", "/work"]);
        docker.arg("-v").arg(format!("{}:/work", work.display()));
        docker.arg("-v").arg(format!("{}:/tools", tools.display()));
        for (name, value) in &step.env {
            docker.arg("-e").arg(format!("{name}={value}"));
        }
        docker.arg("--entrypoint").arg(&step.program).arg(image).args(&step.args);
        let output = docker.output().expect("docker runs");
        assert!(
            output.status.success(),
            "{image} : {} {:?} : {}{}",
            step.program,
            step.args,
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout)
        );
    }
}

#[test]
fn the_packages_of_every_runtime_install_with_the_tools_of_a_linux_of_it() {
    if std::env::var("AM_TEST_SANDBOX_DOCKER").is_err() {
        return;
    }
    let runtimes = Runtimes::built_in();
    let cases: [(&str, &str, Package, &str); 4] = [
        ("node", "node:24-slim", Package::new("is-odd", "3.0.1"), "node_modules/is-odd/package.json"),
        ("bun", "oven/bun:1-slim", Package::new("is-even", "1.0.0"), "node_modules/is-even/package.json"),
        ("deno", "denoland/deno:debian-2.9.9", Package::new("is-even", "1.0.0"), "node_modules/is-even/package.json"),
        // A package of JSR, which Deno alone installs.
        (
            "deno",
            "denoland/deno:debian-2.9.9",
            Package::new("jsr:@std/encoding", "^1.0.0"),
            "node_modules/@std/encoding/package.json",
        ),
    ];
    let tools_root = Folder::new("tools");
    for (name, image, package, made) in cases {
        let work = Folder::new(name);
        std::fs::create_dir_all(&work.0).expect("a folder");
        let tools = tools_root.0.join(name);
        std::fs::create_dir_all(&tools).expect("a folder");
        let runtime = runtimes.get(name).expect("a runtime");
        install_in(image, runtime.as_ref(), std::slice::from_ref(&package), &work.0, &tools);
        assert!(work.0.join(made).is_file(), "{name} : {made} in {}", work.0.display());
    }
}
