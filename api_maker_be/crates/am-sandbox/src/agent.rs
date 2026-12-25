//! The agent of the sandboxes, as the backend meets it.
//!
//! The agent is the one program of API Maker inside the container of an account (crate `am_agent`) : it hands
//! the backend a runner of a language per connection. This module is the backend's side of it : the first frames
//! of a connection, whether an agent is up, and the program itself for the image of the containers ([`Supply`]).
//!
//! The image needs the agent built for the machine of the containers (Linux, the processor of the machine Docker
//! runs on), whatever the backend runs on. In this order, the first which works :
//!
//! 1. the program the settings name (`AM_SANDBOX_AGENT`, `--sandboxAgent`), when it is one for that machine;
//! 2. `am_agent` next to the program of the backend, as the releases of API Maker deliver it;
//! 3. one built before by this machine, kept in the folder of the backend's files;
//! 4. one built now with the `rustc` of this machine, when it has the target for that machine (half a second);
//! 5. one built inside Docker from the same source, once : an image of its own (`am/sandbox-agent:<hash>`) the
//!    images of the sandboxes copy it from. It needs the image of the compiler (`rust:1-alpine`) once.
//!
//! The program of a container is that launcher and nothing else ([`refusal`]) : it is linked statically and carries
//! no name of the sources of API Maker's core, where the server (`api_maker_be`) is linked dynamically and an agent
//! library carries that name (crate `am-build`). An image holds the launcher, the files of the runner of its runtime
//! and the agent library of its language : nothing of the server, nothing of the admin panel.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

use crate::Error;
use crate::docker::Docker;

pub use am_agent::{
    HOME, LAUNCH_FILE, Launch, MAX_FIRST_FRAME, PORT, SOCKET_FOLDER, SOCKET_NAME, SOCKET_VARIABLE, TOKEN_VARIABLE,
    WORK, open_frame,
};

/// The source of the agent : what is compiled for the machine of the containers when no program is given.
pub static SOURCE: &str = include_str!("../../am-agent/src/lib.rs");

/// The program which wraps [`SOURCE`] when it is compiled alone, as a module of its own.
const MAIN: &str =
    "#[path = \"agent.rs\"]\nmod agent;\n\nfn main() -> std::process::ExitCode {\n    agent::main()\n}\n";

/// The image the agent is compiled in, when it is compiled inside Docker.
pub const BUILDER_IMAGE: &str = "rust:1-alpine";

/// Whether an agent answers at an address : it is asked, and says that it is there. The port a container
/// publishes takes connections before anything listens behind it : only an answer counts.
pub async fn is_up(address: impl tokio::net::ToSocketAddrs, token: Option<&str>) -> bool {
    let asked = async { answers(TcpStream::connect(address).await.ok()?, token).await };
    matches!(tokio::time::timeout(Duration::from_secs(2), asked).await, Ok(Some(true)))
}

/// Whether an agent answers at its socket (the folder a sandbox was given for it is one of this machine too).
#[cfg(unix)]
pub async fn is_up_at(socket: &std::path::Path, token: Option<&str>) -> bool {
    let asked = async { answers(tokio::net::UnixStream::connect(socket).await.ok()?, token).await };
    matches!(tokio::time::timeout(Duration::from_secs(2), asked).await, Ok(Some(true)))
}

/// Asks what a connection reached whether it is an agent : `None` when it does not answer as one.
async fn answers(
    mut socket: impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
    token: Option<&str>,
) -> Option<bool> {
    socket.write_all(&am_agent::ping_frame(token)).await.ok()?;
    let mut length = [0_u8; 4];
    socket.read_exact(&mut length).await.ok()?;
    let mut frame = vec![0_u8; (u32::from_be_bytes(length) as usize).min(MAX_FIRST_FRAME)];
    socket.read_exact(&mut frame).await.ok()?;
    Some(frame == am_agent::PONG)
}

/// The machine of the containers : what Docker runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Machine {
    /// 64 bit ARM (`arm64`, `aarch64`).
    Arm64,
    /// 64 bit Intel or AMD (`amd64`, `x86_64`).
    Amd64,
}

impl Machine {
    /// The machine Docker names (`Arch` of its version : `arm64`, `amd64`, `aarch64`, `x86_64`).
    #[must_use]
    pub fn of_docker(arch: &str) -> Option<Self> {
        match arch {
            "arm64" | "aarch64" => Some(Self::Arm64),
            "amd64" | "x86_64" => Some(Self::Amd64),
            _ => None,
        }
    }

