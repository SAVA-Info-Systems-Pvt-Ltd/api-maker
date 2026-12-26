//! Runners on the machine of the backend : the code of an account which is marked to run outside of its sandbox
//! (`runOnNativeProcess`).
//!
//! One runner per runtime serves every account. It is started when the first code of its runtime arrives, and
//! again when it is gone. The runtime has to be installed on this machine (`node`, `bun`).
//!
//! A runner works in the folder the runners share, where the code finds the packages installed there (the folder of
//! the backend).
//!
//! The code of an account whose settings name packages (the Sandbox Settings, or the group of separate sandboxes of
//! the code) finds them on this machine too : they are installed in a folder of their own, with the tool of the
//! registry of the runtime ([`Runtime::install_natively`] : npm, Bun), and a
//! runner of the runtime works there for every account with the same packages ([`packages_key`]). The packages of
//! the folder of the backend stay found by the runners of JavaScript (`NODE_PATH`). A runner nothing ran on for a
//! while ends, the one of the folder of the backend too ([`Native::sweep`]) ; its folder stays, for the next one.
//!
//! A runner of this machine has an agent, as the runner of a sandbox has one : the core in its own
//! process (see « The agent » in the crate). The backend hands the runner of each runtime the library of its kind,
//! built for this machine from the sources of the backend ([`Cores`]), and starts its agent once the runner said that
//! it has one ([`crate::Agents`]). One agent serves the code of every account its runner runs : what that code asks of
//! `g.sys` is answered in the process of the runner, which reads the databases and Redis itself, and only what the
//! code left goes back to the backend. A runner without the library of its kind (none was found for this machine, or
//! only one of other sources) passes every such call to the backend, which answers it.
//!
//! The program of a runtime is the one the PATH of the backend finds, unless the admin of the code chose a version
//! installed for the native code of the accounts ([`Toolchain`], the native languages of the Sandbox Settings) : the
//! runner is then started with that version, its folders first on its PATH, and the runners of every account which
//! chose the same version are one ([`Toolchains`]). The runner of a compiled language builds itself with its version,
//! in a folder of that version, and the packages are installed with it, in folders of their own.

use std::collections::{HashMap, VecDeque};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use futures_util::future::BoxFuture;
use tokio::io::{AsyncBufReadExt as _, BufReader};
use tokio::process::{Child, Command};

use crate::agent::{CORE_VARIABLE, CoreKind, PerKind};
use crate::runtime::{NativeInstall, Package, Runtime, Runtimes, folder_of};
use crate::sandboxes::Agents;
use crate::{Calls, Error, Job, Link, Printed, Ran};

/// What a runner of this machine is started with besides its runtime : the runners of the code of every account with
/// the same are one.
#[derive(Debug, Clone, Copy, Default)]
pub struct Kit<'a> {
    /// The packages of the settings of the account of the code.
    pub packages: &'a [Package],
    /// The version of the runtime its admin chose for the native code. `None` : the program of the PATH of the backend.
    pub toolchain: Option<&'a Toolchain>,
    /// What its code may do, for a runtime which asks (Deno : [`Runtime::has_permissions`]). `None` : everything.
    pub permissions: Option<&'a crate::permissions::Permissions>,
}

impl Kit<'_> {
    /// What tells the permissions of the runner from the ones of another : empty for a runtime which does not ask, and
    /// when nothing is said.
    fn permissions_key(&self, runtime: &dyn Runtime) -> String {
        self.permissions.filter(|_| runtime.has_permissions()).map(|said| said.key()).unwrap_or_default()
    }

    /// How the runner is launched : its permissions, where it asks.
    fn how(&self, runtime: &dyn Runtime) -> crate::runtime::How<'_> {
        let permissions = self.permissions.filter(|said| runtime.has_permissions() && !said.is_empty());
        crate::runtime::How { permissions, ..crate::runtime::How::default() }
    }
}

/// How the runners of this machine are started.
#[derive(Debug, Clone)]
pub struct Options {
    /// The folder a runner keeps what it writes for the accounts in (their utility classes). One of its own
    /// when absent.
    pub temp: Option<PathBuf>,
    /// The folder a runner works in : the code finds the packages installed there. The one of this process when
    /// absent.
    pub working_folder: Option<PathBuf>,
    /// How long a runner may take to say that it is there.
    pub patience: Duration,
    /// Where the library each runner loads as its agent is found. Without it a runner has an agent only when the
    /// environment of this process names its library itself (`AM_AGENT_ADDON`, … : [`CoreKind::variable`]).
    pub cores: Option<Arc<Cores>>,
    /// Folders of this machine a runner which works in a folder of its own (the one of its packages, the one of its
    /// compiled runtime) finds there, as the runner of a sandbox finds them in the folder it works in : each folder,
    /// and its place there (the folder of the uploads, as `uploads` : [`crate::host::below_work`]). A runner which
    /// works in the working folder finds what is there.
    pub shared: Vec<(PathBuf, PathBuf)>,
}

impl Default for Options {
    fn default() -> Self {
        Self { temp: None, working_folder: None, patience: Duration::from_secs(10), cores: None, shared: Vec::new() }
    }
}

impl Options {
    /// The folder the runners keep what they write in ([`Options::temp`]) : without one, a folder of this process.
    fn base(&self) -> PathBuf {
        self.temp
            .clone()
            .unwrap_or_else(|| std::env::temp_dir().join(format!("am-sandbox-native-{}", std::process::id())))
    }

    /// The folder the packages of a runtime named `key` are installed in for its runners ([`packages_key`]) : below
    /// the folder the runners keep what they write in.
    #[must_use]
    pub fn packages_folder_of(&self, runtime: &dyn Runtime, key: &str) -> PathBuf {
        self.packages_folder_with(runtime, key, None)
    }

    /// [`Options::packages_folder_of`] for the runners started with a toolchain : the packages of each version in a
    /// folder of their own, installed with its tools (what npm builds for one Node.js is not for another one).
    #[must_use]
    pub fn packages_folder_with(&self, runtime: &dyn Runtime, key: &str, toolchain: Option<&Toolchain>) -> PathBuf {
        let name = match toolchain {
            Some(toolchain) => format!("{}-{}-{key}", runtime.name(), toolchain.slug()),
            None => format!("{}-{key}", runtime.name()),
        };
        self.base().join("packages").join(name)
    }
}

/// A version of a runtime installed on this machine for the native code of the accounts (the native languages of the
/// Sandbox Settings), which a runner is started with in the place of the program the PATH of the backend finds.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Toolchain {
    /// What tells it apart : `node 24.11.1`. The runners of the accounts which chose the same toolchain are one.
    pub key: String,
    /// What a person calls it : `Node.js 24.11.1`.
    pub label: String,
    /// The folders of its programs, put first on the PATH of the runner and of the tools of its packages, the first
    /// first.
    pub paths: Vec<PathBuf>,
}

impl Toolchain {
    /// A name of the toolchain which can be part of the name of a folder : a hash of its key.
    #[must_use]
    pub fn slug(&self) -> String {
        let mut hash = crate::docker::Fnv::default();
        hash.add(self.key.as_bytes());
        format!("{:016x}", hash.value())
    }

    /// The PATH of a process started with it : its folders, then the PATH of this process.
    #[must_use]
    pub fn path_variable(&self) -> Option<OsString> {
        let mut paths = self.paths.clone();
        if let Some(before) = std::env::var_os("PATH") {
            paths.extend(std::env::split_paths(&before));
        }
        std::env::join_paths(paths).ok()
    }

    /// The program of a name in its folders, the first first : `node` is `<folder>/bin/node`, and on Windows the
    /// file of that name with the extension of a program (`node.exe`, `npm.cmd`). `None` when none of them holds it :
    /// the program of the PATH of the backend is the one.
    #[must_use]
    pub fn program(&self, name: &str) -> Option<PathBuf> {
        let named = Path::new(name);
        if named.is_absolute() || named.components().count() > 1 {
            return None;
        }
        // (On Windows a file without an extension is no program : the folder of Node.js has a script of sh named `npm`
        // next to `npm.cmd`.)
        let extensions: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat"] } else { &[""] };
        self.paths.iter().find_map(|folder| {
            extensions.iter().map(|extension| folder.join(format!("{name}{extension}"))).find(|file| file.is_file())
        })
    }

    /// The program a command of the toolchain starts : the one of its folders, else the name as it is (the PATH of the
    /// backend finds it).
    #[must_use]
    pub fn program_or_name(&self, name: &str) -> OsString {
        self.program(name).map_or_else(|| OsString::from(name), PathBuf::into_os_string)
    }

    /// Gives `command` the environment of the toolchain : its folders first on the PATH.
    pub fn environ(&self, command: &mut Command) {
        if let Some(path) = self.path_variable() {
            command.env("PATH", path);
        }
    }
}

/// The program a command starts : found in the folders of the toolchain when there is one which holds it.
fn program_of(name: &str, toolchain: Option<&Toolchain>) -> OsString {
    toolchain.map_or_else(|| OsString::from(name), |toolchain| toolchain.program_or_name(name))
}

/// Which toolchain the native code of each account runs each runtime with ([`Toolchain`]) : what its admin chose in the
/// Sandbox Settings. Told to the runners of this machine once ([`Native::with_toolchains`]) ; without it every runner
/// is started with the program of the PATH of the backend.
pub trait Toolchains: Send + Sync + std::fmt::Debug {
    /// The toolchain the native code of `account` runs `runtime` with : `None` for the program of the PATH of the
    /// backend. A version which is being installed on this machine is waited for, at most `patience`.
    ///
    /// # Errors
    ///
    /// [`Error::Start`] in the words of a person : the version chosen is not installed on this machine, and could
    /// not be (what its install said), or not in time.
    fn of<'a>(
        &'a self,
        account: &'a str,
        runtime: &'a str,
        patience: Duration,
    ) -> BoxFuture<'a, Result<Option<Toolchain>, Error>>;
}

