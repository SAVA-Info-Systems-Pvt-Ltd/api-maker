//! The clients of the web socket port (`WebSocketUtils`, `WebSocketErrorUtils`, the connections of
//! `LocalClientWebSocketUtils` and `BrowserClientWebSocketUtils` of the Node.js backend).
//!
//! A client connects with its tokens in the query string, and is told `CONNECTED`, or why not and closed. It then
//! registers for the events of its account (`REGISTER`) : an API of a table, a custom API, a system API, an
//! event of WebSocket Events, or the changes the local client and the tabs of the admin panel
//! sync. Each registration it may make is kept in Redis for three hours and kept alive while it is connected
//! ([`super::keys`], [`super::registry`]), and listened to on its own channel ([`super::hub`]). A process which
//! stops takes them out ; what one which was killed left is taken out by the others ([`super::watch`]).
//!
//! # Who may do what
//!
//! A client is one of three kinds ([`Kind`]), by the token it connected with, and what it may ask follows from its
//! kind and from nothing it says afterwards :
//!
//! - an API user (`x-am-authorization`, with the tokens of the authentication providers of the account it has) :
//!   the events of the APIs and of WebSocket Events which the groups of the API user open to it, when it connected
//!   with a token of a provider of the event, and when the code of the event lets it ;
//! - a local client of an account (`authTokenInfo` is `ws-local-client-sync`) : the files of the account, which it
//!   reads, writes and deletes, and its test cases. It comes inside the encrypted channel ([`Peer::session`]) and
//!   proves that it knows the sync token of the account without sending it (`syncProof`, bound to its session) ;
//!   the server proves it in its turn (`syncProof` of `CONNECTED`). A `localClient.js` of before sends the sync token
//!   itself (`authorization`), in the clear. An account has as many local clients as developers sync it, up to
//!   [`MOST_LOCAL_CLIENTS`] ; too many wrong sync tokens from one address are refused for a while ;
//! - a tab of the admin panel (`authorization` is the token of a person, `authTokenInfo` is
//!   `ws-browser-client-sync`) : what the panel of its own account is told. The person is of the account the tab
//!   names (`user-path`), or the root user.
//!
//! The Node.js backend let every client ask everything once it was connected : any API user could send the
//! messages of the local client (and so read and write every file of the account), register for what the local
//! client and the tabs are told, and register for an event of WebSocket Events its groups do not name ; a person
//! of the panel could name the account of somebody else.
//!
//! What a client proved when it connected is looked at again when it changes ([`check_again`]) : an API user which
//! was deactivated or whose password changed, an account which was deactivated, a sync token which was made anew, a
//! person who left are closed, and the registrations the groups of an API user do not open any more are taken
//! back. The secret the tokens of API users are signed with is a part of it (`passJWTOfAPIUsers`, a setting of the
//! root user) : when it changes, a token of the secret before lets nobody in any more, and the clients which
//! proved who they are with one are closed, told that it changed.
//!
//! A token proves who a client is until it runs out, and no longer : the client is closed at the moment the first
//! of its tokens does ([`run_out`]), told that it did, and comes back with a new one. The sync token of a local
//! client has no end. The Node.js backend looks at a token when its client connects, and lets the client stay for
//! as long as its socket holds.
//!
//! The socket itself is served by the server ([`Outbox`] is what is sent to it).

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use bson::{Bson, Document, doc, oid::ObjectId};
use subtle::ConstantTimeEq as _;

use am_value::js::value::{is_empty, is_truthy, to_text};

use super::hub::Listener;
use super::keys::{self, CLIENTS, CONDITIONS, Event};
use super::registry::{self, Entry};
use crate::app::{App, collection};
use crate::consts::header;
use crate::error::{Outcome, Thrown};
use crate::instance::{access, providers};
use crate::request::Common;
use crate::sites::generic;
use crate::sites::models::Model;
use crate::sites::reach::Asker;

/// The code and the reason a client which may not connect is closed with (`EWSCloseCode`, `EWSCloseReason`).
pub const CLOSE_CODE: u16 = 1000;
#[allow(missing_docs, reason = "see CLOSE_CODE")]
pub const CLOSE_REASON: &str = "Invalid client";
/// The code and the reason the clients are closed with when the server stops (RFC 6455 : an endpoint which goes
/// away). The Node.js backend ended without a word.
pub const GOING_AWAY_CODE: u16 = 1001;
#[allow(missing_docs, reason = "see GOING_AWAY_CODE")]
pub const GOING_AWAY_REASON: &str = "Server is going away";
/// The most bytes a client may leave unread : past them, what it is told is skipped (`maxBackpressure`).
pub const MOST_WAITING: usize = 64 * 1024 * 1024;
/// The longest message the local client of an account may send : the files of the account (`maxPayloadLength`).
pub const MOST_RECEIVED: usize = 1024 * 1024 * 1024;
/// The longest message any other client may send : it registers for events, and takes registrations back.
pub const MOST_RECEIVED_OF_EVENTS: usize = 16 * 1024 * 1024;
/// The longest message read of a client which was refused, while it answers its close.
pub const MOST_RECEIVED_REFUSED: usize = 64 * 1024;
/// How many messages of one client are handled at the same time : the next ones wait in its socket.
const AT_THE_SAME_TIME: usize = 32;
/// How many messages of the clients of one account are handled at the same time, and of all the clients of the
/// process : the others wait for their turn, each in its socket and with nothing but its message.
///
/// The clients of a server which was restarted all come back and register within the same seconds. Handled all at
/// once, their messages held as much memory again as the clients themselves (a message which is handled is a task,
/// what it read and what it answers), and none of them was answered before all of them were looked at : a server
/// full of clients went into its swap, and Redis was given up on. An account has its own turns, so that the code
/// of its events, when it is slow, keeps the clients of that account waiting and no others.
const OF_AN_ACCOUNT_AT_THE_SAME_TIME: usize = 256;
#[allow(missing_docs, reason = "see OF_AN_ACCOUNT_AT_THE_SAME_TIME")]
const OF_ALL_AT_THE_SAME_TIME: usize = 4096;
/// How often registrations Redis did not forget are asked of it again, and how long after.
const FORGOTTEN_AGAIN: usize = 3;
/// How often registrations Redis did not keep are given to it again, as long after.
const KEPT_AGAIN: usize = 3;
#[allow(missing_docs, reason = "see FORGOTTEN_AGAIN")]
const FORGOTTEN_AGAIN_AFTER: Duration = Duration::from_secs(2);
/// How long after a change of who the clients are they are looked at again : the changes of one save are one look,
/// and an import which saves for minutes is a look a second, not one for every row.
const QUIET: Duration = Duration::from_secs(1);
/// How many clients are looked at again before the others of the process get their turn.
const LOOKED_AT_A_TIME: usize = 256;
/// The longest wait for the next token to run out. A token ends by the clock of the day, which can be set, and a
/// wait is counted on the clock of the process, which can not : the clock of the day is read again this often.
const LONGEST_WAIT: Duration = Duration::from_secs(30);
/// What a client is told which sends the messages of the local client without being one.
pub const ONLY_LOCAL_CLIENT: &str =
    "Only the local client of an account sends this message : connect with the sync token of the account.";
/// What a client is told which registers for what the local client is told without being one.
pub const SYNC_OF_LOCAL_CLIENT: &str =
    "Only the local client of an account registers for this event : connect with the sync token of the account.";
/// What a client is told which registers for what the tabs of the admin panel are told without being one.
pub const SYNC_OF_BROWSER: &str = "Only the admin panel registers for this event.";
/// What a local client is told which registers once more.
pub const LOCAL_CLIENT_TWICE: &str = "This local client is registered already.";
/// How many local clients of an account may be connected at a time : one for each developer who syncs it, and a
/// bound for who would open sockets with its sync token.
pub const MOST_LOCAL_CLIENTS: usize = 50;
/// What a local client binds the proof of its sync token to : the value of its session for this label
/// (`am_crypto::channel::SessionKey::exported`).
pub const LOCAL_CLIENT_EXPORT: &[u8] = b"am-lc1 exporter";
/// What a local client proves that it knows the sync token with, and what the server proves it with in its turn :
/// `HMAC-SHA256(sync token, label | value of the session)`.
const CLIENT_PROOF: &[u8] = b"am-lc1 client ";
const SERVER_PROOF: &[u8] = b"am-lc1 server ";
/// The query parameter of the proof of a local client, and the field of `CONNECTED` which holds the one of the server.
const SYNC_PROOF: &str = "syncProof";
/// The wrong sync tokens one address may give in a window of a quarter of an hour : past them, its local clients
/// are refused until the window ends, whatever they give. A sync token is long and made by chance : who tries them
/// one by one would never find one, and fills the logs meanwhile.
const WRONG_SYNC_TOKENS: crate::throttle::Limit =
    crate::throttle::Limit { name: "local-client-throttle:address", most: 20, window_seconds: 900 };
/// What a local client is told whose address gave too many wrong sync tokens.
pub const TOO_MANY_WRONG_TOKENS: &str = "Too many wrong sync tokens came from this address : try again in 15 minutes.";
/// What a person of the panel is told who connects for another account.
pub const OTHER_ACCOUNT: &str = "The account of 'user-path' is not the one of this token : a person of the admin panel connects for its own account only.";

/// How long the keys of a registration live : they are kept alive every three hours (`wsKeyExpireTimeInMinutes`).
const KEEP_SECONDS: u64 = 182 * 60;
/// When the keys of the registrations of this process are kept alive (`setWSKeysExpireTime`).
const KEEP_ALIVE: &str = "0 0 */3 * * *";
/// `authTokenInfo` of the local client and of the tabs of the admin panel.
const LOCAL_CLIENT_SYNC: &str = "ws-local-client-sync";
const BROWSER_CLIENT_SYNC: &str = "ws-browser-client-sync";
/// The query parameter which names the account of the local client and of the tabs.
const USER_PATH: &str = "user-path";
/// The channel the processes tell each other what they changed of the shapes of the conditions on.
const SHAPES_CHANNEL: &str = "NODE_CACHE_EVENTS_WS";
/// How long `canUserConnectViaWSCode` may run (`DEFAULT_UNDICI_TIMEOUT`).
const CODE_TIMEOUT_MS: u64 = 300_000;
/// The kinds of registrations which are events of APIs or of WebSocket Events.
const OF_APIS: [&str; 4] = ["INSTANCES", "CUSTOM_APIS", "SYSTEM_APIS", "CUSTOM_WS_EVENTS"];
/// The APIs no client registers for.
const STREAMS: [&str; 4] =
    ["GEN_GET_ALL_STREAM", "SCHEMA_GET_ALL_STREAM", "GEN_POST_QUERY_STREAM", "SCHEMA_POST_QUERY_STREAM"];

/// What is sent to a socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    /// A message, as a text frame.
    Text(String),
    /// A message which goes to many clients, as a text frame : one copy of its text is shared by all of them. The
    /// bytes are UTF-8 ([`Outbox::shared`] is given a `String`).
    Shared(bytes::Bytes),
    /// The end of the connection of a client which may not be connected : [`CLOSE_CODE`], [`CLOSE_REASON`].
    Close,
    /// The end of the connection because the server stops : [`GOING_AWAY_CODE`], [`GOING_AWAY_REASON`]. The client
    /// is welcome again, here once the server is back or on another server.
    GoingAway,
}

/// The socket of a client, as what the client is sent reaches it. The server which holds the socket writes it
/// ([`Wire::send`] is called by whoever tells the client something, on its own task) : a frame goes out at once when
/// the socket takes it, with no task woken and no copy of it kept, and waits in its order when the socket is full.
pub trait Wire: Send + Sync + std::fmt::Debug {
    /// Takes a frame, and writes it to the socket now when the socket takes it : who calls pays for the write, and
    /// is as fast as the socket. `false` when the socket is gone, or closed : the frame is not sent.
    fn send(&self, frame: Frame) -> bool;
    /// Takes a frame for the task of the socket to write : who calls goes on at once. For who tells many clients
    /// from one place (what the other servers publish is read by one task), so that their sockets are written by
    /// as many tasks as there are. `false` when the socket is gone, or closed.
    fn hand(&self, frame: Frame) -> bool;
    /// How many bytes of what the client was told are not written to its socket yet : added to when a message is
    /// taken ([`Outbox`]), and taken from by who writes it ([`Outbox::written`]).
    fn waiting(&self) -> &AtomicUsize;
}

/// What a socket is sent, in order, with how many bytes of it were not written yet.
#[derive(Debug, Clone)]
pub struct Outbox {
    wire: Arc<dyn Wire>,
}

impl Outbox {
    /// The outbox of a socket.
    #[must_use]
    pub fn of(wire: Arc<dyn Wire>) -> Self {
        Self { wire }
    }

    /// An outbox no socket is written from : what it is given waits, in order, until it is taken from the other
    /// end. For who looks at what a client is told (the tests), and for a socket which is not served yet.
    #[must_use]
    pub fn new() -> (Self, Frames) {
        let held = Arc::new(Held::default());
        (Self { wire: Arc::clone(&held) as Arc<dyn Wire> }, Frames { held })
    }

    /// Says that a message of `length` bytes was written to the socket.
    pub fn written(&self, length: usize) {
        written(self.wire.waiting(), length);
    }

    /// Sends a message, unless the client left too much unread.
    pub fn text(&self, text: String) {
        let _ = self.frame(text.len(), Frame::Text(text), true);
    }

    /// Sends a message which other clients are sent too, unless the client left too much unread.
    pub fn shared(&self, text: &bytes::Bytes) {
        let _ = self.frame(text.len(), Frame::Shared(text.clone()), true);
    }

    /// The same, handed to the task of the socket ([`Wire::hand`]).
    pub fn shared_later(&self, text: &bytes::Bytes) {
        let _ = self.frame(text.len(), Frame::Shared(text.clone()), false);
    }

    /// Gives the socket a frame, written `now` ([`Wire::send`]) or handed to the task of the socket ([`Wire::hand`]),
    /// unless the client left too much unread : what became of it.
    fn frame(&self, length: usize, frame: Frame, now: bool) -> Offered {
        let waiting = self.wire.waiting();
        if waiting.load(Ordering::Relaxed) > MOST_WAITING {
            return Offered::Skipped;
        }
        waiting.fetch_add(length, Ordering::Relaxed);
        let taken = if now { self.wire.send(frame) } else { self.wire.hand(frame) };
        if taken {
            Offered::Taken
        } else {
            written(waiting, length);
            Offered::Gone
        }
    }

    fn close(&self) {
        let _ = self.wire.send(Frame::Close);
    }

    fn going_away(&self) {
        let _ = self.wire.send(Frame::GoingAway);
    }
}

/// What became of a frame given to a socket ([`Outbox::frame`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Offered {
    /// The socket took it : it is written, or waits in its order.
    Taken,
    /// The client left too much unread ([`MOST_WAITING`]) : it is not sent.
    Skipped,
    /// The socket is gone, or closed.
    Gone,
}

/// Takes `length` bytes off what waits to be written : never below nothing.
pub fn written(waiting: &AtomicUsize, length: usize) {
    let mut current = waiting.load(Ordering::Relaxed);
    while let Err(actual) =
        waiting.compare_exchange_weak(current, current.saturating_sub(length), Ordering::Relaxed, Ordering::Relaxed)
    {
        current = actual;
    }
}

/// The frames of an outbox no socket is written from ([`Outbox::new`]), kept in memory.
#[derive(Debug, Default)]
struct Held {
    frames: parking_lot::Mutex<std::collections::VecDeque<Frame>>,
    waiting: AtomicUsize,
    /// The other end went : nothing more is taken.
    gone: AtomicBool,
    /// Told when a frame came, or the other end went.
    came: tokio::sync::Notify,
}

impl Wire for Held {
    fn send(&self, frame: Frame) -> bool {
        if self.gone.load(Ordering::Relaxed) {
            return false;
        }
        self.frames.lock().push_back(frame);
        self.came.notify_one();
        true
    }

    fn hand(&self, frame: Frame) -> bool {
        self.send(frame)
    }

    fn waiting(&self) -> &AtomicUsize {
        &self.waiting
    }
}

/// The end of an outbox no socket is written from ([`Outbox::new`]) : what the outbox was given, in order.
#[derive(Debug)]
pub struct Frames {
    held: Arc<Held>,
}

impl Frames {
    /// The next frame, when one waits.
    pub fn try_recv(&mut self) -> Option<Frame> {
        self.held.frames.lock().pop_front()
    }

    /// The next frame : waits for it. `None` once every outbox of it is gone, and nothing waits.
    pub async fn recv(&mut self) -> Option<Frame> {
        loop {
            let came = self.held.came.notified();
            if let Some(frame) = self.held.frames.lock().pop_front() {
                return Some(frame);
            }
            // Only this end is left : nobody sends any more.
            if Arc::strong_count(&self.held) == 1 {
                return None;
            }
            // A frame which came since the look above woke this already (`notify_one` keeps one wake-up) ; an
            // outbox which went without one is found at the next look.
            let _ = tokio::time::timeout(Duration::from_millis(50), came).await;
        }
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        self.held.gone.store(true, Ordering::Relaxed);
    }
}

/// Where a client comes from, as the server of the sockets saw it.
#[derive(Debug, Clone, Default)]
pub struct Peer {
    /// The address of the other end of its connection.
    pub remote: String,
    /// `x-forwarded-for` of its request : who a proxy in front of the server says the client is.
    pub forwarded: Option<String>,
    /// It came inside the encrypted channel : the value of its session for [`LOCAL_CLIENT_EXPORT`], which the proof
    /// of a local client is bound to.
    pub session: Option<[u8; 32]>,
}

impl Peer {
    /// The address the client came from : the one a proxy of this machine or of its private network says, else the
    /// other end of the connection ([`crate::throttle::address_from`]).
    fn address(&self) -> String {
        crate::throttle::address_from(&self.remote, self.forwarded.as_deref())
    }
}

/// What a local client proved, which the others have no use for : where it came from, and how.
#[derive(Debug, Clone, Default)]
struct LocalOf {
    /// The address it came from.
    address: Box<str>,
    /// It came inside the encrypted channel, and proved the sync token without sending it.
    encrypted: bool,
    /// What the server proves the sync token with, in its turn (`syncProof` of `CONNECTED`).
    proof: Option<Box<str>>,
}

/// How a client proved who it is : what it may ask follows from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    /// An API user, by its token (`x-am-authorization`) : the events of the APIs and of WebSocket Events which its
    /// groups open to it.
    #[default]
    ApiUser,
    /// A local client of an account, by the sync token of the account : the files of the account.
    LocalClient,
    /// A tab of the admin panel, by the token of a person of the account : what the panel is told.
    Browser,
}

/// Who a client proved to be (`validatedTokens`). What every client of an API user holds the same of (the API
/// user, what its token says, its account) is shared with the others ; the rest is kept as small as it is, for a
/// server which holds a million clients holds a million of these.
#[derive(Debug, Default, Clone)]
struct Validated {
    /// How it proved it.
    kind: Kind,
    /// Whether that API user names groups at all : the code of the events is then shown them (`groupsDB`).
    names_groups: bool,
    /// The API user of its token.
    api_user: Option<Arc<Document>>,
    /// What the token of that API user says.
    claims: Option<Arc<Document>>,
    /// The account.
    am_user: Option<Arc<Document>>,
    /// The authentication providers whose tokens it gave and which were valid.
    provider_names: Box<[Box<str>]>,
    /// The sync token a local client proved it knows.
    sync_token: Option<Box<str>>,
    /// Where a local client came from, and how.
    local: Option<Box<LocalOf>>,
    /// What the token of the person of a tab of the admin panel says.
    person: Option<Box<Document>>,
    /// When the first of its tokens runs out : the client is closed then. `None` when none of them has an end.
    ends: Option<End>,
}

/// The end of a token a client proved who it is with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct End {
    /// The moment, in milliseconds since 1970.
    at: i64,
    /// The query parameter the token came in.
    token: &'static str,
}

/// What a client registers for (`eventType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum What {
    /// An API of a table.
    Instances,
    /// A custom API.
    CustomApis,
    /// A system API.
    SystemApis,
    /// An event of WebSocket Events.
    CustomWsEvents,
    /// What the local client of an account is told.
    LocalClientSync,
    /// What the tabs of the admin panel of an account are told.
    BrowserClientSync,
    /// Anything else : it has no key, and nothing is ever published for it.
    Other,
}

impl What {
    fn of(kind: &str) -> Self {
        match kind {
            "INSTANCES" => Self::Instances,
            "CUSTOM_APIS" => Self::CustomApis,
            "SYSTEM_APIS" => Self::SystemApis,
            "CUSTOM_WS_EVENTS" => Self::CustomWsEvents,
            "LOCAL_CLIENT_SYNC_EVENTS" => Self::LocalClientSync,
            "BROWSER_CLIENT_SYNC_EVENTS" => Self::BrowserClientSync,
            _ => Self::Other,
        }
    }

    /// Whether it is an event of an API or of WebSocket Events : its deliveries are logged.
    pub(crate) fn is_of_apis(self) -> bool {
        matches!(self, Self::Instances | Self::CustomApis | Self::SystemApis | Self::CustomWsEvents)
    }
}

/// A registration of a client : what a client which waits holds for each event it waits for, kept small. Its id is
/// twelve bytes and no text ; its key is the one the channels of the process listen by, shared with them ; what many
/// registrations hold the same of (what opens the event to the groups, a condition without values, its shape) is
/// one text for all of them ([`Texts`]).
#[derive(Debug, Clone)]
struct Registered {
    /// Its id (`eventId`), as the client was told it : twenty four hexadecimal digits.
    event_id: ObjectId,
    what: What,
    /// What the groups of the API user open it by, when they have to (`Custom APIs:getOrders`).
    access: Option<Arc<str>>,
    /// The event of WebSocket Events it registered for : its deliveries are logged under it.
    ws_event: Option<ObjectId>,
    /// The registration as Redis keeps it, when it has a key.
    kept: Option<Kept>,
}

/// What Redis keeps of a registration ([`Entry`]), as the process keeps it.
#[derive(Debug, Clone)]
struct Kept {
    /// Its key : the channel its client is told on.
    key: Arc<str>,
    /// What is kept under its key.
    value: Arc<str>,
    /// How long the name it is listed under is, in the set of its condition : the end of its key, behind the key of
    /// the set. Nothing for a registration which is listed nowhere.
    member: u8,
    /// The key of the shape of its condition, and the shape.
    shape: Option<(Arc<str>, Arc<str>)>,
}

impl Kept {
    /// What is kept of an entry. A value many clients register the same of (a condition without values) is one
    /// text for all of them ; the shape of a condition always is.
    fn of(texts: &Texts, entry: Entry, shared: bool) -> Self {
        let Entry { key, value, listed, shape } = entry;
        // The name in the set is the end of the key, and the set is named by what is before it.
        let member = listed
            .filter(|(list, member)| {
                key.strip_suffix(member.as_str())
                    .and_then(|prefix| prefix.strip_suffix(':'))
                    .is_some_and(|prefix| registry::list_of(prefix) == *list)
            })
            .and_then(|(_, member)| u8::try_from(member.len()).ok())
            .unwrap_or_default();
        Self {
            key: Arc::from(key),
            value: if shared { texts.of(&value) } else { Arc::from(value) },
            member,
            shape: shape.map(|(key, shape)| (texts.of(&key), texts.of(&shape))),
        }
    }

