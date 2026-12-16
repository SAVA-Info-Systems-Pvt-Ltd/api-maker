//! The web sockets of API Maker (`WebSocketUtils.load` of the Node.js backend), on the HTTP port : a request which
//! asks to become a web socket (`Upgrade: websocket`) on any path is one. The clients of web socket events connect
//! with their tokens in the query string ([`am_core::ws::server`]).
//!
//! The protocol is the one of the `sockudo-ws` library : the key of the handshake, the frames which are read
//! (unmasked and checked as UTF-8 with the instructions of the processor the server runs on) and the heads of the
//! frames which are written. The socket itself is driven here, so that a client which waits holds as little as a
//! client can :
//!
//! - **One task, and nothing to read into.** What comes of a socket is read where it is handled, a few kilobytes
//!   at a time, and a longer message is made room for while it arrives. (The stream of the library keeps 64 KiB to
//!   read into and 16 KiB to write from for every socket ; the library before it kept a buffer for each direction,
//!   and the server a second task and a queue for every socket.)
//! - **No copy of what a client is told, and nobody woken for it.** Who tells a client something writes it to the
//!   socket there and then ([`Line`]) : the head of the frame and the text next to it, the same text for every
//!   client of a broadcast. A call which tells its clients is therefore as fast as their sockets take it, and never
//!   faster. Only when a socket is full does a message wait, and the task of the socket writes it once there is
//!   room.
//!
//! Messages are not compressed. Who the client is, is found out before anything is read of it, and how long a
//! message it may send follows : 1 GiB for the local client of an account (it sends the files of the account),
//! 16 MiB for the others (they register for events), 64 KiB for a client which was refused and is closed. A client
//! which stops reading has what it is told skipped past 64 MiB.
//!
//! A ping goes out every minute : it keeps the proxies on the way open, and a client answers it without its
//! program knowing. A client which may stay silent for hours is not closed for that, but one from which nothing
//! came for two and a half minutes, not even the answers to its pings, is gone (its machine went off, its network
//! changed) : its next ping finds that, its socket is closed and its registrations are forgotten, where the
//! Node.js backend kept them until the operating system gave up on the connection. The pings are the beat of the
//! server ([`Beat`]) : one task pings all the clients, a sixtieth of them every second, and no socket keeps a timer
//! of its own.
//!
//! Clients are let in a few at a time ([`LET_IN_AT_THE_SAME_TIME`]) : the checks of the tokens of a client take
//! memory which a client which waits does not, and the clients of a server which was restarted all come back in
//! the same seconds. The ones whose turn has not come wait as sockets and nothing more, and one which goes while
//! it waits is forgotten there. (Let in all at once, three hundred thousand clients which came back to a server of
//! 8 GB took more memory than it has, and the server was killed, and killed again when they came back again.)
//!
//! The tabs of the admin panel connect inside its encrypted channel ([`crate::secure`]) : `amsc` names the ticket
//! of the session and `q` is the query string sealed with its key. Every message then goes as a binary frame, sealed
//! with the key of the session, its direction and its place in that direction in the additional data. A ticket
//! which opens no session closes the client with [`SESSION_OVER`], and the panel starts a new session.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::Future;
use std::io::{self, IoSlice};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use am_crypto::channel::SessionKey;
use bytes::{Bytes, BytesMut};
use http::header::{
    CONNECTION, HeaderValue, SEC_WEBSOCKET_ACCEPT, SEC_WEBSOCKET_KEY, SEC_WEBSOCKET_PROTOCOL, SEC_WEBSOCKET_VERSION,
    UPGRADE,
};
use http::{HeaderMap, Method, Request, Response, StatusCode};
use hyper::body::Incoming;
use hyper_util::rt::TokioIo;
use sockudo_ws::frame::{OpCode, encode_frame_header};
use sockudo_ws::handshake::generate_accept_key;
use sockudo_ws::protocol::{Message, Protocol, Role};
use tokio::net::TcpStream;
use tokio::time::Instant;

use am_core::app::App;
use am_core::ws::server::{self, Client, Frame, Kind, Outbox, Wire};

use crate::AppState;
use crate::body::Body;
use crate::intake::Connection;
use crate::secure::{Channel, aad};

/// How often a client is pinged.
pub const PING: Duration = Duration::from_secs(60);
/// How long nothing may come from a client, not even the answers to its pings, before it counts as gone : two
/// pings and the time for their answers.
pub const SILENCE: Duration = Duration::from_secs(150);
/// How long a client which is closed has to answer the close, and how long what it is still told has to go out.
const CLOSE_PATIENCE: Duration = Duration::from_secs(5);
/// How long the clients have to be forgotten when the process stops : their registrations taken out of Redis, where
/// they would else stay until another server finds that this one is gone. Some 27,000 a second go on a server of 8
/// vCPUs (a million clients in 38 seconds) : what is left then is taken out by the process which starts in the place
/// of this one, or by another server ([`am_core::ws::watch`]). With [`LEAVE_PATIENCE`], [`CUT_PATIENCE`] and the work
/// behind the answers, the process stops within a minute : systemd gives it 90 seconds (`TimeoutStopSec` of the
/// installer).
const STOP_PATIENCE: Duration = Duration::from_secs(30);
/// How long the clients have to answer the close they are sent when the process stops : a server full of clients
/// tells them in seconds, not at once.
const LEAVE_PATIENCE: Duration = Duration::from_secs(10);
/// How long the sockets which were cut have to end.
const CUT_PATIENCE: Duration = Duration::from_secs(2);
/// The most parts the clients of a server are pinged in : a beat is a second for a server which pings every
/// minute.
const MOST_PARTS: u32 = 60;
/// How many clients are pinged before the others of the process get their turn.
const BEATEN_AT_A_TIME: usize = 1024;
/// What is read of a socket at a time when nothing of a message waits : the clients of web socket events send a
/// few short messages and then wait, so it is read where it is handled and no socket keeps room for it.
const READ_AT_A_TIME: usize = 4096;
/// The room a message which is longer is read into, while it arrives.
const READ_OF_A_LONG_MESSAGE: usize = 16 * 1024;
/// The same for the local client of an account, which sends files.
const READ_OF_FILES: usize = 128 * 1024;
/// The most frames written to a socket in one call : what waits for a client which was slow goes out in a few
/// writes, not one write each.
const WRITTEN_AT_ONCE: usize = 64;
/// The frames a socket which has nothing to write keeps room for : what a burst made room for is given back.
const KEPT_ROOM: usize = 0;
/// The longest head of a frame the server writes : two bytes, and a length of eight.
const MOST_HEAD: usize = 10;
/// How many clients are let in at the same time : their tokens checked, their socket set up. The others wait their
/// turn, as sockets.
pub const LET_IN_AT_THE_SAME_TIME: usize = 256;
/// The longest a client keeps its turn : checks which take longer (the code of an authentication provider of an
/// account) go on without it, so that the clients of one account do not keep the others waiting.
const TURN_LASTS: Duration = Duration::from_secs(2);
/// The most which is read of a client which waits for its turn (a client need not wait for `CONNECTED` to send its
/// first message) : it is kept for its socket, and what comes after it waits in the socket.
const MOST_EARLY: usize = 4096;
/// The close of a client of the encrypted channel whose session is over or unknown, or whose message could not be
/// opened : the panel starts a new session and connects again.
pub const SESSION_OVER: u16 = 4001;
const SESSION_OVER_REASON: &str = "Secure session expired";
/// The query parameters of a client of the encrypted channel : the ticket, the sealed query string.
const TICKET_PARAMETER: &str = "amsc";
const QUERY_PARAMETER: &str = "q";
/// The closes of a client which does not speak the protocol (RFC 6455) : a frame which is none, a text which is no
/// UTF-8, a message longer than its kind of client may send.
const PROTOCOL_ERROR: u16 = 1002;
const NOT_UTF8: u16 = 1007;
const TOO_LONG: u16 = 1009;

/// Whether a request asks to become a web socket (`Upgrade: websocket`).
#[must_use]
#[inline]
pub fn is_upgrade(headers: &HeaderMap) -> bool {
    headers
        .get(UPGRADE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.split(',').any(|protocol| protocol.trim().eq_ignore_ascii_case("websocket")))
}

/// The web sockets which are open : they are pinged, they are told the process stops, and are closed.
#[derive(Debug)]
pub struct Sessions {
    open: Arc<Open>,
    /// How often a client is pinged.
    ping: Duration,
    /// How long nothing may come from a client.
    silence: Duration,
    /// The turns of the clients which are let in ([`LET_IN_AT_THE_SAME_TIME`]).
    letting_in: Arc<tokio::sync::Semaphore>,
}

/// The sockets which are open.
#[derive(Debug, Default)]
struct Open {
    held: parking_lot::Mutex<Held>,
    /// Told when a socket ended.
    ended: tokio::sync::Notify,
    /// How many beats there were ([`Beat`]) : the clock of the sockets, which none of them asks the system for.
    beat: AtomicU32,
    /// Whether the beat goes : it starts with the first socket.
    beating: AtomicBool,
}

/// Every socket at a place of its own, which it gives back when it ends : sixteen bytes for a socket.
#[derive(Debug, Default)]
struct Held {
    places: Vec<Slot>,
    /// The places nothing is at.
    free: Vec<u32>,
    /// The places whose task is being started ([`Sessions::spawn`]), and whether that task ended already : it
    /// leaves its place to who starts it.
    starting: Vec<(u32, bool)>,
}

impl Held {
    /// A place is free again. A server all of whose clients went keeps nothing of them.
    fn given_back(&mut self, at: u32) {
        self.free.push(at);
        if self.free.len() == self.places.len() {
            *self = Self::default();
        }
    }
}

/// What is kept of an open socket : its task, to cut it when the server stops, and its line once its client is let
/// in, to ping it.
#[derive(Debug, Default)]
struct Slot {
    task: Option<tokio::task::AbortHandle>,
    line: Option<Arc<Line>>,
}

/// The place of a socket among the open ones, given back when its task ends.
struct Place {
    open: Arc<Open>,
    at: u32,
}

impl Place {
    /// The client of the socket is let in : its line is pinged from now on.
    fn serves(&self, line: &Arc<Line>) {
        if let Some(slot) = self.open.held.lock().places.get_mut(self.at as usize) {
            slot.line = Some(Arc::clone(line));
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut held = self.open.held.lock();
        if let Some(slot) = held.places.get_mut(self.at as usize) {
            *slot = Slot::default();
        }
        // A task which ends while it is being started leaves its place to who starts it, so that the place is
        // nobody else's when that one comes to it.
        if let Some(starting) = held.starting.iter_mut().find(|starting| starting.0 == self.at) {
            starting.1 = true;
            return;
        }
        held.given_back(self.at);
        drop(held);
        self.open.ended.notify_waiters();
    }
}

/// The beat of the sockets : one task pings all the clients of a server, a part of them at each beat, so that each
/// is pinged once in the time between two pings. A socket keeps no timer of its own for it, and the pings of the
/// clients which all came at the same moment (a server which was restarted) are spread over that time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Beat {
    /// How long a beat is.
    every: Duration,
    /// How many beats there are between two pings of a client : the parts the clients are pinged in.
    parts: u32,
    /// How many beats nothing may come from a client for : a client is gone when its ping finds that many.
    silent: u32,
}

