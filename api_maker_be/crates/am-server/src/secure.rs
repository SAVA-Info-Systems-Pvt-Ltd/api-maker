//! The encrypted channel of the admin panel ([`am_crypto::channel`]) over HTTP.
//!
//! - `POST /api/secure/handshake` : `{ "v": 1, "key": "<public key of the browser>" }` is answered with the public
//!   key of the server, the ticket of the session, how long the session lasts and the time of the server.
//! - `POST /api/secure/request` : one request of the panel, sealed with the key of its session, the ticket in the
//!   header `x-am-secure`. It is opened, answered as if it had come as it is (every route of the server, the APIs
//!   the panel tries included), and its answer goes back sealed. What the panel sends inside is plain : the fields
//!   the Node.js backend wanted encrypted with `passCommunication` are not ([`am_core::request::ApiRequest::secure`]).
//!
//! A request, once opened : 4 bytes (big endian) for the length of its head, its head as JSON (`m` the method, `u`
//! the path and query, `h` the headers, `t` the time of the server as the browser counts it, `c` the place of the
//! request among the ones of its session, from 1 on, `n` 16 random bytes never sent twice, `z` 1 when the browser
//! reads gzip), then its body. A request is taken once : by its place in its session, or, from a panel which
//! does not count its requests yet, by its random bytes ([`crate::replays`]). An answer : the same 4 bytes, its head (`s`
//! the status, `h` the headers, `z` 1 when its body is gzip), its body. The additional data of an answer names the
//! nonce of its request : no answer is taken for the one of another request.
//!
//! What goes wrong with the channel itself is answered in the clear, with `x-am-secure-error` saying what : `session`
//! (no ticket, the ticket of another installation, a session which is over : the panel starts a new one), `clock`
//! (the request was sent too long ago, or the clocks differ), `replay` (a request seen already), `busy` (the server
//! has no room for one more session now, or no memory for the request), `invalid`.
//!
//! What the channel is, and what it is not : both sides agree on a key nobody else can compute, so what they say
//! can not be read by who only listens. Nothing proves to the browser that the public key it was answered with is
//! the one of the server : who stands between the two and answers in its place (an active attacker) reads
//! everything. Only TLS proves that. The channel is one more layer, not TLS : an installation people rely on is
//! reached over TLS, its own or the one of a proxy in front of it.

use std::io::Write as _;
use std::net::SocketAddr;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;

use am_crypto::channel::{self, ChannelError, SessionKey, Tickets};
use bytes::Bytes;
use futures_util::FutureExt as _;
use http::header::{CACHE_CONTROL, CONTENT_TYPE, HeaderName, HeaderValue};
use http::{HeaderMap, Method, Request, Response, StatusCode, Uri};
use http_body_util::BodyExt as _;
use hyper::body::Incoming;
use serde_json::{Map, Value, json};

use crate::AppState;
use crate::body::Body;
use crate::envelope::{ResponseError, error_response, json_response};
use crate::intake::Whole;
use crate::replays::{Replays, Seen};
use crate::routes::{self, Inbound, Secured};

