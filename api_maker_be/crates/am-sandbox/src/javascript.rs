//! JavaScript and TypeScript : Node.js and Bun run the same runner (`runner.js`). TypeScript is compiled to
//! JavaScript when it is saved.
//!
//! The code of an account gets `require` : the packages of the account (installed in the folder the runners work
//! in), `types` (`types.js` : the declarations of API Maker compiled, its enums) and its utility classes.

use std::borrow::Cow;
use std::path::Path;

use am_packed::{Packed, packed};

use crate::runtime::{Family, Package, Registry, Runtime, quoted};

static RUNNER_JS: Packed = packed!("assets/javascript/runner.js");
/// The module `types` of the code of the accounts (`types.js` : the declarations of API Maker compiled, its enums),
/// as CommonJS. The runner of JavaScript has it as a file; who calls JavaScript of an account elsewhere (the functions
/// of schemas, in the agent of a sandbox) gives it the same.
pub static TYPES_JS: &str = include_str!("../assets/javascript/types.js");
/// The methods of `g.sys` a test case can mock, with the ids of their APIs (`TEST_CASE_MOCK_METHODS`,
/// `tools/js/dump_mock_methods.js`).
static MOCK_METHODS_JSON: Packed = packed!("assets/javascript/mock-methods.json");

/// Whether a text can be the name of a package of npm : `lodash`, `@types/node`.
fn is_npm_name(name: &str) -> bool {
    let part = |part: &str| {
        !part.is_empty()
            && !part.starts_with(['.', '_'])
            && part.chars().all(|letter| letter.is_ascii_alphanumeric() || "-._~".contains(letter))
    };
    name.len() <= 214
        && match name.strip_prefix('@') {
            Some(scoped) => scoped.split_once('/').is_some_and(|(scope, name)| part(scope) && part(name)),
            None => part(name),
        }
}

/// Whether a text can be a version of a package of npm : a version, a range of versions, a tag.
fn is_npm_version(version: &str) -> bool {
    version.len() <= 100
        && version.chars().all(|letter| letter.is_ascii_alphanumeric() || ".-+~^<>=*| ".contains(letter))
}

/// Why a package can not be one of npm.
fn refuse_npm(package: &Package) -> Option<String> {
    if !is_npm_name(&package.name) {
        return Some(format!(
            "'{}' is no name of a package of npm : letters, digits, '-', '.', '_' and '~', with a scope like '@scope/name'.",
            package.name
        ));
    }
    if !is_npm_version(&package.version) {
        return Some(format!(
            "'{}' is no version of '{}' : a version (4.17.21), a range (^4.17.0) or a tag (latest).",
            package.version, package.name
        ));
    }
    None
}

/// The packages as words of a shell : `'name@version'`, or the name alone without a version.
fn npm_words(packages: &[Package]) -> Vec<String> {
    packages
        .iter()
        .filter(|package| refuse_npm(package).is_none())
        .map(|package| match package.version.as_str() {
            "" => quoted(&package.name),
            version => quoted(&format!("{}@{version}", package.name)),
        })
        .collect()
}

/// The packages as words of their own (no shell reads them) : `name@version`, or the name alone without a version.
fn npm_plain(packages: &[Package]) -> Vec<String> {
    packages
        .iter()
        .filter(|package| refuse_npm(package).is_none())
        .map(|package| match package.version.as_str() {
            "" => package.name.clone(),
            version => format!("{}@{version}", package.name),
        })
        .collect()
}

/// The packages of npm installed in a folder of the machine of the backend by `program` (`npm install`, `bun add`) :
/// the folder gets a `package.json` first, so the tool installs there, never in a folder above it which has one.
fn npm_natively(packages: &[Package], program: String, verb: &[&str]) -> crate::NativeInstall {
    let words = npm_plain(packages);
    if words.is_empty() {
        return crate::NativeInstall::default();
    }
    let args: Vec<String> = verb.iter().map(|word| (*word).to_owned()).chain(words).collect();
    crate::NativeInstall {
        folders: Vec::new(),
        files: vec![("package.json".to_owned(), "{ \"private\": true }\n".to_owned())],
        steps: vec![crate::NativeStep::run(program, args)],
    }
}

/// The file the runner of every runtime of JavaScript is written under.
const RUNNER: &str = "runner.js";

/// The files of the runner of every runtime of JavaScript.
fn files() -> Vec<(&'static str, Cow<'static, [u8]>)> {
    vec![
        (RUNNER, RUNNER_JS.bytes()),
        ("types.js", Cow::Borrowed(TYPES_JS.as_bytes())),
        ("mock-methods.json", MOCK_METHODS_JSON.bytes()),
    ]
}

