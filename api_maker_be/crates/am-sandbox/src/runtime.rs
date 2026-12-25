//! What the code of the accounts runs on : a family of languages, and the runtimes which run each of them.
//!
//! Code is written in a language (`typescript`, `javascript`). Each language belongs to a [`Family`], and a family
//! has one runtime or several : TypeScript and JavaScript run on Node.js, Bun or Deno. A [`Runtime`] is what a runner needs :
//! its files, how it starts, the image of Docker it runs in for a version, how packages of its registry are installed there. An account says which runtime and version each
//! family of its code uses ([`crate::Environment`]).
//!
//! # A new runtime
//!
//! A runner (a program in that language which speaks the frames of the crate), a [`Runtime`] for it, and one line
//! in [`Runtimes::built_in`]. Nothing else in the backend names a runtime.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use am_agent::Launch;

/// A family of languages : the code of its languages runs on the same runtimes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Family {
    /// TypeScript (compiled to JavaScript when it is saved) and JavaScript.
    JavaScript,
}

impl Family {
    /// Every family, in the order the admin panel lists them.
    pub const ALL: [Self; 1] = [Self::JavaScript];

    /// The name the family is stored under (`javascript`).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::JavaScript => "javascript",
        }
    }

    /// What a person calls it.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::JavaScript => "JavaScript / TypeScript",
        }
    }

    /// The language code of the family is saved as (`codeLanguage`), and the language of the code editors for it.
    /// TypeScript for the family of JavaScript : JavaScript is written as TypeScript.
    #[must_use]
    pub fn language(self) -> (&'static str, &'static str) {
        match self {
            Self::JavaScript => ("typescript", "typescript"),
        }
    }

    /// The extension of the files the code of the family is kept in (in git, on the disk of the local client) :
    /// `.ts` (JavaScript is written as TypeScript).
    #[must_use]
    pub fn extension(self) -> &'static str {
        match self {
            Self::JavaScript => ".ts",
        }
    }

    /// The family whose code is kept in files of an extension (`.ts`, with its dot), `None` for any other.
    #[must_use]
    pub fn of_extension(extension: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|family| family.extension() == extension)
    }

    /// The extension of the file of code written in a language (`codeLanguage`) : `.ts` when no language is named, and
    /// for a language API Maker does not run.
    #[must_use]
    pub fn extension_of_language(language: Option<&str>) -> &'static str {
        Self::of_language(language).unwrap_or(Self::JavaScript).extension()
    }

    /// The code a new piece of code of the family starts as : `main` with `g`, and what `g` has. `None` for the family
    /// of JavaScript : every kind of code of TypeScript has a default of its own.
    #[must_use]
    pub fn template(self) -> Option<&'static str> {
        match self {
            Self::JavaScript => None,
        }
    }

    /// The family of a stored name.
    #[must_use]
    pub fn of_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|family| family.name() == name)
    }

    /// The family of code written in a language (the `codeLanguage` of a piece of code) : TypeScript when none is
    /// named. `None` for a language API Maker does not run.
    #[must_use]
    pub fn of_language(language: Option<&str>) -> Option<Self> {
        let language = language.map(str::trim).filter(|language| !language.is_empty()).unwrap_or("typescript");
        match language.to_ascii_lowercase().as_str() {
            "typescript" | "ts" | "javascript" | "js" => Some(Self::JavaScript),
            _ => None,
        }
    }

    /// The runtime of the family when the account names none.
    #[must_use]
    pub fn default_runtime(self) -> &'static str {
        match self {
            Self::JavaScript => "node",
        }
    }
}

/// Where the packages of a runtime are published.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Registry {
    /// npm (`lodash`, `@types/node`).
    Npm,
}

impl Registry {
    /// The name the admin panel knows it by.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Npm => "npm",
        }
    }

    /// What a person calls it (`npm`).
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Npm => "npm",
        }
    }
}

/// A package the code of an account can use : a library of the registry of its runtime, by its name and its version.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Package {
    /// Its name in the registry.
    pub name: String,
    /// The version, as the tool of the registry takes it. Whatever is current when empty.
    pub version: String,
}

