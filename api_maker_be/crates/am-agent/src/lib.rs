//! The agent of a sandbox : the one program of API Maker inside the container of an account.
//!
//! The backend connects to the port of the agent once per runner it wants. A backend on the machine of the
//! containers connects to the socket of the agent instead (`AM_SANDBOX_SOCKET` : a Unix socket in a folder the backend
//! made for this sandbox alone and bound into it) : the frames of its runners then pass through no network at all.
//! The first frame of a connection says what it is for, whichever way it came :
//!
//! | First frame | Answer |
//! |---|---|
//! | `{"t":"ping","token":…}` | `{"t":"pong"}`, then the connection closes : the backend learns that the sandbox is up (the port a container publishes takes connections before anything listens behind it). |
//! | `{"t":"open","runtime":…,"token":…}` | Nothing : the agent starts the runner of that runtime and gives it the connection as its standard input and output. From then on the backend talks to the runner. |
//! | anything else | `{"t":"refused","message":…}`, then the connection closes. |
//!
//! A frame is 4 bytes (the length, big endian) and that many bytes of UTF-8 JSON. The token is the one the
//! container was started with (`AM_SANDBOX_TOKEN`) : nothing but the backend which started the container can open
//! a runner in it, also not code in the container of another account. The program of a container does not start
//! without one ([`without_token`]) : an agent which was not told its token would serve whoever reaches its port.
//!
//! How the runner of a runtime is started is written in the file `launch` of the folder of that runtime
//! (below `/opt/am/runners`), one line each : `program <path>`, `arg <text>`, `env <NAME>=<value>`; `{dir}` in a
//! line is the folder of the runtime, `{work}` the folder the runners work in ([`Launch`]). So the agent knows
//! no runtime : whatever the image holds, it can start.
//!
//! The agent watches the connection while the runner works : once the backend hung up the runner is ended, even
//! one whose code is stuck and never reads the end of its input; once the runner ended the connection is closed.
//! The agent itself ends when the backend is gone : when its last connection closed, or when none came in time.
//! A container never outlives the backend it was started for.
//!
//! This crate uses the standard library alone, on purpose : the backend compiles this file with `rustc` inside a
//! container (`am_sandbox::docker`), for the machine of the containers, wherever the backend itself runs.

// The locks of the workspace are the ones of `parking_lot` (clippy.toml) : this file has the standard library alone.
#![allow(clippy::disallowed_types, reason = "the standard library alone, as said above : its `Mutex`")]

use std::io::{self, BufRead as _, BufReader, Write as _};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The port the agent listens on inside its container.
pub const PORT: u16 = 4632;
/// Where the files of the runners are in the image of the containers : a folder per runtime.
pub const HOME: &str = "/opt/am/runners";
/// The folder the runners work in inside a container : the packages of the account are installed there.
pub const WORK: &str = "/opt/am/work";
/// The variable of the environment of a container which holds its token.
pub const TOKEN_VARIABLE: &str = "AM_SANDBOX_TOKEN";
/// The variable of the environment which lets the program of a container serve without a token (`1`) : every
/// connection is then served, whoever makes it. For who works on the agent itself, on a machine of its own.
pub const NO_TOKEN_VARIABLE: &str = "AM_SANDBOX_NO_TOKEN";
/// The variable of the environment of a container which names the socket the agent listens on beside its port.
pub const SOCKET_VARIABLE: &str = "AM_SANDBOX_SOCKET";
/// Where a container finds the folder the backend made for its socket : the folder is bound there.
pub const SOCKET_FOLDER: &str = "/run/am";
/// The name of the socket in that folder. (Short : the whole path of a Unix socket is at most about a hundred bytes.)
pub const SOCKET_NAME: &str = "s";
/// The name of the file which says how the runner of a runtime starts.
pub const LAUNCH_FILE: &str = "launch";
/// How long a connection which was refused is still read, at most, before it is closed.
const REFUSED_PATIENCE: Duration = Duration::from_secs(2);
/// The first frame of a connection is at most this long.
pub const MAX_FIRST_FRAME: usize = 4096;

/// How long a connection may take to send its first frame.
const FIRST_FRAME_PATIENCE: Duration = Duration::from_secs(10);
/// How often the agent looks whether a runner ended, and whether the agent is still needed.
const LOOK_EVERY: Duration = Duration::from_millis(100);

/// How the agent is started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// The address it listens on.
    pub address: SocketAddr,
    /// The Unix socket it listens on beside that address, when the backend made a folder for it : a backend on the
    /// machine of the containers reaches the agent there, past the network of the containers. An agent which can
    /// not listen there says so and serves its port alone.
    pub socket: Option<PathBuf>,
    /// The folder the runners are below, a folder per runtime.
    pub home: PathBuf,
    /// The folder the runners work in. The one of the agent when absent, or when it is not there.
    pub work: Option<PathBuf>,
    /// What the first frame of a connection has to carry. Without one, every connection is served.
    pub token: Option<String>,
    /// How long the agent waits for its first runner.
    pub wait_for_first: Duration,
    /// How long the agent stays once its last connection closed : the backend may be opening the next one.
    pub linger: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            address: SocketAddr::from((Ipv4Addr::UNSPECIFIED, PORT)),
            socket: None,
            home: PathBuf::from(HOME),
            work: Some(PathBuf::from(WORK)),
            token: None,
            wait_for_first: Duration::from_secs(120),
            linger: Duration::from_secs(2),
        }
    }
}

