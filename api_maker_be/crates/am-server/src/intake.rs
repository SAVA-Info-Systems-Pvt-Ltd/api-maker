//! What the requests may take of the process while they arrive.
//!
//! - **Memory.** A body which is kept in memory while its request is answered (JSON, a text, a form without files, a
//!   request of the encrypted channel) is counted against one budget of the process (`bodyMemoryLimit`) : ten bodies
//!   of 500 MiB at the same time are not 5 GiB of memory, they are as many as the budget holds while the others
//!   wait. A body which waits longer than [`MEMORY_PATIENCE`] is answered that the server is busy (`503`).
//! - **Time.** The whole of a body has to arrive within [`REQUEST_TIMEOUT`], as the Node.js backend has it
//!   (`requestTimeout`) : a caller which sends a byte now and then does not keep a task, a buffer and a connection
//!   for as long as it likes. It is answered `408`, and its connection ends. A long body (a form with large files,
//!   as long as `uploadLimit` lets it be) may take longer while it keeps arriving : at [`LEAST_RATE`] at least since
//!   it started, and without a pause longer than [`LONGEST_PAUSE`]. The limits of the settings say how long a body
//!   may be, not how fast a caller has to send it ; and a caller which sends that much is no caller which sends a
//!   byte now and then. No body is given up sooner than the Node.js backend gives it up.
//! - **Connections.** No more than `maxConnections` are open at the same time : one more waits to be accepted until
//!   one closes, so the process keeps open files for its own work (its databases, its logs, the files it serves).
//!   The web sockets take no more than their share of them ([`web_sockets_for`]) : a web socket stays for hours, and
//!   were the clients of web socket events to hold every connection, no call of an API would find one.

use std::sync::Arc;
use std::time::Duration;

use am_settings::AmSettings;
use bytes::Bytes;
use futures_util::Stream;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::body::BoxError;

/// The whole of a body has to arrive within this long : `requestTimeout` of the Node.js backend, which is the one
/// Node.js has by itself. A body which keeps arriving may take longer ([`LEAST_RATE`], [`LONGEST_PAUSE`]).
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);

/// Past [`REQUEST_TIMEOUT`], a body goes on as long as it arrived at this many bytes a second at least since it
/// started (1 Mbit/s) : a form of 512 MiB has 68 minutes. Its length is bounded by the settings, and so is its time.
pub const LEAST_RATE: u64 = 128 * 1024;

/// Past [`REQUEST_TIMEOUT`], a body which stops arriving for longer than this is given up, however much of it came.
pub const LONGEST_PAUSE: Duration = Duration::from_secs(60);

/// How long a body waits for memory the bodies of other requests hold.
pub const MEMORY_PATIENCE: Duration = Duration::from_secs(30);

/// A body up to this long is not counted against the memory of the bodies : nearly every body is one, and what the
/// connections can hold of them is bounded by how many connections there are.
const NOT_COUNTED: usize = 64 * 1024;

/// A body which does not say its length takes its memory this much at a time.
const STEP: usize = 1 << 20;

/// The memory of the bodies is counted in pieces of this many bytes.
const PIECE: usize = 1024;

/// What a form of several parts is when the settings say 0 (`uploadLimit`, `uploadMaxFiles`).
const DEFAULT_UPLOAD_LIMIT: u64 = 536_870_912;
const DEFAULT_UPLOAD_FILES: u64 = 1000;

/// The longest body which is kept in memory : `bodyLimit` of the settings, or what the Node.js backend takes when
/// the setting is 0 (`DEFAULT_BODY_LIMIT`, 512 MiB).
#[must_use]
pub fn body_limit(setting: u64) -> usize {
    const DEFAULT: u64 = 536_870_912;
    usize::try_from(if setting == 0 { DEFAULT } else { setting }).unwrap_or(usize::MAX)
}

/// The longest form of several parts : `uploadLimit` of the settings, 512 MiB when the setting is 0.
#[must_use]
pub fn upload_limit(setting: u64) -> u64 {
    if setting == 0 { DEFAULT_UPLOAD_LIMIT } else { setting }
}

/// The most files of a form : `uploadMaxFiles` of the settings, 1,000 when the setting is 0.
#[must_use]
pub fn upload_files(setting: u64) -> usize {
    usize::try_from(if setting == 0 { DEFAULT_UPLOAD_FILES } else { setting }).unwrap_or(usize::MAX)
}

/// The most connections a process holds open when the settings do not say : the open files it may have, less
/// what it keeps for itself (an eighth, 64 at the least and 4,096 at the most, and never more than half).
#[must_use]
pub fn connections_for(open_files: u64) -> usize {
    let kept = (open_files / 8).clamp(64, 4096).min(open_files / 2);
    usize::try_from(open_files - kept).unwrap_or(usize::MAX)
}

/// The most web sockets a server which takes `connections` connections holds : the other connections are kept for
/// the calls of its APIs (a sixteenth of them, 64 at the least and 4,096 at the most, and never more than half).
#[must_use]
pub fn web_sockets_for(connections: usize) -> usize {
    let kept = (connections / 16).clamp(64, 4096).min(connections / 2);
    connections - kept
}

