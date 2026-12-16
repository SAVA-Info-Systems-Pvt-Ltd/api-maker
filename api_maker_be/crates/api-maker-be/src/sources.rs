//! A server run from its sources : the program cargo built into the target folder of the workspace it was compiled in
//! (`<workspace>/target/<profile>/api_maker_be`), as the Run and the Debug of an editor (RustRover), `cargo run` and
//! `scripts/dev/rust.sh` start it. The program `am_tools` (crate `am-tools`), which every save of code needs, is built
//! next to it before it serves, with its profile : an editor builds the server alone, and only cargo knows whether the
//! `am_tools` beside it was built from the sources as they are now. When it was, cargo builds nothing (less than a
//! second).
//!
//! It is built alone (`--package am-tools`), as a release builds it. `scripts/dev/rust.sh` builds it the same way
//! before it starts the server, whose build then finds nothing to do. A program anywhere else (a release, a copy, a
//! build into another target folder) builds nothing, nor does a server told which program to run (`--toolsProgram`,
//! `AM_TOOLS_PROGRAM`).
//!
//! The core of the sandboxes (the agent libraries their runners load, `target/sandbox/`) is built too, after
//! `am_tools` and before the server serves, when it is not of these sources : by `scripts/dev/sandbox-core.sh`, inside
//! Docker, what it says in the output of this process. Seconds to minutes after a change of the sources (a server
//! looks for the core once, when its first sandbox needs it : one built later would be taken by the next start only).
//! Nothing is built for a server told which core to take (`--sandboxCore`, `AM_SANDBOX_CORE`), or whose sandboxes are
//! processes of this machine (`AM_SANDBOX_HOST=local`).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use am_sandbox::agent::CoreKind;
use am_settings::{Args, EnvMap, Settings};

/// Builds `am_tools` next to this server when it runs from its sources (see the module), before it serves. What cargo
/// says goes to the output of this process. A build which fails is said in the log, and the server starts with the
/// `am_tools` it finds, or without one.
pub(crate) fn build_the_tools(settings: &Settings) {
    if names_the_tools(&settings.args, &settings.env) {
        return;
    }
    let Some(sources) = Sources::of_this_process() else { return };
    let mut build = sources.build_of_the_tools(cargo(std::env::var_os("CARGO"), cargo_home()));
    tracing::info!("🔨 Run from its sources : am_tools is built next to it ({})", typed(&build));
    match build.status() {
        Ok(status) if status.success() => {}
        Ok(status) => tracing::warn!("⚠️ am_tools could not be built ({status}) : cargo said why above"),
        Err(error) => {
            tracing::warn!(
                "⚠️ cargo could not be started to build am_tools ({}) : {error}",
                build.get_program().display()
            );
        }
    }
}

/// Whether who started the server named the program of its tools : that one is run, and nothing is built. The same
/// reading as the one which finds the program (`am_core::tools`).
fn names_the_tools(args: &Args, env: &EnvMap) -> bool {
    args.get_string("toolsProgram")
        .filter(|path| !path.is_empty())
        .or_else(|| env.get("AM_TOOLS_PROGRAM").filter(|path| !path.is_empty()).cloned())
        .is_some()
}

/// Builds the core of the sandboxes when this server runs from its sources (see the module) and the one in
/// `target/sandbox/` is not of its sources, before it serves. A build which fails is said in the log, and the server
/// starts without the core (it answers what the code of its sandboxes asks of `g.sys` itself).
pub(crate) fn build_the_sandbox_core(settings: &Settings) {
    // The script is one of bash.
    if !cfg!(unix) || names_the_core(&settings.args, &settings.env) || runs_sandboxes_here(&settings.env) {
        return;
    }
    let Some(sources) = Sources::of_this_process() else { return };
    let core = CoreBuild::of(&sources.workspace);
    if core.script.is_file() && !core.is_of(am_build::BUILD) {
        core.build();
    }
}

/// Whether who started the server named the core of its sandboxes : that one is taken, and nothing is built. The same
/// reading as the one which finds the core (`am_core::app`).
fn names_the_core(args: &Args, env: &EnvMap) -> bool {
    args.get_string("sandboxCore").or_else(|| env.get("AM_SANDBOX_CORE").cloned()).is_some_and(|path| !path.is_empty())
}

/// Whether the sandboxes are processes of this machine (`AM_SANDBOX_HOST=local`) : no image of Docker has a core.
fn runs_sandboxes_here(env: &EnvMap) -> bool {
    env.get("AM_SANDBOX_HOST").is_some_and(|host| host == "local")
}