impl Options {
    /// The options of a container : the defaults, with what the environment says (`AM_SANDBOX_PORT`,
    /// `AM_SANDBOX_SOCKET`, `AM_SANDBOX_HOME`, `AM_SANDBOX_WORK`, `AM_SANDBOX_TOKEN`).
    #[must_use]
    pub fn from_env() -> Self {
        let mut options = Self::default();
        let variable = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
        if let Some(port) = variable("AM_SANDBOX_PORT").and_then(|port| port.parse::<u16>().ok()) {
            options.address.set_port(port);
        }
        options.socket = variable(SOCKET_VARIABLE).map(PathBuf::from);
        if let Some(home) = variable("AM_SANDBOX_HOME") {
            options.home = PathBuf::from(home);
        }
        if let Some(work) = variable("AM_SANDBOX_WORK") {
            options.work = Some(PathBuf::from(work));
        }
        options.token = variable(TOKEN_VARIABLE);
        options
    }
}

/// What the first frame of a connection asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// Whether the agent is there.
    Ping,
    /// The runner of this runtime.
    Open(String),
}

/// A message as a frame : its length, then the message.
#[must_use]
pub fn framed(message: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(message.len() + 4);
    frame.extend_from_slice(&u32::try_from(message.len()).unwrap_or(u32::MAX).to_be_bytes());
    frame.extend_from_slice(message);
    frame
}

/// The frame which asks whether an agent is there.
#[must_use]
pub fn ping_frame(token: Option<&str>) -> Vec<u8> {
    let mut message = String::from(r#"{"t":"ping""#);
    if let Some(token) = token {
        message.push_str(r#","token":"#);
        json_string(&mut message, token);
    }
    message.push('}');
    framed(message.as_bytes())
}

/// The frame which opens a connection for the runner of a runtime.
#[must_use]
pub fn open_frame(runtime: &str, token: Option<&str>) -> Vec<u8> {
    let mut message = String::from(r#"{"t":"open","runtime":"#);
    json_string(&mut message, runtime);
    if let Some(token) = token {
        message.push_str(r#","token":"#);
        json_string(&mut message, token);
    }
    message.push('}');
    framed(message.as_bytes())
}

/// What an agent answers a ping with, without its length.
pub const PONG: &[u8] = br#"{"t":"pong"}"#;

/// What the first frame of a connection asks for, when it carries the token the agent expects.
///
/// # Errors
///
/// What the agent answers a frame it does not serve with.
pub fn asked(frame: &[u8], token: Option<&str>) -> Result<Asked, String> {
    let refused = || "The first frame of a connection must say which runner it is for.".to_owned();
    let text = std::str::from_utf8(frame).map_err(|_| refused())?;
    let fields = flat_object(text).ok_or_else(refused)?;
    let field = |name: &str| fields.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str());
    // An empty token is the token of nobody : a frame which says an empty one does not carry it.
    if let Some(expected) = token
        && (expected.is_empty() || !field("token").is_some_and(|given| same_text(given, expected)))
    {
        return Err("This connection is not from the backend which started the sandbox.".to_owned());
    }
    match field("t") {
        Some("ping") => Ok(Asked::Ping),
        Some("open") => {
            let runtime = field("runtime").unwrap_or_default();
            if is_runtime_name(runtime) {
                Ok(Asked::Open(runtime.to_owned()))
            } else {
                Err(format!("'{runtime}' is no name of a runtime."))
            }
        }
        _ => Err(refused()),
    }
}

/// Whether a text can name the folder of a runtime : nothing which reaches another folder.
fn is_runtime_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && !name.starts_with('.')
        && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_.".contains(&byte))
}

/// Two texts are the same, compared in a time which does not say where they differ.
fn same_text(given: &str, expected: &str) -> bool {
    let (given, expected) = (given.as_bytes(), expected.as_bytes());
    if given.len() != expected.len() {
        return false;
    }
    given.iter().zip(expected).fold(0_u8, |differs, (a, b)| differs | (a ^ b)) == 0
}

/// The fields of a JSON object whose values are all texts, in their order. `None` for anything else.
fn flat_object(text: &str) -> Option<Vec<(String, String)>> {
    let mut chars = text.chars().peekable();
    let skip_spaces = |chars: &mut std::iter::Peekable<std::str::Chars<'_>>| {
        while chars.next_if(|letter| matches!(letter, ' ' | '\t' | '\n' | '\r')).is_some() {}
    };
    skip_spaces(&mut chars);
    if chars.next()? != '{' {
        return None;
    }
    let mut fields = Vec::new();
    skip_spaces(&mut chars);
    if chars.next_if_eq(&'}').is_none() {
        loop {
            skip_spaces(&mut chars);
            let key = json_text(&mut chars)?;
            skip_spaces(&mut chars);
            if chars.next()? != ':' {
                return None;
            }
            skip_spaces(&mut chars);
            let value = json_text(&mut chars)?;
            fields.push((key, value));
            skip_spaces(&mut chars);
            match chars.next()? {
                ',' => {}
                '}' => break,
                _ => return None,
            }
        }
    }
    skip_spaces(&mut chars);
    chars.next().is_none().then_some(fields)
}

/// A JSON string, from its opening quote on.
fn json_text(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<String> {
    if chars.next()? != '"' {
        return None;
    }
    let mut text = String::new();
    loop {
        match chars.next()? {
            '"' => return Some(text),
            '\\' => match chars.next()? {
                '"' => text.push('"'),
                '\\' => text.push('\\'),
                '/' => text.push('/'),
                'b' => text.push('\u{8}'),
                'f' => text.push('\u{c}'),
                'n' => text.push('\n'),
                'r' => text.push('\r'),
                't' => text.push('\t'),
                'u' => {
                    let unit = hex_unit(chars)?;
                    let letter = if (0xD800..0xDC00).contains(&unit) {
                        // A pair of units for a letter beyond the first plane.
                        if chars.next()? != '\\' || chars.next()? != 'u' {
                            return None;
                        }
                        let low = hex_unit(chars)?;
                        if !(0xDC00..0xE000).contains(&low) {
                            return None;
                        }
                        char::from_u32(0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00))?
                    } else {
                        char::from_u32(unit)?
                    };
                    text.push(letter);
                }
                _ => return None,
            },
            letter if u32::from(letter) < 0x20 => return None,
            letter => text.push(letter),
        }
    }
}

/// Four hexadecimal digits.
fn hex_unit(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<u32> {
    let mut unit = 0;
    for _ in 0..4 {
        unit = unit * 16 + chars.next()?.to_digit(16)?;
    }
    Some(unit)
}

/// Appends a text as a JSON string.
fn json_string(out: &mut String, text: &str) {
    out.push('"');
    for letter in text.chars() {
        match letter {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            letter if u32::from(letter) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(letter))),
            letter => out.push(letter),
        }
    }
    out.push('"');
}