    /// The entry of Redis : what [`registry`] keeps, keeps alive and forgets.
    fn entry(&self) -> Entry {
        let member = usize::from(self.member);
        let listed = (member > 0).then(|| self.key.len().checked_sub(member + 1)).flatten().and_then(|prefix| {
            Some((registry::list_of(self.key.get(..prefix)?), self.key.get(prefix + 1..)?.to_owned()))
        });
        Entry {
            key: self.key.to_string(),
            value: self.value.to_string(),
            listed,
            shape: self.shape.as_ref().map(|(key, shape)| (key.to_string(), shape.to_string())),
        }
    }
}

impl Registered {
    /// The registration as Redis keeps it, when it has a key.
    fn entry(&self) -> Option<Entry> {
        self.kept.as_ref().map(Kept::entry)
    }
}

/// Texts many registrations hold the same of : one copy for all of them, for as long as one of them holds it.
#[derive(Debug, Default)]
struct Texts {
    kept: parking_lot::Mutex<(crate::FastSet<Arc<str>>, usize)>,
}

impl Texts {
    /// The one copy of a text.
    fn of(&self, text: &str) -> Arc<str> {
        let mut kept = self.kept.lock();
        if let Some(known) = kept.0.get(text) {
            return Arc::clone(known);
        }
        // The texts nobody holds any more are forgotten once there are twice as many as were left the last time :
        // a look at all of them now and then, not for every registration.
        if kept.0.len() >= (kept.1 * 2).max(64) {
            kept.0.retain(|text| Arc::strong_count(text) > 1);
            kept.1 = kept.0.len();
        }
        let text: Arc<str> = Arc::from(text);
        kept.0.insert(Arc::clone(&text));
        text
    }
}

/// What the tokens of the authentication providers of a client said, kept the way a database keeps a document
/// (BSON) : a fifth of what it takes as a document which is read, and it is read only when code of an event asks
/// who the client is.
#[derive(Debug)]
enum Auth {
    Packed(Box<[u8]>),
    /// A document which can not be written that way (a name with a zero byte in it) is kept as it is.
    Whole(Box<Document>),
}

impl Auth {
    fn of(auth: Document) -> Option<Self> {
        if auth.is_empty() {
            return None;
        }
        Some(match auth.to_vec() {
            Ok(packed) => Self::Packed(packed.into_boxed_slice()),
            Err(_) => Self::Whole(Box::new(auth)),
        })
    }

    fn document(&self) -> Document {
        match self {
            Self::Packed(packed) => Document::from_reader(&packed[..]).unwrap_or_default(),
            Self::Whole(auth) => (**auth).clone(),
        }
    }
}

/// A connected client. A server holds as many of these as it has clients, for as long as they wait : it is kept
/// small. What the clients of an API user hold the same of is shared, the query a client came with is kept as the
/// text it came as, and what its tokens said the way a database keeps a document.
#[derive(Debug)]
pub struct Client {
    id: u64,
    /// Its id among the clients of every server (`wsClientId`), as twenty four hexadecimal digits : it names the
    /// process which holds the client ([`Clients::tag`]).
    guid: ObjectId,
    /// The query of the address it connected with, as it came : its tokens are in it.
    query: Box<str>,
    outbox: Outbox,
    open: AtomicBool,
    /// Whether it gave the token of a user of a table (`authAMDB`).
    of_table: bool,
    validated: Validated,
    /// The groups of its API user, as they are now : the ones every client of that API user has.
    groups: parking_lot::RwLock<Arc<[Arc<Document>]>>,
    /// What the tokens of the authentication providers said : what the code of its events is given as `g.req.auth`,
    /// after its API user ([`Client::auth`]).
    auth: Option<Auth>,
    events: parking_lot::Mutex<Vec<Registered>>,
    /// The runs of the test cases it started.
    runs: parking_lot::Mutex<Vec<String>>,
    /// The messages of it which are being handled : [`AT_THE_SAME_TIME`] at the most.
    busy: tokio::sync::Semaphore,
    /// The turns of the messages of its account ([`Handling`]) : the same for every client of the account.
    turns: Arc<tokio::sync::Semaphore>,
}

/// A message of a client which is being handled : one of the [`AT_THE_SAME_TIME`] it may have, given back when it
/// is handled.
#[derive(Debug)]
struct Busy(Arc<Client>);

impl Busy {
    /// A turn of the client, when it has one free now.
    fn now(client: &Arc<Client>) -> Option<Self> {
        client.busy.try_acquire().ok()?.forget();
        Some(Self(Arc::clone(client)))
    }

    /// A turn of the client, waited for.
    async fn wait(client: &Arc<Client>) -> Option<Self> {
        client.busy.acquire().await.ok()?.forget();
        Some(Self(Arc::clone(client)))
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        self.0.busy.add_permits(1);
    }
}

impl Client {
    /// How the client proved who it is.
    #[must_use]
    pub fn kind(&self) -> Kind {
        self.validated.kind
    }

    /// The longest message the client may send : the local client sends the files of its account, the others
    /// register for events.
    #[must_use]
    pub fn most_received(&self) -> usize {
        match self.validated.kind {
            Kind::LocalClient => MOST_RECEIVED,
            Kind::ApiUser | Kind::Browser => MOST_RECEIVED_OF_EVENTS,
        }
    }

    /// Whether the client is connected : `false` once it went, or was closed.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::Relaxed)
    }

    /// How many registrations the client has.
    #[must_use]
    pub fn registrations(&self) -> usize {
        self.events.lock().len()
    }

    /// Its id among the clients of every server (`wsClientId`).
    pub(crate) fn guid(&self) -> String {
        self.guid.to_hex()
    }

    /// The address a local client came from.
    pub(crate) fn address(&self) -> Option<String> {
        self.validated.local.as_ref().map(|local| local.address.to_string())
    }

    /// Whether a local client came inside the encrypted channel and proved its sync token without sending it.
    pub(crate) fn encrypted(&self) -> bool {
        self.validated.local.as_ref().is_some_and(|local| local.encrypted)
    }

    /// What a local client said of itself when it registered, with what the server knows of it
    /// ([`super::local_client::presence_of`]).
    pub(crate) fn presence(&self) -> Option<Document> {
        let events = self.events.lock();
        let kept = events.iter().find(|event| event.what == What::LocalClientSync)?.kept.as_ref()?;
        match am_value::json::parse(&kept.value) {
            Ok(Bson::Document(kept)) => kept.get_document("localClient").ok().cloned(),
            _ => None,
        }
    }

    /// The query of the address it connected with, read as `qs` reads it.
    fn query(&self) -> Document {
        super::qs::parse(&self.query)
    }

    /// The account of a registration of the client and the event of WebSocket Events it is for, when its deliveries
    /// are logged under one.
    pub(crate) fn delivery_of(&self, event_id: ObjectId) -> Option<(ObjectId, ObjectId)> {
        let ws_event = self.events.lock().iter().find(|event| event.event_id == event_id)?.ws_event?;
        Some((self.account()?.get_object_id("_id").ok()?, ws_event))
    }

    /// Sends a message, while the client is connected.
    pub(crate) fn send(&self, text: String) {
        if self.open.load(Ordering::Relaxed) {
            // A socket which left too much unread, or is gone, takes nothing : nobody waits for it.
            let _: Offered = self.outbox.frame(text.len(), Frame::Text(text), true);
        }
    }

    /// Tells the client an event it waits for, while it is connected : a message which other clients are sent too,
    /// whose text is not copied, written to its socket `now`, or left to the task of its socket ([`Wire::hand`]).
    pub(crate) fn notify(&self, text: &bytes::Bytes, now: bool) {
        if self.open.load(Ordering::Relaxed) {
            let _: Offered = self.outbox.frame(text.len(), Frame::Shared(text.clone()), now);
        }
    }

    /// Sends a message written as JavaScript writes it.
    pub(crate) fn send_document(&self, message: &Document) {
        self.send(keys::js_json(&Bson::Document(message.clone())));
    }

    /// The account of the client.
    fn account(&self) -> Option<&Arc<Document>> {
        self.validated.am_user.as_ref()
    }

    /// The first of the tokens it proved who it is with which `secret` did not sign, by the query parameter it came
    /// in : the token of its API user, and the one of a user of a table when it gave one. They are the tokens made
    /// with the secret of the root user ; a sync token, the token of a person of the panel and the tokens of the
    /// other authentication providers are not.
    fn not_signed_with(&self, app: &App, secret: &str) -> Option<&'static str> {
        if self.validated.kind != Kind::ApiUser {
            return None;
        }
        let of_table = self.of_table.then_some(header::AUTHORIZATION_AM_USER);
        let query = self.query();
        [Some(header::AUTHORIZATION_AM), of_table]
            .into_iter()
            .flatten()
            .find(|name| !access::is_signed_with(app, token_in(&query, name), secret))
    }

    /// What the code of an event is given as `g.req.auth` : the API user as it is kept, with its groups
    /// (`groupsDB`), then what the tokens of the authentication providers said. It is made when code asks for it :
    /// the API user and its groups are the documents every client of that API user shares, and a client which
    /// waits keeps no copy of them.
    fn auth(&self) -> Document {
        let mut auth = Document::new();
        if let Some(api_user) = &self.validated.api_user {
            let mut shown = (**api_user).clone();
            if self.validated.names_groups {
                shown.insert(
                    "groupsDB",
                    self.groups.read().iter().map(|group| Bson::Document((**group).clone())).collect::<Vec<_>>(),
                );
            }
            auth.insert("authAMUser", shown);
        }
        if let Some(said) = &self.auth {
            auth.extend(said.document());
        }
        auth
    }
}

/// The clients connected to this process (`wsMap`).
#[derive(Debug, Default)]
pub struct Clients {
    list: parking_lot::Mutex<HashMap<u64, Arc<Client>>>,
    next: AtomicU64,
    started: AtomicBool,
    /// Told when what says who the clients are changed : they are looked at again.
    changed: Arc<tokio::sync::Notify>,
    /// Held while the clients are looked at again : one look at a time.
    looking: tokio::sync::Mutex<()>,
    /// When the tokens of the clients run out, the soonest first : the moment (milliseconds since 1970) and the
    /// client. One entry for a client whose tokens have an end, kept in order, so that the next client to close is
    /// found without a look at the others.
    ends: parking_lot::Mutex<BTreeSet<(i64, u64)>>,
    /// Told when a token runs out sooner than every one which was waited for.
    sooner: Arc<tokio::sync::Notify>,
    /// The secret of the tokens of API users the clients were last looked at with : the signatures of their tokens
    /// are looked at again when it is another one, and not on every look.
    secret: parking_lot::Mutex<Option<String>>,
    /// The registrations which go, waiting to be taken out of Redis together, each with who waits for it, when
    /// somebody does ([`forget`], [`leave`]).
    leaving: parking_lot::Mutex<Vec<Left>>,
    /// Whether they are being taken out now : what comes meanwhile goes with the next ones.
    leaving_now: AtomicBool,
    /// Whether the process stops : its channels go with its connection to Redis, nobody takes them back one by one.
    stopping: AtomicBool,
    /// The turns of the messages which are handled.
    handling: Handling,
    /// The texts many registrations hold the same of.
    texts: Texts,
    /// What names this process in the ids of its clients ([`Clients::tag`]).
    tag: std::sync::OnceLock<[u8; 5]>,
    /// Whether the process says that it is alive and looks at the others ([`super::watch::start`]).
    watching: AtomicBool,
    /// Whether registrations Redis did not take wait to be written again : the next look at the processes which
    /// reaches Redis writes them ([`super::watch::look`]).
    unkept: AtomicBool,
}

/// Registrations which go, and who waits until Redis forgot them, when somebody does.
type Left = (Vec<Entry>, Option<tokio::sync::oneshot::Sender<()>>);

/// The turns of the messages of the clients which are handled at the same time : of all the clients of the process,
/// and of the clients of each account ([`OF_AN_ACCOUNT_AT_THE_SAME_TIME`]).
#[derive(Debug)]
struct Handling {
    all: Arc<tokio::sync::Semaphore>,
    /// The turns of each account which has clients, by its id. They live as long as a client holds them.
    accounts: parking_lot::Mutex<Accounts>,
}

#[derive(Debug, Default)]
struct Accounts {
    turns: HashMap<String, std::sync::Weak<tokio::sync::Semaphore>>,
    /// How many accounts were left the last time the ones without a client were forgotten.
    kept: usize,
}

impl Default for Handling {
    fn default() -> Self {
        Self {
            all: Arc::new(tokio::sync::Semaphore::new(OF_ALL_AT_THE_SAME_TIME)),
            accounts: parking_lot::Mutex::default(),
        }
    }
}

impl Handling {
    /// The turns of the account `id` : the ones its connected clients have, or new ones for its first client.
    fn of_account(&self, id: &str) -> Arc<tokio::sync::Semaphore> {
        let mut accounts = self.accounts.lock();
        if let Some(turns) = accounts.turns.get(id).and_then(std::sync::Weak::upgrade) {
            return turns;
        }
        // The accounts whose clients all went are forgotten once there are twice as many as were left the last
        // time : a look at all of them now and then, not for every client which comes.
        if accounts.turns.len() >= (accounts.kept * 2).max(64) {
            accounts.turns.retain(|_, turns| turns.strong_count() > 0);
            accounts.kept = accounts.turns.len();
        }
        let turns = Arc::new(tokio::sync::Semaphore::new(OF_AN_ACCOUNT_AT_THE_SAME_TIME));
        accounts.turns.insert(id.to_owned(), Arc::downgrade(&turns));
        turns
    }

    /// The turns a message of `client` is handled with, when both are free now : the one of its account, and one
    /// of the process.
    fn now(&self, client: &Client) -> Option<Turns> {
        let of_account = Arc::clone(&client.turns).try_acquire_owned().ok()?;
        let of_all = Arc::clone(&self.all).try_acquire_owned().ok()?;
        Some(Turns { _of_account: of_account, _of_all: of_all })
    }

    /// The same turns, waited for : the one of its account first, so that the clients of an account which waits
    /// for its own code hold no turn of the process meanwhile.
    async fn wait(&self, client: &Client) -> Option<Turns> {
        let of_account = Arc::clone(&client.turns).acquire_owned().await.ok()?;
        let of_all = Arc::clone(&self.all).acquire_owned().await.ok()?;
        Some(Turns { _of_account: of_account, _of_all: of_all })
    }
}

/// The turns one message is handled with : given back when it is handled.
#[derive(Debug)]
struct Turns {
    _of_account: tokio::sync::OwnedSemaphorePermit,
    _of_all: tokio::sync::OwnedSemaphorePermit,
}

impl Clients {
    /// How many clients are connected.
    #[must_use]
    pub fn count(&self) -> usize {
        self.list.lock().len()
    }

    /// What names this process in the ids of its clients : five bytes made by chance when the process starts, at
    /// the place the id of a document of MongoDB has the five bytes of its process. Every registration of a client
    /// has the id of its client in its key, so what a process which was killed left in Redis is found by them
    /// ([`super::watch`]).
    pub(crate) fn tag(&self) -> [u8; 5] {
        *self.tag.get_or_init(|| {
            let mut tag = [0_u8; 5];
            // Without chance from the system, the bytes the driver of MongoDB makes for this process.
            if getrandom::fill(&mut tag).is_err() {
                tag.copy_from_slice(&ObjectId::new().bytes()[4..9]);
            }
            tag
        })
    }

    /// The id of the client with the number `id` : the second it connected in, the tag of this process, and its
    /// number, as the id of a document of MongoDB is made.
    fn guid_of(&self, id: u64) -> ObjectId {
        let seconds = u32::try_from(crate::instance::now_millis() / 1000).unwrap_or(u32::MAX).to_be_bytes();
        let [.., high, middle, low] = id.to_be_bytes();
        let tag = self.tag();
        ObjectId::from_bytes([
            seconds[0], seconds[1], seconds[2], seconds[3], tag[0], tag[1], tag[2], tag[3], tag[4], high, middle, low,
        ])
    }

    /// Whether the process stops : it takes out what Redis keeps of its clients itself.
    pub(crate) fn is_stopping(&self) -> bool {
        self.stopping.load(Ordering::Relaxed)
    }

    /// The process is looked at from now on : whether it was already.
    pub(super) fn watched(&self) -> bool {
        self.watching.swap(true, Ordering::SeqCst)
    }

    /// Registrations Redis did not take, which the process holds : they are written again once it answers.
    fn unkept(&self) {
        self.unkept.store(true, Ordering::Release);
    }

    /// Whether registrations Redis did not take wait to be written again. Who is told so writes them.
    pub(super) fn take_unkept(&self) -> bool {
        self.unkept.swap(false, Ordering::AcqRel)
    }

    /// How many of the connected clients have a token which runs out : time closes them.
    #[must_use]
    pub fn ending(&self) -> usize {
        self.ends.lock().len()
    }

    /// Notes when the tokens of a client run out, and wakes who waits for the soonest end when this is it.
    fn ends_at(&self, end: End, id: u64) {
        let soonest = {
            let mut ends = self.ends.lock();
            ends.insert((end.at, id));
            ends.first() == Some(&(end.at, id))
        };
        if soonest {
            self.sooner.notify_one();
        }
    }

    fn all(&self) -> Vec<Arc<Client>> {
        self.list.lock().values().cloned().collect()
    }

    /// The clients connected now : copied while the list is held, looked at after.
    pub(crate) fn connected(&self) -> Vec<Arc<Client>> {
        self.all()
    }

    /// The accounts of the local clients connected to this process : the clients which registered
    /// `LOCAL_CLIENT_SYNC_EVENTS`.
    pub(crate) fn local_client_users(&self) -> Vec<Arc<Document>> {
        self.all()
            .into_iter()
            .filter(|client| client.events.lock().iter().any(|event| event.what == What::LocalClientSync))
            .filter_map(|client| client.account().cloned())
            .collect()
    }
}

/// A client connected with the query of its address : it is told whether it may stay (`onConnection`). `None`
/// for a client which may not, which is closed.
pub async fn open(app: &Arc<App>, query: &str, outbox: Outbox) -> Option<Arc<Client>> {
    open_from(app, query, outbox, Peer::default()).await
}

/// The same for a client which came from `peer`.
pub async fn open_from(app: &Arc<App>, query: &str, outbox: Outbox, peer: Peer) -> Option<Arc<Client>> {
    started(app);
    let query_document = super::qs::parse(query);
    let Some(Check { validated, groups, auth, .. }) = validate(app, &query_document, &outbox, peer).await else {
        outbox.close();
        return None;
    };
    let id = app.ws_clients.next.fetch_add(1, Ordering::Relaxed);
    let account = validated.am_user.as_ref().and_then(|user| user.get("_id")).map(to_text).unwrap_or_default();
    let turns = app.ws_clients.handling.of_account(&account);
    let client = Arc::new(Client {
        id,
        guid: app.ws_clients.guid_of(id),
        query: Box::from(query),
        outbox,
        open: AtomicBool::new(true),
        of_table: auth.contains_key("authAMDB"),
        // The groups are kept where they are read again when they change.
        groups: parking_lot::RwLock::new(groups),
        validated,
        auth: Auth::of(auth),
        events: parking_lot::Mutex::new(Vec::new()),
        runs: parking_lot::Mutex::new(Vec::new()),
        busy: tokio::sync::Semaphore::new(AT_THE_SAME_TIME),
        turns,
    });
    app.ws_clients.list.lock().insert(id, Arc::clone(&client));
    let mut connected = doc! { "connected": true };
    // A local client which proved the sync token is given the proof of the server : it then knows that it talks to
    // the server of the account, and to nobody who stands between.
    if let Some(proof) = client.validated.local.as_ref().and_then(|local| local.proof.as_deref()) {
        connected.insert(SYNC_PROOF, proof);
    }
    client.send_document(&doc! { "type": "CONNECTED", "response": connected });
    // From here on, time closes it : once it was told that it is connected.
    if let Some(end) = client.validated.ends {
        app.ws_clients.ends_at(end, id);
    }
    Some(client)
}

/// A message of a client, handled on its own : the next one does not wait for it (`onMessage`). A client which
/// has too many messages being handled waits here, and its next messages in its socket : it can not make the
/// process work on more than a few of them at a time.
///
/// The messages of all the clients have turns too ([`OF_AN_ACCOUNT_AT_THE_SAME_TIME`]) : a client whose account, or
/// the process, handles as many as it takes waits here as well, with its message and nothing else.
pub async fn received(app: &Arc<App>, client: &Arc<Client>, text: String) {
    let text = match received_now(app, client, text) {
        Ok(()) => return,
        Err(text) => text,
    };
    let Some(turn) = Busy::wait(client).await else { return };
    // Turns which are free are taken at once ; the wait for them is made apart, so that a client which never
    // waits keeps no room for it.
    let turns = match app.ws_clients.handling.now(client) {
        Some(turns) => turns,
        None => match crate::boxed(app.ws_clients.handling.wait(client)).await {
            Some(turns) => turns,
            None => return,
        },
    };
    let (taken, is_taken) = tokio::sync::oneshot::channel();
    let waits = client.kind() == Kind::LocalClient;
    let app = Arc::clone(app);
    let client = Arc::clone(client);
    tokio::spawn(async move {
        handle_in_order(&app, &client, &text, waits.then_some(taken)).await;
        drop((turns, turn));
    });
    // The changes of the folder of a local client count in the order it sent them : its next message is read once this
    // one waits for its batch, or is known to be something else.
    if waits {
        let _ = is_taken.await;
    }
}

/// A message of a client which is handled now, when its turns are free now, as they nearly always are : nothing
/// waits, and who serves the socket goes on reading. The message is given back when it has to wait for a turn
/// ([`received`] waits for it).
///
/// # Errors
///
/// The message, when it is not handled now.
pub fn received_now(app: &Arc<App>, client: &Arc<Client>, text: String) -> Result<(), String> {
    // The messages of a local client are taken one after the other ([`received`]).
    if client.kind() == Kind::LocalClient {
        return Err(text);
    }
    let Some(turn) = Busy::now(client) else { return Err(text) };
    let Some(turns) = app.ws_clients.handling.now(client) else { return Err(text) };
    let app = Arc::clone(app);
    let client = Arc::clone(client);
    tokio::spawn(async move {
        handle(&app, &client, &text).await;
        drop((turns, turn));
    });
    Ok(())
}

/// What the process keeps of a client which went goes at once : the runs of the test cases it started, its account
/// and what it registered are what is left to do. `None` for a client which went already.
fn taken_out(app: &Arc<App>, client: &Arc<Client>) -> Option<(Vec<String>, String, Vec<Registered>)> {
    client.open.store(false, Ordering::Relaxed);
    app.ws_clients.list.lock().remove(&client.id)?;
    if let Some(end) = client.validated.ends {
        app.ws_clients.ends.lock().remove(&(end.at, client.id));
    }
    let runs: Vec<String> = std::mem::take(&mut *client.runs.lock());
    let user = client.account().and_then(|user| user.get("_id")).map(to_text).unwrap_or_default();
    let events: Vec<Registered> = std::mem::take(&mut *client.events.lock());
    Some((runs, user, events))
}

