//! A sandbox which houses programs of the backend : the Edge Functions of a Supabase project, each a process of Deno.
//!
//! A house is a sandbox like the others, made from the image of an environment ([`Plan`] says that it is one), with the
//! launcher of API Maker as its program. No runner starts in it. Through the launcher the backend ([`House`]) :
//!
//! - sends files and starts a program with them ([`House::start`]) : a [`Guest`], whose output comes back, and which ends
//!   when the backend lets it go. The files are kept : only the ones which changed are sent again ;
//! - connects to what a guest listens on, inside ([`House::connect`]) : no port of the sandbox is published ;
//! - gives its guests ports of its own machine at the same address they have there ([`House::forward`]) : a function which
//!   calls `http://127.0.0.1:54321` reaches the server, whatever stands between a container and its machine (a firewall, a
//!   database which listens on `127.0.0.1` alone).
//!
//! The guests of a house keep it : it goes when none is left and nothing used it for a while, or once another image takes
//! its place and its last guest ended.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use am_agent::guest;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

use crate::Error;
use crate::through::{Stream, ThroughAgent, read_answer};

/// What a sandbox which houses programs of the backend is, for its environment ([`crate::Environment::house`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    /// A volume of Docker and its place in the sandbox : what stays from one sandbox to the next (the packages Deno
    /// fetched). A sandbox of this machine ([`crate::LocalHost`]) has none.
    pub volume: Option<(String, String)>,
    /// The most the sandbox may take of the machine.
    pub limits: Limits,
}

/// The most a sandbox may take of its machine. The default : no limit.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Limits {
    /// Its memory, in bytes.
    pub memory: Option<u64>,
    /// Its processors : `1.5` is one and a half.
    pub processors: Option<f64>,
    /// Its shared memory (`/dev/shm`), in bytes. `None` : the 64 MB the engine gives a container.
    pub shared_memory: Option<u64>,
}

/// How many connections of the backend wait for the programs of a house, for each port which is forwarded. One which was
/// taken is followed by another at once : a burst of more waits a moment.
const WAITING: usize = 4;
/// How long the launcher of a sandbox may take to answer a connection.
const ANSWERS_WITHIN: Duration = Duration::from_secs(20);
/// How long a program may take to be started : its files are written first.
const STARTS_WITHIN: Duration = Duration::from_secs(60);

/// The guests of a sandbox, and what was sent to it.
#[derive(Debug, Default)]
pub(crate) struct Guests {
    /// The programs which run.
    running: AtomicUsize,
    /// The files which are there, with a name for what each holds. Held while files are sent.
    files: tokio::sync::Mutex<HashMap<String, u64>>,
    /// The ports which lead to this machine.
    forwarded: parking_lot::Mutex<HashSet<u16>>,
    /// The sandbox was taken out of use, or removed.
    pub(crate) over: AtomicBool,
}

impl Guests {
    /// The programs which run.
    pub(crate) fn running(&self) -> usize {
        self.running.load(Ordering::Acquire)
    }
}

/// A program for a house.
#[derive(Debug, Clone, Default)]
pub struct Program {
    /// Its files : paths below the folder the runners work in, and what they hold.
    pub files: Vec<(String, Arc<[u8]>)>,
    /// The folder below that one its files are the whole of : what is there and is not among them goes.
    pub whole: Option<String>,
    /// Its variables, over the ones of the image.
    pub variables: Vec<(String, String)>,
    /// The folder it works in, below the same one.
    pub folder: String,
    /// The program and its arguments. `{work}` : the folder the runners work in.
    pub launch: crate::Launch,
    /// What it reads first on its standard input.
    pub input: Vec<u8>,
}

/// Takes what a guest writes, a piece at a time : whether it is its error output, and the piece.
pub type Heard = Box<dyn FnMut(bool, &[u8]) + Send>;

/// Why a guest does not run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotStarted {
    /// The sandbox does not answer (any more) : another one may.
    NoHouse(String),
    /// The sandbox could not start it, in words.
    Refused(String),
}

impl std::fmt::Display for NotStarted {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoHouse(why) => write!(formatter, "the sandbox does not answer : {why}"),
            Self::Refused(why) => formatter.write_str(why),
        }
    }
}

