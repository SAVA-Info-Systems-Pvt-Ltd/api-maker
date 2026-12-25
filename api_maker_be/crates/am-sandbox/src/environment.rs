//! The environment code of an account runs in : a runtime in a version, the packages of the account, and the
//! Dockerfile the image of its sandboxes is built from.
//!
//! # The Dockerfile
//!
//! An account can write the Dockerfile of each environment itself, as one file with three markers API Maker fills
//! in ([`Environment::default_dockerfile`] is what a new one starts as) :
//!
//! | Marker | What it becomes |
//! |---|---|
//! | `{{AM_BASE_IMAGE}}` | The image of the runtime in the version of the environment (`node:24-slim`). |
//! | `{{AM_PACKAGES}}` | The tools of the registry of the runtime, the folder the runners work in, and the packages of the account installed there. |
//! | `{{AM_RUNNER}}` | The agent of the sandbox and the runner of the runtime, and what starts them. |
//!
//! Whatever else the file holds is the account's : system packages, files, variables. A file without
//! `{{AM_PACKAGES}}` gets the packages right before the runner, one without `{{AM_RUNNER}}` gets the runner at its
//! end. `ENTRYPOINT` and `CMD` are API Maker's : the container starts the agent.
//!
//! The steps are in the order that keeps rebuilds short : what the account adds before the packages is built
//! once, a change of the packages does not install the runtime again, and the runner (which changes with API
//! Maker) comes last. An image is named after what it is made of, so every account with the same environment
//! uses the same image, built once.

use std::borrow::Cow;
use std::sync::Arc;

use crate::agent::{self, CoreBytes, CoreKind, Program};
use crate::docker::Fnv;
use crate::resources::Resources;
use crate::runtime::{Package, Runtime};

/// The marker of the image of the runtime.
pub const MARK_BASE_IMAGE: &str = "{{AM_BASE_IMAGE}}";
/// The marker of the packages.
pub const MARK_PACKAGES: &str = "{{AM_PACKAGES}}";
/// The marker of the runner.
pub const MARK_RUNNER: &str = "{{AM_RUNNER}}";
/// The label of an image which names the runtime it runs code on (`node`, `bun`). Its containers carry it too :
/// the Docker tab of the admin panel shows the logo of the runtime of each sandbox by it.
pub(crate) const RUNTIME_LABEL: &str = "am.runtime";
/// The longest Dockerfile an account can write.
const MOST_DOCKERFILE: usize = 100 * 1024;

/// Where code of an account runs : one environment per runtime its code runs on, and one per separate sandbox of a
/// custom API.
#[derive(Debug, Clone)]
pub struct Environment {
    /// What runs the code.
    pub runtime: Arc<dyn Runtime>,
    /// The version of the image of the runtime : its default one when empty.
    pub version: String,
    /// The packages the account installs, in its order.
    pub packages: Vec<Package>,
    /// The Dockerfile the account wrote : the one of [`Environment::default_dockerfile`] when absent.
    pub dockerfile: Option<String>,
    /// What tells the environments of an account apart : the name of the runtime (`node`, `bun`), or the
    /// group of a separate sandbox (`group:reports`). Each has its own sandboxes.
    pub key: String,
    /// What code on a runtime which asks may do (Deno : [`Runtime::has_permissions`]), as the account says it ; what it
    /// does not say is allowed. It is in the file which says how the runner starts, so another word is another image,
    /// built in a moment : that file is in its last layer.
    pub permissions: crate::permissions::Permissions,
    /// What its sandboxes may take of their machine, as a runtime of the kind can run in it ([`Resources::within`]). Said to a
    /// sandbox as it starts : its image is the same whatever that is.
    pub resources: Resources,
    /// The sandboxes of the environment house programs of the backend ([`crate::house`]) : no runner starts in them, and
    /// their image has no core for one.
    pub house: Option<crate::house::Plan>,
}

impl PartialEq for Environment {
    fn eq(&self, other: &Self) -> bool {
        self.runtime.name() == other.runtime.name()
            && self.version == other.version
            && self.packages == other.packages
            && self.dockerfile == other.dockerfile
            && self.key == other.key
            && self.permissions == other.permissions
            && self.resources == other.resources
            && self.house == other.house
    }
}

impl Environment {
    /// The environment of a runtime in its default version, without packages, under the name of the runtime : an
    /// account which runs code on several runtimes of a family (Node.js, Bun and Deno) has sandboxes of each.
    #[must_use]
    pub fn plain(runtime: Arc<dyn Runtime>) -> Self {
        let key = runtime.name().to_owned();
        Self {
            runtime,
            version: String::new(),
            packages: Vec::new(),
            dockerfile: None,
            key,
            permissions: crate::permissions::Permissions::default(),
            resources: Resources::default(),
            house: None,
        }
    }