/// The client went : its registrations go too (`disconnectResourceCleanup`). Who calls waits until Redis forgot
/// them.
pub async fn closed(app: &Arc<App>, client: &Arc<Client>) {
    let Some((runs, user, events)) = taken_out(app, client) else { return };
    // A run of the test cases a local client started stops with it.
    for run in runs {
        crate::test_cases::cancel(app, &run, &user).await;
    }
    forget(app, &events).await;
}

/// The same for the socket of a client which went, which does not wait : what the process keeps of the client goes
/// at once, and what Redis keeps of it is taken out behind it ([`leave`]).
///
/// A socket which waited for Redis stayed open meanwhile. When the clients of a server full of them all went in the
/// same second, what they had sent last stayed unread in three hundred thousand sockets, the kernel had no memory
/// left for any connection (`net.ipv4.tcp_mem`), the one to Redis among them, and nothing moved any more : Redis
/// was not told, so no socket closed, so no memory came back.
pub fn left(app: &Arc<App>, client: &Arc<Client>) {
    let Some((runs, user, events)) = taken_out(app, client) else { return };
    if !runs.is_empty() {
        let app = Arc::clone(app);
        tokio::spawn(async move {
            for run in runs {
                crate::test_cases::cancel(&app, &run, &user).await;
            }
        });
    }
    leave(app, events.iter().filter_map(Registered::entry).collect(), None);
}

/// Every client of this process is forgotten : the process stops. Redis is told of all of them together, so that
/// the clients of a process which held many are all forgotten before it is gone.
///
/// Redis first, the clients after : once they are told, their answers and the end of their sockets keep the process
/// and the network of a server full of clients busy for seconds, and what Redis keeps of them waited behind that
/// until the time the process has to stop was over (it then stayed in Redis for hours).
pub async fn close_all(app: &Arc<App>) {
    close_all_within(app, Duration::MAX).await;
}

/// The same, where Redis has `patience` to forget them : the clients are told that the server goes away once it
/// did, or once that time is over. `false` when Redis did not forget them all in time.
pub async fn close_all_within(app: &Arc<App>, patience: Duration) -> bool {
    app.ws_clients.stopping.store(true, Ordering::Relaxed);
    let clients: Vec<Arc<Client>> = std::mem::take(&mut *app.ws_clients.list.lock()).into_values().collect();
    app.ws_clients.ends.lock().clear();
    // A client which is not open any more registers for nothing, and takes back what it was registering.
    for client in &clients {
        client.open.store(false, Ordering::Relaxed);
    }
    let forgotten = tokio::time::timeout(patience, gone(app, &clients)).await.is_ok();
    // What Redis kept of its clients is out : nobody has to look for what this process left. (When it is not, the
    // word that this process is alive runs out, and another server takes out the rest.)
    if forgotten {
        super::watch::left(app).await;
    }
    for client in &clients {
        client.outbox.going_away();
    }
    forgotten
}

/// Clients which were taken out of the list of this process and closed are forgotten : what they registered goes,
/// Redis told of all of it together, and the runs of the test cases they started stop.
async fn gone(app: &Arc<App>, clients: &[Arc<Client>]) {
    let mut events: Vec<Registered> = Vec::new();
    for client in clients {
        events.append(&mut client.events.lock());
    }
    forget(app, &events).await;
    for client in clients {
        let runs: Vec<String> = std::mem::take(&mut *client.runs.lock());
        let user = client.account().and_then(|user| user.get("_id")).map(to_text).unwrap_or_default();
        for run in runs {
            crate::test_cases::cancel(app, &run, &user).await;
        }
    }
}

/// What goes on next to the clients of this process, started with the first of them : the keys of their
/// registrations are kept alive every three hours (`keepAliveWSKeys`), the clients are looked at again when what
/// says who they are changes, and the ones whose token runs out are closed when it does.
fn started(app: &Arc<App>) {
    if app.ws_clients.started.swap(true, Ordering::SeqCst) {
        return;
    }
    crate::jobs::every(app, KEEP_ALIVE, |app| async move { keep_all(&app).await });
    // The others are told that this process holds clients, and what a process which went without a word left in
    // Redis is taken out.
    super::watch::start(app);

    // The settings of the root user hold the secret the tokens of API users are signed with. The sessions of the panel
    // are written as changed only when one ends : its tabs are closed then.
    let who = [Model::Users, Model::ApiUsers, Model::Groups, Model::LocalClientSyncTokens]
        .map(|model| model.spec().collection);
    let who = move |collection: &str| {
        who.contains(&collection)
            || collection == collection::ROOT_USER_SETTINGS
            || collection == collection::USER_SESSIONS
    };
    let changed = Arc::clone(&app.ws_clients.changed);
    app.meta.cache().on_invalidate(move |collection| {
        if collection.is_none_or(who) {
            changed.notify_one();
        }
    });
    let changed = Arc::clone(&app.ws_clients.changed);
    let state = Arc::downgrade(app);
    // Work of the process : were it gone after a panic, a client whose user was deactivated would stay connected.
    crate::background::forever("the look at who the web socket clients are", move || {
        let (changed, state) = (Arc::clone(&changed), state.clone());
        async move {
            loop {
                changed.notified().await;
                tokio::time::sleep(QUIET).await;
                let Some(app) = state.upgrade() else { return };
                check_again(&app).await;
            }
        }
    });

    let sooner = Arc::clone(&app.ws_clients.sooner);
    let state = Arc::downgrade(app);
    // Work of the process : were it gone after a panic, a client whose token ran out would stay connected.
    crate::background::forever("the close of the web socket clients whose token ran out", move || {
        let (sooner, state) = (Arc::clone(&sooner), state.clone());
        async move {
            loop {
                let Some(app) = state.upgrade() else { return };
                let next = run_out(&app).await;
                drop(app);
                // Until the next token runs out, or a client comes whose token runs out before that one.
                let wait = next.map_or(LONGEST_WAIT, |next| next.min(LONGEST_WAIT));
                tokio::select! {
                    () = tokio::time::sleep(wait) => {}
                    () = sooner.notified() => {}
                }
            }
        }
    });
}

/// Every registration of this process is kept three hours more, and written again where Redis lost it
/// (`keepAliveWSKeys`).
pub(crate) async fn keep_all(app: &Arc<App>) {
    let mut entries: Vec<Entry> = Vec::new();
    for client in app.ws_clients.all() {
        entries.extend(client.events.lock().iter().filter_map(Registered::entry));
    }
    if !registry::keep(app, &entries.iter().collect::<Vec<_>>(), KEEP_SECONDS).await {
        app.ws_clients.unkept();
    }
    // The shapes of their conditions live as long, here and in the other processes : each of them once.
    let mut known: crate::FastSet<&str> = crate::FastSet::default();
    let mut told = Vec::new();
    for (key, shape) in entries.iter().filter_map(|entry| entry.shape.as_ref()) {
        if known.insert(key.as_str()) {
            app.ws_shapes.set(key, shape, KEEP_SECONDS as i64);
            told.push((
                SHAPES_CHANNEL.to_owned(),
                shapes_event(app, "UPDATE_TTL_WS", doc! { "key": key, "ttl": KEEP_SECONDS as i64 }),
            ));
        }
    }
    registry::publish(app, &told).await;
}

/// Registrations go : their keys, their places in the lists, and their channels
/// (`setKeyInRedisAndSubscribeOnThatKey` with `remove`). The keys of the shapes stay : other clients may wait
/// with them, and they expire.
///
/// The clients which go at the same moment are taken out of Redis together : ten thousand clients whose network
/// went are a few questions to Redis, not ten thousand which wait behind each other until Redis is given up on
/// (their registrations then stayed, for hours). Each waits until its own are gone.
async fn forget(app: &Arc<App>, events: &[Registered]) {
    let entries: Vec<Entry> = events.iter().filter_map(Registered::entry).collect();
    if entries.is_empty() {
        return;
    }
    let (done, forgotten) = tokio::sync::oneshot::channel();
    leave(app, entries, Some(done));
    // Who took its registrations out went without a word (a panic) : it waits no longer.
    let _ = forgotten.await;
}

/// Hands registrations which go to the work which takes them out of Redis, and starts that work when it does not
/// run : `done` is told once they are gone.
fn leave(app: &Arc<App>, entries: Vec<Entry>, done: Option<tokio::sync::oneshot::Sender<()>>) {
    if entries.is_empty() {
        return;
    }
    app.ws_clients.leaving.lock().push((entries, done));
    // The first to come takes out what all of them left, until nothing is left.
    if app.ws_clients.leaving_now.swap(true, Ordering::AcqRel) {
        return;
    }
    let work = Leaving { app: Arc::clone(app), over: std::cell::Cell::new(false) };
    tokio::spawn(async move {
        let app = Arc::clone(&work.app);
        loop {
            let leaving = std::mem::take(&mut *app.ws_clients.leaving.lock());
            if leaving.is_empty() {
                app.ws_clients.leaving_now.store(false, Ordering::Release);
                // What came between the look and the word that nobody works : it is not left waiting, unless
                // who brought it took the work over.
                if app.ws_clients.leaving.lock().is_empty() || app.ws_clients.leaving_now.swap(true, Ordering::AcqRel) {
                    break;
                }
                continue;
            }
            let entries: Vec<&Entry> = leaving.iter().flat_map(|(entries, _)| entries).collect();
            let mut kept = registry::forget(&app, &entries).await;
            // What Redis did not take (it was busy, or away for a moment) is asked again a few times : it would
            // else stay there for hours. A process which stops has no time for that.
            for _ in 0..FORGOTTEN_AGAIN {
                if kept.is_empty() || app.ws_clients.stopping.load(Ordering::Relaxed) {
                    break;
                }
                tokio::time::sleep(FORGOTTEN_AGAIN_AFTER).await;
                kept = registry::forget(&app, &kept).await;
            }
            let channels: Vec<&str> = entries.iter().map(|entry| entry.key.as_str()).collect();
            // A process which stops leaves its channels with its connection to Redis : Redis takes them back
            // itself, and the time the process has left is for the keys nobody else would take away.
            if app.ws_clients.stopping.load(Ordering::Relaxed) {
                app.ws_hub.leave_all(&channels);
            } else {
                app.ws_hub.forget_all(&channels).await;
                // The local clients which went : the others of their accounts, and the tabs, are told.
                let mut accounts: Vec<&str> =
                    channels.iter().filter_map(|key| super::local_client::account_of_key(key)).collect();
                accounts.sort_unstable();
                accounts.dedup();
                for account in accounts {
                    super::local_client::presence_changed(&app, account);
                }
            }
            for (_, done) in leaving {
                if let Some(done) = done {
                    let _ = done.send(());
                }
            }
        }
        work.over.set(true);
    });
}

/// The work which takes the registrations which go out of Redis ([`forget`]) : were it to end by a panic, the next
/// client which goes starts it again, where it would else wait for ever behind work which is gone.
struct Leaving {
    app: Arc<App>,
    /// Whether it ended by itself : it then said so already.
    over: std::cell::Cell<bool>,
}

impl Drop for Leaving {
    fn drop(&mut self) {
        if !self.over.get() {
            self.app.ws_clients.leaving_now.store(false, Ordering::Release);
        }
    }
}

/// What the processes tell each other about the shapes of the conditions (`IInternalRedisEvent`).
fn shapes_event(app: &App, kind: &str, data: Document) -> String {
    let identity = &app.settings.identity;
    keys::js_json(&Bson::Document(doc! {
        "beType": "AM",
        "type": kind,
        "data": data,
        "uniqueProcessId": &identity.unique_process_id,
    }))
}

// ───────────────────────────────── tokens ─────────────────────────────────

/// An error for the client with a message only.
fn said(message: impl Into<String>) -> Bson {
    Bson::Document(doc! { "message": message.into() })
}

/// What the Node.js backend sends of an error it threw (`Error.prototype.toJSON` : its own properties, `stack`
/// then `message`) : the first line of its stack only, as the answers of the APIs have it.
fn thrown_error(kind: &str, message: impl Into<String>) -> Bson {
    let message = message.into();
    Bson::Document(doc! { "stack": format!("{kind}: {message}"), "message": message })
}

/// The errors of what was thrown, as a client is sent them.
fn errors_of(thrown: Thrown) -> Vec<Bson> {
    match thrown {
        Thrown::Errors(errors) => errors.into_iter().map(Bson::Document).collect(),
        Thrown::Exception(exception) => vec![thrown_error("Error", exception.message)],
        Thrown::NotDone(what) => vec![thrown_error("Error", format!("This server does not check this yet : {what}."))],
    }
}

/// `qsObj[name] || ''` for a token : a token sent twice is no token.
fn token_in<'a>(query: &'a Document, name: &str) -> &'a str {
    match query.get(name) {
        Some(Bson::String(token)) => token,
        _ => "",
    }
}

/// The account a local client or a tab of the admin panel names (`user-path`) : a text. A name sent twice, or with
/// brackets (`user-path[$ne]=x` is an object for `qs`), names no account : it would be a condition for the
/// database, which finds the account of somebody else.
fn path_in(query: &Document) -> Option<&str> {
    match query.get(USER_PATH) {
        Some(Bson::String(path)) if !path.is_empty() => Some(path),
        _ => None,
    }
}

/// Whether two secrets are the same, found out in a time which does not tell where they differ.
fn same_secret(given: &str, kept: &str) -> bool {
    !kept.is_empty() && bool::from(given.as_bytes().ct_eq(kept.as_bytes()))
}

/// A proof of the sync token for a session : `HMAC-SHA256(sync token, label | value of the session)`, in Base64 of
/// URLs. Nothing of the token can be read from it, and it is worth nothing in another session.
fn proof_of(token: &str, label: &[u8], session: &[u8; 32]) -> String {
    use hmac::{KeyInit as _, Mac as _};
    let Ok(mut mac) = hmac::Hmac::<sha2::Sha256>::new_from_slice(token.as_bytes()) else { return String::new() };
    mac.update(label);
    mac.update(session);
    am_crypto::channel::encode(&mac.finalize().into_bytes())
}

/// `String(value)` : what a query value is as a text.
fn js_string(value: &Bson) -> String {
    match value {
        Bson::Array(items) => items
            .iter()
            .map(|item| match item {
                Bson::Null | Bson::Undefined => String::new(),
                other => js_string(other),
            })
            .collect::<Vec<_>>()
            .join(","),
        Bson::Document(_) => "[object Object]".to_owned(),
        other => to_text(other),
    }
}

/// One of API Maker's own documents, the filter cast as its model casts it (`MR.findOneCacheOriginal`).
async fn find_one(app: &App, model: Model, filter: &Document) -> Outcome<Option<Arc<Document>>> {
    let filter = generic::cast_filter(model, filter)?;
    app.find_one(model.spec().collection, filter).await
}

/// Every document of one of API Maker's own collections a filter finds (`MR.findCacheOriginal`).
async fn find(app: &App, model: Model, filter: &Document) -> Outcome<Arc<[Arc<Document>]>> {
    let filter = generic::cast_filter(model, filter)?;
    app.find(model.spec().collection, filter).await
}

/// The checks of the tokens of a connection (`isValidToken`) : who the client is, or `None` for a client which
/// may not connect, which was told why.
async fn validate(app: &Arc<App>, query: &Document, outbox: &Outbox, peer: Peer) -> Option<Check> {
    let tell = |errors: Vec<Bson>| {
        outbox.text(keys::js_json(&Bson::Document(doc! { "type": "TOKEN_VALIDATION", "errors": errors })));
    };
    let mut check = Check {
        counter: 0,
        validated: Validated::default(),
        groups: Arc::from([]),
        providers: Vec::new(),
        auth: Document::new(),
        peer,
    };
    match check.run(app, query, &tell).await {
        Ok(true) => {
            check.validated.provider_names = std::mem::take(&mut check.providers).into_boxed_slice();
            Some(check)
        }
        Ok(false) => None,
        Err(errors) => {
            tell(errors);
            None
        }
    }
}

/// What the checks of a connection found so far : `counter` is how many tokens are asked for and not proved yet
/// (`so.authCounter`).
#[cfg_attr(test, derive(Default))]
struct Check {
    counter: i32,
    validated: Validated,
    /// The groups of the API user of the client : a connected client keeps them in [`Client::groups`].
    groups: Arc<[Arc<Document>]>,
    /// The authentication providers whose tokens it gave and which were valid, in the order they were found.
    providers: Vec<Box<str>>,
    auth: Document,
    /// Where the client comes from.
    peer: Peer,
}

impl Check {
    async fn run(
        &mut self,
        app: &Arc<App>,
        query: &Document,
        tell: &(impl Fn(Vec<Bson>) + Sync),
    ) -> Result<bool, Vec<Bson>> {
        let info = query.get("authTokenInfo").filter(|info| is_truthy(info)).or_else(|| query.get("authProviders"));
        let is = |name: &str| matches!(info, Some(Bson::String(info)) if info == name);

        // What the client is follows from the token it is let in with : `authorization` is the sync token of a
        // local client or the token of a person of the panel, `x-am-authorization` the token of an API user. A
        // local client inside the encrypted channel gives the proof of the sync token instead.
        let proves = is(LOCAL_CLIENT_SYNC) && query.get(SYNC_PROOF).is_some_and(is_truthy);
        let user = if proves || query.get(header::AUTHORIZATION).is_some_and(is_truthy) {
            self.counter += 1;
            if is(LOCAL_CLIENT_SYNC) {
                self.validated.kind = Kind::LocalClient;
                self.local_client(app, query, tell).await?;
            } else if is(BROWSER_CLIENT_SYNC) {
                self.validated.kind = Kind::Browser;
                self.browser_client(app, query).await?;
            }
            self.validated.am_user.clone()
        } else if query.get(header::AUTHORIZATION_AM).is_some_and(is_truthy) {
            self.counter += 1;
            let user = match self.api_user(app, query).await? {
                Found::Yes(user) => user,
                Found::Refused => return Ok(false),
            };
            if self.counter != 0 {
                tell(vec![said(format!("Please provide valid '{}' token value.", header::AUTHORIZATION_AM))]);
            }
            user
        } else {
            self.counter += 1;
            None
        };
        let Some(user) = user else { return Ok(false) };
        if self.validated.kind == Kind::ApiUser {
            self.providers(app, query, &user).await?;
        }
        Ok(self.counter == 0)
    }

    /// The token of an API user (`x-am-authorization`) : its API user, its groups and its account.
    async fn api_user(&mut self, app: &Arc<App>, query: &Document) -> Result<Found, Vec<Bson>> {
        let token = token_in(query, header::AUTHORIZATION_AM);
        let claims = access::claims_of(app, token).await.map_err(errors_of)?;
        let Some(claims) = claims.filter(|claims| claims.get("guid").is_some_and(is_truthy)) else {
            return Ok(Found::Yes(None));
        };
        let filter = doc! {
            "guid": claims.get("guid").cloned().unwrap_or(Bson::Undefined),
            "user": claims.get("user").cloned().unwrap_or(Bson::Undefined),
            "active": true,
        };
        let Some(api_user) = find_one(app, Model::ApiUsers, &filter).await.map_err(errors_of)? else {
            return Ok(Found::Refused);
        };
        let named = groups_of(app, &api_user).await.map_err(errors_of)?;
        self.validated.api_user = Some(Arc::clone(&api_user));
        self.validated.claims = Some(Arc::clone(&claims));
        self.ends(header::AUTHORIZATION_AM, end_of(&claims));
        self.validated.names_groups = named.is_some();
        self.groups = named.unwrap_or_else(|| Arc::from([]));

        let filter = doc! { "_id": api_user.get("user").cloned().unwrap_or(Bson::Undefined), "active": true };
        let Some(user) = find_one(app, Model::Users, &filter).await.map_err(errors_of)? else {
            return Ok(Found::Refused);
        };
        self.validated.am_user = Some(Arc::clone(&user));
        if access::is_token_of(&api_user, &claims) {
            self.counter -= 1;
        }
        Ok(Found::Yes(Some(user)))
    }

    /// A local client (`isValidTokenLocalClient`) : the sync token of its account. Inside the encrypted channel it
    /// proves that it knows it (`syncProof`, bound to its session : who stands between has another session, and no
    /// proof of one session is worth anything in another), and the server proves it too ; a `localClient.js` of
    /// before gives the sync token itself (`authorization`). An address which gave too many wrong ones is refused for
    /// a while, whatever it gives.
    async fn local_client(
        &mut self,
        app: &Arc<App>,
        query: &Document,
        tell: &(impl Fn(Vec<Bson>) + Sync),
    ) -> Result<(), Vec<Bson>> {
        let Some(path) = path_in(query) else { return Ok(()) };
        // A client which came on no connection (one made in this process) has no address to count for.
        let address = self.peer.address();
        if !address.is_empty() && WRONG_SYNC_TOKENS.is_full(app, &address).await {
            tell(vec![said(TOO_MANY_WRONG_TOKENS)]);
            return Ok(());
        }
        let filter = doc! { "apiPath": path, "active": true };
        let Some(user) = find_one(app, Model::Users, &filter).await.map_err(errors_of)? else { return Ok(()) };
        let Some(kept) = sync_token_of(app, &user).await.map_err(errors_of)? else {
            tell(vec![said("Please generate sync token from user profile.")]);
            // The Node.js backend reads the token which is not there next, and sends what that throws.
            return Err(vec![thrown_error("TypeError", "Cannot read properties of null (reading 'syncToken')")]);
        };
        let (proved, proof) = match (token_in(query, SYNC_PROOF), self.peer.session) {
            (given, Some(session)) if !given.is_empty() => (
                !kept.is_empty() && same_secret(given, &proof_of(&kept, CLIENT_PROOF, &session)),
                Some(proof_of(&kept, SERVER_PROOF, &session)),
            ),
            // A proof which is bound to no session proves nothing.
            (given, None) if !given.is_empty() => (false, None),
            _ => (same_secret(token_in(query, header::AUTHORIZATION), &kept), None),
        };
        if proved {
            self.counter -= 1;
            self.validated.sync_token = Some(Box::from(kept.as_str()));
            self.validated.local = Some(Box::new(LocalOf {
                address: Box::from(address.as_str()),
                encrypted: proof.is_some(),
                proof: proof.map(Box::from),
            }));
        } else {
            if !address.is_empty() {
                WRONG_SYNC_TOKENS.count(app, &address).await;
            }
            tracing::warn!(account = %path, %address, "a local client gave a wrong sync token");
            tell(vec![said("Please provide valid sync token value.")]);
        }
        self.validated.am_user = Some(user);
        Ok(())
    }