    /// The target of Rust for a static program of this machine.
    #[must_use]
    pub fn target(self) -> &'static str {
        match self {
            Self::Arm64 => "aarch64-unknown-linux-musl",
            Self::Amd64 => "x86_64-unknown-linux-musl",
        }
    }

    /// The number of the machine in the header of an ELF file.
    fn elf_machine(self) -> u16 {
        match self {
            Self::Arm64 => 183,
            Self::Amd64 => 62,
        }
    }

    /// Whether these bytes are a program of Linux for this machine (an ELF file of 64 bits, little endian).
    #[must_use]
    pub fn runs(self, program: &[u8]) -> bool {
        program.len() > 20
            && program.starts_with(b"\x7fELF")
            && program[4] == 2
            && program[5] == 1
            && u16::from_le_bytes([program[18], program[19]]) == self.elf_machine()
    }
}

/// The agent for the image of the sandboxes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Program {
    /// The program itself : it goes into the image.
    File(Arc<Vec<u8>>),
    /// An image which holds the program as `/agent` : the image of the sandboxes copies it from there.
    Image(String),
}

/// The library a runner loads for its agent, through the native package of its language. The core of API Maker is the
/// library of functions of C : the addon of Node-API is a thin door to it (crate `am-door`), so a runner whose library
/// is a door has the core next to it ([`CoreKind::is_door`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CoreKind {
    /// An addon of Node-API (crate `am-napi`) : Node.js, Bun and Deno.
    Napi,
    /// A library of functions of C (crate `am-ffi`), the core itself.
    Ffi,
}

impl CoreKind {
    /// Every kind.
    pub const ALL: [Self; 2] = [Self::Napi, Self::Ffi];

    /// Whether the library of this kind is a door to the core, which the runner needs next to it or named by
    /// [`CORE_VARIABLE`].
    #[must_use]
    pub const fn is_door(self) -> bool {
        !matches!(self, Self::Ffi)
    }

    /// The name of the file as a build of API Maker delivers it, next to the server.
    #[must_use]
    pub fn delivered(self) -> &'static str {
        match self {
            Self::Napi => "am_agent.node",
            Self::Ffi => "libam_agent.so",
        }
    }

    /// The name of the file in the folder of the runner : the runner loads it from there.
    #[must_use]
    pub fn file(self) -> &'static str {
        match self {
            Self::Napi => "agent.node",
            other => other.delivered(),
        }
    }

    /// The file of this kind which belongs to a file a server was named, or found, for the addon of Node-API : the
    /// file of this kind in a folder which was named, the file itself for the addon, else the file of this kind
    /// next to it.
    #[must_use]
    pub fn beside(self, named: &Path) -> PathBuf {
        if named.is_dir() {
            named.join(self.delivered())
        } else if self == Self::Napi {
            named.to_path_buf()
        } else {
            named.with_file_name(self.delivered())
        }
    }

    /// The name of the file of this kind as cargo builds it for the machine it runs on, next to the server it builds
    /// in the same folder : `libam_napi.dylib` on macOS, `libam_napi.so` on Linux, `am_napi.dll` on Windows.
    #[must_use]
    pub fn built(self) -> String {
        let name = match self {
            Self::Napi => "am_napi",
            Self::Ffi => "am_ffi",
        };
        format!("{}{name}{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX)
    }

    /// The variable of the environment of a runner which names the file of this kind it loads, in the place of the
    /// one next to it : what the runner of each language reads.
    #[must_use]
    pub fn variable(self) -> &'static str {
        match self {
            Self::Napi => "AM_AGENT_ADDON",
            Self::Ffi => CORE_VARIABLE,
        }
    }

    /// Whether the runner of this kind on this machine loads a file of this name as it is named : Node.js, Bun and Deno
    /// take an addon only from a file whose name ends with `.node`. A library of functions of C is loaded whatever its name.
    #[must_use]
    pub fn loads_as_named(self, file: &Path) -> bool {
        self.loads_as_named_on(file, std::env::consts::OS)
    }

    /// [`CoreKind::loads_as_named`] on a system, as Rust names it (`std::env::consts::OS`).
    fn loads_as_named_on(self, file: &Path, _os: &str) -> bool {
        let name = file.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        match self {
            Self::Napi => name.ends_with(".node"),
            Self::Ffi => true,
        }
    }

    /// The name a library of this kind is copied under for the runners of this machine, when it was found under a
    /// name its runner does not load ([`CoreKind::loads_as_named`]) : the one of the folder of a runner
    /// ([`CoreKind::file`]).
    #[must_use]
    pub fn native_file(self) -> &'static str {
        self.native_file_on(std::env::consts::OS)
    }

    /// [`CoreKind::native_file`] on a system, as Rust names it (`std::env::consts::OS`).
    fn native_file_on(self, _os: &str) -> &'static str {
        self.file()
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|kind| *kind == self).unwrap_or(0)
    }
}