impl Package {
    /// A package.
    #[must_use]
    pub fn new(name: &str, version: &str) -> Self {
        Self { name: name.trim().to_owned(), version: version.trim().to_owned() }
    }
}

/// The numbers a version starts with : `[3, 12, 4]` of `3.12.4`, `[22]` of `22-bookworm`, none of `lts`.
#[must_use]
pub(crate) fn numbers_of(version: &str) -> Vec<u64> {
    // Up to what is neither a digit nor a dot : `3.15.0` of `3.15.0rc3`.
    let numbers =
        version.trim().split(|letter: char| !letter.is_ascii_digit() && letter != '.').next().unwrap_or_default();
    numbers.split('.').map_while(|part| part.parse::<u64>().ok()).collect()
}

/// Whether a version is older than `oldest`, by their numbers. A version which says less than `oldest` does (`3`
/// for `3.12`) is the newest of what it names, and one which starts with no number can not be told : neither is older.
#[must_use]
pub(crate) fn is_older(version: &str, oldest: &str) -> bool {
    let (version, oldest) = (numbers_of(version), numbers_of(oldest));
    version.iter().zip(&oldest).find(|(number, least)| number != least).is_some_and(|(number, least)| number < least)
}

/// What is said of a version of a runtime (`label`) which is older than the oldest one API Maker runs it in. `None`
/// for a version which is not ([`is_older`]).
#[must_use]
pub(crate) fn refuse_older(label: &str, version: &str, oldest: &str) -> Option<String> {
    is_older(version, oldest)
        .then(|| format!("{label} {version} is too old : {label} {oldest} and later are supported."))
}

/// A text as one word of a shell, whatever it holds : between single quotes.
#[must_use]
pub fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// A program run on the machine of the backend to install packages there ([`Runtime::install_natively`]), in the
/// folder of the packages : its arguments are words of their own, no shell reads them. It is not run when the file
/// `unless` names is there : what it makes is there already (a tool of the registry, kept for every folder).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeStep {
    /// The program.
    pub program: String,
    /// Its arguments.
    pub args: Vec<String>,
    /// Variables of its environment.
    pub env: Vec<(String, String)>,
    /// A file whose presence means the step has nothing to do.
    pub unless: Option<PathBuf>,
}

impl NativeStep {
    /// A program with its arguments.
    #[must_use]
    pub fn run<I, A>(program: impl Into<String>, args: I) -> Self
    where
        I: IntoIterator<Item = A>,
        A: Into<String>,
    {
        Self {
            program: program.into(),
            args: args.into_iter().map(Into::into).collect(),
            env: Vec::new(),
            unless: None,
        }
    }

    /// With a variable of its environment.
    #[must_use]
    pub fn with_env(mut self, name: &str, value: &str) -> Self {
        self.env.push((name.to_owned(), value.to_owned()));
        self
    }

    /// Not run when this file is there.
    #[must_use]
    pub fn unless(mut self, file: PathBuf) -> Self {
        self.unless = Some(file);
        self
    }
}

/// What installs packages for a runner of the machine of the backend (`runOnNativeProcess`) in the folder it works in
/// ([`Runtime::install_natively`]) : the folders made first, the files written in the folder of the packages (paths
/// below it), then the programs run there, one after the other.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NativeInstall {
    /// Folders made before anything else (the ones of the tools of the registry).
    pub folders: Vec<PathBuf>,
    /// Files written in the folder of the packages : their path below it, and what they hold.
    pub files: Vec<(String, String)>,
    /// The programs run in the folder, in their order.
    pub steps: Vec<NativeStep>,
}

impl NativeInstall {
    /// Whether it installs nothing : no packages.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.steps.is_empty()
    }
}

/// The program of a tool which is a script on Windows (`npm.cmd`), as it is named everywhere else (`npm`).
#[must_use]
pub(crate) fn script(name: &str, windows: &str) -> String {
    if cfg!(windows) { format!("{name}.{windows}") } else { name.to_owned() }
}