/// Where a session starts.
pub const HANDSHAKE_PATH: &str = "/api/secure/handshake";
/// Where the requests of a session go.
pub const REQUEST_PATH: &str = "/api/secure/request";
/// What no request inside the channel may be for : the channel itself.
const PATHS: &str = "/api/secure";
/// The ticket of the session of a request.
pub const TICKET: HeaderName = HeaderName::from_static("x-am-secure");
/// What went wrong with the channel, on an answer in the clear.
const ERROR: HeaderName = HeaderName::from_static("x-am-secure-error");
/// The version of the channel this server speaks.
const VERSION: u64 = 1;
/// How long a session lasts : the panel starts a new one when it is over.
const SESSION_SECONDS: u64 = 12 * 60 * 60;
/// How far the time of a request may be from the one of the server.
const CLOCK_WINDOW_MS: i64 = 5 * 60 * 1000;
/// How long a request is remembered : longer than a request is taken.
const SEEN_FOR_MS: i64 = 2 * CLOCK_WINDOW_MS + 60_000;
/// The largest place a request may say it has in its session : what a number of JavaScript counts to without a gap.
const LARGEST_COUNT: u64 = (1 << 53) - 1;
/// The longest handshake.
const MOST_HANDSHAKE_BYTES: usize = 4096;
/// What the channel writes around the body of a request : its head (the method, the address, the headers), the
/// nonce and the tag of the seal. A sealed request may be this much longer than the longest body inside.
const ROOM_OF_THE_SEAL: usize = 64 * 1024;
/// Bytes of a nonce of a request.
const REQUEST_NONCE_LEN: usize = crate::replays::NAME_LEN;
/// Answers from this many bytes are compressed before they are sealed, when the browser reads gzip.
const COMPRESS_FROM: usize = 32 * 1024;
/// Headers of the request of the channel which the request inside does not get : what describes the sealed body
/// and the connection itself. The request inside says its own type, and its answer is never compressed (the
/// channel compresses what it seals).
const NOT_PASSED_ON: [&str; 10] = [
    "content-type",
    "content-length",
    "transfer-encoding",
    "accept-encoding",
    "x-am-secure",
    "connection",
    "keep-alive",
    "upgrade",
    "te",
    "trailer",
];
/// Headers the request inside can not say itself : the ones of the connection, which tell where it came from.
const OF_THE_CONNECTION: [&str; 13] = [
    "host",
    "x-forwarded-for",
    "x-real-ip",
    "forwarded",
    "content-length",
    "transfer-encoding",
    "accept-encoding",
    "x-am-secure",
    "connection",
    "keep-alive",
    "upgrade",
    "te",
    "trailer",
];

/// The additional data of what the channel seals.
pub(crate) mod aad {
    /// A request.
    pub(crate) const REQUEST: &[u8] = b"am-sc1 request";
    /// An answer, followed by the nonce of its request.
    pub(crate) const RESPONSE: &[u8] = b"am-sc1 response";
    /// The query string of a web socket.
    pub(crate) const WS_QUERY: &[u8] = b"am-sc1 ws query";

    /// A message of a web socket : its direction (`s2c` from the server, `c2s` to it) and its place in that
    /// direction, from 0.
    pub(crate) fn ws(direction: &str, counter: u64) -> Vec<u8> {
        format!("am-sc1 ws {direction} {counter}").into_bytes()
    }
}

/// The channel of a process : the tickets of the installation, and the requests seen lately.
pub struct Channel {
    tickets: Option<Tickets>,
    seen: Replays,
}

impl std::fmt::Debug for Channel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Channel").field("on", &self.tickets.is_some()).finish_non_exhaustive()
    }
}

impl Channel {
    /// The channel of an installation whose tokens are signed with `pass_jwt` : its tickets are sealed with a key
    /// derived from that secret, which browsers never see.
    #[must_use]
    pub fn new(pass_jwt: &str) -> Self {
        let tickets = match Tickets::new(pass_jwt.as_bytes()) {
            Ok(tickets) => Some(tickets),
            Err(error) => {
                tracing::error!(%error, "the encrypted channel of the admin panel is off");
                None
            }
        };
        Self { tickets, seen: Replays::new(SEEN_FOR_MS) }
    }

    /// The key of the session of a ticket.
    ///
    /// # Errors
    ///
    /// For a ticket of no session of this installation, or of a session which is over.
    pub fn session(&self, ticket: &str) -> Result<SessionKey, ChannelError> {
        let tickets = self.tickets.as_ref().ok_or(ChannelError::Ticket)?;
        tickets.open(ticket, now_seconds())
    }