impl Beat {
    /// The beat of a server which pings every `ping`, and takes a client from which nothing came for `silence` for
    /// gone : a second long at the least, and no client is taken for gone before `silence` is over.
    fn of(ping: Duration, silence: Duration) -> Self {
        let parts = u32::try_from(ping.as_secs()).unwrap_or(u32::MAX).clamp(1, MOST_PARTS);
        let every = (ping / parts).max(Duration::from_millis(1));
        // What came during a beat is counted as come at its start : one beat more is waited for.
        let silent = u32::try_from(silence.as_nanos().div_ceil(every.as_nanos())).unwrap_or(u32::MAX).saturating_add(1);
        Self { every, parts, silent }
    }
}

impl Default for Sessions {
    fn default() -> Self {
        Self::with_heartbeat(PING, SILENCE)
    }
}

impl Sessions {
    /// The web sockets of a server which pings its clients every `ping`, and takes a client from which nothing came
    /// for `silence` for gone : [`PING`] and [`SILENCE`] for a server, shorter ones for a test.
    #[must_use]
    pub fn with_heartbeat(ping: Duration, silence: Duration) -> Self {
        Self {
            open: Arc::default(),
            ping,
            silence,
            letting_in: Arc::new(tokio::sync::Semaphore::new(LET_IN_AT_THE_SAME_TIME)),
        }
    }

    /// The same web sockets, which let `count` clients in at the same time : [`LET_IN_AT_THE_SAME_TIME`] for a
    /// server, fewer for a test.
    #[must_use]
    pub fn letting_in(mut self, count: usize) -> Self {
        self.letting_in = Arc::new(tokio::sync::Semaphore::new(count));
        self
    }

    /// Lets `count` more clients in at the same time : for a test which held them back.
    pub fn more_turns(&self, count: usize) {
        self.letting_in.add_permits(count);
    }

    /// Lets `count` fewer clients in at the same time : for a test which holds them back on a server which runs.
    pub fn fewer_turns(&self, count: usize) {
        self.letting_in.forget_permits(count);
    }

    /// Serves a client on a task of its own, which is given its place among the open sockets and keeps it to its
    /// end.
    fn spawn<Served>(&self, serve: impl FnOnce(Place) -> Served)
    where
        Served: Future<Output = ()> + Send + 'static,
    {
        let at = {
            let mut held = self.open.held.lock();
            let at = held.free.pop().unwrap_or_else(|| {
                held.places.push(Slot::default());
                u32::try_from(held.places.len() - 1).unwrap_or(u32::MAX)
            });
            held.starting.push((at, false));
            at
        };
        // The sockets are not held while the task is made : a runtime which is stopping drops the task it is given
        // there and then, and its place is given back on this very thread.
        let served = tokio::spawn(serve(Place { open: Arc::clone(&self.open), at }));
        let mut held = self.open.held.lock();
        let ended = match held.starting.iter().position(|starting| starting.0 == at) {
            Some(found) => held.starting.swap_remove(found).1,
            None => false,
        };
        if ended {
            // The task ended before it could be cut : its place is free.
            held.given_back(at);
            drop(held);
            self.open.ended.notify_waiters();
        } else {
            if let Some(slot) = held.places.get_mut(at as usize) {
                slot.task = Some(served.abort_handle());
            }
            drop(held);
        }
        if !self.open.beating.swap(true, Ordering::AcqRel) {
            tokio::spawn(beats(Arc::downgrade(&self.open), Beat::of(self.ping, self.silence)));
        }
    }

    /// How many web sockets are open : the clients which are connected, and the ones which are being let in or
    /// closed.
    #[must_use]
    pub fn count(&self) -> usize {
        let held = self.open.held.lock();
        held.places.len() - held.free.len()
    }

    /// Waits until no web socket is open.
    async fn all_ended(&self) {
        loop {
            let ended = self.open.ended.notified();
            if self.count() == 0 {
                return;
            }
            ended.await;
        }
    }

    /// Every client is forgotten (its registrations removed) and closed : the process stops. The clients are told
    /// that the server goes away, and have a moment to answer ; what is still open then is cut.
    pub async fn close_all(&self, app: &Arc<App>) {
        if !server::close_all_within(app, STOP_PATIENCE).await {
            tracing::warn!("the clients of web socket events were not all forgotten in time");
        }
        if tokio::time::timeout(LEAVE_PATIENCE, self.all_ended()).await.is_err() {
            self.cut();
            let _ = tokio::time::timeout(CUT_PATIENCE, self.all_ended()).await;
        }
    }

    /// Cuts every socket which is open : its task ends where it is.
    fn cut(&self) {
        let left: Vec<tokio::task::AbortHandle> =
            self.open.held.lock().places.iter().filter_map(|slot| slot.task.clone()).collect();
        for task in left {
            task.abort();
        }
    }
}

/// The beat of the sockets, for as long as there are sockets : at each beat a part of the clients is pinged, and
/// the ones from which nothing came for too long are found gone.
async fn beats(open: std::sync::Weak<Open>, beat: Beat) {
    let mut ticks = tokio::time::interval_at(Instant::now() + beat.every, beat.every);
    loop {
        ticks.tick().await;
        let Some(open) = open.upgrade() else { return };
        let now = open.beat.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        let lines: Vec<Arc<Line>> = {
            let held = open.held.lock();
            // No socket is left : the beat stops, and starts again with the next one. Said while the sockets are
            // held, so that the next one sees it.
            if held.places.is_empty() {
                open.beating.store(false, Ordering::Release);
                return;
            }
            let part = (now % beat.parts) as usize;
            held.places.iter().skip(part).step_by(beat.parts as usize).filter_map(|slot| slot.line.clone()).collect()
        };
        drop(open);
        for (at, line) in lines.iter().enumerate() {
            line.beats();
            // The others of the process get their turn in between.
            if at % BEATEN_AT_A_TIME == BEATEN_AT_A_TIME - 1 {
                tokio::task::yield_now().await;
            }
        }
    }
}

/// What a request which asks to become a web socket is answered with, when it is a handshake (RFC 6455).
#[derive(Debug, PartialEq, Eq)]
struct Handshake {
    /// `Sec-WebSocket-Accept` : what the key of the client becomes.
    accept: String,
    /// The protocol the client gets : the first one it offers, as the `ws` package of the Node.js backend gives it.
    protocol: Option<HeaderValue>,
}

/// The handshake of a request : a `GET` of version 13 with a key. `None` for a request which is none.
fn handshake(method: &Method, headers: &HeaderMap) -> Option<Handshake> {
    let key = headers.get(SEC_WEBSOCKET_KEY).and_then(|key| key.to_str().ok()).filter(|key| !key.is_empty());
    let version = headers.get(SEC_WEBSOCKET_VERSION).and_then(|value| value.to_str().ok()).map(str::trim);
    let (Some(key), Some("13"), true) = (key, version, *method == Method::GET) else { return None };
    let protocol = headers
        .get(SEC_WEBSOCKET_PROTOCOL)
        .and_then(|value| value.to_str().ok())
        .and_then(|offered| offered.split(',').map(str::trim).find(|protocol| !protocol.is_empty()))
        .and_then(|protocol| HeaderValue::from_str(protocol).ok());
    Some(Handshake { accept: generate_accept_key(key), protocol })
}

/// How long a client which found the server full is told to wait before it comes again, in seconds.
const FULL_RETRY_AFTER: HeaderValue = HeaderValue::from_static("5");
/// How often at most the server says that it is full of web sockets.
const FULL_SAID_EVERY: Duration = Duration::from_secs(10);

/// What a client is answered when the server holds as many web sockets as it takes : `503`, and when to come
/// again. Said in the log now and then, not for every client.
fn full() -> Response<Body> {
    static SAID: parking_lot::Mutex<Option<std::time::Instant>> = parking_lot::Mutex::new(None);
    let now = std::time::Instant::now();
    let mut said = SAID.lock();
    if said.is_none_or(|said| now.duration_since(said) >= FULL_SAID_EVERY) {
        *said = Some(now);
        tracing::warn!(
            "as many web sockets are open as this server takes : one more client is told to come back (503). The \
             others of its connections are kept for the calls of the APIs ('maxConnections')"
        );
    }
    drop(said);
    let mut refused = Response::new(Body::from("Service Unavailable"));
    *refused.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
    refused.headers_mut().insert(http::header::RETRY_AFTER, FULL_RETRY_AFTER);
    refused.headers_mut().insert(CONNECTION, HeaderValue::from_static("close"));
    refused
}

/// The answer to a request which asks to become a web socket : `101 Switching Protocols`, the client then served on
/// a task of its own. A request which is no valid handshake (RFC 6455) is refused with `400`, and one more client
/// than the server takes with `503`.
#[must_use]
pub fn upgrade(
    state: &Arc<AppState>,
    mut request: Request<Incoming>,
    room: Connection,
    remote: std::net::SocketAddr,
) -> Response<Body> {
    let Some(Handshake { accept, protocol }) = handshake(request.method(), request.headers()) else {
        let mut refused = Response::new(Body::from("Bad Request"));
        *refused.status_mut() = StatusCode::BAD_REQUEST;
        refused.headers_mut().insert(SEC_WEBSOCKET_VERSION, HeaderValue::from_static("13"));
        return refused;
    };
    // The web sockets take no more than their share of the connections : the rest is for the calls of the APIs,
    // which would else find none while the clients stay. One more client is told to come back.
    if state.intake.most_web_sockets().is_some_and(|most| state.ws.count() >= most) {
        return full();
    }
    let query = request.uri().query().unwrap_or_default().to_owned();
    // Where the client comes from : what a local client which gives a wrong sync token is counted by, and what the
    // panel shows of the local clients of an account.
    let from = server::Peer {
        remote: remote.ip().to_string(),
        forwarded: request.headers().get("x-forwarded-for").and_then(|value| value.to_str().ok()).map(str::to_owned),
        session: None,
    };
    let upgrading = hyper::upgrade::on(&mut request);
    let state_of_task = Arc::clone(state);
    state.ws.spawn(move |place| {
        // What letting a client in takes (its handshake, its turn, the checks of its tokens) is given back once it
        // is in : the task of a client which waits is what serves its socket, and nothing else. The web socket is
        // the connection it came on : it holds its room until it closes.
        let let_in = Box::pin(let_in(state_of_task, place, room, upgrading, query, from));
        async move {
            let serving = let_in.await;
            if let Some(serving) = serving {
                serving.await;
            }
        }
    });
    let mut response = Response::new(Body::Empty);
    *response.status_mut() = StatusCode::SWITCHING_PROTOCOLS;
    let headers = response.headers_mut();
    headers.insert(UPGRADE, HeaderValue::from_static("websocket"));
    headers.insert(CONNECTION, HeaderValue::from_static("Upgrade"));
    if let Ok(accept) = HeaderValue::from_str(&accept) {
        headers.insert(SEC_WEBSOCKET_ACCEPT, accept);
    }
    if let Some(protocol) = protocol {
        headers.insert(SEC_WEBSOCKET_PROTOCOL, protocol);
    }
    response
}

/// The messages of one direction of a client of the encrypted channel : sealed or opened with the key of its
/// session, its direction (`s2c` from the server, `c2s` to it) and their place in that direction in the additional
/// data, so that none is taken out of its order or twice.
struct Sealing {
    key: SessionKey,
    direction: &'static str,
    count: u64,
}