/// How a runner is launched, besides what is the same for every runner of its runtime ([`Runtime::launch_with`]).
#[derive(Debug, Clone, Default)]
pub struct How<'a> {
    /// What its code may do, for a runtime which asks ([`Runtime::has_permissions`]) : what the account says of it, over
    /// what code may do there. `None` : everything.
    pub permissions: Option<&'a crate::permissions::Permissions>,
    /// Where its files are, besides the ones of its own folder : what the permissions leave to the runner.
    pub needs: crate::permissions::Needs,
}

/// A runtime : how its runner is put on a machine, and how it is started there.
///
/// The runner is a program which speaks the frames of this crate (see the crate documentation). Its files are part of
/// the backend : they are written where a runner is needed, on this machine or into the image of the sandboxes.
pub trait Runtime: std::fmt::Debug + Send + Sync + 'static {
    /// The name of the runtime (`node`) : the folder of its runner, what a connection to a sandbox asks for.
    fn name(&self) -> &'static str;

    /// The family of languages it runs.
    fn family(&self) -> Family;

    /// What a person calls it (`Node.js`).
    fn label(&self) -> &'static str;

    /// The version of the image when the account names none.
    fn default_version(&self) -> &'static str;

    /// Versions the admin panel offers when it can not ask Docker Hub, newest first.
    fn suggested_versions(&self) -> &'static [&'static str];

    /// The oldest version API Maker runs the runtime in (`20` of Node.js, `1.0` of Bun) : the first one released
    /// after January 2023, or the first one its runner runs on when that one is newer. An older version is neither
    /// offered nor taken ([`Runtime::refuse_version`]). It is a version its image has a tag for : the tests of the
    /// languages run on it.
    fn oldest_version(&self) -> &'static str;

    /// The image of Docker for a version : `{version}` in it is the version (`node:{version}-slim`).
    fn image_template(&self) -> &'static str;

    /// The repository of the official image on Docker Hub (`library/node`) or in the registry of Microsoft
    /// (`mcr.microsoft.com/dotnet/sdk`), and the pattern of the tags which are versions of it (`{version}-slim`) : the
    /// admin panel lists the versions from there.
    fn docker_hub(&self) -> (&'static str, &'static str);

    /// Where its packages are published.
    fn registry(&self) -> Registry;

    /// The files of the runner : their paths below the folder of the runtime, and what they hold.
    fn files(&self) -> Vec<(&'static str, Cow<'static, [u8]>)>;

    /// The command which starts the runner whose files are in `folder`.
    fn launch(&self, folder: &Path) -> Launch;

    /// [`Runtime::launch`] for a runner whose account says what its code may do. The same command for a runtime which
    /// does not ask.
    fn launch_with(&self, folder: &Path, how: &How<'_>) -> Launch {
        let _ = how;
        self.launch(folder)
    }

    /// Whether the runtime asks before its code reaches out of itself (Deno) : what an account allows is an option of
    /// its program ([`crate::permissions`]).
    fn has_permissions(&self) -> bool {
        false
    }

    /// The memory its runner needs in a sandbox which may take only so much ([`crate::resources`]) : the one of a small
    /// interpreter, unless the runtime says another.
    fn needs(&self) -> crate::resources::Needs {
        crate::resources::Needs { sandbox: 128, runner: 96, beside: 64, each: 256 }
    }

    /// How the runtime is told how much memory the code of one runner may keep (`heap_mb`), when it reads that from
    /// variables of its own. A runner which hands it on itself reads [`crate::resources::HEAP_VARIABLE`]. Nothing for a
    /// runtime which can not be told : the launcher of the sandbox watches what its runners take.
    fn told_heap(&self, heap_mb: u32) -> Vec<crate::resources::Told> {
        let _ = heap_mb;
        Vec::new()
    }

    /// Lines of a Dockerfile run right after the base image, before the packages : the tools its packages need.
    fn setup(&self) -> Vec<String> {
        Vec::new()
    }

    /// Lines of a Dockerfile which install packages where the code finds them : they run in the folder the runners
    /// work in. Nothing for no packages.
    fn install(&self, packages: &[Package]) -> Vec<String>;

    /// What installs packages of the registry of this runtime for a runner of the machine of the backend
    /// (`runOnNativeProcess`) in the folder it works in (`folder`) : the runner finds them there, as the runner of a
    /// sandbox finds the ones of its image ([`Runtime::install`] : the same tool, the same versions). `tools` : a
    /// folder for the tools of the registry, kept for every folder of packages. Nothing for no packages.
    fn install_natively(&self, packages: &[Package], folder: &Path, tools: &Path) -> NativeInstall {
        let _ = (packages, folder, tools);
        NativeInstall::default()
    }

    /// Lines of a Dockerfile run once the files of the runner are in `folder` of the image : what the runner needs
    /// before it can start (a runner of a compiled language is compiled there).
    fn prepare(&self, folder: &str) -> Vec<String> {
        let _ = folder;
        Vec::new()
    }

    /// Why a package can not be one of this registry, in the words of a person. `None` for a package which can be.
    fn refuse_package(&self, package: &Package) -> Option<String>;

    /// Whether a text can be a version of the image (a tag of Docker : letters, digits, `.`, `-`, `_`).
    fn is_version(&self, version: &str) -> bool {
        !version.is_empty()
            && version.len() <= 64
            && version.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
    }

    /// Why a text can not be the version of an environment, in the words of a person : it is no tag of an image
    /// ([`Runtime::is_version`]), or it is older than the oldest version API Maker runs the runtime in
    /// ([`Runtime::oldest_version`]). `None` for a version which can be. A tag which starts with no number (`lts`)
    /// names no version which could be too old.
    fn refuse_version(&self, version: &str) -> Option<String> {
        if !self.is_version(version) {
            return Some(format!(
                "'{version}' is no version of {} : letters, digits, '.', '-' and '_', as the tags of its image (for example '{}').",
                self.label(),
                self.default_version()
            ));
        }
        refuse_older(self.label(), version, self.oldest_version())
    }

    /// The image for a version : the default version when it is empty.
    fn image(&self, version: &str) -> String {
        let version = if version.trim().is_empty() { self.default_version() } else { version.trim() };
        self.image_template().replace("{version}", version)
    }

    /// The program this machine needs to run the runner outside a sandbox (`runOnNativeProcess`).
    fn native_program(&self) -> String {
        self.launch(Path::new("")).program
    }

    /// The library the core of API Maker is for the runner of this runtime : the image of its sandboxes gets it next
    /// to the runner, which loads it and has an agent then. `None` for a runner which can not have one.
    fn core(&self) -> Option<crate::agent::CoreKind> {
        None
    }

    /// Lines of a Dockerfile an image which gets the core needs, run right after the base image, with the tools of
    /// the packages ([`Runtime::setup`]) : what the runner loads its core with, when the image of the runtime does
    /// not have it. A line which fails fails the build : an image is not built without what its runner needs.
    fn core_setup(&self) -> Vec<String> {
        Vec::new()
    }
}