/// A sandbox of an account which houses programs of the backend ([`crate::Sandboxes::house`]).
#[derive(Debug, Clone)]
pub struct House {
    pub(crate) name: String,
    pub(crate) image: String,
    pub(crate) limits: Limits,
    pub(crate) through: ThroughAgent,
    pub(crate) guests: Arc<Guests>,
    /// When something last used the sandbox.
    pub(crate) used: Arc<parking_lot::Mutex<std::time::Instant>>,
    /// The sandbox is on this machine itself : its loopback is the one of the backend.
    pub(crate) is_here: bool,
}

impl House {
    /// The name of the sandbox : another sandbox has another one.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The image it runs from.
    #[must_use]
    pub fn image(&self) -> &str {
        &self.image
    }

    /// The most it may take of its machine.
    #[must_use]
    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// Whether it takes no more programs : another sandbox took its place, or it was removed.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.guests.over.load(Ordering::Acquire)
    }

    /// Whether its programs are processes of this machine ([`crate::LocalHost`]) : a path is the same in it.
    #[must_use]
    pub fn is_here(&self) -> bool {
        self.is_here
    }

    /// A connection to what a guest listens on, on the loopback of the sandbox.
    ///
    /// # Errors
    ///
    /// When the sandbox does not answer, or nothing listens there.
    pub async fn connect(&self, port: u16) -> std::io::Result<Box<dyn Stream>> {
        *self.used.lock() = std::time::Instant::now();
        self.through.port(port).await
    }

    /// Gives the guests a port of this machine at the same address : `127.0.0.1:<port>` in the sandbox is
    /// `127.0.0.1:<port>` here, from now on and for as long as the sandbox is there. Nothing for a sandbox of this machine.
    pub fn forward(&self, port: u16) {
        if self.is_here || !self.guests.forwarded.lock().insert(port) {
            return;
        }
        for _ in 0..WAITING {
            tokio::spawn(wait_for_guests(self.through.clone(), Arc::downgrade(&self.guests), port));
        }
    }

    /// Starts a program : its files are sent first, the ones which are not there as they are now.
    ///
    /// # Errors
    ///
    /// See [`NotStarted`].
    pub async fn start(&self, program: &Program, heard: Heard) -> Result<Guest, NotStarted> {
        let gone = |error: std::io::Error| NotStarted::NoHouse(error.to_string());
        *self.used.lock() = std::time::Instant::now();
        let mut stream = self.through.start().await.map_err(gone)?;
        // One program at a time sends files : what is there is known then.
        let mut there = self.guests.files.lock().await;
        let mut frames = Vec::new();
        let mut sent: Vec<(String, u64)> = Vec::new();
        for (path, holds) in &program.files {
            let named = named(holds);
            if there.get(path) != Some(&named) {
                let mut file = Vec::with_capacity(path.len() + 1 + holds.len());
                file.extend_from_slice(path.as_bytes());
                file.push(b'\n');
                file.extend_from_slice(holds);
                frames.extend_from_slice(&guest::frame(guest::FILE, &file));
                sent.push((path.clone(), named));
            }
        }
        let gone_files: Vec<String> = match &program.whole {
            Some(whole) => {
                let below = format!("{}/", whole.trim_end_matches('/'));
                let kept: HashSet<&str> = program.files.iter().map(|(path, _)| path.as_str()).collect();
                there.keys().filter(|path| path.starts_with(&below) && !kept.contains(path.as_str())).cloned().collect()
            }
            None => Vec::new(),
        };
        for path in &gone_files {
            frames.extend_from_slice(&guest::frame(guest::REMOVE, path.as_bytes()));
        }
        if !program.folder.is_empty() {
            frames.extend_from_slice(&guest::frame(guest::FOLDER, program.folder.as_bytes()));
        }
        for (name, value) in &program.variables {
            frames.extend_from_slice(&guest::frame(guest::VARIABLE, format!("{name}={value}").as_bytes()));
        }
        frames.extend_from_slice(&guest::frame(guest::LAUNCH, program.launch.write().as_bytes()));
        if !program.input.is_empty() {
            frames.extend_from_slice(&guest::frame(guest::INPUT, &program.input));
        }
        let (mut reads, mut writes) = tokio::io::split(stream_of(&mut stream));
        let started = tokio::time::timeout(STARTS_WITHIN, async {
            // Read while it is written : a sandbox which refuses the first file reads no other one.
            let (written, answered) = tokio::join!(
                async {
                    writes.write_all(&frames).await?;
                    writes.flush().await
                },
                read_frame(&mut reads)
            );
            match answered {
                Ok((guest::STARTED, _)) => written.map_err(gone),
                Ok((guest::REFUSED, why)) => Err(NotStarted::Refused(String::from_utf8_lossy(&why).trim().to_owned())),
                Ok((kind, _)) => Err(NotStarted::NoHouse(format!("an answer of a kind which is none ({kind})"))),
                Err(error) => Err(gone(error)),
            }
        })
        .await
        .unwrap_or_else(|_| Err(NotStarted::NoHouse("it did not start the program in time".to_owned())));
        match started {
            Ok(()) => {
                there.extend(sent);
                for path in gone_files {
                    there.remove(&path);
                }
            }
            Err(why) => {
                // What of the files is there is not known any more : all of them are sent the next time.
                for (path, _) in sent {
                    there.remove(&path);
                }
                return Err(why);
            }
        }
        drop(there);
        Ok(Guest::of(stream, Stay::of(self), heard))
    }
}