/// Whether a package is installed on this machine for a runner of a runtime : one its registry takes, whose name is no
/// option of the tool which installs it (npm and Go take names which start with `-` : `--global` would be one).
fn installs(runtime: &dyn Runtime, package: &Package) -> bool {
    runtime.refuse_package(package).is_none() && !package.name.starts_with('-')
}

/// What tells apart the packages a runner of this machine has : a name made of the ones of `packages` it installs
/// ([`installs`]), in any order, empty for none. The runners of the code of every account with the same packages are
/// one.
#[must_use]
pub fn packages_key(runtime: &dyn Runtime, packages: &[Package]) -> String {
    let mut taken: Vec<&Package> = packages.iter().filter(|package| installs(runtime, package)).collect();
    if taken.is_empty() {
        return String::new();
    }
    taken.sort_by(|left, right| (&left.name, &left.version).cmp(&(&right.name, &right.version)));
    taken.dedup();
    let mut hash = crate::docker::Fnv::default();
    for package in taken {
        hash.add(package.name.as_bytes());
        hash.add(b"@");
        hash.add(package.version.as_bytes());
        hash.add(b"\n");
    }
    format!("{:016x}", hash.value())
}

/// How long the packages of a folder may take to install, each program of it.
const INSTALL_PATIENCE: Duration = Duration::from_secs(15 * 60);

/// The file a folder of packages gets once they are installed, which lists them : a folder without it was left half
/// done, and is made anew.
pub const INSTALLED_MARK: &str = ".am-packages";

/// Installs what `install` says in `folder` ([`Runtime::install_natively`]) : its folders, its files, then its
/// programs, one after the other, each at most [`INSTALL_PATIENCE`]. With a toolchain its programs are the ones of
/// that version (`npm` of its Node.js).
///
/// # Errors
///
/// [`Error::Start`] in the words of a person : a program which is not on this machine, which failed (with the end of
/// what it said), or which did not end in time.
pub async fn install_natively(
    runtime: &dyn Runtime,
    install: &NativeInstall,
    folder: &Path,
    toolchain: Option<&Toolchain>,
) -> Result<(), Error> {
    let label = toolchain.map_or_else(|| runtime.label().to_owned(), |toolchain| toolchain.label.clone());
    let failed =
        |what: String| Error::Start(format!("the packages of {label} could not be installed on this server : {what}"));
    for made in &install.folders {
        tokio::fs::create_dir_all(made).await.map_err(|error| failed(format!("{} : {error}", made.display())))?;
    }
    for (path, text) in &install.files {
        let file = folder.join(path);
        if let Some(parent) = file.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|error| failed(format!("{} : {error}", parent.display())))?;
        }
        tokio::fs::write(&file, text).await.map_err(|error| failed(format!("{} : {error}", file.display())))?;
    }
    for step in &install.steps {
        if step.unless.as_ref().is_some_and(|file| file.exists()) {
            continue;
        }
        let mut command = Command::new(program_of(&step.program, toolchain));
        if let Some(toolchain) = toolchain {
            toolchain.environ(&mut command);
        }
        command
            .args(&step.args)
            .envs(step.env.iter().map(|(name, value)| (name, value)))
            .current_dir(folder)
            .stdin(Stdio::null())
            .kill_on_drop(true);
        let named = std::iter::once(step.program.as_str())
            .chain(step.args.iter().take(1).map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ");
        let output = match tokio::time::timeout(INSTALL_PATIENCE, command.output()).await {
            Err(_) => {
                return Err(failed(format!("{named} did not end within {} minutes", INSTALL_PATIENCE.as_secs() / 60)));
            }
            Ok(Err(error)) => {
                return Err(failed(format!("{} can not be started here ({error}) : is it installed?", step.program)));
            }
            Ok(Ok(output)) => output,
        };
        if !output.status.success() {
            let mut said = String::from_utf8_lossy(&output.stderr).into_owned();
            said.push_str(&String::from_utf8_lossy(&output.stdout));
            let said = said.trim();
            let tail: String = said.chars().rev().take(1500).collect::<Vec<_>>().into_iter().rev().collect();
            return Err(failed(format!("{named} : {tail}")));
        }
    }
    Ok(())
}

/// The core of API Maker for the runners of this machine : the library of each kind ([`CoreKind`]) its runners load
/// as their agent, built for this machine (its system and its processor) from the sources of the backend. A kind is
/// looked for once, when the first runner which loads it starts.
#[derive(Debug)]
pub struct Cores {
    /// Where the libraries are looked for, the first first. A folder holds them under the names a release delivers
    /// them with (`am_agent.node`, …) or the ones cargo builds them with (`libam_napi.dylib`, …). A file is the addon
    /// of Node-API, with the other libraries next to it under either name.
    places: Vec<PathBuf>,
    /// The sources a library has to be built from. `None` : any.
    build: Option<String>,
    /// Where a library is copied to, under the name its runner loads it by, when it was found under another one.
    folder: PathBuf,
    found: PerKind<tokio::sync::OnceCell<Option<PathBuf>>>,
}

impl Cores {
    /// The libraries of `places` built from `build` (from any sources without it). `folder` is where a library is
    /// copied to when its runner can not load it under the name it has (an addon of Node-API is a `.node`).
    #[must_use]
    pub fn new(places: Vec<PathBuf>, build: Option<String>, folder: PathBuf) -> Self {
        Self { places, build, folder, found: PerKind::default() }
    }

    /// The file of the library of a kind the runners of this machine load : the library itself, or a copy of it under
    /// the name its runner takes. `None` when no place has one for this machine, built from the right sources : the
    /// runners of the kind then have no agent, and this is said once.
    pub async fn library(&self, kind: CoreKind) -> Option<PathBuf> {
        self.found.of(kind).get_or_init(|| self.look_for(kind)).await.clone()
    }

    /// What a runner of a kind is started with : the library it loads, and the core that library is a door to. Nothing
    /// without the core : a door to nothing gives a runner no agent.
    pub async fn for_runner(&self, kind: CoreKind) -> (Option<PathBuf>, Option<PathBuf>) {
        if !kind.is_door() {
            return (self.library(kind).await, None);
        }
        match self.library(CoreKind::Ffi).await {
            Some(core) => (self.library(kind).await, Some(core)),
            None => (None, None),
        }
    }

    async fn look_for(&self, kind: CoreKind) -> Option<PathBuf> {
        if self.places.is_empty() {
            return None;
        }
        for place in &self.places {
            for file in candidates(kind, place) {
                let Ok(bytes) = tokio::fs::read(&file).await else { continue };
                // The libraries of the sandboxes are built for Linux : they are for the runners of this machine only
                // on a Linux of the same processor.
                if !is_library_of_this_machine(&bytes) {
                    tracing::debug!(file = %file.display(), kind = ?kind, "no library for this machine : the runners of this machine do not load it");
                    continue;
                }
                // A core of other sources than the backend's is another version of API Maker : it is left out.
                let built_from = crate::agent::build_of(&bytes).map(str::to_owned);
                if let Some(wanted) = &self.build
                    && built_from.as_deref() != Some(wanted.as_str())
                {
                    tracing::warn!(
                        file = %file.display(), built_from = built_from.as_deref().unwrap_or("?"), %wanted,
                        "the core for the runners of this machine was built from other sources than this server : it is left out, until it is built again"
                    );
                    continue;
                }
                // Built with the profile `dev`, its agent answers what the code asks of `g.sys` with nearly twice the
                // processor time of an optimized one : the runners of this machine would be slower than the sandboxes,
                // whose libraries are optimized (`scripts/dev/sandbox-core.sh`).
                if is_debug_build(&file) {
                    tracing::warn!(
                        file = %file.display(), kind = ?kind,
                        "the core for the runners of this machine is a debug build : their agent answers what their code asks of g.sys with nearly twice the processor time of the optimized one of the sandboxes. A debug server takes an optimized one first : cargo build --profile fast -p am-napi -p am-ffi"
                    );
                }
                let loaded = if kind.loads_as_named(&file) {
                    file.clone()
                } else {
                    match self.copy(kind, &bytes).await {
                        Ok(copy) => copy,
                        Err(error) => {
                            tracing::warn!(file = %file.display(), folder = %self.folder.display(), %error, "the core could not be copied for the runners of this machine");
                            continue;
                        }
                    }
                };
                tracing::info!(file = %file.display(), kind = ?kind, "the runners of this machine load the core : their agent answers what their code asks of g.sys");
                return Some(loaded);
            }
        }
        // Never without a word : a runner without its agent has the server answer what its code asks of `g.sys`.
        // The files of this kind, not the places : the others' files are named as they are delivered.
        let looked_in: Vec<PathBuf> = self.places.iter().flat_map(|place| candidates(kind, place)).collect();
        tracing::warn!(
            kind = ?kind, ?looked_in,
            "no core for the runners of this machine was found : their runners have no agent, and this server answers what their code asks of g.sys"
        );
        None
    }

    /// Writes a library under the name its runner loads, in the folder of the copies : under another name first, and
    /// moved once it is whole. A runner which loaded the one before keeps it : a file is never written in place.
    async fn copy(&self, kind: CoreKind, bytes: &[u8]) -> std::io::Result<PathBuf> {
        tokio::fs::create_dir_all(&self.folder).await?;
        let copy = self.folder.join(kind.native_file());
        let writing = self.folder.join(format!(".{}.{}", kind.native_file(), uuid::Uuid::new_v4().simple()));
        let written = match tokio::fs::write(&writing, bytes).await {
            Ok(()) => tokio::fs::rename(&writing, &copy).await,
            Err(error) => Err(error),
        };
        if let Err(error) = written {
            let _ = tokio::fs::remove_file(&writing).await;
            return Err(error);
        }
        Ok(copy)
    }
}