/// The core of the sandboxes of a workspace : the four libraries `scripts/dev/sandbox-core.sh` builds into
/// `target/sandbox/`, under the names a release delivers them with.
struct CoreBuild {
    workspace: PathBuf,
    script: PathBuf,
    folder: PathBuf,
}

impl CoreBuild {
    fn of(workspace: &Path) -> Self {
        Self {
            workspace: workspace.to_path_buf(),
            script: workspace.join("scripts/dev/sandbox-core.sh"),
            folder: workspace.join("target/sandbox"),
        }
    }

    /// Whether each library of the core is there and carries the name of the sources `build` (crate `am-build`).
    fn is_of(&self, build: &str) -> bool {
        CoreKind::ALL.iter().all(|kind| {
            std::fs::read(self.folder.join(kind.delivered()))
                .is_ok_and(|bytes| am_sandbox::agent::build_of(&bytes) == Some(build))
        })
    }

    /// The build : the script in the workspace, what it says in the output of this process. It finds `docker` where
    /// its installers put it, whatever the path of this process holds (a debugger started by an editor gives a short
    /// one).
    fn command(&self) -> Command {
        let mut command = Command::new("bash");
        command
            .arg(&self.script)
            .current_dir(&self.workspace)
            .env("PATH", path_with_docker(std::env::var_os("PATH"), std::env::var_os("HOME").map(PathBuf::from)))
            .stdin(Stdio::null());
        command
    }

    /// Builds the core, and says how that went.
    fn build(&self) {
        tracing::info!(
            "🔨 No core of the sandboxes of these sources in {} : it is built before the server starts ({})",
            self.folder.display(),
            self.script.display()
        );
        let started = Instant::now();
        match self.command().status() {
            Ok(status) if status.success() && self.is_of(am_build::BUILD) => tracing::info!(
                "✅ The core of the sandboxes is built ({}) : the runners of the sandboxes have an agent",
                took(started.elapsed())
            ),
            Ok(status) if status.success() => tracing::warn!(
                "⚠️ The core of the sandboxes was built from sources changed since this server was built : it is left \
                 out, and the next start of the server builds it again"
            ),
            Ok(status) => tracing::warn!(
                "⚠️ The core of the sandboxes could not be built ({status}) : the script said why above ; the server \
                 answers what the code of its sandboxes asks of g.sys itself"
            ),
            Err(error) => tracing::warn!("⚠️ {} could not be started : {error}", self.script.display()),
        }
    }
}

/// `path` with the folders the installers of Docker put `docker` in, after its own : Docker Desktop and Homebrew
/// (`/usr/local/bin`, `/opt/homebrew/bin`), OrbStack and Docker Desktop in the folder of the user.
fn path_with_docker(path: Option<OsString>, home: Option<PathBuf>) -> OsString {
    let mut folders: Vec<PathBuf> =
        path.as_deref().map(|path| std::env::split_paths(path).collect()).unwrap_or_default();
    let mut more = vec![PathBuf::from("/usr/local/bin"), PathBuf::from("/opt/homebrew/bin")];
    if let Some(home) = home {
        more.extend([home.join(".orbstack/bin"), home.join(".docker/bin")]);
    }
    for folder in more {
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    std::env::join_paths(folders).unwrap_or_else(|_| path.unwrap_or_default())
}

/// A time as a person reads it : `52 s`, `4 min 12 s`.
fn took(time: Duration) -> String {
    let seconds = time.as_secs();
    if seconds < 60 { format!("{seconds} s") } else { format!("{} min {} s", seconds / 60, seconds % 60) }
}

/// The workspace a server run from its sources was compiled in, and the profile it was built with.
#[derive(Debug, PartialEq, Eq)]
struct Sources {
    /// The folder of the `Cargo.toml` of the workspace.
    workspace: PathBuf,
    /// The profile of cargo : `dev` for `target/debug`, else the name of the folder (`fast`, `release`…).
    profile: String,
}

impl Sources {
    /// The sources of `program` : when it is in the target folder of `workspace` (the one cargo builds into unless it
    /// is told another), and that workspace has the crate of `am_tools`. Both paths as the system names them.
    fn of(program: &Path, workspace: &Path) -> Option<Self> {
        let folder = program.parent()?;
        if folder.parent()? != workspace.join("target") || !workspace.join("crates/am-tools/Cargo.toml").is_file() {
            return None;
        }
        let profile = match folder.file_name()?.to_str()? {
            // The one profile cargo builds into a folder of another name.
            "debug" => "dev",
            name => name,
        };
        Some(Self { workspace: workspace.to_path_buf(), profile: profile.to_owned() })
    }

    /// The sources of this process : the workspace cargo compiled it in, when this program is in its target folder.
    fn of_this_process() -> Option<Self> {
        let program = std::fs::canonicalize(std::env::current_exe().ok()?).ok()?;
        // The folder of this crate : `crates/api-maker-be` of the workspace.
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).parent()?.parent()?;
        Self::of(&program, &std::fs::canonicalize(workspace).ok()?)
    }

    /// The build of `am_tools` next to the server, by `cargo`.
    fn build_of_the_tools(&self, cargo: PathBuf) -> Command {
        let mut command = Command::new(cargo);
        command
            .current_dir(&self.workspace)
            .args(["build", "--profile", &self.profile, "--package", "am-tools", "--bin", "am_tools", "--target-dir"])
            .arg(self.workspace.join("target"))
            .stdin(Stdio::null());
        command
    }
}