    /// The version of the image : the one of the environment, else the default one of its runtime.
    #[must_use]
    pub fn version(&self) -> &str {
        let version = self.version.trim();
        if version.is_empty() { self.runtime.default_version() } else { version }
    }

    /// The image of the runtime the image of the sandboxes starts from.
    #[must_use]
    pub fn base_image(&self) -> String {
        self.runtime.image(self.version())
    }

    /// The Dockerfile an environment of a runtime starts as : the three markers, with room for what the account
    /// adds.
    #[must_use]
    pub fn default_dockerfile(runtime: &dyn Runtime) -> String {
        format!(
            "# The image of the sandboxes of {label}. The {{{{AM_...}}}} markers are filled in :\n\
             #   {MARK_BASE_IMAGE} : the image of {label} in the version of the settings\n\
             #   {MARK_PACKAGES}   : your packages\n\
             #   {MARK_RUNNER}     : what runs your code (keep it, and write no ENTRYPOINT nor CMD)\n\
             FROM {MARK_BASE_IMAGE}\n\
             \n\
             # What your code needs from the system comes here. For example :\n\
             # RUN apt-get update && apt-get install -y --no-install-recommends imagemagick && rm -rf /var/lib/apt/lists/*\n\
             \n\
             {MARK_PACKAGES}\n\
             \n\
             {MARK_RUNNER}\n",
            label = runtime.label(),
        )
    }

    /// Why a Dockerfile an account wrote can not be one of an environment, in the words of a person. `None` for one
    /// which can be.
    #[must_use]
    pub fn refuse_dockerfile(text: &str) -> Option<String> {
        if text.len() > MOST_DOCKERFILE {
            return Some(format!("The Dockerfile is longer than {} KB.", MOST_DOCKERFILE / 1024));
        }
        let text = tidy_markers(text);
        let instructions = instructions(&text);
        if !instructions.iter().any(|(word, _)| word == "FROM") {
            return Some(format!(
                "The Dockerfile has no FROM line : start it with 'FROM {MARK_BASE_IMAGE}', or name an image."
            ));
        }
        if let Some((word, line)) = instructions.iter().find(|(word, _)| word == "ENTRYPOINT" || word == "CMD") {
            return Some(format!(
                "{word} is set automatically : the sandbox starts the program which runs your code. Remove the line '{line}'."
            ));
        }
        // A marker in a comment is no marker : only the lines of instructions are filled in.
        let code = without_comments(&text);
        for mark in [MARK_BASE_IMAGE, MARK_PACKAGES, MARK_RUNNER] {
            if code.matches(mark).count() > 1 {
                return Some(format!("{mark} is in the Dockerfile more than once : it can be filled in once only."));
            }
        }
        let mut rest = code.as_str();
        while let Some(at) = rest.find("{{AM_") {
            let marker = rest[at..].find("}}").map_or(&rest[at..], |end| &rest[at..at + end + 2]);
            if ![MARK_BASE_IMAGE, MARK_PACKAGES, MARK_RUNNER].contains(&marker) {
                return Some(format!(
                    "{marker} is no known marker. The markers are {MARK_BASE_IMAGE}, {MARK_PACKAGES} and {MARK_RUNNER}."
                ));
            }
            rest = &rest[at + marker.len()..];
        }
        None
    }

    /// Why an environment can not be built, in the words of a person : a version which is none or is older than API
    /// Maker runs its runtime in, a package or a Dockerfile which can not be one. `None` for one which can be.
    #[must_use]
    pub fn refusal(&self) -> Option<String> {
        if !self.version.trim().is_empty()
            && let Some(refused) = self.runtime.refuse_version(self.version.trim())
        {
            return Some(refused);
        }
        if let Some(refused) = self.packages.iter().find_map(|package| self.runtime.refuse_package(package)) {
            return Some(refused);
        }
        self.dockerfile.as_deref().and_then(Self::refuse_dockerfile)
    }

    /// The Dockerfile of the image of the sandboxes : the one of the account (or the default one) with its markers
    /// filled in. `agent` is where the agent of the image comes from.
    #[must_use]
    pub fn dockerfile(&self, agent: &Program) -> String {
        self.dockerfile_with(agent, None)
    }