/// How the runner of a runtime starts : what the file `launch` of its folder says.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Launch {
    /// The program.
    pub program: String,
    /// Its arguments.
    pub args: Vec<String>,
    /// Variables of its environment, next to the ones it inherits.
    pub env: Vec<(String, String)>,
}

impl Launch {
    /// Reads the text of a launch file. `{dir}` stands for `dir` and `{work}` for `work` in every line.
    ///
    /// # Errors
    ///
    /// A line which is none of `program`, `arg`, `env` or a comment, an `env` line without `=`, a file without
    /// its program.
    pub fn parse(text: &str, dir: &str, work: &str) -> Result<Self, String> {
        let mut launch = Self::default();
        for line in text.lines().map(str::trim_end).filter(|line| !line.trim().is_empty()) {
            if line.trim_start().starts_with('#') {
                continue;
            }
            let (kind, rest) = line.split_once(' ').unwrap_or((line, ""));
            let rest = rest.replace("{dir}", dir).replace("{work}", work);
            match kind {
                "program" => launch.program = rest,
                "arg" => launch.args.push(rest),
                "env" => {
                    let (name, value) =
                        rest.split_once('=').ok_or_else(|| format!("The line '{line}' names no value."))?;
                    launch.env.push((name.to_owned(), value.to_owned()));
                }
                _ => return Err(format!("The launch file has a line it can not read : '{line}'.")),
            }
        }
        if launch.program.is_empty() {
            return Err("The launch file names no program.".to_owned());
        }
        Ok(launch)
    }

    /// The text of the launch file of this command : [`Launch::parse`] reads it back.
    #[must_use]
    pub fn write(&self) -> String {
        let mut text = format!("program {}\n", self.program);
        for arg in &self.args {
            text.push_str(&format!("arg {arg}\n"));
        }
        for (name, value) in &self.env {
            text.push_str(&format!("env {name}={value}\n"));
        }
        text
    }
}

/// What the agent says : the log of its container.
fn say(text: &str) {
    let mut stderr = io::stderr().lock();
    let _ = stderr.write_all(text.as_bytes());
    let _ = stderr.write_all(b"\n");
}

/// The connections of an agent, and whether it is still needed.
#[derive(Debug)]
struct State {
    open: AtomicUsize,
    /// A runner was asked for : the backend found the sandbox. A ping does not count.
    served: AtomicBool,
    /// When the last connection closed, or when the agent started.
    since: Mutex<Instant>,
    /// The agent is ending : connections are not served any more.
    ending: AtomicBool,
}

impl State {
    fn opened(&self) {
        self.open.fetch_add(1, Ordering::AcqRel);
    }

    fn closed(&self) {
        *self.since.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
        self.open.fetch_sub(1, Ordering::AcqRel);
    }

    /// Without a connection for a while, the backend is gone.
    fn is_over(&self, options: &Options) -> bool {
        if self.open.load(Ordering::Acquire) > 0 {
            return false;
        }
        let idle = self.since.lock().unwrap_or_else(PoisonError::into_inner).elapsed();
        idle >= if self.served.load(Ordering::Acquire) { options.linger } else { options.wait_for_first }
    }
}

/// A bound agent.
#[derive(Debug)]
pub struct Agent {
    listener: TcpListener,
    /// The socket it listens on beside its port, and where that is.
    #[cfg(unix)]
    beside: Option<(UnixListener, PathBuf)>,
    options: Options,
    state: Arc<State>,
}

/// What wakes the listeners of an agent, so that they see that it is ending : a connection of its own to each.
#[derive(Debug, Clone)]
struct Wake {
    port: Option<SocketAddr>,
    #[cfg(unix)]
    socket: Option<PathBuf>,
}

impl Wake {
    fn now(&self) {
        if let Some(address) = self.port {
            let _ = TcpStream::connect_timeout(&address, Duration::from_secs(1));
        }
        #[cfg(unix)]
        if let Some(path) = &self.socket {
            let _ = UnixStream::connect(path);
        }
    }
}

/// Ends an agent from outside, as if its container was removed : its runners are killed, its connections closed.
#[derive(Debug, Clone)]
pub struct Stopper {
    state: Arc<State>,
    wake: Wake,
}

impl Stopper {
    /// Ends the agent. Its runners are killed within a moment.
    pub fn stop(&self) {
        self.state.ending.store(true, Ordering::Release);
        self.wake.now();
    }