/// The runtimes of a process, by their names.
#[derive(Debug, Clone)]
pub struct Runtimes {
    by_name: HashMap<&'static str, Arc<dyn Runtime>>,
    /// In the order they were given.
    all: Vec<Arc<dyn Runtime>>,
}

impl Runtimes {
    /// The runtimes API Maker is delivered with.
    #[must_use]
    pub fn built_in() -> Self {
        Self::of([
            Arc::new(crate::javascript::Node) as Arc<dyn Runtime>,
            Arc::new(crate::javascript::Bun),
            Arc::new(crate::javascript::Deno),
        ])
    }

    /// These runtimes.
    #[must_use]
    pub fn of(runtimes: impl IntoIterator<Item = Arc<dyn Runtime>>) -> Self {
        let all: Vec<Arc<dyn Runtime>> = runtimes.into_iter().collect();
        let by_name = all.iter().map(|runtime| (runtime.name(), Arc::clone(runtime))).collect();
        Self { by_name, all }
    }

    /// The runtime of a name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Arc<dyn Runtime>> {
        self.by_name.get(name)
    }

    /// The runtime of a family when the account names none : its default one, else its first one.
    #[must_use]
    pub fn default_of(&self, family: Family) -> Option<&Arc<dyn Runtime>> {
        self.get(family.default_runtime()).or_else(|| self.all.iter().find(|runtime| runtime.family() == family))
    }

    /// The runtime an account names for a family, when it is one of that family : else the default one.
    #[must_use]
    pub fn of_family(&self, family: Family, named: Option<&str>) -> Option<&Arc<dyn Runtime>> {
        named
            .filter(|named| !named.is_empty())
            .and_then(|named| self.get(named))
            .filter(|runtime| runtime.family() == family)
            .or_else(|| self.default_of(family))
    }

    /// Every runtime.
    #[must_use]
    pub fn all(&self) -> &[Arc<dyn Runtime>] {
        &self.all
    }

    /// Writes the files of the runners below `home`, each runtime in a folder of its name, with the file which says
    /// how its runner starts.
    ///
    /// # Errors
    ///
    /// When a folder or a file can not be written.
    pub fn install(&self, home: &Path) -> std::io::Result<()> {
        for runtime in &self.all {
            install_one(home, runtime.as_ref())?;
        }
        Ok(())
    }
}