/// The variable of the environment of a runner which names the library of the core, for a library which is a door to
/// it as for the runners which load the core themselves.
pub const CORE_VARIABLE: &str = "AM_AGENT_LIBRARY";

/// The bytes an image of the sandboxes is built with for its runner : the library of its kind, and the core next to it
/// when that library is a door ([`CoreKind::is_door`]).
#[derive(Debug, Clone, Copy)]
pub struct CoreBytes<'a> {
    /// What the runner loads.
    pub kind: CoreKind,
    /// The library of that kind.
    pub library: &'a [u8],
    /// The core, for a door.
    pub core: Option<&'a [u8]>,
}

/// One place per kind of core.
#[derive(Debug, Default)]
pub(crate) struct PerKind<T>([T; 2]);

impl<T> PerKind<T> {
    pub(crate) fn of(&self, kind: CoreKind) -> &T {
        &self.0[kind.index()]
    }
}

/// The core of API Maker for the images of the sandboxes of a runtime : the library its runner loads, built for the
/// machine of the containers.
#[derive(Clone, PartialEq, Eq)]
pub struct Core {
    /// The addon.
    pub bytes: Arc<Vec<u8>>,
    /// A name for what it holds : an image with another core is another image.
    pub digest: String,
}

impl std::fmt::Debug for Core {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Core").field("bytes", &self.bytes.len()).field("digest", &self.digest).finish()
    }
}

/// What the name of the sources of a program stands behind in its bytes (`am_build::MARKED`).
const BUILD_MARK: &[u8] = b"AM-BUILD-NAME:";

/// The name of the sources a program was built from, as its bytes carry it (crate `am-build`). `None` for a
/// program which carries none.
#[must_use]
pub fn build_of(program: &[u8]) -> Option<&str> {
    let mut from = 0;
    while let Some(at) = program[from..].windows(BUILD_MARK.len()).position(|window| window == BUILD_MARK) {
        let start = from + at + BUILD_MARK.len();
        let name = program.get(start..start + 16).filter(|name| name.iter().all(u8::is_ascii_hexdigit));
        if let (Some(name), Some(b':')) = (name, program.get(start + 16)) {
            return std::str::from_utf8(name).ok();
        }
        from = start;
    }
    None
}

impl Core {
    /// The core these bytes are, when they are one for the machine of the containers : a library of Linux for that
    /// machine.
    #[must_use]
    pub fn of(bytes: Vec<u8>, machine: Machine) -> Option<Self> {
        // An addon is a library : `ET_DYN` in the header of its file.
        let is_library = bytes.len() > 20 && u16::from_le_bytes([bytes[16], bytes[17]]) == 3;
        if !machine.runs(&bytes) || !is_library {
            return None;
        }
        Some(Self { digest: digest_of(&bytes), bytes: Arc::new(bytes) })
    }
}

/// The name [`Core::digest`] gives the bytes of a core.
pub(crate) fn digest_of(bytes: &[u8]) -> String {
    let mut hash = crate::docker::Fnv::default();
    hash.add(bytes);
    format!("{:016x}", hash.value())
}

/// Where the agent of the sandboxes comes from (see the module).
#[derive(Debug, Clone, Default)]
pub struct Supply {
    /// The program the settings name.
    pub named: Option<PathBuf>,
    /// The program next to the one of the backend.
    pub beside: Option<PathBuf>,
    /// The folder agents built by this machine are kept in.
    pub cache: PathBuf,
    /// The image the agent is compiled in inside Docker. [`BUILDER_IMAGE`] when empty.
    pub builder: String,
}