/// The files a place may hold the library of a kind in : under the name a release delivers it with, then under the
/// one cargo builds it with.
fn candidates(kind: CoreKind, place: &Path) -> Vec<PathBuf> {
    if place.is_dir() {
        vec![place.join(kind.delivered()), place.join(kind.built())]
    } else {
        vec![kind.beside(place), place.with_file_name(kind.built())]
    }
}

/// Whether a library is one cargo built with the profile `dev` : it is in the folder of that profile (`target/debug`).
fn is_debug_build(file: &Path) -> bool {
    file.parent().and_then(Path::file_name).is_some_and(|folder| folder == "debug")
}

/// `ET_DYN` : the type of an ELF file which is a library.
const ELF_LIBRARY: u16 = 3;
/// The magic number of a Mach-O file of 64 bits, and of a universal file which holds several of them.
const MACH_O_64: u32 = 0xfeed_facf;
const MACH_O_UNIVERSAL: u32 = 0xcafe_babe;
/// The types of a Mach-O file a process loads while it runs : a library (`MH_DYLIB`), a bundle (`MH_BUNDLE`).
const MACH_O_LIBRARY: u32 = 6;
const MACH_O_BUNDLE: u32 = 8;
/// The processors of a file of Windows (`IMAGE_FILE_MACHINE_AMD64`, `IMAGE_FILE_MACHINE_ARM64`), and the flag of its
/// header which says that it is a library, a DLL (`IMAGE_FILE_DLL`).
const PE_AMD64: u16 = 0x8664;
const PE_ARM64: u16 = 0xaa64;
const PE_LIBRARY: u16 = 0x2000;

/// Whether these bytes are a library the runners of this machine can load : built for its system and its processor.
#[must_use]
pub fn is_library_of_this_machine(bytes: &[u8]) -> bool {
    is_library_for(bytes, std::env::consts::OS, std::env::consts::ARCH)
}

/// Whether these bytes are a library for a system and a processor, as Rust names them (`std::env::consts`) : an ELF
/// library on Linux, a Mach-O one on macOS (in a universal file : the one of the processor), a DLL on Windows. On any
/// other system a runner has no agent.
fn is_library_for(bytes: &[u8], os: &str, arch: &str) -> bool {
    match os {
        "linux" => {
            let Some(machine) = crate::agent::Machine::of_docker(arch) else { return false };
            machine.runs(bytes) && u16::from_le_bytes([bytes[16], bytes[17]]) == ELF_LIBRARY
        }
        "macos" => {
            let cpu = match arch {
                "aarch64" => 0x0100_000c,
                "x86_64" => 0x0100_0007,
                _ => return false,
            };
            is_mach_library(bytes, cpu)
        }
        "windows" => {
            let machine = match arch {
                "x86_64" => PE_AMD64,
                "aarch64" => PE_ARM64,
                _ => return false,
            };
            is_pe_library(bytes, machine).unwrap_or(false)
        }
        _ => false,
    }
}

/// Whether these bytes are a DLL for the processor `machine` : `MZ`, where the header of the file starts (at `0x3c`),
/// and there its signature (`PE\0\0`), its processor, and its flags. `None` for bytes too short to tell.
fn is_pe_library(bytes: &[u8], machine: u16) -> Option<bool> {
    let half = |at: usize| Some(u16::from_le_bytes(bytes.get(at..at.checked_add(2)?)?.try_into().ok()?));
    let header = usize::try_from(u32::from_le_bytes(bytes.get(0x3c..0x40)?.try_into().ok()?)).ok()?;
    Some(
        bytes.starts_with(b"MZ")
            && bytes.get(header..header.checked_add(4)?)? == b"PE\0\0"
            && half(header + 4)? == machine
            && half(header + 22)? & PE_LIBRARY != 0,
    )
}

/// Whether these bytes are a Mach-O library for the processor `cpu` (`CPU_TYPE_ARM64`, `CPU_TYPE_X86_64`), alone or
/// in a universal file.
fn is_mach_library(bytes: &[u8], cpu: u32) -> bool {
    let word = |at: usize, big: bool| {
        let word: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(if big { u32::from_be_bytes(word) } else { u32::from_le_bytes(word) })
    };
    if word(0, true) == Some(MACH_O_UNIVERSAL) {
        // The header of a universal file is big endian : the number of files, then each one's processor, its type
        // of processor, where it starts, its length and its alignment.
        let count = usize::try_from(word(4, true).unwrap_or(0)).unwrap_or(0).min(32);
        return (0..count).any(|index| {
            let entry = 8 + index * 20;
            word(entry, true) == Some(cpu)
                && word(entry + 8, true)
                    .and_then(|offset| bytes.get(usize::try_from(offset).ok()?..))
                    .is_some_and(|inside| is_thin_mach_library(inside, cpu))
        });
    }
    is_thin_mach_library(bytes, cpu)
}

/// Whether these bytes are one Mach-O library of 64 bits for the processor `cpu`.
fn is_thin_mach_library(bytes: &[u8], cpu: u32) -> bool {
    let word = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    word(0) == Some(MACH_O_64) && word(4) == Some(cpu) && matches!(word(12), Some(MACH_O_LIBRARY | MACH_O_BUNDLE))
}

/// A path as it is named, and as it is once its links are followed (`/tmp` of macOS is one) : Deno asks for the one the
/// code names, and allows it by either.
fn both_ways(path: PathBuf) -> Vec<String> {
    let real = std::fs::canonicalize(&path).ok().filter(|real| *real != path);
    std::iter::once(path).chain(real).map(|path| path.display().to_string()).collect()
}

/// A runner which is a process of this machine.
#[derive(Debug)]
pub struct Runner {
    link: Link,
    /// Ends the process when the runner is dropped, or stopped.
    child: parking_lot::Mutex<Child>,
    /// The name of its runtime ([`Runtime::name`]).
    name: &'static str,
    /// The packages it has ([`packages_key`]) : empty for the runner of the code of accounts which name none.
    packages: String,
    /// The toolchain it was started with ([`Toolchain::key`]) : empty for the program of the PATH of the backend.
    toolchain: String,
    /// What its code may do ([`crate::permissions::Permissions::key`]) : empty for everything.
    permissions: String,
    /// When code last ran on it.
    used: parking_lot::Mutex<std::time::Instant>,
}

impl Runner {
    /// Starts the runner of a runtime whose files are below `home` (see [`Runtimes::install`]), and waits until it
    /// says that it is there.
    ///
    /// # Errors
    ///
    /// [`Error::Start`] when the program can not be started, or is not a runner of this version.
    pub async fn start(runtime: &dyn Runtime, home: &Path, options: &Options) -> Result<Self, Error> {
        Self::start_with(runtime, home, options, None).await
    }

    /// [`Runner::start`], with the library the runner loads as its agent : the variable of its kind names it
    /// ([`CoreKind::variable`]). Without one the runner loads what the environment of this process names, if anything.
    ///
    /// # Errors
    ///
    /// See [`Runner::start`].
    pub async fn start_with(
        runtime: &dyn Runtime,
        home: &Path,
        options: &Options,
        core: Option<&Path>,
    ) -> Result<Self, Error> {
        Self::start_in(runtime, home, options, core, None, None, &[], None, crate::runtime::How::default()).await
    }