impl Sealing {
    fn new(key: SessionKey, direction: &'static str) -> Self {
        Self { key, direction, count: 0 }
    }

    fn seal(&mut self, plain: &[u8]) -> Option<Vec<u8>> {
        let sealed = self.key.seal(&aad::ws(self.direction, self.count), plain).ok();
        self.count += 1;
        sealed
    }

    fn open(&mut self, sealed: Vec<u8>) -> Option<String> {
        let opened = self.key.open(&aad::ws(self.direction, self.count), sealed).ok()?;
        self.count += 1;
        String::from_utf8(opened.plain).ok()
    }
}

/// What a query string says : a client in the clear with its query string, a client of the encrypted channel (the
/// key of its session and its query string opened), or one whose session is over or unknown.
enum Opened {
    Clear(String),
    Sealed(Box<SessionKey>, String),
    Over,
}

fn opened_query(channel: &Channel, query: String) -> Opened {
    let value = |name: &str| {
        query.split('&').find_map(|pair| pair.split_once('=').filter(|(key, _)| *key == name).map(|(_, value)| value))
    };
    let Some(ticket) = value(TICKET_PARAMETER) else { return Opened::Clear(query) };
    let sealed = value(QUERY_PARAMETER).and_then(|sealed| am_crypto::channel::decode(sealed).ok());
    let (Ok(key), Some(sealed)) = (channel.session(ticket), sealed) else { return Opened::Over };
    match key.open(aad::WS_QUERY, sealed).ok().and_then(|opened| String::from_utf8(opened.plain).ok()) {
        Some(inner) => Opened::Sealed(Box::new(key), inner),
        None => Opened::Over,
    }
}

/// A frame as it is written : its head, and what it holds.
#[derive(Debug)]
struct Queued {
    head: [u8; MOST_HEAD],
    head_length: u8,
    /// Whether the connection ends with it : it is a close.
    ends: bool,
    payload: Bytes,
    /// How many bytes of what the client is told it holds : they wait until it is written.
    told: usize,
}

impl Queued {
    /// A frame of a kind which holds `payload` : the library writes its head.
    fn of(opcode: OpCode, payload: Bytes, told: usize) -> Self {
        thread_local! {
            /// Where the head of a frame is written : one for the thread, so that no frame allocates for its own.
            static HEAD: RefCell<BytesMut> = RefCell::new(BytesMut::with_capacity(16));
        }
        let (head, head_length) = HEAD.with_borrow_mut(|written| {
            written.clear();
            encode_frame_header(written, opcode, payload.len(), true, None);
            let mut head = [0_u8; MOST_HEAD];
            let length = written.len().min(MOST_HEAD);
            head[..length].copy_from_slice(&written[..length]);
            (head, u8::try_from(length).unwrap_or_default())
        });
        Self { head, head_length, ends: opcode == OpCode::Close, payload, told }
    }

    /// A close with a code and a reason, or with nothing (the answer to a close which said nothing).
    fn close(code: Option<u16>, reason: &str) -> Self {
        let mut payload = Vec::new();
        if let Some(code) = code {
            payload.reserve_exact(2 + reason.len());
            payload.extend_from_slice(&code.to_be_bytes());
            payload.extend_from_slice(reason.as_bytes());
        }
        Self::of(OpCode::Close, Bytes::from(payload), 0)
    }

    fn head(&self) -> &[u8] {
        &self.head[..usize::from(self.head_length)]
    }

    fn length(&self) -> usize {
        usize::from(self.head_length) + self.payload.len()
    }
}

/// The socket of a client, and what it is told ([`Wire`]) : whoever tells the client something writes it to the
/// socket there and then, under a lock of the socket. Nothing is kept of a message the socket took, and the task of
/// the socket is not woken for it. A socket which is full keeps what it did not take, in its order, and its task
/// writes it when the socket has room again.
struct Line {
    out: parking_lot::Mutex<Out>,
    /// How many bytes of what the client is told are not written yet.
    waiting: AtomicUsize,
}

impl std::fmt::Debug for Line {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Line").field("waiting", &self.waiting).finish_non_exhaustive()
    }
}

/// What a [`Line`] keeps under its lock.
struct Out {
    /// The socket : taken away when its connection is over, whoever still holds the line.
    stream: Option<TcpStream>,
    /// What the socket did not take yet, in order.
    frames: VecDeque<Queued>,
    /// How many bytes of the first of them are written.
    written: usize,
    /// What a client of the encrypted channel is told is sealed with it.
    sealing: Option<Box<Sealing>>,
    /// The task of the socket : woken when the socket is full, and when nothing more is written.
    task: Option<Waker>,
    /// Something waits for the task of the socket to write it : the socket was full, or what the client is told
    /// was left to its task. The task writes it once the socket has room.
    full: bool,
    /// Nothing more is taken : a close is written or waits to be, or the socket broke.
    over: bool,
    /// The socket broke, or what a client was to be told could not be sealed.
    broken: bool,
    /// The beat of the sockets reached this one : its task pings its client, or finds it gone.
    pinged: bool,
}

impl Line {
    fn new(stream: TcpStream, sealing: Option<Box<Sealing>>) -> Self {
        let out = Out {
            stream: Some(stream),
            frames: VecDeque::new(),
            written: 0,
            sealing,
            task: None,
            full: false,
            over: false,
            broken: false,
            pinged: false,
        };
        Self { out: parking_lot::Mutex::new(out), waiting: AtomicUsize::new(0) }
    }

    /// The beat of the sockets reached this one : its task is woken, and pings its client or finds it gone. A
    /// client which is closed is pinged no more.
    fn beats(&self) {
        let mut out = self.out.lock();
        if out.over {
            return;
        }
        out.pinged = true;
        out.wake();
    }

    /// A frame of the protocol itself, from the task of the socket : a ping, the answer to one. A socket which is
    /// full is sent none : its client is not reading, and what waits for it says as much as a ping would.
    fn says(&self, opcode: OpCode, payload: Bytes) {
        let mut out = self.out.lock();
        if out.over || !out.frames.is_empty() {
            return;
        }
        out.frames.push_back(Queued::of(opcode, payload, 0));
        out.write(&self.waiting, true);
    }

    /// Closes the client, from the task of its socket : the close goes out after the frame which is being written,
    /// and what waited behind that one is not written any more.
    fn closes(&self, code: Option<u16>, reason: &str) {
        let mut out = self.out.lock();
        if out.over {
            return;
        }
        out.over = true;
        let kept = usize::from(out.written > 0);
        out.forget(&self.waiting, kept);
        out.frames.push_back(Queued::close(code, reason));
        if !out.full {
            out.write(&self.waiting, true);
        }
    }

    /// The connection is over : the socket is closed now, whoever still holds the line, and nothing is kept.
    fn ends(&self) {
        let mut out = self.out.lock();
        out.over = true;
        out.full = false;
        out.forget(&self.waiting, 0);
        out.stream = None;
        out.task = None;
        out.sealing = None;
    }
}

impl Wire for Line {
    fn send(&self, frame: Frame) -> bool {
        self.out.lock().take(&self.waiting, frame, true)
    }

    fn hand(&self, frame: Frame) -> bool {
        self.out.lock().take(&self.waiting, frame, false)
    }

    fn waiting(&self) -> &AtomicUsize {
        &self.waiting
    }
}

impl Out {
    /// Takes a frame of what the client is told : written `now` when the socket takes it, else kept in its order
    /// for the task of the socket, which is woken for it. `false` when nothing more is taken.
    fn take(&mut self, waiting: &AtomicUsize, frame: Frame, now: bool) -> bool {
        if self.over {
            return false;
        }
        let queued = match frame {
            Frame::Text(text) => self.told(Bytes::from(text)),
            // The text other clients are sent too is not copied : the frame holds the same bytes.
            Frame::Shared(text) => self.told(text),
            Frame::Close => Some(Queued::close(Some(server::CLOSE_CODE), server::CLOSE_REASON)),
            Frame::GoingAway => Some(Queued::close(Some(server::GOING_AWAY_CODE), server::GOING_AWAY_REASON)),
        };
        let Some(queued) = queued else {
            // What can not be sealed is not sent in the clear : the connection ends.
            self.breaks(waiting, false);
            return false;
        };
        if queued.ends {
            self.over = true;
            // The task of the socket goes on from here : it waits for the client to answer.
            self.wake();
        }
        self.frames.push_back(queued);
        if self.full {
            // The task of the socket writes what waits, this behind it.
        } else if now {
            self.write(waiting, false);
        } else {
            self.full = true;
            self.wake();
        }
        true
    }

    /// The frame of a message : a text, or what it is sealed into for a client of the encrypted channel. `None`
    /// when it could not be sealed.
    fn told(&mut self, text: Bytes) -> Option<Queued> {
        let told = text.len();
        Some(match self.sealing.as_deref_mut() {
            Some(sealing) => Queued::of(OpCode::Binary, Bytes::from(sealing.seal(&text)?), told),
            None => Queued::of(OpCode::Text, text, told),
        })
    }