/// Why these bytes can not be the agent of the containers of `machine`, in a few words : `None` when they can.
///
/// The agent is the launcher `am_agent`, a program of Linux for the machine of the containers, linked statically so
/// that it starts in the image of any runtime (musl, as every way of [`Supply`] builds it), which depends on the
/// standard library alone. An agent library carries the name of the sources of API Maker's core ([`build_of`]), and
/// the server (`api_maker_be`) is linked dynamically against the C library of its system : a container runs neither.
#[must_use]
pub fn refusal(program: &[u8], machine: Machine) -> Option<&'static str> {
    if !machine.runs(program) {
        Some("no program of Linux for the machine of the containers")
    } else if build_of(program).is_some() {
        Some("an agent library (it carries the name of its sources), not the launcher am_agent")
    } else if asks_for_interpreter(program) {
        Some("linked dynamically, as the server api_maker_be is : the launcher am_agent is linked statically")
    } else {
        None
    }
}

/// `N` bytes of a program from `at`, when it has them.
fn bytes_at<const N: usize>(program: &[u8], at: usize) -> Option<[u8; N]> {
    program.get(at..at.checked_add(N)?)?.try_into().ok()
}

/// Whether a program of Linux (ELF of 64 bits, little endian : [`Machine::runs`]) asks for an interpreter, a program
/// header of the type `PT_INTERP` : it is linked dynamically, and needs the loader and the C library of the system it
/// runs on. A program linked statically, and a library, have none.
fn asks_for_interpreter(program: &[u8]) -> bool {
    /// The type of the program header which names the interpreter.
    const PT_INTERP: u32 = 3;
    let found = || -> Option<bool> {
        // `e_phoff`, `e_phentsize` and `e_phnum` of the header of the file.
        let first = usize::try_from(u64::from_le_bytes(bytes_at(program, 32)?)).ok()?;
        let size = usize::from(u16::from_le_bytes(bytes_at(program, 54)?));
        let count = usize::from(u16::from_le_bytes(bytes_at(program, 56)?));
        Some((0..count).any(|index| {
            let at = index.checked_mul(size).and_then(|offset| offset.checked_add(first));
            at.and_then(|at| bytes_at(program, at)).map(u32::from_le_bytes) == Some(PT_INTERP)
        }))
    };
    found().unwrap_or(false)
}

/// The hash of the source of the agent : a program built from another source is another one.
#[must_use]
pub fn source_hash() -> String {
    let mut hash = crate::docker::Fnv::default();
    hash.add(SOURCE.as_bytes());
    hash.add(MAIN.as_bytes());
    format!("{:016x}", hash.value())
}

impl Supply {
    /// The agent for the machine of the containers of `docker` : the first of the module's list which works.
    ///
    /// # Errors
    ///
    /// When the machine of Docker can not be asked, or no agent can be found or built for it.
    pub async fn program(&self, docker: &Docker) -> Result<Program, Error> {
        let machine = docker.machine().await?;
        // A program which is named and can not be used is said; one next to the backend is often not there.
        for (path, named) in [(&self.named, true), (&self.beside, false)] {
            let Some(path) = path else { continue };
            match std::fs::read(path) {
                Ok(bytes) => match refusal(&bytes, machine) {
                    None => return Ok(Program::File(Arc::new(bytes))),
                    // Next to a backend built for macOS is an agent for macOS : of no use in a container.
                    Some(why) if !named => tracing::debug!(
                        path = %path.display(),
                        why,
                        "the program next to the backend is not the agent of the containers"
                    ),
                    Some(why) => tracing::warn!(
                        path = %path.display(),
                        target = machine.target(),
                        why,
                        "the agent the settings name can not be the program of the containers : it is not used"
                    ),
                },
                Err(error) if named => {
                    tracing::warn!(path = %path.display(), %error, "the agent the settings name can not be read");
                }
                Err(_) => {}
            }
        }
        let built = self.cache.join(format!("{}-{}", machine.target(), source_hash())).join("am_agent");
        if let Ok(bytes) = std::fs::read(&built)
            && refusal(&bytes, machine).is_none()
        {
            return Ok(Program::File(Arc::new(bytes)));
        }
        match compile_here(machine, &built).await {
            Ok(bytes) => {
                tracing::info!(target = machine.target(), "the agent of the sandboxes was built on this machine");
                return Ok(Program::File(Arc::new(bytes)));
            }
            Err(why) => tracing::debug!(why, "the agent of the sandboxes can not be built on this machine"),
        }
        let builder = if self.builder.is_empty() { BUILDER_IMAGE } else { self.builder.as_str() };
        compile_in_docker(docker, builder).await.map(Program::Image)
    }
}