/// The launch of the runner of a runtime of JavaScript : `program`, its arguments before the file of the runner, the
/// runner.
fn launch(program: &str, before: &[&str], folder: &Path) -> crate::Launch {
    let mut args: Vec<String> = before.iter().map(|arg| (*arg).to_owned()).collect();
    args.push(folder.join(RUNNER).display().to_string());
    crate::Launch {
        program: program.to_owned(),
        args,
        env: vec![("AM_RUNNER_ASSETS".to_owned(), folder.display().to_string())],
    }
}

/// Node.js.
#[derive(Debug, Clone, Copy, Default)]
pub struct Node;

impl Runtime for Node {
    fn name(&self) -> &'static str {
        "node"
    }

    fn family(&self) -> Family {
        Family::JavaScript
    }

    fn label(&self) -> &'static str {
        "Node.js"
    }

    fn default_version(&self) -> &'static str {
        "24"
    }

    fn suggested_versions(&self) -> &'static [&'static str] {
        &["26", "24", "22", "20"]
    }

    fn oldest_version(&self) -> &'static str {
        // Node.js 20 : April 2023.
        "20"
    }

    fn image_template(&self) -> &'static str {
        "node:{version}-slim"
    }

    fn docker_hub(&self) -> (&'static str, &'static str) {
        ("library/node", "{version}-slim")
    }

    fn registry(&self) -> Registry {
        Registry::Npm
    }

    fn files(&self) -> Vec<(&'static str, Cow<'static, [u8]>)> {
        files()
    }

    fn launch(&self, folder: &Path) -> crate::Launch {
        launch("node", &[], folder)
    }

    fn install(&self, packages: &[Package]) -> Vec<String> {
        let words = npm_words(packages);
        if words.is_empty() {
            return Vec::new();
        }
        vec![format!("RUN npm install --no-audit --no-fund --loglevel=error {}", words.join(" "))]
    }

    fn install_natively(&self, packages: &[Package], _folder: &Path, _tools: &Path) -> crate::NativeInstall {
        let program = crate::runtime::script("npm", "cmd");
        npm_natively(packages, program, &["install", "--no-audit", "--no-fund", "--loglevel=error"])
    }

    fn refuse_package(&self, package: &Package) -> Option<String> {
        refuse_npm(package)
    }

    fn core(&self) -> Option<crate::agent::CoreKind> {
        // Both runtimes load the same addon : both speak Node-API.
        Some(crate::agent::CoreKind::Napi)
    }
}

/// Bun.
#[derive(Debug, Clone, Copy, Default)]
pub struct Bun;