    /// What the request with this head is, among the ones seen lately : taken by its place in its session when it
    /// says one (`c`), by its random bytes otherwise (`n`). `None` for a head which says neither as it is written.
    fn seen(&self, session: &SessionKey, head: &Map<String, Value>, now: i64) -> Option<Seen> {
        match head.get("c") {
            Some(count) => {
                let count = count.as_u64().filter(|count| (1..=LARGEST_COUNT).contains(count))?;
                Some(self.seen.counted(session.id(), count, now))
            }
            None => {
                let nonce = head.get("n").and_then(Value::as_str).and_then(|nonce| channel::decode(nonce).ok())?;
                let nonce = <[u8; REQUEST_NONCE_LEN]>::try_from(nonce).ok()?;
                Some(self.seen.uncounted(nonce, now))
            }
        }
    }
}

/// Whether a request is one of the channel.
#[must_use]
pub fn is_channel(method: &Method, path: &str) -> bool {
    *method == Method::POST && (path == HANDSHAKE_PATH || path == REQUEST_PATH)
}

/// Answers a request of the channel : a handshake, or a sealed request.
pub async fn serve(state: Arc<AppState>, request: Request<Incoming>, remote: SocketAddr) -> Response<Body> {
    let mut response = if request.uri().path() == HANDSHAKE_PATH {
        handshake(&state, request).await
    } else {
        Box::pin(sealed_request(state, request, remote)).await
    };
    response.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// A session starts : the public key of the server for this session only, and the ticket of the session.
async fn handshake(state: &AppState, request: Request<Incoming>) -> Response<Body> {
    let Some(tickets) = state.secure.tickets.as_ref() else {
        return refused(StatusCode::SERVICE_UNAVAILABLE, "invalid", "The encrypted channel is off on this server.");
    };
    let Whole::Read(read, _) = state.intake.read_whole(request.into_body(), None, MOST_HANDSHAKE_BYTES).await else {
        return refused(StatusCode::BAD_REQUEST, "invalid", "The handshake could not be read.");
    };
    let asked: Value = serde_json::from_slice(&read).unwrap_or(Value::Null);
    if asked.get("v").and_then(Value::as_u64) != Some(VERSION) {
        return refused(
            StatusCode::BAD_REQUEST,
            "invalid",
            "This version of the encrypted channel is not spoken here.",
        );
    }
    let Some(key) = asked.get("key").and_then(Value::as_str).and_then(|key| channel::decode(key).ok()) else {
        return refused(StatusCode::BAD_REQUEST, "invalid", "The handshake names no public key.");
    };
    let agreed = match channel::agree(&key) {
        Ok(agreed) => agreed,
        Err(error) => {
            return refused(StatusCode::BAD_REQUEST, "invalid", &format!("The handshake was refused : {error}."));
        }
    };
    let ticket = match tickets.issue(&agreed.key, now_seconds() + SESSION_SECONDS) {
        Ok(ticket) => ticket,
        Err(error) => {
            tracing::error!(%error, "a ticket of the encrypted channel could not be made");
            return refused(StatusCode::INTERNAL_SERVER_ERROR, "invalid", "The session could not be started.");
        }
    };
    let data = json!({
        "v": VERSION,
        "key": channel::encode(&agreed.public_key),
        "ticket": ticket,
        "expiresIn": SESSION_SECONDS,
        "now": now_millis(),
    });
    json_response(StatusCode::OK, &json!({ "success": true, "statusCode": 200, "data": data }))
}

/// A sealed request : opened, answered as any request, its answer sealed.
async fn sealed_request(state: Arc<AppState>, request: Request<Incoming>, remote: SocketAddr) -> Response<Body> {
    let ticket = request.headers().get(TICKET).and_then(|value| value.to_str().ok()).unwrap_or_default();
    let Ok(key) = state.secure.session(ticket) else {
        return refused(
            StatusCode::UNAUTHORIZED,
            "session",
            "The encrypted session is over or unknown : start a new one.",
        );
    };
    let (parts, body) = request.into_parts();
    // What is sealed is opened whole : it is kept in memory, and counted as a body which is. The longest one is the
    // longest request there may be inside (a body, or a form with its files, which the panel sends sealed too),
    // with what the channel writes around it.
    let am = &state.settings.am;
    let longest = (crate::intake::body_limit(am.body_limit) as u64).max(crate::intake::upload_limit(am.upload_limit));
    let limit = usize::try_from(longest).unwrap_or(usize::MAX).saturating_add(ROOM_OF_THE_SEAL);
    let said = parts
        .headers
        .get(http::header::CONTENT_LENGTH)
        .and_then(|length| length.to_str().ok())
        .and_then(|length| length.trim().parse::<u64>().ok());
    // The memory of the bodies is held until the request inside is answered.
    let (sealed, _held) = match state.intake.read_whole(body, said, limit).await {
        // The bytes themselves when nothing else holds them, which is how a body arrives : no copy of them.
        Whole::Read(read, held) => (Vec::from(read), held),
        Whole::TooSlow => {
            return refused(StatusCode::REQUEST_TIMEOUT, "invalid", "The request did not arrive in time.");
        }
        Whole::Busy => {
            return refused(
                StatusCode::SERVICE_UNAVAILABLE,
                "busy",
                "The server is busy with the bodies of other requests. Send the request again in a moment.",
            );
        }
        Whole::TooLong | Whole::Failed(_) => {
            return refused(
                StatusCode::PAYLOAD_TOO_LARGE,
                "invalid",
                "The request could not be read, or is too large.",
            );
        }
    };
    let Ok(opened) = key.open(aad::REQUEST, sealed) else {
        return refused(StatusCode::BAD_REQUEST, "invalid", "The request is not one of this session.");
    };
    let Some((head, body)) = split(&opened.plain) else {
        return refused(StatusCode::BAD_REQUEST, "invalid", "The request is not written as the channel writes it.");
    };
    let Ok(Value::Object(head)) = serde_json::from_slice::<Value>(head) else {
        return refused(StatusCode::BAD_REQUEST, "invalid", "The head of the request is no JSON object.");
    };
    let now = now_millis();
    let sent_at = head.get("t").and_then(Value::as_f64).map_or(i64::MIN, millis_of);
    if sent_at.abs_diff(now) > CLOCK_WINDOW_MS.unsigned_abs() {
        return refused(
            StatusCode::BAD_REQUEST,
            "clock",
            "The request was sent too long ago, or the clock of the browser is wrong.",
        );
    }
    match state.secure.seen(&key, &head, now) {
        Some(Seen::First) => {}
        Some(Seen::Again) => {
            return refused(StatusCode::BAD_REQUEST, "replay", "This request was received already.");
        }
        Some(Seen::Full) => {
            tracing::warn!("a request of the encrypted channel is refused : no room to remember one more session");
            return refused(
                StatusCode::SERVICE_UNAVAILABLE,
                "busy",
                "The server has no room for one more encrypted session now. Send the request again in a moment.",
            );
        }
        None => {
            return refused(
                StatusCode::BAD_REQUEST,
                "invalid",
                "The request says neither its place in its session nor a nonce.",
            );
        }
    }
    let inner = match inner_request(&head, &parts.headers, body) {
        Ok(inner) => inner,
        Err(message) => return refused(StatusCode::BAD_REQUEST, "invalid", message),
    };
    let answered = AssertUnwindSafe(answer(Arc::clone(&state), inner, remote)).catch_unwind().await;
    let response = answered.unwrap_or_else(|_| {
        tracing::error!("a request of the encrypted channel panicked");
        error_response(&[ResponseError::new(StatusCode::INTERNAL_SERVER_ERROR, "Internal server error.")])
    });
    let gzip = head.get("z").and_then(Value::as_u64) == Some(1);
    sealed_answer(&key, &opened.nonce, response, gzip).await
}

/// The answer of the request inside : as the server answers a request which came as it is.
async fn answer(state: Arc<AppState>, request: Request<Inbound>, remote: SocketAddr) -> Response<Body> {
    if let Some(refused) = routes::bad_url(request.uri()) {
        return refused;
    }
    routes::route(state, request, remote, routes::Came::default()).await
}

/// The head and the body of what was opened : 4 bytes for the length of the head, the head, the body.
fn split(plain: &[u8]) -> Option<(&[u8], &[u8])> {
    let length = usize::try_from(u32::from_be_bytes(plain.get(..4)?.try_into().ok()?)).ok()?;
    let head = plain.get(4..4 + length)?;
    Some((head, &plain[4 + length..]))
}

/// The request inside, as the head says it : its method, its path, its headers over the ones of the connection,
/// marked as having come through the channel.
fn inner_request(head: &Map<String, Value>, outer: &HeaderMap, body: &[u8]) -> Result<Request<Inbound>, &'static str> {
    let method = head.get("m").and_then(Value::as_str).and_then(|method| Method::from_bytes(method.as_bytes()).ok());
    let Some(method) = method else { return Err("The request names no method.") };
    let uri = head
        .get("u")
        .and_then(Value::as_str)
        .filter(|uri| uri.starts_with('/'))
        .and_then(|uri| uri.parse::<Uri>().ok());
    let Some(uri) = uri else { return Err("The request names no path.") };
    if uri.path() == PATHS || uri.path().starts_with("/api/secure/") {
        return Err("The channel does not carry its own requests.");
    }
    let mut request = Request::new(Inbound::Read(Bytes::copy_from_slice(body)));
    *request.method_mut() = method;
    *request.uri_mut() = uri;
    let headers = request.headers_mut();
    for (name, value) in outer {
        if !NOT_PASSED_ON.contains(&name.as_str()) {
            headers.append(name.clone(), value.clone());
        }
    }
    if let Some(Value::Object(sent)) = head.get("h") {
        for (name, value) in sent {
            let name = name.to_ascii_lowercase();
            if OF_THE_CONNECTION.contains(&name.as_str()) {
                continue;
            }
            let text = match value {
                Value::String(text) => text.clone(),
                Value::Null => continue,
                other => other.to_string(),
            };
            if let (Ok(name), Ok(value)) = (HeaderName::from_bytes(name.as_bytes()), HeaderValue::from_str(&text)) {
                headers.insert(name, value);
            }
        }
    }
    request.extensions_mut().insert(Secured);
    Ok(request)
}