/// Writes the files of one runner below `home` (see [`Runtimes::install`]).
///
/// # Errors
///
/// When a folder or a file can not be written.
pub fn install_one(home: &Path, runtime: &dyn Runtime) -> std::io::Result<()> {
    let folder = folder_of(home, runtime);
    let files =
        runtime.files().into_iter().chain(std::iter::once((am_agent::LAUNCH_FILE, Cow::Owned(launch_file(runtime)))));
    for (path, content) in files {
        let file = folder.join(path);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // A file which is there with the same content is left alone : a runner may be reading it.
        if std::fs::read(&file).is_ok_and(|existing| existing == content) {
            continue;
        }
        std::fs::write(&file, content)?;
    }
    Ok(())
}

/// The folder of the files of a runtime below `home`.
#[must_use]
pub fn folder_of(home: &Path, runtime: &dyn Runtime) -> PathBuf {
    home.join(runtime.name())
}

/// What a launch file names the folder of its runtime by : the agent which reads the file puts its own folder there.
const DIR: &str = "{dir}";
/// What a launch file names the folder the runners work in by.
const WORK: &str = "{work}";

/// The text of the file which tells the agent of a sandbox how the runner of a runtime starts : its command, with
/// `{dir}` where the folder of the runtime goes.
///
/// The agent which reads it is the one of a container, a program of Linux, whatever the system of the server which
/// wrote it : what the file names below `{dir}` is written with `/` ([`in_containers`]). A server on Windows wrote
/// `{dir}\runner.js` (what `Path::join` puts between two parts there), which is no file in a container : the runner of
/// every sandbox it started ended at once, before it said what it is.
#[must_use]
pub fn launch_file(runtime: &dyn Runtime) -> Vec<u8> {
    launch_file_with(runtime, &How::default())
}

/// [`launch_file`] of a runner which is launched so ([`Runtime::launch_with`]). What the runner needs of the files of
/// its container is added here : its own folder, the folder it works in, and the one of temporary files.
#[must_use]
pub fn launch_file_with(runtime: &dyn Runtime, how: &How<'_>) -> Vec<u8> {
    let mut how = how.clone();
    how.needs.read.extend([DIR, WORK, "/tmp"].map(str::to_owned));
    how.needs.write.push("/tmp".to_owned());
    in_containers(runtime.launch_with(Path::new(DIR), &how)).write().into_bytes()
}