    /// [`Environment::dockerfile`] of an image which is built with the core of API Maker for its runner (`core` : the
    /// library, which the image is built from as `core/<its file>`).
    #[must_use]
    pub fn dockerfile_with(&self, agent: &Program, core: Option<CoreKind>) -> String {
        let template = match self.dockerfile.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => tidy_markers(text).into_owned(),
            _ => Self::default_dockerfile(self.runtime.as_ref()),
        };
        let packages = self.packages_step(core);
        let runner = self.runner_step(agent, core);
        let mut text = fill(&template, MARK_BASE_IMAGE, &self.base_image());
        let code = without_comments(&text);
        let has_runner = code.contains(MARK_RUNNER);
        if code.contains(MARK_PACKAGES) {
            text = fill(&text, MARK_PACKAGES, &packages);
        } else if has_runner {
            text = fill(&text, MARK_RUNNER, &format!("{packages}\n{MARK_RUNNER}"));
        } else {
            text = format!("{}\n{packages}", text.trim_end());
        }
        text = if has_runner { fill(&text, MARK_RUNNER, &runner) } else { format!("{}\n{runner}", text.trim_end()) };
        format!("{}\n", text.trim_end())
    }

    /// The steps `{{AM_PACKAGES}}` stands for. `core` : the image gets the core of API Maker for its runner.
    fn packages_step(&self, core: Option<CoreKind>) -> String {
        let mut lines = self.runtime.setup();
        // What the runner loads its core with comes before the packages and the runner : a change of either leaves
        // this step as it was built.
        if core.is_some() {
            lines.extend(self.runtime.core_setup());
        }
        lines.push(format!("WORKDIR {}", agent::WORK));
        lines.extend(self.runtime.install(&self.packages));
        lines.join("\n")
    }

    /// The steps `{{AM_RUNNER}}` stands for.
    fn runner_step(&self, agent: &Program, core: Option<CoreKind>) -> String {
        let folder = format!("{}/{}", agent::HOME, self.runtime.name());
        let mut lines = vec![match agent {
            Program::File(_) => "COPY agent /opt/am/agent".to_owned(),
            Program::Image(image) => format!("COPY --from={image} /agent /opt/am/agent"),
        }];
        lines.push(format!("COPY runners/{name} {folder}", name = self.runtime.name()));
        lines.extend(self.runtime.prepare(&folder));
        // The core comes after what the runner needs before it can start : a new build of API Maker, which is a new
        // core, does not compile the runner of a compiled language again when its files are the ones of before.
        if let Some(core) = core {
            lines.push(format!("COPY core/{file} {folder}/{file}", file = core.file()));
            // A door finds the core next to itself.
            if core.is_door() {
                lines.push(format!("COPY core/{file} {folder}/{file}", file = CoreKind::Ffi.file()));
            }
        }
        lines.push(format!("WORKDIR {}", agent::WORK));
        lines.push(format!("LABEL {RUNTIME_LABEL}=\"{}\"", self.runtime.name()));
        // The container runs the launcher : no variable chooses what it is (`RUN_MODE=SANDBOX` once made the server
        // the program of a container, which it never is).
        lines.push(format!("EXPOSE {}", agent::PORT));
        lines.push(r#"ENTRYPOINT ["/opt/am/agent"]"#.to_owned());
        lines.join("\n")
    }

    /// The files the image is built from, next to its Dockerfile : the agent when it is a file, and the files of
    /// the runner with the file which says how it starts.
    #[must_use]
    pub fn context(&self, agent: &Program) -> Vec<(String, Vec<u8>, u32)> {
        self.context_with(agent, None)
    }

    /// [`Environment::context`] of an image which is built with the core of API Maker for its runner : its kind, and
    /// the libraries themselves.
    #[must_use]
    pub fn context_with(&self, agent: &Program, core: Option<CoreBytes<'_>>) -> Vec<(String, Vec<u8>, u32)> {
        let mut files = self.own_files(agent, core.map(|core| core.kind));
        if let Some(CoreBytes { kind, library, core }) = core {
            files.push((format!("core/{}", kind.file()), library.to_vec(), 0o644));
            if let Some(core) = core.filter(|_| kind.is_door()) {
                files.push((format!("core/{}", CoreKind::Ffi.file()), core.to_vec(), 0o644));
            }
        }
        files
    }

    /// What the image is built from besides the core : its Dockerfile, the agent when it is a file, and the files of
    /// the runner with the file which says how it starts.
    fn own_files(&self, agent: &Program, core: Option<CoreKind>) -> Vec<(String, Vec<u8>, u32)> {
        let mut files = vec![("Dockerfile".to_owned(), self.dockerfile_with(agent, core).into_bytes(), 0o644)];
        if let Program::File(bytes) = agent {
            files.push(("agent".to_owned(), bytes.to_vec(), 0o755));
        }
        let name = self.runtime.name();
        for (path, content) in self.runtime.files() {
            files.push((format!("runners/{name}/{path}"), content.into_owned(), 0o644));
        }
        files.push((
            format!("runners/{name}/{}", agent::LAUNCH_FILE),
            crate::runtime::launch_file_with(self.runtime.as_ref(), &self.how()),
            0o644,
        ));
        files
    }

    /// How the runner starts in the sandboxes of the environment : what its code may do.
    fn how(&self) -> crate::runtime::How<'_> {
        let mut how = crate::runtime::How::default();
        if self.runtime.has_permissions() && !self.permissions.is_empty() {
            how.permissions = Some(&self.permissions);
        }
        how
    }

    /// The name of the image : what it is made of, so an image is built once, for every account which asks for it.
    #[must_use]
    pub fn image_name(&self, repository: &str, agent: &Program) -> String {
        self.image_name_with(repository, agent, None)
    }

    /// [`Environment::image_name`] of an image which is built with the core of API Maker for its runner : its kind,
    /// and a name for what the library holds. An image with another core is another image.
    #[must_use]
    pub fn image_name_with(&self, repository: &str, agent: &Program, core: Option<(CoreKind, &str)>) -> String {
        let mut hash = Fnv::default();
        for (path, content, mode) in self.own_files(agent, core.map(|(kind, _)| kind)) {
            hash.add(path.as_bytes());
            hash.add(&content);
            hash.add(&mode.to_le_bytes());
        }
        if let Some((kind, holds)) = core {
            hash.add(format!("core/{}", kind.file()).as_bytes());
            hash.add(holds.as_bytes());
        }
        format!("{repository}:{:016x}", hash.value())
    }
}

