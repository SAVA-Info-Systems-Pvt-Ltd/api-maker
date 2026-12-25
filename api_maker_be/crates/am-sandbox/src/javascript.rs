//! JavaScript and TypeScript : Node.js, Bun and Deno run the same runner (`runner.js`). TypeScript is compiled to
//! JavaScript when it is saved.
//!
//! The code of an account gets `require` : the packages of the account (installed in the folder the runners work
//! in), `types` (`types.js` : the declarations of API Maker compiled, its enums) and its utility classes.
//!
//! The packages are the ones of npm, for every runtime. A package of JSR (`jsr:@std/encoding`) is installed for Deno
//! alone : Node.js and Bun leave it out.

use std::borrow::Cow;
use std::path::Path;

use am_packed::{Packed, packed};

use crate::permissions::Permissions;
use crate::resources::{Needs, Told};
use crate::runtime::{Family, How, Package, Registry, Runtime, quoted};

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

/// The name of a package of JSR, the registry of Deno, without what says so : `@std/encoding` of `jsr:@std/encoding`.
fn jsr_name(name: &str) -> Option<&str> {
    name.strip_prefix("jsr:")
}

/// Whether a text can be the name of a package of JSR : a scope and a name, in small letters, digits and `-`.
fn is_jsr_name(name: &str) -> bool {
    let part = |part: &str| {
        !part.is_empty()
            && !part.starts_with('-')
            && part.chars().all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-')
    };
    name.strip_prefix('@')
        .and_then(|scoped| scoped.split_once('/'))
        .is_some_and(|(scope, name)| scope.len() <= 20 && name.len() <= 58 && part(scope) && part(name))
}

/// Whether a text can be a version of a package of npm : a version, a range of versions, a tag.
fn is_npm_version(version: &str) -> bool {
    version.len() <= 100
        && version.chars().all(|letter| letter.is_ascii_alphanumeric() || ".-+~^<>=*| ".contains(letter))
}