    /// Writes what waits, as much of it as the socket takes now : the heads and the texts as they are, in one call
    /// for up to [`WRITTEN_AT_ONCE`] frames. `by_its_task` says that the task of the socket calls, which looks at
    /// what happened itself ; anybody else wakes it when the socket is full, and when it broke.
    fn write(&mut self, waiting: &AtomicUsize, by_its_task: bool) {
        loop {
            if self.frames.is_empty() {
                self.full = false;
                if self.frames.capacity() > KEPT_ROOM {
                    self.frames = VecDeque::new();
                }
                return;
            }
            let Some(stream) = self.stream.as_ref() else { return };
            let mut slices = [IoSlice::new(&[]); 2 * WRITTEN_AT_ONCE];
            let mut count = 0;
            let mut skipped = self.written;
            for frame in self.frames.iter().take(WRITTEN_AT_ONCE) {
                for part in [frame.head(), &frame.payload[..]] {
                    if skipped >= part.len() {
                        skipped -= part.len();
                        continue;
                    }
                    slices[count] = IoSlice::new(&part[skipped..]);
                    skipped = 0;
                    count += 1;
                }
            }
            match stream.try_write_vectored(&slices[..count]) {
                Ok(0) => return self.breaks(waiting, by_its_task),
                Ok(wrote) => {
                    self.written += wrote;
                    while let Some(length) = self.frames.front().map(Queued::length) {
                        if self.written < length {
                            break;
                        }
                        self.written -= length;
                        let Some(done) = self.frames.pop_front() else { break };
                        server::written(waiting, done.told);
                        if done.ends {
                            // The close is out : nothing follows it.
                            self.full = false;
                            self.forget(waiting, 0);
                            if !by_its_task {
                                self.wake();
                            }
                            return;
                        }
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    let was_full = std::mem::replace(&mut self.full, true);
                    if !was_full && !by_its_task {
                        self.wake();
                    }
                    return;
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return self.breaks(waiting, by_its_task),
            }
        }
    }

    /// The socket was full : once it has room, what waits is written. The task is woken when there is room again.
    fn poll_room(&mut self, cx: &mut Context<'_>, waiting: &AtomicUsize) {
        while self.full {
            let Some(stream) = self.stream.as_ref() else { return };
            match stream.poll_write_ready(cx) {
                Poll::Ready(Ok(())) => {
                    self.full = false;
                    self.write(waiting, true);
                }
                Poll::Ready(Err(_)) => return self.breaks(waiting, true),
                Poll::Pending => return,
            }
        }
    }

    /// Reads what came of the socket into `read`, when something did : how many bytes, none at the end of the
    /// connection. The task is woken when something comes.
    fn poll_read(&self, cx: &mut Context<'_>, read: &mut Read, room: usize) -> Poll<io::Result<usize>> {
        let Some(stream) = self.stream.as_ref() else { return Poll::Ready(Ok(0)) };
        loop {
            match stream.poll_read_ready(cx) {
                Poll::Ready(Ok(())) => {}
                Poll::Ready(Err(error)) => return Poll::Ready(Err(error)),
                Poll::Pending => return Poll::Pending,
            }
            match read.some(stream, room) {
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => read.nothing_more(),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                came => return Poll::Ready(came),
            }
        }
    }

    /// Reads what comes of the socket and keeps none of it, until its client closes it : `Ready` at the end of
    /// the connection only.
    fn poll_thrown_away(&self, cx: &mut Context<'_>) -> Poll<io::Result<usize>> {
        let Some(stream) = self.stream.as_ref() else { return Poll::Ready(Ok(0)) };
        loop {
            match stream.poll_read_ready(cx) {
                Poll::Ready(Ok(())) => {}
                Poll::Ready(Err(error)) => return Poll::Ready(Err(error)),
                Poll::Pending => return Poll::Pending,
            }
            let mut chunk = [0_u8; READ_AT_A_TIME];
            match stream.try_read(&mut chunk) {
                Ok(0) => return Poll::Ready(Ok(0)),
                Ok(_) => {}
                Err(error) if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => {}
                Err(error) => return Poll::Ready(Err(error)),
            }
        }
    }

    /// The socket broke : nothing more is written, and nothing waits.
    fn breaks(&mut self, waiting: &AtomicUsize, by_its_task: bool) {
        self.broken = true;
        self.over = true;
        self.full = false;
        self.forget(waiting, 0);
        if !by_its_task {
            self.wake();
        }
    }

    /// Forgets what waits behind the first `kept` frames : the client is not told it any more.
    fn forget(&mut self, waiting: &AtomicUsize, kept: usize) {
        let kept = kept.min(self.frames.len());
        for gone in self.frames.drain(kept..) {
            server::written(waiting, gone.told);
        }
        if kept == 0 {
            self.written = 0;
            self.frames = VecDeque::new();
        }
    }

    fn wake(&self) {
        if let Some(task) = &self.task {
            task.wake_by_ref();
        }
    }
}

/// What was read of a socket and is no whole message yet.
struct Read {
    bytes: BytesMut,
    /// More than fitted was read the last time : a long message is on its way, and is read into room of its own.
    long: bool,
    /// A message which comes in several frames has begun, and its last frame did not come yet.
    in_parts: bool,
}

impl Read {
    /// Reads what the socket holds now. Nothing of a message waits : it is read into the stack, and what came is
    /// kept, as long as it is. A message which is on its way : into `room` which is made for it.
    fn some(&mut self, stream: &TcpStream, room: usize) -> io::Result<usize> {
        if self.bytes.is_empty() && !self.long {
            let mut chunk = [0_u8; READ_AT_A_TIME];
            let read = stream.try_read(&mut chunk)?;
            self.bytes.extend_from_slice(&chunk[..read]);
            self.long = read == READ_AT_A_TIME;
            return Ok(read);
        }
        if self.bytes.capacity() - self.bytes.len() < READ_AT_A_TIME {
            self.bytes.reserve(room);
        }
        stream.try_read_buf(&mut self.bytes)
    }

    /// The socket holds nothing more now : room which was made for what did not come is given back.
    fn nothing_more(&mut self) {
        self.long = false;
        if self.bytes.is_empty() {
            self.bytes = BytesMut::new();
        }
    }

    /// Takes the frames which came whole off what was read : the library reads them, and keeps nothing of a frame
    /// from one time to the next, so a client which waits keeps none of its state. `None` when no frame is whole
    /// yet. A frame longer than `most` is given as far as it came : the library refuses it by its head.
    fn whole_frames(&mut self, most: usize) -> Option<BytesMut> {
        let mut whole = 0;
        let mut in_parts = self.in_parts;
        loop {
            let rest = &self.bytes[whole..];
            let (Some(&first), Some(&second)) = (rest.first(), rest.get(1)) else { break };
            let (head, length) = match second & 0x7f {
                126 => match rest.get(2..4) {
                    Some([high, low]) => (4, u64::from(u16::from_be_bytes([*high, *low]))),
                    _ => break,
                },
                127 => match rest.get(2..10).and_then(|length| <[u8; 8]>::try_from(length).ok()) {
                    Some(length) => (10, u64::from_be_bytes(length)),
                    None => break,
                },
                short => (2, u64::from(short)),
            };
            let Some(length) = usize::try_from(length).ok().filter(|length| *length <= most) else {
                whole = self.bytes.len();
                break;
            };
            // The mask of a client : four bytes more.
            let frame = head + if second & 0x80 == 0 { 0 } else { 4 } + length;
            if rest.len() < frame {
                break;
            }
            whole += frame;
            // A text, bytes, or more of either : the message goes on behind a frame which is not its last one.
            if first & 0x0f <= 2 {
                in_parts = first & 0x80 == 0;
            }
        }
        if whole == 0 {
            return None;
        }
        self.in_parts = in_parts;
        let frames = self.bytes.split_to(whole);
        // The room they were read into goes with them.
        if self.bytes.is_empty() {
            self.bytes = BytesMut::new();
        }
        Some(frames)
    }
}

/// Waits until a client may be let in : its turn. What it sent while it waited is kept in `early` ; `None` when it
/// went meanwhile : its socket closed, or broke.
async fn turn_of(
    sessions: &Sessions,
    stream: &TcpStream,
    early: &mut BytesMut,
) -> Option<tokio::sync::OwnedSemaphorePermit> {
    let waiting = Arc::clone(&sessions.letting_in).acquire_owned();
    tokio::pin!(waiting);
    loop {
        tokio::select! {
            biased;
            turn = &mut waiting => return turn.ok(),
            readable = stream.readable(), if early.len() < MOST_EARLY => {
                readable.ok()?;
                let mut some = [0_u8; 512];
                match stream.try_read(&mut some) {
                    Ok(0) => return None,
                    Ok(length) => early.extend_from_slice(&some[..length]),
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                    Err(_) => return None,
                }
            },
        }
    }
}

/// The text a message holds (`Buffer.from(message).toString()`) : its bytes, not copied when nothing else holds
/// them and they are UTF-8.
fn text_of(bytes: Bytes) -> String {
    String::from_utf8(Vec::from(bytes)).unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())
}

/// The close a client which does not speak the protocol is sent.
fn close_code_of(error: &sockudo_ws::Error) -> u16 {
    match error {
        sockudo_ws::Error::InvalidUtf8 => NOT_UTF8,
        sockudo_ws::Error::MessageTooLarge | sockudo_ws::Error::FrameTooLarge => TOO_LONG,
        _ => PROTOCOL_ERROR,
    }
}

/// Lets a client in : its turn, who it is by the query of its address, and its socket. `None` for a client which
/// went meanwhile. Everything this takes (the handshake, the turn, the checks of the tokens) is given back once the
/// client is in : what is left is what serves its socket.
async fn let_in(
    state: Arc<AppState>,
    place: Place,
    room: Connection,
    upgrading: hyper::upgrade::OnUpgrade,
    query: String,
    mut from: server::Peer,
) -> Option<Serving> {
    let upgraded = match upgrading.await {
        Ok(upgraded) => upgraded,
        Err(error) => {
            tracing::debug!(%error, "a web socket connection could not be upgraded");
            return None;
        }
    };
    // The connection itself, as the listener accepted it : nothing stands between the socket and who writes it.
    let (stream, read_buf) = match upgraded.downcast::<TokioIo<TcpStream>>() {
        Ok(parts) => (parts.io.into_inner(), parts.read_buf),
        Err(_) => {
            tracing::warn!("a web socket of a connection which is no TCP socket of this server : closed");
            return None;
        }
    };
    // The task which served the request of the client asked to be woken when its socket has something to read :
    // what the socket keeps of that would keep the whole of that task (some two kilobytes) for as long as the
    // client waits for its turn. Nobody is woken in its place until the socket is served.
    {
        let nobody = &mut Context::from_waker(Waker::noop());
        let _ = stream.poll_read_ready(nobody);
        let _ = stream.poll_write_ready(nobody);
    }
    // What the client sent behind its handshake already ; the room it was read into goes here.
    let mut early = BytesMut::new();
    early.extend_from_slice(&read_buf);
    drop(read_buf);
    // Its turn to be let in : the clients which all come at once wait here, where each is a socket and little else.
    // A turn which is free is taken at once ; the wait for one is made apart, so that a client which is let in keeps
    // no room for it.
    let turn = match Arc::clone(&state.ws.letting_in).try_acquire_owned() {
        Ok(turn) => turn,
        Err(_) => Box::pin(turn_of(&state.ws, &stream, &mut early)).await?,
    };
    let mut turn = Some(turn);
    let (query, sealed_with) = match opened_query(&state.secure, query) {
        Opened::Clear(query) => (query, None),
        Opened::Sealed(key, query) => (query, Some(key)),
        Opened::Over => {
            let line = Arc::new(Line::new(stream, None));
            line.closes(Some(SESSION_OVER), SESSION_OVER_REASON);
            return Some(Serving::of(state, place, room, line, None, None, early));
        }
    };
    // A local client inside the channel binds the proof of its sync token to the session.
    from.session = sealed_with.as_ref().map(|key| key.exported(server::LOCAL_CLIENT_EXPORT));
    let (sending, opening) = match sealed_with {
        Some(key) => (Some(Box::new(Sealing::new((*key).clone(), "s2c"))), Some(Box::new(Sealing::new(*key, "c2s")))),
        None => (None, None),
    };
    let line = Arc::new(Line::new(stream, sending));
    // Who the client is, before anything is read of it : what it may send follows from it. What it is told
    // meanwhile is written to its socket. (The checks of the tokens are the longest thing a connection does, and
    // are over once it is let in : they are done apart, so that a client which waits does not keep room for them.)
    let outbox = Outbox::of(Arc::clone(&line) as Arc<dyn Wire>);
    let client = Box::pin(async {
        let opening = server::open_from(&state.core, &query, outbox, from);
        tokio::pin!(opening);
        match tokio::time::timeout(TURN_LASTS, &mut opening).await {
            Ok(client) => client,
            // Checks which take long go on without the turn : the next client has it.
            Err(_) => {
                turn.take();
                opening.await
            }
        }
    })
    .await;
    Some(Serving::of(state, place, room, line, client, opening, early))
}

/// A socket which is served, to its end : what its client sends is handled, the client is pinged, and what it is
/// told and its socket did not take at once is written when there is room. It is the whole of what the task of a
/// client keeps while the client waits. At its end the client is forgotten, and its socket closed.
struct Serving {
    state: Arc<AppState>,
    line: Arc<Line>,
    /// The client, when it was let in. A client which was refused is closed already : it answers, or goes.
    client: Option<Arc<Client>>,
    read: Read,
    /// The library, while a message which comes in several frames is on its way : what it keeps of its parts.
    protocol: Option<Box<Protocol>>,
    /// A message which waits for its turn to be handled, and what came behind it : nothing more is read of the
    /// client until it has its turn.
    behind: Option<Box<Behind>>,
    /// What a client of the encrypted channel sends is opened with it.
    opening: Option<Box<Sealing>>,
    /// The client is closed : when its socket is cut at the latest.
    closing: Option<Pin<Box<tokio::time::Sleep>>>,
    /// The beat at which something last came from the client.
    heard: u32,
    /// The client closed, or is closed by the task of its socket : nothing more is read of it.
    went: bool,
    /// The client did not speak the protocol and is closed : what it still sends is read and thrown away.
    thrown_away: bool,
    /// The connection is over : the client is forgotten, and its socket closed.
    over: bool,
    /// The room of the connection the socket came on, held until it closes.
    _room: Connection,
    /// Its place among the open sockets, given back at its end.
    _place: Place,
}

/// A message of a client which waits for its turn to be handled.
type Waits = Pin<Box<dyn Future<Output = ()> + Send>>;

/// What a client sent and is not handled yet : nearly never anything, so a socket keeps a place for it and no more.
struct Behind {
    /// The message which waits for its turn.
    waits: Waits,
    /// The messages which came behind it, the next one last.
    messages: Vec<Message>,
    /// The client did not speak the protocol behind them : the code it is closed with, once they are handled.
    refused: Option<u16>,
}

impl Serving {
    fn of(
        state: Arc<AppState>,
        place: Place,
        room: Connection,
        line: Arc<Line>,
        client: Option<Arc<Client>>,
        opening: Option<Box<Sealing>>,
        early: BytesMut,
    ) -> Self {
        // Its pings start now.
        place.serves(&line);
        let heard = place.open.beat.load(Ordering::Relaxed);
        let mut serving = Self {
            state,
            line,
            client,
            read: Read { bytes: early, long: false, in_parts: false },
            protocol: None,
            behind: None,
            opening,
            closing: None,
            heard,
            went: false,
            thrown_away: false,
            over: false,
            _room: room,
            _place: place,
        };
        // What it sent while it waited to be let in is its first message.
        serving.parse();
        serving
    }