/// What reading the body of a request whole gave ([`Intake::read_whole`]).
#[derive(Debug)]
pub enum Whole<E> {
    /// The body, with the memory which is held for it : given back when the request is answered.
    Read(Bytes, Held),
    /// The body is longer than it may be : nothing of it was kept.
    TooLong,
    /// The body did not arrive in the time a body has.
    TooSlow,
    /// The bodies of other requests hold the memory of the bodies, for longer than a body waits.
    Busy,
    /// The connection gave the body up.
    Failed(E),
}

/// Memory of the bodies, held for one of them : given back when this is dropped.
#[derive(Debug, Default)]
pub struct Held {
    permit: Option<OwnedSemaphorePermit>,
    pieces: u32,
}

impl Held {
    /// How many bytes of the memory of the bodies are held.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.pieces as usize * PIECE
    }
}

/// Room for one connection, held while it is open : by its task, and by the web socket it became.
#[derive(Debug, Clone, Default)]
pub struct Connection {
    /// Given back when the last holder of it is dropped.
    _room: Option<Arc<OwnedSemaphorePermit>>,
}

/// Why the pieces of a body stopped coming ([`Intake::pieces`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gone {
    /// The body did not arrive in the time a body has.
    TooSlow,
    /// The connection gave the body up : what it said.
    Failed(String),
}

impl std::fmt::Display for Gone {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooSlow => formatter.write_str("the body did not arrive in time"),
            Self::Failed(said) => formatter.write_str(said),
        }
    }
}

impl std::error::Error for Gone {}

/// The memory the bodies may take together.
#[derive(Debug)]
struct Memory {
    /// A permit is [`PIECE`] bytes.
    permits: Arc<Semaphore>,
    /// How many there are in all.
    pieces: u32,
}

/// What the requests may take of the process while they arrive : see the module.
#[derive(Debug)]
pub struct Intake {
    memory: Option<Memory>,
    /// How long the whole of a body may take to arrive, and how a body which keeps arriving may take longer.
    pace: Pace,
    /// How long a body waits for memory.
    patience: Duration,
    connections: Option<Arc<Semaphore>>,
    most_connections: Option<usize>,
}

/// How long a body may take to arrive : see the module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Pace {
    /// Every body has this long ([`REQUEST_TIMEOUT`]).
    deadline: Duration,
    /// Past the deadline, a body goes on while it arrived at this many bytes a second at least since it started
    /// ([`LEAST_RATE`]). 0 : no body goes on.
    least_rate: u64,
    /// ... and while it did not stop arriving for longer than this ([`LONGEST_PAUSE`]).
    longest_pause: Duration,
}

/// How a body arrives : when it started, how much of it came, and when the last of it came.
#[derive(Debug, Clone, Copy)]
struct Arrival {
    pace: Pace,
    started: tokio::time::Instant,
    bytes: u64,
    last: tokio::time::Instant,
}

impl Arrival {
    fn new(pace: Pace) -> Self {
        let now = tokio::time::Instant::now();
        Self { pace, started: now, bytes: 0, last: now }
    }

    /// Some more of the body came, now.
    fn came(&mut self, bytes: usize) {
        self.bytes = self.bytes.saturating_add(bytes as u64);
        self.last = tokio::time::Instant::now();
    }

    /// When the body is given up unless more of it came by then : the deadline every body has, or later for a body
    /// which keeps arriving.
    fn ends(&self) -> tokio::time::Instant {
        let every = self.started + self.pace.deadline;
        if self.pace.least_rate == 0 {
            return every;
        }
        // As long as what came would take at the least rate, and no longer than the longest pause after the last of
        // it : a long body which came quickly and stopped is given no more time for what it sent.
        let paused_by = self.last.duration_since(self.started).saturating_add(self.pace.longest_pause);
        #[expect(clippy::cast_precision_loss, reason = "a number of bytes : no precision a second notices is lost")]
        let earned = Duration::try_from_secs_f64(self.bytes as f64 / self.pace.least_rate as f64)
            .unwrap_or(Duration::MAX)
            .min(paused_by);
        every.max(self.started + earned)
    }
}

impl Intake {
    /// The intake of a server with these settings, whose process may have `open_files` open files (`None` : the
    /// operating system has no such limit, or does not tell).
    #[must_use]
    pub fn of(settings: &AmSettings, open_files: Option<u64>) -> Self {
        // One body alone always finds its memory : the budget is never less than the longest body.
        let longest = (body_limit(settings.body_limit) as u64).max(upload_limit(settings.upload_limit));
        let memory = (settings.body_memory_limit > 0).then(|| settings.body_memory_limit.max(longest));
        let connections = match settings.max_connections {
            0 => open_files.map(connections_for),
            most => Some(usize::try_from(most).unwrap_or(usize::MAX)),
        };
        Self::with(memory, connections, REQUEST_TIMEOUT, MEMORY_PATIENCE)
    }