/// The `rustc` of this machine : the one on the path, else the one rustup installs.
fn rustc() -> PathBuf {
    let installed = std::env::var_os("HOME").map(|home| Path::new(&home).join(".cargo/bin/rustc"));
    match installed {
        Some(installed) if which("rustc").is_none() && installed.is_file() => installed,
        _ => PathBuf::from("rustc"),
    }
}

/// A program of the path, when it is there.
fn which(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|folder| folder.join(program)).find(|candidate| candidate.is_file())
}

/// Builds the agent with the compiler of this machine, for the machine of the containers, into `to`. Gives the
/// program, or why it could not be built.
async fn compile_here(machine: Machine, to: &Path) -> Result<Vec<u8>, String> {
    let rustc = rustc();
    let sysroot = tokio::process::Command::new(&rustc)
        .arg("--print")
        .arg("sysroot")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .await
        .map_err(|error| format!("no rustc : {error}"))?;
    let sysroot = PathBuf::from(String::from_utf8_lossy(&sysroot.stdout).trim());
    if !sysroot.join("lib/rustlib").join(machine.target()).is_dir() {
        return Err(format!("rustc has no target {}", machine.target()));
    }
    let folder = to.parent().ok_or("no folder")?;
    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    std::fs::write(folder.join("agent.rs"), SOURCE).map_err(|error| error.to_string())?;
    std::fs::write(folder.join("main.rs"), MAIN).map_err(|error| error.to_string())?;
    // Built under another name, and moved once it is whole : another process may be reading the one before.
    let building = folder.join(format!("am_agent.{}", uuid::Uuid::new_v4().simple()));
    let compiled = tokio::process::Command::new(&rustc)
        .args(["--edition", "2024", "--target", machine.target(), "-C", "linker=rust-lld", "-C", "opt-level=s"])
        .args(["-C", "strip=symbols", "-C", "panic=abort", "-A", "warnings", "-o"])
        .arg(&building)
        .arg(folder.join("main.rs"))
        .stdin(std::process::Stdio::null())
        .output()
        .await
        .map_err(|error| error.to_string())?;
    if !compiled.status.success() {
        let _ = std::fs::remove_file(&building);
        return Err(String::from_utf8_lossy(&compiled.stderr).into_owned());
    }
    std::fs::rename(&building, to).map_err(|error| error.to_string())?;
    let bytes = std::fs::read(to).map_err(|error| error.to_string())?;
    if machine.runs(&bytes) { Ok(bytes) } else { Err("the program built is no agent for the machine".to_owned()) }
}

/// The name of the image the agent is built into inside Docker.
#[must_use]
pub fn image_name(builder: &str) -> String {
    let mut hash = crate::docker::Fnv::default();
    hash.add(source_hash().as_bytes());
    hash.add(builder.as_bytes());
    format!("am/sandbox-agent:{:016x}", hash.value())
}