    /// A tab of the admin panel (`isValidTokenBrowserClient`) : the token of a person of the panel, who is of the
    /// account the tab names, or the root user.
    async fn browser_client(&mut self, app: &Arc<App>, query: &Document) -> Result<(), Vec<Bson>> {
        let Some(path) = path_in(query) else { return Ok(()) };
        let filter = doc! { "apiPath": path, "active": true };
        let Some(user) = find_one(app, Model::Users, &filter).await.map_err(errors_of)? else { return Ok(()) };
        // A token sent twice is no token of a person.
        let token = match query.get(header::AUTHORIZATION) {
            Some(Bson::String(token)) => token.as_str(),
            Some(other) if is_truthy(other) => "-",
            _ => "",
        };
        // What `validateAuthorizationHeaderOnly` throws : a text, the error of a refresh token, or what reading a
        // person who is not there throws.
        let person = crate::sites::person_of_token(app, token).await.map_err(|refused| match refused {
            crate::sites::PersonRefused::Text(text) => vec![Bson::String(text.to_owned())],
            crate::sites::PersonRefused::Refresh => {
                vec![Bson::Document(doc! { "code": crate::consts::status::BAD_REQUEST, "message": "Refresh token can not be used for authorization." })]
            }
            crate::sites::PersonRefused::Gone => vec![thrown_error("TypeError", "Cannot read properties of null (reading 'password')")],
        })?;
        // A person who still has its first password opens no tab of the panel : it chooses its own first.
        if crate::sites::must_change_password(Some(&person)) {
            return Err(vec![Bson::Document(
                doc! { "code": crate::consts::status::FORBIDDEN, "message": crate::sites::CHANGE_PASSWORD_FIRST },
            )]);
        }
        // The panel of an account tells what the account saves, its code among it : to its own people only, as
        // the pages of the panel answer them ([`crate::sites::reach`]).
        let asker = Asker::of_person(app, Some(&person)).await.map_err(errors_of)?;
        if !asker.is_own_path(path) {
            return Err(vec![Bson::Document(
                doc! { "code": crate::consts::status::FORBIDDEN, "message": OTHER_ACCOUNT },
            )]);
        }
        self.counter -= 1;
        self.ends(header::AUTHORIZATION, end_of(&person));
        self.validated.person = Some(Box::new(person));
        self.validated.am_user = Some(user);
        Ok(())
    }

    /// The tokens of the authentication providers of the account the client gave, or the ones it names.
    async fn providers(&mut self, app: &Arc<App>, query: &Document, user: &Arc<Document>) -> Result<(), Vec<Bson>> {
        let Ok(admin) = user.get_object_id("_id") else { return Ok(()) };
        let all =
            app.find(collection::AUTH_PROVIDERS, doc! { "user": admin, "active": true }).await.map_err(errors_of)?;
        let names = names_to_validate(app, query, &all).await?;

        if self.counter == 0 {
            let asked = providers::applied_of_type(&all, &names, "DB_TOKEN_GENERATOR");
            if !asked.is_empty() {
                self.counter += 1;
                let token = token_in(query, header::AUTHORIZATION_AM_USER);
                if token.is_empty() {
                    return Err(vec![thrown_error(
                        "Error",
                        format!("Please provide value of [{}].", header::AUTHORIZATION_AM_USER),
                    )]);
                }
                let claims = access::claims_of(app, token).await.map_err(errors_of)?;
                let Some(claims) = claims else {
                    return Err(vec![thrown_error(
                        "Error",
                        format!(
                            "Unable to extract information from token of this header [{}].",
                            header::AUTHORIZATION_AM_USER
                        ),
                    )]);
                };
                let mut am = Common::of_account(Arc::clone(user));
                am.secret = crate::instance::context::default_secret(app, admin).await.map_err(errors_of)?;
                let (row, provider) = providers::socket_user_of_token(app, &am, &asked, (token, &claims), admin)
                    .await
                    .map_err(errors_of)?;
                self.counter -= 1;
                self.auth.insert("authAMDB", row);
                self.noted(&provider);
                self.ends(header::AUTHORIZATION_AM_USER, end_of(&claims));
            }
        }
        for kind in ["AWS", "GOOGLE", "AZURE", "CUSTOM_TOKEN_GENERATOR", "SUPABASE"] {
            if self.counter != 0 {
                break;
            }
            if providers::applied_of_type(&all, &names, kind).is_empty() {
                continue;
            }
            self.counter += 1;
            let name = providers::header_of_type(kind).unwrap_or_default();
            let token = token_in(query, name);
            let verified = if token.is_empty() {
                None
            } else {
                providers::verify_token(app, user, kind, token, &all).await.map_err(errors_of)?
            };
            let Some((decoded, provider)) = verified.filter(|(decoded, _)| !is_empty_object(decoded)) else {
                return Err(vec![thrown_error("Error", format!("Please provide value of '{name}'."))]);
            };
            self.counter -= 1;
            self.noted(&provider);
            self.ends(name, providers::end_of_token(kind, &decoded, &provider));
            self.auth.insert(providers::auth_of_type(kind).unwrap_or_default(), decoded);
        }
        Ok(())
    }

    /// Notes a provider which proved its token (`addValidatedAuthProviderName`).
    fn noted(&mut self, provider: &Document) {
        let Some(name) = provider.get_str("name").ok().filter(|name| !name.is_empty()) else { return };
        if !self.providers.iter().any(|known| &**known == name) {
            self.providers.push(Box::from(name));
        }
    }

    /// Notes when a token which was proved runs out (seconds since 1970), with the query parameter it came in : the
    /// client is connected until the first of its tokens does. A token which says no end has none.
    fn ends(&mut self, token: &'static str, seconds: Option<f64>) {
        let Some(seconds) = seconds.filter(|seconds| seconds.is_finite()) else { return };
        // Not before the token runs out : a part of a millisecond is a whole one.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "milliseconds of a date ; a moment too far to count is the last one which counts"
        )]
        let at = (seconds * 1000.0).ceil() as i64;
        if self.validated.ends.is_none_or(|end| at < end.at) {
            self.validated.ends = Some(End { at, token });
        }
    }
}

/// When a token of API Maker's own runs out (`exp`, seconds since 1970) : the moment from which its check refuses
/// it. `None` for a token which says no end.
fn end_of(claims: &Document) -> Option<f64> {
    claims.get("exp").and_then(am_value::js::value::as_number)
}

/// Whether the API user of a token was found : `Refused` ends the checks without a word.
enum Found {
    Yes(Option<Arc<Document>>),
    Refused,
}

/// The sync token of an account, as it was made (`LocalClientSyncTokens`). `None` for an account without one.
async fn sync_token_of(app: &App, user: &Document) -> Outcome<Option<String>> {
    let filter = doc! { "user": user.get("_id").cloned().unwrap_or(Bson::Null), "active": true };
    let Some(token) = find_one(app, Model::LocalClientSyncTokens, &filter).await? else { return Ok(None) };
    let key = &app.settings.am.pass_db_encrypt_decrypt;
    // A token which can not be read is no token anybody has : nothing is the same as it.
    Ok(Some(
        token
            .get_str("syncToken")
            .ok()
            .and_then(|stored| am_crypto::fixed_iv::decrypt(stored, key).ok())
            .unwrap_or_default(),
    ))
}

/// The groups an API user names, of its account (`groupsDB`). `None` for an API user which names none.
async fn groups_of(app: &App, api_user: &Document) -> Outcome<Option<Arc<[Arc<Document>]>>> {
    let Some(names) = api_user.get("groupNames").filter(|names| is_truthy(names)).cloned() else { return Ok(None) };
    let filter = doc! { "name": { "$in": names }, "user": api_user.get("user").cloned().unwrap_or(Bson::Null) };
    // The groups as they are kept for every caller : the clients of an API user hold the same ones, not a copy each.
    Ok(Some(find(app, Model::Groups, &filter).await?))
}

// ───────────────────────────────── looking again ─────────────────────────────────

/// What became of what a client proved when it connected.
enum Still {
    /// It holds : the groups of its API user, as they are now.
    Here(Arc<[Arc<Document>]>),
    /// It does not hold any more : why.
    Gone(&'static str),
    /// The secret of the root user is not the one which signed its token any more : the query parameter the token
    /// came in.
    SignedBefore(&'static str),
    /// The database could not be asked : nothing is known, and nothing changes.
    Unknown,
}

/// Looks at every client of this process again, after what says who they are changed (the accounts, the API
/// users, their groups, the sync tokens, the secret the tokens of API users are signed with) : a client whose
/// token would not let it in any more is told why and closed, and the registrations the groups of an API user do
/// not open any more are taken back.
///
/// Time is not looked at here : a token which runs out closes its client when it does ([`run_out`]).
pub async fn check_again(app: &Arc<App>) {
    let _one_at_a_time = app.ws_clients.looking.lock().await;
    // The signatures are looked at when the secret is not the one of the look before : most looks follow a save
    // of an API user or of a group, and a signature is the costly part of a look. A secret which can not be read
    // says nothing, and is asked for again by the next look.
    let secret = access::jwt_secret(app).await.ok().flatten();
    let another = secret.as_deref().filter(|secret| app.ws_clients.secret.lock().as_deref() != Some(*secret));
    for (at, client) in app.ws_clients.all().into_iter().enumerate() {
        // What is asked of the database is mostly kept in memory, and answered at once : a look at a hundred
        // thousand clients would hold its thread all along.
        if at % LOOKED_AT_A_TIME == LOOKED_AT_A_TIME - 1 {
            tokio::task::yield_now().await;
        }
        match still(app, &client, another).await {
            Still::Unknown => {}
            Still::Gone(why) => {
                client.outbox.text(keys::js_json(&Bson::Document(
                    doc! { "type": "TOKEN_VALIDATION", "errors": [{ "message": why }] },
                )));
                client.outbox.close();
                closed(app, &client).await;
            }
            Still::SignedBefore(token) => {
                client.outbox.text(keys::js_json(&Bson::Document(
                    doc! { "type": "TOKEN_VALIDATION", "errors": [signed_before(token)] },
                )));
                client.outbox.close();
                closed(app, &client).await;
            }
            Still::Here(groups) => {
                *client.groups.write() = groups;
                let taken: Vec<Registered> = {
                    let mut events = client.events.lock();
                    let (kept, taken): (Vec<Registered>, Vec<Registered>) = std::mem::take(&mut *events)
                        .into_iter()
                        .partition(|event| event.access.as_deref().is_none_or(|id| may_register(&client, id)));
                    *events = kept;
                    taken
                };
                forget(app, &taken).await;
                for event in taken {
                    client.send_document(
                        &doc! { "type": "UNREGISTER", "response": { "eventId": event.event_id.to_hex() } },
                    );
                }
            }
        }
    }
    if let Some(secret) = secret {
        *app.ws_clients.secret.lock() = Some(secret);
    }
}

/// Whether what a client proved when it connected still holds : its account is active, and its API user is the
/// one of its token, its sync token the one of the account, its person one of the account. With `another` secret
/// of the tokens of API users than the one of the look before, its tokens are the ones that secret signed.
async fn still(app: &App, client: &Client, another: Option<&str>) -> Still {
    const ACCOUNT: &str = "The account of this connection is not active any more.";
    const API_USER: &str = "The API user of this connection is not active any more, or its password changed.";
    const SYNC_TOKEN: &str = "The sync token of this connection is not the one of the account any more.";
    const PERSON: &str = "The person of this connection is not of the account any more, or its password changed.";
    let validated = &client.validated;
    let looked = async {
        let Some(account) = validated.am_user.as_ref() else { return Ok(Still::Gone(ACCOUNT)) };
        let filter = doc! { "_id": account.get("_id").cloned().unwrap_or(Bson::Null), "active": true };
        let Some(account) = find_one(app, Model::Users, &filter).await? else { return Ok(Still::Gone(ACCOUNT)) };
        match validated.kind {
            Kind::ApiUser => {
                let (Some(api_user), Some(claims)) = (&validated.api_user, &validated.claims) else {
                    return Ok(Still::Gone(API_USER));
                };
                let filter = doc! {
                    "guid": api_user.get("guid").cloned().unwrap_or(Bson::Null),
                    "user": api_user.get("user").cloned().unwrap_or(Bson::Null),
                    "active": true,
                };
                let Some(api_user) = find_one(app, Model::ApiUsers, &filter).await? else {
                    return Ok(Still::Gone(API_USER));
                };
                if !access::is_token_of(&api_user, claims) {
                    return Ok(Still::Gone(API_USER));
                }
                if let Some(token) = another.and_then(|secret| client.not_signed_with(app, secret)) {
                    return Ok(Still::SignedBefore(token));
                }
                Ok(Still::Here(groups_of(app, &api_user).await?.unwrap_or_else(|| Arc::from([]))))
            }
            Kind::LocalClient => {
                let kept = sync_token_of(app, &account).await?.unwrap_or_default();
                let given = validated.sync_token.as_deref().unwrap_or_default();
                Ok(if same_secret(given, &kept) { Still::Here(Arc::from([])) } else { Still::Gone(SYNC_TOKEN) })
            }
            Kind::Browser => {
                let Some(claims) = validated.person.as_deref() else { return Ok(Still::Gone(PERSON)) };
                let Some(email) = claims.get("email").filter(|email| is_truthy(email)) else {
                    return Ok(Still::Gone(PERSON));
                };
                let Some(person) =
                    app.find_one(collection::USERS, doc! { "email": email.clone(), "active": true }).await?
                else {
                    return Ok(Still::Gone(PERSON));
                };
                // The password of the person is the one its token was made with (`validateAuthorizationHeaderOnly`) :
                // a token says it as a stamp, or, made before tokens carried one, as the database keeps it. Compared as
                // the requests compare it : the stamp used to be decrypted as a password, so every tab of the panel was
                // closed whenever a person of the installation was saved.
                if !crate::sites::is_password_of(app, claims.get_str("password").ok(), &person) {
                    return Ok(Still::Gone(PERSON));
                }
                // Its session : a tab whose session ended is told so, and closed, as its requests are refused.
                match crate::sites::users::sessions::stands(app, claims, &person).await {
                    Ok(()) => {}
                    Err(crate::sites::PersonRefused::Gone) => return Ok(Still::Unknown),
                    Err(_) => return Ok(Still::Gone(crate::sites::users::sessions::ENDED)),
                }
                let Ok(asker) = Asker::of_person(app, Some(claims)).await else { return Ok(Still::Gone(PERSON)) };
                let own = account.get_str("apiPath").is_ok_and(|path| asker.is_own_path(path));
                Ok(if own { Still::Here(Arc::from([])) } else { Still::Gone(PERSON) })
            }
        }
    };
    let looked: Outcome<Still> = looked.await;
    looked.unwrap_or(Still::Unknown)
}

/// What a client is told whose token ran out while it was connected : which one, by the query parameter it came
/// in, and what to do. `401`, as a request with that token is answered from then on.
fn ran_out(token: &str) -> Document {
    doc! {
        "code": crate::consts::status::UNAUTHORIZED,
        "message": format!("The token of '{token}' expired : connect again with a new token."),
    }
}

/// What a client is told whose token was signed with a secret the root user changed since : which one, by the query
/// parameter it came in, and what to do. `401`, as a request with that token is answered from then on.
fn signed_before(token: &str) -> Document {
    doc! {
        "code": crate::consts::status::UNAUTHORIZED,
        "message": format!("The secret the token of '{token}' is signed with changed : connect again with a new token."),
    }
}

/// Closes the clients of this process whose token ran out : each is told which token did, and closed as a client
/// whose token does not let it in (`TOKEN_VALIDATION`, then [`CLOSE_CODE`]), and what they registered is forgotten.
/// Gives how long it is until the next token runs out : `None` when no client has one which does.
///
/// A client is closed at the moment a connection with its token would be refused, and not before : the moment is
/// the one the check of the token looks at ([`Check::ends`]). The clients which are due at the same moment are
/// closed first and forgotten together, a few hundred at a time, so that a Redis which answers slowly keeps none
/// of them connected.
pub(crate) async fn run_out(app: &Arc<App>) -> Option<Duration> {
    loop {
        let now = crate::instance::now_millis();
        let due: Vec<u64> = {
            let mut ends = app.ws_clients.ends.lock();
            let mut due = Vec::new();
            while due.len() < LOOKED_AT_A_TIME
                && let Some(&(at, id)) = ends.first()
                && at <= now
            {
                ends.pop_first();
                due.push(id);
            }
            if due.is_empty() {
                return ends.first().map(|&(at, _)| Duration::from_millis(at.abs_diff(now)));
            }
            due
        };
        // A client which went meanwhile is not among the connected ones any more.
        let clients: Vec<Arc<Client>> = {
            let mut list = app.ws_clients.list.lock();
            due.iter().filter_map(|id| list.remove(id)).collect()
        };
        for client in &clients {
            let token = client.validated.ends.map_or("", |end| end.token);
            client
                .outbox
                .text(keys::js_json(&Bson::Document(doc! { "type": "TOKEN_VALIDATION", "errors": [ran_out(token)] })));
            client.outbox.close();
            client.open.store(false, Ordering::Relaxed);
        }
        gone(app, &clients).await;
        // The others of the process get their turn before the next ones which are due.
        tokio::task::yield_now().await;
    }
}

/// `!(decoded && !(typeof decoded === 'object' && !Object.keys(decoded).length))`.
fn is_empty_object(value: &Bson) -> bool {
    match value {
        Bson::Document(object) => object.is_empty(),
        Bson::Array(items) => items.is_empty(),
        other => !is_truthy(other),
    }
}

/// The providers whose tokens are checked on a connection (`getAuthProviderNamesToValidate`) : the ones the query
/// names (`authTokenInfo` or `authProviders`), else the ones whose tokens it carries.
async fn names_to_validate(app: &App, query: &Document, all: &[Arc<Document>]) -> Result<Vec<String>, Vec<Bson>> {
    let given = query
        .get("authTokenInfo")
        .filter(|info| is_truthy(info))
        .or_else(|| query.get("authProviders"))
        .filter(|info| is_truthy(info));
    let text = given.map(js_string).unwrap_or_default();
    let named: Vec<String> =
        text.split(',').map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect();
    if !named.is_empty() {
        return Ok(named);
    }
    // The provider a token of a user of a table names (`getGeneratorNameOfToken`).
    let token = token_in(query, header::AUTHORIZATION_AM_USER);
    let of_token = if token.is_empty() {
        String::new()
    } else {
        let claims = access::claims_of(app, token).await.map_err(errors_of)?;
        claims
            .and_then(|claims| {
                let claim = if providers::names_no_provider(&claims) { "name" } else { providers::PROVIDER_OF_TOKEN };
                claims.get_str(claim).ok().filter(|name| !name.is_empty()).map(str::to_owned)
            })
            .unwrap_or_default()
    };
    let mut names = Vec::new();
    for provider in all {
        let kind = provider.get_str("generatorType").unwrap_or_default();
        let Some(name) = providers::header_of_type(kind) else { continue };
        if !query.get(name).is_some_and(is_truthy) {
            continue;
        }
        let provider_name = provider.get("name").map(to_text).unwrap_or_default();
        if kind == "DB_TOKEN_GENERATOR" && !of_token.is_empty() && provider_name != of_token {
            continue;
        }
        names.push(provider_name);
    }
    if !of_token.is_empty() && !names.contains(&of_token) {
        return Err(vec![Bson::Document(doc! {
            "code": crate::consts::status::BAD_REQUEST,
            "message": format!("Auth provider [{of_token}] of the token provided in [{}] is not found or is not active.", header::AUTHORIZATION_AM_USER),
        })]);
    }
    Ok(names)
}

// ───────────────────────────────── messages ─────────────────────────────────

/// A message of a client (`handleMessage`).
async fn handle(app: &Arc<App>, client: &Arc<Client>, text: &str) {
    handle_in_order(app, client, text, None).await;
}

/// [`handle`], for a client whose next message waits until this one was taken : `taken` is told then, or dropped.
async fn handle_in_order(
    app: &Arc<App>,
    client: &Arc<Client>,
    text: &str,
    taken: Option<tokio::sync::oneshot::Sender<()>>,
) {
    // A client which went, or was closed, asks nothing any more.
    if !client.is_open() {
        return;
    }
    let parsed = am_value::json::parse(text);
    let mut received = match parsed {
        Ok(Bson::Document(received)) => received,
        // A list is an object : it says nothing.
        Ok(Bson::Array(_)) => return,
        _ => {
            client.send_document(&doc! { "type": "UNKNOWN", "errors": [{ "message": "Please provide JSON object." }] });
            return;
        }
    };
    let on_events = keys::sorted(received.get("onEvents").unwrap_or(&Bson::Undefined));
    received.insert("onEvents", on_events.clone());
    let kind = received.get("objType").cloned().unwrap_or(Bson::Undefined);
    let worked = match &kind {
        Bson::String(kind) if kind == "REGISTER" => register(app, client, on_events).await,
        Bson::String(kind) if kind == "UNREGISTER" => unregister(app, client, &received).await,
        // The files of an account are for its local client : who connected with the sync token of the account.
        Bson::String(kind) if kind == "LC_DATA_REQ_RES" => {
            if client.kind() == Kind::LocalClient {
                super::local_client::received(app, client, received, taken).await
            } else {
                client.send_document(&doc! { "type": "LC_DATA_REQ_RES", "errors": [{ "code": crate::consts::status::FORBIDDEN, "message": ONLY_LOCAL_CLIENT }] });
                Ok(())
            }
        }
        _ => Ok(()),
    };
    if worked.is_err() {
        let kind = if is_truthy(&kind) { kind } else { Bson::String("UNKNOWN".to_owned()) };
        client.send_document(&doc! { "type": kind, "errors": [{ "message": "Please provide JSON object." }] });
    }
}

/// `UNREGISTER` : the registrations of these ids go, and the client is told the message back. An id the client
/// does not have ends the message there, as the Node.js backend fails on it.
async fn unregister(app: &Arc<App>, client: &Arc<Client>, received: &Document) -> Result<(), ()> {
    if let Some(Bson::Array(ids)) = received.get("onEvents") {
        for id in ids {
            match id {
                Bson::String(id) => {
                    // The id of a registration is twenty four hexadecimal digits : anything else is the id of none.
                    let found = ObjectId::parse_str(id).ok().filter(|parsed| parsed.to_hex() == *id).and_then(|id| {
                        let mut events = client.events.lock();
                        events.iter().position(|event| event.event_id == id).map(|at| events.remove(at))
                    });
                    let Some(event) = found else { return Err(()) };
                    forget(app, std::slice::from_ref(&event)).await;
                }
                other => {
                    let message =
                        format!("Please provide onEvents as array of string. Received {}.", js_type_of(other));
                    tracing::error!("{message}");
                    client.send_document(&doc! { "type": "UNREGISTER", "errors": [{ "message": message }] });
                }
            }
        }
    }
    client.send_document(&doc! { "type": "UNREGISTER", "response": received.clone() });
    Ok(())
}

/// `typeof value`.
fn js_type_of(value: &Bson) -> &'static str {
    match value {
        Bson::String(_) => "string",
        Bson::Boolean(_) => "boolean",
        Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_) => "number",
        Bson::Undefined => "undefined",
        _ => "object",
    }
}