/// The answer, read to its end and sealed for the browser, bound to the nonce of its request.
async fn sealed_answer(key: &SessionKey, request_nonce: &[u8], response: Response<Body>, gzip: bool) -> Response<Body> {
    let (parts, body) = response.into_parts();
    let (status, headers, body) = match body.collect().await {
        Ok(read) => (parts.status, parts.headers, read.to_bytes()),
        Err(error) => {
            tracing::warn!(%error, "an answer could not be read to its end for the encrypted channel");
            let failed = error_response(&[ResponseError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "The answer could not be read.",
            )]);
            let (parts, body) = failed.into_parts();
            (
                parts.status,
                parts.headers,
                body.collect().await.map(http_body_util::Collected::to_bytes).unwrap_or_default(),
            )
        }
    };
    let mut named = Map::new();
    for name in headers.keys() {
        let lower = name.as_str();
        if matches!(lower, "content-length" | "transfer-encoding" | "connection" | "keep-alive")
            || lower.starts_with("access-control-")
        {
            continue;
        }
        let values: Vec<String> =
            headers.get_all(name).iter().map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned()).collect();
        named.insert(lower.to_owned(), Value::String(values.join(", ")));
    }
    let (body, compressed) = if gzip && body.len() >= COMPRESS_FROM { compressed(&body) } else { (body, false) };
    let head = json!({ "s": status.as_u16(), "h": named, "z": u8::from(compressed) });
    let head = head.to_string();
    let Ok(head_length) = u32::try_from(head.len()) else {
        return refused(StatusCode::INTERNAL_SERVER_ERROR, "invalid", "The answer could not be sealed.");
    };
    let mut plain = Vec::with_capacity(4 + head.len() + body.len());
    plain.extend_from_slice(&head_length.to_be_bytes());
    plain.extend_from_slice(head.as_bytes());
    plain.extend_from_slice(&body);
    let mut additional = Vec::with_capacity(aad::RESPONSE.len() + request_nonce.len());
    additional.extend_from_slice(aad::RESPONSE);
    additional.extend_from_slice(request_nonce);
    let sealed = match key.seal(&additional, &plain) {
        Ok(sealed) => sealed,
        Err(error) => {
            tracing::error!(%error, "an answer of the encrypted channel could not be sealed");
            return refused(StatusCode::INTERNAL_SERVER_ERROR, "invalid", "The answer could not be sealed.");
        }
    };
    let mut response = Response::new(Body::full(sealed));
    response.headers_mut().insert(CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
    response
}