/// Whether a line of a Dockerfile is a comment (a parser directive is one too).
fn is_comment(line: &str) -> bool {
    line.trim_start().starts_with('#')
}

/// The lines of a Dockerfile which are no comments.
fn without_comments(text: &str) -> String {
    text.lines().filter(|line| !is_comment(line)).collect::<Vec<_>>().join("\n")
}

/// The markers of the lines which are no comments as API Maker writes them : `{{ AM_RUNNER }}`, with spaces inside
/// its braces as many templates write them, is `{{AM_RUNNER}}`. Other braces stay as they are.
fn tidy_markers(text: &str) -> Cow<'_, str> {
    if !text.contains("{{") {
        return Cow::Borrowed(text);
    }
    let blank = [' ', '\t'];
    let mut out = String::with_capacity(text.len());
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        if is_comment(line) {
            out.push_str(line);
            continue;
        }
        let mut rest = line;
        while let Some(at) = rest.find("{{") {
            out.push_str(&rest[..at]);
            let inside = rest[at + 2..].trim_start_matches(blank);
            let name = inside.find("}}").map(|end| (end, inside[..end].trim_end_matches(blank)));
            match name {
                Some((end, name))
                    if name.starts_with("AM_")
                        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_') =>
                {
                    out.push_str("{{");
                    out.push_str(name);
                    out.push_str("}}");
                    rest = &inside[end + 2..];
                }
                _ => {
                    out.push_str("{{");
                    rest = &rest[at + 2..];
                }
            }
        }
        out.push_str(rest);
    }
    Cow::Owned(out)
}

/// A marker filled in on the lines which are no comments : a comment which names it stays as it is.
fn fill(text: &str, mark: &str, with: &str) -> String {
    let mut out = String::with_capacity(text.len() + with.len());
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        if is_comment(line) {
            out.push_str(line);
        } else {
            out.push_str(&line.replace(mark, with));
        }
    }
    out
}

