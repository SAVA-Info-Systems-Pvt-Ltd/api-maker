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
//! | `{"t":"start","token":…}` | `{"t":"starting"}` : from then on the backend sends files for the folder the runners work in, and a program which is started there ([`guest`]) : an Edge Function of a Supabase project. |
//! | `{"t":"port","port":"8000","token":…}` | `{"t":"connected"}` : from then on the connection is the one of this port of the loopback of the container, where a program the backend started listens. |
//! | `{"t":"forward","port":"54321","token":…}` | `{"t":"forwarding"}` : this port of the loopback of the container leads to the machine of the backend. The connection waits ; once a program of the container connected there, `{"t":"taken"}`, and it is the one of that program. The backend has a few of them wait, and opens another one for each which was taken. |
//! | `{"t":"usage","token":…}` | What the sandbox takes of its machine and what became of its runners ([`usage_frame`]), then the connection closes. |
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
//! It watches the memory of its container and of its runners too ([`Options::runner_memory`]). A runner which takes more
//! than it may is ended, and so is the one which holds the most once the memory of the container is nearly used up : the
//! machine would first take the pages of the programs themselves away, again and again, and a sandbox which stands on its
//! limit answers nobody for a minute before the kernel ends one of its processes. Whoever ended a runner, the agent keeps
//! why, and tells the backend which asks.
//!
//! This crate uses the standard library alone, on purpose : the backend compiles this file with `rustc` inside a
//! container (`am_sandbox::docker`), for the machine of the containers, wherever the backend itself runs.

// The locks of the workspace are the ones of `parking_lot` (clippy.toml) : this file has the standard library alone.
#![allow(clippy::disallowed_types, reason = "the standard library alone, as said above : its `Mutex`")]

use std::collections::{HashMap, VecDeque};
use std::io::{self, BufRead as _, BufReader, Write as _};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError, mpsc};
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
    /// The most memory one runner may take, in bytes : the runner itself, without the programs its code starts (a
    /// browser, a compiler), which count for the container alone. `None` : as much as the container has.
    pub runner_memory: Option<u64>,
    /// The agent is the program of a container of its own : the memory of that container is watched. An agent in the
    /// process of a backend is not : what holds that process is no sandbox.
    pub in_container: bool,
    /// Variables of the environment of its runners, next to the ones they inherit : a container has them itself, an agent in
    /// the process of a backend is given them. What the launch file of a runtime says wins.
    pub env: Vec<(String, String)>,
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
            runner_memory: None,
            in_container: false,
            env: Vec::new(),
        }
    }
}

impl Options {
    /// The options of a container : the defaults, with what the environment says (`AM_SANDBOX_PORT`,
    /// `AM_SANDBOX_SOCKET`, `AM_SANDBOX_HOME`, `AM_SANDBOX_WORK`, `AM_SANDBOX_TOKEN`, `AM_RUNNER_MEMORY_MB`).
    #[must_use]
    pub fn from_env() -> Self {
        let mut options = Self { in_container: true, ..Self::default() };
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
        options.runner_memory = variable(RUNNER_MEMORY_VARIABLE)
            .and_then(|mb| mb.parse::<u64>().ok())
            .filter(|mb| *mb > 0)
            .map(|mb| mb.saturating_mul(1024 * 1024));
        options
    }
}

/// The variable of the environment of a container which says the most memory one runner may take, in MB.
pub const RUNNER_MEMORY_VARIABLE: &str = "AM_RUNNER_MEMORY_MB";

/// What the first frame of a connection asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// Whether the agent is there.
    Ping,
    /// The runner of this runtime.
    Open(String),
    /// A program which is started in the sandbox, with its files ([`guest`]).
    Start,
    /// A port of the loopback of the container.
    Port(u16),
    /// A port of the loopback of the container which leads to the machine of the backend.
    Forward(u16),
    /// What the sandbox takes of its machine, and what became of its runners.
    Usage,
}

/// The frames of a connection which starts a program in the sandbox (`{"t":"start"}`), after its first one : a byte
/// which says what the frame is, then what it holds. The program is a guest of the sandbox, not a runner : it works in
/// the folder the runners work in, with the environment of the container, and speaks no frames. It ends with its
/// connection, and so do the programs it started.
pub mod guest {
    /// From the backend : a file, as `<path>\n<content>`. The path is one below the folder the runners work in.
    pub const FILE: u8 = b'f';
    /// From the backend : a file or a folder which goes (`<path>`).
    pub const REMOVE: u8 = b'd';
    /// From the backend : a variable of the environment of the program (`<NAME>=<value>`, whatever the value holds).
    pub const VARIABLE: u8 = b'v';
    /// From the backend : the folder the program works in, below the one the runners work in.
    pub const FOLDER: u8 = b'w';
    /// From the backend : the program is started ([`super::Launch::write`] ; `{work}` : the folder the runners work in).
    pub const LAUNCH: u8 = b'x';
    /// From the backend : what the program reads on its standard input.
    pub const INPUT: u8 = b'i';
    /// From the backend : the end of that input.
    pub const INPUT_ENDS: u8 = b'e';
    /// From the agent : the files are there and the program runs.
    pub const STARTED: u8 = b's';
    /// From the agent : what the program wrote on its standard output.
    pub const OUTPUT: u8 = b'o';
    /// From the agent : what it wrote on its standard error.
    pub const ERRORS: u8 = b'r';
    /// From the agent : it ended, with this exit code (empty : a signal ended it).
    pub const ENDED: u8 = b'q';
    /// From the agent : a file could not be written or the program not be started, in words. Then the connection closes.
    pub const REFUSED: u8 = b'n';
    /// The longest of these frames : a file of a function is a page of code, a picture, a model at most.
    pub const MOST: usize = 256 * 1024 * 1024;

