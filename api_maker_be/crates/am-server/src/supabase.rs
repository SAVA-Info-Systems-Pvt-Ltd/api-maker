//! The Supabase-compatible endpoints of the project this server runs (`/rest/v1`, `/auth/v1`, `/storage/v1`,
//! `/realtime/v1`, `/functions/v1`) : the request read whole, answered by [`am_core::supabase`].

use std::net::SocketAddr;
use std::sync::Arc;

use bytes::Bytes;
use http::{Request, Response, StatusCode};

use crate::AppState;
use crate::body::Body;
use crate::intake::Whole;
use crate::routes::Inbound;

/// The most a body of these endpoints may be : the largest upload a bucket of Supabase takes by default (50 MiB),
/// unless `uploadLimit` says more.
const MOST: u64 = 50 * 1024 * 1024;

/// Whether the request is for one of the endpoints, and the server runs a project.
#[must_use]
pub fn is_for(state: &AppState, path: &str) -> bool {
    am_core::supabase::is_endpoint(path) && state.core.supabase.get().is_some()
}

/// Answers a request of the endpoints.
pub async fn serve(state: &Arc<AppState>, request: Request<Inbound>, remote: SocketAddr, tls: bool) -> Response<Body> {
    let (parts, inbound) = request.into_parts();
    let limit = usize::try_from(MOST.max(state.settings.am.upload_limit)).unwrap_or(usize::MAX);
    let said = parts
        .headers
        .get(http::header::CONTENT_LENGTH)
        .and_then(|length| length.to_str().ok())
        .and_then(|length| length.trim().parse::<u64>().ok());
    let mut _held = crate::intake::Held::default();
    let body: Bytes = match inbound {
        Inbound::Read(bytes) => bytes,
        Inbound::Incoming(incoming) => match state.intake.read_whole(incoming, said, limit).await {
            Whole::Read(bytes, held) => {
                _held = held;
                bytes
            }
            Whole::TooLong => {
                return plain(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    r#"{"statusCode":"413","error":"Payload too large","message":"The object exceeded the maximum allowed size"}"#,
                );
            }
            Whole::TooSlow => return plain(StatusCode::REQUEST_TIMEOUT, ""),
            Whole::Busy => return plain(StatusCode::SERVICE_UNAVAILABLE, r#"{"message":"The server is busy"}"#),
            Whole::Failed(_) => {
                return plain(StatusCode::BAD_REQUEST, r#"{"message":"The request body could not be read."}"#);
            }
        },
    };
    let asked = asked_of(&parts, body, remote, tls);
    let core = Arc::clone(&state.core);
    // The request runs as a task of its own : a caller who goes away does not stop a write half way.
    let answered = tokio::spawn(async move { am_core::supabase::handle(&core, asked).await }).await;
    match answered {
        Ok(Some(answer)) => response_of_answer(answer),
        _ => plain(StatusCode::INTERNAL_SERVER_ERROR, r#"{"message":"Internal server error."}"#),
    }
}

/// A request as the endpoints take it. One which came over TLS says so as a proxy says it (`x-forwarded-proto`), also
/// when this server is where the TLS ends : the addresses an answer names begin with it.
fn asked_of(parts: &http::request::Parts, body: Bytes, remote: SocketAddr, tls: bool) -> am_core::supabase::Asked {
    const SCHEME: &str = "x-forwarded-proto";
    let mut asked = am_core::supabase::Asked {
        method: parts.method.as_str().to_owned(),
        path: parts.uri.path().to_owned(),
        query: parts.uri.query().unwrap_or_default().to_owned(),
        headers: parts
            .headers
            .iter()
            .map(|(name, value)| (name.as_str().to_ascii_lowercase(), am_core::supabase::letters_of(value.as_bytes())))
            .collect(),
        body,
        remote: remote.ip(),
    };
    if tls {
        asked.headers.retain(|(name, _)| name != SCHEME);
        asked.headers.push((SCHEME.to_owned(), "https".to_owned()));
    }
    asked
}

/// The response of an answer : whole, or as it comes. A caller who goes away drops the body, and with it the call of the
/// function which makes it.
fn response_of_answer(answer: am_core::supabase::Answer) -> Response<Body> {
    match answer {
        am_core::supabase::Answer::Whole(reply) => response_of(reply.status, reply.headers, Body::full(reply.body)),
        am_core::supabase::Answer::Streamed { status, headers, body } => {
            response_of(status, headers, Body::Stream(body))
        }
    }
}

/// Whether a path is the one of an Edge Function, and the server runs a project : a WebSocket there is the function's.
#[must_use]
pub fn is_function(state: &AppState, path: &str) -> bool {
    am_core::supabase::from_one_slash(path).starts_with("/functions/v1/") && state.core.supabase.get().is_some()
}

/// Opens a WebSocket of an Edge Function : the function makes the handshake (`Deno.upgradeWebSocket`), then what either
/// side sends goes to the other as it is. What the gateway or the function answers instead is answered.
pub async fn function_upgrade(
    state: &Arc<AppState>,
    request: Request<hyper::body::Incoming>,
    remote: SocketAddr,
    tls: bool,
    room: crate::intake::Connection,
) -> Response<Body> {
    let Some(context) = state.core.supabase.get() else { return plain(StatusCode::NOT_FOUND, "{}") };
    let (parts, incoming) = request.into_parts();
    let mut asked = asked_of(&parts, Bytes::new(), remote, tls);
    asked.path = am_core::supabase::single_slashes(&asked.path).into_owned();
    let now = chrono::Utc::now().timestamp();
    let mut socket = match am_core::supabase::functions::socket(&context, &asked, now).await {
        Ok(socket) => socket,
        Err(answer) => return response_of_answer(answer),
    };
    let upgrading = hyper::upgrade::on(Request::from_parts(parts, incoming));
    tokio::spawn(async move {
        // The socket is the connection it came on : it holds its room until it closes.
        let _room = room;
        match upgrading.await {
            Ok(upgraded) => {
                let mut caller = hyper_util::rt::TokioIo::new(upgraded);
                let _ = tokio::io::copy_bidirectional(&mut caller, &mut socket.connection).await;
            }
            Err(error) => tracing::debug!(%error, "functions : the socket was not upgraded"),
        }
    });
    let mut response = response_of(101, socket.headers, Body::Empty);
    let answer = response.headers_mut();
    answer.insert(http::header::UPGRADE, http::HeaderValue::from_static("websocket"));
    answer.insert(http::header::CONNECTION, http::HeaderValue::from_static("Upgrade"));
    response
}

/// A response of the endpoints : a header which can not be one is left out, and [`REASON`](am_core::supabase::REASON) stands beside
/// the status.
fn response_of(status: u16, headers: Vec<(String, String)>, body: Body) -> Response<Body> {
    let mut response = Response::new(body);
    *response.status_mut() = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    for (name, value) in headers {
        if name == am_core::supabase::REASON {
            if let Ok(words) = hyper::ext::ReasonPhrase::try_from(value.into_bytes()) {
                response.extensions_mut().insert(words);
            }
            continue;
        }
        if let (Ok(name), Some(value)) =
            (http::HeaderName::from_bytes(name.as_bytes()), am_core::supabase::header_of(&value))
        {
            response.headers_mut().append(name, value);
        }
    }
    response
}

fn plain(status: StatusCode, body: &'static str) -> Response<Body> {
    let mut response = Response::new(Body::from(body));
    *response.status_mut() = status;
    response.headers_mut().insert(http::header::CONTENT_TYPE, http::HeaderValue::from_static("application/json"));
    response
}

/// Serves the mail catcher of the project (Mailpit's HTTP API) on its port (`[mail] port`, 54324 by default), on
/// 127.0.0.1 unless `[mail] bind` says another address, until the server stops. It holds the codes people sign in with :
/// an API which is open to others does not open it. Nothing when the server runs no project, or the port is taken (said
/// in the log).
pub fn serve_mail(state: &Arc<AppState>, stop: tokio::sync::watch::Receiver<bool>) {
    let Some(context) = state.core.supabase.get() else { return };
    let port = context.project.mail_port;
    let bind = context.project.mail_bind.clone();
    let state = Arc::clone(state);
    tokio::spawn(async move {
        let address = format!("{bind}:{port}");
        let listener = match tokio::net::TcpListener::bind(&address).await {
            Ok(listener) => listener,
            Err(error) => {
                tracing::warn!(%error, %address, "the mail catcher of the project can not listen : its mails stay in the engine");
                return;
            }
        };
        tracing::info!("✅ Mail catcher (Mailpit's API) of the project : http://{address}");
        let mut stop = stop;
        loop {
            let accepted = tokio::select! {
                accepted = listener.accept() => accepted,
                _ = stop.wait_for(|stopped| *stopped) => return,
            };
            let Ok((stream, remote)) = accepted else { continue };
            let state = Arc::clone(&state);
            tokio::spawn(async move {
                let service = hyper::service::service_fn(move |request: Request<hyper::body::Incoming>| {
                    let state = Arc::clone(&state);
                    async move {
                        use http_body_util::BodyExt as _;
                        let (parts, incoming) = request.into_parts();
                        let body = incoming.collect().await.map(|collected| collected.to_bytes()).unwrap_or_default();
                        let asked = am_core::supabase::Asked {
                            method: parts.method.as_str().to_owned(),
                            path: parts.uri.path().to_owned(),
                            query: parts.uri.query().unwrap_or_default().to_owned(),
                            headers: Vec::new(),
                            body,
                            remote: remote.ip(),
                        };
                        let reply = am_core::supabase::handle_mail(&state.core, asked).await;
                        let mut response = match reply {
                            Some(reply) => response_of(reply.status, reply.headers, Body::full(reply.body)),
                            None => plain(StatusCode::NOT_FOUND, "{}"),
                        };
                        response
                            .headers_mut()
                            .insert(http::header::ACCESS_CONTROL_ALLOW_ORIGIN, http::HeaderValue::from_static("*"));
                        Ok::<_, std::convert::Infallible>(response)
                    }
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(hyper_util::rt::TokioIo::new(stream), service)
                    .await;
            });
        }
    });
}

/// The path of the socket of Realtime's channels.
const REALTIME_SOCKET: &str = "/realtime/v1/websocket";
/// The most a frame or a message of a client of the channels may be.
const MOST_MESSAGE: usize = 8 * 1024 * 1024;
/// How long a client of the channels may say nothing (its heartbeat comes every 25 to 30 s) before it is closed.
const SILENCE: std::time::Duration = std::time::Duration::from_secs(120);

/// Whether a request asks to become a socket of Realtime's channels, and the server runs a project.
#[must_use]
pub fn is_realtime_socket(state: &AppState, request: &Request<hyper::body::Incoming>) -> bool {
    let path = am_core::supabase::from_one_slash(request.uri().path());
    (path == REALTIME_SOCKET || path.strip_prefix(REALTIME_SOCKET) == Some("/"))
        && state.core.supabase.get().is_some()
        && crate::ws::is_upgrade(request.headers())
}

/// Answers a request for the socket of the channels : `101 Switching Protocols`, the socket then served on a task of
/// its own ; `401` without a key of the project ; `400` for no valid handshake.
pub fn realtime_upgrade(
    state: &Arc<AppState>,
    mut request: Request<hyper::body::Incoming>,
    room: crate::intake::Connection,
) -> Response<Body> {
    use http::header::{
        CONNECTION, SEC_WEBSOCKET_ACCEPT, SEC_WEBSOCKET_KEY, SEC_WEBSOCKET_PROTOCOL, SEC_WEBSOCKET_VERSION, UPGRADE,
    };
    let Some(context) = state.core.supabase.get() else { return plain(StatusCode::NOT_FOUND, "{}") };
    let headers = request.headers();
    let key = headers.get(SEC_WEBSOCKET_KEY).and_then(|key| key.to_str().ok()).filter(|key| !key.is_empty());
    let version = headers.get(SEC_WEBSOCKET_VERSION).and_then(|value| value.to_str().ok()).map(str::trim);
    let (Some(key), Some("13"), true) = (key, version, request.method() == http::Method::GET) else {
        return plain(StatusCode::BAD_REQUEST, r#"{"message":"Bad Request"}"#);
    };
    let accept = sockudo_ws::handshake::generate_accept_key(key);
    let protocol = headers
        .get(SEC_WEBSOCKET_PROTOCOL)
        .and_then(|value| value.to_str().ok())
        .and_then(|offered| offered.split(',').map(str::trim).find(|protocol| !protocol.is_empty()))
        .and_then(|protocol| http::HeaderValue::from_str(protocol).ok());
    let named: Vec<(String, String)> = headers
        .iter()
        .filter_map(|(name, value)| {
            value.to_str().ok().map(|value| (name.as_str().to_ascii_lowercase(), value.to_owned()))
        })
        .collect();
    let query = request.uri().query().unwrap_or_default().to_owned();
    let now = chrono::Utc::now().timestamp();
    let (socket, outbox) = match am_core::supabase::realtime::Socket::open(&context, &query, &named, now) {
        Ok(opened) => opened,
        Err(reply) => return response_of(reply.status, reply.headers, Body::full(reply.body)),
    };
    let upgrading = hyper::upgrade::on(&mut request);
    tokio::spawn(async move {
        // The socket is the connection it came on : it holds its room until it closes.
        let _room = room;
        match upgrading.await {
            Ok(upgraded) => serve_channels(hyper_util::rt::TokioIo::new(upgraded), socket, outbox).await,
            Err(error) => tracing::debug!(%error, "realtime : the socket was not upgraded"),
        }
    });
    let mut response = Response::new(Body::Empty);
    *response.status_mut() = StatusCode::SWITCHING_PROTOCOLS;
    let answer = response.headers_mut();
    answer.insert(UPGRADE, http::HeaderValue::from_static("websocket"));
    answer.insert(CONNECTION, http::HeaderValue::from_static("Upgrade"));
    if let Ok(accept) = http::HeaderValue::from_str(&accept) {
        answer.insert(SEC_WEBSOCKET_ACCEPT, accept);
    }
    if let Some(protocol) = protocol {
        answer.insert(SEC_WEBSOCKET_PROTOCOL, protocol);
    }
    response
}

/// Serves a socket of the channels : what the client sends goes to its [`Socket`](am_core::supabase::realtime::Socket)
/// in order, what it is sent is written as it comes. Ends when either side closes, or the client says nothing for
/// too long.
async fn serve_channels<S>(
    io: S,
    mut socket: am_core::supabase::realtime::Socket,
    mut outbox: tokio::sync::mpsc::Receiver<am_core::supabase::realtime::Out>,
) where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    use am_core::supabase::realtime::Out;
    use sockudo_ws::protocol::{Message, Protocol, Role};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    let (mut reader, mut writer) = tokio::io::split(io);
    let mut protocol = Protocol::new(Role::Server, MOST_MESSAGE, MOST_MESSAGE);
    let mut read = bytes::BytesMut::with_capacity(8 * 1024);
    let mut written = bytes::BytesMut::with_capacity(8 * 1024);
    let mut heard = tokio::time::Instant::now();
    let mut check = tokio::time::interval(std::time::Duration::from_secs(10));
    'serving: loop {
        written.clear();
        tokio::select! {
            out = outbox.recv() => {
                let Some(out) = out else { break 'serving };
                let message = match out {
                    Out::Text(text) => Message::text(text),
                    Out::Binary(bytes) => Message::binary(bytes),
                };
                if protocol.encode_message(&message, &mut written).is_err() || writer.write_all(&written).await.is_err() {
                    break 'serving;
                }
            }
            got = reader.read_buf(&mut read) => {
                match got {
                    Ok(0) | Err(_) => break 'serving,
                    Ok(_) => {}
                }
                heard = tokio::time::Instant::now();
                let Ok(messages) = protocol.process(&mut read) else {
                    let _ = protocol.encode_message(&Message::Close(Some(sockudo_ws::error::CloseReason { code: 1002, reason: String::new() })), &mut written);
                    let _ = writer.write_all(&written).await;
                    break 'serving;
                };
                for message in messages {
                    match message {
                        Message::Text(text) => socket.text(&String::from_utf8_lossy(&text)).await,
                        Message::Binary(bytes) => socket.binary(&bytes).await,
                        Message::Ping(data) => {
                            written.clear();
                            protocol.encode_pong(&data, &mut written);
                            if writer.write_all(&written).await.is_err() {
                                break 'serving;
                            }
                        }
                        Message::Pong(_) => {}
                        Message::Close(_) => {
                            written.clear();
                            protocol.encode_close_response(&mut written);
                            let _ = writer.write_all(&written).await;
                            break 'serving;
                        }
                    }
                }
            }
            () = am_core::supabase::realtime::until(socket.due()) => socket.on_time().await,
            _ = check.tick() => {
                if heard.elapsed() >= SILENCE {
                    let _ = protocol.encode_message(&Message::Close(Some(sockudo_ws::error::CloseReason { code: 1000, reason: String::new() })), &mut written);
                    let _ = writer.write_all(&written).await;
                    break 'serving;
                }
            }
        }
    }
    let _ = writer.shutdown().await;
    socket.closed().await;
}

/// Serves the local socket of the project (`api_maker/.run/engine.sock`) until the server stops : made readable and
/// writable by its owner alone, a client of another user refused, each request checked for the local token
/// ([`crate::server::served_local`]). Nothing when the server runs no project.
#[cfg(unix)]
pub fn serve_local(state: &Arc<AppState>, stop: tokio::sync::watch::Receiver<bool>) {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
    let Some(context) = state.core.supabase.get() else { return };
    let path = context.local.socket.clone();
    let token: Arc<str> = Arc::from(context.local.token.as_str());
    let state = Arc::clone(state);
    tokio::spawn(async move {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        // A socket an engine left when it went is taken over.
        let _ = std::fs::remove_file(&path);
        let listener = match tokio::net::UnixListener::bind(&path) {
            Ok(listener) => listener,
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "the local socket of the project can not be made : clients use the TCP port");
                return;
            }
        };
        if let Err(error) = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)) {
            tracing::warn!(%error, "the local socket of the project could not be made private : it is closed");
            let _ = std::fs::remove_file(&path);
            return;
        }
        let owner = std::fs::metadata(&path).map(|metadata| metadata.uid()).ok();
        tracing::info!("✅ Local socket of the project : {}", path.display());
        let builder = crate::server::http1_builder();
        let mut stopping = stop.clone();
        loop {
            let accepted = tokio::select! {
                accepted = listener.accept() => accepted,
                _ = stopping.wait_for(|stopped| *stopped) => break,
            };
            let Ok((stream, _)) = accepted else { continue };
            // Only the user who runs the engine : what the mode of the file says, checked again on the peer.
            let peer = stream.peer_cred().ok().map(|peer| peer.uid());
            if owner.is_none() || peer != owner {
                tracing::warn!(?peer, "a client of another user was refused on the local socket");
                continue;
            }
            tokio::spawn(crate::server::served_local(
                &builder,
                stop.clone(),
                Arc::clone(&state),
                stream,
                Arc::clone(&token),
            ));
        }
        let _ = std::fs::remove_file(&path);
    });
}