    /// Whether the agent serves no connection. Once it was stopped, that is once its runners were killed and waited
    /// for : no runner of it starts any more either.
    #[must_use]
    pub fn serves_none(&self) -> bool {
        self.state.open.load(Ordering::Acquire) == 0
    }
}

/// The address a listener is woken on : a listener of every address is reached on this machine.
fn wake_address(listener: &TcpListener) -> Option<SocketAddr> {
    listener.local_addr().ok().map(|mut address| {
        if address.ip().is_unspecified() {
            address.set_ip(Ipv4Addr::LOCALHOST.into());
        }
        address
    })
}

/// Listens on a Unix socket at a path : what an agent of an earlier container of the same folder left there is taken
/// away first. Whoever reaches the folder may connect : the folder is the door (the backend made it for itself
/// alone), and the token is asked of every connection as on the port.
#[cfg(unix)]
fn listen_at(path: &Path) -> io::Result<UnixListener> {
    use std::os::unix::fs::PermissionsExt as _;

    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o666))?;
    Ok(listener)
}

impl Agent {
    /// Binds the address of the options, and their socket when they name one. A socket which can not be bound is no
    /// error : the agent says so, and its port is the way.
    ///
    /// # Errors
    ///
    /// When the address can not be bound.
    pub fn bind(options: Options) -> io::Result<Self> {
        // The socket first : a backend which finds the port answering finds the socket there as well.
        #[cfg(unix)]
        let beside = options.socket.as_deref().and_then(|path| match listen_at(path) {
            Ok(listener) => Some((listener, path.to_owned())),
            Err(error) => {
                say(&format!("no socket at {} : {error} (the port of the sandbox is the way)", path.display()));
                None
            }
        });
        let listener = TcpListener::bind(options.address)?;
        let state = Arc::new(State {
            open: AtomicUsize::new(0),
            served: AtomicBool::new(false),
            since: Mutex::new(Instant::now()),
            ending: AtomicBool::new(false),
        });
        Ok(Self {
            listener,
            #[cfg(unix)]
            beside,
            options,
            state,
        })
    }

    fn wake(&self) -> Wake {
        Wake {
            port: wake_address(&self.listener),
            #[cfg(unix)]
            socket: self.beside.as_ref().map(|(_, path)| path.clone()),
        }
    }

    /// What ends the agent from outside.
    #[must_use]
    pub fn stopper(&self) -> Stopper {
        Stopper { state: Arc::clone(&self.state), wake: self.wake() }
    }

    /// The socket the agent listens on beside its port, when it does.
    #[cfg(unix)]
    #[must_use]
    pub fn socket(&self) -> Option<&Path> {
        self.beside.as_ref().map(|(_, path)| path.as_path())
    }

    /// The address the agent listens on.
    ///
    /// # Errors
    ///
    /// When the operating system can not tell.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// Serves connections, each on a thread of its own, until the backend is gone or the agent is stopped.
    pub fn serve(self) {
        let waking = self.wake();
        #[cfg(unix)]
        let Self { listener, beside, options, state } = self;
        #[cfg(not(unix))]
        let Self { listener, options, state } = self;
        let options = Arc::new(options);
        // Whether the agent is still needed is looked at beside the connections : once it is not, a connection of
        // its own wakes each listener, which then ends.
        let (watched, watching) = (Arc::clone(&state), Arc::clone(&options));
        let watcher = std::thread::Builder::new().name("am-agent-idle".to_owned()).spawn(move || {
            loop {
                std::thread::sleep(LOOK_EVERY);
                if watched.ending.load(Ordering::Acquire) {
                    return;
                }
                if watched.is_over(&watching) {
                    watched.ending.store(true, Ordering::Release);
                    waking.now();
                    return;
                }
            }
        });
        if watcher.is_err() {
            say("the agent can not watch its connections : it ends");
            return;
        }
        // The connections of the socket are served beside the ones of the port, by the same rules.
        #[cfg(unix)]
        let beside = beside.and_then(|(beside, path)| {
            let (state, options) = (Arc::clone(&state), Arc::clone(&options));
            let serving = std::thread::Builder::new().name("am-agent-socket".to_owned()).spawn(move || {
                for accepted in beside.incoming() {
                    if state.ending.load(Ordering::Acquire) {
                        break;
                    }
                    let Ok(socket) = accepted else {
                        std::thread::sleep(Duration::from_millis(50));
                        continue;
                    };
                    serve_one(socket, &state, &options);
                }
            });
            match serving {
                Ok(serving) => Some((serving, path)),
                Err(_) => {
                    say("the socket of the sandbox can not be served : no thread for it (its port is the way)");
                    let _ = std::fs::remove_file(&path);
                    None
                }
            }
        });
        for accepted in listener.incoming() {
            if state.ending.load(Ordering::Acquire) {
                break;
            }
            let Ok(socket) = accepted else {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            };
            // (Frames are sent as they are written : the runner answers each at once.)
            let _ = socket.set_nodelay(true);
            serve_one(socket, &state, &options);
        }
        // The agent is ending : nothing is left where its socket was. (The thread which served it is not waited
        // for : it ends with the program, also when the folder of the socket is gone and nothing can wake it.)
        #[cfg(unix)]
        if let Some((_serving, path)) = beside {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// One connection which came in, on a thread of its own.
fn serve_one<W: Wire>(socket: W, state: &Arc<State>, options: &Arc<Options>) {
    state.opened();
    let (state, options) = (Arc::clone(state), Arc::clone(options));
    let counted = Arc::clone(&state);
    let spawned = std::thread::Builder::new().name("am-agent-connection".to_owned()).spawn(move || {
        if let Err(error) = connection(socket, &options, &state) {
            say(&format!("a connection of the backend ended with an error : {error}"));
        }
        state.closed();
    });
    if spawned.is_err() {
        // (The connection went with the thread which was not made : it is closed, and counted no more.)
        counted.closed();
        say("a connection could not be served : no thread for it");
    }
}

/// A connection of the backend : through the port of the agent, or through its socket.
trait Wire: io::Read + io::Write + Sized + Send + 'static {
    /// How long a read of it may wait.
    fn patience(&self, patience: Option<Duration>) -> io::Result<()>;
    /// Says that nothing more is written to it : the other side reads what was written, then its end.
    fn no_more(&self) -> io::Result<()>;
    /// Closes it, both ways.
    fn hang_up(&self) -> io::Result<()>;
    /// One more hold of the same connection.
    fn copy(&self) -> io::Result<Self>;
    /// The connection as what a program is started with.
    #[cfg(unix)]
    fn into_descriptor(self) -> std::os::fd::OwnedFd;
}

impl Wire for TcpStream {
    fn patience(&self, patience: Option<Duration>) -> io::Result<()> {
        self.set_read_timeout(patience)
    }

    fn no_more(&self) -> io::Result<()> {
        self.shutdown(Shutdown::Write)
    }

    fn hang_up(&self) -> io::Result<()> {
        self.shutdown(Shutdown::Both)
    }

    fn copy(&self) -> io::Result<Self> {
        self.try_clone()
    }

    #[cfg(unix)]
    fn into_descriptor(self) -> std::os::fd::OwnedFd {
        self.into()
    }
}

#[cfg(unix)]
impl Wire for UnixStream {
    fn patience(&self, patience: Option<Duration>) -> io::Result<()> {
        self.set_read_timeout(patience)
    }

    fn no_more(&self) -> io::Result<()> {
        self.shutdown(Shutdown::Write)
    }

    fn hang_up(&self) -> io::Result<()> {
        self.shutdown(Shutdown::Both)
    }

    fn copy(&self) -> io::Result<Self> {
        self.try_clone()
    }

    fn into_descriptor(self) -> std::os::fd::OwnedFd {
        self.into()
    }
}

/// Reads the first frame of a connection. `None` when the connection closed before it sent one.
fn first_frame(socket: &mut impl Wire) -> io::Result<Option<Vec<u8>>> {
    let mut length = [0_u8; 4];
    match socket.read_exact(&mut length) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error),
    }
    let length = u32::from_be_bytes(length) as usize;
    if length > MAX_FIRST_FRAME {
        return Ok(Some(Vec::new()));
    }
    let mut frame = vec![0_u8; length];
    socket.read_exact(&mut frame)?;
    Ok(Some(frame))
}