/// Why a package can not be one of npm, nor one of JSR.
fn refuse_npm(package: &Package) -> Option<String> {
    if let Some(name) = jsr_name(&package.name) {
        if !is_jsr_name(name) {
            return Some(format!(
                "'{}' is no name of a package of JSR : a scope and a name in small letters, digits and '-', like 'jsr:@std/encoding'.",
                package.name
            ));
        }
    } else if !is_npm_name(&package.name) {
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

/// The packages of npm among these, without the ones which can be none.
fn of_npm(packages: &[Package]) -> impl Iterator<Item = &Package> {
    packages.iter().filter(|package| refuse_npm(package).is_none() && jsr_name(&package.name).is_none())
}

/// The packages as words of a shell : `'name@version'`, or the name alone without a version.
fn npm_words(packages: &[Package]) -> Vec<String> {
    of_npm(packages)
        .map(|package| match package.version.as_str() {
            "" => quoted(&package.name),
            version => quoted(&format!("{}@{version}", package.name)),
        })
        .collect()
}

/// The packages as words of their own (no shell reads them) : `name@version`, or the name alone without a version.
fn npm_plain(packages: &[Package]) -> Vec<String> {
    of_npm(packages)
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

/// The file the runner is written under for Node.js and Bun.
const RUNNER: &str = "runner.js";
/// The file it is written under for Deno, which reads a file with this ending as CommonJS, and any other as a module.
const RUNNER_OF_DENO: &str = "runner.cjs";

/// The files of the runner of every runtime of JavaScript. `runner` : the name the runner is written under.
fn files(runner: &'static str) -> Vec<(&'static str, Cow<'static, [u8]>)> {
    vec![
        (runner, RUNNER_JS.bytes()),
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

/// The option of V8 which says how much memory the values of the code may take, in MB : Node.js and Deno read it.
const HEAP_OPTION: &str = "--max-old-space-size=";
/// The memory of a runner on V8 : its young values and its compiled code stand beside the heap the option counts.
const NEEDS_OF_V8: Needs = Needs { sandbox: 128, runner: 96, beside: 96, each: 256 };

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
        files(RUNNER)
    }

    fn needs(&self) -> Needs {
        NEEDS_OF_V8
    }

    fn told_heap(&self, heap_mb: u32) -> Vec<Told> {
        vec![Told::Option { variable: "NODE_OPTIONS", option: HEAP_OPTION, value: heap_mb.to_string() }]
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
        // The three runtimes load the same addon : all of them speak Node-API.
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
        files(RUNNER)
    }

    fn needs(&self) -> Needs {
        Needs { sandbox: 128, runner: 96, beside: 64, each: 256 }
    }

    fn told_heap(&self, heap_mb: u32) -> Vec<Told> {
        // The engine of Bun has no most : it is told a machine with that much memory, and cleans up as on one. What takes
        // more all the same is ended by the launcher of the sandbox.
        vec![Told::Variable("BUN_JSC_forceRAMSize", (u64::from(heap_mb) * 1024 * 1024).to_string())]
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
        // The three runtimes load the same addon : all of them speak Node-API.
        Some(crate::agent::CoreKind::Napi)
    }
}

/// Deno, with the packages of npm and JSR in a folder `node_modules` it is told to use.
#[derive(Debug, Clone, Copy, Default)]
pub struct Deno;

/// The version of Deno API Maker is tested with : the default one of the sandboxes, and the one which runs the Edge
/// Functions of a Supabase project where they run without Docker (`supabase/functions/deno.rs` of `am-core`).
pub const DENO_VERSION: &str = "2.9.9";

/// What Deno is told in its environment : it looks for no newer version of itself, and writes no colours.
pub const DENO_QUIET: [(&str, &str); 2] = [("DENO_NO_UPDATE_CHECK", "1"), ("NO_COLOR", "1")];

impl Deno {
    /// The `package.json` of these packages : `{"dependencies":{"lodash":"4.17.21","@std/encoding":"jsr:^1"}}`. `None`
    /// for none.
    fn manifest(packages: &[Package]) -> Option<String> {
        let dependencies: Vec<String> = packages
            .iter()
            .filter(|package| refuse_npm(package).is_none())
            .map(|package| {
                let version = package.version.as_str();
                let (name, version) = match jsr_name(&package.name) {
                    Some(name) => (name, format!("jsr:{}", if version.is_empty() { "*" } else { version })),
                    None => (package.name.as_str(), if version.is_empty() { "latest" } else { version }.to_owned()),
                };
                format!("\"{name}\":\"{version}\"")
            })
            .collect();
        (!dependencies.is_empty()).then(|| format!("{{\"dependencies\":{{{}}}}}", dependencies.join(",")))
    }
}

impl Runtime for Deno {
    fn name(&self) -> &'static str {
        "deno"
    }

    fn family(&self) -> Family {
        Family::JavaScript
    }

    fn label(&self) -> &'static str {
        "Deno"
    }

    fn default_version(&self) -> &'static str {
        DENO_VERSION
    }

    fn suggested_versions(&self) -> &'static [&'static str] {
        &["2.9.9", "2.8.3", "2.7.14", "2.6.10"]
    }

    fn oldest_version(&self) -> &'static str {
        // Deno 2.6.8 (February 2026) : the oldest one the runner is tried on. It leaves out the variables which are not
        // allowed (2.6.0), and installs packages of JSR beside the ones of npm. Its images are tagged by their three
        // numbers.
        "2.6.8"
    }

    fn image_template(&self) -> &'static str {
        "denoland/deno:debian-{version}"
    }

    fn docker_hub(&self) -> (&'static str, &'static str) {
        ("denoland/deno", "debian-{version}")
    }

    fn registry(&self) -> Registry {
        Registry::Npm
    }

    fn files(&self) -> Vec<(&'static str, Cow<'static, [u8]>)> {
        files(RUNNER_OF_DENO)
    }

    fn needs(&self) -> Needs {
        NEEDS_OF_V8
    }

    fn told_heap(&self, heap_mb: u32) -> Vec<Told> {
        vec![Told::Option { variable: "DENO_V8_FLAGS", option: HEAP_OPTION, value: heap_mb.to_string() }]
    }

    fn launch(&self, folder: &Path) -> crate::Launch {
        self.launch_with(folder, &How::default())
    }

    fn launch_with(&self, folder: &Path, how: &How<'_>) -> crate::Launch {
        let mut args = vec!["run".to_owned()];
        // What the account says of its code, over everything : its sandbox is around it.
        let allowed = how.permissions.map_or_else(Permissions::of_code, |said| said.or(&Permissions::of_code()));
        let mut needs = how.needs.clone();
        needs.read.push(folder.display().to_string());
        needs.env.extend(["AM_*", "NODE_PATH", "TMPDIR", "TMP", "TEMP"].map(str::to_owned));
        // The addon of its agent.
        needs.ffi.push(folder.join(crate::agent::CoreKind::Napi.file()).display().to_string());
        args.extend(allowed.options(&needs));
        // Deno downloads what code imports from npm, JSR or an address : only what was installed is there.
        args.extend(["--node-modules-dir=manual", "--cached-only"].map(str::to_owned));
        args.push(folder.join(RUNNER_OF_DENO).display().to_string());
        let mut env = vec![("AM_RUNNER_ASSETS".to_owned(), folder.display().to_string())];
        env.extend(DENO_QUIET.map(|(name, value)| (name.to_owned(), value.to_owned())));
        crate::Launch { program: "deno".to_owned(), args, env }
    }

    fn has_permissions(&self) -> bool {
        true
    }

    fn install(&self, packages: &[Package]) -> Vec<String> {
        // Deno installs what a `package.json` asks for into `node_modules`, where `require` finds it.
        let Some(manifest) = Self::manifest(packages) else { return Vec::new() };
        vec![format!(
            "RUN printf '%s' {} > package.json && deno install --quiet --node-modules-dir=manual",
            quoted(&manifest)
        )]
    }

    fn install_natively(&self, packages: &[Package], _folder: &Path, _tools: &Path) -> crate::NativeInstall {
        let Some(manifest) = Self::manifest(packages) else { return crate::NativeInstall::default() };
        let mut step = crate::NativeStep::run("deno", ["install", "--quiet", "--node-modules-dir=manual"]);
        for (name, value) in DENO_QUIET {
            step = step.with_env(name, value);
        }
        crate::NativeInstall {
            folders: Vec::new(),
            files: vec![("package.json".to_owned(), manifest)],
            steps: vec![step],
        }
    }

    fn refuse_package(&self, package: &Package) -> Option<String> {
        refuse_npm(package)
    }

    fn core(&self) -> Option<crate::agent::CoreKind> {
        // The three runtimes load the same addon : all of them speak Node-API.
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
        assert_eq!(
            Deno.install(&asked),
            [
                r#"RUN printf '%s' '{"dependencies":{"lodash":"4.17.21","@types/node":"latest","left-pad":"^1.3.0"}}' > package.json && deno install --quiet --node-modules-dir=manual"#
            ]
        );
        // Without packages nothing is installed.
        assert!(Node.install(&[]).is_empty());
        assert!(Bun.install(&[]).is_empty());
        assert!(Deno.install(&[]).is_empty());
        assert!(Deno.install_natively(&[], Path::new("/f"), Path::new("/t")).is_empty());
        let natively = Deno.install_natively(&asked, Path::new("/f"), Path::new("/t"));
        assert_eq!(natively.files.len(), 1);
        assert_eq!((natively.steps[0].program.as_str(), natively.steps[0].args[0].as_str()), ("deno", "install"));
    }

    #[test]
    fn a_package_of_jsr_is_for_deno_alone() {
        let asked = packages(&[("jsr:@std/encoding", "^1.0.0"), ("lodash", "4"), ("jsr:@std/async", "")]);
        for package in &asked {
            for refused in [Node.refuse_package(package), Bun.refuse_package(package), Deno.refuse_package(package)] {
                assert_eq!(refused, None, "{package:?}");
            }
        }
        assert_eq!(
            Deno::manifest(&asked).as_deref(),
            Some(r#"{"dependencies":{"@std/encoding":"jsr:^1.0.0","lodash":"4","@std/async":"jsr:*"}}"#)
        );
        assert_eq!(Node.install(&asked), ["RUN npm install --no-audit --no-fund --loglevel=error 'lodash@4'"]);
        assert_eq!(Bun.install(&asked), ["RUN bun add --no-progress 'lodash@4'"]);
        assert_eq!(npm_plain(&asked), ["lodash@4"]);
        for none in ["jsr:std", "jsr:@std", "jsr:@Std/x", "jsr:@std/x y", "jsr:@std/-x", "jsr:"] {
            let said = Deno.refuse_package(&Package::new(none, "1")).unwrap_or_else(|| panic!("{none} is taken"));
            assert!(said.contains("is no name of a package of JSR"), "{said}");
        }
    }

    #[test]
    fn what_is_no_package_of_npm_is_refused_in_words_and_never_reaches_a_shell() {
        let bad = packages(&[("x; rm -rf /", "1"), ("left-pad", "1.0.0' && echo"), (".hidden", ""), ("@scope", "1")]);
        for package in &bad {
            assert!(Node.refuse_package(package).is_some(), "{package:?}");
        }
        assert!(Node.install(&bad).is_empty());
        assert!(Bun.install(&bad).is_empty());
        assert!(Deno.install(&bad).is_empty());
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
        // The same runner, under the name each runtime reads as CommonJS.
        assert!(Node.files() == Bun.files());
        assert_eq!((Node.files()[0].0, Deno.files()[0].0), ("runner.js", "runner.cjs"));
        assert!(Node.files()[0].1 == Deno.files()[0].1 && Node.files()[1..] == Deno.files()[1..]);
        assert_eq!(Node.image("22"), "node:22-slim");
        assert_eq!(Bun.image(""), "oven/bun:1-slim");
        assert_eq!(Deno.image(""), "denoland/deno:debian-2.9.9");
        // Deno may do everything in its sandbox, and downloads nothing by itself.
        let deno = Deno.launch(folder);
        assert_eq!(deno.program, "deno");
        assert_eq!(
            deno.args,
            [
                "run",
                "--allow-all",
                "--no-prompt",
                "--node-modules-dir=manual",
                "--cached-only",
                "/opt/am/runners/x/runner.cjs"
            ]
        );
    }

    #[test]
    fn deno_is_told_what_its_account_allows() {
        use crate::permissions::{Allowed, Kind};

        let folder = Path::new("/opt/am/runners/deno");
        let mut said = Permissions::default();
        said.set(Kind::Net, Allowed::Only(vec!["api.stripe.com".to_owned()]));
        said.set(Kind::Run, Allowed::Nothing);
        said.set(Kind::Ffi, Allowed::Nothing);
        said.set(Kind::Read, Allowed::Nothing);
        said.set(Kind::Env, Allowed::Nothing);
        let mut how = How { permissions: Some(&said), ..How::default() };
        how.needs.read.push("/opt/am/work".to_owned());
        let args = Deno.launch_with(folder, &how).args;
        let has = |option: &str| args.iter().any(|arg| arg == option);
        assert!(has("--allow-net=api.stripe.com") && has("--no-prompt") && !has("--allow-all"), "{args:?}");
        // What the runner needs stays : its own files, the addon of its agent, its own variables.
        assert!(has("--allow-read=/opt/am/runners/deno,/opt/am/work"), "{args:?}");
        assert!(has("--allow-ffi=/opt/am/runners/deno/agent.node"), "{args:?}");
        assert!(has("--allow-env=AM_*,NODE_PATH,TEMP,TMP,TMPDIR") && has("--ignore-env"), "{args:?}");
        assert!(has("--allow-write") && !args.iter().any(|arg| arg.starts_with("--allow-run")), "{args:?}");
        assert_eq!(args.last().map(String::as_str), Some("/opt/am/runners/deno/runner.cjs"));
        // The other runtimes do not ask.
        assert_eq!(Node.launch_with(folder, &how), Node.launch(folder));
        assert_eq!(Bun.launch_with(folder, &how), Bun.launch(folder));
    }
}