    /// An intake with `memory` bytes for the bodies and room for `connections` connections (`None` : no limit),
    /// where the whole of a body has `deadline` to arrive and waits `patience` for memory. A body which keeps arriving
    /// may take longer than `deadline`, at the pace of the module ([`LEAST_RATE`], [`LONGEST_PAUSE`]) : see
    /// [`Intake::paced`].
    #[must_use]
    pub fn with(memory: Option<u64>, connections: Option<usize>, deadline: Duration, patience: Duration) -> Self {
        let memory = memory.map(|bytes| {
            let pieces = u32::try_from(bytes.div_ceil(PIECE as u64)).unwrap_or(u32::MAX).max(1);
            Memory { permits: Arc::new(Semaphore::new(pieces as usize)), pieces }
        });
        // A semaphore holds no more permits than this.
        let most_connections = connections.map(|most| most.clamp(1, Semaphore::MAX_PERMITS));
        let connections = most_connections.map(|most| Arc::new(Semaphore::new(most)));
        let pace = Pace { deadline, least_rate: LEAST_RATE, longest_pause: LONGEST_PAUSE };
        Self { memory, pace, patience, connections, most_connections }
    }

    /// The same intake, where a body which keeps arriving past its deadline goes on while it arrived at `least_rate`
    /// bytes a second at least since it started, and with no pause longer than `longest_pause`. A `least_rate` of 0 :
    /// every body has its deadline, and no more.
    #[must_use]
    pub fn paced(mut self, least_rate: u64, longest_pause: Duration) -> Self {
        self.pace = Pace { least_rate, longest_pause, ..self.pace };
        self
    }

    /// The most connections which are open at the same time. `None` : no limit.
    #[must_use]
    pub fn most_connections(&self) -> Option<usize> {
        self.most_connections
    }

    /// The most web sockets which are open at the same time : the connections, less the ones kept for the calls of
    /// the APIs ([`web_sockets_for`]). `None` : no limit.
    #[must_use]
    pub fn most_web_sockets(&self) -> Option<usize> {
        self.most_connections.map(web_sockets_for)
    }

    /// The memory the bodies may take together, in bytes. `None` : no limit.
    #[must_use]
    pub fn memory(&self) -> Option<u64> {
        self.memory.as_ref().map(|memory| u64::from(memory.pieces) * PIECE as u64)
    }

    /// The memory of the bodies nothing holds now, in bytes. `None` : no limit.
    #[must_use]
    pub fn memory_left(&self) -> Option<u64> {
        self.memory.as_ref().map(|memory| memory.permits.available_permits() as u64 * PIECE as u64)
    }

    /// How many connections are open now : the ones which hold room. `None` where they are not counted (no limit).
    #[must_use]
    pub fn open_connections(&self) -> Option<usize> {
        let most = self.most_connections?;
        self.connections.as_ref().map(|rooms| most.saturating_sub(rooms.available_permits()))
    }

    /// Room for one more connection, when there is some now.
    #[must_use]
    pub fn room_now(&self) -> Option<Connection> {
        match &self.connections {
            None => Some(Connection::default()),
            Some(rooms) => {
                Arc::clone(rooms).try_acquire_owned().ok().map(|room| Connection { _room: Some(Arc::new(room)) })
            }
        }
    }

    /// Room for one more connection : waits until a connection which is open closes.
    pub async fn room(&self) -> Connection {
        match &self.connections {
            None => Connection::default(),
            // The semaphore is never closed.
            Some(rooms) => Connection { _room: Arc::clone(rooms).acquire_owned().await.ok().map(Arc::new) },
        }
    }

    /// Takes memory for `bytes` more of a body into `held`. `false` when the bodies of other requests hold it for
    /// longer than a body waits.
    async fn take(&self, held: &mut Held, bytes: usize) -> bool {
        let Some(memory) = &self.memory else { return true };
        // No body asks for more than there is in all : it would wait for itself.
        let wanted = u32::try_from(bytes.div_ceil(PIECE)).unwrap_or(u32::MAX).min(memory.pieces - held.pieces);
        if wanted == 0 {
            return true;
        }
        let taking = Arc::clone(&memory.permits).acquire_many_owned(wanted);
        let Ok(Ok(taken)) = tokio::time::timeout(self.patience, taking).await else { return false };
        match &mut held.permit {
            Some(permit) => permit.merge(taken),
            None => held.permit = Some(taken),
        }
        held.pieces += wanted;
        true
    }