/// Builds the agent inside Docker, into an image of its own, when that image is not there yet. Gives its name.
async fn compile_in_docker(docker: &Docker, builder: &str) -> Result<String, Error> {
    let name = image_name(builder);
    if docker.has_image(&name).await? {
        return Ok(name);
    }
    tracing::info!(image = %name, builder, "building the agent of the sandboxes inside Docker (once)");
    let dockerfile = format!(
        "FROM {builder} AS build\nWORKDIR /src\nCOPY agent.rs main.rs ./\n\
         RUN rustc --edition 2024 -C opt-level=s -C strip=symbols -C panic=abort -A warnings -o /agent main.rs\n\
         FROM scratch\nCOPY --from=build /agent /agent\n"
    );
    let context: [(&str, &[u8], u32); 3] = [
        ("Dockerfile", dockerfile.as_bytes(), 0o644),
        ("agent.rs", SOURCE.as_bytes(), 0o644),
        ("main.rs", MAIN.as_bytes(), 0o644),
    ];
    let (built, log) = docker.build(&name, &context).await;
    if let Err(error) = built {
        tracing::error!(%error, log = %log, "the agent of the sandboxes could not be built inside Docker");
        return Err(error);
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_one_for_the_machine_of_the_containers_by_its_header() {
        let mut arm = vec![0_u8; 64];
        arm[..4].copy_from_slice(b"\x7fELF");
        arm[4] = 2;
        arm[5] = 1;
        arm[18..20].copy_from_slice(&183_u16.to_le_bytes());
        assert!(Machine::Arm64.runs(&arm));
        assert!(!Machine::Amd64.runs(&arm));
        let mut intel = arm.clone();
        intel[18..20].copy_from_slice(&62_u16.to_le_bytes());
        assert!(Machine::Amd64.runs(&intel));
        // A program of macOS (Mach-O), one of 32 bits, nothing.
        assert!(!Machine::Arm64.runs(&[0xcf, 0xfa, 0xed, 0xfe, 0x0c, 0, 0, 1, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0]));
        let mut small = arm.clone();
        small[4] = 1;
        assert!(!Machine::Arm64.runs(&small));
        assert!(!Machine::Arm64.runs(b""));
    }

    /// A program of Linux for 64 bit ARM whose program headers are of these types (`PT_LOAD` 1, `PT_INTERP` 3,
    /// `PT_NOTE` 4), as a linker lays them out : 56 bytes each, right after the header of the file.
    fn elf_with_headers(types: &[u32]) -> Vec<u8> {
        let mut program = vec![0_u8; 64 + 56 * types.len()];
        program[..4].copy_from_slice(b"\x7fELF");
        program[4] = 2;
        program[5] = 1;
        program[16..18].copy_from_slice(&2_u16.to_le_bytes());
        program[18..20].copy_from_slice(&183_u16.to_le_bytes());
        program[32..40].copy_from_slice(&64_u64.to_le_bytes());
        program[54..56].copy_from_slice(&56_u16.to_le_bytes());
        program[56..58].copy_from_slice(&u16::try_from(types.len()).unwrap_or(0).to_le_bytes());
        for (index, kind) in types.iter().enumerate() {
            let at = 64 + 56 * index;
            program[at..at + 4].copy_from_slice(&kind.to_le_bytes());
        }
        program
    }

    #[test]
    fn the_program_of_a_container_is_the_launcher_never_the_server_or_a_library() {
        // The launcher : linked statically, no interpreter, no name of the sources of the core.
        let mut launcher = elf_with_headers(&[1, 1, 4]);
        launcher.extend_from_slice(b"AM_SANDBOX_TOKEN /opt/am/runners launch");
        assert_eq!(refusal(&launcher, Machine::Arm64), None);
        // The server : linked dynamically, it names the loader of its system.
        let mut server = elf_with_headers(&[6, 3, 1, 1, 2, 4]);
        server.extend_from_slice(b"/lib/ld-linux-aarch64.so.1\0");
        let refused = refusal(&server, Machine::Arm64).unwrap_or_default();
        assert!(refused.contains("linked dynamically") && refused.contains("api_maker_be"), "{refused}");
        // An agent library carries the name of its sources.
        let mut library = elf_with_headers(&[1, 1, 2]);
        library.extend_from_slice(b"..AM-BUILD-NAME:0123456789abcdef:..");
        let refused = refusal(&library, Machine::Arm64).unwrap_or_default();
        assert!(refused.contains("agent library") && refused.contains("not the launcher am_agent"), "{refused}");
        // A program for another machine is refused for that first.
        let refused = refusal(&launcher, Machine::Amd64).unwrap_or_default();
        assert!(refused.contains("no program of Linux for the machine"), "{refused}");
        assert!(refusal(b"", Machine::Arm64).is_some());
        // What only looks like the mark is no name of sources : the launcher stays usable.
        let mut near = launcher.clone();
        near.extend_from_slice(b"AM-BUILD-NAME:not hex at all!!!!:");
        assert_eq!(refusal(&near, Machine::Arm64), None);
        // Program headers which are not all in the file, or which lie about where they are, name no interpreter.
        let mut cut = elf_with_headers(&[1, 3]);
        cut.truncate(64 + 56 + 2);
        assert_eq!(refusal(&cut, Machine::Arm64), None);
        let mut far = elf_with_headers(&[3]);
        far[32..40].copy_from_slice(&u64::MAX.to_le_bytes());
        assert_eq!(refusal(&far, Machine::Arm64), None);
        far[32..40].copy_from_slice(&64_u64.to_le_bytes());
        far[54..56].copy_from_slice(&u16::MAX.to_le_bytes());
        far[56..58].copy_from_slice(&u16::MAX.to_le_bytes());
        assert_eq!(
            refusal(&far, Machine::Arm64).map(|why| why.contains("dynamically")),
            Some(true),
            "the first one is read"
        );
    }

    #[test]
    fn docker_names_its_machine_in_two_ways() {
        assert_eq!(Machine::of_docker("arm64"), Some(Machine::Arm64));
        assert_eq!(Machine::of_docker("aarch64"), Some(Machine::Arm64));
        assert_eq!(Machine::of_docker("amd64"), Some(Machine::Amd64));
        assert_eq!(Machine::of_docker("x86_64"), Some(Machine::Amd64));
        assert_eq!(Machine::of_docker("s390x"), None);
        assert_eq!(Machine::Amd64.target(), "x86_64-unknown-linux-musl");
    }

    #[test]
    fn each_kind_of_core_is_a_file_of_its_own() {
        // Next to the server, as a release delivers them, and in the folder of the runner which loads them.
        let delivered: Vec<&str> = CoreKind::ALL.iter().map(|kind| kind.delivered()).collect();
        assert_eq!(delivered, ["am_agent.node", "libam_agent.so"]);
        let loaded: Vec<&str> = CoreKind::ALL.iter().map(|kind| kind.file()).collect();
        assert_eq!(loaded, ["agent.node", "libam_agent.so"]);
        // No two kinds share a file, in either place : a runner never loads the library of another language.
        for names in [&delivered, &loaded] {
            let mut different = names.clone();
            different.sort_unstable();
            different.dedup();
            assert_eq!(different.len(), CoreKind::ALL.len());
        }
        // The core is loaded by its whole name.
        let core = CoreKind::Ffi.file();
        assert!(core.starts_with("lib") && core.ends_with(".so"), "{core}");
    }

    #[test]
    fn the_cores_are_found_from_the_file_or_the_folder_a_server_names() {
        let folder = std::env::temp_dir().join(format!("am-sandbox-cores-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&folder).expect("a folder");
        // A folder which is named : every kind is the file of its name in it.
        for kind in CoreKind::ALL {
            assert_eq!(kind.beside(&folder), folder.join(kind.delivered()), "{kind:?}");
        }
        // The addon of Node-API which is named, under any name : it is the addon, and the others are next to it.
        let addon = folder.join("my-addon.node");
        std::fs::write(&addon, b"addon").expect("a file");
        assert_eq!(CoreKind::Napi.beside(&addon), addon);
        assert_eq!(CoreKind::Ffi.beside(&addon), folder.join("libam_agent.so"));
        // A file which is not there yet is taken for a file : the others are looked for next to it.
        let missing = folder.join("later").join("am_agent.node");
        assert_eq!(CoreKind::Napi.beside(&missing), missing);
        assert_eq!(CoreKind::Ffi.beside(&missing), folder.join("later").join("libam_agent.so"));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_runner_of_this_machine_is_told_its_library_by_the_variable_its_language_reads() {
        // What the runner of JavaScript reads.
        let variables: Vec<&str> = CoreKind::ALL.iter().map(|kind| kind.variable()).collect();
        assert_eq!(variables, ["AM_AGENT_ADDON", "AM_AGENT_LIBRARY"]);
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let text = std::fs::read_to_string(assets.join("javascript/runner.js")).expect("the runner");
        assert!(text.contains("process.env.AM_AGENT_ADDON"), "runner.js reads AM_AGENT_ADDON");

        // Cargo names the libraries after their crates, as the machine names a library.
        let (prefix, suffix) = (std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
        let built: Vec<String> = CoreKind::ALL.iter().map(|kind| kind.built()).collect();
        assert_eq!(built, ["am_napi", "am_ffi"].map(|name| format!("{prefix}{name}{suffix}")));

        // Node.js, Bun and Deno load an addon only from a `.node` : a library of another name is copied for them. The
        // functions of C load a library of any name.
        for os in ["linux", "macos"] {
            for (kind, name, as_named) in [
                (CoreKind::Napi, "am_agent.node", true),
                (CoreKind::Napi, "agent.node", true),
                (CoreKind::Napi, "libam_napi.dylib", false),
                (CoreKind::Napi, "libam_napi.so", false),
                (CoreKind::Ffi, "libam_ffi.dylib", true),
                (CoreKind::Ffi, "libam_agent.so", true),
            ] {
                assert_eq!(kind.loads_as_named_on(&Path::new("/x").join(name), os), as_named, "{os} {kind:?} {name}");
            }
            // What is taken under its own name stays so in the folder of a runner.
            for kind in CoreKind::ALL {
                assert!(kind.loads_as_named_on(Path::new(kind.file()), os), "{os} {kind:?}");
                assert!(kind.loads_as_named_on(Path::new(kind.delivered()), os), "{os} {kind:?}");
            }
        }
        // On Windows too.
        for (kind, name, as_named) in [
            (CoreKind::Napi, "agent.node", true),
            (CoreKind::Napi, "am_napi.dll", false),
            (CoreKind::Ffi, "am_ffi.dll", true),
        ] {
            let path = Path::new("/x").join(name);
            assert_eq!(kind.loads_as_named_on(&path, "windows"), as_named, "windows {kind:?} {name}");
        }
        // A library copied for the runners of a machine has a name they load there : the one of the folder of a
        // runner.
        for os in ["linux", "macos", "windows"] {
            for kind in CoreKind::ALL {
                assert!(kind.loads_as_named_on(Path::new(kind.native_file_on(os)), os), "{os} {kind:?}");
            }
        }
        assert_eq!(CoreKind::Napi.native_file_on("windows"), "agent.node");
    }

    #[test]
    fn each_kind_of_core_has_a_place_of_its_own() {
        let places: PerKind<std::sync::atomic::AtomicUsize> = PerKind::default();
        for (number, kind) in CoreKind::ALL.into_iter().enumerate() {
            places.of(kind).store(number + 1, std::sync::atomic::Ordering::Relaxed);
        }
        let kept: Vec<usize> =
            CoreKind::ALL.into_iter().map(|kind| places.of(kind).load(std::sync::atomic::Ordering::Relaxed)).collect();
        assert_eq!(kept, [1, 2]);
    }

    #[test]
    fn the_sources_a_library_was_built_from_are_read_from_its_bytes() {
        let mut program = vec![0_u8; 40];
        program.extend_from_slice(b"AM-BUILD-NAME:0123456789abcdef:");
        program.extend_from_slice(&[7_u8; 40]);
        assert_eq!(build_of(&program), Some("0123456789abcdef"));
        // What only looks like the mark is passed over : a name which is too short, which is no number, which does
        // not end, and the mark alone at the end of the file.
        for other in [
            &b"AM-BUILD-NAME:0123456789abcde:"[..],
            b"AM-BUILD-NAME:0123456789abcdeg:",
            b"AM-BUILD-NAME:0123456789abcdef",
            b"AM-BUILD-NAME:0123456789abcdefX",
            b"AM-BUILD-NAME:",
            b"am-build-name:0123456789abcdef:",
            b"",
        ] {
            assert_eq!(build_of(other), None, "{}", String::from_utf8_lossy(other));
        }
        // The first mark which holds a name is the one : what stands before it is read past.
        let mut twice = b"AM-BUILD-NAME:not a name here:..AM-BUILD-NAME:".to_vec();
        twice.extend_from_slice(b"AM-BUILD-NAME:fedcba9876543210:AM-BUILD-NAME:0000000000000000:");
        assert_eq!(build_of(&twice), Some("fedcba9876543210"));
        // What a core is shown as says how big it is, never its bytes.
        let core = Core { bytes: Arc::new(vec![1, 2, 3]), digest: "abc".to_owned() };
        assert_eq!(format!("{core:?}"), r#"Core { bytes: 3, digest: "abc" }"#);
    }

    #[test]
    fn the_image_of_the_agent_is_named_after_its_source_and_its_compiler() {
        let name = image_name(BUILDER_IMAGE);
        assert!(name.starts_with("am/sandbox-agent:"), "{name}");
        assert_eq!(name, image_name(BUILDER_IMAGE));
        assert_ne!(name, image_name("rust:1.90-alpine"));
        assert_eq!(source_hash().len(), 16);
    }
}