/// `REGISTER` : each event is checked, the valid ones are kept, and the client is told which were which. An
/// event which is no object fails the whole message.
async fn register(app: &Arc<App>, client: &Arc<Client>, on_events: Bson) -> Result<(), ()> {
    let Bson::Array(items) = on_events else { return Err(()) };
    let mut events: Vec<Document> = Vec::with_capacity(items.len());
    for item in items {
        let Bson::Document(mut on_event) = item else { return Err(()) };
        on_event.insert("wsClientId", client.guid());
        on_event.insert("eventId", ObjectId::new().to_hex());
        if !on_event.get("condition").is_some_and(is_truthy) {
            on_event.insert("condition", Document::new());
        }
        if !on_event.get("select").is_some_and(is_truthy) {
            on_event.insert("select", Document::new());
        }
        match on_event.get_mut("condition") {
            Some(Bson::Document(condition)) => {
                if !condition.get("criteria").is_some_and(is_truthy) {
                    condition.insert("criteria", Document::new());
                }
            }
            // A list takes the criteria without writing them.
            Some(Bson::Array(_)) => {}
            _ => return Err(()),
        }
        let api_path = client.account().and_then(|user| user.get("apiPath")).cloned().unwrap_or(Bson::Undefined);
        on_event.insert("apiPath", api_path);
        events.push(on_event);
    }

    let mut valid: Vec<Document> = Vec::new();
    // What the groups of the API user open each valid event by.
    let mut opened_by: Vec<Option<String>> = Vec::new();
    let mut invalid: Vec<Bson> = Vec::new();
    for mut on_event in events {
        match check_event(app, client, &mut on_event).await {
            Ok(access) => {
                valid.push(on_event);
                opened_by.push(access);
            }
            Err(errors) => invalid.push(Bson::Document(doc! { "onEvent": on_event, "errors": errors })),
        }
    }

    let (registered, kept) = keep(app, client, &valid, opened_by).await;
    // Who it is stays here : the client knows it.
    for on_event in &mut valid {
        on_event.remove(keys::WHO);
    }
    // A client of the changes of the tables of a project (its `supabase/…` events) : the project reads them before the
    // client is told that it is registered, so that what is written from then on reaches it.
    let account = client.account().and_then(|user| user.get("_id")).map(to_text).unwrap_or_default();
    crate::supabase::realtime::registered(app, &account, &valid).await;
    if !client.open.load(Ordering::Relaxed) {
        // The client went while its events were registered, and its cleanup did not know them yet.
        forget(app, &registered).await;
        return Ok(());
    }
    let of_kind = |kind: &str| valid.iter().any(|event| event.get_str("eventType").ok() == Some(kind));
    let (a_local_client, a_tab) = (of_kind("LOCAL_CLIENT_SYNC_EVENTS"), of_kind("BROWSER_CLIENT_SYNC_EVENTS"));
    client.send_document(
        &doc! { "type": "REGISTER", "response": { "validOnEvents": valid, "invalidOnEvents": invalid } },
    );
    // Who syncs the account : its local clients and the tabs of its panel are told that one came ; a tab which came
    // is told at once.
    if a_local_client {
        super::local_client::presence_changed(app, &account);
    }
    if a_tab {
        super::local_client::show_to_tab(app, client, &account).await;
    }
    {
        // Room for these and no more : a client which waits with one registration keeps room for one.
        let mut events = client.events.lock();
        events.reserve_exact(registered.len());
        events.extend(registered);
    }
    // What Redis did not take is written again with the others of the client, which hold it from here on.
    if !kept {
        app.ws_clients.unkept();
    }
    // The client went between the two : what its cleanup did not find goes here.
    if !client.open.load(Ordering::Relaxed) {
        let left: Vec<Registered> = std::mem::take(&mut *client.events.lock());
        forget(app, &left).await;
    }
    Ok(())
}

/// The criteria of the condition of an event (`onEvent.condition.criteria`).
fn criteria_of(on_event: &Document) -> Bson {
    match on_event.get("condition") {
        Some(Bson::Document(condition)) => condition.get("criteria").cloned().unwrap_or(Bson::Undefined),
        _ => Bson::Document(Document::new()),
    }
}

/// The checks of one event (`handleMessage` for one `onEvent`) : the errors for the client when it is not valid,
/// else what the groups of its API user open the event by (`Custom APIs:getOrders`), for an event they have to
/// open.
async fn check_event(app: &Arc<App>, client: &Arc<Client>, on_event: &mut Document) -> Result<Option<String>, Bson> {
    let Some(admin) = client.account().cloned() else { return Err(Bson::Document(Document::new())) };
    let kind =
        on_event.get("eventType").filter(|kind| matches!(kind, Bson::String(_))).map(to_text).unwrap_or_default();
    // What the client sent, read while the event takes the id of its event of WebSocket Events.
    let sent = on_event.clone();
    let field = |name: &str| sent.get(name).cloned().unwrap_or(Bson::Undefined);
    let shown = |name: &str| match sent.get(name) {
        None | Some(Bson::Undefined) => "undefined".to_owned(),
        Some(value) => js_string(value),
    };
    let user = admin.get("_id").cloned().unwrap_or(Bson::Null);
    let thrown = |thrown: Thrown| Bson::Array(errors_of(thrown));
    let refused = |message: String| {
        Bson::Array(vec![Bson::Document(doc! { "code": crate::consts::status::BAD_REQUEST, "message": message })])
    };
    let validated = |name: &str, on_event: &Document| -> Result<(), Bson> {
        crate::validation::validate(name, &Bson::Document(on_event.clone()), false)
            .map_err(|messages| thrown(Thrown::validation(messages)))
    };

    let mut ws_event: Option<Arc<Document>> = None;
    let mut access: Option<String> = None;
    match kind.as_str() {
        "INSTANCES" => {
            validated("RegisterOnEvent_Instance_Vali", on_event)?;
            let filter = doc! { "name": shown("instance"), "user": user.clone(), "active": true };
            let Some(instance) = find_one(app, Model::Instances, &filter).await.map_err(thrown)? else {
                return Err(refused(format!("Unable to find instance with name [{}].", shown("instance"))));
            };
            let instance_name = instance.get("name").map(to_text).unwrap_or_default();
            let path =
                format!("{instance_name} → {} → {} → {}", shown("database"), shown("collection"), shown("apiName"));
            if STREAMS.contains(&shown("apiName").as_str()) {
                return Err(refused(format!("You can not register for stream APIs [{path}]")));
            }
            let filter = doc! {
                "instanceName": &instance_name, "databaseName": field("database"), "collectionName": field("collection"),
                "instanceApiName": field("apiName"), "user": user.clone(), "active": true,
            };
            let Some(found) = find_one(app, Model::WebSocketEvents, &filter).await.map_err(thrown)? else {
                return Err(refused(format!(
                    "You can not register for this event [{path}] as it is not registered in the system. You can add its entry in WebSocket Events."
                )));
            };
            on_event.insert("wsEventId", found.get("_id").cloned().unwrap_or(Bson::Undefined));
            ws_event = Some(found);
            let name = crate::consts::api_name_of_id(&shown("apiName")).unwrap_or("undefined");
            let id = format!("Instance APIs:{instance_name}:{}:{}:{name}", shown("database"), shown("collection"));
            if !may_register(client, &id) {
                return Err(refused(format!("You can not register for this event [{path}] because of access issues.")));
            }
            access = Some(id);
        }
        "CUSTOM_APIS" => {
            validated("RegisterOnEvent_custom_apis_Vali", on_event)?;
            let filter = doc! { "name": field("apiName"), "user": user.clone(), "active": true };
            let Some(custom) = find_one(app, Model::CustomApis, &filter).await.map_err(thrown)? else {
                return Err(refused(format!(
                    "Please provide valid custom API name in [apiName] field, [{}] is not valid custom API name.",
                    shown("apiName")
                )));
            };
            let name = custom.get("name").map(to_text).unwrap_or_default();
            let filter = doc! { "customApiName": &name, "user": user.clone(), "active": true };
            let Some(found) = find_one(app, Model::WebSocketEvents, &filter).await.map_err(thrown)? else {
                return Err(refused(format!(
                    "You can not register for this event [{name}] as it is not registered in the system. You can add its entry in WebSocket Events."
                )));
            };
            on_event.insert("wsEventId", found.get("_id").cloned().unwrap_or(Bson::Undefined));
            ws_event = Some(found);
            let id = format!("Custom APIs:{name}");
            if !may_register(client, &id) {
                return Err(refused(format!("You can not register for this event [{id}] because of access issues.")));
            }
            access = Some(id);
        }
        "SYSTEM_APIS" => {
            validated("RegisterOnEvent_system_apis_Vali", on_event)?;
            let filter = doc! { "systemApiName": field("apiName"), "user": user.clone(), "active": true };
            let Some(found) = find_one(app, Model::WebSocketEvents, &filter).await.map_err(thrown)? else {
                return Err(refused(format!(
                    "You can not register for this event [{}] as it is not registered in the system. You can add its entry in WebSocket Events.",
                    shown("apiName")
                )));
            };
            on_event.insert("wsEventId", found.get("_id").cloned().unwrap_or(Bson::Undefined));
            ws_event = Some(found);
            let id = format!("System APIs:{}", crate::consts::api_name_of_id(&shown("apiName")).unwrap_or("undefined"));
            if !may_register(client, &id) {
                return Err(refused(format!("You can not register for this event [{id}] because of access issues.")));
            }
            access = Some(id);
        }
        "CUSTOM_WS_EVENTS" => {
            validated("RegisterOnEvent_custom_ws_events_Vali", on_event)?;
            let filter = doc! { "name": field("apiName"), "user": user.clone(), "active": true };
            let Some(found) = find_one(app, Model::WebSocketEvents, &filter).await.map_err(thrown)? else {
                return Err(refused("Please provide valid websocket event name in [apiName] field.".to_owned()));
            };
            on_event.insert("wsEventId", found.get("_id").cloned().unwrap_or(Bson::Undefined));
            // The groups name the events of WebSocket Events as they name the APIs : an API user registers for
            // the ones its groups open. (The Node.js backend let every API user of the account register.)
            let id = format!("WebSocket Events:{}", found.get("name").map_or_else(|| "undefined".to_owned(), to_text));
            ws_event = Some(found);
            if !may_register(client, &id) {
                return Err(refused(format!("You can not register for this event [{id}] because of access issues.")));
            }
            access = Some(id);
        }
        "LOCAL_CLIENT_SYNC_EVENTS" => {
            // What the local client is told is the files of the account : for who connected with its sync token.
            if client.kind() != Kind::LocalClient {
                return Err(Bson::Array(vec![Bson::Document(
                    doc! { "code": crate::consts::status::FORBIDDEN, "message": SYNC_OF_LOCAL_CLIENT },
                )]));
            }
            let api_path = admin.get("apiPath").cloned().unwrap_or(Bson::Undefined);
            on_event.insert("apiPath", api_path);
            if client.events.lock().iter().any(|event| event.what == What::LocalClientSync) {
                return Err(refused(LOCAL_CLIENT_TWICE.to_owned()));
            }
            // As many local clients as developers sync the account, each on a key of its own, up to a bound.
            let connected = registry::local_clients_of(app, &to_text(&user)).await;
            if connected.len() >= MOST_LOCAL_CLIENTS {
                return Err(refused(format!(
                    "{MOST_LOCAL_CLIENTS} local clients of this account are connected already, the most there may be."
                )));
            }
            // What it said of itself, and what the server knows of it : the panel and the other local clients list it.
            let presence = super::local_client::presence_of(client, on_event.get("localClient"));
            on_event.insert("localClient", presence);
        }
        "BROWSER_CLIENT_SYNC_EVENTS" => {
            // What the tabs of the panel are told is what the account saves : for a person of the account.
            if client.kind() != Kind::Browser {
                return Err(Bson::Array(vec![Bson::Document(
                    doc! { "code": crate::consts::status::FORBIDDEN, "message": SYNC_OF_BROWSER },
                )]));
            }
            on_event.insert("apiPath", admin.get("apiPath").cloned().unwrap_or(Bson::Undefined));
            // Whose tab it is : what is said to one person only goes to its own tabs ([`registry::tabs_of_person`]).
            let person = client.person().and_then(|person| person.get("_id")).map(to_text).unwrap_or_default();
            on_event.insert("person", person);
        }
        _ => {}
    }

    if OF_APIS.contains(&kind.as_str()) {
        let ws_event = ws_event.unwrap_or_default();
        check_providers_of_event(app, client, on_event, &ws_event, &user).await?;
        check_condition(&criteria_of(on_event)).map_err(|message| refused(message.to_owned()))?;
        if kind == "INSTANCES" {
            // What it is told of the answers goes by who it is ([`crate::instance::heard`]) : looked up here, whatever it sent.
            let api_path = admin.get_str("apiPath").unwrap_or_default();
            let api_user = client.validated.api_user.clone().unwrap_or_default();
            let (event, auth) = (Event::of(&sent), client.auth());
            let who = crate::instance::heard::who(app, api_path, &event, &api_user, &auth).await.map_err(thrown)?;
            on_event.insert(keys::WHO, who);
        }
        if ws_event.get("canUserConnectViaWSCode").is_some_and(is_truthy)
            && ws_event.get_array("versions").is_ok_and(|versions| !versions.is_empty())
        {
            let output = can_connect(app, client, &admin, &ws_event, on_event).await.map_err(thrown)?;
            let_in_by_code(&output)?;
        }
    }
    Ok(access)
}

/// What the code of an event answered (`canUserConnectViaWSCode`) : `{ canConnect: true }` lets the client
/// register, anything else refuses it with the `errorText` of the answer. An answer which is nothing is what
/// reading `canConnect` of it throws in JavaScript, sent as the errors of the event.
fn let_in_by_code(output: &Bson) -> Result<(), Bson> {
    let answered = match output {
        Bson::Null => return Err(thrown_error("TypeError", "Cannot read properties of null (reading 'canConnect')")),
        Bson::Undefined => {
            return Err(thrown_error("TypeError", "Cannot read properties of undefined (reading 'canConnect')"));
        }
        Bson::Document(answered) => Some(answered),
        // A number, a text, a list : values which have no `canConnect`, and no `errorText`.
        _ => None,
    };
    if answered.and_then(|answered| answered.get("canConnect")).is_some_and(is_truthy) {
        return Ok(());
    }
    Err(Bson::Array(vec![Bson::Document(doc! {
        "code": crate::consts::status::BAD_REQUEST,
        "message": answered.and_then(|answered| answered.get("errorText")).cloned().unwrap_or(Bson::Undefined),
    })]))
}

/// What the code of an event is given as its request (`g.req`) : the query the client connected with, who it
/// proved to be, and the event it registers for.
fn request_of_code(client: &Client, on_event: &Document) -> Document {
    doc! {
        "body": {},
        "params": {},
        "query": client.query(),
        "auth": client.auth(),
        "headers": {},
        "eventData": on_event.clone(),
    }
}

/// Whether the groups of the API user of the client open an event to it (`CheckAPIAccess` for
/// `WEB_SOCKET_EVENT`) : every event, or this one by its id. A client which is no API user has no groups : the
/// events of the APIs and of WebSocket Events are not for it.
fn may_register(client: &Client, id: &str) -> bool {
    if client.validated.api_user.is_none() {
        return false;
    }
    opened_by_groups(&client.groups.read(), id)
}

/// Whether groups open an event : one of them opens every event, or names this one.
fn opened_by_groups(groups: &[Arc<Document>], id: &str) -> bool {
    let mut allowed = false;
    for group in groups {
        let every = group
            .get_document("apisRegex")
            .ok()
            .and_then(|every| every.get("allWebSocketEvents"))
            .is_some_and(is_truthy);
        let names =
            group.get_document("queryParams").ok().and_then(|lists| lists.get_array("webSocketEventNames").ok());
        if every {
            allowed = true;
        } else if names.is_some_and(|names| names.iter().any(|name| name.as_str() == Some(id))) {
            return true;
        }
    }
    allowed
}

/// The event accepts the token of one of its providers, and the client connected with one
/// (`throwErrorIfAuthProviderTokenIsNotValidForWSEvent`).
async fn check_providers_of_event(
    app: &App,
    client: &Client,
    on_event: &Document,
    ws_event: &Document,
    user: &Bson,
) -> Result<(), Bson> {
    if ws_event.is_empty() {
        return Ok(());
    }
    let all = find(app, Model::TokenGenerators, &doc! { "user": user.clone(), "active": true })
        .await
        .map_err(|thrown| Bson::Array(errors_of(thrown)))?;
    if all.is_empty() {
        return Ok(());
    }
    let refused = |message: String| {
        Bson::Array(vec![Bson::Document(doc! { "code": crate::consts::status::BAD_REQUEST, "message": message })])
    };
    let event_name = ws_event
        .get("name")
        .filter(|name| is_truthy(name))
        .or_else(|| on_event.get("apiName"))
        .map(to_text)
        .unwrap_or_else(|| "undefined".to_owned());
    let mut names: Vec<String> = Vec::new();
    for name in ws_event.get_array("authProviders").into_iter().flatten().filter(|name| is_truthy(name)) {
        let name = to_text(name);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let of_event: Vec<Arc<Document>> = if names.is_empty() {
        // An event without providers takes the first provider of the account by its name.
        let mut sorted: Vec<&Arc<Document>> = all.iter().collect();
        let lower = |provider: &Document| {
            provider.get_str("name").unwrap_or_default().to_lowercase().encode_utf16().collect::<Vec<u16>>()
        };
        sorted.sort_by_key(|provider| lower(provider));
        sorted.first().map(|first| vec![Arc::clone(first)]).unwrap_or_default()
    } else {
        let mut found = Vec::new();
        for name in &names {
            let Some(provider) = all.iter().find(|provider| provider.get_str("name").ok() == Some(name.as_str()))
            else {
                return Err(refused(format!(
                    "Auth provider [{name}] of websocket event [{event_name}] is not found or is not active. Please select a valid auth provider for this websocket event."
                )));
            };
            found.push(Arc::clone(provider));
        }
        found
    };
    if of_event.is_empty() {
        return Ok(());
    }
    let validated = &client.validated.provider_names;
    if of_event.iter().any(|provider| validated.iter().any(|name| provider.get_str("name").ok() == Some(&**name))) {
        return Ok(());
    }
    let names_text = of_event
        .iter()
        .map(|provider| format!("[{}]", provider.get("name").map(to_text).unwrap_or_default()))
        .collect::<Vec<_>>()
        .join(", ");
    let mut headers: Vec<String> = Vec::new();
    for provider in &of_event {
        let name = format!(
            "[{}]",
            providers::header_of_type(provider.get_str("generatorType").unwrap_or_default()).unwrap_or("undefined")
        );
        if !headers.contains(&name) {
            headers.push(name);
        }
    }
    Err(refused(format!(
        "You can not register for this event [{event_name}] with the token you connected with, it accepts the token of auth provider {names_text} only. Please provide the token of any one of them in {} in your websocket connection query string.",
        headers.join(", ")
    )))
}

/// `ValidateWSCondition` : criteria are an object of plain values and lists of plain values.
fn check_condition(criteria: &Bson) -> Result<(), &'static str> {
    if matches!(criteria, Bson::Array(_)) {
        return Err("Array is not supported in websocket condition criteria.");
    }
    let Bson::Document(criteria) = criteria else {
        if is_empty(criteria) {
            return Ok(());
        }
        return Err("Please provide websocket condition criteria as object.");
    };
    for value in criteria.values() {
        match value {
            Bson::Array(items) => {
                if items.iter().any(|item| matches!(item, Bson::Document(_) | Bson::Array(_))) {
                    return Err("Objects are not supported by array in websocket condition criteria.");
                }
            }
            Bson::Document(_) => return Err("Nested objects are not supported by websocket condition criteria."),
            _ => {}
        }
    }
    Ok(())
}

/// Runs `canUserConnectViaWSCode` of the event : what it answered (`executeCodeAndGetOutput`).
async fn can_connect(
    app: &Arc<App>,
    client: &Client,
    admin: &Document,
    ws_event: &Document,
    on_event: &Document,
) -> Outcome<Bson> {
    let req = request_of_code(client, on_event);
    let category = "WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE";
    let text = ws_event.get_str("canUserConnectViaWSCodeJS").unwrap_or_default().to_owned();
    let user_text = admin.get("_id").map(to_text).unwrap_or_default();
    let hash =
        ws_event.get_str("canUserConnectViaWSCodeJSHash").ok().filter(|hash| !hash.is_empty()).map(str::to_owned);
    let run = crate::code::CodeToRun {
        code: am_sandbox::Code {
            api_category: category.to_owned(),
            code: text.clone(),
            hash: Some(hash.unwrap_or_else(|| crate::code::hash_code(&format!("{user_text}{text}")))),
            source_map: ws_event.get_str("canUserConnectViaWSCodeMap").ok().map(str::to_owned),
            kind: None,
            name: None,
            source_file: None,
            do_not_return_on_output: false,
        },
        native: ws_event.get("runOnNativeProcess").cloned().unwrap_or(Bson::Undefined),
        language: crate::code::language_of(ws_event),
        runtime: crate::code::runtime_of(ws_event),
        separate: None,
    };
    let mut exchange = crate::code::Exchange {
        req,
        res: Document::new(),
        waited_ms: 0,
        as_is: false,
        quiet: false,
        ..crate::code::Exchange::default()
    };
    crate::code::run(app, category, admin, &[run], &mut exchange, CODE_TIMEOUT_MS).await?;
    Ok(exchange.res.get("output").cloned().unwrap_or(Bson::Undefined))
}

// ───────────────────────────────── keys ─────────────────────────────────

/// Keeps valid registrations in Redis, and listens on their keys (`setKeyInRedisAndSubscribeOnThatKey` with
/// `set`) : their channels first, so that nothing which is published once their keys are found is missed. Redis is
/// told of all the events of a message together. Gives them, and whether Redis took them.
async fn keep(
    app: &Arc<App>,
    client: &Arc<Client>,
    valid: &[Document],
    opened_by: Vec<Option<String>>,
) -> (Vec<Registered>, bool) {
    let mut registered = Vec::with_capacity(valid.len());
    let mut kept_by_redis: Vec<Entry> = Vec::new();
    let mut listeners = Vec::new();
    for (on_event, access) in valid.iter().zip(opened_by) {
        let (event, entry) = registration_of(app, client, on_event, access).await;
        if let (Some(kept), Some(entry)) = (&event.kept, entry) {
            let listener =
                Listener { client: Arc::downgrade(client), event: event.event_id, logged: event.what.is_of_apis() };
            // The channel is the key of the registration : the same text for both.
            listeners.push((Arc::clone(&kept.key), listener));
            kept_by_redis.push(entry);
        }
        registered.push(event);
    }
    app.ws_hub.listen_all(app, listeners).await;
    let entries: Vec<&Entry> = kept_by_redis.iter().collect();
    // What Redis did not take (it was busy, or away for a moment) is asked again a few times : the client is
    // told that it is registered, and an event nobody finds its registration for would never reach it. What it
    // still does not take is written again once it answers ([`super::watch::look`]).
    let mut kept = registry::keep(app, &entries, KEEP_SECONDS).await;
    for _ in 0..KEPT_AGAIN {
        if kept || !client.is_open() {
            break;
        }
        tokio::time::sleep(FORGOTTEN_AGAIN_AFTER).await;
        kept = registry::keep(app, &entries, KEEP_SECONDS).await;
    }
    if !kept && client.is_open() {
        tracing::error!(
            registrations = entries.len(),
            "registrations of a client of web socket events are not in Redis : they are written again once it answers"
        );
    }
    // The shapes of their conditions, for the APIs which are called here, and in the other processes. A shape this
    // process holds already ([`same_shape`]), for half of its life at least, is not said again : the other processes
    // heard it when it was said, or read it from Redis when they began to listen, and they read them all again every
    // five minutes (Redis keeps it alive above, with the registration). Said again for every client which
    // subscribed, it woke every process for each of them, the agent of every sandbox too : on 1 vCPU, 4 % fewer
    // clients a second subscribed (Linode, 2026-10-20).
    let mut told = Vec::new();
    for (key, shape) in entries.iter().filter_map(|entry| entry.shape.as_ref()) {
        let half = Duration::from_secs(KEEP_SECONDS / 2);
        if app
            .ws_shapes
            .held(key)
            .is_some_and(|(held, left)| left.is_none_or(|left| left >= half) && same_shape(&held, shape))
        {
            continue;
        }
        app.ws_shapes.set(key, shape, KEEP_SECONDS as i64);
        told.push((
            SHAPES_CHANNEL.to_owned(),
            shapes_event(app, "ADD_KEY_WS", doc! { "key": key, "value": shape, "ttl": KEEP_SECONDS as i64 }),
        ));
    }
    registry::publish(app, &told).await;
    (registered, kept)
}