impl Runtime for Bun {
    fn name(&self) -> &'static str {
        "bun"
    }

    fn family(&self) -> Family {
        Family::JavaScript
    }

    fn label(&self) -> &'static str {
        "Bun"
    }

    fn default_version(&self) -> &'static str {
        "1"
    }

    fn suggested_versions(&self) -> &'static [&'static str] {
        &["1", "1.4", "1.3"]
    }

    fn oldest_version(&self) -> &'static str {
        // Bun 1.0 : September 2023, its first release which is no preview.
        "1.0"
    }

    fn image_template(&self) -> &'static str {
        "oven/bun:{version}-slim"
    }

    fn docker_hub(&self) -> (&'static str, &'static str) {
        ("oven/bun", "{version}-slim")
    }

    fn registry(&self) -> Registry {
        Registry::Npm
    }

    fn files(&self) -> Vec<(&'static str, Cow<'static, [u8]>)> {
        files()
    }

    fn launch(&self, folder: &Path) -> crate::Launch {
        // Bun installs a package code asks for when no `node_modules` is there : only the packages of the account
        // are there.
        launch("bun", &["--no-install"], folder)
    }

    fn install(&self, packages: &[Package]) -> Vec<String> {
        let words = npm_words(packages);
        if words.is_empty() {
            return Vec::new();
        }
        vec![format!("RUN bun add --no-progress {}", words.join(" "))]
    }

    fn install_natively(&self, packages: &[Package], _folder: &Path, _tools: &Path) -> crate::NativeInstall {
        npm_natively(packages, self.native_program(), &["add", "--no-progress"])
    }

    fn refuse_package(&self, package: &Package) -> Option<String> {
        refuse_npm(package)
    }

    fn core(&self) -> Option<crate::agent::CoreKind> {
        // Both runtimes load the same addon : both speak Node-API.
        Some(crate::agent::CoreKind::Napi)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packages(pairs: &[(&str, &str)]) -> Vec<Package> {
        pairs.iter().map(|(name, version)| Package::new(name, version)).collect()
    }

    /// Every call of `g.sys` can be mocked by a test case : the methods the runner has are the ones of the list
    /// (`tools/js/dump_mock_methods.js` writes it). A new call which is not in it fails here.
    #[test]
    fn every_call_of_the_code_can_be_mocked() {
        let runner = include_str!("../assets/javascript/runner.js");
        let methods = |constant: &str| -> Vec<String> {
            let from = runner.find(&format!("const {constant} = [")).unwrap_or_else(|| panic!("{constant}"));
            let list = &runner[from..];
            let list = &list[list.find('[').expect("a list") + 1..list.find(']').expect("its end")];
            list.split(',')
                .map(|name| name.trim().trim_matches('\'').to_owned())
                .filter(|name| !name.is_empty())
                .collect()
        };
        let mut expected = Vec::new();
        for method in methods("DB_METHODS").into_iter().chain(methods("STREAM_METHODS")) {
            expected.push(format!("g.sys.db.gen.{method}Gen"));
            expected.push(format!("g.sys.db.{method}"));
        }
        expected.extend(methods("SYSTEM_METHODS").iter().map(|method| format!("g.sys.system.{method}")));
        expected.extend(methods("CACHE_METHODS").iter().map(|method| format!("g.sys.cache.{method}")));
        let listed: Vec<serde_json::Value> = serde_json::from_str(&MOCK_METHODS_JSON.text()).expect("a list");
        let mut names: Vec<String> =
            listed.iter().map(|method| method["name"].as_str().expect("a name").to_owned()).collect();
        let mut ids: Vec<&str> = listed.iter().map(|method| method["id"].as_str().expect("an id")).collect();
        expected.sort();
        names.sort();
        assert!(expected.len() > 40, "the methods of the runner are read : {expected:?}");
        assert_eq!(names, expected);
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count, "each call has an id of its own");
    }

    #[test]
    fn packages_of_npm_are_installed_by_the_tool_of_each_runtime() {
        let asked = packages(&[("lodash", "4.17.21"), ("@types/node", ""), ("left-pad", "^1.3.0")]);
        assert_eq!(
            Node.install(&asked),
            ["RUN npm install --no-audit --no-fund --loglevel=error 'lodash@4.17.21' '@types/node' 'left-pad@^1.3.0'"]
        );
        assert_eq!(Bun.install(&asked), ["RUN bun add --no-progress 'lodash@4.17.21' '@types/node' 'left-pad@^1.3.0'"]);
        // Without packages nothing is installed.
        assert!(Node.install(&[]).is_empty());
        assert!(Bun.install(&[]).is_empty());
    }

    #[test]
    fn what_is_no_package_of_npm_is_refused_in_words_and_never_reaches_a_shell() {
        let bad = packages(&[("x; rm -rf /", "1"), ("left-pad", "1.0.0' && echo"), (".hidden", ""), ("@scope", "1")]);
        for package in &bad {
            assert!(Node.refuse_package(package).is_some(), "{package:?}");
        }
        assert!(Node.install(&bad).is_empty());
        assert!(Bun.install(&bad).is_empty());
        let said = Node.refuse_package(&Package::new("left-pad", "1.0.0' && echo")).expect("refused");
        assert!(said.contains("is no version of 'left-pad'"), "{said}");
        assert_eq!(Node.refuse_package(&Package::new("@types/node", "^22")), None);
    }

    #[test]
    fn each_runtime_starts_the_same_runner_its_own_way() {
        let folder = Path::new("/opt/am/runners/x");
        assert_eq!(Node.launch(folder).program, "node");
        assert_eq!(Node.launch(folder).args, ["/opt/am/runners/x/runner.js"]);
        assert_eq!(Bun.launch(folder).program, "bun");
        // Bun never installs a package by itself : the runner is its last argument.
        assert_eq!(Bun.launch(folder).args, ["--no-install", "/opt/am/runners/x/runner.js"]);
        // The same runner, under the same name.
        assert!(Node.files() == Bun.files());
        assert_eq!(Node.files()[0].0, "runner.js");
        assert_eq!(Node.image("22"), "node:22-slim");
        assert_eq!(Bun.image(""), "oven/bun:1-slim");
    }
}