/// A launch made with `{dir}` in the place of the folder of its runtime, as a container reads it : what it names below
/// that folder is written with `/`, the separator of the paths of Linux (Windows takes it too, for the agent of a sandbox
/// of this machine, [`crate::LocalHost`], which reads the same file). A text which names nothing below `{dir}` stays as
/// it is.
fn in_containers(launch: Launch) -> Launch {
    fn slashed(text: String) -> String {
        if text.contains(DIR) { text.replace('\\', "/") } else { text }
    }
    Launch {
        program: slashed(launch.program),
        args: launch.args.into_iter().map(slashed).collect(),
        env: launch.env.into_iter().map(|(name, value)| (name, slashed(value))).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_finds_its_family_by_the_name_of_its_language() {
        let family = |language: Option<&str>| Family::of_language(language);
        assert_eq!(family(None), Some(Family::JavaScript));
        assert_eq!(family(Some("")), Some(Family::JavaScript));
        assert_eq!(family(Some("TypeScript")), Some(Family::JavaScript));
        assert_eq!(family(Some("javascript")), Some(Family::JavaScript));
        // Code of other languages does not run here : it has no family.
        for other in ["python", "php", "csharp", "C#", "go", "rust", "java", "Kotlin", "kt"] {
            assert_eq!(family(Some(other)), None, "{other}");
        }
        assert_eq!(family(Some("cobol")), None);
        for family in Family::ALL {
            assert_eq!(Family::of_name(family.name()), Some(family));
        }
    }

    #[test]
    fn code_of_every_language_is_kept_in_files_of_its_own_extension() {
        let extension = |language: Option<&str>| Family::extension_of_language(language);
        assert_eq!(extension(None), ".ts");
        assert_eq!(extension(Some("")), ".ts");
        assert_eq!(extension(Some("typescript")), ".ts");
        assert_eq!(extension(Some("javascript")), ".ts");
        // A language API Maker does not run keeps the extension of TypeScript.
        for other in ["cobol", "python", "php", "csharp", "go", "rust", "java", "kotlin"] {
            assert_eq!(extension(Some(other)), ".ts", "{other}");
        }
        for family in Family::ALL {
            assert_eq!(Family::of_extension(family.extension()), Some(family));
        }
        assert_eq!(Family::of_extension(".yaml"), None);
        assert_eq!(Family::of_extension(".py"), None);
        assert_eq!(Family::of_extension("ts"), None, "the dot is part of the extension");
    }

    #[test]
    fn every_family_has_its_runtimes_and_a_default_one() {
        let runtimes = Runtimes::built_in();
        for family in Family::ALL {
            let default = runtimes.default_of(family).expect("a runtime of every family");
            assert_eq!(default.family(), family);
            assert_eq!(default.name(), family.default_runtime());
        }
        let names: Vec<&str> = runtimes.all().iter().map(|runtime| runtime.name()).collect();
        assert_eq!(names, ["node", "bun", "deno"]);
        // JavaScript has several runtimes : Node.js, Bun and Deno.
        let javascript: Vec<&str> = runtimes
            .all()
            .iter()
            .filter(|runtime| runtime.family() == Family::JavaScript)
            .map(|runtime| runtime.name())
            .collect();
        assert_eq!(javascript, ["node", "bun", "deno"]);
        // Deno is the one runtime which asks before its code reaches out of itself.
        let asks: Vec<&str> =
            runtimes.all().iter().filter(|runtime| runtime.has_permissions()).map(|runtime| runtime.name()).collect();
        assert_eq!(asks, ["deno"]);
        // The runtime an account names for a family, when it is one of that family.
        let of = |family, named| runtimes.of_family(family, named).map(|runtime| runtime.name());
        assert_eq!(of(Family::JavaScript, Some("bun")), Some("bun"));
        assert_eq!(of(Family::JavaScript, None), Some("node"));
        assert_eq!(of(Family::JavaScript, Some("deno")), Some("deno"));
        // A runtime API Maker does not run is none : the default one of the family.
        assert!(runtimes.get("tinygo").is_none());
        assert_eq!(of(Family::JavaScript, Some("tinygo")), Some("node"));
        assert_eq!(of(Family::JavaScript, Some("python")), Some("node"));
        for other in ["python", "php", "dotnet", "go", "rust", "java", "kotlin"] {
            assert!(runtimes.get(other).is_none(), "{other}");
        }
    }

    #[test]
    fn every_runtime_names_an_image_for_any_version_and_its_default_one() {
        for runtime in Runtimes::built_in().all() {
            let default = runtime.image("");
            assert!(default.contains(runtime.default_version()), "{default}");
            assert_eq!(runtime.image(runtime.default_version()), default);
            assert!(runtime.image("1.2.3").contains("1.2.3"), "{}", runtime.name());
            assert!(runtime.is_version(runtime.default_version()));
            assert_eq!(runtime.refuse_version(runtime.default_version()), None, "{}", runtime.name());
            assert_eq!(runtime.refuse_version(runtime.oldest_version()), None, "{}", runtime.name());
            for suggested in runtime.suggested_versions() {
                assert!(runtime.is_version(suggested), "{} {suggested}", runtime.name());
                assert_eq!(runtime.refuse_version(suggested), None, "{} {suggested}", runtime.name());
            }
            assert!(!runtime.is_version("1; rm -rf /"));
            assert!(!runtime.is_version(""));
            assert!(!runtime.files().is_empty());
        }
    }

    #[test]
    fn a_version_older_than_the_oldest_one_of_its_runtime_is_refused() {
        assert_eq!(numbers_of("3.12.4"), [3, 12, 4]);
        assert_eq!(numbers_of(" 22-bookworm"), [22]);
        assert_eq!(numbers_of("3.15.0rc3"), [3, 15, 0]);
        assert_eq!(numbers_of("3.15-rc"), [3, 15]);
        assert_eq!(numbers_of("1..2"), [1]);
        assert!(numbers_of("lts").is_empty() && numbers_of("").is_empty() && numbers_of(".5").is_empty());
        // By their numbers : a version which says less than the oldest one names the newest of its line.
        assert!(
            is_older("3.11", "3.12") && is_older("3.11.9", "3.12") && is_older("2", "3.12") && is_older("3.9", "3.12")
        );
        assert!(
            !is_older("3.12", "3.12")
                && !is_older("3.12.0", "3.12")
                && !is_older("3", "3.12")
                && !is_older("3.13", "3.12")
                && !is_older("4", "3.12")
        );
        assert!(!is_older("lts", "20") && !is_older("", "20"));
        // The oldest version of every runtime : the first one released after January 2023, or the first one its
        // runner runs on.
        let runtimes = Runtimes::built_in();
        let oldest: Vec<(&str, &str)> =
            runtimes.all().iter().map(|runtime| (runtime.name(), runtime.oldest_version())).collect();
        assert_eq!(oldest, [("node", "20"), ("bun", "1.0"), ("deno", "2.6.8")]);
        let refused =
            |name: &str, version: &str| runtimes.get(name).and_then(|runtime| runtime.refuse_version(version));
        for (name, old) in [("node", "18"), ("node", "19.9.0"), ("bun", "0.8.1"), ("deno", "1.46.3"), ("deno", "2.6.7")]
        {
            let said = refused(name, old).unwrap_or_else(|| panic!("{name} {old} is taken"));
            assert!(said.contains(" and later are supported.") && said.contains(old), "{said}");
        }
        assert_eq!(
            refused("node", "18").as_deref(),
            Some("Node.js 18 is too old : Node.js 20 and later are supported.")
        );
        for (name, taken) in [
            ("node", "20"),
            ("node", "26.11.1"),
            ("node", "lts"),
            ("node", "22-bookworm"),
            ("bun", "1"),
            ("bun", "1.0.36"),
            ("deno", "2.6.8"),
            ("deno", "2.10.0"),
        ] {
            assert_eq!(refused(name, taken), None, "{name} {taken}");
        }
        // What is no tag is no version, whatever its numbers.
        assert!(refused("node", "22; rm -rf /").unwrap_or_default().contains("is no version of Node.js"));
    }

    #[test]
    fn a_text_is_one_word_of_a_shell_whatever_it_holds() {
        assert_eq!(quoted("lodash"), "'lodash'");
        assert_eq!(quoted("it's"), r"'it'\''s'");
        assert_eq!(quoted("$(rm -rf /)"), "'$(rm -rf /)'");
    }

    #[test]
    fn the_files_of_every_runner_are_written_below_the_folder_of_its_runtime() {
        let home = std::env::temp_dir().join(format!("am-sandbox-runtimes-{}", uuid::Uuid::new_v4()));
        let runtimes = Runtimes::built_in();
        runtimes.install(&home).expect("installed");
        assert!(home.join("node/runner.js").is_file());
        assert!(home.join("bun/runner.js").is_file());
        assert!(home.join("deno/runner.cjs").is_file());
        // The agent of a sandbox reads how a runner starts from the file `launch` of its folder.
        let launch = std::fs::read_to_string(home.join("node/launch")).expect("the launch file");
        assert!(launch.starts_with("program node\narg {dir}/runner.js\n"), "{launch}");
        let read = Launch::parse(&launch, &home.join("node").display().to_string(), "").expect("readable");
        let node = runtimes.get("node").expect("node");
        let launched = node.launch(&home.join("node"));
        assert_eq!((&read.program, &read.env), (&launched.program, &launched.env));
        // The same files : on Windows the file says `<folder>/runner.js`, which is `<folder>\runner.js` there.
        let paths = |args: &[String]| args.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(paths(&read.args), paths(&launched.args));
        // Once more : nothing breaks, the files are as they were.
        runtimes.install(&home).expect("installed again");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_launch_made_on_windows_names_what_is_below_its_folder_as_a_container_does() {
        // What the runtimes make on Windows : `Path::join` puts a `\` between `{dir}` and what is below it.
        let made = Launch {
            program: "sh".to_owned(),
            args: vec![
                r"{dir}\start.sh".to_owned(),
                r"{dir}\amrunner\src".to_owned(),
                "-B".to_owned(),
                r"C:\as\it\is".to_owned(),
            ],
            env: vec![
                ("AM_RUNNER_ASSETS".to_owned(), "{dir}".to_owned()),
                ("BELOW".to_owned(), r"{dir}\assets".to_owned()),
            ],
        };
        let written = in_containers(made);
        assert_eq!(
            written.args,
            ["{dir}/start.sh", "{dir}/amrunner/src", "-B", r"C:\as\it\is"],
            "only what is below {{dir}}"
        );
        assert_eq!(written.env[1], ("BELOW".to_owned(), "{dir}/assets".to_owned()));
        // As the agent of a container reads it : paths of Linux, the files of the folder of the runner.
        let read = Launch::parse(&written.write(), "/opt/am/runners/go", "/opt/am/work").expect("readable");
        assert_eq!(read.args[..2], ["/opt/am/runners/go/start.sh", "/opt/am/runners/go/amrunner/src"]);
        assert_eq!(read.env[1].1, "/opt/am/runners/go/assets");
    }

    #[test]
    fn the_launch_file_of_every_runtime_names_files_of_its_image_as_a_container_names_them() {
        // The file goes into the image of the sandboxes, where an agent of Linux reads it : whatever the system of the
        // server which wrote it (Windows, where `{dir}\runner.js` was written, which no container has), the runner of
        // each runtime starts with a file of its folder in the container.
        for runtime in Runtimes::built_in().all() {
            let name = runtime.name();
            let text = String::from_utf8(launch_file(runtime.as_ref())).expect("a text");
            assert!(!text.contains('\\'), "{name} : {text}");
            let dir = format!("/opt/am/runners/{name}");
            let read = Launch::parse(&text, &dir, "/opt/am/work").expect("readable");
            let files: Vec<&str> = runtime.files().into_iter().map(|(path, _)| path).collect();
            let below: Vec<&str> = read.args.iter().filter_map(|arg| arg.strip_prefix(&format!("{dir}/"))).collect();
            assert!(!below.is_empty(), "{name} starts no file of its folder : {text}");
            for file in below {
                assert!(files.contains(&file), "{name} : {file} is no file of its runner ({files:?})");
            }
        }
    }
}