    /// Reads the body of a request into memory, `limit` bytes of it at most. `said` is the length the request says
    /// its body has (`content-length`).
    ///
    /// A body which is longer is not kept : one which said so is refused before a byte of it is read, any other at
    /// the byte which is one too many, and what the caller still sends is read and thrown away for a moment. A body
    /// which is counted takes its memory before it is read when it says its length, else while it arrives.
    pub async fn read_whole<B>(&self, body: B, said: Option<u64>, limit: usize) -> Whole<B::Error>
    where
        B: http_body::Body<Data = Bytes>,
    {
        use http_body_util::BodyExt as _;

        let mut body = std::pin::pin!(body);
        if said.is_some_and(|said| said > limit as u64) {
            crate::body::throw_away(body).await;
            return Whole::TooLong;
        }
        let mut held = Held::default();
        // The bytes memory is held for.
        let mut counted = 0_usize;
        if let Some(said) = said.and_then(|said| usize::try_from(said).ok()).filter(|said| *said > NOT_COUNTED) {
            if !self.take(&mut held, said).await {
                return Whole::Busy;
            }
            counted = said;
        }
        let mut arrival = Arrival::new(self.pace);
        let reading = async {
            let mut pieces: Vec<Bytes> = Vec::new();
            let mut length = 0_usize;
            loop {
                let Ok(frame) = tokio::time::timeout_at(arrival.ends(), body.as_mut().frame()).await else {
                    return Err(Whole::TooSlow);
                };
                match frame {
                    None => return Ok(Some((pieces, length))),
                    Some(Err(error)) => return Err(Whole::Failed(error)),
                    Some(Ok(frame)) => {
                        // What is no data (trailers) is nothing an API reads.
                        let Ok(data) = frame.into_data() else { continue };
                        length = length.saturating_add(data.len());
                        if length > limit {
                            return Ok(None);
                        }
                        if length > NOT_COUNTED && length > counted {
                            let more = (length - counted).max(STEP).min(limit - counted);
                            if !self.take(&mut held, more).await {
                                return Err(Whole::Busy);
                            }
                            counted += more;
                        }
                        // (A wait for memory is the server's, not the caller's : the pause starts after it.)
                        arrival.came(data.len());
                        pieces.push(data);
                    }
                }
            }
        };
        let (pieces, length) = match reading.await {
            Err(given_up) => return given_up,
            Ok(None) => {
                drop(held);
                crate::body::throw_away(body).await;
                return Whole::TooLong;
            }
            Ok(Some(read)) => read,
        };
        let mut pieces = pieces.into_iter();
        let whole = match (pieces.next(), pieces.next()) {
            (None, _) => Bytes::new(),
            // One piece, as nearly every body arrives : it is the body, nothing is copied.
            (Some(only), None) => only,
            (Some(first), Some(second)) => {
                let mut whole = bytes::BytesMut::with_capacity(length);
                whole.extend_from_slice(&first);
                whole.extend_from_slice(&second);
                for piece in pieces {
                    whole.extend_from_slice(&piece);
                }
                whole.freeze()
            }
        };
        Whole::Read(whole, held)
    }

    /// The pieces of a body as they arrive, for what reads a body without keeping it (a form whose files are
    /// written as they come) : they stop with [`Gone::TooSlow`] when the time a body has is over (see the module : a
    /// long body which keeps arriving has more).
    pub fn pieces<B>(&self, body: B) -> impl Stream<Item = Result<Bytes, Gone>> + Send + 'static + use<B>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        use futures_util::StreamExt as _;
        use http_body_util::BodyExt as _;