/// The body in gzip, when that makes it smaller.
fn compressed(body: &Bytes) -> (Bytes, bool) {
    let mut encoder = flate2::write::GzEncoder::new(Vec::with_capacity(body.len() / 4), flate2::Compression::fast());
    match encoder.write_all(body).and_then(|()| encoder.finish()) {
        Ok(smaller) if smaller.len() < body.len() => (Bytes::from(smaller), true),
        _ => (body.clone(), false),
    }
}

/// An answer in the clear about the channel itself.
fn refused(status: StatusCode, what: &'static str, message: &str) -> Response<Body> {
    let mut response = error_response(&[ResponseError::new(status, message)]);
    response.headers_mut().insert(ERROR, HeaderValue::from_static(what));
    response
}

/// Milliseconds as JSON gives them, as an integer.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a time in milliseconds fits an i64; what does not is far off anyway"
)]
fn millis_of(value: f64) -> i64 {
    if value.is_finite() { value as i64 } else { i64::MIN }
}

fn now_millis() -> i64 {
    bson::DateTime::now().timestamp_millis()
}

fn now_seconds() -> u64 {
    u64::try_from(now_millis() / 1000).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_its_head_then_its_body() {
        let mut plain = 5_u32.to_be_bytes().to_vec();
        plain.extend_from_slice(b"{\"a\":1}");
        assert_eq!(split(&plain), Some((&b"{\"a\":"[..], &b"1}"[..])));
        assert_eq!(split(&[0, 0, 0, 9, b'{']), None);
        assert_eq!(split(&[0, 0]), None);
        assert_eq!(split(&[0, 0, 0, 0]), Some((&b""[..], &b""[..])));
    }

    #[test]
    fn a_request_is_taken_once_by_its_place_in_its_session_or_by_its_nonce() {
        let channel = Channel::new("secret");
        let session = SessionKey::from_bytes([7; 32]).expect("a key");
        let other = SessionKey::from_bytes([8; 32]).expect("a key");
        let head = |head: Value| match head {
            Value::Object(head) => head,
            _ => panic!("an object"),
        };
        let nonce = |byte: u8| channel::encode(&[byte; REQUEST_NONCE_LEN]);
        let now = 1_000_000;
        // A request which says its place : once, whatever random bytes it says besides.
        let counted = head(json!({ "c": 1, "n": nonce(1) }));
        assert_eq!(channel.seen(&session, &counted, now), Some(Seen::First));
        assert_eq!(channel.seen(&session, &counted, now), Some(Seen::Again));
        assert_eq!(channel.seen(&session, &head(json!({ "c": 1, "n": nonce(2) })), now), Some(Seen::Again));
        assert_eq!(channel.seen(&session, &head(json!({ "c": 2 })), now), Some(Seen::First));
        // The same place in another session is another request.
        assert_eq!(channel.seen(&other, &counted, now), Some(Seen::First));
        // A request of a panel which does not count yet : once by its random bytes, in whatever session.
        let uncounted = head(json!({ "n": nonce(3) }));
        assert_eq!(channel.seen(&session, &uncounted, now), Some(Seen::First));
        assert_eq!(channel.seen(&session, &uncounted, now), Some(Seen::Again));
        assert_eq!(channel.seen(&other, &uncounted, now), Some(Seen::Again));
        // What is no place, and what is no nonce : the request is not taken. A place which is written wrong is not
        // passed over for the nonce next to it.
        for wrong in [
            json!({ "c": 0, "n": nonce(4) }),
            json!({ "c": -1, "n": nonce(4) }),
            json!({ "c": 1.5, "n": nonce(4) }),
            json!({ "c": "3", "n": nonce(4) }),
            json!({ "c": null, "n": nonce(4) }),
            json!({ "c": 9_007_199_254_740_992_u64, "n": nonce(4) }),
            json!({}),
            json!({ "n": 5 }),
            json!({ "n": "short" }),
            json!({ "n": channel::encode(&[1; REQUEST_NONCE_LEN + 1]) }),
        ] {
            assert_eq!(channel.seen(&session, &head(wrong.clone()), now), None, "{wrong}");
        }
        assert_eq!(channel.seen(&session, &head(json!({ "c": LARGEST_COUNT })), now), Some(Seen::First));
        // Once a request sent with it would be refused for its time, a nonce goes.
        assert_eq!(channel.seen(&session, &uncounted, now + SEEN_FOR_MS + 61_000), Some(Seen::First));
    }

    #[test]
    fn the_request_inside_keeps_the_connection_and_takes_its_own_headers() {
        let mut outer = HeaderMap::new();
        outer.insert("host", HeaderValue::from_static("example.com"));
        outer.insert("x-forwarded-for", HeaderValue::from_static("10.0.0.1"));
        outer.insert("content-type", HeaderValue::from_static("application/octet-stream"));
        outer.insert("content-length", HeaderValue::from_static("99"));
        outer.insert("accept-encoding", HeaderValue::from_static("gzip"));
        outer.insert("x-am-secure", HeaderValue::from_static("ticket"));
        outer.insert("user-agent", HeaderValue::from_static("browser"));
        let head = json!({
            "m": "POST",
            "u": "/api/sites/users/login?x=1",
            "h": { "Content-Type": "application/json", "host": "evil", "authorization": "token", "x-forwarded-for": "1.1.1.1", "x-number": 5 },
        });
        let Value::Object(head) = head else { panic!("an object") };
        let request = inner_request(&head, &outer, b"{}").expect("a request");
        assert_eq!(request.method(), Method::POST);
        assert_eq!(request.uri().path(), "/api/sites/users/login");
        assert_eq!(request.uri().query(), Some("x=1"));
        let headers = request.headers();
        assert_eq!(headers["host"], "example.com");
        assert_eq!(headers["x-forwarded-for"], "10.0.0.1");
        assert_eq!(headers["content-type"], "application/json");
        assert_eq!(headers["authorization"], "token");
        assert_eq!(headers["user-agent"], "browser");
        assert_eq!(headers["x-number"], "5");
        assert!(!headers.contains_key("content-length"));
        assert!(!headers.contains_key("accept-encoding"));
        assert!(!headers.contains_key("x-am-secure"));
        assert!(request.extensions().get::<Secured>().is_some());

        let to_itself = json!({ "m": "POST", "u": "/api/secure/request" });
        let Value::Object(to_itself) = to_itself else { panic!("an object") };
        assert!(inner_request(&to_itself, &outer, b"").is_err());
        let no_path = json!({ "m": "GET", "u": "http://example.com/x" });
        let Value::Object(no_path) = no_path else { panic!("an object") };
        assert!(inner_request(&no_path, &outer, b"").is_err());
    }
}