/// The cargo `am_tools` is built with : the one which started this process (`cargo run` names itself in `CARGO`), else
/// the one rustup installed in `home` (the debugger of an editor starts the program itself, often with a path which
/// does not have it), else the one of the path.
fn cargo(started_by: Option<OsString>, home: Option<PathBuf>) -> PathBuf {
    let file = if cfg!(windows) { "cargo.exe" } else { "cargo" };
    if let Some(cargo) = started_by.filter(|cargo| !cargo.is_empty()) {
        return PathBuf::from(cargo);
    }
    home.map(|home| home.join("bin").join(file)).filter(|cargo| cargo.is_file()).unwrap_or_else(|| PathBuf::from(file))
}

/// The folder of the cargo of rustup : `CARGO_HOME`, else `.cargo` in the folder of the user.
fn cargo_home() -> Option<PathBuf> {
    let home = || std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    match std::env::var_os("CARGO_HOME").filter(|folder| !folder.is_empty()) {
        Some(folder) => Some(PathBuf::from(folder)),
        None => home().filter(|folder| !folder.is_empty()).map(|folder| PathBuf::from(folder).join(".cargo")),
    }
}

/// A command as it is typed.
fn typed(command: &Command) -> String {
    std::iter::once(command.get_program())
        .chain(command.get_args())
        .map(|part| part.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A workspace with the crate of `am_tools`, in a temporary folder removed with it.
    struct Workspace(PathBuf);

    impl Workspace {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("am-sources-{name}-{}", std::process::id()));
            std::fs::create_dir_all(folder.join("crates/am-tools")).unwrap();
            std::fs::write(folder.join("crates/am-tools/Cargo.toml"), "").unwrap();
            Self(folder)
        }
    }

    impl Drop for Workspace {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_server_in_the_target_folder_of_its_workspace_builds_the_tools_with_its_profile() {
        let workspace = Workspace::new("profiles");
        let root = &workspace.0;
        for (folder, profile) in
            [("debug", "dev"), ("fast", "fast"), ("release", "release"), ("profiling", "profiling")]
        {
            let program = root.join("target").join(folder).join("api_maker_be");
            let sources = Sources::of(&program, root);
            assert_eq!(sources, Some(Sources { workspace: root.clone(), profile: profile.to_owned() }), "{folder}");
        }
    }

    #[test]
    fn a_server_anywhere_else_builds_nothing() {
        let workspace = Workspace::new("elsewhere");
        let root = &workspace.0;
        for program in [
            // Another target folder (`--target-dir`), a build for another machine (`--target`), the program a test
            // links before cargo copies it, a copy, an installation.
            root.join("target/session/t/debug/api_maker_be"),
            root.join("target/aarch64-unknown-linux-gnu/release/api_maker_be"),
            root.join("target/debug/deps/api_maker_be-0123456789abcdef"),
            root.join("api_maker_be"),
            PathBuf::from("/opt/api-maker/api_maker_be"),
        ] {
            assert_eq!(Sources::of(&program, root), None, "{}", program.display());
        }
        // A workspace without the crate of am_tools.
        std::fs::remove_dir_all(root.join("crates")).unwrap();
        assert_eq!(Sources::of(&root.join("target/debug/api_maker_be"), root), None);
    }

    #[test]
    fn the_tools_are_built_alone_with_the_profile_into_the_target_folder_of_the_workspace() {
        let workspace = PathBuf::from("/work/api_maker_be");
        let sources = Sources { workspace: workspace.clone(), profile: "dev".to_owned() };
        let build = sources.build_of_the_tools(PathBuf::from("/toolchain/bin/cargo"));
        assert_eq!(build.get_current_dir(), Some(workspace.as_path()));
        let target = workspace.join("target");
        assert_eq!(
            typed(&build),
            format!(
                "/toolchain/bin/cargo build --profile dev --package am-tools --bin am_tools --target-dir {}",
                target.display()
            )
        );
    }

    #[test]
    fn cargo_is_the_one_which_started_the_server_else_the_one_of_rustup_else_the_one_of_the_path() {
        let workspace = Workspace::new("cargo");
        let home = workspace.0.join("cargo-home");
        let file = if cfg!(windows) { "cargo.exe" } else { "cargo" };
        // No cargo of rustup there : the one of the path.
        assert_eq!(cargo(None, Some(home.clone())), PathBuf::from(file));
        assert_eq!(cargo(None, None), PathBuf::from(file));
        std::fs::create_dir_all(home.join("bin")).unwrap();
        std::fs::write(home.join("bin").join(file), "").unwrap();
        assert_eq!(cargo(None, Some(home.clone())), home.join("bin").join(file));
        assert_eq!(cargo(Some(OsString::new()), Some(home.clone())), home.join("bin").join(file));
        // `cargo run` names itself : the toolchain which built the server.
        assert_eq!(
            cargo(Some(OsString::from("/toolchain/bin/cargo")), Some(home)),
            PathBuf::from("/toolchain/bin/cargo")
        );
    }

    #[test]
    fn a_server_told_which_program_to_run_builds_none() {
        let env = |pairs: &[(&str, &str)]| -> EnvMap {
            pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
        };
        let none = Args::parse(Vec::<String>::new());
        assert!(!names_the_tools(&none, &env(&[])));
        assert!(names_the_tools(&Args::parse(["--toolsProgram=/opt/am_tools"]), &env(&[])));
        assert!(names_the_tools(&none, &env(&[("AM_TOOLS_PROGRAM", "/opt/am_tools")])));
        // Empty is not named.
        assert!(!names_the_tools(&none, &env(&[("AM_TOOLS_PROGRAM", "")])));
    }

    #[test]
    fn the_core_of_the_sandboxes_is_of_these_sources_when_each_of_its_libraries_carries_their_name() {
        let workspace = Workspace::new("core");
        let core = CoreBuild::of(&workspace.0);
        assert_eq!(core.script, workspace.0.join("scripts/dev/sandbox-core.sh"));
        assert_eq!(core.folder, workspace.0.join("target/sandbox"));
        let library = |build: &str| format!("\x7fELF...AM-BUILD-NAME:{build}:...").into_bytes();
        let these = "0123456789abcdef";
        // Not there.
        assert!(!core.is_of(these));
        std::fs::create_dir_all(&core.folder).unwrap();
        for kind in CoreKind::ALL {
            std::fs::write(core.folder.join(kind.delivered()), library(these)).unwrap();
        }
        assert!(core.is_of(these));
        assert!(!core.is_of("fedcba9876543210"), "of other sources");
        // One library of other sources, or one missing : the core is built again.
        std::fs::write(core.folder.join(CoreKind::Napi.delivered()), library("fedcba9876543210")).unwrap();
        assert!(!core.is_of(these));
        std::fs::remove_file(core.folder.join(CoreKind::Napi.delivered())).unwrap();
        assert!(!core.is_of(these));
    }

    // The core is built on Linux and macOS only (the script is one of bash).
    #[cfg(unix)]
    #[test]
    fn the_build_of_the_core_finds_docker_where_its_installers_put_it() {
        let home = PathBuf::from("/Users/someone");
        let path = path_with_docker(Some(OsString::from("/usr/bin:/bin:/usr/local/bin")), Some(home));
        assert_eq!(
            path,
            OsString::from(
                "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin:/Users/someone/.orbstack/bin:/Users/someone/.docker/bin"
            )
        );
        assert_eq!(path_with_docker(None, None), OsString::from("/usr/local/bin:/opt/homebrew/bin"));
    }

    #[test]
    fn a_server_told_which_core_to_take_or_whose_sandboxes_run_here_builds_none() {
        let env = |pairs: &[(&str, &str)]| -> EnvMap {
            pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
        };
        let none = Args::parse(Vec::<String>::new());
        assert!(!names_the_core(&none, &env(&[])));
        assert!(names_the_core(&Args::parse(["--sandboxCore=/opt/core"]), &env(&[])));
        assert!(names_the_core(&none, &env(&[("AM_SANDBOX_CORE", "/opt/core")])));
        assert!(!names_the_core(&none, &env(&[("AM_SANDBOX_CORE", "")])));
        assert!(runs_sandboxes_here(&env(&[("AM_SANDBOX_HOST", "local")])));
        assert!(!runs_sandboxes_here(&env(&[("AM_SANDBOX_HOST", "docker")])));
        assert!(!runs_sandboxes_here(&env(&[])));
    }

    #[test]
    fn how_long_a_build_took_is_said_as_a_person_reads_it() {
        assert_eq!(took(Duration::from_millis(52_400)), "52 s");
        assert_eq!(took(Duration::from_secs(252)), "4 min 12 s");
    }
}