/// The instructions of a Dockerfile in capitals, with their lines : comments and the lines a line ending with `\`
/// continues are left out.
fn instructions(text: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut continued = false;
    for line in text.lines() {
        let trimmed = line.trim();
        let was_continued = continued;
        continued = trimmed.ends_with('\\');
        if was_continued || trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let word = trimmed.split_whitespace().next().unwrap_or_default().to_ascii_uppercase();
        found.push((word, trimmed.to_owned()));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::javascript::{Bun, Deno, Node};

    fn file() -> Program {
        Program::File(Arc::new(b"\x7fELF agent".to_vec()))
    }

    fn node_with(packages: &[(&str, &str)], dockerfile: Option<&str>) -> Environment {
        Environment {
            runtime: Arc::new(Node),
            version: "22".to_owned(),
            packages: packages.iter().map(|(name, version)| Package::new(name, version)).collect(),
            dockerfile: dockerfile.map(str::to_owned),
            key: "javascript".to_owned(),
            permissions: crate::permissions::Permissions::default(),
            resources: Resources::default(),
            house: None,
        }
    }

    #[test]
    fn the_default_dockerfile_starts_from_the_runtime_and_installs_only_the_packages_of_the_account() {
        let environment = node_with(&[("lodash", "4.17.21")], None);
        let dockerfile = environment.dockerfile(&file());
        let lines: Vec<&str> = dockerfile.lines().filter(|line| !line.starts_with('#') && !line.is_empty()).collect();
        assert_eq!(
            lines,
            [
                "FROM node:22-slim",
                "WORKDIR /opt/am/work",
                "RUN npm install --no-audit --no-fund --loglevel=error 'lodash@4.17.21'",
                "COPY agent /opt/am/agent",
                "COPY runners/node /opt/am/runners/node",
                "WORKDIR /opt/am/work",
                r#"LABEL am.runtime="node""#,
                "EXPOSE 4632",
                r#"ENTRYPOINT ["/opt/am/agent"]"#,
            ]
        );
        // No package : nothing is installed, nothing else is there.
        let bare = node_with(&[], None).dockerfile(&file());
        assert!(!bare.contains("npm install"), "{bare}");
        // The agent built inside Docker is copied from its image.
        let built = Program::Image("am/sandbox-agent:0f".to_owned());
        assert!(
            node_with(&[], None).dockerfile(&built).contains("COPY --from=am/sandbox-agent:0f /agent /opt/am/agent\n")
        );
    }

    #[test]
    fn an_image_holds_the_launcher_the_runner_and_its_library_and_nothing_of_the_server() {
        for runtime in crate::runtime::Runtimes::built_in().all() {
            let name = runtime.name();
            let environment = Environment::plain(Arc::clone(runtime));
            let kind = runtime.core().unwrap_or_else(|| panic!("{name} has no core"));
            let runner_files: std::collections::BTreeSet<String> = runtime
                .files()
                .into_iter()
                .map(|(path, _)| format!("runners/{name}/{path}"))
                .chain(std::iter::once(format!("runners/{name}/{}", agent::LAUNCH_FILE)))
                .collect();
            let bytes =
                CoreBytes { kind, library: b"\x7fELF library", core: kind.is_door().then_some(b"\x7fELF core") };
            for core in [None, Some(bytes)] {
                let context = environment.context_with(&file(), core);
                let paths: std::collections::BTreeSet<String> =
                    context.iter().map(|(path, _, _)| path.clone()).collect();
                // The Dockerfile, the launcher, the files of the runner, and the library of its language when there is
                // one : the image is built from these alone.
                let mut wanted = runner_files.clone();
                wanted.extend(["Dockerfile".to_owned(), "agent".to_owned()]);
                if let Some(core) = core {
                    wanted.insert(format!("core/{}", core.kind.file()));
                    wanted.insert(format!("core/{}", CoreKind::Ffi.file()));
                }
                assert_eq!(paths, wanted, "{name}");
                assert_eq!(context.len(), paths.len(), "{name} : no file twice");
                for path in &paths {
                    assert!(!path.contains("api_maker_be") && !path.contains("admin-panel"), "{name} : {path}");
                }
                // The launcher goes in as the program of the container, executable ; nothing else is.
                let launcher = context.iter().find(|(path, _, _)| path == "agent").expect("the launcher");
                assert_eq!((launcher.1.as_slice(), launcher.2), (&b"\x7fELF agent"[..], 0o755), "{name}");
                assert!(context.iter().filter(|(path, _, _)| path != "agent").all(|(_, _, mode)| *mode == 0o644));
                // What the container starts is the launcher : no variable makes it something else.
                let dockerfile = environment.dockerfile_with(&file(), core.map(|core| core.kind));
                assert!(dockerfile.trim_end().ends_with(r#"ENTRYPOINT ["/opt/am/agent"]"#), "{name} : {dockerfile}");
                for absent in ["RUN_MODE", "api_maker_be", "admin-panel"] {
                    assert!(!without_comments(&dockerfile).contains(absent), "{name} : {absent} in\n{dockerfile}");
                }
                let entry_points: Vec<(String, String)> = instructions(&dockerfile)
                    .into_iter()
                    .filter(|(word, _)| word == "ENTRYPOINT" || word == "CMD")
                    .collect();
                assert_eq!(entry_points.len(), 1, "{name} : {entry_points:?}");
            }
        }
        // The launcher built inside Docker is copied from its own image : nothing else comes from there.
        let built = Program::Image("am/sandbox-agent:0f".to_owned());
        let environment = node_with(&[], None);
        let paths: Vec<String> = environment.context(&built).into_iter().map(|(path, _, _)| path).collect();
        assert!(!paths.contains(&"agent".to_owned()), "{paths:?}");
        assert_eq!(environment.dockerfile(&built).matches("--from=").count(), 1);
    }

    #[test]
    fn the_dockerfile_of_the_account_keeps_what_it_adds_around_the_markers() {
        let written = "ARG TZ=UTC\nFROM {{AM_BASE_IMAGE}}\nRUN apt-get update && apt-get install -y curl\n{{AM_PACKAGES}}\nCOPY --chown=node a b\n{{AM_RUNNER}}\nLABEL team=core\n";
        let dockerfile = node_with(&[("dayjs", "1")], Some(written)).dockerfile(&file());
        let at = |line: &str| dockerfile.find(line).unwrap_or_else(|| panic!("{line} in {dockerfile}"));
        assert!(at("ARG TZ=UTC") < at("FROM node:22-slim"));
        assert!(at("FROM node:22-slim") < at("RUN apt-get update"));
        assert!(at("RUN apt-get update") < at("RUN npm install"));
        assert!(at("RUN npm install") < at("COPY --chown=node a b"));
        assert!(at("COPY --chown=node a b") < at("COPY agent /opt/am/agent"));
        assert!(at("ENTRYPOINT") < at("LABEL team=core"));

        // Without the markers : its own image, the packages before the runner, the runner at the end.
        let own = node_with(&[("dayjs", "1")], Some("FROM node:20-bookworm\nRUN echo hi")).dockerfile(&file());
        let at = |line: &str| own.find(line).unwrap_or_else(|| panic!("{line} in {own}"));
        assert!(at("FROM node:20-bookworm") < at("RUN echo hi"));
        assert!(at("RUN echo hi") < at("RUN npm install"));
        assert!(at("RUN npm install") < at("COPY agent"));
        let runner_only = node_with(&[("dayjs", "1")], Some("FROM x\n{{AM_RUNNER}}\nRUN last")).dockerfile(&file());
        assert!(runner_only.find("RUN npm install") < runner_only.find("COPY agent"));
        assert!(runner_only.find("ENTRYPOINT") < runner_only.find("RUN last"));
        // An empty Dockerfile is the default one.
        assert_eq!(node_with(&[], Some("  \n")).dockerfile(&file()), node_with(&[], None).dockerfile(&file()));
    }

    #[test]
    fn a_dockerfile_which_can_not_make_a_sandbox_is_refused_in_words() {
        let refused = |text: &str| Environment::refuse_dockerfile(text).unwrap_or_default();
        assert_eq!(Environment::refuse_dockerfile(&Environment::default_dockerfile(&Node)), None);
        assert_eq!(Environment::refuse_dockerfile("FROM ubuntu:24.04\nRUN x \\\n  && CMD y"), None);
        assert!(refused("RUN echo").contains("no FROM line"));
        assert!(refused("# FROM x\nRUN echo").contains("no FROM line"));
        assert!(refused("FROM x\nCMD [\"node\"]").starts_with("CMD is set automatically"));
        assert!(refused("FROM x\nentrypoint sh").starts_with("ENTRYPOINT is set automatically"));
        assert!(refused("FROM {{AM_BASE_IMAGE}}\n{{AM_RUNNER}}\n{{AM_RUNNER}}").contains("more than once"));
        assert!(refused("FROM {{AM_BASE_IMAGE}}\n{{AM_PACKAGE}}").starts_with("{{AM_PACKAGE}} is no known marker"));
        assert!(refused(&format!("FROM x\n{}", "#".repeat(101 * 1024))).contains("longer than"));
    }

    #[test]
    fn a_marker_in_a_comment_is_no_marker() {
        let text = "# {{AM_RUNNER}} goes last, {{AM_ANYTHING}} here is a comment\nFROM {{AM_BASE_IMAGE}}\n  # {{AM_PACKAGES}} too\n{{AM_PACKAGES}}\n{{AM_RUNNER}}";
        assert_eq!(Environment::refuse_dockerfile(text), None);
        let dockerfile = node_with(&[("lodash", "4")], Some(text)).dockerfile(&file());
        let lines: Vec<&str> = dockerfile.lines().collect();
        assert_eq!(lines[0], "# {{AM_RUNNER}} goes last, {{AM_ANYTHING}} here is a comment");
        assert_eq!(lines[1], "FROM node:22-slim");
        assert_eq!(lines[2], "  # {{AM_PACKAGES}} too");
        // Each step once : the ones the comments name are not filled in there.
        assert_eq!(dockerfile.matches("npm install").count(), 1, "{dockerfile}");
        assert_eq!(dockerfile.matches("ENTRYPOINT").count(), 1, "{dockerfile}");
    }

    #[test]
    fn a_marker_with_spaces_inside_its_braces_is_the_marker() {
        let spaced = "FROM {{ AM_BASE_IMAGE }}\nRUN echo '{{ not a marker }}' {{x}}\n{{\tAM_PACKAGES  }}\n# {{ AM_RUNNER }} in a comment\n{{ AM_RUNNER}}";
        let tight = "FROM {{AM_BASE_IMAGE}}\nRUN echo '{{ not a marker }}' {{x}}\n{{AM_PACKAGES}}\n# {{ AM_RUNNER }} in a comment\n{{AM_RUNNER}}";
        assert_eq!(tidy_markers(spaced), tight);
        assert!(matches!(tidy_markers("FROM node:24\nRUN echo"), Cow::Borrowed(_)));
        assert_eq!(Environment::refuse_dockerfile(spaced), None);
        // Filled in as if it were written without spaces : the same file, so the same image.
        let agent = file();
        let of_spaced = node_with(&[("lodash", "4")], Some(spaced));
        let of_tight = node_with(&[("lodash", "4")], Some(tight));
        assert_eq!(of_spaced.dockerfile(&agent), of_tight.dockerfile(&agent));
        assert_eq!(of_spaced.image_name("am/sandbox-rs", &agent), of_tight.image_name("am/sandbox-rs", &agent));
        assert!(!of_spaced.dockerfile(&agent).contains("AM_PACKAGES }}"));
        // A misspelt marker is told as such, spaces or not; one written twice too.
        let refused = Environment::refuse_dockerfile("FROM {{ AM_BASE_IMAGE }}\n{{ AM_PACKAGE }}").unwrap_or_default();
        assert!(refused.starts_with("{{AM_PACKAGE}} is no known marker"), "{refused}");
        let refused = Environment::refuse_dockerfile("FROM {{AM_BASE_IMAGE}}\n{{ AM_RUNNER }}\n{{AM_RUNNER}}")
            .unwrap_or_default();
        assert!(refused.contains("more than once"), "{refused}");
    }

    #[test]
    fn an_environment_with_what_can_not_be_built_says_why() {
        assert_eq!(node_with(&[("lodash", "4")], None).refusal(), None);
        let mut environment = node_with(&[], None);
        environment.version = "22; rm -rf /".to_owned();
        assert!(environment.refusal().unwrap_or_default().contains("is no version of Node.js"));
        // A version released before 2023 is none API Maker runs.
        environment.version = "18".to_owned();
        assert_eq!(
            environment.refusal().as_deref(),
            Some("Node.js 18 is too old : Node.js 20 and later are supported.")
        );
        environment.version = "20.11.1".to_owned();
        assert_eq!(environment.refusal(), None);
        let refused = node_with(&[("x y", "1")], None).refusal().unwrap_or_default();
        assert!(refused.contains("is no name of a package of npm"), "{refused}");
        assert!(node_with(&[], Some("RUN x")).refusal().unwrap_or_default().contains("no FROM line"));
    }

    #[test]
    fn an_image_is_named_after_what_it_is_made_of() {
        let one = node_with(&[("lodash", "4")], None);
        let name = one.image_name("am/sandbox-rs", &file());
        assert!(name.starts_with("am/sandbox-rs:"));
        // The same environment of another account, under another key, is the same image.
        let mut same = one.clone();
        same.key = "group:other".to_owned();
        assert_eq!(same.image_name("am/sandbox-rs", &file()), name);
        // So is the one of sandboxes which may take less of their machine : they are told as they start.
        same.resources = Resources { memory_mb: Some(512), processors: Some(1.0), ..Resources::default() };
        assert_eq!(same.image_name("am/sandbox-rs", &file()), name);
        assert_ne!(same, Environment { resources: Resources::default(), ..same.clone() });
        // Another package, version, runtime, Dockerfile or agent is another image.
        let others = [
            node_with(&[("lodash", "3")], None),
            node_with(&[("lodash", "4")], Some("FROM {{AM_BASE_IMAGE}}\nRUN echo")),
            Environment { version: "24".to_owned(), ..one.clone() },
            Environment { runtime: Arc::new(Bun), ..one.clone() },
            Environment { runtime: Arc::new(Deno), ..one.clone() },
        ];
        for other in &others {
            assert_ne!(other.image_name("am/sandbox-rs", &file()), name, "{other:?}");
        }
        assert_ne!(one.image_name("am/sandbox-rs", &Program::Image("a".to_owned())), name);
        // An image built with the core of API Maker is another image, and one with another core another one again.
        assert_eq!(one.image_name_with("am/sandbox-rs", &file(), None), name);
        let with_core = one.image_name_with("am/sandbox-rs", &file(), Some((CoreKind::Napi, "0a")));
        assert_ne!(with_core, name);
        assert_eq!(one.image_name_with("am/sandbox-rs", &file(), Some((CoreKind::Napi, "0a"))), with_core);
        assert_ne!(one.image_name_with("am/sandbox-rs", &file(), Some((CoreKind::Napi, "0b"))), with_core);
        assert_ne!(one.image_name_with("am/sandbox-rs", &file(), Some((CoreKind::Ffi, "0a"))), with_core);
        // The files of the image are the runner of its runtime, with how it starts.
        let context = one.context(&file());
        let paths: Vec<&str> = context.iter().map(|(path, _, _)| path.as_str()).collect();
        assert!(
            paths.contains(&"runners/node/runner.js")
                && paths.contains(&"runners/node/launch")
                && paths.contains(&"agent")
        );
        assert!(!paths.iter().any(|path| path.starts_with("core/")), "{paths:?}");
    }

    #[test]
    fn the_core_of_api_maker_goes_into_the_image_once_its_runner_is_ready() {
        let runtimes = crate::runtime::Runtimes::built_in();
        for runtime in runtimes.all() {
            let kind = runtime.core().unwrap_or_else(|| panic!("{} has no core", runtime.name()));
            let environment = Environment::plain(Arc::clone(runtime));
            let folder = format!("/opt/am/runners/{}", runtime.name());
            let copied = format!("COPY core/{file} {folder}/{file}", file = kind.file());
            let dockerfile = environment.dockerfile_with(&file(), Some(kind));
            let at = |part: &str| {
                dockerfile.find(part).unwrap_or_else(|| panic!("{} : no '{part}' in\n{dockerfile}", runtime.name()))
            };
            // After the runner, and after what makes the runner ready (the compiler of a compiled language) : a new
            // core leaves that step as it was built.
            assert!(at(&format!("COPY runners/{} {folder}", runtime.name())) < at(&copied));
            for prepared in runtime.prepare(&folder) {
                assert!(at(&prepared) < at(&copied), "{}", runtime.name());
            }
            assert!(at(&copied) < at("ENTRYPOINT ["));
            // What the runner loads its core with is in the image before its packages and its runner.
            for line in runtime.core_setup() {
                assert!(at(&line) < at("WORKDIR /opt/am/work") && at(&line) < at("COPY agent"), "{}", runtime.name());
                assert!(
                    !environment.dockerfile(&file()).contains(&line),
                    "{} : an image without the core needs nothing for it",
                    runtime.name()
                );
            }
            // Without a core the image is built as before, and the Dockerfile says nothing of one.
            assert!(!environment.dockerfile(&file()).contains("COPY core/"));
            assert_eq!(environment.dockerfile_with(&file(), None), environment.dockerfile(&file()));
            // The library is one of the files the image is built from, where the Dockerfile copies it from, and a door
            // has the core next to it : the same step, after it.
            let core = kind.is_door().then_some(&b"\x7fELF core"[..]);
            let context =
                environment.context_with(&file(), Some(CoreBytes { kind, library: b"\x7fELF library", core }));
            let library =
                context.iter().find(|(path, _, _)| *path == format!("core/{}", kind.file())).expect("the library");
            assert_eq!((library.1.as_slice(), library.2), (&b"\x7fELF library"[..], 0o644));
            assert_eq!(context.len(), environment.context(&file()).len() + 1 + usize::from(kind.is_door()));
            if kind.is_door() {
                let beside = format!("COPY core/{file} {folder}/{file}", file = CoreKind::Ffi.file());
                assert!(at(&copied) < at(&beside) && at(&beside) < at("ENTRYPOINT ["), "{}", runtime.name());
                let file = context.iter().find(|(path, _, _)| path == "core/libam_agent.so").expect("the core");
                assert_eq!((file.1.as_slice(), file.2), (&b"\x7fELF core"[..], 0o644));
            }
            assert!(context.iter().any(|(path, content, _)| path == "Dockerfile" && content == dockerfile.as_bytes()));
        }
    }

    /// What code on Deno may do is an option of its program : in the file which says how the runner starts.
    #[test]
    fn what_deno_allows_is_in_the_image_and_nothing_of_it_in_the_image_of_another_runtime() {
        use crate::permissions::{Allowed, Kind};

        let launch = |environment: &Environment| {
            let files = environment.context(&file());
            let name = format!("runners/{}/launch", environment.runtime.name());
            let found = files.into_iter().find(|(path, _, _)| *path == name).expect("the launch file");
            String::from_utf8(found.1).expect("a text")
        };
        let plain = Environment::plain(Arc::new(Deno));
        assert!(launch(&plain).contains("arg --allow-all\n"), "{}", launch(&plain));
        let mut quiet = plain.clone();
        quiet.permissions.set(Kind::Net, Allowed::Nothing);
        quiet.permissions.set(Kind::Read, Allowed::Only(vec!["/data".to_owned()]));
        let text = launch(&quiet);
        assert!(!text.contains("--allow-all") && !text.contains("--allow-net"), "{text}");
        // The runner reads its own files, the folder it works in and temporary files, whatever the account says.
        assert!(text.contains("arg --allow-read=/data,/tmp,{dir},{work}\n"), "{text}");
        let image = |environment: &Environment| environment.image_name("am/sandbox-rs", &file());
        assert_ne!(image(&plain), image(&quiet));
        // Only the last layer differs : the Dockerfile is the same.
        assert_eq!(plain.dockerfile(&file()), quiet.dockerfile(&file()));
        // A runtime which does not ask is started as ever.
        let mut node = Environment::plain(Arc::new(Node));
        let before = image(&node);
        node.permissions.set(Kind::Net, Allowed::Nothing);
        assert_eq!(image(&node), before);
    }

    #[test]
    fn every_runtime_loads_the_core_of_its_language() {
        let kind = |name: &str| crate::runtime::Runtimes::built_in().get(name).and_then(|runtime| runtime.core());
        for name in ["node", "bun", "deno"] {
            assert_eq!(kind(name), Some(CoreKind::Napi), "{name}");
        }
        // The addon of Node-API has the name runner.js loads it by ; the core keeps the name it is delivered with.
        assert_eq!((CoreKind::Napi.delivered(), CoreKind::Napi.file()), ("am_agent.node", "agent.node"));
        assert_eq!(CoreKind::Ffi.delivered(), CoreKind::Ffi.file());
        let names: std::collections::HashSet<&str> = CoreKind::ALL.iter().map(|kind| kind.delivered()).collect();
        assert_eq!(names.len(), CoreKind::ALL.len(), "each kind is a file of its own");
    }
}