/// One connection : what its first frame asks for.
fn connection<W: Wire>(mut socket: W, options: &Options, state: &State) -> io::Result<()> {
    socket.patience(Some(FIRST_FRAME_PATIENCE))?;
    let Some(frame) = first_frame(&mut socket)? else { return Ok(()) };
    // The runner reads the connection in its own time : no timeout is left on it.
    socket.patience(None)?;
    if state.ending.load(Ordering::Acquire) {
        return Ok(());
    }
    match asked(&frame, options.token.as_deref()) {
        Ok(Asked::Ping) => {
            socket.write_all(&framed(PONG))?;
            socket.hang_up()
        }
        Ok(Asked::Open(runtime)) => {
            state.served.store(true, Ordering::Release);
            open(socket, &runtime, options, state)
        }
        Err(message) => refuse(socket, &message),
    }
}

/// Starts the runner of a runtime on a connection.
fn open<W: Wire>(socket: W, runtime: &str, options: &Options, state: &State) -> io::Result<()> {
    let dir = options.home.join(runtime);
    let Ok(text) = std::fs::read_to_string(dir.join(LAUNCH_FILE)) else {
        return refuse(socket, &format!("No runner for the runtime '{runtime}' in this sandbox."));
    };
    let work = options.work.as_deref().filter(|work| work.is_dir());
    let launch = match Launch::parse(&text, &path_text(&dir), &work.map(path_text).unwrap_or_default()) {
        Ok(launch) => launch,
        Err(message) => return refuse(socket, &message),
    };
    let mut command = Command::new(&launch.program);
    command
        .args(&launch.args)
        .envs(launch.env.iter().map(|(name, value)| (name, value)))
        // The token is the backend's : the code of the account has no use for it.
        .env_remove(TOKEN_VARIABLE)
        .stderr(Stdio::piped());
    if let Some(work) = work {
        command.current_dir(work);
    }
    run(socket, command, runtime, &launch.program, state)
}

fn path_text(path: &Path) -> String {
    path.display().to_string()
}

/// What the runner itself says is the log of the container.
fn log_runner(child: &mut std::process::Child, runtime: &str) {
    let Some(stderr) = child.stderr.take() else { return };
    let runtime = runtime.to_owned();
    let _ = std::thread::Builder::new().name("am-agent-log".to_owned()).spawn(move || {
        for line in BufReader::new(stderr).lines() {
            let Ok(line) = line else { return };
            say(&format!("[{runtime}] {line}"));
        }
    });
}