/// (The halves of a stream which is kept whole.)
fn stream_of(stream: &mut Box<dyn Stream>) -> &mut Box<dyn Stream> {
    stream
}

/// A name for what a file holds.
fn named(holds: &[u8]) -> u64 {
    let mut hash = crate::docker::Fnv::default();
    hash.add(holds);
    hash.value()
}

/// Reads a frame of the launcher : its kind and what it holds.
async fn read_frame(stream: &mut (impl tokio::io::AsyncRead + Unpin)) -> std::io::Result<(u8, Vec<u8>)> {
    let mut head = [0_u8; 5];
    stream.read_exact(&mut head).await?;
    let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
    if length == 0 || length > guest::MOST {
        return Err(std::io::Error::other("a frame is too long, or holds nothing"));
    }
    let mut holds = vec![0_u8; length - 1];
    stream.read_exact(&mut holds).await?;
    Ok((head[4], holds))
}

/// A program is counted among the guests of its house for as long as this lives.
#[derive(Debug)]
struct Stay {
    guests: Arc<Guests>,
    used: Arc<parking_lot::Mutex<std::time::Instant>>,
}

impl Stay {
    fn of(house: &House) -> Self {
        house.guests.running.fetch_add(1, Ordering::AcqRel);
        Self { guests: Arc::clone(&house.guests), used: Arc::clone(&house.used) }
    }
}

impl Drop for Stay {
    fn drop(&mut self) {
        *self.used.lock() = std::time::Instant::now();
        self.guests.running.fetch_sub(1, Ordering::AcqRel);
    }
}

/// What a guest is told.
enum Told {
    Input(Vec<u8>),
    InputEnds,
    Ends,
}

/// How a guest ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// By itself, with this exit code.
    With(i32),
    /// A signal ended it (the memory of the sandbox was used up), its sandbox went, or it was let go.
    Cut,
}

/// A program which runs in a house. It ends when this is dropped.
#[derive(Debug)]
pub struct Guest {
    told: tokio::sync::mpsc::UnboundedSender<Told>,
    ended: tokio::sync::watch::Receiver<Option<Ended>>,
}

impl Guest {
    fn of(stream: Box<dyn Stream>, stay: Stay, mut heard: Heard) -> Self {
        let (told, mut tells) = tokio::sync::mpsc::unbounded_channel();
        let (ends, ended) = tokio::sync::watch::channel(None);
        let (mut reads, mut writes) = tokio::io::split(stream);
        tokio::spawn(async move {
            // (Ended for who waits only once it is counted no more.)
            let stay = stay;
            let listening = async {
                loop {
                    match read_frame(&mut reads).await {
                        Ok((guest::OUTPUT, piece)) => heard(false, &piece),
                        Ok((guest::ERRORS, piece)) => heard(true, &piece),
                        Ok((guest::ENDED, code)) => {
                            let code = std::str::from_utf8(&code).ok().and_then(|code| code.parse().ok());
                            return code.map_or(Ended::Cut, Ended::With);
                        }
                        Ok(_) => {}
                        Err(_) => return Ended::Cut,
                    }
                }
            };
            tokio::pin!(listening);
            let how = loop {
                tokio::select! {
                    how = &mut listening => break how,
                    told = tells.recv() => {
                        let sent = match told {
                            Some(Told::Input(piece)) => writes.write_all(&guest::frame(guest::INPUT, &piece)).await,
                            Some(Told::InputEnds) => writes.write_all(&guest::frame(guest::INPUT_ENDS, &[])).await,
                            // Its connection is hung up : the launcher ends it.
                            Some(Told::Ends) | None => break Ended::Cut,
                        };
                        if sent.is_err() || writes.flush().await.is_err() {
                            // What it still said is read : its end is the last of it.
                            break listening.await;
                        }
                    }
                }
            };
            let _ = writes.shutdown().await;
            drop(stay);
            ends.send_replace(Some(how));
        });
        Self { told, ended }
    }