    /// A frame of this kind.
    #[must_use]
    pub fn frame(kind: u8, holds: &[u8]) -> Vec<u8> {
        let mut frame = Vec::with_capacity(holds.len() + 5);
        frame.extend_from_slice(&u32::try_from(holds.len() + 1).unwrap_or(u32::MAX).to_be_bytes());
        frame.push(kind);
        frame.extend_from_slice(holds);
        frame
    }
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

/// The frame which opens a connection to start a program in the sandbox ([`guest`]).
#[must_use]
pub fn start_frame(token: Option<&str>) -> Vec<u8> {
    named_frame("start", None, token)
}

/// The frame which opens a connection to a port of the loopback of the container.
#[must_use]
pub fn port_frame(port: u16, token: Option<&str>) -> Vec<u8> {
    named_frame("port", Some(port), token)
}

/// The frame of a connection which waits for a program of the container that connects to this port of its loopback.
#[must_use]
pub fn forward_frame(port: u16, token: Option<&str>) -> Vec<u8> {
    named_frame("forward", Some(port), token)
}

/// The frame which asks what the sandbox takes of its machine, and what became of its runners. The answer is one frame
/// (at most [`MOST_USAGE`] bytes), whose fields are left out when the system does not say them :
///
/// ```json
/// {"t":"usage",
///  "memory":{"now":104857600,"most":536870912,"peak":209715200},
///  "processors":{"micros":1250000},
///  "processes":12,
///  "full":1,
///  "runners":[{"pid":10,"runtime":"node","memory":52428800}],
///  "ended":[{"pid":57,"runtime":"node","why":"sandbox","how":"signal 9","said":""}]}
/// ```
///
/// - `memory` : in bytes, what the sandbox holds and can not give back (the files the system keeps in memory are not
///   counted), the most it may take, the most it held at a time ;
/// - `processors` : the time of processors it used since it started ;
/// - `full` : how many of its runners ended because of memory ;
/// - `ended` : its last runners which ended by themselves or because of memory, the last one last. `why` is
///   [`FULL_RUNNER`], [`FULL_SANDBOX`], [`FULL_HEAP`] or empty, `how` the exit code or the signal, `said` what the runtime
///   printed of its memory.
#[must_use]
pub fn usage_frame(token: Option<&str>) -> Vec<u8> {
    named_frame("usage", None, token)
}

/// The longest answer to [`usage_frame`].
pub const MOST_USAGE: usize = 256 * 1024;
/// Why a runner ended : it took more memory than one runner may ([`Options::runner_memory`]).
pub const FULL_RUNNER: &str = "runner";
/// Why a runner ended : the memory of its sandbox was used up, and it held the most of it.
pub const FULL_SANDBOX: &str = "sandbox";
/// Why a runner ended : its runtime said that its code needs more memory than its heap may have, and gave up.
pub const FULL_HEAP: &str = "heap";

fn named_frame(name: &str, port: Option<u16>, token: Option<&str>) -> Vec<u8> {
    let mut message = format!(r#"{{"t":"{name}""#);
    if let Some(port) = port {
        message.push_str(&format!(r#","port":"{port}""#));
    }
    if let Some(token) = token {
        message.push_str(r#","token":"#);
        json_string(&mut message, token);
    }
    message.push('}');
    framed(message.as_bytes())
}

/// What an agent answers a connection which starts a program with, without its length : [`guest`] is what follows.
pub const STARTING: &[u8] = br#"{"t":"starting"}"#;
/// What an agent answers a connection to a port with, without its length : what follows is the port's.
pub const CONNECTED: &[u8] = br#"{"t":"connected"}"#;
/// What an agent answers a connection which waits for a program with, without its length.
pub const FORWARDING: &[u8] = br#"{"t":"forwarding"}"#;
/// What it says on such a connection once a program connected, without its length : what follows is the program's.
pub const TAKEN: &[u8] = br#"{"t":"taken"}"#;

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
        Some("start") => Ok(Asked::Start),
        Some("usage") => Ok(Asked::Usage),
        Some(kind @ ("port" | "forward")) => {
            let named = field("port").unwrap_or_default();
            match named.parse::<u16>() {
                Ok(port) if port > 0 => Ok(if kind == "port" { Asked::Port(port) } else { Asked::Forward(port) }),
                _ => Err(format!("'{named}' is no port.")),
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
    /// The ports of the loopback of the container which lead to the machine of the backend.
    forwarded: Mutex<HashMap<u16, Arc<Forwarded>>>,
    /// The runners which are there, and what became of the ones which ended.
    runners: Mutex<Runners>,
}

/// The runners of an agent, and the memory it saw them take.
#[derive(Debug, Default)]
struct Runners {
    there: Vec<Arc<Running>>,
    /// The last ones which ended by themselves or because of memory, the last one last.
    ended: VecDeque<Ended>,
    /// How many ended because of memory.
    full: u64,
    /// How many processes the kernel ended for want of memory, as far as they were seen.
    killed: u64,
    /// How many of these were no runner which ended so far, and when the last of them was seen ([`KILLED_TOGETHER`]).
    unclaimed: (u64, Option<Instant>),
    /// The most memory the container held at a time, as far as it was looked at.
    peak: u64,
    growth: Growth,
}

impl Runners {
    /// Whether a runner which ended was ended by the kernel for want of memory. `killed` : a signal ended it which no process
    /// can refuse. `by_kernel` : how many processes of the sandbox the kernel ended so far.
    ///
    /// The kernel can end two runners within a millisecond, when what the first one held is not given back yet, and another
    /// one can end by itself meanwhile : each one which was killed takes one of those processes. One no runner takes was a
    /// program their code started : a runner which is killed later is not taken for it.
    fn is_by_kernel(&mut self, killed: bool, by_kernel: u64, now: Instant) -> bool {
        let (count, seen) = &mut self.unclaimed;
        if seen.is_some_and(|seen| now.duration_since(seen) >= KILLED_TOGETHER) {
            *count = 0;
        }
        if by_kernel > self.killed {
            *count += by_kernel - self.killed;
            *seen = Some(now);
            self.killed = by_kernel;
        }
        let is_one = killed && *count > 0;
        *count -= u64::from(is_one);
        is_one
    }
}

/// Whether what a sandbox holds grows : one which rests is not looked at closely, however near its limit it is.
#[derive(Debug, Default)]
struct Growth {
    /// What it held when it was last seen to grow, in bytes, or what it came down to since.
    from: u64,
    /// When that was.
    last: Option<Instant>,
}

impl Growth {
    /// Takes what is held now, and says whether it grew ([`GROWS`]) in the last moment ([`GROWS_FOR`]).
    fn is_on(&mut self, held: u64, now: Instant) -> bool {
        if held >= self.from.saturating_add(GROWS) {
            (self.from, self.last) = (held, Some(now));
        } else {
            self.from = self.from.min(held);
        }
        self.last.is_some_and(|last| now.duration_since(last) < GROWS_FOR)
    }
}

/// A runner which is there.
#[derive(Debug)]
struct Running {
    pid: u32,
    runtime: String,
    /// Why the agent ended it, when it did because of memory : [`FULL_RUNNER`] or [`FULL_SANDBOX`].
    full: Mutex<Option<&'static str>>,
    /// What it said of its memory last on its error output, and when : a runtime which gives up says so there, in its first
    /// line of many ([`SAID_TOGETHER`]).
    said: Mutex<Option<(Instant, String)>>,
    /// Its error output was read to its end.
    silent: AtomicBool,
}

/// A runner which ended.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Ended {
    pid: u32,
    runtime: String,
    why: &'static str,
    how: String,
    said: String,
}

/// How many runners which ended are kept to be told.
const MOST_ENDED: usize = 64;
/// How long the last words of a runner which ended are waited for : a program it started may still hold its error output.
const LAST_WORDS: Duration = Duration::from_millis(300);
/// How long after the kernel ended a process a runner which ends can be the one : the ends of two which it ended at once are
/// seen one after the other, each once its last words were read ([`LAST_WORDS`]).
const KILLED_TOGETHER: Duration = Duration::from_secs(2);
/// How long what a runtime says of its memory goes on, at most : the first line says why it gives up, the ones after it are
/// where it was. What was said longer before the end has nothing to do with it.
const SAID_TOGETHER: Duration = Duration::from_secs(30);
/// The longest line of its error output which is kept.
const LONGEST_LINE: usize = 300;
/// How often the memory of a sandbox without a limit is looked at, in rounds of [`LOOK_EVERY`] : only its peak is asked.
const LOOK_AT_PEAK: u32 = 10;
/// How often it is looked at while it comes near a limit and grows : code fills some hundred MB in a tenth of a second.
const LOOK_CLOSELY: Duration = Duration::from_millis(10);
/// How much more is growth, in bytes, and how long after it the memory is still looked at closely.
const GROWS: u64 = 1024 * 1024;
const GROWS_FOR: Duration = Duration::from_secs(1);
/// The room a container keeps free at its limit, in bytes : a part of what it may take, within these bounds. Below it
/// the system takes the pages of the programs away, to read them again a moment later.
const LEAST_ROOM: u64 = 16 * 1024 * 1024;
const MOST_ROOM: u64 = 128 * 1024 * 1024;

/// What a sandbox may hold before one of its runners is ended for it : its limit without the room it keeps.
fn nearly(most: u64) -> u64 {
    most.saturating_sub((most / 16).clamp(LEAST_ROOM, MOST_ROOM))
}

/// Whether what the runners and their sandbox hold comes near a limit : more than half of it.
fn is_near(runners: &[u64], runner_memory: Option<u64>, sandbox: Option<memory::Held>) -> bool {
    runner_memory.is_some_and(|most| runners.iter().any(|held| *held > most / 2))
        || sandbox.is_some_and(|sandbox| sandbox.most.is_some_and(|most| sandbox.now > most / 2))
}

/// Which runner is ended because of memory, and why, from what each holds (`runners` : in bytes) : one which takes more
/// than a runner may, else the one which holds the most once the sandbox is nearly full. Not when the runners hold less
/// than half of what fills it : a program their code started does, and ending the runner would not end that.
fn too_much(
    runners: &[u64],
    runner_memory: Option<u64>,
    sandbox: Option<memory::Held>,
) -> Option<(usize, &'static str)> {
    if let Some(most) = runner_memory
        && let Some(at) = runners.iter().position(|held| *held > most)
    {
        return Some((at, FULL_RUNNER));
    }
    let sandbox = sandbox?;
    let most = sandbox.most?;
    if sandbox.now < nearly(most) || runners.iter().sum::<u64>() < sandbox.now / 2 {
        return None;
    }
    runners.iter().enumerate().max_by_key(|(_, held)| **held).map(|(at, _)| (at, FULL_SANDBOX))
}

impl State {
    /// A runner started.
    fn starts(&self, pid: u32, runtime: &str) -> Arc<Running> {
        let running = Arc::new(Running {
            pid,
            runtime: runtime.to_owned(),
            full: Mutex::default(),
            said: Mutex::default(),
            silent: AtomicBool::new(false),
        });
        self.runners.lock().unwrap_or_else(PoisonError::into_inner).there.push(Arc::clone(&running));
        running
    }

    /// A runner is let go : the backend hung up on it, or the agent ends.
    fn lets_go(&self, running: &Arc<Running>) {
        let mut runners = self.runners.lock().unwrap_or_else(PoisonError::into_inner);
        runners.there.retain(|other| !Arc::ptr_eq(other, running));
    }

    /// A runner ended by itself, or was ended because of memory : what became of it is kept for the backend.
    fn ended(&self, running: &Arc<Running>, status: std::process::ExitStatus) {
        let (how, killed) = how_it_ended(status);
        // What it said last is read to its end first.
        let until = Instant::now() + LAST_WORDS;
        while !running.silent.load(Ordering::Acquire) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        let by_kernel = memory::killed();
        let mut runners = self.runners.lock().unwrap_or_else(PoisonError::into_inner);
        if !runners.there.iter().any(|other| Arc::ptr_eq(other, running)) {
            return;
        }
        let said = running.said.lock().unwrap_or_else(PoisonError::into_inner).take();
        let said = said.filter(|(when, _)| when.elapsed() < SAID_TOGETHER).map(|(_, line)| line).unwrap_or_default();
        let by_agent = *running.full.lock().unwrap_or_else(PoisonError::into_inner);
        let is_by_kernel = runners.is_by_kernel(killed && by_agent.is_none(), by_kernel, Instant::now());
        let why = match by_agent {
            Some(why) => why,
            None if is_by_kernel => FULL_SANDBOX,
            None if !status.success() && !said.is_empty() => FULL_HEAP,
            None => "",
        };
        runners.full += u64::from(!why.is_empty());
        runners.there.retain(|other| !Arc::ptr_eq(other, running));
        if runners.ended.len() == MOST_ENDED {
            runners.ended.pop_front();
        }
        say(&format!(
            "a runner of {} ended : {how}{}",
            running.runtime,
            match why {
                FULL_RUNNER => " (it took more memory than a runner may)",
                FULL_SANDBOX => " (the memory of the sandbox was used up)",
                FULL_HEAP => " (its runtime ran out of memory)",
                _ => "",
            }
        ));
        runners.ended.push_back(Ended { pid: running.pid, runtime: running.runtime.clone(), why, how, said });
    }

    /// Looks at the memory of the sandbox and of its runners (`round` : the rounds of [`LOOK_EVERY`] so far), and ends
    /// the runner which takes more than it may. Says when the next look is due.
    fn looks_at_memory(&self, options: &Options, round: u32) -> Duration {
        let is_held = options.runner_memory.is_some() || (options.in_container && memory::is_limited());
        // Nothing holds the sandbox to anything : its peak is asked, and looked for now and then.
        if !is_held && !(options.in_container && round.is_multiple_of(LOOK_AT_PEAK)) {
            return LOOK_EVERY;
        }
        let mut runners = self.runners.lock().unwrap_or_else(PoisonError::into_inner);
        if runners.there.is_empty() {
            return LOOK_EVERY;
        }
        let sandbox = options.in_container.then(memory::of_sandbox).flatten();
        if let Some(sandbox) = &sandbox {
            runners.peak = runners.peak.max(sandbox.now);
        }
        if !is_held {
            return LOOK_EVERY;
        }
        // One at a time : what it held is given back a moment after it ended.
        let is_ending = |running: &Arc<Running>| running.full.lock().unwrap_or_else(PoisonError::into_inner).is_some();
        if runners.there.iter().any(is_ending) {
            return LOOK_CLOSELY;
        }
        let held: Vec<u64> = runners.there.iter().map(|running| memory::of_process(running.pid).unwrap_or(0)).collect();
        if let Some((at, why)) = too_much(&held, options.runner_memory, sandbox) {
            let running = &runners.there[at];
            *running.full.lock().unwrap_or_else(PoisonError::into_inner) = Some(why);
            #[cfg(unix)]
            sys::end(running.pid);
            return LOOK_CLOSELY;
        }
        let grows =
            runners.growth.is_on(sandbox.map_or_else(|| held.iter().sum(), |sandbox| sandbox.now), Instant::now());
        if grows && is_near(&held, options.runner_memory, sandbox) { LOOK_CLOSELY } else { LOOK_EVERY }
    }

    /// The answer to a backend which asks what the sandbox takes ([`usage_frame`]).
    fn usage(&self, options: &Options) -> String {
        let runners = self.runners.lock().unwrap_or_else(PoisonError::into_inner);
        let mut answer = String::from(r#"{"t":"usage""#);
        if options.in_container {
            if let Some(held) = memory::of_sandbox() {
                answer.push_str(&format!(r#","memory":{{"now":{}"#, held.now));
                if let Some(most) = held.most {
                    answer.push_str(&format!(r#","most":{most}"#));
                }
                answer.push_str(&format!(r#","peak":{}}}"#, runners.peak.max(held.now)));
            }
            if let Some(micros) = memory::processor_micros() {
                answer.push_str(&format!(r#","processors":{{"micros":{micros}}}"#));
            }
            if let Some(processes) = memory::processes() {
                answer.push_str(&format!(r#","processes":{processes}"#));
            }
        }
        answer.push_str(&format!(r#","full":{},"runners":["#, runners.full));
        for (at, running) in runners.there.iter().enumerate() {
            answer.push_str(if at > 0 { "," } else { "" });
            answer.push_str(&format!(r#"{{"pid":{},"runtime":"#, running.pid));
            json_string(&mut answer, &running.runtime);
            if let Some(held) = memory::of_process(running.pid) {
                answer.push_str(&format!(r#","memory":{held}"#));
            }
            answer.push('}');
        }
        answer.push_str(r#"],"ended":["#);
        for (at, ended) in runners.ended.iter().enumerate() {
            answer.push_str(if at > 0 { "," } else { "" });
            answer.push_str(&format!(r#"{{"pid":{}"#, ended.pid));
            for (name, value) in
                [("runtime", ended.runtime.as_str()), ("why", ended.why), ("how", &ended.how), ("said", &ended.said)]
            {
                answer.push_str(&format!(r#","{name}":"#));
                json_string(&mut answer, value);
            }
            answer.push('}');
        }
        answer.push_str("]}");
        answer
    }
}

/// How a process ended, in words, and whether it was killed (`SIGKILL`).
fn how_it_ended(status: std::process::ExitStatus) -> (String, bool) {
    #[cfg(unix)]
    if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&status) {
        return (format!("signal {signal}"), signal == 9);
    }
    (
        status
            .code()
            .map_or_else(|| "for a reason the system does not say".to_owned(), |code| format!("exit code {code}")),
        false,
    )
}

/// What the system says of the memory a sandbox takes : of the files of the control group of its container, and of its
/// processes. Nothing on a system without them.
mod memory {
    /// What a sandbox holds, in bytes : what it can not give back, and the most it may take.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(super) struct Held {
        pub(super) now: u64,
        pub(super) most: Option<u64>,
    }

    /// A limit from here on is none : the first version of the control groups writes the most a number of pages can be.
    #[cfg(any(target_os = "linux", test))]
    const NO_LIMIT: u64 = 1 << 60;

    /// The number after a name, on a line of its own (`anon 4096`).
    #[cfg(any(target_os = "linux", test))]
    pub(super) fn field(text: &str, name: &str) -> Option<u64> {
        text.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(' ')?.trim().parse().ok())
    }

    /// The limit a file of a control group says : `max`, or a number so large that it holds nothing, is none.
    #[cfg(any(target_os = "linux", test))]
    pub(super) fn limit(text: &str) -> Option<u64> {
        text.trim().parse().ok().filter(|most| *most < NO_LIMIT)
    }

    /// What of the memory of a container can not be given back : all of it, without the files the system keeps in memory
    /// and without what it keeps for itself and can drop. `total_` starts the names of the first version.
    #[cfg(any(target_os = "linux", test))]
    pub(super) fn not_given_back(taken: u64, stat: &str) -> u64 {
        let of = |name: &str| field(stat, &format!("total_{name}")).or_else(|| field(stat, name)).unwrap_or(0);
        taken.saturating_sub(of("inactive_file") + of("active_file") + of("slab_reclaimable"))
    }

    /// The memory a process holds for itself, from `/proc/<pid>/statm` : the pages it has without the ones of files (its
    /// program, its libraries), which every runner shares.
    #[cfg(any(target_os = "linux", test))]
    pub(super) fn own_pages(statm: &str) -> Option<u64> {
        let mut numbers = statm.split_whitespace().map(|number| number.parse::<u64>().ok());
        let (_, resident, shared) = (numbers.next()?, numbers.next()??, numbers.next()??);
        Some(resident.saturating_sub(shared))
    }

    #[cfg(target_os = "linux")]
    mod files {
        use super::{Held, field, limit, not_given_back, own_pages};

        /// The control group of a container, as it sees it : the second version, else the first one.
        const SECOND: &str = "/sys/fs/cgroup";
        const FIRST: &str = "/sys/fs/cgroup/memory";

        fn read(path: &str) -> Option<String> {
            std::fs::read_to_string(path).ok()
        }

        pub(super) fn most() -> Option<u64> {
            read(&format!("{SECOND}/memory.max"))
                .or_else(|| read(&format!("{FIRST}/memory.limit_in_bytes")))
                .and_then(|said| limit(&said))
        }

        pub(super) fn of_sandbox() -> Option<Held> {
            let second = read(&format!("{SECOND}/memory.current"));
            let (taken, folder) = match second {
                Some(taken) => (taken, SECOND),
                None => (read(&format!("{FIRST}/memory.usage_in_bytes"))?, FIRST),
            };
            let stat = read(&format!("{folder}/memory.stat"))?;
            Some(Held { now: not_given_back(taken.trim().parse().ok()?, &stat), most: most() })
        }

        pub(super) fn killed() -> u64 {
            read(&format!("{SECOND}/memory.events"))
                .or_else(|| read(&format!("{FIRST}/memory.oom_control")))
                .and_then(|said| field(&said, "oom_kill"))
                .unwrap_or(0)
        }

        pub(super) fn processor_micros() -> Option<u64> {
            if let Some(said) = read(&format!("{SECOND}/cpu.stat")).and_then(|said| field(&said, "usage_usec")) {
                return Some(said);
            }
            let nanos = read("/sys/fs/cgroup/cpuacct/cpuacct.usage")?;
            nanos.trim().parse::<u64>().ok().map(|nanos| nanos / 1000)
        }

        pub(super) fn processes() -> Option<u64> {
            read(&format!("{SECOND}/pids.current"))
                .or_else(|| read("/sys/fs/cgroup/pids/pids.current"))
                .and_then(|said| said.trim().parse().ok())
        }

        pub(super) fn of_process(pid: u32) -> Option<u64> {
            own_pages(&read(&format!("/proc/{pid}/statm"))?)
                .map(|pages| pages.saturating_mul(super::super::sys::page_size()))
        }
    }

    #[cfg(not(target_os = "linux"))]
    mod files {
        use super::Held;

        pub(super) fn most() -> Option<u64> {
            None
        }

        pub(super) fn of_sandbox() -> Option<Held> {
            None
        }

        pub(super) fn killed() -> u64 {
            0
        }

        pub(super) fn processor_micros() -> Option<u64> {
            None
        }

        pub(super) fn processes() -> Option<u64> {
            None
        }

        pub(super) fn of_process(_pid: u32) -> Option<u64> {
            None
        }
    }

    /// What the container of this process holds.
    pub(super) fn of_sandbox() -> Option<Held> {
        files::of_sandbox()
    }

    /// Whether the container of this process may take only so much.
    pub(super) fn is_limited() -> bool {
        files::most().is_some()
    }

    /// How many processes of the container the kernel ended for want of memory.
    pub(super) fn killed() -> u64 {
        files::killed()
    }

    /// The time of processors the container used, in microseconds.
    pub(super) fn processor_micros() -> Option<u64> {
        files::processor_micros()
    }

    /// The processes and threads of the container.
    pub(super) fn processes() -> Option<u64> {
        files::processes()
    }

    /// What a process holds for itself, in bytes.
    pub(super) fn of_process(pid: u32) -> Option<u64> {
        files::of_process(pid)
    }
}

/// A port of the loopback of the container which leads to the machine of the backend : the connections of the backend
/// which wait for a program of the container, the oldest first.
#[derive(Debug, Default)]
struct Forwarded {
    waiting: Mutex<VecDeque<mpsc::Sender<TcpStream>>>,
    come: Condvar,
}

impl Forwarded {
    /// Hands the connection of a program to a connection of the backend which waits : the next one which comes, within
    /// [`FORWARD_PATIENCE`], when none does. A connection of the backend which was hung up meanwhile is passed over.
    fn hand_over(&self, mut program: TcpStream) {
        let until = Instant::now() + FORWARD_PATIENCE;
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            while let Some(takes) = waiting.pop_front() {
                match takes.send(program) {
                    Ok(()) => return,
                    Err(mpsc::SendError(back)) => program = back,
                }
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            waiting = self.come.wait_timeout(waiting, left).unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

/// How long a program which connects to a forwarded port waits for a connection of the backend.
const FORWARD_PATIENCE: Duration = Duration::from_secs(10);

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
            forwarded: Mutex::default(),
            runners: Mutex::default(),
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
        // its own wakes each listener, which then ends. The memory is looked at there too.
        let (watched, watching) = (Arc::clone(&state), Arc::clone(&options));
        let watcher = std::thread::Builder::new().name("am-agent-idle".to_owned()).spawn(move || {
            let (mut round, mut due) = (0_u32, LOOK_EVERY);
            loop {
                std::thread::sleep(due);
                if watched.ending.load(Ordering::Acquire) {
                    return;
                }
                round = round.wrapping_add(1);
                due = watched.looks_at_memory(&watching, round);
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
        Ok(Asked::Start) => {
            state.served.store(true, Ordering::Release);
            start(socket, options, state)
        }
        Ok(Asked::Usage) => {
            // Who looks at the sandbox keeps it no longer than the runners of its backend do.
            state.closed();
            let told = socket.write_all(&framed(state.usage(options).as_bytes())).and_then(|()| socket.hang_up());
            state.opened();
            told
        }
        Ok(Asked::Port(port)) => connect_port(socket, port),
        Ok(Asked::Forward(port)) => {
            state.served.store(true, Ordering::Release);
            forward(socket, port, state)
        }
        Err(message) => refuse(socket, &message),
    }
}

/// Hands a connection to a port of the loopback of the container.
fn connect_port<W: Wire>(mut socket: W, port: u16) -> io::Result<()> {
    let program = match TcpStream::connect((Ipv4Addr::LOCALHOST, port)) {
        Ok(program) => program,
        Err(error) => return refuse(socket, &format!("Nothing answers on the port {port} of the sandbox : {error}")),
    };
    let _ = program.set_nodelay(true);
    socket.write_all(&framed(CONNECTED))?;
    relay(&socket, &program)
}

/// A connection of the backend waits for a program of the container which connects to `port` of its loopback, and is
/// the one of that program from then on. The port is listened on from the first connection which asks for it on.
fn forward<W: Wire>(mut socket: W, port: u16, state: &State) -> io::Result<()> {
    let forwarded = {
        let mut all = state.forwarded.lock().unwrap_or_else(PoisonError::into_inner);
        match all.get(&port) {
            Some(forwarded) => Arc::clone(forwarded),
            None => {
                let forwarded = Arc::new(Forwarded::default());
                if let Err(error) = listen_for(port, &forwarded) {
                    drop(all);
                    return refuse(socket, &format!("The port {port} of the sandbox can not be listened on : {error}"));
                }
                all.insert(port, Arc::clone(&forwarded));
                forwarded
            }
        }
    };
    socket.write_all(&framed(FORWARDING))?;
    let (takes, taken) = mpsc::channel();
    forwarded.waiting.lock().unwrap_or_else(PoisonError::into_inner).push_back(takes);
    forwarded.come.notify_one();
    loop {
        match taken.recv_timeout(LOOK_EVERY) {
            Ok(program) => {
                let _ = program.set_nodelay(true);
                socket.write_all(&framed(TAKEN))?;
                return relay(&socket, &program);
            }
            // (One which goes leaves its place : a program is handed to the next one.)
            Err(_) if state.ending.load(Ordering::Acquire) || is_hung_up(&socket) => return Ok(()),
            Err(_) => {}
        }
    }
}

/// Listens on a port of the loopback of the container (of IPv6 too, where there is one : `localhost` may be either), and
/// hands each program which connects to a connection of the backend which waits.
fn listen_for(port: u16, forwarded: &Arc<Forwarded>) -> io::Result<()> {
    let first = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    let second = TcpListener::bind((IpAddr::V6(Ipv6Addr::LOCALHOST), port)).ok();
    for listener in std::iter::once(first).chain(second) {
        let forwarded = Arc::clone(forwarded);
        std::thread::Builder::new().name("am-agent-forward".to_owned()).spawn(move || {
            for accepted in listener.incoming() {
                let Ok(program) = accepted else {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                };
                // A program which waits for the backend holds up no other one.
                let forwarded = Arc::clone(&forwarded);
                let _ = std::thread::Builder::new()
                    .name("am-agent-forwarding".to_owned())
                    .spawn(move || forwarded.hand_over(program));
            }
        })?;
    }
    Ok(())
}

/// Whether the backend hung up a connection nothing is read from.
#[cfg(unix)]
fn is_hung_up<W: Wire>(socket: &W) -> bool {
    use std::os::fd::AsRawFd as _;

    let Ok(watched) = socket.copy().map(Wire::into_descriptor) else { return true };
    sys::hung_up(watched.as_raw_fd(), 0).unwrap_or(true)
}

/// (An agent which is no program of a container forwards nothing : its machine is the one of its backend.)
#[cfg(not(unix))]
fn is_hung_up<W: Wire>(_socket: &W) -> bool {
    false
}

/// Reads a frame of a connection which starts a program : its kind and what it holds. `None` : the backend hung up.
fn guest_frame(socket: &mut impl io::Read) -> io::Result<Option<(u8, Vec<u8>)>> {
    let mut head = [0_u8; 5];
    match socket.read_exact(&mut head) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error),
    }
    let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
    if length == 0 || length > guest::MOST {
        return Err(io::Error::other("a frame is too long, or holds nothing"));
    }
    let mut holds = vec![0_u8; length - 1];
    socket.read_exact(&mut holds)?;
    Ok(Some((head[4], holds)))
}

/// A path of a frame below the folder the runners work in : nothing which leads out of it.
fn below(work: &Path, path: &[u8]) -> Result<PathBuf, String> {
    let named = std::str::from_utf8(path).map_err(|_| "the path of a file is no text".to_owned())?;
    let path = Path::new(named);
    let stays = path.components().all(|part| matches!(part, std::path::Component::Normal(_)));
    if named.is_empty() || !stays {
        return Err(format!("'{named}' is no path below the folder of the sandbox"));
    }
    Ok(work.join(path))
}

/// Writes a file of a program (`<path>\n<content>`) : whoever reads it meanwhile reads the old one or the new one.
fn write_file(work: &Path, holds: &[u8]) -> Result<(), String> {
    let at = holds.iter().position(|byte| *byte == b'\n').ok_or("a file has no path")?;
    let path = below(work, &holds[..at])?;
    let said = |error: io::Error| format!("{} : {error}", path.display());
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(said)?;
    }
    let mut making = path.clone().into_os_string();
    making.push(".am-new");
    std::fs::write(&making, &holds[at + 1..]).map_err(said)?;
    std::fs::rename(&making, &path).map_err(said)
}

fn remove_file(work: &Path, holds: &[u8]) -> Result<(), String> {
    let path = below(work, holds)?;
    let gone = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
    match gone {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(format!("{} : {error}", path.display())),
        _ => Ok(()),
    }
}

/// Starts a program with its files on a connection of the backend ([`guest`]).
fn start<W: Wire>(mut socket: W, options: &Options, state: &State) -> io::Result<()> {
    let Some(work) = options.work.clone().filter(|work| work.is_dir()) else {
        return refuse(socket, "This sandbox has no folder to work in.");
    };
    socket.write_all(&framed(STARTING))?;
    let mut variables: Vec<(String, String)> = Vec::new();
    let mut folder = work.clone();
    loop {
        let Some((kind, holds)) = guest_frame(&mut socket)? else { return Ok(()) };
        let done = match kind {
            guest::FILE => write_file(&work, &holds),
            guest::REMOVE => remove_file(&work, &holds),
            guest::FOLDER => below(&work, &holds).map(|found| folder = found),
            guest::VARIABLE => match String::from_utf8_lossy(&holds).split_once('=') {
                Some((name, value)) if !name.is_empty() => {
                    variables.push((name.to_owned(), value.to_owned()));
                    Ok(())
                }
                _ => Err("a variable has no name".to_owned()),
            },
            guest::LAUNCH => {
                let text = String::from_utf8_lossy(&holds).into_owned();
                match Launch::parse(&text, "", &path_text(&work)) {
                    Ok(launch) => {
                        let mut command = Command::new(&launch.program);
                        command
                            .args(&launch.args)
                            // The token is the backend's : the program has no use for it.
                            .env_remove(TOKEN_VARIABLE)
                            .env_remove(SOCKET_VARIABLE)
                            .envs(launch.env.iter().map(|(name, value)| (name, value)))
                            .envs(variables.iter().map(|(name, value)| (name, value)))
                            .current_dir(&folder);
                        return host_guest(socket, command, &launch.program, state);
                    }
                    Err(message) => Err(message),
                }
            }
            other => Err(format!("a frame of a kind which is none ({other})")),
        };
        if let Err(message) = done {
            socket.write_all(&guest::frame(guest::REFUSED, message.as_bytes()))?;
            return end_of(&socket);
        }
    }
}

/// Runs a program of the backend : what the backend sends is its input, what it writes goes to the backend, and it ends
/// with the connection, with every program it started (they are one group).
fn host_guest<W: Wire>(mut socket: W, mut command: Command, program: &str, state: &State) -> io::Result<()> {
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            socket.write_all(&guest::frame(guest::REFUSED, format!("{program} : {error}").as_bytes()))?;
            return end_of(&socket);
        }
    };
    let answers = Arc::new(Mutex::new(socket.copy()?));
    let say_to = |answers: &Mutex<W>, kind: u8, holds: &[u8]| {
        answers.lock().unwrap_or_else(PoisonError::into_inner).write_all(&guest::frame(kind, holds))
    };
    say_to(&answers, guest::STARTED, &[])?;
    let mut writing = Vec::new();
    let outputs: [(u8, Option<Box<dyn io::Read + Send>>); 2] = [
        (guest::OUTPUT, child.stdout.take().map(|output| Box::new(output) as Box<dyn io::Read + Send>)),
        (guest::ERRORS, child.stderr.take().map(|output| Box::new(output) as Box<dyn io::Read + Send>)),
    ];
    for (kind, output) in outputs {
        let Some(mut output) = output else { continue };
        let answers = Arc::clone(&answers);
        writing.push(std::thread::Builder::new().name("am-agent-guest-output".to_owned()).spawn(move || {
            let mut piece = vec![0_u8; 16 * 1024];
            while let Ok(read) = output.read(&mut piece) {
                if read == 0 || say_to(&answers, kind, &piece[..read]).is_err() {
                    return;
                }
            }
        })?);
    }
    // What the backend sends is the input of the program ; its end is the end of the program.
    let gone = Arc::new(AtomicBool::new(false));
    let (mut input, hung_up) = (child.stdin.take(), Arc::clone(&gone));
    let mut from_backend = socket.copy()?;
    let reading = std::thread::Builder::new().name("am-agent-guest-input".to_owned()).spawn(move || {
        while let Ok(Some((kind, holds))) = guest_frame(&mut from_backend) {
            match kind {
                guest::INPUT => {
                    // (A program which reads no more has closed it.)
                    let written = input.as_mut().map(|input| input.write_all(&holds).and_then(|()| input.flush()));
                    if matches!(written, Some(Err(_))) {
                        input = None;
                    }
                }
                guest::INPUT_ENDS => input = None,
                _ => {}
            }
        }
        hung_up.store(true, Ordering::Release);
    })?;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status);
        }
        if gone.load(Ordering::Acquire) || state.ending.load(Ordering::Acquire) {
            break None;
        }
        std::thread::sleep(LOOK_EVERY / 5);
    };
    // What it started goes with it, also when it ended by itself : nothing of it writes to the connection any more.
    #[cfg(unix)]
    sys::end_group(child.id());
    if status.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    for written in writing {
        let _ = written.join();
    }
    let code = status.and_then(|status| status.code()).map(|code| code.to_string()).unwrap_or_default();
    let _ = say_to(&answers, guest::ENDED, code.as_bytes());
    let _ = socket.no_more();
    let until = Instant::now() + REFUSED_PATIENCE;
    while !gone.load(Ordering::Acquire) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = socket.hang_up();
    let _ = reading.join();
    Ok(())
}

/// Ends a connection whose last word was written : the backend reads it, and closes its side ; for a moment at most.
fn end_of<W: Wire>(socket: &W) -> io::Result<()> {
    socket.no_more()?;
    let mut reads = socket.copy()?;
    let until = Instant::now() + REFUSED_PATIENCE;
    let mut dropped = [0_u8; 4096];
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || socket.patience(Some(left)).is_err() {
            break;
        }
        match reads.read(&mut dropped) {
            Ok(0) => break,
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    let _ = socket.hang_up();
    Ok(())
}

/// The bytes of a connection go to what listens in the container (`engine`) and back, until either side ends : then both
/// are closed.
fn relay<W: Wire>(socket: &W, engine: &TcpStream) -> io::Result<()> {
    let (mut from_backend, mut to_engine) = (socket.copy()?, engine.try_clone()?);
    let up = std::thread::Builder::new().name("am-agent-relay".to_owned()).spawn(move || {
        let _ = io::copy(&mut from_backend, &mut to_engine);
        let _ = to_engine.shutdown(Shutdown::Write);
    })?;
    let (mut from_engine, mut to_backend) = (engine.try_clone()?, socket.copy()?);
    let _ = io::copy(&mut from_engine, &mut to_backend);
    let _ = socket.hang_up();
    let _ = engine.shutdown(Shutdown::Both);
    let _ = up.join();
    Ok(())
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
        .envs(options.env.iter().map(|(name, value)| (name, value)))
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

/// What the runner itself says is the log of the container. What it says of its memory last is kept with the runner.
fn log_runner(child: &mut std::process::Child, running: &Arc<Running>) {
    let Some(stderr) = child.stderr.take() else {
        running.silent.store(true, Ordering::Release);
        return;
    };
    let logged = Arc::clone(running);
    let logging = std::thread::Builder::new().name("am-agent-log".to_owned()).spawn(move || {
        for line in BufReader::new(stderr).split(b'\n') {
            let Ok(line) = line else { break };
            let line = String::from_utf8_lossy(&line);
            let line = line.trim_end_matches('\r');
            if speaks_of_memory(line) {
                let mut said = logged.said.lock().unwrap_or_else(PoisonError::into_inner);
                if said.as_ref().is_none_or(|(when, _)| when.elapsed() >= SAID_TOGETHER) {
                    *said = Some((Instant::now(), line.trim().chars().take(LONGEST_LINE).collect()));
                }
            }
            say(&format!("[{}] {line}", logged.runtime));
        }
        logged.silent.store(true, Ordering::Release);
    });
    if logging.is_err() {
        running.silent.store(true, Ordering::Release);
    }
}

/// Whether a line of the error output of a runner says that its runtime has no memory left : each runtime says it in words
/// of its own (`JavaScript heap out of memory`, `Fatal JavaScript out of memory`), and so does a native package
/// (`memory allocation of … bytes failed`, `cannot allocate memory`).
fn speaks_of_memory(line: &str) -> bool {
    let line = line.to_ascii_lowercase();
    line.contains("memory")
        && ["out of memory", "outofmemory", "exhausted", "allocat", "memory limit"]
            .iter()
            .any(|word| line.contains(word))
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
    let running = state.starts(child.id(), runtime);
    log_runner(&mut child, &running);
    let ended = loop {
        // A runner which ended closes the connection : its backend learns it at once, and finds here why.
        match child.try_wait() {
            Ok(None) => {}
            Ok(Some(status)) => break Ok(Some(status)),
            Err(error) => break Err(error),
        }
        // The agent is stopped, or the backend hung up : the runner goes with it.
        let millis = i32::try_from(LOOK_EVERY.as_millis()).unwrap_or(100);
        if state.ending.load(Ordering::Acquire) || sys::hung_up(watched.as_raw_fd(), millis).unwrap_or(false) {
            let _ = child.kill();
            let _ = child.wait();
            break Ok(None);
        }
    };
    match ended {
        Ok(Some(status)) => {
            state.ended(&running, status);
            Ok(())
        }
        Ok(None) => {
            state.lets_go(&running);
            Ok(())
        }
        Err(error) => {
            state.lets_go(&running);
            Err(error)
        }
    }
}

/// The bytes of the connection are copied to the pipes of the runner and back.
#[cfg(not(unix))]
fn run<W: Wire>(socket: W, mut command: Command, runtime: &str, program: &str, state: &State) -> io::Result<()> {
    command.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return refuse(socket, &format!("{program} : {error}")),
    };
    let running = state.starts(child.id(), runtime);
    log_runner(&mut child, &running);
    let (Some(mut stdin), Some(mut stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        state.lets_go(&running);
        return refuse(socket, "The runner has no pipes.");
    };
    let mut from_backend = socket.copy()?;
    let mut to_backend = socket.copy()?;
    let down = std::thread::spawn(move || {
        let _ = io::copy(&mut from_backend, &mut stdin);
    });
    let _ = io::copy(&mut stdout, &mut to_backend);
    // A runner which ended by itself says why before its connection closes.
    match child.try_wait() {
        Ok(Some(status)) => state.ended(&running, status),
        _ => state.lets_go(&running),
    }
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
    end_of(&socket)
}

/// What the operating system is asked directly : whether the other side of a socket hung up, without reading
/// what it sent (that is the runner's to read), no huge pages for the runners, the size of a page of memory.
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "calls of the C library the standard library does not offer : poll, recv, prctl, sysconf and kill"
)]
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
        #[cfg(target_os = "linux")]
        fn sysconf(name: c_int) -> std::ffi::c_long;
        fn kill(process: c_int, signal: c_int) -> c_int;
    }

    const SIGKILL: c_int = 9;

    /// The bytes of a page of memory (`_SC_PAGESIZE`) : 4 KB on most machines, 16 KB or 64 KB on some of ARM.
    #[cfg(target_os = "linux")]
    pub(super) fn page_size() -> u64 {
        const SC_PAGESIZE: c_int = 30;
        // SAFETY: `sysconf` takes a number and gives one.
        let bytes = unsafe { sysconf(SC_PAGESIZE) };
        u64::try_from(bytes).ok().filter(|bytes| *bytes > 0).unwrap_or(4096)
    }

    /// Ends a process (`SIGKILL`) : a runner this agent started and did not wait for yet, so its number is its own.
    pub(super) fn end(process: u32) {
        let Ok(process) = c_int::try_from(process) else { return };
        if process > 1 {
            // SAFETY: `kill` takes two numbers and touches nothing of the caller ; a process which is gone is an error.
            let _ = unsafe { kill(process, SIGKILL) };
        }
    }

    /// Ends the processes of a group (`SIGKILL`) : the ones a program of the backend started, whose group is its own.
    pub(super) fn end_group(leader: u32) {
        let Ok(group) = c_int::try_from(leader) else { return };
        // (0 and 1 are no group of a program : `kill(-1)` would end every process it may.)
        if group > 1 {
            // SAFETY: `kill` takes two numbers and touches nothing of the caller ; a group which is gone is an error.
            let _ = unsafe { kill(-group, SIGKILL) };
        }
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

    /// Reads one frame of an agent : its length, then that many bytes.
    #[cfg(unix)]
    fn read_frame(stream: &mut TcpStream) -> Vec<u8> {
        use std::io::Read as _;

        let mut length = [0_u8; 4];
        stream.read_exact(&mut length).expect("a frame");
        let mut frame = vec![0_u8; u32::from_be_bytes(length) as usize];
        stream.read_exact(&mut frame).expect("its bytes");
        frame
    }

    /// An agent in this process, which works in a folder of its own.
    #[cfg(unix)]
    struct Working {
        address: SocketAddr,
        stopper: Stopper,
        serving: Option<std::thread::JoinHandle<()>>,
        work: PathBuf,
    }

    #[cfg(unix)]
    impl Working {
        fn new(name: &str) -> Self {
            let work = std::env::temp_dir().join(format!("am-agent-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&work);
            std::fs::create_dir_all(&work).expect("a folder");
            let agent = Agent::bind(Options {
                address: SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
                work: Some(work.clone()),
                token: Some("the token".to_owned()),
                wait_for_first: Duration::from_secs(60),
                ..Options::default()
            })
            .expect("bound");
            let address = agent.local_addr().expect("its address");
            let stopper = agent.stopper();
            let serving = Some(std::thread::spawn(move || agent.serve()));
            Self { address, stopper, serving, work }
        }

        /// A connection whose first frame is `frame`, with what the agent answered it.
        fn asks(&self, frame: &[u8]) -> (TcpStream, String) {
            use std::io::Write as _;

            let mut stream = TcpStream::connect(self.address).expect("the agent is reached");
            stream.set_read_timeout(Some(Duration::from_secs(20))).expect("a patience");
            stream.write_all(frame).expect("asked");
            let answer = String::from_utf8(read_frame(&mut stream)).expect("text");
            (stream, answer)
        }

        /// A connection which starts a program, with these frames sent.
        fn starts(&self, frames: &[(u8, &[u8])]) -> TcpStream {
            use std::io::Write as _;

            let (mut stream, answer) = self.asks(&start_frame(Some("the token")));
            assert_eq!(answer.as_bytes(), STARTING);
            for (kind, holds) in frames {
                stream.write_all(&guest::frame(*kind, holds)).expect("sent");
            }
            stream
        }
    }

    #[cfg(unix)]
    impl Drop for Working {
        fn drop(&mut self) {
            self.stopper.stop();
            let _ = self.serving.take().map(std::thread::JoinHandle::join);
            let _ = std::fs::remove_dir_all(&self.work);
        }
    }

    /// What a program says until it ended : its output, its errors, and its last frame.
    #[cfg(unix)]
    fn heard(stream: &mut TcpStream) -> (String, String, (u8, String)) {
        let (mut output, mut errors) = (String::new(), String::new());
        loop {
            let (kind, holds) = guest_frame(stream).expect("a frame").expect("not the end yet");
            let text = String::from_utf8_lossy(&holds).into_owned();
            match kind {
                guest::OUTPUT => output.push_str(&text),
                guest::ERRORS => errors.push_str(&text),
                guest::STARTED => {}
                last => return (output, errors, (last, text)),
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_program_of_the_backend_runs_in_the_sandbox_with_its_files_and_variables() {
        use std::io::Write as _;

        let agent = Working::new("guest");
        let launch = Launch {
            program: "sh".to_owned(),
            args: vec![
                "-c".to_owned(),
                "cat part.txt; printf '%s' \"$KEY\"; echo {work} >&2; read said; echo \"read $said\"; exit 7"
                    .to_owned(),
            ],
            env: vec![("FROM_LAUNCH".to_owned(), "1".to_owned())],
        };
        let mut stream = agent.starts(&[
            (guest::FILE, b"app/deep/part.txt\nthe\nfile\n"),
            (guest::FILE, b"app/old.txt\ngoes"),
            (guest::REMOVE, b"app/old.txt"),
            (guest::REMOVE, b"app/never-there"),
            (guest::VARIABLE, b"KEY=-----BEGIN KEY-----\nline=two\n"),
            (guest::FOLDER, b"app/deep"),
            (guest::LAUNCH, launch.write().as_bytes()),
            (guest::INPUT, b"hel"),
            (guest::INPUT, b"lo\n"),
        ]);
        let (output, errors, ended) = heard(&mut stream);
        assert_eq!(output, "the\nfile\n-----BEGIN KEY-----\nline=two\nread hello\n");
        assert_eq!(errors.trim(), path_text(&agent.work));
        assert_eq!(ended, (guest::ENDED, "7".to_owned()));
        assert!(agent.work.join("app/deep/part.txt").is_file() && !agent.work.join("app/old.txt").exists());
        // What can not be done is said, and nothing is written out of the folder.
        for (frames, says) in [
            (vec![(guest::FILE, b"../out.txt\nx".as_slice())], "no path below"),
            (vec![(guest::FILE, b"/etc/am-out\nx".as_slice())], "no path below"),
            (vec![(guest::VARIABLE, b"no value".as_slice())], "no name"),
            (vec![(guest::LAUNCH, b"program am-no-such-program\n".as_slice())], "am-no-such-program"),
            (vec![(b'?', b"".as_slice())], "of a kind which is none"),
        ] {
            let mut stream = agent.starts(&frames);
            let (_, _, (kind, said)) = heard(&mut stream);
            assert!(kind == guest::REFUSED && said.contains(says), "{said}");
        }
        // The program ends with its connection, and so does what it started.
        let mark = agent.work.join("alive");
        let runs = format!("(while true; do date > '{}'; sleep 0.05; done) & echo up; wait", mark.display());
        let launch = Launch { program: "sh".to_owned(), args: vec!["-c".to_owned(), runs], env: Vec::new() };
        let mut stream = agent.starts(&[(guest::LAUNCH, launch.write().as_bytes())]);
        assert_eq!(guest_frame(&mut stream).expect("a frame").expect("started").0, guest::STARTED);
        assert_eq!(guest_frame(&mut stream).expect("a frame"), Some((guest::OUTPUT, b"up\n".to_vec())));
        stream.flush().expect("nothing waits");
        drop(stream);
        let until = Instant::now() + Duration::from_secs(10);
        while !agent.stopper.serves_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(200));
        let _ = std::fs::remove_file(&mark);
        std::thread::sleep(Duration::from_millis(300));
        assert!(!mark.exists(), "what the program started writes no more");
    }

    #[cfg(unix)]
    #[test]
    fn a_port_of_the_sandbox_is_reached_and_a_port_of_the_backend_is_there() {
        use std::io::{Read as _, Write as _};

        let agent = Working::new("ports");
        // Something listens in the sandbox : it answers what it is sent in capitals.
        let program = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a program");
        let port = program.local_addr().expect("its port").port();
        std::thread::spawn(move || {
            for accepted in program.incoming() {
                let Ok(mut stream) = accepted else { return };
                let mut piece = [0_u8; 64];
                while let Ok(read) = stream.read(&mut piece) {
                    if read == 0 || stream.write_all(&piece[..read].to_ascii_uppercase()).is_err() {
                        break;
                    }
                }
            }
        });
        let (mut stream, answer) = agent.asks(&port_frame(port, Some("the token")));
        assert_eq!(answer.as_bytes(), CONNECTED);
        stream.write_all(b"hello").expect("written");
        let mut said = [0_u8; 5];
        stream.read_exact(&mut said).expect("answered");
        assert_eq!(&said, b"HELLO");
        drop(stream);
        let free = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).and_then(|free| free.local_addr()).expect("a port");
        let (_, answer) = agent.asks(&port_frame(free.port(), Some("the token")));
        assert!(answer.contains("Nothing answers on the port"), "{answer}");
        for frame in [port_frame(port, None), forward_frame(port, Some("wrong")), start_frame(None)] {
            assert!(agent.asks(&frame).1.contains("refused"), "nothing without the token");
        }

        // A port which leads to the backend : two of its connections wait, a program of the sandbox takes the first.
        let forwarded = free.port();
        let (hung_up, answer) = agent.asks(&forward_frame(forwarded, Some("the token")));
        assert_eq!(answer.as_bytes(), FORWARDING);
        let (mut waits, answer) = agent.asks(&forward_frame(forwarded, Some("the token")));
        assert_eq!(answer.as_bytes(), FORWARDING);
        // One the backend gave up is passed over.
        drop(hung_up);
        std::thread::sleep(LOOK_EVERY * 3);
        let mut program = TcpStream::connect((Ipv4Addr::LOCALHOST, forwarded)).expect("the port is there");
        program.set_read_timeout(Some(Duration::from_secs(20))).expect("a patience");
        assert_eq!(read_frame(&mut waits), TAKEN);
        program.write_all(b"GET").expect("written");
        let mut asked = [0_u8; 3];
        waits.read_exact(&mut asked).expect("the backend reads it");
        waits.write_all(b"200").expect("answered");
        let mut answered = [0_u8; 3];
        program.read_exact(&mut answered).expect("the program reads it");
        assert_eq!((&asked, &answered), (b"GET", b"200"));
        // A program which comes before a connection of the backend waits for one.
        let mut early = TcpStream::connect((Ipv4Addr::LOCALHOST, forwarded)).expect("the port is there");
        early.write_all(b"early").expect("written");
        std::thread::sleep(Duration::from_millis(100));
        let (mut late, answer) = agent.asks(&forward_frame(forwarded, Some("the token")));
        assert_eq!(answer.as_bytes(), FORWARDING);
        assert_eq!(read_frame(&mut late), TAKEN);
        let mut asked = [0_u8; 5];
        late.read_exact(&mut asked).expect("the backend reads it");
        assert_eq!(&asked, b"early");
        // The end of one side is the end of the other.
        drop(late);
        assert_eq!(early.read(&mut [0_u8; 8]).expect("the end"), 0);
        // A port something listens on already is not taken from it.
        let (_, answer) = agent.asks(&forward_frame(port, Some("the token")));
        assert!(answer.contains("can not be listened on"), "{answer}");
    }

    /// Runners written in the language of the shell : how each ends says what the agent makes of it.
    #[cfg(unix)]
    fn runners_of_the_shell(name: &str, runners: &[(&str, &str)]) -> PathBuf {
        let home = std::env::temp_dir().join(format!("am-agent-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        for (runtime, script) in runners {
            let folder = home.join(runtime);
            std::fs::create_dir_all(&folder).expect("a folder");
            std::fs::write(folder.join("run.sh"), script).expect("a script");
            let launch = Launch { program: "sh".to_owned(), args: vec!["{dir}/run.sh".to_owned()], env: Vec::new() };
            std::fs::write(folder.join(LAUNCH_FILE), launch.write()).expect("a launch file");
        }
        home
    }

    /// What the backend is told of the runners of a sandbox : the ones which are there, and why the others ended. A runner
    /// the backend hung up on ended for no reason of its own : it is not told.
    #[cfg(unix)]
    #[test]
    fn the_backend_is_told_what_became_of_the_runners() {
        use std::io::Read as _;

        let home = runners_of_the_shell(
            "usage",
            &[
                ("stays", "cat"),
                ("ends", "read said; exit 3"),
                (
                    "full",
                    "read said; echo 'some line' >&2; echo '# Fatal JavaScript out of memory: Reached heap limit' >&2; echo ' 3: v8::FatalProcessOutOfMemory(char const*)' >&2; kill -ABRT $$",
                ),
                ("killed", "read said; echo 'talks of memory at length' >&2; kill -KILL $$"),
            ],
        );
        let agent = Agent::bind(Options {
            address: SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
            home: home.clone(),
            work: None,
            token: Some("the token".to_owned()),
            wait_for_first: Duration::from_secs(60),
            linger: Duration::from_secs(60),
            ..Options::default()
        })
        .expect("bound");
        let (address, stopper) = (agent.local_addr().expect("its address"), agent.stopper());
        let serving = std::thread::spawn(move || agent.serve());
        let opens = |runtime: &str| {
            let mut stream = TcpStream::connect(address).expect("the agent is reached");
            stream.set_read_timeout(Some(Duration::from_secs(20))).expect("a patience");
            stream.write_all(&open_frame(runtime, Some("the token"))).expect("asked");
            stream
        };
        let told = || {
            let mut stream = TcpStream::connect(address).expect("the agent is reached");
            stream.set_read_timeout(Some(Duration::from_secs(20))).expect("a patience");
            stream.write_all(&usage_frame(Some("the token"))).expect("asked");
            let answer = String::from_utf8(read_frame(&mut stream)).expect("text");
            // Said once : the connection is over.
            assert_eq!(stream.read(&mut [0_u8; 8]).expect("the end"), 0);
            answer
        };
        assert_eq!(told(), r#"{"t":"usage","full":0,"runners":[],"ended":[]}"#);

        let stays = opens("stays");
        for runtime in ["ends", "full", "killed"] {
            let mut stream = opens(runtime);
            stream.write_all(b"go\n").expect("written");
            // The connection of a runner which ended is closed once the agent knows why.
            assert_eq!(stream.read(&mut [0_u8; 8]).expect("the end"), 0, "{runtime}");
            assert!(told().contains(&format!(r#""runtime":"{runtime}","why""#)), "{runtime} : {}", told());
        }
        // One more runner, which is there before the backend hangs up on it.
        let count_of = |wanted: usize| {
            let until = Instant::now() + Duration::from_secs(20);
            while told().matches(r#""runtime":"stays""#).count() != wanted && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        let more = opens("stays");
        count_of(2);
        drop(more);
        count_of(1);
        let answer = told();
        let (there, ended) = answer.split_once(r#""ended":"#).expect("both lists");
        assert_eq!(there.matches(r#""runtime":"stays""#).count(), 1, "{answer}");
        assert!(!ended.contains("stays"), "the backend hung up on it : {answer}");
        assert!(ended.contains(r#""runtime":"ends","why":"","how":"exit code 3","said":"""#), "{answer}");
        assert!(
            ended.contains(r##""runtime":"full","why":"heap","how":"signal 6","said":"# Fatal JavaScript out of memory: Reached heap limit""##),
            "{answer}"
        );
        // Killed by somebody, while nothing says that memory was short.
        assert!(ended.contains(r#""runtime":"killed","why":"","how":"signal 9","said":"""#), "{answer}");
        assert!(there.contains(r#""full":1"#), "{answer}");
        // Nothing without the token.
        let mut stranger = TcpStream::connect(address).expect("the agent is reached");
        stranger.set_read_timeout(Some(Duration::from_secs(20))).expect("a patience");
        stranger.write_all(&usage_frame(None)).expect("asked");
        assert!(String::from_utf8(read_frame(&mut stranger)).expect("text").contains("refused"));
        drop(stays);
        stopper.stop();
        serving.join().expect("the agent ended");
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Who is ended because of memory : one which takes more than a runner may, else the one which holds the most once the
    /// sandbox is nearly full.
    #[test]
    fn the_runner_which_fills_the_memory_is_the_one_which_ends() {
        const MB: u64 = 1024 * 1024;
        let sandbox = |now: u64, most: u64| Some(memory::Held { now: now * MB, most: Some(most * MB) });
        let held = [40 * MB, 180 * MB, 20 * MB];
        // The room a sandbox keeps : a sixteenth of what it may take, 16 MB at the least and 128 MB at the most.
        for (most, room) in [(128, 16), (256, 16), (512, 32), (1024, 64), (2048, 128), (65536, 128)] {
            assert_eq!(nearly(most * MB), (most - room) * MB, "{most} MB");
        }
        assert_eq!(too_much(&held, None, sandbox(239, 256)), None, "there is room yet");
        assert_eq!(too_much(&held, None, sandbox(240, 256)), Some((1, FULL_SANDBOX)));
        // The limit of one runner comes first, whatever the sandbox holds.
        assert_eq!(too_much(&held, Some(180 * MB), sandbox(100, 256)), None);
        assert_eq!(too_much(&held, Some(100 * MB), sandbox(250, 256)), Some((1, FULL_RUNNER)));
        assert_eq!(too_much(&held, Some(30 * MB), None), Some((0, FULL_RUNNER)));
        // A program the code started fills it : ending a runner would not end that.
        assert_eq!(too_much(&held, None, sandbox(500, 512)), None);
        // It is looked at closely from half of a limit on.
        assert!(!is_near(&held, Some(360 * MB), sandbox(128, 256)) && is_near(&held, None, sandbox(129, 256)));
        assert!(is_near(&held, Some(350 * MB), None) && !is_near(&held, None, None));
        // Nothing holds it, or nobody is there.
        assert_eq!(too_much(&held, None, Some(memory::Held { now: 900 * MB, most: None })), None);
        assert_eq!((too_much(&held, None, None), too_much(&[], Some(1), sandbox(256, 256))), (None, None));
    }

    /// What rests is looked at as any other sandbox : looking closely takes a part of a processor.
    #[test]
    fn a_sandbox_is_looked_at_closely_only_while_it_grows() {
        const MB: u64 = 1024 * 1024;
        let began = Instant::now();
        let at = |millis: u64| began + Duration::from_millis(millis);
        let mut growth = Growth::default();
        assert!(growth.is_on(300 * MB, at(0)), "from nothing");
        // Nothing more than noise since : a moment later it rests.
        assert!(growth.is_on(300 * MB + 4096, at(900)));
        assert!(!growth.is_on(300 * MB + 8192, at(1001)) && !growth.is_on(300 * MB, at(9000)));
        // Slow growth counts once it comes to enough, whatever each look saw of it.
        assert!(!growth.is_on(300 * MB + MB / 2, at(9100)));
        assert!(growth.is_on(301 * MB, at(9200)));
        // What was given back and is taken again is growth too.
        assert!(!growth.is_on(100 * MB, at(20_000)));
        assert!(growth.is_on(150 * MB, at(20_100)));
    }

    /// The kernel ends two runners at once now and then : what the first one held is not given back yet when another process of
    /// the sandbox needs memory.
    #[test]
    fn every_runner_the_kernel_ended_is_told_so() {
        let (start, mut runners) = (Instant::now(), Runners::default());
        let at = |millis: u64| start + Duration::from_millis(millis);
        assert!(!runners.is_by_kernel(true, 0, at(0)), "killed by somebody else");
        // Two at once : both are told, and a third one which is killed is not.
        assert!(runners.is_by_kernel(true, 2, at(10)) && runners.is_by_kernel(true, 2, at(15)));
        assert!(!runners.is_by_kernel(true, 2, at(20)));
        // The one which ended by itself saw it first.
        assert!(!runners.is_by_kernel(false, 3, at(30)) && runners.is_by_kernel(true, 3, at(330)));
        // Another one while the last is told.
        assert!(runners.is_by_kernel(true, 4, at(400)) && runners.is_by_kernel(true, 5, at(410)));
        // A program the code of a run started was the one : a runner which is killed later is not taken for it.
        assert!(!runners.is_by_kernel(false, 6, at(500)) && !runners.is_by_kernel(true, 6, at(2500)));
        assert!(runners.is_by_kernel(true, 7, at(2510)));
        assert!(!runners.is_by_kernel(true, 7, at(2520)));
    }

    #[test]
    fn what_the_system_says_of_memory_is_read_in_both_versions_of_the_control_groups() {
        // The second version : `file` also counts the shared memory, the lists of files do not.
        let second = "anon 104857600\nfile 62914560\nkernel 2097152\nshmem 10485760\ninactive_anon 1\ninactive_file 41943040\nactive_file 10485760\nslab_reclaimable 1048576\nslab_unreclaimable 524288\n";
        assert_eq!(memory::not_given_back(170_000_000, second), 170_000_000 - 41_943_040 - 10_485_760 - 1_048_576);
        // The first one : its own numbers and the ones of the groups below it.
        let first = "cache 5\nrss 7\ninactive_file 1\nactive_file 1\ntotal_cache 5\ntotal_inactive_file 3\ntotal_active_file 2\n";
        assert_eq!(memory::not_given_back(100, first), 95);
        assert_eq!(memory::not_given_back(1, second), 0, "a number read a moment later is no smaller than nothing");
        assert_eq!((memory::limit("max\n"), memory::limit("536870912\n")), (None, Some(536_870_912)));
        assert_eq!(memory::limit("9223372036854771712\n"), None, "the most a number of pages can be is no limit");
        let events = "low 0\nhigh 0\nmax 12\noom 3\noom_kill 2\noom_group_kill 0\n";
        assert_eq!((memory::field(events, "oom_kill"), memory::field(events, "oom")), (Some(2), Some(3)));
        assert_eq!(memory::field("oom_kill_disable 0\nunder_oom 0\noom_kill 4\n", "oom_kill"), Some(4));
        assert_eq!(memory::field(events, "nothing"), None);
        // What a process holds without the pages of its files, which every runner shares.
        assert_eq!(memory::own_pages("150000 13056 7930 20000 0 40000 0\n"), Some(5126));
        assert_eq!((memory::own_pages(""), memory::own_pages("1 2")), (None, None));
    }

    #[test]
    fn the_last_words_of_each_runtime_are_told_from_what_it_says_otherwise() {
        for line in [
            "FATAL ERROR: Reached heap limit Allocation failed - JavaScript heap out of memory",
            "# Fatal JavaScript out of memory: Ineffective mark-compacts near heap limit",
            "memory allocation of 1048576 bytes failed",
            "terminate called : cannot allocate memory",
            "Out of memory.",
        ] {
            assert!(speaks_of_memory(line), "{line}");
        }
        for line in ["", "Error: Cannot find module 'memory-cache'", "listening", "warning: memory usage is high"] {
            assert!(!speaks_of_memory(line), "{line}");
        }
    }

    /// What a container is told of the memory of its runners. An agent in the process of a backend watches no container.
    #[test]
    fn an_agent_watches_only_a_container_of_its_own() {
        let quiet = Options::default();
        assert_eq!((quiet.runner_memory, quiet.in_container), (None, false));
        assert!(Options::from_env().in_container);
    }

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
        assert_eq!(asked(&body(start_frame(None)), None), Ok(Asked::Start));
        assert_eq!(asked(&body(usage_frame(Some("t"))), Some("t")), Ok(Asked::Usage));
        assert_eq!(asked(&body(port_frame(8000, None)), None), Ok(Asked::Port(8000)));
        assert_eq!(asked(&body(forward_frame(54321, Some("t"))), Some("t")), Ok(Asked::Forward(54321)));
        for none in ["0", "65536", "-1", "http"] {
            let frame = format!(r#"{{"t":"port","port":"{none}"}}"#);
            assert_eq!(asked(frame.as_bytes(), None), Err(format!("'{none}' is no port.")));
        }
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