/// The connection itself is the input and the output of the runner : the frames go from the backend to the runner
/// and back without passing through the agent, which only watches.
#[cfg(unix)]
fn run<W: Wire>(socket: W, mut command: Command, runtime: &str, program: &str, state: &State) -> io::Result<()> {
    use std::os::fd::AsRawFd as _;

    let watched = socket.copy()?.into_descriptor();
    command.stdin(Stdio::from(watched.try_clone()?)).stdout(Stdio::from(watched.try_clone()?));
    let spawned = command.spawn();
    // The copies of the connection the runner was given are its own now : the agent keeps only the one it watches.
    drop(command);
    let mut child = match spawned {
        Ok(child) => child,
        Err(error) => return refuse(socket, &format!("{program} : {error}")),
    };
    drop(socket);
    log_runner(&mut child, runtime);
    loop {
        // A runner which ended closes the connection : its backend learns it at once.
        if child.try_wait()?.is_some() {
            return Ok(());
        }
        // The agent is stopped : its runners go with it.
        if state.ending.load(Ordering::Acquire) {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(());
        }
        let millis = i32::try_from(LOOK_EVERY.as_millis()).unwrap_or(100);
        if sys::hung_up(watched.as_raw_fd(), millis).unwrap_or(false) {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(());
        }
    }
}

/// The bytes of the connection are copied to the pipes of the runner and back.
#[cfg(not(unix))]
fn run<W: Wire>(socket: W, mut command: Command, runtime: &str, program: &str, _state: &State) -> io::Result<()> {
    command.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return refuse(socket, &format!("{program} : {error}")),
    };
    log_runner(&mut child, runtime);
    let (Some(mut stdin), Some(mut stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        return refuse(socket, "The runner has no pipes.");
    };
    let mut from_backend = socket.copy()?;
    let mut to_backend = socket.copy()?;
    let down = std::thread::spawn(move || {
        let _ = io::copy(&mut from_backend, &mut stdin);
    });
    let _ = io::copy(&mut stdout, &mut to_backend);
    // Whichever side ends first ends the connection : the runner is ended with it.
    let _ = socket.hang_up();
    let _ = child.kill();
    let _ = child.wait();
    let _ = down.join();
    Ok(())
}