    /// [`Runner::start_with`], working in the folder of a set of packages (`packages` : the folder they are installed
    /// in, and their name, [`packages_key`]) : its code finds them there. The runners of JavaScript find the packages
    /// of the folder of the backend too (`NODE_PATH`), as the runner without packages does where it works. With a
    /// toolchain the runner is started with its program, its folders first on the PATH of the runner. What its code
    /// prints goes to `printed`, else to the log of the backend.
    ///
    /// # Errors
    ///
    /// See [`Runner::start`].
    #[expect(
        clippy::too_many_arguments,
        reason = "the start of a runner of this machine : its runtime, its folders, its library, and what its caller adds"
    )]
    pub async fn start_in(
        runtime: &dyn Runtime,
        home: &Path,
        options: &Options,
        core: Option<&Path>,
        packages: Option<(&Path, &str)>,
        toolchain: Option<&Toolchain>,
        extra: &[(String, String)],
        printed: Option<Printed>,
        mut how: crate::runtime::How<'_>,
    ) -> Result<Self, Error> {
        crate::runtime::install_one(home, runtime)
            .map_err(|error| Error::Start(format!("{} : {error}", home.display())))?;
        let working = match packages {
            Some((folder, _)) => Some(folder.to_path_buf()),
            None => options.working_folder.clone(),
        };
        let permissions = how.permissions.map(|said| said.key()).unwrap_or_default();
        if how.permissions.is_some() {
            // What the runner itself needs of the files of this machine : where it works, its packages, the folder it
            // writes the utility classes to, the files sent to the APIs.
            let own = [options.temp.clone(), Some(std::env::temp_dir())].into_iter().flatten().flat_map(both_ways);
            let own: Vec<String> = own.collect();
            how.needs.write.extend(own.iter().cloned());
            how.needs.read.extend(own);
            let works = working.clone().or_else(|| std::env::current_dir().ok());
            let shared = options.shared.iter().map(|(folder, _)| folder.clone());
            how.needs.read.extend(works.into_iter().chain(shared).flat_map(both_ways));
            if let Some(core) = core {
                how.needs.ffi.extend(both_ways(core.to_path_buf()));
            }
        }
        let launch = runtime.launch_with(&folder_of(home, runtime), &how);
        let program = program_of(&launch.program, toolchain);
        let mut command = Command::new(&program);
        command.args(&launch.args).envs(launch.env.iter().map(|(name, value)| (name, value)));
        if let Some(toolchain) = toolchain {
            toolchain.environ(&mut command);
        }
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        if let (Some(core), Some(kind)) = (core, runtime.core()) {
            command.env(kind.variable(), core);
        }
        if let Some(temp) = &options.temp {
            // Several runners may start at once : it is there for each.
            let _ = std::fs::create_dir_all(temp);
            command.env("AM_RUNNER_TEMP", temp);
        }
        // What the caller adds to its environment.
        command.envs(extra.iter().map(|(name, value)| (name, value)));
        if let Some(folder) = working {
            std::fs::create_dir_all(&folder)
                .map_err(|error| Error::Start(format!("the folder {} can not be made ({error})", folder.display())))?;
            // A folder of its own : what a runner of a sandbox finds where it works is found there too (`uploads`),
            // so code finds a file of a form by its name wherever it runs.
            if options.working_folder.as_ref() != Some(&folder) {
                crate::host::link_shared(&folder, &options.shared);
            }
            command.current_dir(folder);
        }
        if packages.is_some() && runtime.family() == crate::runtime::Family::JavaScript {
            let shared = options.working_folder.clone().or_else(|| std::env::current_dir().ok());
            if let Some(shared) = shared {
                let mut paths = vec![shared.join("node_modules")];
                if let Some(before) = std::env::var_os("NODE_PATH") {
                    paths.extend(std::env::split_paths(&before));
                }
                if let Ok(joined) = std::env::join_paths(paths) {
                    command.env("NODE_PATH", joined);
                }
            }
        }
        let mut child = command.spawn().map_err(|error| {
            let program = Path::new(&program).display();
            Error::Start(match toolchain {
                Some(toolchain) => format!(
                    "{program} of {} can not be started on this server ({error}) : install it again in the Sandbox Settings",
                    toolchain.label
                ),
                None => format!(
                    "{program} can not be started on this server ({error}) : is {} installed here? Install a version of it for the native code in the Sandbox Settings",
                    runtime.label()
                ),
            })
        })?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(Error::Start("the process has no pipes".to_owned()));
        };
        // The last lines the runner printed on its standard error, which say why when it ends before it answers
        // ([`ended`]).
        let said: Arc<parking_lot::Mutex<VecDeque<String>>> = Arc::default();
        let mut reading = None;
        if let Some(stderr) = child.stderr.take() {
            let runtime = runtime.name();
            let said = Arc::clone(&said);
            reading = Some(tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    remember(&said, &line);
                    tracing::debug!(target: "am_sandbox::code", runtime, "{line}");
                }
            }));
        }
        // What the code of a runner every account shares prints is for the log of the backend, not for the console of
        // an account.
        let link = match Link::open(Box::new(stdout), Box::new(stdin), runtime.name(), options.patience, printed).await
        {
            Ok(link) => link,
            Err(error) if crate::link::ended_at_once(&error) => return Err(ended(&mut child, reading, &said).await),
            Err(error) => return Err(error),
        };
        Ok(Self {
            link,
            child: parking_lot::Mutex::new(child),
            name: runtime.name(),
            packages: packages.map(|(_, key)| key.to_owned()).unwrap_or_default(),
            toolchain: toolchain.map(|toolchain| toolchain.key.clone()).unwrap_or_default(),
            permissions,
            used: parking_lot::Mutex::new(std::time::Instant::now()),
        })
    }

    /// The packages it has ([`packages_key`]) : empty for none.
    #[must_use]
    pub fn packages(&self) -> &str {
        &self.packages
    }

    /// The toolchain it was started with ([`Toolchain::key`]) : empty for the program of the PATH of the backend.
    #[must_use]
    pub fn toolchain(&self) -> &str {
        &self.toolchain
    }

    /// The pipe to the runner.
    #[must_use]
    pub fn link(&self) -> &Link {
        &self.link
    }

    /// The name of its runtime ([`Runtime::name`]).
    #[must_use]
    pub fn runtime_name(&self) -> &'static str {
        self.name
    }

    /// Ends the process. Its runs end with [`Error::Gone`].
    pub fn stop(&self) {
        let _ = self.child.lock().start_kill();
    }

    /// See [`Link::run`].
    ///
    /// # Errors
    ///
    /// See [`Link::run`].
    pub async fn run(&self, job: &Job, calls: Arc<dyn Calls>, patience: Option<Duration>) -> Result<Ran, Error> {
        self.link.run(job, calls, patience).await
    }

    /// See [`Link::evict`].
    pub async fn evict(&self, admin: &str) {
        self.link.evict(admin).await;
    }

    /// See [`Link::is_gone`].
    #[must_use]
    pub fn is_gone(&self) -> bool {
        self.link.is_gone()
    }

    /// See [`Link::running`].
    #[must_use]
    pub fn running(&self) -> usize {
        self.link.running()
    }

    /// The runtime of the runner and its version (`node v22.17.0`).
    #[must_use]
    pub fn runtime(&self) -> &str {
        &self.link.hello().runtime
    }
}

/// The longest line of the error output of a runner which is kept for its error, and how many of the last ones are.
const KEPT_LINE: usize = 1000;
const KEPT_LINES: usize = 10;

/// Keeps a line a runner printed on its error output, among the last [`KEPT_LINES`] of them.
fn remember(said: &parking_lot::Mutex<VecDeque<String>>, line: &str) {
    let mut end = line.len().min(KEPT_LINE);
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    let mut said = said.lock();
    if said.len() == KEPT_LINES {
        said.pop_front();
    }
    said.push_back(line[..end].to_owned());
}

/// The error of a runner of this machine which ended before it said what it is : how its process ended, and the last
/// lines it printed on its error output ([`crate::link::ended_with`]) : a program which is too old for the runner, a
/// library which does not load. Its error output is read to its end first, a moment at most.
async fn ended(
    child: &mut Child,
    reading: Option<tokio::task::JoinHandle<()>>,
    said: &parking_lot::Mutex<VecDeque<String>>,
) -> Error {
    let status = tokio::time::timeout(Duration::from_secs(2), child.wait()).await.ok().and_then(Result::ok);
    if let Some(reading) = reading {
        let _ = tokio::time::timeout(Duration::from_secs(1), reading).await;
    }
    let lines = crate::link::last_words(said.lock().iter().map(String::as_str));
    crate::link::ended_with(status.map(how_it_ended).as_deref(), &lines)
}

/// How a process ended, in words : `exit code 1` ; a code of Windows which is a status of the system in hexadecimal too
/// (`exit code -1073741515 (0xC0000135)` : a library the program needs is not there) ; elsewhere the signal which ended
/// it.
fn how_it_ended(status: std::process::ExitStatus) -> String {
    match status.code() {
        Some(code) if (0..=255).contains(&code) => format!("exit code {code}"),
        Some(code) => format!("exit code {code} (0x{:08X})", u32::from_ne_bytes(code.to_ne_bytes())),
        None => {
            #[cfg(unix)]
            if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&status) {
                return format!("ended by the signal {signal}");
            }
            "ended".to_owned()
        }
    }
}

/// The runner of a runtime, once one started, and the lock its start holds.
type Slot = Arc<tokio::sync::Mutex<Option<Arc<Runner>>>>;