    /// The longest message the client may send, and the room a long one is read into.
    fn most(&self) -> (usize, usize) {
        match &self.client {
            None => (server::MOST_RECEIVED_REFUSED, READ_OF_A_LONG_MESSAGE),
            Some(client) if client.kind() == Kind::LocalClient => (client.most_received(), READ_OF_FILES),
            Some(client) => (client.most_received(), READ_OF_A_LONG_MESSAGE),
        }
    }

    /// Goes on with the socket as far as it goes now : `Ready` at the end of the connection.
    fn goes_on(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        let room = self.most().1;
        // Whether the beat of the sockets reached this one : its ping is due once what came is handled.
        let mut pinged = false;
        loop {
            // A message which waits for its turn keeps the ones behind it waiting : once it has it, they are
            // handled in their order.
            while let Some(behind) = self.behind.as_mut() {
                if behind.waits.as_mut().poll(cx).is_pending() {
                    break;
                }
                if let Some(behind) = self.behind.take() {
                    self.handle_all(behind.messages, behind.refused);
                }
            }

            // The socket : what waits for room, whether the connection is over, and what came.
            let mut out = self.line.out.lock();
            if !out.task.as_ref().is_some_and(|task| task.will_wake(cx.waker())) {
                out.task = Some(cx.waker().clone());
            }
            out.poll_room(cx, &self.line.waiting);
            if out.broken || out.stream.is_none() {
                return Poll::Ready(());
            }
            if out.over {
                // The close is out, and the client closed too : the connection is over.
                if out.frames.is_empty() && self.went {
                    return Poll::Ready(());
                }
                // Else the client has a moment to answer, and what it is still told a moment to go out.
                if self.closing.is_none() {
                    self.closing = Some(Box::pin(tokio::time::sleep(CLOSE_PATIENCE)));
                }
            }
            pinged |= std::mem::take(&mut out.pinged);
            let came = if self.thrown_away {
                out.poll_thrown_away(cx)
            } else if self.behind.is_none() && !self.went {
                out.poll_read(cx, &mut self.read, room)
            } else {
                Poll::Pending
            };
            drop(out);
            match came {
                Poll::Ready(Ok(0) | Err(_)) => return Poll::Ready(()),
                Poll::Ready(Ok(_)) => {
                    self.heard = self._place.open.beat.load(Ordering::Relaxed);
                    self.parse();
                    continue;
                }
                Poll::Pending => {}
            }

            // The time : the end of a close, or the ping of the client, which finds a silence which is too long.
            if let Some(closing) = self.closing.as_mut() {
                if closing.as_mut().poll(cx).is_ready() {
                    return Poll::Ready(());
                }
            } else if pinged {
                let beat = Beat::of(self.state.ws.ping, self.state.ws.silence);
                let silent = self._place.open.beat.load(Ordering::Relaxed).wrapping_sub(self.heard);
                if silent >= beat.silent {
                    // Nothing came for too long, not even the answer to a ping : the client is gone.
                    self.went = true;
                    self.line.closes(None, "");
                    continue;
                }
                self.line.says(OpCode::Ping, Bytes::new());
            }
            return Poll::Pending;
        }
    }

    /// The frames which came whole become messages : the library unmasks them, checks them, and puts together the
    /// messages which come in several frames. It is kept from one time to the next only while such a message is on
    /// its way.
    fn parse(&mut self) {
        let most = self.most().0;
        let Some(mut frames) = self.read.whole_frames(most) else { return };
        let mut protocol = match self.protocol.take() {
            Some(kept) => *kept,
            None => Protocol::new(Role::Server, most, most),
        };
        let mut messages = Vec::new();
        let refused = match protocol.process_into(&mut frames, &mut messages) {
            Err(error) => Some(close_code_of(&error)),
            // The frames were whole : the library read them to their end, or they were not what they said.
            Ok(()) if !frames.is_empty() => Some(PROTOCOL_ERROR),
            Ok(()) => {
                if self.read.in_parts {
                    self.protocol = Some(Box::new(protocol));
                }
                None
            }
        };
        messages.reverse();
        self.handle_all(messages, refused);
    }

    /// Handles messages of the client in their order, the next one last in the list : a message which has to wait
    /// for its turn keeps the ones behind it. What did not parse came behind them all (`refused`).
    fn handle_all(&mut self, mut messages: Vec<Message>, refused: Option<u16>) {
        while let Some(message) = messages.pop() {
            if let Some(waits) = self.handle(message) {
                self.behind = Some(Box::new(Behind { waits, messages, refused }));
                return;
            }
            // Nothing is read behind a close, or behind what ended the client.
            if self.went {
                return;
            }
        }
        // The client is told what its fault is, and has a moment to read it : what it still sends meanwhile is
        // read and thrown away, so that its machine does not answer the close with a reset.
        if let Some(code) = refused {
            self.thrown_away = true;
            self.read.bytes = BytesMut::new();
            self.protocol = None;
            self.line.closes(Some(code), "");
        }
    }

    /// One message of the client. What waits for a turn to handle it is given, when it has to wait.
    fn handle(&mut self, message: Message) -> Option<Waits> {
        match message {
            // A client which is closed is not listened to any more : it answers the close, or goes.
            Message::Text(_) | Message::Binary(_) if self.closing.is_some() || self.went => {}
            Message::Text(text) => match (self.client.as_ref(), self.opening.is_some()) {
                // A client of the encrypted channel sends sealed binary frames only : anything else ends it.
                (_, true) => self.ends_it(),
                (Some(client), false) => return received(&self.state, client, text_of(text)),
                (None, false) => {}
            },
            Message::Binary(bytes) => match (self.client.as_ref(), self.opening.as_mut()) {
                (Some(client), Some(opening)) => match opening.open(Vec::from(bytes)) {
                    Some(text) => return received(&self.state, client, text),
                    None => self.ends_it(),
                },
                // A binary message is read as the text it holds (`Buffer.from(message).toString()`).
                (Some(client), None) => return received(&self.state, client, text_of(bytes)),
                (None, _) => {}
            },
            // The answer to a ping, as the protocol asks.
            Message::Ping(payload) => self.line.says(OpCode::Pong, payload),
            Message::Pong(_) => {}
            Message::Close(reason) => {
                self.went = true;
                // What the process keeps of the client goes now : it is told nothing more.
                if let Some(client) = &self.client {
                    server::left(&self.state.core, client);
                }
                // Its close is answered with its own code.
                self.line.closes(reason.map(|reason| reason.code), "");
            }
        }
        None
    }

    /// Ends a client which sent what it may not : it is closed, and nothing more is read of it.
    fn ends_it(&mut self) {
        self.went = true;
        self.line.closes(None, "");
    }

    /// The connection is over : what the process keeps of the client goes (what Redis keeps of it is taken out
    /// behind it, its socket does not stay open for that), and its socket is closed.
    fn ends(&mut self) {
        if std::mem::replace(&mut self.over, true) {
            return;
        }
        if let Some(client) = &self.client {
            server::left(&self.state.core, client);
        }
        self.line.ends();
    }
}

/// A message of a client is handled, on a task of its own : now when its turns are free (nothing is given then),
/// else once they are : what waits for them is given, and nothing more is read of the client until it is done.
fn received(state: &AppState, client: &Arc<Client>, text: String) -> Option<Waits> {
    let app = &state.core;
    let text = server::received_now(app, client, text).err()?;
    let (app, client) = (Arc::clone(app), Arc::clone(client));
    Some(Box::pin(async move { server::received(&app, &client, text).await }))
}

impl Future for Serving {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.over {
            return Poll::Ready(());
        }
        let gone = self.goes_on(cx);
        if gone.is_ready() {
            self.ends();
        }
        gone
    }
}