        let arrival = Arrival::new(self.pace);
        let pieces = futures_util::stream::unfold(Some((Box::pin(body), arrival)), move |reading| async move {
            let (mut body, mut arrival) = reading?;
            loop {
                match tokio::time::timeout_at(arrival.ends(), body.frame()).await {
                    Err(_) => return Some((Err(Gone::TooSlow), None)),
                    Ok(None) => return None,
                    Ok(Some(Err(error))) => return Some((Err(Gone::Failed(error.into().to_string())), None)),
                    Ok(Some(Ok(frame))) => {
                        if let Ok(data) = frame.into_data() {
                            arrival.came(data.len());
                            return Some((Ok(data), Some((body, arrival))));
                        }
                    }
                }
            }
        });
        // What reads the pieces may ask once more after the last one : there is none, and that is all.
        pieces.fuse()
    }

    /// Reads a body and throws it away, `limit` bytes of it at most : a form nothing reads. `Ok(false)` for a body
    /// which is longer : what the caller still sends of it is taken for a moment, so it reads its answer.
    ///
    /// # Errors
    ///
    /// When the body did not arrive in time, or its connection gave it up.
    pub async fn discard<B>(&self, body: B, limit: u64) -> Result<bool, Gone>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        use futures_util::StreamExt as _;

        let mut pieces = std::pin::pin!(self.pieces(body));
        let mut length = 0_u64;
        while let Some(piece) = pieces.next().await {
            length = length.saturating_add(piece?.len() as u64);
            if length > limit {
                crate::body::throw_away_pieces(pieces).await;
                return Ok(false);
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use tokio::sync::mpsc;

    use super::*;
    use crate::body::Body;

    /// A body which arrives in pieces.
    fn in_pieces(pieces: &[&'static str]) -> Body {
        let (sender, rest) = mpsc::channel(pieces.len().max(1));
        for piece in pieces {
            sender.try_send(Bytes::from_static(piece.as_bytes())).expect("room");
        }
        Body::pieces(Bytes::new(), rest)
    }

    fn plenty() -> Intake {
        Intake::with(None, None, Duration::from_secs(60), Duration::from_secs(1))
    }

    fn read(whole: Whole<BoxError>) -> Option<String> {
        match whole {
            Whole::Read(bytes, _) => Some(String::from_utf8_lossy(&bytes).into_owned()),
            Whole::TooLong => None,
            Whole::TooSlow => panic!("too slow"),
            Whole::Busy => panic!("busy"),
            Whole::Failed(error) => panic!("{error}"),
        }
    }

    #[tokio::test]
    async fn a_body_is_read_whole_up_to_its_limit() {
        let intake = plenty();
        // No body, one piece, several : what was sent, in its order.
        assert_eq!(read(intake.read_whole(Body::Empty, Some(0), 10).await).as_deref(), Some(""));
        assert_eq!(read(intake.read_whole(Body::full("{\"a\":1}"), Some(7), 10).await).as_deref(), Some("{\"a\":1}"));
        assert_eq!(
            read(intake.read_whole(in_pieces(&["{\"a\":", "[1,", "2]}"]), None, 100).await).as_deref(),
            Some("{\"a\":[1,2]}")
        );
        // As long as the limit is taken, one byte more is not : in one piece, or at the piece which is too many.
        assert_eq!(read(intake.read_whole(Body::full("0123456789"), None, 10).await).as_deref(), Some("0123456789"));
        assert_eq!(read(intake.read_whole(Body::full("0123456789a"), None, 10).await), None);
        assert_eq!(
            read(intake.read_whole(in_pieces(&["01234", "56789"]), None, 10).await).as_deref(),
            Some("0123456789")
        );
        assert_eq!(read(intake.read_whole(in_pieces(&["01234", "56789", "a", "bcdef"]), None, 10).await), None);
        assert_eq!(read(intake.read_whole(Body::full("a"), None, 0).await), None);
        // A body which says it is too long is not read at all.
        assert_eq!(read(intake.read_whole(Body::full("short"), Some(11), 10).await), None);
    }

    #[tokio::test(start_paused = true)]
    async fn a_body_which_does_not_arrive_in_time_is_given_up() {
        let intake = Intake::with(None, None, Duration::from_secs(300), Duration::from_secs(1));
        // A caller which sends a byte now and then, and never ends : the task, its buffer and its connection are
        // given up when the time a body has is over, not when the caller likes.
        let (sender, rest) = mpsc::channel::<Bytes>(1);
        let dripping = tokio::spawn(async move {
            while sender.send(Bytes::from_static(b"a")).await.is_ok() {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        });
        let started = tokio::time::Instant::now();
        let whole = intake.read_whole(Body::pieces(Bytes::new(), rest), None, 1 << 20).await;
        assert!(matches!(whole, Whole::TooSlow), "{whole:?}");
        assert_eq!(started.elapsed(), Duration::from_secs(300));
        dripping.await.expect("the sender ends with its body");

        // The same body in time, however slowly its pieces come.
        let (sender, rest) = mpsc::channel::<Bytes>(1);
        tokio::spawn(async move {
            for _ in 0..250 {
                tokio::time::sleep(Duration::from_secs(1)).await;
                let _ = sender.send(Bytes::from_static(b"a")).await;
            }
        });
        let whole = intake.read_whole(Body::pieces(Bytes::new(), rest), None, 1 << 20).await;
        assert_eq!(read(whole).map(|body| body.len()), Some(250));

        // The pieces of a body which is written as it comes stop the same way.
        use futures_util::StreamExt as _;
        let (sender, rest) = mpsc::channel::<Bytes>(1);
        sender.send(Bytes::from_static(b"first")).await.expect("room");
        let mut pieces = std::pin::pin!(intake.pieces(Body::pieces(Bytes::new(), rest)));
        assert_eq!(pieces.next().await, Some(Ok(Bytes::from_static(b"first"))));
        let started = tokio::time::Instant::now();
        assert_eq!(pieces.next().await, Some(Err(Gone::TooSlow)));
        assert_eq!(started.elapsed(), Duration::from_secs(300));
        // Asked again after their end, they have nothing more, as often as they are asked.
        assert_eq!(pieces.next().await, None);
        assert_eq!(pieces.next().await, None);
        drop(sender);
    }

    #[tokio::test(start_paused = true)]
    async fn the_bodies_which_are_read_at_the_same_time_share_one_memory() {
        const MIB: usize = 1 << 20;
        let intake =
            Arc::new(Intake::with(Some(4 * MIB as u64), None, Duration::from_secs(300), Duration::from_secs(30)));
        assert_eq!(intake.memory(), Some(4 * MIB as u64));
        let body = |length: usize| Body::full(vec![b'a'; length]);

        // A small body is not counted, a large one holds what it says it is long.
        let Whole::Read(_, small) = intake.read_whole(body(1000), Some(1000), 8 * MIB).await else { panic!("read") };
        assert_eq!(small.bytes(), 0);
        let Whole::Read(_, first) = intake.read_whole(body(3 * MIB), Some(3 * MIB as u64), 8 * MIB).await else {
            panic!("read")
        };
        assert_eq!(first.bytes(), 3 * MIB);
        assert_eq!(intake.memory_left(), Some(MIB as u64));

        // A second one which does not fit waits for the first : it is read as soon as that one is answered.
        let waiting = {
            let intake = Arc::clone(&intake);
            tokio::spawn(async move { intake.read_whole(body(2 * MIB), Some(2 * MIB as u64), 8 * MIB).await })
        };
        tokio::time::sleep(Duration::from_secs(10)).await;
        assert!(!waiting.is_finished());
        drop(first);
        let Whole::Read(bytes, second) = waiting.await.expect("read") else { panic!("read") };
        assert_eq!((bytes.len(), second.bytes()), (2 * MIB, 2 * MIB));

        // One which waits longer than a body waits is told the server is busy : nothing of it was read.
        let started = tokio::time::Instant::now();
        let whole = intake.read_whole(body(3 * MIB), Some(3 * MIB as u64), 8 * MIB).await;
        assert!(matches!(whole, Whole::Busy), "{whole:?}");
        assert_eq!(started.elapsed(), Duration::from_secs(30));
        drop(second);
        assert_eq!(intake.memory_left(), intake.memory());

        // A body which does not say its length takes its memory as it arrives, and gives it all back.
        let (sender, rest) = mpsc::channel::<Bytes>(8);
        for _ in 0..3 {
            sender.send(Bytes::from(vec![b'a'; MIB / 2])).await.expect("room");
        }
        drop(sender);
        let Whole::Read(bytes, held) = intake.read_whole(Body::pieces(Bytes::new(), rest), None, 8 * MIB).await else {
            panic!("read")
        };
        assert_eq!(bytes.len(), 3 * MIB / 2);
        assert!(held.bytes() >= bytes.len() && held.bytes() <= 2 * MIB, "{}", held.bytes());
        drop(held);
        assert_eq!(intake.memory_left(), intake.memory());

        // A body which is too long holds nothing once it is refused.
        let whole = intake.read_whole(body(2 * MIB), None, MIB).await;
        assert!(matches!(whole, Whole::TooLong), "{whole:?}");
        assert_eq!(intake.memory_left(), intake.memory());

        // The longest body there may be finds its memory when it is alone, whatever the budget : it never waits
        // for itself.
        let Whole::Read(_, all) = intake.read_whole(body(8 * MIB), Some(8 * MIB as u64), 8 * MIB).await else {
            panic!("read")
        };
        assert_eq!(all.bytes(), 4 * MIB);
    }

    #[tokio::test]
    async fn connections_have_room_until_as_many_are_open_as_the_server_takes() {
        let intake = Intake::with(None, Some(2), REQUEST_TIMEOUT, MEMORY_PATIENCE);
        assert_eq!(intake.most_connections(), Some(2));
        assert_eq!(intake.open_connections(), Some(0));
        let first = intake.room_now().expect("room for one");
        assert_eq!(intake.open_connections(), Some(1));
        let second = intake.room().await;
        assert!(intake.room_now().is_none());
        assert_eq!(intake.open_connections(), Some(2));
        // A web socket holds the room of the connection it came on : the room is free when both are gone.
        let socket = first.clone();
        drop(first);
        assert!(intake.room_now().is_none());
        let waiting = tokio::time::timeout(Duration::from_millis(50), intake.room()).await;
        assert!(waiting.is_err(), "one more waits");
        drop(socket);
        let third = intake.room().await;
        assert!(intake.room_now().is_none());
        drop((second, third));
        assert_eq!(intake.open_connections(), Some(0));

        // No limit : there is always room, and the connections are not counted.
        let open = Intake::with(None, None, REQUEST_TIMEOUT, MEMORY_PATIENCE);
        assert_eq!(open.most_connections(), None);
        assert_eq!(open.open_connections(), None);
        assert_eq!(open.most_web_sockets(), None);
        let rooms: Vec<Connection> = (0..1000).filter_map(|_| open.room_now()).collect();
        assert_eq!(rooms.len(), 1000);
    }

    #[test]
    fn the_web_sockets_leave_connections_for_the_calls_of_the_apis() {
        // A sixteenth of the connections is kept, 64 at the least and 4,096 at the most, never more than half.
        for (connections, web_sockets) in
            [(1, 1), (2, 1), (50, 25), (128, 64), (896, 832), (4_096, 3_840), (65_536, 61_440), (1_044_480, 1_040_384)]
        {
            assert_eq!(web_sockets_for(connections), web_sockets, "{connections} connections");
            let intake = Intake::with(None, Some(connections), REQUEST_TIMEOUT, MEMORY_PATIENCE);
            assert_eq!(intake.most_web_sockets(), Some(web_sockets));
        }
        // Whatever the connections : some web sockets, and never all of the connections once there are two.
        for connections in 2..5_000 {
            let web_sockets = web_sockets_for(connections);
            assert!(web_sockets >= 1 && web_sockets < connections, "{connections} : {web_sockets}");
        }
    }

    #[test]
    fn the_settings_say_what_the_requests_may_take() {
        let mut settings = AmSettings { body_limit: 1000, upload_limit: 5000, ..AmSettings::default() };
        // No limit of the memory of the bodies unless the settings give one, and never less than one body.
        assert_eq!(Intake::of(&settings, None).memory(), None);
        settings.body_memory_limit = 100;
        assert_eq!(Intake::of(&settings, None).memory(), Some(5120));
        settings.body_memory_limit = 1 << 30;
        assert_eq!(Intake::of(&settings, None).memory(), Some(1 << 30));
        // What the settings say 0 of is what the Node.js backend takes, or what this server takes by itself.
        assert_eq!(body_limit(0), 536_870_912);
        assert_eq!(body_limit(1000), 1000);
        assert_eq!(upload_limit(0), 536_870_912);
        assert_eq!(upload_limit(7), 7);
        assert_eq!(upload_files(0), 1000);
        assert_eq!(upload_files(3), 3);
        let longest = AmSettings { body_memory_limit: 1, ..AmSettings::default() };
        assert_eq!(Intake::of(&longest, None).memory(), Some(536_870_912));

        // The connections : what the settings say, else what the open files of the process leave room for.
        assert_eq!(Intake::of(&settings, None).most_connections(), None);
        assert_eq!(Intake::of(&settings, Some(1024)).most_connections(), Some(896));
        settings.max_connections = 50;
        assert_eq!(Intake::of(&settings, Some(1024)).most_connections(), Some(50));
        assert_eq!(connections_for(1_048_576), 1_044_480);
        assert_eq!(connections_for(65_536), 61_440);
        assert_eq!(connections_for(256), 192);
        assert_eq!(connections_for(100), 50);
        assert_eq!(connections_for(0), 0);
        // A process which may open no file at all still takes a connection : the operating system refuses it.
        assert_eq!(Intake::of(&AmSettings::default(), Some(0)).most_connections(), Some(1));
    }

    /// Bytes which are no text, and differ from one place to the next : what a body of a test is made of.
    fn bytes_of(length: usize) -> Vec<u8> {
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        (0..length)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state.to_le_bytes()[3]
            })
            .collect()
    }

    /// A body of these bytes, which arrives in pieces of `piece` bytes.
    fn cut(bytes: &[u8], piece: usize) -> Body {
        let pieces: Vec<Bytes> = bytes.chunks(piece).map(Bytes::copy_from_slice).collect();
        let (sender, rest) = mpsc::channel(pieces.len().max(1));
        for piece in pieces {
            sender.try_send(piece).expect("room");
        }
        Body::pieces(Bytes::new(), rest)
    }

    #[tokio::test]
    async fn a_large_body_is_read_whole_up_to_its_limit() {
        const MIB: usize = 1 << 20;
        let content = bytes_of(24 * MIB + 7);
        let length = content.len();
        let intake = Intake::with(Some(32 * MIB as u64), None, Duration::from_secs(60), Duration::from_secs(1));
        for piece in [64 * 1024, 16 * 1024 + 3, 1 << 20] {
            // As long as the limit, said or not : every byte, in its order.
            for said in [Some(length as u64), None] {
                let Whole::Read(read, held) = intake.read_whole(cut(&content, piece), said, length).await else {
                    panic!("read : pieces of {piece}, {said:?}")
                };
                assert!(read == content, "the body whole : pieces of {piece}, {said:?}");
                assert!(held.bytes() >= length && held.bytes() <= 32 * MIB, "{}", held.bytes());
                drop(held);
                assert_eq!(intake.memory_left(), intake.memory());
            }
            // One byte less of a limit : refused, said or not, and nothing of it is held.
            for said in [Some(length as u64), None] {
                let whole = intake.read_whole(cut(&content, piece), said, length - 1).await;
                assert!(matches!(whole, Whole::TooLong), "pieces of {piece}, {said:?} : {whole:?}");
                assert_eq!(intake.memory_left(), intake.memory());
            }
        }
    }

    /// A body which sends `each` bytes every second for `seconds`, then ends (`ends`) or stops sending and stays.
    fn sent_at_a_pace(each: usize, seconds: u64, ends: bool) -> Body {
        let (sender, rest) = mpsc::channel::<Bytes>(1);
        tokio::spawn(async move {
            for _ in 0..seconds {
                tokio::time::sleep(Duration::from_secs(1)).await;
                if sender.send(Bytes::from(vec![b'a'; each])).await.is_err() {
                    return;
                }
            }
            if !ends {
                // The caller stays, and sends nothing more.
                tokio::time::sleep(Duration::from_secs(24 * 3600)).await;
                drop(sender);
            }
        });
        Body::pieces(Bytes::new(), rest)
    }

    #[tokio::test(start_paused = true)]
    async fn a_long_body_which_keeps_arriving_has_more_time_than_every_body_has() {
        // Every body has 10 seconds. Past them, one goes on while it arrived at 1,000 bytes a second at least since it
        // started, and paused for 3 seconds at most.
        let intake = Intake::with(None, None, Duration::from_secs(10), Duration::from_secs(1))
            .paced(1000, Duration::from_secs(3));
        let started = tokio::time::Instant::now();
        let whole = intake.read_whole(sent_at_a_pace(2000, 30, true), None, 1 << 20).await;
        assert_eq!(read(whole).map(|body| body.len()), Some(60_000));
        assert_eq!(started.elapsed(), Duration::from_secs(30));

        // One which came quickly and stopped : given up the longest pause after its last piece, past the 10 seconds
        // every body has. What it sent gives it no more time than that.
        let started = tokio::time::Instant::now();
        let whole = intake.read_whole(sent_at_a_pace(2000, 15, false), None, 1 << 20).await;
        assert!(matches!(whole, Whole::TooSlow), "{whole:?}");
        assert_eq!(started.elapsed(), Duration::from_secs(18));
        let started = tokio::time::Instant::now();
        let whole = intake.read_whole(sent_at_a_pace(50_000, 2, false), None, 1 << 20).await;
        assert!(matches!(whole, Whole::TooSlow), "{whole:?}");
        assert_eq!(started.elapsed(), Duration::from_secs(10), "within the time every body has");

        // One slower than the least rate has the time every body has, and no more : as Node.js gives it.
        let started = tokio::time::Instant::now();
        let whole = intake.read_whole(sent_at_a_pace(500, 3600, false), None, 1 << 20).await;
        assert!(matches!(whole, Whole::TooSlow), "{whole:?}");
        assert_eq!(started.elapsed(), Duration::from_secs(10));

        // Without a least rate, every body has 10 seconds whatever it sends.
        let strict = Intake::with(None, None, Duration::from_secs(10), Duration::from_secs(1)).paced(0, Duration::ZERO);
        let started = tokio::time::Instant::now();
        let whole = strict.read_whole(sent_at_a_pace(2000, 30, true), None, 1 << 20).await;
        assert!(matches!(whole, Whole::TooSlow), "{whole:?}");
        assert_eq!(started.elapsed(), Duration::from_secs(10));

        // The pieces of a form which is written as it comes : the same.
        use futures_util::StreamExt as _;
        let started = tokio::time::Instant::now();
        let pieces: Vec<Result<Bytes, Gone>> = intake.pieces(sent_at_a_pace(2000, 30, true)).collect().await;
        assert_eq!(pieces.len(), 30);
        assert!(pieces.iter().all(Result::is_ok));
        assert_eq!(started.elapsed(), Duration::from_secs(30));
        let started = tokio::time::Instant::now();
        let pieces: Vec<Result<Bytes, Gone>> = intake.pieces(sent_at_a_pace(2000, 15, false)).collect().await;
        assert_eq!((pieces.len(), pieces.last()), (16, Some(&Err(Gone::TooSlow))));
        assert_eq!(started.elapsed(), Duration::from_secs(18));
    }

    #[test]
    fn the_time_of_a_long_body_follows_what_came_of_it() {
        let pace = Pace { deadline: REQUEST_TIMEOUT, least_rate: LEAST_RATE, longest_pause: LONGEST_PAUSE };
        let started = tokio::time::Instant::now();
        let at = |seconds: u64| started + Duration::from_secs(seconds);
        let arrival = |bytes: u64, last: u64| Arrival { pace, started, bytes, last: at(last) };
        // Nothing yet, or little : the time every body has.
        assert_eq!(arrival(0, 0).ends(), at(300));
        assert_eq!(arrival(1000, 299).ends(), at(300));
        // 512 MiB at 1 MiB a second : the last piece came a moment ago, and the body may pause a minute.
        assert_eq!(arrival(512 << 20, 512).ends(), at(572));
        // The same, sent in a minute, then nothing : what it sent is no time once it paused for a minute.
        assert_eq!(arrival(512 << 20, 60).ends(), at(300));
        // Sent at half the least rate : given up at the time every body has, and later only at the least rate.
        assert_eq!(arrival(300 * LEAST_RATE / 2, 300).ends(), at(300));
        assert_eq!(arrival(400 * LEAST_RATE, 390).ends(), at(400));
    }

    #[tokio::test]
    async fn a_form_nothing_reads_is_thrown_away_up_to_its_limit() {
        let intake = plenty();
        assert_eq!(intake.discard(in_pieces(&["0123", "4567"]), 8).await, Ok(true));
        assert_eq!(intake.discard(in_pieces(&["0123", "4567", "8"]), 8).await, Ok(false));
        assert_eq!(intake.discard(Body::Empty, 0).await, Ok(true));
    }
}