/// What tells the runners of this machine apart : the name of their runtime, their packages ([`packages_key`]), their
/// toolchain ([`Toolchain::key`], empty for the program of the PATH of the backend) and what their code may do
/// ([`crate::permissions::Permissions::key`], empty for everything).
type RunnerKey = (&'static str, String, String, String);

/// The runners of this machine, by runtime, packages, toolchain and permissions.
#[derive(Debug)]
pub struct Native {
    runtimes: Runtimes,
    home: PathBuf,
    options: Options,
    /// The runner of each runtime, set of packages ([`packages_key`]) and toolchain, behind a lock of its own : a runner
    /// which is starting (one which builds itself takes minutes, packages take their time to install) holds up the code
    /// of its runtime with the same packages and toolchain only.
    runners: parking_lot::Mutex<HashMap<RunnerKey, Slot>>,
    /// One install of packages at a time on this machine : the tools of a registry keep what they download in one
    /// folder, and an install takes what the machine has.
    installing: tokio::sync::Mutex<()>,
    /// The runners which started, for what is said to every runner without waiting for one which is starting.
    started: parking_lot::Mutex<Vec<Weak<Runner>>>,
    /// How the agents of the runners are started. Without it none is, and no runner is handed a library.
    agents: OnceLock<Arc<Agents>>,
    /// Which toolchain the native code of each account runs with. Without it every runner is started with the program
    /// of the PATH of the backend.
    toolchains: OnceLock<Arc<dyn Toolchains>>,
}

impl Native {
    /// Runners for these runtimes. Their files are written below `home` when each first starts.
    #[must_use]
    pub fn new(runtimes: Runtimes, home: PathBuf, options: Options) -> Self {
        Self {
            runtimes,
            home,
            options,
            runners: parking_lot::Mutex::default(),
            installing: tokio::sync::Mutex::new(()),
            started: parking_lot::Mutex::default(),
            agents: OnceLock::new(),
            toolchains: OnceLock::new(),
        }
    }

    /// Says how the agents of the runners are started. Set once : later calls change nothing. The runners which start
    /// from then on are handed the library of their kind ([`Options::cores`]), and their agent is started.
    pub fn with_agents(&self, agents: Arc<Agents>) {
        let _ = self.agents.set(agents);
    }

    /// Says which toolchain the native code of each account runs with. Set once : later calls change nothing.
    pub fn with_toolchains(&self, toolchains: Arc<dyn Toolchains>) {
        let _ = self.toolchains.set(toolchains);
    }

    /// The toolchain the native code of an account runs a runtime with : `None` for the program of the PATH of the
    /// backend, and when nobody said which toolchains the accounts run with.
    ///
    /// # Errors
    ///
    /// See [`Toolchains::of`].
    pub async fn toolchain_of(
        &self,
        account: &str,
        runtime: &str,
        patience: Duration,
    ) -> Result<Option<Toolchain>, Error> {
        match self.toolchains.get() {
            Some(toolchains) => toolchains.of(account, runtime, patience).await,
            None => Ok(None),
        }
    }

    /// The runner of a runtime with these packages (the ones of the settings of the account of the code), started
    /// when there is none : without packages, the one which works where the runners of the runtime work ; with some,
    /// one which works in a folder they are installed in, installed first when they are not.
    ///
    /// # Errors
    ///
    /// [`Error::Language`] for a runtime this process does not know, [`Error::Start`] when the packages can not be
    /// installed, and when the runner does not start.
    pub async fn runner(&self, runtime: &str, packages: &[Package]) -> Result<Arc<Runner>, Error> {
        self.runner_with(runtime, Kit { packages, ..Kit::default() }).await
    }

    /// [`Native::runner`] started with a toolchain too, and with what its code may do : the runners of the code of every
    /// account with the same runtime and the same [`Kit`] are one.
    ///
    /// # Errors
    ///
    /// See [`Native::runner`].
    pub async fn runner_with(&self, runtime: &str, kit: Kit<'_>) -> Result<Arc<Runner>, Error> {
        let Kit { packages, toolchain, .. } = kit;
        let Some(runtime) = self.runtimes.get(runtime) else { return Err(Error::Language(runtime.to_owned())) };
        let key = packages_key(runtime.as_ref(), packages);
        let chain = toolchain.map(|toolchain| toolchain.key.clone()).unwrap_or_default();
        // One start at a time for a runtime, its packages and its toolchain : the code which arrives meanwhile waits for
        // the same runner.
        let named = (runtime.name(), key.clone(), chain, kit.permissions_key(runtime.as_ref()));
        let slot = Arc::clone(self.runners.lock().entry(named).or_default());
        let mut current = slot.lock().await;
        if let Some(runner) = current.as_ref().filter(|runner| !runner.link().is_gone()) {
            if !runner.link().is_held() {
                return Ok(Arc::clone(runner));
            }
            // Its agent said that it holds code which did not end in time ([`crate::HELD`]) : it takes no more runs,
            // and ends once the runs on it are over. The code meets a new runner.
            tracing::warn!(
                runtime = runtime.name(),
                "a runner of this server holds code which did not end in time : another one is started"
            );
            Self::drain(Arc::clone(runner));
        }
        // The library of its agent, when agents are started : a runner whose agent never starts would only pass its
        // frames through it.
        let agents = self.agents.get();
        let (core, door_opens_on) = match (agents, runtime.core(), &self.options.cores) {
            (Some(_), Some(kind), Some(cores)) => cores.for_runner(kind).await,
            _ => (None, None),
        };
        // A door is told where the core is : a copy of it under the name its runner loads has no core next to it.
        let environment: Vec<(String, String)> =
            door_opens_on.iter().map(|core| (CORE_VARIABLE.to_owned(), core.to_string_lossy().into_owned())).collect();
        let folder = if key.is_empty() {
            None
        } else {
            Some(self.installed(runtime.as_ref(), &key, packages, toolchain).await?)
        };
        let runner = Runner::start_in(
            runtime.as_ref(),
            &self.home,
            &self.options,
            core.as_deref(),
            folder.as_deref().map(|folder| (folder, key.as_str())),
            toolchain,
            &environment,
            None,
            kit.how(runtime.as_ref()),
        )
        .await?;
        let runner = Arc::new(runner);
        tracing::info!(
            runtime = %runner.link().hello().runtime, packages = %key, toolchain = %runner.toolchain,
            "a runner of this server for the code of the accounts started"
        );
        // Its agent starts before anything else goes over the pipe : it reads the pipe itself from then on. A runner
        // whose agent does not start works without one.
        if let Some(agents) = agents {
            agents.start_native(runner.link(), runtime.name(), &key).await;
        }
        *current = Some(Arc::clone(&runner));
        let mut started = self.started.lock();
        started.retain(|kept| kept.strong_count() > 0);
        started.push(Arc::downgrade(&runner));
        Ok(runner)
    }

    /// The folder the packages of a runtime named `key` are installed in, installed when they are not : one install
    /// at a time on this machine, and a folder an install left half done is made anew. With a toolchain, a folder of
    /// that version, installed with its tools.
    async fn installed(
        &self,
        runtime: &dyn Runtime,
        key: &str,
        packages: &[Package],
        toolchain: Option<&Toolchain>,
    ) -> Result<PathBuf, Error> {
        let folder = self.options.packages_folder_with(runtime, key, toolchain);
        let mark = folder.join(INSTALLED_MARK);
        if mark.is_file() {
            return Ok(folder);
        }
        let _turn = self.installing.lock().await;
        if mark.is_file() {
            return Ok(folder);
        }
        let taken: Vec<Package> = packages.iter().filter(|package| installs(runtime, package)).cloned().collect();
        let started = std::time::Instant::now();
        tracing::info!(runtime = runtime.name(), packages = taken.len(), folder = %folder.display(), "the packages of an account are installed for the runners of this server");
        let _ = tokio::fs::remove_dir_all(&folder).await;
        tokio::fs::create_dir_all(&folder)
            .await
            .map_err(|error| Error::Start(format!("the folder {} can not be made ({error})", folder.display())))?;
        let tools = self.options.base().join("tools").join(runtime.name());
        let install = runtime.install_natively(&taken, &folder, &tools);
        install_natively(runtime, &install, &folder, toolchain).await?;
        let listed: String = taken.iter().map(|package| format!("{}@{}\n", package.name, package.version)).collect();
        tokio::fs::write(&mark, listed)
            .await
            .map_err(|error| Error::Start(format!("{} can not be written ({error})", mark.display())))?;
        let seconds = (started.elapsed().as_secs_f64() * 10.0).round() / 10.0;
        tracing::info!(runtime = runtime.name(), seconds, folder = %folder.display(), "the packages of an account were installed for the runners of this server");
        Ok(folder)
    }

    /// Runs code on the runner of its runtime. Without `patience` the run takes as long as its code does.
    ///
    /// Code which does not end in time may hold its whole runner, and every other run on it : the runner takes no more
    /// runs then, and is ended once the other runs on it are over, each in its own time. The next run meets a new one.
    ///
    /// # Errors
    ///
    /// See [`Native::runner`] and [`Link::run`].
    pub async fn run(
        &self,
        runtime: &str,
        packages: &[Package],
        job: &Job,
        calls: Arc<dyn Calls>,
        patience: Option<Duration>,
    ) -> Result<Ran, Error> {
        self.run_with(runtime, Kit { packages, ..Kit::default() }, job, calls, patience).await
    }

    /// [`Native::run`] on the runner started with all of a [`Kit`] ([`Native::runner_with`]).
    ///
    /// # Errors
    ///
    /// See [`Native::runner`] and [`Link::run`].
    pub async fn run_with(
        &self,
        runtime: &str,
        kit: Kit<'_>,
        job: &Job,
        calls: Arc<dyn Calls>,
        patience: Option<Duration>,
    ) -> Result<Ran, Error> {
        // A runner which was set aside after it was handed this run sends it back unsent ([`Error::Aside`]) : a new
        // runner takes it, once.
        for attempt in 1..=2 {
            let runner = self.runner_with(runtime, kit).await?;
            *runner.used.lock() = std::time::Instant::now();
            let ran = runner.link().run(job, Arc::clone(&calls), patience).await;
            *runner.used.lock() = std::time::Instant::now();
            match &ran {
                Err(Error::Aside) if attempt == 1 => continue,
                Err(Error::Aside) => return Err(Error::Gone),
                Err(Error::TimedOut(_)) => {
                    tracing::warn!(admin = %job.admin, "code did not end in time : its runner takes no more runs, and another one is started");
                    self.end(&runner).await;
                }
                // Its agent said meanwhile that it holds code which did not end in time.
                _ if runner.link().is_held() => self.end(&runner).await,
                _ => {}
            }
            return ran;
        }
        Err(Error::Gone)
    }

    /// Sets aside a runner which holds code which did not end in time : the next code of its runtime meets a new
    /// runner, and this one is ended once the runs on it are over ([`Native::drain`]).
    async fn end(&self, runner: &Arc<Runner>) {
        let named = (runner.name, runner.packages.clone(), runner.toolchain.clone(), runner.permissions.clone());
        let slot = self.runners.lock().get(&named).cloned();
        if let Some(slot) = slot {
            let mut kept = slot.lock().await;
            if kept.as_ref().is_some_and(|kept| Arc::ptr_eq(kept, runner)) {
                *kept = None;
            }
        }
        Self::drain(Arc::clone(runner));
    }

    /// A runner set aside takes no more runs ([`Link::hold`]) : it is ended once nothing waits for it any more, each of
    /// the runs on it in its own time. Its process is killed then (code which does not end reads nothing any more),
    /// and reaped once the runner is let go.
    fn drain(runner: Arc<Runner>) {
        runner.link().hold();
        if runner.link().is_idle() {
            runner.link().hang_up();
            runner.stop();
            return;
        }
        tokio::spawn(async move {
            runner.link().hang_up_when_idle().await;
            runner.stop();
        });
    }

    /// The runners nothing ran on for `idle` end : the next code which needs one starts it again, in the folder its
    /// packages are installed in already. The runner of each runtime of the folder of the server too : a runtime and
    /// its agent hold some tens of megabytes (a runner of Node.js about 100 MB), for code which may not run again for
    /// hours. A runner which is starting is left alone.
    pub fn sweep(&self, idle: Duration) {
        let slots: Vec<Slot> = self.runners.lock().values().map(Arc::clone).collect();
        for slot in slots {
            let Ok(mut kept) = slot.try_lock() else { continue };
            let unused =
                kept.as_ref().is_some_and(|runner| runner.link().is_idle() && runner.used.lock().elapsed() >= idle);
            if unused && let Some(runner) = kept.take() {
                tracing::info!(runtime = runner.name, packages = %runner.packages, toolchain = %runner.toolchain, "a runner of this server nothing ran on for a while ends");
                Self::drain(runner);
            }
        }
    }

    /// The toolchains the runners which are there, or which are starting, were started with ([`Toolchain::key`]) : a
    /// version they use is not removed from this machine.
    #[must_use]
    pub fn toolchains_in_use(&self) -> Vec<String> {
        let mut used: Vec<String> = self
            .runners
            .lock()
            .iter()
            .filter(|((_, _, toolchain, _), slot)| {
                !toolchain.is_empty()
                    && slot.try_lock().map_or(true, |kept| kept.as_ref().is_some_and(|runner| !runner.is_gone()))
            })
            .map(|((_, _, toolchain, _), _)| toolchain.clone())
            .collect();
        // A runner set aside runs what it was handed until it is over : it is in no slot any more.
        used.extend(
            self.there().into_iter().map(|runner| runner.toolchain.clone()).filter(|toolchain| !toolchain.is_empty()),
        );
        used.sort_unstable();
        used.dedup();
        used
    }

    /// The runners started with a toolchain end once the runs on them are over, unless they are starting : the version
    /// is about to be removed from this machine, or the accounts chose another one. Gives whether every runner of it
    /// ended (none was starting).
    pub fn end_toolchain(&self, toolchain: &str) -> bool {
        let slots: Vec<Slot> = self
            .runners
            .lock()
            .iter()
            .filter(|((_, _, chain, _), _)| chain == toolchain)
            .map(|(_, slot)| Arc::clone(slot))
            .collect();
        let mut all = true;
        for slot in slots {
            let Ok(mut kept) = slot.try_lock() else {
                all = false;
                continue;
            };
            if let Some(runner) = kept.take() {
                tracing::info!(
                    runtime = runner.name,
                    toolchain,
                    "a runner of this server started with a version which goes ends"
                );
                Self::drain(runner);
            }
        }
        all
    }

    /// The runners which are there : none is started for this.
    fn there(&self) -> Vec<Arc<Runner>> {
        self.started.lock().iter().filter_map(Weak::upgrade).filter(|runner| !runner.is_gone()).collect()
    }

    /// The runners whose agent started ([`Link::is_native`]).
    #[must_use]
    pub fn natives(&self) -> Vec<Arc<Runner>> {
        self.there().into_iter().filter(|runner| runner.link().is_native()).collect()
    }

    /// API Maker's own data changed (one collection, or all of it) : every agent of a runner is told, in the line of
    /// what it is sent, so the next run it is sent meets what is there now.
    pub fn changed(&self, collection: Option<&str>) {
        for runner in self.natives() {
            runner.link().changed(collection);
        }
    }

    /// Waits until the agents of the runners finished what the calls they answered left behind, each at most
    /// `patience`.
    pub async fn settle(&self, patience: Duration) {
        let natives = self.natives();
        futures_util::future::join_all(natives.iter().map(|runner| runner.link().settle(patience))).await;
    }

    /// The utility classes of an account changed : every runner which is there forgets them. One which is not there
    /// has nothing to forget : none is started for this.
    pub async fn evict(&self, admin: &str) {
        for runner in self.there() {
            runner.link().evict(admin).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first bytes of an ELF library of 64 bits for a processor (`e_machine`).
    fn elf(machine: u16, kind: u16) -> Vec<u8> {
        let mut bytes = vec![0_u8; 64];
        bytes[..4].copy_from_slice(b"\x7fELF");
        bytes[4] = 2;
        bytes[5] = 1;
        bytes[16..18].copy_from_slice(&kind.to_le_bytes());
        bytes[18..20].copy_from_slice(&machine.to_le_bytes());
        bytes
    }

    /// The first bytes of a Mach-O file of 64 bits for a processor (`cputype`), of a type (`filetype`).
    fn mach(cpu: u32, kind: u32) -> Vec<u8> {
        let mut bytes = vec![0_u8; 32];
        bytes[..4].copy_from_slice(&MACH_O_64.to_le_bytes());
        bytes[4..8].copy_from_slice(&cpu.to_le_bytes());
        bytes[12..16].copy_from_slice(&kind.to_le_bytes());
        bytes
    }

    /// A universal file of Mach-O files, each for the processor it is.
    fn universal(files: &[(u32, Vec<u8>)]) -> Vec<u8> {
        let mut header = MACH_O_UNIVERSAL.to_be_bytes().to_vec();
        header.extend_from_slice(&u32::try_from(files.len()).expect("a few").to_be_bytes());
        let mut at = 8 + files.len() * 20;
        let mut bodies = Vec::new();
        for (cpu, file) in files {
            header.extend_from_slice(&cpu.to_be_bytes());
            header.extend_from_slice(&0_u32.to_be_bytes());
            header.extend_from_slice(&u32::try_from(at).expect("small").to_be_bytes());
            header.extend_from_slice(&u32::try_from(file.len()).expect("small").to_be_bytes());
            header.extend_from_slice(&0_u32.to_be_bytes());
            at += file.len();
            bodies.extend_from_slice(file);
        }
        header.extend_from_slice(&bodies);
        header
    }

    const ARM64: u32 = 0x0100_000c;
    const X86_64: u32 = 0x0100_0007;

    /// The first bytes of a file of Windows for a processor (`Machine`), with the flags of its header
    /// (`Characteristics`) : the header of DOS, which says where the one of the file starts, and that one.
    fn pe(machine: u16, flags: u16) -> Vec<u8> {
        let mut bytes = vec![0_u8; 0x80 + 24];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[0x3c..0x40].copy_from_slice(&0x80_u32.to_le_bytes());
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        bytes[0x84..0x86].copy_from_slice(&machine.to_le_bytes());
        bytes[0x96..0x98].copy_from_slice(&flags.to_le_bytes());
        bytes
    }

    #[test]
    fn a_library_is_one_for_this_machine_by_its_system_and_its_processor() {
        // Linux : an ELF library of the processor. A program is no library, and another processor is not this one.
        assert!(is_library_for(&elf(62, 3), "linux", "x86_64"));
        assert!(is_library_for(&elf(183, 3), "linux", "aarch64"));
        assert!(!is_library_for(&elf(183, 3), "linux", "x86_64"));
        assert!(!is_library_for(&elf(62, 2), "linux", "x86_64"), "a program");
        assert!(!is_library_for(&elf(62, 3), "linux", "riscv64"));
        // macOS : a Mach-O library or bundle of the processor.
        assert!(is_library_for(&mach(ARM64, MACH_O_LIBRARY), "macos", "aarch64"));
        assert!(is_library_for(&mach(ARM64, MACH_O_BUNDLE), "macos", "aarch64"));
        assert!(is_library_for(&mach(X86_64, MACH_O_LIBRARY), "macos", "x86_64"));
        assert!(!is_library_for(&mach(X86_64, MACH_O_LIBRARY), "macos", "aarch64"));
        assert!(!is_library_for(&mach(ARM64, 2), "macos", "aarch64"), "a program");
        // A universal file has the library of the processor, or does not.
        let both = universal(&[(X86_64, mach(X86_64, MACH_O_LIBRARY)), (ARM64, mach(ARM64, MACH_O_LIBRARY))]);
        assert!(is_library_for(&both, "macos", "aarch64"));
        assert!(is_library_for(&both, "macos", "x86_64"));
        let intel_only = universal(&[(X86_64, mach(X86_64, MACH_O_LIBRARY))]);
        assert!(!is_library_for(&intel_only, "macos", "aarch64"));
        // One whose entry names the processor and holds something else is not one.
        let lying = universal(&[(ARM64, mach(X86_64, MACH_O_LIBRARY))]);
        assert!(!is_library_for(&lying, "macos", "aarch64"));
        // Only the headers are read : a file whose header of the processor is cut is none (one cut further on is
        // refused by the runner which loads it, which then works without an agent).
        let cut = both[..both.len() - 24].to_vec();
        assert!(!is_library_for(&cut, "macos", "aarch64"), "the header of the file of the processor is cut");
        assert!(is_library_for(&cut, "macos", "x86_64"), "the file of the other processor is whole");
        // The library of one system is none for another, and nothing short or empty is one.
        assert!(!is_library_for(&elf(183, 3), "macos", "aarch64"));
        assert!(!is_library_for(&mach(ARM64, MACH_O_LIBRARY), "linux", "aarch64"));
        assert!(!is_library_for(&elf(62, 3), "windows", "x86_64"));
        for short in [&b""[..], b"\x7fELF", &MACH_O_64.to_le_bytes(), &MACH_O_UNIVERSAL.to_be_bytes(), b"MZ"] {
            assert!(!is_library_for(short, "linux", "x86_64"));
            assert!(!is_library_for(short, "macos", "aarch64"));
            assert!(!is_library_for(short, "windows", "x86_64"));
        }
    }

    #[test]
    fn a_library_of_windows_is_a_dll_of_the_processor() {
        // What MinGW writes for a DLL of x86_64 : a DLL, a program which runs, of large addresses.
        let flags = PE_LIBRARY | 0x0022;
        assert!(is_library_for(&pe(PE_AMD64, flags), "windows", "x86_64"));
        assert!(is_library_for(&pe(PE_ARM64, flags), "windows", "aarch64"));
        assert!(!is_library_for(&pe(PE_ARM64, flags), "windows", "x86_64"));
        assert!(!is_library_for(&pe(PE_AMD64, 0x0022), "windows", "x86_64"), "a program");
        assert!(!is_library_for(&pe(PE_AMD64, flags), "windows", "x86"));
        // The library of one system is none for another.
        assert!(!is_library_for(&pe(PE_AMD64, flags), "linux", "x86_64"));
        assert!(!is_library_for(&pe(PE_AMD64, flags), "macos", "x86_64"));
        // The header of the file is where the header of DOS says, and whole ; the bytes of the signature are its own.
        let mut elsewhere = pe(PE_AMD64, flags);
        elsewhere[0x3c..0x40].copy_from_slice(&0x7c_u32.to_le_bytes());
        assert!(!is_library_for(&elsewhere, "windows", "x86_64"));
        let mut beyond = pe(PE_AMD64, flags);
        beyond[0x3c..0x40].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(!is_library_for(&beyond, "windows", "x86_64"));
        let whole = pe(PE_AMD64, flags);
        assert!(!is_library_for(&whole[..0x97], "windows", "x86_64"), "the flags are cut");
        let mut no_dos = pe(PE_AMD64, flags);
        no_dos[..2].copy_from_slice(b"ZM");
        assert!(!is_library_for(&no_dos, "windows", "x86_64"));
    }

    /// The bytes of a library of this machine, built from the sources `build` names : `None` on a system whose runners
    /// have no agent.
    fn library_of_this_machine(build: &str) -> Option<Vec<u8>> {
        let mut bytes = match (std::env::consts::OS, std::env::consts::ARCH) {
            ("linux", "x86_64") => elf(62, ELF_LIBRARY),
            ("linux", "aarch64") => elf(183, ELF_LIBRARY),
            ("macos", "aarch64") => mach(ARM64, MACH_O_LIBRARY),
            ("macos", "x86_64") => mach(X86_64, MACH_O_LIBRARY),
            ("windows", "x86_64") => pe(PE_AMD64, PE_LIBRARY),
            ("windows", "aarch64") => pe(PE_ARM64, PE_LIBRARY),
            _ => return None,
        };
        bytes.extend_from_slice(format!("AM-BUILD-NAME:{build}:").as_bytes());
        assert!(is_library_of_this_machine(&bytes));
        Some(bytes)
    }

    const BUILD: &str = "0123456789abcdef";
    const OTHER_BUILD: &str = "fedcba9876543210";

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("am-sandbox-native-{name}-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&folder).expect("a folder");
        folder
    }

    #[tokio::test]
    async fn the_library_of_a_kind_is_the_first_one_for_this_machine_built_from_the_sources_of_the_server() {
        let Some(library) = library_of_this_machine(BUILD) else { return };
        let other = library_of_this_machine(OTHER_BUILD).expect("this machine");
        let (named, beside, copies) = (folder("named"), folder("beside"), folder("copies"));
        // The folder which is named first holds a library of other sources, and one for the containers : neither is
        // taken. Next to the server is the one of the right sources, under the name a release delivers it with.
        std::fs::write(named.join(CoreKind::Napi.delivered()), &other).expect("a file");
        std::fs::write(named.join(CoreKind::Ffi.delivered()), elf(183, 2)).expect("a file");
        std::fs::write(beside.join(CoreKind::Napi.delivered()), &library).expect("a file");
        std::fs::write(beside.join(CoreKind::Ffi.delivered()), &library).expect("a file");
        let cores = Cores::new(vec![named.clone(), beside.clone()], Some(BUILD.to_owned()), copies.clone());
        // Loaded as it is : its name is one its runner takes. Nothing is copied.
        assert_eq!(cores.library(CoreKind::Napi).await, Some(beside.join("am_agent.node")));
        assert_eq!(cores.library(CoreKind::Ffi).await, Some(beside.join("libam_agent.so")));
        assert!(std::fs::read_dir(&copies).expect("the folder").next().is_none(), "nothing is copied");
        // Any sources, when the server does not say which.
        let any = Cores::new(vec![named.clone()], None, copies.clone());
        assert_eq!(any.library(CoreKind::Napi).await, Some(named.join("am_agent.node")));
        // A kind no place has for this machine : none, and its runners have no agent.
        assert_eq!(any.library(CoreKind::Ffi).await, None);
        // What was found is kept : the library which is there later is not looked for again.
        std::fs::write(named.join(CoreKind::Ffi.delivered()), &library).expect("a file");
        assert_eq!(any.library(CoreKind::Ffi).await, None);
        // No place : no library, and no word about it.
        assert_eq!(Cores::new(Vec::new(), None, copies.clone()).library(CoreKind::Napi).await, None);
        for folder in [named, beside, copies] {
            let _ = std::fs::remove_dir_all(folder);
        }
    }

    #[tokio::test]
    async fn a_runner_whose_library_is_a_door_gets_the_core_too_or_nothing() {
        let Some(library) = library_of_this_machine(BUILD) else { return };
        let (place, copies) = (folder("place"), folder("copies"));
        std::fs::write(place.join(CoreKind::Napi.delivered()), &library).expect("a file");
        let without_the_core = Cores::new(vec![place.clone()], Some(BUILD.to_owned()), copies.clone());
        // A door to nothing : the runner has no agent, as when its library is missing.
        assert_eq!(without_the_core.for_runner(CoreKind::Napi).await, (None, None));
        std::fs::write(place.join(CoreKind::Ffi.delivered()), &library).expect("a file");
        let cores = Cores::new(vec![place.clone()], Some(BUILD.to_owned()), copies.clone());
        let core = place.join("libam_agent.so");
        assert_eq!(
            cores.for_runner(CoreKind::Napi).await,
            (Some(place.join("am_agent.node")), Some(core.clone())),
            "the door, and what it opens on"
        );
        // The core is no door : its runner loads it, and needs no second name.
        assert_eq!(cores.for_runner(CoreKind::Ffi).await, (Some(core), None));
        for folder in [place, copies] {
            let _ = std::fs::remove_dir_all(folder);
        }
    }

    #[tokio::test]
    async fn a_library_cargo_built_next_to_the_server_is_copied_under_the_name_its_runner_takes() {
        let Some(library) = library_of_this_machine(BUILD) else { return };
        let (target, copies) = (folder("target"), folder("copies"));
        // `cargo build -p am-napi -p am-ffi` beside the server : the names of the crates.
        for kind in CoreKind::ALL {
            std::fs::write(target.join(kind.built()), &library).expect("a file");
        }
        let cores = Cores::new(vec![target.clone()], Some(BUILD.to_owned()), copies.join("cores"));
        for kind in CoreKind::ALL {
            let found = cores.library(kind).await.expect("a library");
            if kind.loads_as_named(&target.join(kind.built())) {
                assert_eq!(found, target.join(kind.built()), "{kind:?} is loaded where it is");
            } else {
                // Node.js takes an addon only from a `.node` : a copy, under the name the runner of the kind loads,
                // made whole before it has that name.
                assert_eq!(found, copies.join("cores").join(kind.native_file()), "{kind:?}");
                assert_eq!(std::fs::read(&found).expect("the copy"), library);
            }
        }
        let left: Vec<String> = std::fs::read_dir(copies.join("cores"))
            .expect("the folder of the copies")
            .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
            .collect();
        assert!(left.iter().all(|name| !name.starts_with('.')), "nothing half written is left : {left:?}");
        assert!(left.contains(&"agent.node".to_owned()), "{left:?}");

        // The addon of Node-API which is named as a file : the core is next to it, under either name.
        let named = folder("named");
        std::fs::write(named.join("my-addon.node"), &library).expect("a file");
        std::fs::write(named.join(CoreKind::Ffi.built()), &library).expect("a file");
        let cores = Cores::new(vec![named.join("my-addon.node")], Some(BUILD.to_owned()), copies.clone());
        assert_eq!(cores.library(CoreKind::Napi).await, Some(named.join("my-addon.node")));
        assert!(cores.library(CoreKind::Ffi).await.is_some());
        for folder in [target, copies, named] {
            let _ = std::fs::remove_dir_all(folder);
        }
    }

    #[test]
    fn a_library_in_the_folder_of_the_profile_dev_is_a_debug_build() {
        assert!(is_debug_build(Path::new("/src/target/debug/libam_napi.dylib")));
        assert!(is_debug_build(Path::new("/src/target/aarch64-apple-darwin/debug/libam_ffi.dylib")));
        for optimized in ["/src/target/fast/libam_napi.dylib", "/src/target/release/libam_napi.dylib"] {
            assert!(!is_debug_build(Path::new(optimized)), "{optimized}");
        }
        // A release has its libraries next to the server ; a folder of the copies of the server is no folder of cargo.
        assert!(!is_debug_build(Path::new("/opt/api-maker/am_agent.node")));
        assert!(!is_debug_build(Path::new("/tmp/api-maker/server-48246/cores/agent.node")));
        assert!(!is_debug_build(Path::new("agent.node")));
    }

    #[test]
    fn the_packages_of_a_runner_are_named_by_what_they_are() {
        let (lodash, dayjs) = (Package::new("lodash", "4.17.21"), Package::new("dayjs", ""));
        assert_eq!(packages_key(&crate::Node, &[]), "");
        assert_eq!(packages_key(&crate::Node, &[Package::new("bad name!", "1")]), "", "npm takes no such package");
        // A name which would be an option of the tool which installs it is installed nowhere.
        assert_eq!(packages_key(&crate::Node, &[Package::new("--global", "")]), "");
        assert_eq!(packages_key(&crate::Bun, &[Package::new("-x", "1.0.0")]), "");
        let both = packages_key(&crate::Node, &[lodash.clone(), dayjs.clone()]);
        assert_eq!(both.len(), 16);
        assert_eq!(
            packages_key(&crate::Node, &[dayjs.clone(), lodash.clone(), lodash.clone()]),
            both,
            "any order, once"
        );
        assert_eq!(packages_key(&crate::Node, &[lodash.clone(), Package::new("bad name!", "1"), dayjs.clone()]), both);
        assert_ne!(packages_key(&crate::Node, &[Package::new("lodash", "4.17.20"), dayjs]), both);
        assert_ne!(packages_key(&crate::Node, std::slice::from_ref(&lodash)), both);
        // Where they are installed : below the folder the runners keep what they write in.
        let options = Options { temp: Some(PathBuf::from("/server")), ..Options::default() };
        assert_eq!(options.packages_folder_of(&crate::Node, "abc"), PathBuf::from("/server/packages/node-abc"));
    }

    /// The words of a line of a Dockerfile, as the shell reads its quoted words.
    fn unquoted(line: &str) -> String {
        line.replace('\'', "")
    }

    #[test]
    fn every_runtime_installs_packages_on_this_machine_with_the_tool_of_its_image() {
        use crate::{NativeInstall, NativeStep};
        let (folder, tools) = (Path::new("/pkgs"), Path::new("/tools"));
        let package = |name: &str, version: &str| vec![Package::new(name, version)];
        // JavaScript : npm and Bun, in a folder which has its `package.json`, the words the image installs.
        let npm = crate::runtime::script("npm", "cmd");
        let packages = vec![Package::new("lodash", "4.17.21"), Package::new("dayjs", "")];
        let manifest = ("package.json".to_owned(), "{ \"private\": true }\n".to_owned());
        assert_eq!(
            crate::Node.install_natively(&packages, folder, tools),
            NativeInstall {
                folders: Vec::new(),
                files: vec![manifest.clone()],
                steps: vec![NativeStep::run(
                    npm,
                    ["install", "--no-audit", "--no-fund", "--loglevel=error", "lodash@4.17.21", "dayjs"]
                )],
            }
        );
        assert_eq!(
            crate::Bun.install_natively(&packages, folder, tools),
            NativeInstall {
                folders: Vec::new(),
                files: vec![manifest],
                steps: vec![NativeStep::run("bun", ["add", "--no-progress", "lodash@4.17.21", "dayjs"])],
            }
        );
        // Every runtime installs a package of its registry, nothing without packages, and names them as its image does.
        let of_family = |runtime: &dyn Runtime| match runtime.family() {
            crate::Family::JavaScript => package("lodash", "4.17.21"),
        };
        for runtime in Runtimes::built_in().all() {
            let packages = of_family(runtime.as_ref());
            let native = runtime.install_natively(&packages, folder, tools);
            assert!(!native.is_empty(), "{}", runtime.name());
            assert!(runtime.install_natively(&[], folder, tools).is_empty(), "{}", runtime.name());
            let image = unquoted(&runtime.install(&packages).join("\n"));
            let named = native
                .steps
                .iter()
                .flat_map(|step| step.args.iter().cloned())
                .chain(native.files.iter().map(|(_, text)| text.trim().to_owned()));
            let name = &packages[0].name;
            assert!(
                named.clone().any(|word| word.contains(name.split(':').next_back().unwrap_or(name))),
                "{} : {native:?}",
                runtime.name()
            );
            assert!(image.contains(name.split(':').next_back().unwrap_or(name)), "{} : {image}", runtime.name());
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn an_install_writes_its_files_runs_its_programs_and_says_what_failed() {
        use crate::{NativeInstall, NativeStep};
        let folder = folder("install");
        let tools = folder.join("tools");
        let install = NativeInstall {
            folders: vec![tools.join("node")],
            files: vec![("deep/file.txt".to_owned(), "written\n".to_owned())],
            steps: vec![
                NativeStep::run("sh", ["-c", "cat deep/file.txt > copied.txt && echo \"$AM_WORD\" >> copied.txt"])
                    .with_env("AM_WORD", "said"),
                // What the folder of the tools has already is not made again.
                NativeStep::run("sh", ["-c", "echo never > never.txt"]).unless(tools.join("node")),
            ],
        };
        install_natively(&crate::Node, &install, &folder, None).await.expect("installed");
        assert_eq!(std::fs::read_to_string(folder.join("copied.txt")).expect("the copy"), "written\nsaid\n");
        assert!(!folder.join("never.txt").exists());
        // A program which fails : the end of what it said, in the words of a person.
        let failing = NativeInstall {
            steps: vec![NativeStep::run("sh", ["-c", "echo no such package >&2; exit 3"])],
            ..NativeInstall::default()
        };
        match install_natively(&crate::Node, &failing, &folder, None).await {
            Err(Error::Start(said)) => {
                assert_eq!(
                    said,
                    "the packages of Node.js could not be installed on this server : sh -c : no such package"
                );
            }
            other => panic!("a failure : {other:?}"),
        }
        // A program which is not on this machine.
        let missing =
            NativeInstall { steps: vec![NativeStep::run("am-no-such-tool", ["install"])], ..NativeInstall::default() };
        match install_natively(&crate::Bun, &missing, &folder, None).await {
            Err(Error::Start(said)) => assert!(
                said.starts_with("the packages of Bun could not be installed on this server : am-no-such-tool can not be started here"),
                "{said}"
            ),
            other => panic!("a failure : {other:?}"),
        }
        let _ = std::fs::remove_dir_all(folder);
    }

    /// A toolchain whose folders are below `folder` : `bin` holds its programs.
    fn toolchain_in(folder: &Path, key: &str) -> Toolchain {
        Toolchain { key: key.to_owned(), label: format!("Node.js {key}"), paths: vec![folder.join("bin")] }
    }

    #[test]
    fn a_toolchain_finds_its_programs_in_its_folders_and_puts_them_first_on_the_path() {
        let folder = folder("toolchain");
        let bin = folder.join("bin");
        std::fs::create_dir_all(&bin).expect("a folder");
        let program = if cfg!(windows) { "am-tool.exe" } else { "am-tool" };
        std::fs::write(bin.join(program), "").expect("a program");
        let toolchain = toolchain_in(&folder, "24.11.1");
        assert_eq!(toolchain.program("am-tool"), Some(bin.join(program)));
        // A program it does not have is the one of the PATH of the backend ; a path is no name of a program.
        assert_eq!(toolchain.program("am-other"), None);
        assert_eq!(toolchain.program_or_name("am-other"), OsString::from("am-other"));
        assert_eq!(toolchain.program("../bin/am-tool"), None);
        assert_eq!(toolchain.program(&bin.join(program).display().to_string()), None);
        let path = toolchain.path_variable().expect("a PATH");
        let first = std::env::split_paths(&path).next();
        assert_eq!(first, Some(bin));
        // Its slug names a folder : the same for the same key, another one for another key.
        assert_eq!(toolchain.slug(), toolchain_in(&folder, "24.11.1").slug());
        assert_ne!(toolchain.slug(), toolchain_in(&folder, "22.21.0").slug());
        assert!(toolchain.slug().chars().all(|letter| letter.is_ascii_hexdigit()));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn the_packages_of_each_toolchain_are_installed_apart() {
        let options = Options {
            temp: Some(PathBuf::from("/server")),
            working_folder: Some(PathBuf::from("/app")),
            ..Options::default()
        };
        let first = toolchain_in(Path::new("/languages/a"), "node 24.11.1");
        let second = toolchain_in(Path::new("/languages/b"), "node 22.21.0");
        for runtime in Runtimes::built_in().all() {
            // The packages of each version are installed apart.
            let plain = options.packages_folder_of(runtime.as_ref(), "abc");
            let of_first = options.packages_folder_with(runtime.as_ref(), "abc", Some(&first));
            let of_second = options.packages_folder_with(runtime.as_ref(), "abc", Some(&second));
            assert_eq!(plain, Path::new("/server/packages").join(format!("{}-abc", runtime.name())));
            assert_eq!(
                of_first,
                Path::new("/server/packages").join(format!("{}-{}-abc", runtime.name(), first.slug()))
            );
            assert!(plain != of_first && of_first != of_second);
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn the_packages_of_a_toolchain_are_installed_with_its_programs_and_its_variables() {
        use std::os::unix::fs::PermissionsExt as _;

        use crate::{NativeInstall, NativeStep};
        let folder = folder("toolchain-install");
        let bin = folder.join("chain").join("bin");
        std::fs::create_dir_all(&bin).expect("a folder");
        // A tool only the toolchain has, which says where it is, the first folder of its PATH and a variable of the
        // step.
        let tool = bin.join("am-chain-tool");
        std::fs::write(&tool, "#!/bin/sh\necho \"$0|${PATH%%:*}|$AM_STEP_WORD\" > said.txt\n").expect("the tool");
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).expect("runnable");
        let toolchain = toolchain_in(&folder.join("chain"), "1.2.3");
        let work = folder.join("work");
        std::fs::create_dir_all(&work).expect("a folder");
        let install = NativeInstall {
            steps: vec![NativeStep::run("am-chain-tool", ["install"]).with_env("AM_STEP_WORD", "step")],
            ..NativeInstall::default()
        };
        install_natively(&crate::Node, &install, &work, Some(&toolchain)).await.expect("installed");
        let said = std::fs::read_to_string(work.join("said.txt")).expect("what the tool said");
        assert_eq!(said.trim(), format!("{}|{}|step", tool.display(), bin.display()));
        // Without the toolchain the tool is nowhere : what failed names the version the packages were for.
        let missing = install_natively(&crate::Node, &install, &work, None).await;
        assert!(matches!(&missing, Err(Error::Start(said)) if said.contains("am-chain-tool can not be started here")));
        let other = Toolchain { paths: vec![folder.join("nothing")], ..toolchain };
        match install_natively(&crate::Node, &install, &work, Some(&other)).await {
            Err(Error::Start(said)) => {
                assert!(
                    said.starts_with("the packages of Node.js 1.2.3 could not be installed on this server"),
                    "{said}"
                );
            }
            done => panic!("a failure : {done:?}"),
        }
        let _ = std::fs::remove_dir_all(folder);
    }
}