impl Drop for Serving {
    /// A task which is cut (the server stops) ends here too.
    fn drop(&mut self) {
        self.ends();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use am_crypto::channel::Tickets;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    use super::*;

    fn headers(pairs: &[(http::header::HeaderName, &'static str)]) -> HeaderMap {
        pairs.iter().map(|(name, value)| (name.clone(), HeaderValue::from_static(value))).collect()
    }

    fn now_seconds() -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("a clock after 1970").as_secs()
    }

    /// A connection of the machine : the end the server holds, and the end of its client.
    async fn pair() -> (TcpStream, TcpStream) {
        let listener =
            tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await.expect("a free port binds");
        let address = listener.local_addr().expect("bound address");
        let (client, accepted) = tokio::join!(TcpStream::connect(address), listener.accept());
        let held = accepted.expect("accepted").0;
        // A socket a handshake was answered on is known to take what is written : so is this one, from here on.
        held.writable().await.expect("a socket which is written to");
        (held, client.expect("connected"))
    }

    /// The line of a connection of the machine, what tells its client, the end of the client, and how often the
    /// task of the socket was woken.
    async fn line(sealing: Option<Box<Sealing>>) -> (Arc<Line>, Outbox, TcpStream, Arc<Woken>) {
        let (held, client) = pair().await;
        let line = Arc::new(Line::new(held, sealing));
        let woken = Arc::new(Woken::default());
        line.out.lock().task = Some(Waker::from(Arc::clone(&woken)));
        let outbox = Outbox::of(Arc::clone(&line) as Arc<dyn Wire>);
        (line, outbox, client, woken)
    }

    /// A task which counts how often it is woken.
    #[derive(Default)]
    struct Woken(AtomicUsize);

    impl std::task::Wake for Woken {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    impl Woken {
        fn times(&self) -> usize {
            self.0.load(Ordering::Relaxed)
        }
    }

    /// One frame of the server, as a client reads it : its kind (1 a text, 2 bytes, 8 a close, 9 a ping, 10 its
    /// answer) and what it holds.
    async fn frame(stream: &mut TcpStream) -> (u8, Vec<u8>) {
        tokio::time::timeout(Duration::from_secs(20), whole_frame(stream)).await.expect("a frame in time")
    }

    async fn whole_frame(stream: &mut TcpStream) -> (u8, Vec<u8>) {
        let mut head = [0_u8; 2];
        stream.read_exact(&mut head).await.expect("the head of a frame");
        assert_eq!(head[0] & 0xf0, 0x80, "a whole message, nothing reserved");
        assert_eq!(head[1] & 0x80, 0, "a server masks nothing");
        let length = match head[1] {
            126 => {
                let mut more = [0_u8; 2];
                stream.read_exact(&mut more).await.expect("a length");
                usize::from(u16::from_be_bytes(more))
            }
            127 => {
                let mut more = [0_u8; 8];
                stream.read_exact(&mut more).await.expect("a length");
                usize::try_from(u64::from_be_bytes(more)).expect("a length which fits")
            }
            short => usize::from(short),
        };
        let mut payload = vec![0_u8; length];
        stream.read_exact(&mut payload).await.expect("what a frame holds");
        (head[0] & 0x0f, payload)
    }

    fn waits(line: &Line) -> usize {
        line.waiting.load(Ordering::Relaxed)
    }

    #[test]
    fn the_close_of_a_refused_client_is_the_one_of_the_node_backend() {
        assert_eq!((server::CLOSE_CODE, server::CLOSE_REASON), (1000, "Invalid client"));
        // A server which stops says that it goes away : no client takes that for a refusal.
        assert_eq!(server::GOING_AWAY_CODE, 1001);
        assert_ne!(server::GOING_AWAY_REASON, server::CLOSE_REASON);
        // The close of a session of the panel which is over is one of the application's own (4000-4999).
        assert!((4000..5000).contains(&SESSION_OVER));
        // A close holds its code, then its reason ; the answer to a close which said nothing says nothing.
        let close = Queued::close(Some(server::CLOSE_CODE), server::CLOSE_REASON);
        assert_eq!((close.head(), close.ends, close.told), (&[0x88, 16][..], true, 0));
        assert_eq!((&close.payload[..2], &close.payload[2..]), (&[3, 232][..], &b"Invalid client"[..]));
        let nothing = Queued::close(None, "ignored");
        assert_eq!((nothing.head(), nothing.payload.len(), nothing.length()), (&[0x88, 0][..], 0, 2));
        // The faults of a client which does not speak the protocol, by what the library found.
        assert_eq!(close_code_of(&sockudo_ws::Error::InvalidUtf8), 1007);
        assert_eq!(close_code_of(&sockudo_ws::Error::MessageTooLarge), 1009);
        assert_eq!(close_code_of(&sockudo_ws::Error::FrameTooLarge), 1009);
        assert_eq!(close_code_of(&sockudo_ws::Error::Protocol("client frames must be masked")), 1002);
        assert_eq!(close_code_of(&sockudo_ws::Error::InvalidCloseCode(1005)), 1002);
    }

    #[test]
    fn the_head_of_a_frame_says_its_kind_and_its_length() {
        let head_of = |opcode: OpCode, length: usize| {
            let frame = Queued::of(opcode, Bytes::from(vec![b'x'; length]), length);
            assert_eq!(frame.length(), frame.head().len() + length);
            (frame.head().to_vec(), frame.ends)
        };
        assert_eq!(head_of(OpCode::Text, 3), (vec![0x81, 3], false));
        assert_eq!(head_of(OpCode::Text, 125), (vec![0x81, 125], false));
        assert_eq!(head_of(OpCode::Text, 126), (vec![0x81, 126, 0, 126], false));
        assert_eq!(head_of(OpCode::Binary, 65_535), (vec![0x82, 126, 0xff, 0xff], false));
        assert_eq!(head_of(OpCode::Binary, 65_536), (vec![0x82, 127, 0, 0, 0, 0, 0, 1, 0, 0], false));
        assert_eq!(head_of(OpCode::Ping, 0), (vec![0x89, 0], false));
        assert_eq!(head_of(OpCode::Pong, 5), (vec![0x8a, 5], false));
        assert_eq!(head_of(OpCode::Close, 2), (vec![0x88, 2], true));
    }

    #[test]
    fn a_request_asks_for_a_web_socket_with_its_upgrade_header() {
        let mut headers = HeaderMap::new();
        assert!(!is_upgrade(&headers));
        headers.insert(UPGRADE, HeaderValue::from_static("WebSocket"));
        assert!(is_upgrade(&headers));
        headers.insert(UPGRADE, HeaderValue::from_static("h2c"));
        assert!(!is_upgrade(&headers));
        headers.insert(UPGRADE, HeaderValue::from_static("h2c, websocket"));
        assert!(is_upgrade(&headers));
        headers.insert(UPGRADE, HeaderValue::from_static("websockets"));
        assert!(!is_upgrade(&headers));
        headers.insert(UPGRADE, HeaderValue::from_bytes(b"websocket\xff").expect("a header"));
        assert!(!is_upgrade(&headers), "what is no text asks for nothing");
    }

    #[test]
    fn a_handshake_is_a_get_of_version_13_with_a_key() {
        // The example of RFC 6455.
        let asked = headers(&[(SEC_WEBSOCKET_KEY, "dGhlIHNhbXBsZSBub25jZQ=="), (SEC_WEBSOCKET_VERSION, "13")]);
        assert_eq!(
            handshake(&Method::GET, &asked),
            Some(Handshake { accept: "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=".to_owned(), protocol: None })
        );
        let spaced = headers(&[(SEC_WEBSOCKET_KEY, "dGhlIHNhbXBsZSBub25jZQ=="), (SEC_WEBSOCKET_VERSION, " 13 ")]);
        assert!(handshake(&Method::GET, &spaced).is_some());
        // What is none : another method, another version, no version, no key, an empty key, a key which is no text.
        assert_eq!(handshake(&Method::POST, &asked), None);
        assert_eq!(handshake(&Method::HEAD, &asked), None);
        for version in ["8", "12", "14", "13, 8", "thirteen", ""] {
            assert_eq!(
                handshake(
                    &Method::GET,
                    &headers(&[(SEC_WEBSOCKET_KEY, "dGhlIHNhbXBsZSBub25jZQ=="), (SEC_WEBSOCKET_VERSION, version)])
                ),
                None,
                "{version:?}"
            );
        }
        assert_eq!(handshake(&Method::GET, &headers(&[(SEC_WEBSOCKET_KEY, "dGhlIHNhbXBsZSBub25jZQ==")])), None);
        assert_eq!(handshake(&Method::GET, &headers(&[(SEC_WEBSOCKET_VERSION, "13")])), None);
        assert_eq!(handshake(&Method::GET, &headers(&[(SEC_WEBSOCKET_KEY, ""), (SEC_WEBSOCKET_VERSION, "13")])), None);
        assert_eq!(handshake(&Method::GET, &HeaderMap::new()), None);
        let mut no_text = headers(&[(SEC_WEBSOCKET_VERSION, "13")]);
        no_text.insert(SEC_WEBSOCKET_KEY, HeaderValue::from_bytes(b"a2V5\xff").expect("a header"));
        assert_eq!(handshake(&Method::GET, &no_text), None);
    }

    #[test]
    fn a_client_gets_the_first_protocol_it_offers() {
        let offered = |protocols: &'static str| {
            let asked = headers(&[
                (SEC_WEBSOCKET_KEY, "a2V5"),
                (SEC_WEBSOCKET_VERSION, "13"),
                (SEC_WEBSOCKET_PROTOCOL, protocols),
            ]);
            handshake(&Method::GET, &asked).expect("a handshake").protocol
        };
        assert_eq!(offered("json"), Some(HeaderValue::from_static("json")));
        assert_eq!(offered("chat, superchat"), Some(HeaderValue::from_static("chat")));
        assert_eq!(offered(" , ,json , xml"), Some(HeaderValue::from_static("json")));
        assert_eq!(offered(""), None);
        assert_eq!(offered(" , "), None);
        let none = headers(&[(SEC_WEBSOCKET_KEY, "a2V5"), (SEC_WEBSOCKET_VERSION, "13")]);
        assert_eq!(handshake(&Method::GET, &none).expect("a handshake").protocol, None);
    }

    #[test]
    fn sealed_messages_are_counted_in_each_direction() {
        let key = SessionKey::from_bytes([5; 32]).expect("a key");
        let mut sending = Sealing::new(key.clone(), "s2c");
        let first = sending.seal(b"one").expect("sealed");
        let second = sending.seal(b"two").expect("sealed");
        // What the browser does : the messages of the server open in their order only.
        assert!(key.open(&aad::ws("s2c", 1), first.clone()).is_err());
        assert_eq!(key.open(&aad::ws("s2c", 0), first).expect("opened").plain, b"one");
        assert_eq!(key.open(&aad::ws("s2c", 1), second).expect("opened").plain, b"two");
        let mut receiving = Sealing::new(key.clone(), "c2s");
        let from_browser = key.seal(&aad::ws("c2s", 0), b"hello").expect("sealed");
        assert_eq!(receiving.open(from_browser.clone()).as_deref(), Some("hello"));
        // The same message again is not the next one.
        assert_eq!(receiving.open(from_browser), None);
    }

    #[test]
    fn a_sealed_message_opens_for_its_session_its_direction_and_its_place_only() {
        let key = SessionKey::from_bytes([5; 32]).expect("a key");
        let other = SessionKey::from_bytes([6; 32]).expect("a key");
        let opens = |sealed: Vec<u8>| Sealing::new(key.clone(), "c2s").open(sealed);
        assert_eq!(
            opens(key.seal(&aad::ws("c2s", 0), "the first".as_bytes()).expect("sealed")).as_deref(),
            Some("the first")
        );
        // The key of another session, the other direction, another place, another kind of message.
        assert_eq!(opens(other.seal(&aad::ws("c2s", 0), b"x").expect("sealed")), None);
        assert_eq!(opens(key.seal(&aad::ws("s2c", 0), b"x").expect("sealed")), None);
        assert_eq!(opens(key.seal(&aad::ws("c2s", 1), b"x").expect("sealed")), None);
        assert_eq!(opens(key.seal(aad::WS_QUERY, b"x").expect("sealed")), None);
        assert_eq!(opens(key.seal(aad::REQUEST, b"x").expect("sealed")), None);
        // What was changed on the way, what is too short to be sealed, and what is no text once it is open.
        let mut changed = key.seal(&aad::ws("c2s", 0), b"x").expect("sealed");
        let last = changed.len() - 1;
        changed[last] ^= 1;
        assert_eq!(opens(changed), None);
        assert_eq!(opens(Vec::new()), None);
        assert_eq!(opens(vec![1, 2, 3]), None);
        assert_eq!(opens(key.seal(&aad::ws("c2s", 0), &[0xff, 0xfe]).expect("sealed")), None);
        // A message which did not open is not counted : the next one of the client is still the one which is waited for.
        let mut receiving = Sealing::new(key.clone(), "c2s");
        assert_eq!(receiving.open(vec![1, 2, 3]), None);
        assert_eq!(
            receiving.open(key.seal(&aad::ws("c2s", 0), b"still the first").expect("sealed")).as_deref(),
            Some("still the first")
        );
        assert_eq!(
            receiving.open(key.seal(&aad::ws("c2s", 1), b"the second").expect("sealed")).as_deref(),
            Some("the second")
        );
    }

    #[test]
    fn the_query_of_a_client_is_plain_or_sealed_with_its_session() {
        let channel = Channel::new("the secret of the installation");
        let tickets = Tickets::new(b"the secret of the installation").expect("tickets");
        let key = SessionKey::from_bytes([7; 32]).expect("a key");
        let inner = "authTokenInfo=ws-browser-client-sync&authorization=token&user-path=shop";
        let ticket = tickets.issue(&key, now_seconds() + 60).expect("a ticket");
        let sealed = |key: &SessionKey, aad: &[u8], text: &str| {
            am_crypto::channel::encode(&key.seal(aad, text.as_bytes()).expect("sealed"))
        };
        let opened = |query: &str| match opened_query(&channel, query.to_owned()) {
            Opened::Clear(query) => format!("clear {query}"),
            Opened::Sealed(_, query) => format!("sealed {query}"),
            Opened::Over => "over".to_owned(),
        };

        // Without a ticket the query is the query, whatever it holds.
        assert_eq!(opened(""), "clear ");
        assert_eq!(opened("x-am-authorization=token&q=anything"), "clear x-am-authorization=token&q=anything");
        assert_eq!(opened("notamsc=1&amscx=2"), "clear notamsc=1&amscx=2");
        // With the ticket of its session, the query is what the session sealed.
        let q = sealed(&key, aad::WS_QUERY, inner);
        assert_eq!(opened(&format!("amsc={ticket}&q={q}")), format!("sealed {inner}"));
        assert_eq!(opened(&format!("q={q}&other=1&amsc={ticket}")), format!("sealed {inner}"));
        if let Opened::Sealed(opened_key, _) = opened_query(&channel, format!("amsc={ticket}&q={q}")) {
            // The key it gives is the one of the session : what the server seals with it, the browser opens.
            let said = opened_key.seal(&aad::ws("s2c", 0), b"hello").expect("sealed");
            assert_eq!(key.open(&aad::ws("s2c", 0), said).expect("opened").plain, b"hello");
        }

        // A session which is over or unknown, and a query which is not the one of the session : the panel starts anew.
        let expired = tickets.issue(&key, now_seconds() - 60).expect("a ticket");
        let of_another_installation =
            Tickets::new(b"another secret").expect("tickets").issue(&key, now_seconds() + 60).expect("a ticket");
        let other_key = SessionKey::from_bytes([8; 32]).expect("a key");
        for query in [
            format!("amsc={expired}&q={q}"),
            format!("amsc={of_another_installation}&q={q}"),
            format!("amsc=no-ticket&q={q}"),
            format!("amsc=&q={q}"),
            format!("amsc={ticket}"),
            format!("amsc={ticket}&q="),
            format!("amsc={ticket}&q=not-base64-url!"),
            format!("amsc={ticket}&q={}", sealed(&other_key, aad::WS_QUERY, inner)),
            format!("amsc={ticket}&q={}", sealed(&key, aad::REQUEST, inner)),
            format!("amsc={ticket}&q={}", sealed(&key, &aad::ws("c2s", 0), inner)),
            format!(
                "amsc={ticket}&q={}",
                am_crypto::channel::encode(&key.seal(aad::WS_QUERY, &[0xff, 0xfe]).expect("sealed"))
            ),
        ] {
            assert_eq!(opened(&query), "over", "{query}");
        }
        // A channel which is off opens no session.
        assert!(opened_query(&Channel::new("another secret"), format!("amsc={ticket}&q={q}")).is_over());
    }

    impl Opened {
        fn is_over(&self) -> bool {
            matches!(self, Self::Over)
        }
    }

    #[tokio::test]
    async fn the_open_sockets_are_counted_and_forgotten_when_they_end() {
        let usual = Sessions::default();
        assert_eq!((usual.ping, usual.silence), (PING, SILENCE));
        assert!(SILENCE > PING * 2, "a client is gone after two pings without an answer, not before");
        assert_eq!(usual.count(), 0);

        let sessions = Sessions::with_heartbeat(Duration::from_millis(10), Duration::from_millis(40));
        assert_eq!((sessions.ping, sessions.silence), (Duration::from_millis(10), Duration::from_millis(40)));
        let (leave, left) = tokio::sync::oneshot::channel::<()>();
        // A task keeps its place among the open sockets to its end.
        let waits = |sessions: &Sessions| {
            sessions.spawn(|place| async move {
                let _place = place;
                std::future::pending::<()>().await;
            });
        };
        sessions.spawn(|place| async move {
            let _place = place;
            let _ = left.await;
        });
        waits(&sessions);
        waits(&sessions);
        assert_eq!(sessions.count(), 3);
        leave.send(()).expect("the session waits");
        tokio::time::timeout(Duration::from_secs(5), async {
            while sessions.count() != 2 {
                sessions.open.ended.notified().await;
            }
        })
        .await
        .expect("a session which ended is not counted any more");
        // The place of the one which ended is taken by the next one : the open ones keep theirs.
        let places = |sessions: &Sessions| {
            let held = sessions.open.held.lock();
            (held.places.len(), held.free.len(), held.places.capacity())
        };
        assert_eq!(places(&sessions).1, 1);
        waits(&sessions);
        assert_eq!((sessions.count(), places(&sessions).0, places(&sessions).1), (3, 3, 0));
        // A task which ends before it is even looked at is counted out too.
        sessions.spawn(|place| async move { drop(place) });
        tokio::time::timeout(Duration::from_secs(5), async {
            while sessions.count() != 3 {
                sessions.open.ended.notified().await;
            }
        })
        .await
        .expect("it ended");

        // What is still open when the server stops is cut, and nothing is kept of it.
        sessions.cut();
        tokio::time::timeout(Duration::from_secs(5), sessions.all_ended()).await.expect("they all ended");
        assert_eq!((sessions.count(), places(&sessions)), (0, (0, 0, 0)));
    }

    #[test]
    fn a_task_which_is_dropped_where_it_is_made_gives_its_place_back() {
        // A runtime which stopped drops the task it is given there and then, on the thread which gives it : the
        // open sockets are not held meanwhile, or that thread would wait for itself, and the process would not end.
        let runtime =
            tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().expect("a runtime");
        let handle = runtime.handle().clone();
        runtime.shutdown_timeout(Duration::from_secs(5));
        let _stopped = handle.enter();
        let sessions = Sessions::default();
        for _ in 0..3 {
            sessions.spawn(|place| async move {
                let _place = place;
                std::future::pending::<()>().await;
            });
            assert_eq!(sessions.count(), 0);
        }
        let held = sessions.open.held.lock();
        assert_eq!((held.places.len(), held.free.len(), held.starting.len()), (0, 0, 0));
    }

    #[tokio::test]
    async fn what_a_client_is_told_is_written_where_it_is_told_and_wakes_nobody() {
        let (line, outbox, mut client, woken) = line(None).await;
        outbox.text("one".to_owned());
        let shared = Bytes::from(r#"{"type":"NOTIFICATION"}"#.to_owned());
        outbox.shared(&shared);
        outbox.text("x".repeat(70_000));
        assert_eq!(frame(&mut client).await, (1, b"one".to_vec()));
        assert_eq!(frame(&mut client).await, (1, shared.to_vec()));
        assert_eq!(frame(&mut client).await, (1, vec![b'x'; 70_000]));
        // The socket took each of them at once : nothing waits, nothing is kept, and its task slept on.
        assert_eq!((waits(&line), woken.times()), (0, 0));
        let out = line.out.lock();
        assert_eq!((out.frames.len(), out.frames.capacity(), out.written, out.full, out.over), (0, 0, 0, false, false));
    }

    #[test]
    fn a_shared_message_is_written_without_a_copy() {
        let mut out = Out {
            stream: None,
            frames: VecDeque::new(),
            written: 0,
            sealing: None,
            task: None,
            full: false,
            over: false,
            broken: false,
            pinged: false,
        };
        let text = Bytes::from(r#"{"type":"NOTIFICATION"}"#.to_owned());
        let frame = out.told(text.clone()).expect("a frame");
        assert_eq!((frame.head(), frame.told, frame.ends), (&[0x81, 23][..], 23, false));
        assert_eq!(frame.payload.as_ptr(), text.as_ptr(), "the same bytes");
        // Neither is a text of its own : the frame holds the bytes of the text.
        let own = "a text of its own".to_owned();
        let address = own.as_ptr();
        assert_eq!(out.told(Bytes::from(own)).expect("a frame").payload.as_ptr(), address);
    }

    #[tokio::test]
    async fn a_socket_which_is_full_keeps_what_it_did_not_take_and_its_task_writes_it_in_order() {
        let (line, outbox, mut client, woken) = line(None).await;
        // The client reads nothing : its socket fills up.
        let long = Bytes::from(vec![b'x'; 256 * 1024]);
        let mut sent = 0;
        while !line.out.lock().full {
            outbox.shared(&long);
            sent += 1;
            assert!(sent < 4096, "the socket never filled up");
        }
        for at in 0..3 {
            outbox.text(format!("behind {at}"));
        }
        let waiting = waits(&line);
        assert!(waiting >= long.len() + 24 && waiting <= sent * long.len() + 24, "{waiting} bytes wait");
        // Its task was told once that the socket is full, not for every message which waits.
        assert_eq!(woken.times(), 1);
        let kept = line.out.lock().frames.len();
        assert!(kept >= 4, "{kept} frames wait");
        // A ping says nothing what waits does not say : a socket which is full is sent none.
        line.says(OpCode::Ping, Bytes::new());
        assert_eq!(line.out.lock().frames.len(), kept);

        // The client reads : the task of the socket writes what waited as room is made, in the order it came.
        let reading = tokio::spawn(async move {
            for _ in 0..sent {
                let (kind, payload) = frame(&mut client).await;
                assert_eq!((kind, payload.len()), (1, 256 * 1024));
            }
            let mut behind = Vec::new();
            for _ in 0..3 {
                behind.push(String::from_utf8(frame(&mut client).await.1).expect("a text"));
            }
            behind
        });
        std::future::poll_fn(|cx| {
            let mut out = line.out.lock();
            out.poll_room(cx, &line.waiting);
            if out.frames.is_empty() { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
        assert_eq!(reading.await.expect("read"), ["behind 0", "behind 1", "behind 2"]);
        let out = line.out.lock();
        assert_eq!((waits(&line), out.frames.capacity(), out.written, out.full, out.broken), (0, 0, 0, false, false));
    }

    #[tokio::test]
    async fn what_is_left_to_the_task_of_a_socket_is_written_by_it_in_order() {
        let (line, outbox, mut client, woken) = line(None).await;
        // What one task reads for many clients (what the other servers publish) is not written by that task.
        let first = Bytes::from_static(b"the first");
        outbox.shared_later(&first);
        outbox.shared_later(&Bytes::from_static(b"the second"));
        // What is told meanwhile goes behind what waits : the order of a client is the order it is told in.
        outbox.text("the third".to_owned());
        {
            let out = line.out.lock();
            assert_eq!((out.frames.len(), out.full, out.written), (3, true, 0));
            assert_eq!(out.frames[0].payload.as_ptr(), first.as_ptr(), "the same bytes, not a copy");
        }
        // The task of the socket was woken for it once, and writes all of it.
        assert_eq!((woken.times(), waits(&line)), (1, 28));
        std::future::poll_fn(|cx| {
            let mut out = line.out.lock();
            out.poll_room(cx, &line.waiting);
            if out.frames.is_empty() { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
        for text in ["the first", "the second", "the third"] {
            assert_eq!(frame(&mut client).await, (1, text.as_bytes().to_vec()));
        }
        {
            let out = line.out.lock();
            assert_eq!((waits(&line), out.full, out.frames.capacity()), (0, false, 0));
        }
        // From here on, what is told is written where it is told again.
        outbox.text("the fourth".to_owned());
        assert_eq!(frame(&mut client).await, (1, b"the fourth".to_vec()));
        assert_eq!(woken.times(), 1);
        // A socket which is closed takes nothing more, either way.
        assert!(line.send(Frame::Close));
        assert!(!line.hand(Frame::Text("too late".to_owned())));
        outbox.shared_later(&first);
        assert_eq!(waits(&line), 0);
    }

    #[tokio::test]
    async fn a_close_goes_out_and_nothing_follows_it() {
        let (line, outbox, mut client, woken) = line(None).await;
        outbox.text("before".to_owned());
        assert!(line.send(Frame::Close));
        // Nothing more is taken : it does not wait either.
        assert!(!line.send(Frame::Text("after".to_owned())));
        outbox.text("after".to_owned());
        assert!(!line.send(Frame::GoingAway));
        assert_eq!(waits(&line), 0);
        assert_eq!(frame(&mut client).await, (1, b"before".to_vec()));
        let (kind, close) = frame(&mut client).await;
        assert_eq!((kind, &close[..2], &close[2..]), (8, &[3, 232][..], &b"Invalid client"[..]));
        // The task of the socket goes on from here : it was told so.
        assert!(woken.times() >= 1);
        {
            let out = line.out.lock();
            assert!(out.over && !out.broken);
        }

        // A server which stops says that it goes away.
        let (line, _outbox, mut client, _woken) = self::line(None).await;
        assert!(line.send(Frame::GoingAway));
        let (kind, close) = frame(&mut client).await;
        assert_eq!((kind, &close[..2], &close[2..]), (8, &[3, 233][..], &b"Server is going away"[..]));
    }

    #[tokio::test]
    async fn every_message_of_the_encrypted_channel_is_sealed_in_its_place() {
        let key = SessionKey::from_bytes([5; 32]).expect("a key");
        let (line, outbox, mut client, _woken) = line(Some(Box::new(Sealing::new(key.clone(), "s2c")))).await;
        outbox.shared(&Bytes::from_static(b"one"));
        outbox.text("two".to_owned());
        for (at, text) in [b"one", b"two"].into_iter().enumerate() {
            let (kind, sealed) = frame(&mut client).await;
            assert_eq!(kind, 2, "bytes, not a text");
            assert_eq!(key.open(&aad::ws("s2c", at as u64), sealed).expect("opened").plain, text);
        }
        // What waits is counted as what the client is told, not as what it is sealed into.
        assert_eq!(waits(&line), 0);
        // The close itself is in the clear : it is the protocol, and says nothing.
        assert!(line.send(Frame::Close));
        assert_eq!(frame(&mut client).await.0, 8);
    }

    #[tokio::test]
    async fn the_task_of_a_socket_closes_it_behind_the_frame_which_is_being_written() {
        let (line, outbox, mut client, _woken) = line(None).await;
        let long = Bytes::from(vec![b'x'; 256 * 1024]);
        let mut sent = 0;
        while !line.out.lock().full {
            outbox.shared(&long);
            sent += 1;
            assert!(sent < 4096, "the socket never filled up");
        }
        outbox.text("never written".to_owned());
        let (begun, kept) = {
            let out = line.out.lock();
            (usize::from(out.written > 0), out.frames.len())
        };
        assert!(kept >= 2);
        // The client did not speak the protocol : what waited for it is not written, but for the frame it has a
        // part of already.
        line.closes(Some(TOO_LONG), "");
        {
            let out = line.out.lock();
            assert_eq!((out.frames.len(), out.over), (begun + 1, true));
            assert!(out.frames.back().is_some_and(|last| last.ends));
        }
        assert_eq!(waits(&line), begun * long.len());
        assert!(!line.send(Frame::Text("too late".to_owned())));
        // Its close goes out once the socket has room, and nothing after it.
        let reading = tokio::spawn(async move {
            let mut read = 0;
            loop {
                let next = frame(&mut client).await;
                read += 1;
                if next.0 == 8 {
                    return (read, next);
                }
            }
        });
        std::future::poll_fn(|cx| {
            let mut out = line.out.lock();
            out.poll_room(cx, &line.waiting);
            if out.frames.is_empty() { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
        let (read, last) = reading.await.expect("read");
        assert_eq!(last, (8, 1009_u16.to_be_bytes().to_vec()));
        assert!(read <= sent + 1, "{read} frames were read, {sent} were told");
        assert_eq!(waits(&line), 0);
    }

    #[tokio::test]
    async fn the_end_of_a_connection_closes_the_socket_whoever_holds_the_line() {
        let (line, outbox, mut client, _woken) = line(None).await;
        outbox.text("told".to_owned());
        line.ends();
        // What tells the client still holds the line : the socket is closed all the same.
        assert_eq!(frame(&mut client).await, (1, b"told".to_vec()));
        let mut rest = Vec::new();
        tokio::time::timeout(Duration::from_secs(5), client.read_to_end(&mut rest))
            .await
            .expect("closed in time")
            .expect("read to its end");
        assert!(rest.is_empty());
        outbox.text("for nobody".to_owned());
        assert!(!line.send(Frame::Close));
        let out = line.out.lock();
        assert!(out.stream.is_none() && out.task.is_none() && out.frames.capacity() == 0);
        assert_eq!(waits(&line), 0);
    }

    #[tokio::test]
    async fn a_socket_which_broke_takes_nothing_more_and_its_task_is_told() {
        let (line, outbox, client, woken) = line(None).await;
        // The client is gone, and its machine says so (a reset) : what is written to it fails after a moment.
        socket2::SockRef::from(&client).set_linger(Some(Duration::ZERO)).expect("set");
        drop(client);
        let long = Bytes::from(vec![b'x'; 64 * 1024]);
        let started = std::time::Instant::now();
        while !line.out.lock().broken {
            outbox.shared(&long);
            tokio::time::sleep(Duration::from_millis(5)).await;
            assert!(started.elapsed() < Duration::from_secs(10), "the socket never broke");
        }
        assert!(woken.times() >= 1);
        assert_eq!(waits(&line), 0);
        assert!(!line.send(Frame::Text("for nobody".to_owned())));
        outbox.text("for nobody".to_owned());
        assert_eq!((waits(&line), line.out.lock().frames.len()), (0, 0));
    }

    #[tokio::test]
    async fn what_comes_of_a_socket_is_read_where_it_is_handled_and_no_room_is_kept_for_it() {
        let (held, mut client) = pair().await;
        let mut read = Read { bytes: BytesMut::new(), long: false, in_parts: false };
        let room = READ_OF_A_LONG_MESSAGE;
        // A short message : it is kept as long as it is.
        client.write_all(b"a short message").await.expect("sent");
        // A socket may say it is readable before the bytes are there.
        let length = loop {
            held.readable().await.expect("readable");
            match read.some(&held, room) {
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                answer => break answer.expect("read"),
            }
        };
        assert_eq!(length, 15);
        assert_eq!((&read.bytes[..], read.long), (&b"a short message"[..], false));
        assert!(read.bytes.capacity() < 128, "{} bytes of room for 15", read.bytes.capacity());
        // Once it is handled and nothing more comes, nothing is kept.
        read.bytes.clear();
        assert_eq!(read.some(&held, room).expect_err("nothing came").kind(), io::ErrorKind::WouldBlock);
        read.nothing_more();
        assert_eq!((read.bytes.capacity(), read.long), (0, false));

        // A long message : once more came than is read at a time, the rest is read into room of its own.
        let long: Vec<u8> = (0..300_000_u32).map(|at| (at % 251) as u8).collect();
        let sending = {
            let long = long.clone();
            tokio::spawn(async move {
                client.write_all(&long).await.expect("sent");
                client
            })
        };
        let mut reads = 0;
        while read.bytes.len() < long.len() {
            held.readable().await.expect("readable");
            match read.some(&held, room) {
                Ok(0) => panic!("closed"),
                Ok(_) => reads += 1,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(error) => panic!("{error}"),
            }
        }
        assert_eq!(&read.bytes[..], &long[..]);
        assert!(reads < 300_000 / READ_AT_A_TIME, "{reads} reads : the room of a long message was not used");
        drop(sending.await.expect("sent"));
        // The end of the connection reads as nothing.
        read.bytes.clear();
        read.nothing_more();
        let end = loop {
            held.readable().await.expect("readable");
            match read.some(&held, room) {
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                end => break end,
            }
        };
        assert_eq!(end.expect("read"), 0);
    }

    #[test]
    fn a_binary_message_is_read_as_its_text() {
        assert_eq!(text_of(Bytes::from_static(b"{\"type\":\"REGISTER\"}")), r#"{"type":"REGISTER"}"#);
        assert_eq!(text_of(Bytes::new()), "");
        assert_eq!(text_of(Bytes::from_static(&[b'a', 0xff, b'b'])), "a\u{fffd}b");
        // A message which is UTF-8 keeps its bytes when nothing else holds them.
        let owned = Bytes::from(b"files".to_vec());
        let address = owned.as_ptr();
        let read = text_of(owned);
        assert_eq!((read.as_str(), read.as_ptr()), ("files", address));
    }

    #[test]
    fn the_task_of_a_client_which_waits_is_small() {
        // What the task of a socket keeps for as long as its client is connected : were it to grow, every client of
        // a server which holds a million of them would. With what the runtime keeps of a task it is one piece of
        // 256 bytes (it was two tasks, a queue, a buffer for each direction and three timers : some six kilobytes).
        let serving = std::mem::size_of::<Serving>();
        assert!(serving <= 136, "{serving} bytes for a socket which is served");
        assert!(std::mem::size_of::<Line>() <= 136, "{} bytes for the line of a socket", std::mem::size_of::<Line>());
        assert!(std::mem::size_of::<Queued>() <= 64);
        assert!(std::mem::size_of::<Slot>() <= 16);
    }
}