/// Whether two shapes of one key find the same clients : the same, the values of their criteria aside. The clients
/// are found with the values of the rows, for the keys of the criteria in their order ([`super::notify::trigger`]) :
/// every client which waits for another status has the same shape as the first one.
fn same_shape(held: &str, said: &str) -> bool {
    /// The shape with every value of its criteria an empty text, written again.
    fn blanked(shape: &str) -> Option<String> {
        let Ok(Bson::Document(mut shape)) = am_value::json::parse(shape) else { return None };
        if let Ok(criteria) =
            shape.get_document_mut("condition").and_then(|condition| condition.get_document_mut("criteria"))
        {
            for (_, value) in criteria.iter_mut() {
                *value = Bson::String(String::new());
            }
        }
        Some(keys::js_json(&Bson::Document(shape)))
    }
    held == said || blanked(held).is_some_and(|held| blanked(said).is_some_and(|said| held == said))
}

/// A valid registration as the process keeps it, and as Redis keeps it when its account is there.
async fn registration_of(
    app: &App,
    client: &Client,
    on_event: &Document,
    access: Option<String>,
) -> (Registered, Option<Entry>) {
    let api_path = on_event.get("apiPath").cloned().unwrap_or(Bson::Undefined);
    let texts = &app.ws_clients.texts;
    let mut registered = Registered {
        // The id `register` gave it.
        event_id: on_event.get_str("eventId").ok().and_then(|id| ObjectId::parse_str(id).ok()).unwrap_or_default(),
        what: What::of(on_event.get_str("eventType").unwrap_or_default()),
        access: access.map(|access| texts.of(&access)),
        ws_event: on_event.get_object_id("wsEventId").ok(),
        kept: None,
    };
    let filter = doc! { "apiPath": api_path, "active": true };
    let Ok(Some(admin)) = find_one(app, Model::Users, &filter).await else {
        tracing::info!("Admin user not found.");
        return (registered, None);
    };
    let user = admin.get("_id").map(to_text).unwrap_or_default();
    let entry = entry_of(&user, &client.guid(), on_event);
    // A condition without values is the one of every client which waits without one : one text for all of them. What
    // is kept of a local client says who it is : its own.
    let shared = is_empty(&criteria_of(on_event)) && registered.what != What::LocalClientSync;
    registered.kept = entry.clone().map(|entry| Kept::of(texts, entry, shared));
    (registered, entry)
}

/// A registration as Redis keeps it (`getRedisKeyWS`) : its key, what is kept under it, the list its client is
/// found in, and the shape of its condition. `None` for an event of no kind : it has no key, and nothing is ever
/// published for it.
pub(super) fn entry_of(user: &str, guid: &str, on_event: &Document) -> Option<Entry> {
    let event_id = on_event.get_str("eventId").unwrap_or_default();
    let criteria = criteria_of(on_event);
    let without = keys::without_values(&criteria);
    let without = if is_truthy(&without) { without } else { Bson::Document(Document::new()) };
    let with_values = if is_truthy(&criteria) { criteria } else { Bson::Document(Document::new()) };
    let (without, with_values) = (keys::hash(&without), keys::hash(&with_values));
    let event = Event::of(on_event);
    let condition = on_event
        .get("condition")
        .filter(|condition| is_truthy(condition))
        .cloned()
        .unwrap_or_else(|| Bson::Document(Document::new()));
    let mut kept = doc! {
        "condition": condition.clone(),
        "select": on_event.get("select").filter(|select| is_truthy(select)).cloned().unwrap_or_else(|| Bson::Document(Document::new())),
        "getEventData": on_event.get("getEventData").filter(|wanted| is_truthy(wanted)).cloned().unwrap_or(Bson::Boolean(false)),
    };
    // Who the client of the event of an API of a table is : what it is told of an answer goes by it ([`crate::instance::heard`]).
    if event.kind == "INSTANCES"
        && let Ok(who) = on_event.get_document(keys::WHO)
    {
        kept.insert(keys::WHO, who.clone());
    }
    let value = keys::js_json(&Bson::Document(kept));
    match event.kind.as_str() {
        // The local clients of an account are found in the list of the account, and so are the tabs of its panel :
        // nothing asks for the shapes of their conditions. What is kept of a local client says who it is
        // ([`super::local_client::presence_of`]) : the panel and the other local clients of the account list it.
        "LOCAL_CLIENT_SYNC_EVENTS" => {
            let mut kept = match am_value::json::parse(&value) {
                Ok(Bson::Document(kept)) => kept,
                _ => Document::new(),
            };
            kept.insert("wsClientId", guid);
            if let Ok(presence) = on_event.get_document("localClient") {
                kept.insert("localClient", presence.clone());
            }
            let value = keys::js_json(&Bson::Document(kept));
            Some(Entry::listed_under(&registry::local_clients_prefix(user), guid, value))
        }
        "BROWSER_CLIENT_SYNC_EVENTS" => {
            let value = match (on_event.get_str("person"), am_value::json::parse(&value)) {
                (Ok(person), Ok(Bson::Document(mut kept))) if !person.is_empty() => {
                    kept.insert(registry::PERSON_OF_TAB, person);
                    keys::js_json(&Bson::Document(kept))
                }
                _ => value,
            };
            Some(Entry::listed_under(&registry::tabs_prefix(user), guid, value))
        }
        _ => {
            let prefix = keys::key(CLIENTS, user, &event, &without, &with_values, "", "");
            if prefix.is_empty() {
                return None;
            }
            let mut entry = Entry::listed_under(&prefix, &format!("{guid}:{event_id}"), value);
            let shape = keys::js_json(&Bson::Document(doc! { "condition": condition }));
            entry.shape = Some((keys::key(CONDITIONS, user, &event, &without, "", "", ""), shape));
            Some(entry)
        }
    }
}

/// The id an event of WebSocket Events goes by in the logs and the groups (`generateFieldsForWebSocketEvent`) :
/// `Custom APIs:getOrders`. `None` for an event of a custom API which is not there any more.
pub(crate) async fn id_of_event(app: &App, event: &Document, user: ObjectId) -> Option<String> {
    let text = |name: &str| match event.get(name) {
        None | Some(Bson::Undefined) => "undefined".to_owned(),
        Some(value) => to_text(value),
    };
    let api_name = |id: &str| crate::consts::api_name_of_id(id).unwrap_or("undefined").to_owned();
    Some(match event.get_str("apiCategory").unwrap_or_default() {
        "INSTANCES" => {
            let filter = doc! { "name": event.get("instanceName").cloned().unwrap_or(Bson::Undefined), "user": user };
            let instance = find_one(app, Model::Instances, &filter).await.ok().flatten();
            let name = instance
                .and_then(|instance| instance.get("name").filter(|name| is_truthy(name)).map(to_text))
                .unwrap_or_else(|| text("instanceName"));
            format!(
                "Instance APIs:{name}:{}:{}:{}",
                text("databaseName"),
                text("collectionName"),
                api_name(&text("instanceApiName"))
            )
        }
        "CUSTOM_APIS" => {
            let filter = doc! { "name": event.get("customApiName").cloned().unwrap_or(Bson::Undefined), "user": event.get("user").cloned().unwrap_or(Bson::Undefined) };
            let custom = find_one(app, Model::CustomApis, &filter).await.ok().flatten()?;
            let name =
                custom.get("name").filter(|name| is_truthy(name)).map(to_text).unwrap_or_else(|| text("customApiName"));
            format!("Custom APIs:{name}")
        }
        "SYSTEM_APIS" => format!("System APIs:{}", api_name(&text("systemApiName"))),
        "WEB_SOCKET_EVENT" => format!("WebSocket Events:{}", text("name")),
        _ => return None,
    })
}

impl Client {
    /// The account of the client, for the messages of the local client.
    pub(crate) fn user(&self) -> Option<&Arc<Document>> {
        self.account()
    }

    /// What the token of the person of a tab of the admin panel says.
    pub(crate) fn person(&self) -> Option<&Document> {
        self.validated.person.as_deref()
    }

    /// Notes a run of the test cases the client started : it stops when the client goes.
    pub(crate) fn started_run(&self, run: &str) {
        self.runs.lock().push(run.to_owned());
    }

    /// The run ended.
    pub(crate) fn ended_run(&self, run: &str) {
        self.runs.lock().retain(|known| known != run);
    }
}

/// The clients on an installation of its own : who may connect, what each kind may ask, what the groups open,
/// what is told, and what happens when what a client proved changes.
#[cfg(test)]
#[path = "server_tests.rs"]
mod on_an_installation;