/// Answers a connection the agent does not serve, and closes it.
fn refuse<W: Wire>(mut socket: W, message: &str) -> io::Result<()> {
    let mut frame = String::from(r#"{"t":"refused","message":"#);
    json_string(&mut frame, message);
    frame.push('}');
    socket.write_all(&framed(frame.as_bytes()))?;
    // The backend wrote more than its first frame : what it asks of the runner it wanted. A connection which is
    // closed with something unread is reset, and a backend whose connection is reset may never read why it was
    // refused. So the answer is ended, what the backend wrote is read and dropped until it closes its side (it does
    // once it read the answer), and only then the connection is closed. For a moment at most : a connection which
    // stays open is closed all the same.
    socket.no_more()?;
    let until = Instant::now() + REFUSED_PATIENCE;
    let mut dropped = [0_u8; 1024];
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || socket.patience(Some(left)).is_err() {
            break;
        }
        match socket.read(&mut dropped) {
            Ok(0) => break,
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    let _ = socket.hang_up();
    Ok(())
}

/// What the operating system is asked directly : whether the other side of a socket hung up, without reading
/// what it sent (that is the runner's to read), and no huge pages for the runners.
#[cfg(unix)]
#[allow(unsafe_code, reason = "calls of the C library the standard library does not offer : poll, recv and prctl")]
mod sys {
    use std::ffi::{c_int, c_short};

    #[repr(C)]
    struct PollFd {
        fd: c_int,
        events: c_short,
        revents: c_short,
    }

    #[cfg(target_os = "linux")]
    type Count = std::ffi::c_ulong;
    #[cfg(not(target_os = "linux"))]
    type Count = std::ffi::c_uint;

    unsafe extern "C" {
        fn poll(fds: *mut PollFd, count: Count, timeout: c_int) -> c_int;
        #[cfg(not(target_os = "linux"))]
        fn recv(socket: c_int, buffer: *mut std::ffi::c_void, length: usize, flags: c_int) -> isize;
        #[cfg(target_os = "linux")]
        fn prctl(option: c_int, ...) -> c_int;
    }

    /// Transparent huge pages off for this process and every runner it starts (`PR_SET_THP_DISABLE` : the flag is
    /// inherited, across `exec` too). With them, what the runtime of a runner and its agent touch of their memory is held
    /// as pages of 2 MB, where a machine whose THP is `always` (or `madvise`, which the allocator of the agent asks for)
    /// gives them.
    #[cfg(target_os = "linux")]
    pub(super) fn huge_pages_off() -> std::io::Result<()> {
        const PR_SET_THP_DISABLE: c_int = 41;
        let on: std::ffi::c_ulong = 1;
        let unused: std::ffi::c_ulong = 0;
        // SAFETY: `PR_SET_THP_DISABLE` takes a number ; the other arguments are unused, and nothing of the caller is read.
        let set = unsafe { prctl(PR_SET_THP_DISABLE, on, unused, unused, unused) };
        if set == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
    }

    const POLLERR: c_short = 0x8;
    const POLLHUP: c_short = 0x10;
    const POLLNVAL: c_short = 0x20;
    /// Linux says when the other side closed, and only that, without being woken by what arrives.
    #[cfg(target_os = "linux")]
    const POLLRDHUP: c_short = 0x2000;
    #[cfg(not(target_os = "linux"))]
    const POLLIN: c_short = 0x1;

    /// Whether the other side of a socket hung up, waiting at most `timeout_ms` for it.
    pub(super) fn hung_up(fd: c_int, timeout_ms: c_int) -> std::io::Result<bool> {
        #[cfg(target_os = "linux")]
        let events = POLLRDHUP;
        #[cfg(not(target_os = "linux"))]
        let events = POLLIN;
        let mut fds = [PollFd { fd, events, revents: 0 }];
        // SAFETY: `fds` is one valid `pollfd` which lives for the call, and its count is 1.
        let ready = unsafe { poll(fds.as_mut_ptr(), 1, timeout_ms) };
        if ready < 0 {
            let error = std::io::Error::last_os_error();
            return if error.kind() == std::io::ErrorKind::Interrupted { Ok(false) } else { Err(error) };
        }
        if ready == 0 {
            return Ok(false);
        }
        let revents = fds[0].revents;
        if revents & (POLLERR | POLLHUP | POLLNVAL) != 0 {
            return Ok(true);
        }
        #[cfg(target_os = "linux")]
        {
            Ok(revents & POLLRDHUP != 0)
        }
        #[cfg(not(target_os = "linux"))]
        {
            // Something can be read : the end of the stream, or frames the runner did not read yet.
            const MSG_PEEK: c_int = 0x2;
            const MSG_DONTWAIT: c_int = 0x80;
            let mut byte = 0_u8;
            // SAFETY: the buffer is one byte which lives for the call, and its length is 1.
            let read = unsafe { recv(fd, (&raw mut byte).cast(), 1, MSG_PEEK | MSG_DONTWAIT) };
            if read == 0 {
                return Ok(true);
            }
            // Frames wait for the runner : it reads them in its own time.
            std::thread::sleep(std::time::Duration::from_millis(u64::try_from(timeout_ms).unwrap_or(100)));
            Ok(false)
        }
    }
}

/// Why the program of a container does not start with these options : it was given no token, and nobody said it
/// may serve without one (`AM_SANDBOX_NO_TOKEN=1`, what `allowed` holds). `None` when it may start.
///
/// An agent without a token opens a runner for every connection : in a container whose port another container
/// reaches, that is the code of another account running here. A backend always gives its containers their token, so
/// one which is missing is a mistake of who started the program, and the program says so instead of serving.
#[must_use]
pub fn without_token(options: &Options, allowed: Option<&str>) -> Option<String> {
    if options.token.as_deref().is_some_and(|token| !token.is_empty()) || allowed.map(str::trim) == Some("1") {
        return None;
    }
    Some(format!(
        "the sandbox does not start : it was given no token ({TOKEN_VARIABLE}), and would serve every connection. \
         The backend which starts a sandbox gives it one. To serve without a token, on a machine for development \
         only, set {NO_TOKEN_VARIABLE}=1."
    ))
}

/// The whole of the agent, as the program of a container runs it : the options of its environment, until the
/// backend is gone.
pub fn main() -> ExitCode {
    // Before a runner is started : each one inherits it.
    #[cfg(target_os = "linux")]
    if let Err(error) = sys::huge_pages_off() {
        say(&format!("transparent huge pages could not be turned off : {error}"));
    }
    let options = Options::from_env();
    if let Some(refused) = without_token(&options, std::env::var(NO_TOKEN_VARIABLE).ok().as_deref()) {
        say(&refused);
        return ExitCode::FAILURE;
    }
    if options.token.is_none() {
        say(&format!("no token ({NO_TOKEN_VARIABLE}=1) : every connection is served, whoever makes it"));
    }
    match Agent::bind(options) {
        Ok(agent) => {
            let address = agent.local_addr().map(|address| address.to_string()).unwrap_or_default();
            say(&format!("Sandbox listening on {address}"));
            #[cfg(unix)]
            if let Some(socket) = agent.socket() {
                say(&format!("and on the socket {}", socket.display()));
            }
            agent.serve();
            say("the backend is gone : the sandbox ends");
            ExitCode::SUCCESS
        }
        Err(error) => {
            say(&format!("the sandbox could not listen : {error}"));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_of_a_container_does_not_start_without_its_token() {
        let with = |token: Option<&str>| Options { token: token.map(str::to_owned), ..Options::default() };
        // With its token it starts, whatever else is said.
        for allowed in [None, Some("1"), Some("0")] {
            assert_eq!(without_token(&with(Some("a token")), allowed), None);
        }
        // Without one it says why it does not : an agent which serves every connection is asked for in so many words.
        for allowed in [None, Some(""), Some("0"), Some("true"), Some("yes")] {
            let refused = without_token(&with(None), allowed).expect("refused");
            assert!(refused.contains(TOKEN_VARIABLE) && refused.contains(NO_TOKEN_VARIABLE), "{refused}");
            assert!(without_token(&with(Some("")), allowed).is_some(), "an empty token is none");
        }
        assert_eq!(without_token(&with(None), Some("1")), None);
        assert_eq!(without_token(&with(None), Some(" 1 ")), None);
        // An agent which was given an empty token takes no connection for it : not one which says an empty token,
        // and not one which says none.
        let not_from_the_backend = Err("This connection is not from the backend which started the sandbox.".to_owned());
        assert_eq!(asked(br#"{"t":"ping","token":""}"#, Some("")), not_from_the_backend);
        assert_eq!(asked(br#"{"t":"ping"}"#, Some("")), not_from_the_backend);
        assert_eq!(asked(br#"{"t":"ping","token":"t0k"}"#, Some("t0k")), Ok(Asked::Ping));
        assert_eq!(asked(br#"{"t":"ping","token":"t0K"}"#, Some("t0k")), not_from_the_backend);
    }

    /// The runners the program starts have no transparent huge pages : it turns them off before it serves, and every
    /// process it starts inherits that (`THP_enabled` of a child, which Linux says from 5.0 on).
    #[cfg(target_os = "linux")]
    #[test]
    fn the_runners_it_starts_have_no_transparent_huge_pages() {
        sys::huge_pages_off().expect("turned off");
        let status = std::process::Command::new("cat").arg("/proc/self/status").output().expect("a child ran");
        let status = String::from_utf8_lossy(&status.stdout);
        let Some(line) = status.lines().find(|line| line.starts_with("THP_enabled:")) else { return };
        assert_eq!(line.split_whitespace().nth(1), Some("0"), "{line}");
    }

    #[test]
    fn the_first_frame_says_what_a_connection_is_for() {
        let body = |frame: Vec<u8>| frame[4..].to_vec();
        assert_eq!(asked(&body(ping_frame(None)), None), Ok(Asked::Ping));
        assert_eq!(asked(&body(open_frame("javascript", None)), None), Ok(Asked::Open("javascript".to_owned())));
        assert_eq!(asked(br#" { "runtime" : "bun" , "t":"open" } "#, None), Ok(Asked::Open("bun".to_owned())));
        let refused = Err("The first frame of a connection must say which runner it is for.".to_owned());
        assert_eq!(asked(br#"{"t":"run"}"#, None), refused);
        assert_eq!(asked(b"not json", None), refused);
        assert_eq!(asked(br#"{"t":"open","n":1}"#, None), refused);
        assert_eq!(asked(br#"{"t":"open"} x"#, None), refused);
        assert_eq!(asked(&[0xff, 0xfe], None), refused);
        // A name which reaches another folder is no runtime.
        assert_eq!(
            asked(br#"{"t":"open","runtime":"../etc"}"#, None),
            Err("'../etc' is no name of a runtime.".to_owned())
        );
        assert!(asked(br#"{"t":"open","runtime":""}"#, None).is_err());
        assert!(asked(br#"{"t":"open","runtime":"Bun"}"#, None).is_err());
    }

    #[test]
    fn a_connection_carries_the_token_of_its_container() {
        let body = |frame: Vec<u8>| frame[4..].to_vec();
        let token = Some("s3cr\"et");
        assert_eq!(asked(&body(open_frame("node", token)), token), Ok(Asked::Open("node".to_owned())));
        assert_eq!(asked(&body(ping_frame(token)), token), Ok(Asked::Ping));
        let stranger = Err("This connection is not from the backend which started the sandbox.".to_owned());
        assert_eq!(asked(&body(open_frame("node", None)), token), stranger);
        assert_eq!(asked(&body(open_frame("node", Some("other"))), token), stranger);
        assert_eq!(asked(&body(ping_frame(Some("s3cr\"e"))), token), stranger);
        // An agent without a token serves everybody.
        assert_eq!(asked(&body(open_frame("node", Some("any"))), None), Ok(Asked::Open("node".to_owned())));
    }

    #[test]
    fn texts_of_json_are_read_with_their_escapes() {
        let read =
            |text: &str| flat_object(text).map(|fields| fields.into_iter().map(|(_, value)| value).collect::<Vec<_>>());
        assert_eq!(read(r#"{"a":"\"\\\/\b\f\n\r\t"}"#), Some(vec!["\"\\/\u{8}\u{c}\n\r\t".to_owned()]));
        assert_eq!(read(r#"{"a":"é€😀"}"#), Some(vec!["é€😀".to_owned()]));
        assert_eq!(read("{}"), Some(Vec::new()));
        assert_eq!(read(r#"{"a":"\ud83d"}"#), None);
        assert_eq!(read(r#"{"a":"\x"}"#), None);
        assert_eq!(read("{\"a\":\"\u{1}\"}"), None);
        assert_eq!(read(r#"{"a":"b",}"#), None);
        assert_eq!(read(r#"["a"]"#), None);
        let mut written = String::new();
        json_string(&mut written, "a\"b\\c\nd\u{1}é");
        assert_eq!(written, r#""a\"b\\c\nd\u0001é""#);
        assert_eq!(read(&format!("{{\"k\":{written}}}")), Some(vec!["a\"b\\c\nd\u{1}é".to_owned()]));
    }

    #[test]
    fn a_launch_file_says_how_a_runner_starts() {
        let launch = Launch {
            program: "node".to_owned(),
            args: vec!["{dir}/runner.js".to_owned(), "--x".to_owned()],
            env: vec![("AM_RUNNER_ASSETS".to_owned(), "{dir}".to_owned()), ("WORK".to_owned(), "{work}".to_owned())],
        };
        let text = launch.write();
        assert_eq!(text, "program node\narg {dir}/runner.js\narg --x\nenv AM_RUNNER_ASSETS={dir}\nenv WORK={work}\n");
        let read =
            Launch::parse(&format!("# made by API Maker\n\n{text}"), "/opt/am/runners/javascript", "/opt/am/work");
        assert_eq!(
            read,
            Ok(Launch {
                program: "node".to_owned(),
                args: vec!["/opt/am/runners/javascript/runner.js".to_owned(), "--x".to_owned()],
                env: vec![
                    ("AM_RUNNER_ASSETS".to_owned(), "/opt/am/runners/javascript".to_owned()),
                    ("WORK".to_owned(), "/opt/am/work".to_owned()),
                ],
            })
        );
        // A value of the environment can hold `=`.
        assert_eq!(
            Launch::parse("program x\nenv A=b=c", "", "").map(|launch| launch.env),
            Ok(vec![("A".to_owned(), "b=c".to_owned())])
        );
        assert!(Launch::parse("arg x", "", "").is_err());
        assert!(Launch::parse("program x\nrun y", "", "").is_err());
        assert!(Launch::parse("program x\nenv NOVALUE", "", "").is_err());
    }

    #[test]
    fn tokens_are_compared_whole() {
        assert!(same_text("abc", "abc"));
        assert!(!same_text("abc", "abd"));
        assert!(!same_text("ab", "abc"));
        assert!(same_text("", ""));
    }
}