    /// Whether it runs.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.ended.borrow().is_none()
    }

    /// Writes on its standard input. Nothing for one which ended.
    pub fn tell(&self, input: &[u8]) {
        let _ = self.told.send(Told::Input(input.to_vec()));
    }

    /// Ends its standard input.
    pub fn end_input(&self) {
        let _ = self.told.send(Told::InputEnds);
    }

    /// Ends it, with every program it started.
    pub fn kill(&self) {
        let _ = self.told.send(Told::Ends);
    }

    /// Waits until it ended.
    pub async fn wait(&self) -> Ended {
        let mut ended = self.ended.clone();
        let how = ended.wait_for(Option::is_some).await;
        how.ok().and_then(|how| *how).unwrap_or(Ended::Cut)
    }
}

/// A connection of the backend waits for the guests of a house which connect to a forwarded port, and is followed by the
/// next one : until the sandbox is gone.
async fn wait_for_guests(through: ThroughAgent, guests: std::sync::Weak<Guests>, port: u16) {
    let mut failed = 0_u32;
    loop {
        if guests.upgrade().is_none_or(|guests| guests.over.load(Ordering::Acquire) && guests.running() == 0) {
            return;
        }
        let waits = match through.forward(port).await {
            Ok(waits) => waits,
            Err(error) => {
                failed += 1;
                if failed == 1 {
                    tracing::debug!(port, %error, "a port of the server could not be given to a sandbox");
                }
                if failed > 20 {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(100) * failed.min(10)).await;
                continue;
            }
        };
        failed = 0;
        let mut program = waits;
        match read_answer(&mut program).await {
            Ok(said) if said == am_agent::TAKEN => {
                tokio::spawn(async move {
                    // (A service may listen on one of the two loopbacks alone.)
                    let here =
                        [SocketAddr::from(([127, 0, 0, 1], port)), SocketAddr::from(([0, 0, 0, 0, 0, 0, 0, 1], port))];
                    match tokio::net::TcpStream::connect(&here[..]).await {
                        Ok(mut here) => {
                            let _ = here.set_nodelay(true);
                            let _ = tokio::io::copy_bidirectional(&mut program, &mut here).await;
                        }
                        Err(error) => {
                            tracing::debug!(port, %error, "a program of a sandbox asked for a port nothing listens on here");
                        }
                    }
                });
            }
            // The sandbox went, or its launcher ended.
            _ => tokio::time::sleep(Duration::from_millis(100)).await,
        }
    }
}

impl ThroughAgent {
    /// A connection to a port of the loopback of the sandbox.
    ///
    /// # Errors
    ///
    /// When the sandbox does not answer, or nothing listens there (what the launcher said).
    pub(crate) async fn port(&self, port: u16) -> std::io::Result<Box<dyn Stream>> {
        self.asks(&am_agent::port_frame(port, Some(self.token())), am_agent::CONNECTED, ANSWERS_WITHIN).await
    }

    /// A connection which starts a program ([`guest`]).
    async fn start(&self) -> std::io::Result<Box<dyn Stream>> {
        self.asks(&am_agent::start_frame(Some(self.token())), am_agent::STARTING, ANSWERS_WITHIN).await
    }

    /// A connection which waits for a program that connects to a port of the loopback of the sandbox.
    async fn forward(&self, port: u16) -> std::io::Result<Box<dyn Stream>> {
        self.asks(&am_agent::forward_frame(port, Some(self.token())), am_agent::FORWARDING, ANSWERS_WITHIN).await
    }
}

impl From<NotStarted> for Error {
    fn from(why: NotStarted) -> Self {
        Self::Sandbox(why.to_string())
    }
}