/// What the clients of the events of a table are told, on every kind of database.
#[cfg(test)]
#[path = "heard_live_tests.rs"]
mod on_every_database;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A client of a kind as [`open`] makes one, with what it is sent : of an account `shop`, with these groups when
    /// it is an API user.
    pub(in crate::ws) fn client_of(kind: Kind, groups: Vec<Document>) -> (Arc<Client>, Frames) {
        client_with(1, kind, groups, None)
    }

    /// The same, with its number among the clients of a process, and when the first of its tokens runs out.
    fn client_with(id: u64, kind: Kind, groups: Vec<Document>, ends: Option<End>) -> (Arc<Client>, Frames) {
        let (outbox, frames) = Outbox::new();
        let groups: Vec<Arc<Document>> = groups.into_iter().map(Arc::new).collect();
        let validated = Validated {
            kind,
            api_user: (kind == Kind::ApiUser).then(|| Arc::new(doc! { "username": "app" })),
            am_user: Some(Arc::new(
                doc! { "_id": ObjectId::new(), "apiPath": "shop", "userType": "ADMIN", "active": true },
            )),
            names_groups: !groups.is_empty(),
            ends,
            ..Validated::default()
        };
        (Arc::new(made(id, outbox, validated, groups, "", Document::new())), frames)
    }

    /// A client as [`open`] makes one of what the checks of its tokens found : its number, who it proved to be, the
    /// groups of its API user, the query it came with and what its tokens said.
    pub(super) fn made(
        id: u64,
        outbox: Outbox,
        validated: Validated,
        groups: Vec<Arc<Document>>,
        query: &str,
        auth: Document,
    ) -> Client {
        Client {
            id,
            guid: Clients::default().guid_of(id),
            query: Box::from(query),
            outbox,
            open: AtomicBool::new(true),
            of_table: auth.contains_key("authAMDB"),
            groups: parking_lot::RwLock::new(Arc::from(groups)),
            validated,
            auth: Auth::of(auth),
            events: parking_lot::Mutex::new(Vec::new()),
            runs: parking_lot::Mutex::new(Vec::new()),
            busy: tokio::sync::Semaphore::new(AT_THE_SAME_TIME),
            turns: Arc::new(tokio::sync::Semaphore::new(OF_AN_ACCOUNT_AT_THE_SAME_TIME)),
        }
    }

    /// A client of a kind of the account `account` : with this API user when it is one, this person when it is a tab of
    /// the panel. Its number is `id`.
    pub(crate) fn client_for(id: u64, kind: Kind, account: Document, who: Document) -> (Arc<Client>, Frames) {
        let (outbox, frames) = Outbox::new();
        let validated = Validated {
            kind,
            api_user: (kind == Kind::ApiUser).then(|| Arc::new(who.clone())),
            person: (kind == Kind::Browser).then(|| Box::new(who)),
            am_user: Some(Arc::new(account)),
            ..Validated::default()
        };
        let client = made(id, outbox, validated, Vec::new(), "x-am-authorization=token", Document::new());
        (Arc::new(client), frames)
    }

    /// The client is one of the clients connected to the process of `app`.
    pub(crate) fn connect(app: &App, client: &Arc<Client>) {
        app.ws_clients.list.lock().insert(client.id, Arc::clone(client));
    }

    /// The client is not connected to the process of `app` any more : its socket closed.
    pub(crate) fn disconnect(app: &App, client: &Client) {
        app.ws_clients.list.lock().remove(&client.id);
    }

    /// Notes a registration of a client, as [`register`] keeps one which has no key : its id.
    pub(in crate::ws) fn registers(client: &Client, kind: &str, ws_event: Option<ObjectId>) -> ObjectId {
        let event_id = ObjectId::new();
        client.events.lock().push(Registered { event_id, what: What::of(kind), access: None, ws_event, kept: None });
        event_id
    }

    /// What a client was sent so far.
    pub(in crate::ws) fn sent(frames: &mut Frames) -> Vec<Frame> {
        let mut sent = Vec::new();
        while let Some(frame) = frames.try_recv() {
            sent.push(frame);
        }
        sent
    }

    /// The messages a client was sent so far, read as JSON.
    pub(super) fn messages(frames: &mut Frames) -> Vec<Document> {
        sent(frames)
            .into_iter()
            .map(|frame| match frame {
                Frame::Text(text) => match am_value::json::parse(&text) {
                    Ok(Bson::Document(message)) => message,
                    other => panic!("no JSON object : {other:?} of {text}"),
                },
                Frame::Shared(bytes) => {
                    let text = std::str::from_utf8(&bytes).expect("UTF-8");
                    match am_value::json::parse(text) {
                        Ok(Bson::Document(message)) => message,
                        other => panic!("no JSON object : {other:?} of {text}"),
                    }
                }
                other => panic!("no message : {other:?}"),
            })
            .collect()
    }

    /// The first error of a message : its code and what it says.
    pub(super) fn error_of(message: &Document) -> (Option<i32>, String) {
        let first = message.get_array("errors").ok().and_then(|errors| errors.first()).cloned().unwrap_or(Bson::Null);
        match first {
            Bson::Document(error) => {
                (error.get_i32("code").ok(), error.get_str("message").unwrap_or_default().to_owned())
            }
            Bson::String(text) => (None, text),
            _ => (None, String::new()),
        }
    }

    fn all_events() -> Document {
        doc! { "name": "everything", "apisRegex": { "allWebSocketEvents": true } }
    }

    fn named_events(names: &[&str]) -> Document {
        doc! { "name": "some", "apisRegex": { "allWebSocketEvents": false }, "queryParams": { "webSocketEventNames": names.iter().map(|name| Bson::String((*name).to_owned())).collect::<Vec<_>>() } }
    }

    #[test]
    fn what_a_client_which_waits_holds_is_small() {
        // A server holds one of each for every client which waits, and a registration for every event it waits for :
        // were they to grow, every client of a server which holds a million of them would. (A client was 560 bytes
        // and a registration 328, next to the texts they held.)
        let (client, registered) = (std::mem::size_of::<Client>(), std::mem::size_of::<Registered>());
        assert!(client <= 376, "{client} bytes for a client");
        assert!(registered <= 128, "{registered} bytes for a registration");
        assert!(std::mem::size_of::<Outbox>() <= 16);
    }

    #[test]
    fn conditions_are_flat() {
        assert_eq!(check_condition(&Bson::Document(doc! { "a": 1, "b": ["x", 2] })), Ok(()));
        assert_eq!(check_condition(&Bson::Int32(5)), Ok(()));
        assert_eq!(check_condition(&Bson::Document(Document::new())), Ok(()));
        assert_eq!(check_condition(&Bson::Undefined), Ok(()));
        assert_eq!(
            check_condition(&Bson::Array(Vec::new())),
            Err("Array is not supported in websocket condition criteria.")
        );
        assert_eq!(
            check_condition(&Bson::String("x".to_owned())),
            Err("Please provide websocket condition criteria as object.")
        );
        assert_eq!(
            check_condition(&Bson::Document(doc! { "a": { "b": 1 } })),
            Err("Nested objects are not supported by websocket condition criteria.")
        );
        assert_eq!(
            check_condition(&Bson::Document(doc! { "a": [{ "b": 1 }] })),
            Err("Objects are not supported by array in websocket condition criteria.")
        );
        assert_eq!(
            check_condition(&Bson::Document(doc! { "a": [[1]] })),
            Err("Objects are not supported by array in websocket condition criteria.")
        );
    }

    #[test]
    fn query_values_are_texts_as_javascript_writes_them() {
        assert_eq!(
            js_string(&Bson::Array(vec![Bson::String("a".to_owned()), Bson::Null, Bson::String("b".to_owned())])),
            "a,,b"
        );
        assert_eq!(
            js_string(&Bson::Array(vec![
                Bson::Undefined,
                Bson::Array(vec![Bson::String("x".to_owned()), Bson::String("y".to_owned())])
            ])),
            ",x,y"
        );
        assert_eq!(js_string(&Bson::Document(doc! { "a": 1 })), "[object Object]");
        assert_eq!(js_string(&Bson::String("plain".to_owned())), "plain");
    }

    #[test]
    fn the_types_of_values_as_javascript_names_them() {
        assert_eq!(js_type_of(&Bson::String(String::new())), "string");
        assert_eq!(js_type_of(&Bson::Boolean(false)), "boolean");
        for number in [Bson::Int32(1), Bson::Int64(1), Bson::Double(1.5)] {
            assert_eq!(js_type_of(&number), "number");
        }
        assert_eq!(js_type_of(&Bson::Undefined), "undefined");
        for object in [Bson::Null, Bson::Array(Vec::new()), Bson::Document(Document::new())] {
            assert_eq!(js_type_of(&object), "object");
        }
    }

    #[test]
    fn a_token_which_says_nothing_is_empty() {
        for empty in [
            Bson::Document(Document::new()),
            Bson::Array(Vec::new()),
            Bson::Null,
            Bson::Undefined,
            Bson::String(String::new()),
            Bson::Int32(0),
            Bson::Boolean(false),
        ] {
            assert!(is_empty_object(&empty), "{empty:?}");
        }
        for something in [
            Bson::Document(doc! { "sub": "1" }),
            Bson::Array(vec![Bson::Int32(1)]),
            Bson::String("x".to_owned()),
            Bson::Int32(1),
        ] {
            assert!(!is_empty_object(&something), "{something:?}");
        }
    }

    #[test]
    fn a_token_and_a_path_are_texts_of_the_query() {
        let query = doc! { "x-am-authorization": "token", "twice": ["a", "b"], "object": { "$ne": "x" }, "empty": "", "user-path": "shop" };
        assert_eq!(token_in(&query, "x-am-authorization"), "token");
        // A token sent twice, or with brackets, is no token.
        assert_eq!(token_in(&query, "twice"), "");
        assert_eq!(token_in(&query, "object"), "");
        assert_eq!(token_in(&query, "missing"), "");
        assert_eq!(path_in(&query), Some("shop"));
        // `user-path[$ne]=x`, `user-path=a&user-path=b`, `user-path=` : no account is named.
        assert_eq!(path_in(&crate::ws::qs::parse("user-path[$ne]=x")), None);
        assert_eq!(path_in(&crate::ws::qs::parse("user-path[$regex]=.*")), None);
        assert_eq!(path_in(&crate::ws::qs::parse("user-path=a&user-path=b")), None);
        assert_eq!(path_in(&crate::ws::qs::parse("user-path[]=a")), None);
        assert_eq!(path_in(&crate::ws::qs::parse("user-path=")), None);
        assert_eq!(path_in(&crate::ws::qs::parse("other=1")), None);
        assert_eq!(path_in(&crate::ws::qs::parse("user-path=shop")), Some("shop"));
    }

    #[test]
    fn secrets_are_the_same_only_as_a_whole() {
        assert!(same_secret("the-sync-token", "the-sync-token"));
        assert!(!same_secret("the-sync-tokeN", "the-sync-token"));
        assert!(!same_secret("the-sync-toke", "the-sync-token"));
        assert!(!same_secret("the-sync-token ", "the-sync-token"));
        assert!(!same_secret("", "the-sync-token"));
        // A secret which is not there is the same as nothing, not even as nothing.
        assert!(!same_secret("", ""));
        assert!(!same_secret("x", ""));
    }

    #[test]
    fn errors_are_sent_as_the_node_backend_sends_them() {
        assert_eq!(said("no"), Bson::Document(doc! { "message": "no" }));
        assert_eq!(
            thrown_error("TypeError", "it broke"),
            Bson::Document(doc! { "stack": "TypeError: it broke", "message": "it broke" })
        );
        let listed = errors_of(Thrown::Errors(vec![doc! { "code": 400, "message": "a" }, doc! { "message": "b" }]));
        assert_eq!(
            listed,
            vec![Bson::Document(doc! { "code": 400, "message": "a" }), Bson::Document(doc! { "message": "b" })]
        );
        assert_eq!(errors_of(Thrown::exception("it broke")), vec![thrown_error("Error", "it broke")]);
        assert_eq!(
            errors_of(Thrown::NotDone("x")),
            vec![thrown_error("Error", "This server does not check this yet : x.")]
        );
    }

    #[test]
    fn the_criteria_of_an_event() {
        assert_eq!(criteria_of(&doc! { "condition": { "criteria": { "a": 1 } } }), Bson::Document(doc! { "a": 1 }));
        assert_eq!(criteria_of(&doc! { "condition": {} }), Bson::Undefined);
        // A condition which is a list, or is not there, has no criteria.
        assert_eq!(criteria_of(&doc! { "condition": [1] }), Bson::Document(Document::new()));
        assert_eq!(criteria_of(&Document::new()), Bson::Document(Document::new()));
    }

    #[test]
    fn what_is_sent_waits_in_order_until_it_is_too_much() {
        let (outbox, mut frames) = Outbox::new();
        outbox.text("one".to_owned());
        outbox.text("three".to_owned());
        assert_eq!(outbox.wire.waiting().load(Ordering::Relaxed), 8);
        assert_eq!(sent(&mut frames), [Frame::Text("one".to_owned()), Frame::Text("three".to_owned())]);
        // What was written does not wait any more ; more than waits is none.
        outbox.written(3);
        assert_eq!(outbox.wire.waiting().load(Ordering::Relaxed), 5);
        outbox.written(100);
        assert_eq!(outbox.wire.waiting().load(Ordering::Relaxed), 0);

        // A client which left too much unread is told nothing more, until it read.
        outbox.wire.waiting().store(MOST_WAITING + 1, Ordering::Relaxed);
        outbox.text("skipped".to_owned());
        assert_eq!(sent(&mut frames), []);
        assert_eq!(outbox.wire.waiting().load(Ordering::Relaxed), MOST_WAITING + 1);
        outbox.written(1);
        outbox.text("told again".to_owned());
        assert_eq!(sent(&mut frames), [Frame::Text("told again".to_owned())]);
        // The ends of a connection are not messages : they go whatever waits.
        outbox.wire.waiting().store(MOST_WAITING + 1, Ordering::Relaxed);
        outbox.close();
        outbox.going_away();
        assert_eq!(sent(&mut frames), [Frame::Close, Frame::GoingAway]);

        // A socket which is gone takes nothing : nothing waits for it.
        let (outbox, frames) = Outbox::new();
        drop(frames);
        outbox.text("for nobody".to_owned());
        assert_eq!(outbox.wire.waiting().load(Ordering::Relaxed), 0);
        outbox.close();
    }

    #[test]
    fn a_shared_message_is_one_text_for_every_client_and_counts_for_each() {
        let text = bytes::Bytes::from(r#"{"type":"NOTIFICATION"}"#.to_owned());
        let (first, mut first_frames) = Outbox::new();
        let (second, mut second_frames) = Outbox::new();
        first.shared(&text);
        second.shared(&text);
        // Each client waits for all of it, and is given the same bytes : nothing was copied.
        assert_eq!(first.wire.waiting().load(Ordering::Relaxed), text.len());
        assert_eq!(second.wire.waiting().load(Ordering::Relaxed), text.len());
        let (told_first, told_second) = (sent(&mut first_frames), sent(&mut second_frames));
        match (&told_first[..], &told_second[..]) {
            ([Frame::Shared(one)], [Frame::Shared(other)]) => {
                assert_eq!(one, &text);
                assert_eq!(one.as_ptr(), text.as_ptr());
                assert_eq!(other.as_ptr(), text.as_ptr());
            }
            told => panic!("not one shared message each : {told:?}"),
        }
        // Text and shared messages keep their order, and a client which left too much unread is skipped either way.
        first.text("after".to_owned());
        first.shared(&text);
        assert_eq!(sent(&mut first_frames), [Frame::Text("after".to_owned()), Frame::Shared(text.clone())]);
        first.wire.waiting().store(MOST_WAITING + 1, Ordering::Relaxed);
        first.shared(&text);
        assert_eq!(sent(&mut first_frames), []);
        // A socket which is gone takes nothing : nothing waits for it.
        drop(second_frames);
        second.written(text.len());
        second.shared(&text);
        assert_eq!(second.wire.waiting().load(Ordering::Relaxed), 0);
    }

    #[test]
    fn a_client_is_sent_shared_messages_while_it_is_connected() {
        let (client, mut frames) = client_of(Kind::ApiUser, Vec::new());
        let text = bytes::Bytes::from_static(br#"{"type":"NOTIFICATION","response":{"eventId":"e1"}}"#);
        client.notify(&text, true);
        assert_eq!(messages(&mut frames), [doc! { "type": "NOTIFICATION", "response": { "eventId": "e1" } }]);
        // Left to the task of the socket, it is sent all the same.
        client.notify(&text, false);
        assert_eq!(sent(&mut frames), [Frame::Shared(text.clone())]);
        client.open.store(false, Ordering::Relaxed);
        client.notify(&text, true);
        assert_eq!(sent(&mut frames), []);
    }

    #[test]
    fn a_client_is_sent_messages_while_it_is_connected() {
        let (client, mut frames) = client_of(Kind::ApiUser, Vec::new());
        assert!(client.is_open());
        client.send("text".to_owned());
        client.send_document(&doc! { "type": "CONNECTED", "response": { "connected": true }, "gone": Bson::Undefined });
        assert_eq!(
            sent(&mut frames),
            [
                Frame::Text("text".to_owned()),
                Frame::Text(r#"{"type":"CONNECTED","response":{"connected":true}}"#.to_owned())
            ]
        );
        client.open.store(false, Ordering::Relaxed);
        assert!(!client.is_open());
        client.send("too late".to_owned());
        assert_eq!(sent(&mut frames), []);
    }

    #[test]
    fn what_a_client_may_send_follows_from_its_kind() {
        assert_eq!(Kind::default(), Kind::ApiUser);
        let of = |kind: Kind| client_of(kind, Vec::new()).0;
        assert_eq!(of(Kind::ApiUser).kind(), Kind::ApiUser);
        assert_eq!(of(Kind::ApiUser).most_received(), MOST_RECEIVED_OF_EVENTS);
        assert_eq!(of(Kind::Browser).most_received(), MOST_RECEIVED_OF_EVENTS);
        assert_eq!(of(Kind::LocalClient).most_received(), MOST_RECEIVED);
        const { assert!(MOST_RECEIVED_REFUSED < MOST_RECEIVED_OF_EVENTS && MOST_RECEIVED_OF_EVENTS < MOST_RECEIVED) };
        assert_eq!(of(Kind::LocalClient).registrations(), 0);
        assert_eq!(of(Kind::Browser).user().and_then(|user| user.get_str("apiPath").ok()), Some("shop"));
    }

    #[test]
    fn the_groups_of_an_api_user_open_events() {
        let groups = |list: Vec<Document>| list.into_iter().map(Arc::new).collect::<Vec<_>>();
        let orders = "WebSocket Events:orders";
        assert!(opened_by_groups(&groups(vec![all_events()]), orders));
        assert!(opened_by_groups(&groups(vec![named_events(&[orders])]), orders));
        assert!(opened_by_groups(
            &groups(vec![named_events(&["Custom APIs:x"]), named_events(&["WebSocket Events:payments", orders])]),
            orders
        ));
        // No group, a group which names other events, a group which says nothing : not open.
        assert!(!opened_by_groups(&[], orders));
        assert!(!opened_by_groups(
            &groups(vec![named_events(&[
                "WebSocket Events:payments",
                "WebSocket Events:orders-archive",
                "Custom APIs:orders"
            ])]),
            orders
        ));
        assert!(!opened_by_groups(&groups(vec![doc! { "name": "empty" }]), orders));
        assert!(!opened_by_groups(
            &groups(vec![
                doc! { "apisRegex": { "allWebSocketEvents": false, "allCustomApis": true }, "queryParams": { "customApiNames": [orders] } }
            ]),
            orders
        ));
        // A name is a text : a number which prints the same is not it.
        assert!(!opened_by_groups(&groups(vec![doc! { "queryParams": { "webSocketEventNames": [5] } }]), "5"));
        // One group which opens every event is enough, whatever the others name.
        assert!(opened_by_groups(&groups(vec![named_events(&[]), all_events()]), orders));

        // The groups are the ones of an API user : a client which is none has no events of APIs.
        let (api_user, _frames) = client_of(Kind::ApiUser, vec![all_events()]);
        assert!(may_register(&api_user, orders));
        let (without, _frames) = client_of(Kind::ApiUser, Vec::new());
        assert!(!may_register(&without, orders));
        for kind in [Kind::LocalClient, Kind::Browser] {
            let (client, _frames) = client_of(kind, vec![all_events()]);
            assert!(!may_register(&client, orders), "{kind:?}");
        }
        // The groups as they are now decide.
        *api_user.groups.write() = Arc::from([]);
        assert!(!may_register(&api_user, orders));
    }

    #[test]
    fn the_code_of_an_event_is_shown_who_asks() {
        // An API user with its groups as they are now, then what the tokens of the providers said.
        let (client, _frames) = client_of(Kind::ApiUser, vec![all_events()]);
        assert_eq!(client.auth(), doc! { "authAMUser": { "username": "app", "groupsDB": [all_events()] } });
        *client.groups.write() = Arc::from([Arc::new(named_events(&["WebSocket Events:orders"]))]);
        assert_eq!(
            client.auth(),
            doc! { "authAMUser": { "username": "app", "groupsDB": [named_events(&["WebSocket Events:orders"])] } }
        );
        // An API user which names no group is shown without groups.
        let (alone, _frames) = client_of(Kind::ApiUser, Vec::new());
        assert_eq!(alone.auth(), doc! { "authAMUser": { "username": "app" } });
        // A client which is no API user has none to show.
        let (tab, _frames) = client_of(Kind::Browser, Vec::new());
        assert_eq!(tab.auth(), Document::new());
        // What a provider said comes after the API user.
        let (outbox, _frames) = Outbox::new();
        let mut validated = client.validated.clone();
        validated.names_groups = false;
        let said = doc! { "authAMDB": { "name": "Ada", "age": 36, "since": bson::DateTime::from_millis(5), "tags": ["a", Bson::Null] } };
        let with_provider = made(2, outbox, validated, Vec::new(), "", said.clone());
        assert_eq!(with_provider.auth().keys().map(String::as_str).collect::<Vec<_>>(), ["authAMUser", "authAMDB"]);
        // It is kept the way a database keeps a document, and read as it was said.
        assert!(matches!(with_provider.auth, Some(Auth::Packed(_))) && with_provider.of_table);
        assert_eq!(with_provider.auth().get("authAMDB"), said.get("authAMDB"));
        // A client whose tokens said nothing keeps nothing ; what can not be kept that way is kept as it is.
        assert!(Auth::of(Document::new()).is_none());
        let odd = doc! { "a\0b": 1 };
        assert!(matches!(Auth::of(odd.clone()), Some(Auth::Whole(_))));
        assert_eq!(Auth::of(odd.clone()).map(|auth| auth.document()), Some(odd));
    }

    #[tokio::test]
    async fn the_tokens_of_the_secret_of_the_root_user_are_the_ones_whose_signature_is_looked_at() {
        let (app, _root) = crate::testing::app().await;
        let signed = |secret: &str| {
            let now = bson::DateTime::now().timestamp_millis() / 1000;
            am_crypto::jwt::sign(
                &serde_json::Map::new(),
                secret.as_bytes(),
                &crate::sites::users::sign_options(&app, 3600.0),
                now,
            )
            .expect("signed")
        };
        // The query of a client is kept as the text it came as.
        let client = |kind: Kind, query: Document, auth: Document| {
            let (outbox, _frames) = Outbox::new();
            let query: Vec<String> = query.iter().map(|(name, value)| format!("{name}={}", to_text(value))).collect();
            made(1, outbox, Validated { kind, ..Validated::default() }, Vec::new(), &query.join("&"), auth)
        };
        let (before, now) = (signed("the secret before"), signed("the secret now"));

        // The token of an API user.
        let api_user = client(Kind::ApiUser, doc! { "x-am-authorization": before.as_str() }, Document::new());
        assert_eq!(api_user.not_signed_with(&app, "the secret before"), None);
        assert_eq!(api_user.not_signed_with(&app, "the secret now"), Some("x-am-authorization"));
        // The token of a user of a table it proved too : each of the two has to be one of the secret.
        let of_table = doc! { "authAMDB": { "name": "Ada" } };
        let both = client(
            Kind::ApiUser,
            doc! { "x-am-authorization": now.as_str(), "x-am-user-authorization": before.as_str() },
            of_table.clone(),
        );
        assert_eq!(both.not_signed_with(&app, "the secret now"), Some("x-am-user-authorization"));
        assert_eq!(both.not_signed_with(&app, "the secret before"), Some("x-am-authorization"));
        let both = client(
            Kind::ApiUser,
            doc! { "x-am-authorization": now.as_str(), "x-am-user-authorization": now.as_str() },
            of_table,
        );
        assert_eq!(both.not_signed_with(&app, "the secret now"), None);
        // A token of a user of a table which was sent and never asked for proved nothing : it is not looked at. Nor
        // are the tokens of the other providers, which their own keys sign.
        let more = doc! { "x-am-authorization": now.as_str(), "x-am-user-authorization": "not-a-token", "x-custom-authorization": before.as_str() };
        let not_proved = client(Kind::ApiUser, more, doc! { "authCustom": { "name": "Ada" } });
        assert_eq!(not_proved.not_signed_with(&app, "the secret now"), None);
        // The sync token of a local client and the token of a person of the panel are none of that secret.
        for kind in [Kind::LocalClient, Kind::Browser] {
            let other = client(
                kind,
                doc! { "authorization": before.as_str(), "x-am-authorization": before.as_str() },
                Document::new(),
            );
            assert_eq!(other.not_signed_with(&app, "the secret now"), None, "{kind:?}");
        }
        assert_eq!(
            signed_before("x-am-authorization"),
            doc! { "code": 401, "message": "The secret the token of 'x-am-authorization' is signed with changed : connect again with a new token." }
        );
    }

    #[test]
    fn a_provider_whose_token_was_right_is_noted_once() {
        let mut check = Check::default();
        check.noted(&doc! { "name": "Customers", "generatorType": "DB_TOKEN_GENERATOR" });
        check.noted(&doc! { "name": "Staff" });
        check.noted(&doc! { "name": "Customers" });
        // A provider without a name is none an event could ask for.
        check.noted(&doc! { "name": "" });
        check.noted(&doc! { "generatorType": "AWS" });
        assert_eq!(check.providers, [Box::from("Customers"), Box::from("Staff")]);
    }

    #[test]
    fn a_client_is_connected_until_the_first_of_its_tokens_runs_out() {
        let mut check = Check::default();
        // A token which says no end has none.
        check.ends("x-am-authorization", None);
        assert_eq!(check.validated.ends, None);
        check.ends("x-am-authorization", Some(2_000_000_000.0));
        assert_eq!(check.validated.ends, Some(End { at: 2_000_000_000_000, token: "x-am-authorization" }));
        // The token of a provider which runs out before it, one which runs out after it, one which says no end.
        check.ends("x-google-authorization", Some(1_999_996_700.0));
        check.ends("x-am-user-authorization", Some(2_000_003_600.0));
        check.ends("x-custom-authorization", None);
        let first = Some(End { at: 1_999_996_700_000, token: "x-google-authorization" });
        assert_eq!(check.validated.ends, first);
        // What is no moment is no end.
        for no_moment in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            check.ends("x-aws-authorization", Some(no_moment));
        }
        assert_eq!(check.validated.ends, first);
        // A part of a millisecond is a whole one : the client is not closed before its token runs out.
        let mut check = Check::default();
        check.ends("authorization", Some(1.000_1));
        assert_eq!(check.validated.ends, Some(End { at: 1001, token: "authorization" }));

        // A token of API Maker's own says its end in `exp`, a number of seconds, or says none.
        assert_eq!(end_of(&doc! { "exp": 2_000_000_000_i64, "iat": 1_999_996_400_i64 }), Some(2_000_000_000.0));
        assert_eq!(end_of(&doc! { "exp": 2_000_000_000.5 }), Some(2_000_000_000.5));
        assert_eq!(end_of(&doc! { "iat": 1_999_996_400_i64 }), None);
        assert_eq!(end_of(&doc! { "exp": "2000000000" }), None);
    }

    #[tokio::test]
    async fn the_clients_whose_token_ran_out_are_told_and_closed() {
        let (app, _root) = crate::testing::app().await;
        let now = crate::instance::now_millis();
        let connected = |id: u64, kind: Kind, ends: Option<End>| {
            let (client, frames) = client_with(id, kind, Vec::new(), ends);
            app.ws_clients.list.lock().insert(id, Arc::clone(&client));
            if let Some(end) = ends {
                app.ws_clients.ends_at(end, id);
            }
            (client, frames)
        };
        let (api_user, mut api_user_frames) =
            connected(1, Kind::ApiUser, Some(End { at: now - 1, token: "x-am-authorization" }));
        let (of_provider, mut of_provider_frames) =
            connected(2, Kind::ApiUser, Some(End { at: now - 60_000, token: "x-google-authorization" }));
        let (tab, mut tab_frames) = connected(3, Kind::Browser, Some(End { at: now, token: "authorization" }));
        let (later, mut later_frames) =
            connected(4, Kind::ApiUser, Some(End { at: now + 60_000, token: "x-am-authorization" }));
        let (local, mut local_frames) = connected(5, Kind::LocalClient, None);
        assert_eq!((app.ws_clients.count(), app.ws_clients.ending()), (5, 4));

        // Each is told which token ran out, and closed as a client whose token does not let it in.
        let next = run_out(&app).await.expect("a token which runs out later");
        assert!(next > Duration::from_secs(50) && next <= Duration::from_secs(60), "{next:?}");
        let told = |token: &str| {
            let message = format!(
                r#"{{"type":"TOKEN_VALIDATION","errors":[{{"code":401,"message":"The token of '{token}' expired : connect again with a new token."}}]}}"#
            );
            [Frame::Text(message), Frame::Close]
        };
        assert_eq!(sent(&mut api_user_frames), told("x-am-authorization"));
        assert_eq!(sent(&mut of_provider_frames), told("x-google-authorization"));
        assert_eq!(sent(&mut tab_frames), told("authorization"));
        for client in [&api_user, &of_provider, &tab] {
            assert!(!client.is_open());
        }
        // A token which runs out later, and a local client, whose sync token has no end : they stay.
        assert_eq!((sent(&mut later_frames), sent(&mut local_frames)), (vec![], vec![]));
        assert!(later.is_open() && local.is_open());
        assert_eq!((app.ws_clients.count(), app.ws_clients.ending()), (2, 1));
        // What its socket does once a client was closed changes nothing.
        closed(&app, &api_user).await;
        handle(&app, &api_user, r#"{"objType":"REGISTER","onEvents":[]}"#).await;
        assert_eq!(sent(&mut api_user_frames), []);
        assert_eq!(app.ws_clients.count(), 2);

        // A client which leaves is not waited for any more.
        closed(&app, &later).await;
        assert_eq!((app.ws_clients.count(), app.ws_clients.ending()), (1, 0));
        assert_eq!(run_out(&app).await, None);
        // The end of a client which is not among the connected ones closes nobody, and is not kept.
        app.ws_clients.ends_at(End { at: now - 1, token: "x-am-authorization" }, 99);
        assert_eq!(run_out(&app).await, None);
        assert_eq!((app.ws_clients.count(), app.ws_clients.ending()), (1, 0));
        assert!(local.is_open());
        // A process which stops waits for no token.
        let (stopped, mut stopped_frames) =
            connected(6, Kind::ApiUser, Some(End { at: now + 60_000, token: "x-am-authorization" }));
        close_all(&app).await;
        assert_eq!((app.ws_clients.count(), app.ws_clients.ending()), (0, 0));
        assert_eq!(sent(&mut stopped_frames), [Frame::GoingAway]);
        assert!(!stopped.is_open());
    }

    #[tokio::test]
    async fn many_tokens_which_run_out_together_close_all_their_clients() {
        let (app, _root) = crate::testing::app().await;
        let now = crate::instance::now_millis();
        let mut clients = Vec::new();
        for id in 0..(LOOKED_AT_A_TIME as u64 * 2 + 44) {
            let ends = End { at: now - 1, token: "x-am-authorization" };
            let (client, frames) = client_with(id, Kind::ApiUser, Vec::new(), Some(ends));
            app.ws_clients.list.lock().insert(id, Arc::clone(&client));
            app.ws_clients.ends_at(ends, id);
            clients.push((client, frames));
        }
        assert_eq!(run_out(&app).await, None);
        assert_eq!((app.ws_clients.count(), app.ws_clients.ending()), (0, 0));
        for (client, frames) in &mut clients {
            assert!(!client.is_open());
            assert_eq!(sent(frames).last(), Some(&Frame::Close));
        }
    }

    #[tokio::test]
    async fn a_token_which_runs_out_closes_its_client_without_anybody_asking() {
        let (app, _root) = crate::testing::app().await;
        started(&app);
        let connected = |id: u64, ends: End| {
            let (client, frames) = client_with(id, Kind::ApiUser, Vec::new(), Some(ends));
            app.ws_clients.list.lock().insert(id, Arc::clone(&client));
            app.ws_clients.ends_at(ends, id);
            (client, frames)
        };
        // A client whose token runs out in a while : it is waited for.
        let (later, mut later_frames) =
            connected(1, End { at: crate::instance::now_millis() + 20_000, token: "x-am-authorization" });
        tokio::time::sleep(Duration::from_millis(100)).await;
        // Then a client whose token runs out before that one : it is closed when its own does, not before, and
        // not when the token which was waited for does.
        let at = crate::instance::now_millis() + 400;
        let (sooner, mut sooner_frames) = connected(2, End { at, token: "authorization" });
        let asked = std::time::Instant::now();
        while sooner.is_open() {
            assert!(asked.elapsed() < Duration::from_secs(5), "the client is closed when its token ran out");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(crate::instance::now_millis() >= at, "closed before its token ran out");
        let told = sent(&mut sooner_frames);
        assert!(
            matches!(&told[..], [Frame::Text(message), Frame::Close] if message.contains("The token of 'authorization' expired")),
            "{told:?}"
        );
        assert!(later.is_open());
        assert_eq!(sent(&mut later_frames), []);
        assert_eq!((app.ws_clients.count(), app.ws_clients.ending()), (1, 1));
    }

    #[tokio::test]
    async fn events_registered_for_a_client_which_went_meanwhile_are_forgotten() {
        let (app, _root) = crate::testing::app().await;
        let (client, mut frames) = client_of(Kind::ApiUser, vec![all_events()]);
        client.open.store(false, Ordering::Relaxed);
        // The message was taken while the client was there : it is not answered, and nothing stays registered.
        assert_eq!(register(&app, &client, Bson::Array(Vec::new())).await, Ok(()));
        assert_eq!(sent(&mut frames), []);
        assert_eq!(client.registrations(), 0);
    }

    #[test]
    fn the_code_of_an_event_lets_a_client_in_or_says_why_not() {
        assert_eq!(let_in_by_code(&Bson::Document(doc! { "canConnect": true })), Ok(()));
        assert_eq!(let_in_by_code(&Bson::Document(doc! { "canConnect": 1, "errorText": "not read" })), Ok(()));
        let refused = |message: Bson| Err(Bson::Array(vec![Bson::Document(doc! { "code": 400, "message": message })]));
        assert_eq!(
            let_in_by_code(&Bson::Document(doc! { "canConnect": false, "errorText": "Only the staff." })),
            refused(Bson::String("Only the staff.".to_owned()))
        );
        // No word of the code : the client is refused without one.
        for answer in [
            doc! { "canConnect": false },
            doc! {},
            doc! { "canConnect": 0 },
            doc! { "canConnect": "" },
            doc! { "connect": true },
        ] {
            assert_eq!(let_in_by_code(&Bson::Document(answer.clone())), refused(Bson::Undefined), "{answer}");
        }
        // What has no `canConnect` to read lets nobody in.
        for answer in [
            Bson::Boolean(true),
            Bson::Int32(1),
            Bson::String("yes".to_owned()),
            Bson::Array(vec![Bson::Boolean(true)]),
        ] {
            assert_eq!(let_in_by_code(&answer), refused(Bson::Undefined), "{answer:?}");
        }
        // Code which answers nothing : what reading `canConnect` of nothing throws.
        assert_eq!(
            let_in_by_code(&Bson::Null),
            Err(thrown_error("TypeError", "Cannot read properties of null (reading 'canConnect')"))
        );
        assert_eq!(
            let_in_by_code(&Bson::Undefined),
            Err(thrown_error("TypeError", "Cannot read properties of undefined (reading 'canConnect')"))
        );
    }

    #[test]
    fn the_code_of_an_event_is_given_the_connection_and_the_event() {
        let (outbox, _frames) = Outbox::new();
        let (shared, _other_frames) = client_of(Kind::ApiUser, vec![all_events()]);
        let client = made(
            3,
            outbox,
            Validated { names_groups: false, ..shared.validated.clone() },
            Vec::new(),
            "x-am-authorization=token&shop=7",
            doc! { "authAMDB": { "name": "Ada" } },
        );
        let on_event = doc! { "eventType": "CUSTOM_WS_EVENTS", "apiName": "orders", "eventId": "e1", "condition": { "criteria": { "store": 7 } } };
        assert_eq!(
            request_of_code(&client, &on_event),
            doc! {
                "body": {}, "params": {}, "query": { "x-am-authorization": "token", "shop": "7" },
                "auth": { "authAMUser": { "username": "app" }, "authAMDB": { "name": "Ada" } },
                "headers": {}, "eventData": on_event.clone(),
            }
        );
    }

    #[test]
    fn a_registration_is_kept_under_the_keys_of_the_node_backend() {
        let on_event = doc! {
            "eventType": "CUSTOM_APIS", "apiName": "getOrders", "eventId": "e1", "getEventData": true,
            "condition": { "conditionType": "RESPONSE", "criteria": { "status": "paid" } }, "select": { "total": 1 },
        };
        let entry = entry_of("u", "g1", &on_event).expect("an entry");
        let criteria = Bson::Document(doc! { "status": "paid" });
        let (without, with_values) = (keys::hash(&keys::without_values(&criteria)), keys::hash(&criteria));
        let event = Event::of(&on_event);
        assert_eq!(entry.key, keys::key(CLIENTS, "u", &event, &without, &with_values, "g1", "e1"));
        assert_eq!(
            entry.value,
            r#"{"condition":{"conditionType":"RESPONSE","criteria":{"status":"paid"}},"select":{"total":1},"getEventData":true}"#
        );
        let prefix = keys::key(CLIENTS, "u", &event, &without, &with_values, "", "");
        assert_eq!(entry.listed, Some((registry::list_of(&prefix), "g1:e1".to_owned())));
        let shape = (
            keys::key(CONDITIONS, "u", &event, &without, "", "", ""),
            r#"{"condition":{"conditionType":"RESPONSE","criteria":{"status":"paid"}}}"#.to_owned(),
        );
        assert_eq!(entry.shape, Some(shape));

        // Without a condition : the one of every client which has none.
        let plain = entry_of("u", "g1", &doc! { "eventType": "CUSTOM_WS_EVENTS", "apiName": "orders", "eventId": "e2", "condition": { "criteria": {} }, "select": {} }).expect("an entry");
        let nothing = keys::hash(&Bson::Document(Document::new()));
        assert_eq!(plain.key, format!("AM:important:ws:cli:u:custom-ws-event:orders:{nothing}:{nothing}:g1:e2"));
        assert_eq!(plain.value, r#"{"condition":{"criteria":{}},"select":{},"getEventData":false}"#);
        assert_eq!(
            plain.shape.map(|(key, _)| key),
            Some(format!("AM:important:ws:con:u:custom-ws-event:orders:{nothing}"))
        );

        // A local client of an account, and a tab of its panel : each in the list of the account, by its client. What
        // is kept of a local client names its client, and says who it is.
        let presence = doc! { "id": "g1", "host": "laptop" };
        let local = entry_of(
            "u",
            "g1",
            &doc! { "eventType": "LOCAL_CLIENT_SYNC_EVENTS", "eventId": "e3", "localClient": presence },
        )
        .expect("an entry");
        assert_eq!(
            (local.key.as_str(), &local.listed, &local.shape),
            (
                "AM:important:ws:cli:u:ws-local-client-sync:g1",
                &Some(("AM:important:ws:idx:u:ws-local-client-sync".to_owned(), "g1".to_owned())),
                &None
            )
        );
        assert_eq!(
            local.value,
            r#"{"condition":{},"select":{},"getEventData":false,"wsClientId":"g1","localClient":{"id":"g1","host":"laptop"}}"#
        );
        let tab = entry_of("u", "g1", &doc! { "eventType": "BROWSER_CLIENT_SYNC_EVENTS", "eventId": "e4" })
            .expect("an entry");
        assert_eq!(tab.key, "AM:important:ws:cli:u:ws-browser-client-sync:g1");
        assert_eq!(
            tab.key,
            keys::key(
                CLIENTS,
                "u",
                &Event::of(&doc! { "eventType": "BROWSER_CLIENT_SYNC_EVENTS" }),
                "",
                "",
                "g1",
                "e4"
            )
        );
        assert_eq!(tab.listed, Some(("AM:important:ws:idx:u:ws-browser-client-sync".to_owned(), "g1".to_owned())));
        assert_eq!(tab.shape, None);
        // A tab says whose it is.
        let of_ann = doc! { "eventType": "BROWSER_CLIENT_SYNC_EVENTS", "eventId": "e4", "person": "p1" };
        assert_eq!(
            entry_of("u", "g1", &of_ann).expect("an entry").value,
            r#"{"condition":{},"select":{},"getEventData":false,"person":"p1"}"#
        );

        // An event of no kind has no key.
        assert_eq!(entry_of("u", "g1", &doc! { "eventType": "NO_SUCH_KIND", "eventId": "e5" }), None);
        assert_eq!(entry_of("u", "g1", &doc! { "eventId": "e6" }), None);
    }

    #[tokio::test]
    async fn the_processes_tell_each_other_of_the_shapes_in_the_words_of_the_node_backend() {
        let (app, _root) = crate::testing::app().await;
        let message = shapes_event(&app, "ADD_KEY_WS", doc! { "key": "k", "value": "{}", "ttl": 10920_i64 });
        let process = &app.settings.identity.unique_process_id;
        assert_eq!(
            message,
            format!(
                r#"{{"beType":"AM","type":"ADD_KEY_WS","data":{{"key":"k","value":"{{}}","ttl":10920}},"uniqueProcessId":{}}}"#,
                am_value::json::to_string(&Bson::String(process.clone()))
            )
        );
        assert_eq!(
            KEEP_SECONDS, 10920,
            "three hours and two minutes : longer than the three hours between two keepings alive"
        );
    }

    #[test]
    fn two_shapes_are_the_same_but_for_the_values_of_their_criteria() {
        let paid = r#"{"condition":{"criteria":{"status":"paid","total":{"$gt":5}}}}"#;
        assert!(same_shape(paid, paid));
        // The values of the criteria, whatever they are : the clients are found with the values of the rows.
        assert!(same_shape(paid, r#"{"condition":{"criteria":{"status":"sent","total":1}}}"#));
        // Their keys in another order, another kind of condition, or more than the criteria : not the same.
        assert!(!same_shape(paid, r#"{"condition":{"criteria":{"total":{"$gt":5},"status":"paid"}}}"#));
        assert!(!same_shape(
            paid,
            r#"{"condition":{"criteria":{"status":"paid","total":{"$gt":5}},"conditionType":"REQUEST"}}"#
        ));
        assert!(!same_shape(r#"{"condition":{"criteria":{"status":"paid"}}}"#, r#"{"condition":{"criteria":{}}}"#));
        // What is no JSON is the same as itself only.
        assert!(same_shape("no json", "no json"));
        assert!(!same_shape("no json", paid));
        assert!(!same_shape(paid, "no json"));
    }

    #[tokio::test]
    async fn the_id_of_an_event_as_the_groups_and_the_logs_name_it() {
        let (app, _root) = crate::testing::app().await;
        let user = ObjectId::new();
        assert_eq!(
            id_of_event(&app, &doc! { "apiCategory": "SYSTEM_APIS", "systemApiName": "EMIT_EVENT_WS" }, user)
                .await
                .as_deref(),
            Some("System APIs:Emit event WS")
        );
        assert_eq!(
            id_of_event(&app, &doc! { "apiCategory": "SYSTEM_APIS", "systemApiName": "NO_SUCH_API" }, user)
                .await
                .as_deref(),
            Some("System APIs:undefined")
        );
        assert_eq!(
            id_of_event(&app, &doc! { "apiCategory": "WEB_SOCKET_EVENT", "name": "default/orders" }, user)
                .await
                .as_deref(),
            Some("WebSocket Events:default/orders")
        );
        assert_eq!(
            id_of_event(&app, &doc! { "apiCategory": "WEB_SOCKET_EVENT" }, user).await.as_deref(),
            Some("WebSocket Events:undefined")
        );
        assert_eq!(id_of_event(&app, &doc! { "apiCategory": "SOMETHING_ELSE" }, user).await, None);
        assert_eq!(id_of_event(&app, &Document::new(), user).await, None);
    }

    #[tokio::test]
    async fn a_client_without_a_token_is_refused_without_a_question_to_the_database() {
        let (app, _root) = crate::testing::app().await;
        // No token at all ; a token of the panel which says for what it is not ; what names no account.
        for query in [
            "",
            "authProviders=x",
            "authorization=some-token",
            "authorization=some-token&authTokenInfo=something-else",
            "authorization=some-token&authTokenInfo=ws-local-client-sync",
            "authorization=some-token&authTokenInfo=ws-local-client-sync&user-path=",
            "authorization=some-token&authTokenInfo=ws-local-client-sync&user-path[$ne]=nobody",
            "authorization=some-token&authTokenInfo=ws-local-client-sync&user-path=a&user-path=b",
            "authorization=some-token&authTokenInfo=ws-browser-client-sync",
            "authorization=some-token&authTokenInfo=ws-browser-client-sync&user-path[$ne]=nobody",
            "authorization=some-token&authTokenInfo=ws-browser-client-sync&user-path[$gt]=",
        ] {
            let (outbox, mut frames) = Outbox::new();
            assert!(open(&app, query, outbox).await.is_none(), "{query}");
            assert_eq!(sent(&mut frames), [Frame::Close], "{query}");
        }
        assert_eq!(app.ws_clients.count(), 0);
        assert!(app.ws_clients.local_client_users().is_empty());
    }

    #[tokio::test]
    async fn a_message_which_is_no_request_is_answered_so() {
        let (app, _root) = crate::testing::app().await;
        let (client, mut frames) = client_of(Kind::ApiUser, vec![all_events()]);
        let no_object = doc! { "type": "UNKNOWN", "errors": [{ "message": "Please provide JSON object." }] };
        for text in ["", "no json", "5", "\"text\"", "null", "{"] {
            handle(&app, &client, text).await;
            assert_eq!(messages(&mut frames), std::slice::from_ref(&no_object), "{text:?}");
        }
        // A list is an object for JavaScript, which says nothing ; so does an object which asks for nothing.
        for text in ["[]", "[1,2]", "{}", r#"{"objType":"NOTIFICATION"}"#, r#"{"objType":5}"#, r#"{"onEvents":[]}"#] {
            handle(&app, &client, text).await;
            assert_eq!(sent(&mut frames), [], "{text}");
        }
        // A registration whose events are no list of objects, or whose condition is none.
        let refused = doc! { "type": "REGISTER", "errors": [{ "message": "Please provide JSON object." }] };
        for text in [
            r#"{"objType":"REGISTER"}"#,
            r#"{"objType":"REGISTER","onEvents":{"eventType":"CUSTOM_WS_EVENTS"}}"#,
            r#"{"objType":"REGISTER","onEvents":["CUSTOM_WS_EVENTS"]}"#,
            r#"{"objType":"REGISTER","onEvents":[{"eventType":"CUSTOM_WS_EVENTS","apiName":"x","condition":"status"}]}"#,
            r#"{"objType":"REGISTER","onEvents":[{"eventType":"CUSTOM_WS_EVENTS","apiName":"x","condition":5}]}"#,
        ] {
            handle(&app, &client, text).await;
            assert_eq!(messages(&mut frames), std::slice::from_ref(&refused), "{text}");
        }
        // No event at all registers for nothing.
        handle(&app, &client, r#"{"objType":"REGISTER","onEvents":[]}"#).await;
        assert_eq!(
            messages(&mut frames),
            [doc! { "type": "REGISTER", "response": { "validOnEvents": [], "invalidOnEvents": [] } }]
        );
        assert_eq!(client.registrations(), 0);
    }

    #[tokio::test]
    async fn only_the_local_client_sends_the_messages_of_the_local_client() {
        let (app, _root) = crate::testing::app().await;
        let refused = doc! { "type": "LC_DATA_REQ_RES", "errors": [{ "code": 403, "message": ONLY_LOCAL_CLIENT }] };
        for kind in [Kind::ApiUser, Kind::Browser] {
            let (client, mut frames) = client_of(kind, vec![all_events()]);
            for asked in [
                "LC_SEND_ALL_DATA",
                "LC_FOLDER_CHANGED_ON_LOCAL_SYSTEM",
                "LC_FOLDERS_DELETED_ON_LOCAL_SYSTEM",
                "LC_RUN_TEST_CASES",
                "LC_CANCEL_TEST_RUN",
                "ANYTHING",
            ] {
                let text = format!(
                    r#"{{"objType":"LC_DATA_REQ_RES","localClientWSReqRes":{{"eventType":"{asked}","folderChangedOnLocalSystem":{{"/repo/src/x":{{"encoding":"base64","content":"eA=="}}}}}}}}"#
                );
                handle(&app, &client, &text).await;
                assert_eq!(messages(&mut frames), std::slice::from_ref(&refused), "{kind:?} {asked}");
            }
            assert!(client.runs.lock().is_empty());
        }
        // The local client itself : what it asks which is nothing known is nothing, and no refusal.
        let (client, mut frames) = client_of(Kind::LocalClient, Vec::new());
        handle(&app, &client, r#"{"objType":"LC_DATA_REQ_RES","localClientWSReqRes":{"eventType":"ANYTHING"}}"#).await;
        handle(&app, &client, r#"{"objType":"LC_DATA_REQ_RES"}"#).await;
        assert_eq!(sent(&mut frames), []);
    }

    #[tokio::test]
    async fn what_the_local_client_and_the_tabs_are_told_is_for_them_only() {
        let (app, _root) = crate::testing::app().await;
        let register = |kind: &str| format!(r#"{{"objType":"REGISTER","onEvents":[{{"eventType":"{kind}"}}]}}"#);
        let refusal = |message: &Document| {
            let response = message.get_document("response").expect("a response");
            assert_eq!(response.get_array("validOnEvents").map(Vec::len).ok(), Some(0), "{message}");
            let invalid = response.get_array("invalidOnEvents").expect("the invalid ones");
            assert_eq!(invalid.len(), 1, "{message}");
            let invalid = invalid[0].as_document().expect("an object");
            assert!(invalid.get_document("onEvent").is_ok_and(|event| event.get_str("eventId").is_ok()), "{message}");
            error_of(invalid)
        };
        for (kind, event, message) in [
            (Kind::ApiUser, "LOCAL_CLIENT_SYNC_EVENTS", SYNC_OF_LOCAL_CLIENT),
            (Kind::Browser, "LOCAL_CLIENT_SYNC_EVENTS", SYNC_OF_LOCAL_CLIENT),
            (Kind::ApiUser, "BROWSER_CLIENT_SYNC_EVENTS", SYNC_OF_BROWSER),
            (Kind::LocalClient, "BROWSER_CLIENT_SYNC_EVENTS", SYNC_OF_BROWSER),
        ] {
            // Even an API user whose groups open every event.
            let (client, mut frames) = client_of(kind, vec![all_events()]);
            handle(&app, &client, &register(event)).await;
            let told = messages(&mut frames);
            assert_eq!(told.len(), 1, "{kind:?} {event}");
            assert_eq!(refusal(&told[0]), (Some(403), message.to_owned()), "{kind:?} {event}");
            assert_eq!(client.registrations(), 0, "{kind:?} {event}");
        }
        assert_eq!(app.ws_hub.channels(), 0);
    }

    #[tokio::test]
    async fn registrations_which_are_not_there_are_not_taken_back() {
        let (app, _root) = crate::testing::app().await;
        let (client, mut frames) = client_of(Kind::ApiUser, vec![all_events()]);
        // An id the client does not have fails the message, as it fails in the Node.js backend.
        handle(&app, &client, r#"{"objType":"UNREGISTER","onEvents":["no-such-id"]}"#).await;
        assert_eq!(
            messages(&mut frames),
            [doc! { "type": "UNREGISTER", "errors": [{ "message": "Please provide JSON object." }] }]
        );
        // What is no id is said, and the message is answered.
        handle(&app, &client, r#"{"objType":"UNREGISTER","onEvents":[5,{"a":1}]}"#).await;
        let told = messages(&mut frames);
        assert_eq!(told.len(), 3);
        assert_eq!(error_of(&told[0]).1, "Please provide onEvents as array of string. Received number.");
        assert_eq!(error_of(&told[1]).1, "Please provide onEvents as array of string. Received object.");
        assert_eq!(told[2].get_str("type").ok(), Some("UNREGISTER"));
        assert_eq!(
            told[2].get_document("response").ok().and_then(|response| response.get_str("objType").ok()),
            Some("UNREGISTER")
        );
        // No ids : the message comes back.
        handle(&app, &client, r#"{"objType":"UNREGISTER"}"#).await;
        assert_eq!(messages(&mut frames).len(), 1);
    }

    #[tokio::test]
    async fn a_client_which_went_asks_nothing_any_more() {
        let (app, _root) = crate::testing::app().await;
        let (client, mut frames) = client_of(Kind::ApiUser, vec![all_events()]);
        client.open.store(false, Ordering::Relaxed);
        for text in ["no json", r#"{"objType":"REGISTER","onEvents":[]}"#, r#"{"objType":"LC_DATA_REQ_RES"}"#] {
            handle(&app, &client, text).await;
        }
        assert_eq!(sent(&mut frames), []);
        // Forgetting a client which was never among the connected ones changes nothing.
        closed(&app, &client).await;
        assert_eq!(app.ws_clients.count(), 0);
    }

    #[tokio::test]
    async fn a_client_has_a_few_messages_handled_at_a_time() {
        let (app, _root) = crate::testing::app().await;
        let (client, mut frames) = client_of(Kind::ApiUser, vec![all_events()]);
        // Every turn is taken : the next message waits, and is handled once one is free.
        let turns = client
            .busy
            .acquire_many(u32::try_from(AT_THE_SAME_TIME).expect("a small number"))
            .await
            .expect("the turns");
        let waiting = {
            let (app, client) = (Arc::clone(&app), Arc::clone(&client));
            tokio::spawn(async move { received(&app, &client, "no json".to_owned()).await })
        };
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!waiting.is_finished(), "the message waits for its turn");
        assert_eq!(sent(&mut frames), []);
        drop(turns);
        waiting.await.expect("the message is taken");
        // It is handled on a task of its own.
        let answered = tokio::time::timeout(Duration::from_secs(5), frames.recv()).await.expect("answered in time");
        assert!(matches!(answered, Some(Frame::Text(text)) if text.contains("Please provide JSON object.")));
        assert_eq!(client.busy.available_permits(), AT_THE_SAME_TIME, "the turn is given back");
        // A client whose turns are gone for good takes no message.
        client.busy.close();
        received(&app, &client, "no json".to_owned()).await;
        assert_eq!(sent(&mut frames), []);
    }

    #[tokio::test]
    async fn the_messages_of_an_account_and_of_the_process_are_handled_a_few_at_a_time() {
        let (app, _root) = crate::testing::app().await;
        let (client, mut frames) = client_of(Kind::ApiUser, vec![all_events()]);
        let handling = &app.ws_clients.handling;
        let every = |turns: &Arc<tokio::sync::Semaphore>, count: usize| {
            Arc::clone(turns).try_acquire_many_owned(u32::try_from(count).expect("a small number")).expect("the turns")
        };
        // Every turn of its account is taken, then every turn of the process : the message waits each time, as the
        // messages of the clients of a server which was restarted wait, and is handled once a turn is free.
        for of_the_process in [false, true] {
            let taken = if of_the_process {
                every(&handling.all, OF_ALL_AT_THE_SAME_TIME)
            } else {
                every(&client.turns, OF_AN_ACCOUNT_AT_THE_SAME_TIME)
            };
            let waiting = {
                let (app, client) = (Arc::clone(&app), Arc::clone(&client));
                tokio::spawn(async move { received(&app, &client, "no json".to_owned()).await })
            };
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert!(!waiting.is_finished(), "the message waits for its turn");
            assert_eq!(sent(&mut frames), []);
            drop(taken);
            waiting.await.expect("the message is taken");
            let answered = tokio::time::timeout(Duration::from_secs(5), frames.recv()).await.expect("answered in time");
            assert!(matches!(answered, Some(Frame::Text(text)) if text.contains("Please provide JSON object.")));
            // The turns are given back once the message is handled.
            for _ in 0..500 {
                if handling.all.available_permits() == OF_ALL_AT_THE_SAME_TIME {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }
        assert_eq!(client.turns.available_permits(), OF_AN_ACCOUNT_AT_THE_SAME_TIME);
        assert_eq!(handling.all.available_permits(), OF_ALL_AT_THE_SAME_TIME);

        // The clients of one account share its turns, and another account has its own : its slow code keeps its
        // own clients waiting, and no others.
        let shop = handling.of_account("shop");
        assert!(Arc::ptr_eq(&shop, &handling.of_account("shop")));
        let books = handling.of_account("books");
        assert!(!Arc::ptr_eq(&shop, &books));
        let _taken = every(&shop, OF_AN_ACCOUNT_AT_THE_SAME_TIME);
        assert_eq!(books.available_permits(), OF_AN_ACCOUNT_AT_THE_SAME_TIME);
        // An account whose clients all went is forgotten on the way, however many come and go.
        for account in 0..1000 {
            drop(handling.of_account(&format!("account-{account}")));
        }
        let kept = handling.accounts.lock().turns.len();
        assert!((2..=66).contains(&kept), "{kept} accounts are kept");
        assert!(Arc::ptr_eq(&shop, &handling.of_account("shop")), "an account which has clients keeps its turns");
    }

    #[tokio::test]
    async fn the_local_clients_of_this_process_are_the_ones_which_registered() {
        let (app, _root) = crate::testing::app().await;
        let (local, _local_frames) = client_of(Kind::LocalClient, Vec::new());
        let (tab, _tab_frames) = client_of(Kind::Browser, Vec::new());
        let registered = |kind: &str| Registered {
            event_id: ObjectId::new(),
            what: What::of(kind),
            access: None,
            ws_event: None,
            kept: None,
        };
        local.events.lock().push(registered("LOCAL_CLIENT_SYNC_EVENTS"));
        tab.events.lock().push(registered("BROWSER_CLIENT_SYNC_EVENTS"));
        app.ws_clients.list.lock().insert(1, Arc::clone(&local));
        app.ws_clients.list.lock().insert(2, Arc::clone(&tab));
        assert_eq!(app.ws_clients.count(), 2);
        let users = app.ws_clients.local_client_users();
        assert_eq!(users.len(), 1);
        assert_eq!(users[0].get_str("apiPath").ok(), Some("shop"));
        // Registrations without keys are forgotten without a word to Redis.
        forget(&app, &[registered("LOCAL_CLIENT_SYNC_EVENTS")]).await;
        close_all(&app).await;
        assert_eq!(app.ws_clients.count(), 0);
        assert!(!local.is_open() && !tab.is_open());
        assert_eq!((local.registrations(), tab.registrations()), (0, 0));
    }
}
