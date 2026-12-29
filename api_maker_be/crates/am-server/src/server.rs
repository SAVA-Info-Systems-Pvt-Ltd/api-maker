//! The listening socket and its connections : one port for everything, the APIs, the encrypted channel of the admin
//! panel ([`crate::secure`]) and the web sockets ([`crate::ws`]).
//!
//! Every listener accepts with the same rules ([`accepting`]) : room for one more connection first (`intake`), and no
//! more than [`ACCEPTED_AHEAD`] connections accepted ahead of the ones looked at. A connection is served by
//! [`served`], compiled once for each kind of stream and of connection (plain or TLS, one address or not) : the
//! connection of a client of port 38246 runs the code it always ran.

use std::convert::Infallible;
use std::future::Future;
use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::time::Duration;

use futures_util::FutureExt as _;
use http::header::{CONNECTION, HeaderName, HeaderValue};
use http::{Request, Response, StatusCode};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use socket2::{Domain, Protocol, Socket, Type};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};

use crate::AppState;
use crate::body::Body;
use crate::envelope::{ResponseError, error_response};
use crate::intake::Connection;
use crate::routes::Inbound;
use crate::{cors, routes, secure, ws};

/// An idle connection is closed after this long, and clients are told so, so they stop using it first.
const KEEP_ALIVE_TIMEOUT: Duration = Duration::from_secs(72);
const KEEP_ALIVE: HeaderName = HeaderName::from_static("keep-alive");
const KEEP_ALIVE_VALUE: HeaderValue = HeaderValue::from_static("timeout=72");
const CONNECTION_KEEP_ALIVE: HeaderValue = HeaderValue::from_static("keep-alive");

/// Connections waiting to be accepted before the operating system refuses new ones : room for the clients of web
/// socket events which all come back at once when a server was restarted. The operating system takes no more than
/// its own limit (`net.core.somaxconn` on Linux).
pub(crate) const BACKLOG: i32 = 16_384;

/// How long the listener waits after a connection could not be accepted, and how often it says so at most.
const ACCEPT_PAUSE: Duration = Duration::from_millis(50);
const ACCEPT_WARNING_EVERY: Duration = Duration::from_secs(10);

/// How long requests in flight get to finish when the server stops.
pub const SHUTDOWN_GRACE: Duration = Duration::from_secs(30);

/// How many connections are accepted ahead of the ones which are looked at. Accepting one costs next to nothing,
/// and what serves it takes some ten kilobytes from then on (its task, the room its answers are written from) until
/// its request is read : the clients of a server which was restarted all come back in the same seconds, and
/// accepted as fast as they came, sixty thousand of them held three times the memory they hold once they are in,
/// on a machine which had no such memory. The others wait where they cost the process nothing : in the queue of
/// the operating system.
pub(crate) const ACCEPTED_AHEAD: usize = 1024;

/// The server : a bound socket, ready to serve.
#[derive(Debug)]
pub struct Server {
    state: Arc<AppState>,
    listener: TcpListener,
    /// Says when to stop : every open connection holds a receiver.
    stop: watch::Sender<bool>,
    /// The memory the kernel gives the TCP connections of the machine is kept for this server's ([`crate::tcp_memory`]) :
    /// not for the private port of an engine an app loaded, which a handful of processes of the app reach.
    keeps_tcp_memory: bool,
}

/// A listening socket bound with the rules of the server : every address (IPv6, and IPv4 through it), the address
/// taken again at once after a restart, the queue of [`BACKLOG`] connections. The socket a restart kept for this port
/// is taken instead, when there is one ([`am_edge::handoff`]).
///
/// # Errors
///
/// When the address can not be bound.
pub(crate) fn listen(address: SocketAddr) -> io::Result<std::net::TcpListener> {
    if let Some(kept) = am_edge::handoff::take(address.port()).filter(|_| address.port() != 0) {
        return Ok(kept);
    }
    let socket = Socket::new(Domain::for_address(address), Type::STREAM, Some(Protocol::TCP))?;
    if address.is_ipv6() {
        socket.set_only_v6(false)?;
    }
    socket.set_reuse_address(true)?;
    socket.set_nonblocking(true)?;
    socket.bind(&address.into())?;
    socket.listen(BACKLOG)?;
    Ok(socket.into())
}

/// A port on every address of the machine : IPv6 and IPv4, IPv4 only where the machine has no IPv6.
///
/// # Errors
///
/// When the port can not be bound, most often because another process listens on it.
pub(crate) fn listen_everywhere(port: u16) -> io::Result<std::net::TcpListener> {
    match listen(SocketAddr::from((Ipv6Addr::UNSPECIFIED, port))) {
        Ok(bound) => Ok(bound),
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => Err(error),
        Err(_) => listen(SocketAddr::from((Ipv4Addr::UNSPECIFIED, port))),
    }
}

impl Server {
    /// Binds the port of the settings on every address of the machine, IPv6 and IPv4 : a proxy or a browser which
    /// reaches `localhost` by `::1` finds it too. IPv4 only where the machine has no IPv6.
    ///
    /// # Errors
    ///
    /// When the port can not be bound, most often because another process listens on it.
    pub fn bind(state: Arc<AppState>) -> io::Result<Self> {
        let port = state.settings.am.port;
        Self::of(state, listen_everywhere(port)?)
    }

    /// Binds the given address. Port `0` takes a free port, see [`Server::local_addr`]. An IPv6 address takes
    /// IPv4 connections as well.
    ///
    /// # Errors
    ///
    /// When the address can not be bound.
    pub fn bind_to(state: Arc<AppState>, address: SocketAddr) -> io::Result<Self> {
        Self::of(state, listen(address)?)
    }

    /// Serves on a socket bound already : the private port of an engine an app loaded (crate am-library), a port of
    /// 127.0.0.1 the process took itself before its settings were read. The settings of the kernel are not touched for it.
    ///
    /// # Errors
    ///
    /// When the socket can not be made non-blocking, or handed to the runtime.
    pub fn private(state: Arc<AppState>, listener: std::net::TcpListener) -> io::Result<Self> {
        let mut server = Self::of(state, listener)?;
        server.keeps_tcp_memory = false;
        Ok(server)
    }

    fn of(state: Arc<AppState>, listener: std::net::TcpListener) -> io::Result<Self> {
        listener.set_nonblocking(true)?;
        let (stop, _) = watch::channel(false);
        Ok(Self { state, listener: TcpListener::from_std(listener)?, stop, keeps_tcp_memory: true })
    }

    /// The address the server listens on.
    ///
    /// # Errors
    ///
    /// When the operating system can not tell.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// What tells the connections of the mail port and of the local socket of a project that the server stops : each
    /// one subscribes when it starts and holds its receiver while it is open, and the server waits for them as for its
    /// own. Nothing else may keep a receiver for longer : the stop would wait for it the whole [`SHUTDOWN_GRACE`].
    #[must_use]
    pub fn stop_signal(&self) -> watch::Sender<bool> {
        self.stop.clone()
    }

    /// Serves requests and web sockets until `shutdown` completes. The web sockets are then told the process stops
    /// and are closed, while the requests in flight finish.
    pub async fn serve(self, shutdown: impl Future<Output = ()>) {
        drop(self.serve_and_keep(shutdown).await);
    }

    /// [`Server::serve`], the listening socket given back when the process restarts itself.
    ///
    /// When the process restarts itself (a restart asked from the admin panel, a deployment), the listening socket is
    /// given back instead of being closed, for the next program ([`am_edge::handoff`]) : the clients which come
    /// meanwhile wait in the queue of the kernel. On a real stop it is closed at once : new connections are refused
    /// while the open ones finish.
    pub async fn serve_and_keep(self, shutdown: impl Future<Output = ()>) -> Option<std::net::TcpListener> {
        let Self { state, listener, stop, keeps_tcp_memory } = self;
        let builder = http1_builder();
        // Every open connection holds a receiver : the sender says when to stop, and knows when they are all gone.
        let stopping = stop.subscribe();

        // The memory the kernel gives its TCP connections is kept above what the open connections need.
        let keeping = keeps_tcp_memory.then(|| tokio::spawn(crate::tcp_memory::keep(Arc::clone(&state))));

        // The connections which were accepted and are not looked at yet ([`ACCEPTED_AHEAD`]).
        let ahead = Arc::new(Semaphore::new(ACCEPTED_AHEAD));
        accepting(&state, &listener, &ahead, shutdown, |stream, remote, room, looked_at| {
            serve_connection(&builder, stopping.clone(), Arc::clone(&state), stream, remote, room, looked_at);
        })
        .await;

        // A restart keeps the socket for the next program; a stop refuses new connections while the open ones finish.
        let keep = state.core.restart.is_asked() && cfg!(unix);
        let kept = if keep { listener.into_std().ok() } else { None };
        if let Some(keeping) = keeping {
            keeping.abort();
        }
        drop(stopping);
        let open = stop.receiver_count();
        let _ = stop.send(true);
        let sockets = state.ws.close_all(&state.core);
        let requests = async {
            tokio::select! {
                () = stop.closed() => tracing::info!(connections = open, "all connections closed"),
                () = tokio::time::sleep(SHUTDOWN_GRACE) => tracing::warn!("connections still open after {SHUTDOWN_GRACE:?}, closing them"),
            }
        };
        tokio::join!(sockets, requests);
        kept
    }
}

/// Accepts the connections of a listener until `shutdown` completes, with the rules of every port : room for one more
/// connection first (`intake`), and no more accepted ahead of the ones looked at than [`ACCEPTED_AHEAD`] (for every
/// port together : `ahead`). `accepted` gets each connection, its room, and its turn, which it gives back when its task
/// first runs. A handshake never runs here : in the task of its connection.
pub(crate) async fn accepting<F>(
    state: &AppState,
    listener: &TcpListener,
    ahead: &Arc<Semaphore>,
    shutdown: impl Future<Output = ()>,
    mut accepted: F,
) where
    F: FnMut(TcpStream, SocketAddr, Connection, Option<OwnedSemaphorePermit>),
{
    let mut shutdown = std::pin::pin!(shutdown);
    let mut refusals = Refusals::default();
    let mut full = Refusals::default();
    loop {
        // Room for one more connection first : what comes while there is none waits to be accepted, in the
        // queue of the operating system, and the process keeps the open files it needs for itself.
        let room = match state.intake.room_now() {
            Some(room) => room,
            None => {
                if let Some(since_last) = full.noted(std::time::Instant::now()) {
                    tracing::warn!(
                        open = ?state.intake.most_connections(), waited = since_last,
                        "as many connections are open as this server takes ('maxConnections') : new ones wait"
                    );
                }
                tokio::select! {
                    room = state.intake.room() => room,
                    () = &mut shutdown => break,
                }
            }
        };
        // And the ones which were accepted before it are looked at first, when many wait to be.
        let looked_at = tokio::select! {
            turn = Arc::clone(ahead).acquire_owned() => turn.ok(),
            () = &mut shutdown => break,
        };
        let connection = tokio::select! {
            connection = listener.accept() => connection,
            () = &mut shutdown => break,
        };
        match connection {
            Ok((stream, remote)) => accepted(stream, remote, room, looked_at),
            Err(error) => {
                // Out of file descriptors, or a connection reset before it was accepted : the next one may work.
                // A server which is out of them fails twenty times a second : it says so now and then.
                if let Some(since_last) = refusals.noted(std::time::Instant::now()) {
                    tracing::warn!(%error, failed = since_last, open_files = ?open_files_limit(), "connections could not be accepted");
                }
                tokio::time::sleep(ACCEPT_PAUSE).await;
            }
        }
    }
}

/// The connections which could not be accepted, counted between the times the listener says so.
#[derive(Debug, Default)]
struct Refusals {
    said_at: Option<std::time::Instant>,
    since: u64,
}

impl Refusals {
    /// Notes a connection which could not be accepted. Gives how many there were since the last time it was said,
    /// when it is time to say it again : the first one, then one line every [`ACCEPT_WARNING_EVERY`].
    fn noted(&mut self, now: std::time::Instant) -> Option<u64> {
        self.since += 1;
        if self.said_at.is_some_and(|said_at| now.duration_since(said_at) < ACCEPT_WARNING_EVERY) {
            return None;
        }
        self.said_at = Some(now);
        Some(std::mem::take(&mut self.since))
    }
}

/// How many files the process may have open, each connection being one : the limit as it is now (`ulimit -n`).
/// `None` where the operating system has no such limit, or does not tell.
#[must_use]
pub fn open_files_limit() -> Option<u64> {
    #[cfg(unix)]
    {
        rustix::process::getrlimit(rustix::process::Resource::Nofile).current
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// Raises the number of files the process may have open to the most it is allowed : every web socket which is
/// open is one. A process started by systemd with `LimitNOFILE` has that many already ; one started by hand, by
/// PM2 or in a container often has 1,024, and would take no more clients than that. Gives the limit as it is
/// after : the most connections the process can hold, less the files it has open for itself.
pub fn raise_open_files_limit() -> Option<u64> {
    #[cfg(unix)]
    {
        use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
        let Rlimit { current, maximum } = getrlimit(Resource::Nofile);
        // No limit at all is no limit to raise.
        let current = current?;
        for wanted in open_files_to_ask_for(current, maximum) {
            if setrlimit(Resource::Nofile, Rlimit { current: Some(wanted), maximum }).is_ok() {
                break;
            }
        }
        getrlimit(Resource::Nofile).current
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// The most open files the process asks for : what the service of the install script is given (`LimitNOFILE`).
#[cfg(unix)]
const MOST_OPEN_FILES: u64 = 1_048_576;

/// The limits of open files the process asks for, one after the other until one is taken, when it has `current`
/// and may have `maximum` : the most it may ask for, then half of it each time, as long as that is more than it
/// has. Where the most is no number (some systems say « unlimited » and mean a limit of the kernel which they do
/// not tell), a number which is plenty comes first.
#[cfg(unix)]
fn open_files_to_ask_for(current: u64, maximum: Option<u64>) -> impl Iterator<Item = u64> {
    let most = maximum.unwrap_or(MOST_OPEN_FILES).min(MOST_OPEN_FILES);
    std::iter::successors(Some(most), |wanted| Some(wanted / 2)).take_while(move |wanted| *wanted > current)
}

/// How many connections the firewall of the machine tracks at the same time (`net.netfilter.nf_conntrack_max` of
/// Linux) : a machine which runs Docker tracks every connection it has, the ones of this server too, and drops new
/// ones once its table is full (« nf_conntrack: table full, dropping packet »), whatever memory is left. A
/// connection which closed stays in the table for a while. `None` where nothing tracks them, or it can not be read.
#[must_use]
pub(crate) fn tracked_connections_limit() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/sys/net/netfilter/nf_conntrack_max").ok()?.trim().parse().ok()
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// The memory of the machine, in bytes (`MemTotal` of Linux). `None` where it can not be read.
#[must_use]
pub(crate) fn memory_of_the_machine() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let info = std::fs::read_to_string("/proc/meminfo").ok()?;
        let line = info.lines().find(|line| line.starts_with("MemTotal:"))?;
        line.split_whitespace().nth(1)?.parse::<u64>().ok().map(|kilobytes| kilobytes * 1024)
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// What a client of web socket events which waits is counted as when the server asks itself whether the memory of
/// the machine or the table of its firewall is what ends first : more than it holds (about 8.5 KB with its socket
/// in the kernel and its registration in Redis, as measured), so that the table is named only when it is the limit
/// for sure.
const BYTES_OF_A_WAITING_CLIENT: u64 = 12 * 1024;

/// What a server says about the connections the firewall of its machine tracks (`tracked`), when it takes `most`
/// connections on a machine of `memory` bytes : the sentence, and whether it is a warning. It is one when the
/// table holds fewer connections than the server takes and than the memory of the machine has room for : the
/// table is then what limits the clients, and new connections are dropped past it without a word to anybody.
#[must_use]
pub(crate) fn tracked_connections_said(
    tracked: Option<u64>,
    most: Option<usize>,
    memory: Option<u64>,
) -> Option<(bool, String)> {
    let tracked = tracked?;
    let most = most.map_or(u64::MAX, |most| most as u64);
    let fit = memory.map_or(u64::MAX, |memory| memory / BYTES_OF_A_WAITING_CLIENT);
    if tracked < most && tracked < fit {
        return Some((
            true,
            format!(
                "The firewall of this machine tracks {tracked} connections at most (net.netfilter.nf_conntrack_max), fewer \
                 than this server takes and than its memory has room for : past them the kernel drops new connections \
                 ('nf_conntrack: table full, dropping packet'), and a connection which closed counts for a while more. \
                 The install script gives it room ; by hand : sysctl -w net.netfilter.nf_conntrack_max=<number>."
            ),
        ));
    }
    Some((
        false,
        format!("the firewall of this machine tracks up to {tracked} connections (net.netfilter.nf_conntrack_max)"),
    ))
}

/// Serves one connection of the port of API Maker on a task of its own : its requests one after the other, until it
/// is upgraded to a web socket, ends, or the server stops (the request in flight then finishes, and the connection
/// closes). `looked_at` is given back when that task first runs : the listener accepts no further ahead than that
/// ([`ACCEPTED_AHEAD`]).
pub(crate) fn serve_connection(
    builder: &http1::Builder,
    stopping: watch::Receiver<bool>,
    state: Arc<AppState>,
    stream: TcpStream,
    remote: SocketAddr,
    room: Connection,
    looked_at: Option<OwnedSemaphorePermit>,
) {
    if let Err(error) = stream.set_nodelay(true) {
        tracing::debug!(%remote, %error, "TCP_NODELAY could not be set");
    }
    tokio::spawn(served::<TcpStream, false, false>(builder, stopping, state, stream, remote, room, looked_at));
}

/// What serves one connection for API Maker, to its end : its requests by [`handle`] over HTTP/1.1. `TLS` : the
/// connection is TLS; `ONE` : one address (one domain, HTTPS on the address of the server), where the admin panel's
/// files answer what no route takes. The connection of port 38246 is `served::<TcpStream, false, false>`.
pub(crate) fn served<IO, const TLS: bool, const ONE: bool>(
    builder: &http1::Builder,
    mut stopping: watch::Receiver<bool>,
    state: Arc<AppState>,
    stream: IO,
    remote: SocketAddr,
    room: Connection,
    looked_at: Option<OwnedSemaphorePermit>,
) -> impl Future<Output = ()> + 'static + use<IO, TLS, ONE>
where
    IO: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    // A client of IPv4 on the socket of IPv6 is named by its IPv4 address, as on a socket of IPv4.
    let remote = SocketAddr::new(remote.ip().to_canonical(), remote.port());
    // The room of the connection is held by its task, and by the web socket it becomes.
    let of_requests = room.clone();
    let service =
        service_fn(move |request| handle::<TLS, ONE>(Arc::clone(&state), request, remote, of_requests.clone()));
    let connection = builder.serve_connection(TokioIo::new(stream), service).with_upgrades();
    async move {
        let _room = room;
        // The connection is looked at now : the listener may accept one more.
        drop(looked_at);
        let mut connection = std::pin::pin!(connection);
        let ended = tokio::select! {
            ended = connection.as_mut() => ended,
            () = stopped(&mut stopping) => {
                connection.as_mut().graceful_shutdown();
                connection.await
            }
        };
        if let Err(error) = ended {
            tracing::debug!(%remote, %error, "a connection ended with an error");
        }
        // The receiver goes with the connection : the server knows it is closed.
        drop(stopping);
    }
}

/// Serves one connection of the local socket of a project (`api_maker/.run/engine.sock`) : as a connection of the port,
/// each request first checked for the local token of `engine.json` (`x-am-local-token`). The socket gives no more
/// rights than the port : the API key and the user's JWT still decide the role.
#[cfg(unix)]
pub(crate) fn served_local(
    builder: &http1::Builder,
    mut stopping: watch::Receiver<bool>,
    state: Arc<AppState>,
    stream: tokio::net::UnixStream,
    token: Arc<str>,
) -> impl Future<Output = ()> + 'static {
    let remote = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
    let room = Connection::default();
    let of_requests = room.clone();
    let service = service_fn(move |request: Request<Incoming>| {
        let state = Arc::clone(&state);
        let room = of_requests.clone();
        let token = Arc::clone(&token);
        async move {
            let given =
                request.headers().get(am_core::supabase::cli::LOCAL_TOKEN_HEADER).and_then(|value| value.to_str().ok());
            if given != Some(&*token) {
                let mut refused = Response::new(Body::from(
                    r#"{"message":"The local socket takes the token of .run/engine.json in x-am-local-token."}"#,
                ));
                *refused.status_mut() = StatusCode::UNAUTHORIZED;
                refused.headers_mut().insert(http::header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
                return Ok::<_, Infallible>(refused);
            }
            handle::<false, false>(state, request, remote, room).await
        }
    });
    let connection = builder.serve_connection(TokioIo::new(stream), service).with_upgrades();
    async move {
        let _room = room;
        let mut connection = std::pin::pin!(connection);
        let ended = tokio::select! {
            ended = connection.as_mut() => ended,
            () = stopped(&mut stopping) => {
                connection.as_mut().graceful_shutdown();
                connection.await
            }
        };
        if let Err(error) = ended {
            tracing::debug!(%error, "a connection of the local socket ended with an error");
        }
        drop(stopping);
    }
}

/// Completes when the server stops.
pub(crate) async fn stopped(stopping: &mut watch::Receiver<bool>) {
    let _ = stopping.wait_for(|stop| *stop).await;
}

/// The HTTP/1.1 of every connection : idle ones closed after [`KEEP_ALIVE_TIMEOUT`], pipelined answers flushed
/// together.
pub(crate) fn http1_builder() -> http1::Builder {
    let mut builder = http1::Builder::new();
    builder.timer(TokioTimer::new()).header_read_timeout(KEEP_ALIVE_TIMEOUT).pipeline_flush(true);
    builder
}

/// Answers one request : a web socket, the encrypted channel, or the route's answer, or "internal error" if the
/// route panicked, with the common headers. `TLS` : the connection is TLS, so `x-forwarded-proto` is not looked at;
/// `ONE` : the admin panel's files answer what no route takes.
async fn handle<const TLS: bool, const ONE: bool>(
    state: Arc<AppState>,
    request: Request<Incoming>,
    remote: SocketAddr,
    room: Connection,
) -> Result<Response<Body>, Infallible> {
    // A method the HTTP parser of Node.js does not know reaches no route : a client error, and the connection ends.
    if let Some(refused) = routes::unknown_method(request.method()) {
        return Ok(refused);
    }
    // The socket of Realtime's channels, when the server runs a project (`/realtime/v1/websocket`).
    if crate::supabase::is_realtime_socket(&state, &request) {
        return Ok(crate::supabase::realtime_upgrade(&state, request, room));
    }
    // A web socket, on any path : it is no request for an API.
    if ws::is_upgrade(request.headers()) {
        if crate::supabase::is_function(&state, request.uri().path()) {
            let tls = TLS || crate::security_headers::came_over_tls(request.headers());
            return Ok(Box::pin(crate::supabase::function_upgrade(&state, request, remote, tls, room)).await);
        }
        return Ok(ws::upgrade(&state, request, room, remote));
    }
    // A URL the router can not read is refused before any hook : without the headers of CORS.
    if let Some(mut refused) = routes::bad_url(request.uri()) {
        refused.headers_mut().insert(CONNECTION, CONNECTION_KEEP_ALIVE);
        refused.headers_mut().insert(KEEP_ALIVE, KEEP_ALIVE_VALUE);
        return Ok(refused);
    }
    let method = request.method().clone();
    let uri = request.uri().clone(); // shares the bytes of the request line, no copy.
    let over_tls = TLS || crate::security_headers::came_over_tls(request.headers());
    let answered = if secure::is_channel(&method, uri.path()) {
        AssertUnwindSafe(secure::serve(state, request, remote)).catch_unwind().await
    } else {
        let came = routes::Came { tls: over_tls, one_address: ONE };
        AssertUnwindSafe(routes::route(state, request.map(Inbound::Incoming), remote, came)).catch_unwind().await
    };
    let mut response = match answered {
        Ok(response) => response,
        Err(_) => {
            tracing::error!(%method, path = uri.path(), "a request handler panicked");
            error_response(&[ResponseError::new(StatusCode::INTERNAL_SERVER_ERROR, "Internal server error.")])
        }
    };

    // A website gives its pages the headers of CORS it wants : not the `*` every API carries.
    let of_a_website = response.extensions().get::<routes::WebsiteAnswer>().is_some();
    let headers = response.headers_mut();
    if !of_a_website {
        if uri.path().starts_with("/functions/v1/") { cors::complete(headers) } else { cors::apply(headers) }
    }
    // The answers of the admin panel say what a browser may do with them : the APIs of the accounts are answered
    // as their callers and their code make them.
    if crate::security_headers::is_of_the_panel(uri.path()) {
        crate::security_headers::of_a_panel_answer(over_tls, headers);
    }
    if !headers.contains_key(CONNECTION) {
        headers.insert(CONNECTION, CONNECTION_KEEP_ALIVE);
        headers.insert(KEEP_ALIVE, KEEP_ALIVE_VALUE);
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connections_which_can_not_be_accepted_are_said_now_and_then() {
        let start = std::time::Instant::now();
        let mut refusals = Refusals::default();
        // The first one is said at once.
        assert_eq!(refusals.noted(start), Some(1));
        // A server out of open files fails twenty times a second : not a word for the next ten seconds.
        for at in 1..200 {
            assert_eq!(refusals.noted(start + ACCEPT_PAUSE * at), None, "{at}");
        }
        // Then one line, with how many there were.
        assert_eq!(refusals.noted(start + ACCEPT_WARNING_EVERY), Some(200));
        assert_eq!(refusals.noted(start + ACCEPT_WARNING_EVERY + ACCEPT_PAUSE), None);
        assert_eq!(refusals.noted(start + ACCEPT_WARNING_EVERY * 2), Some(2));
    }

    #[test]
    fn the_table_of_the_firewall_is_named_when_it_is_what_limits_the_clients() {
        const GIB: u64 = 1 << 30;
        let most = Some(1_044_480);
        let warned = |tracked: u64, memory: u64| {
            tracked_connections_said(Some(tracked), most, Some(memory)).map(|(warning, _)| warning)
        };
        // A machine of 16 GiB as Linux sets it up : 262,144 connections tracked, memory for many more clients.
        assert_eq!(warned(262_144, 16 * GIB), Some(true));
        assert_eq!(warned(262_144, 64 * GIB), Some(true));
        // The same machine once the install script gave the table room : it is said, as a fact.
        assert_eq!(warned(2_097_152, 16 * GIB), Some(false));
        // A table which holds fewer connections than the server takes, on a machine whose memory ends first : the
        // tables the install script makes (128 connections for each MB of memory, 131,072 at the least).
        assert_eq!(warned(1_016_448, 8 * GIB), Some(false));
        assert_eq!(warned(131_072, GIB), Some(false));
        assert_eq!(warned(524_288, 4 * GIB), Some(false));
        // The tables Linux makes by itself on such machines hold fewer clients than their memory does.
        assert_eq!(warned(65_536, GIB), Some(true));
        assert_eq!(warned(262_144, 4 * GIB), Some(true));
        // A server which takes fewer connections than the table holds ('maxConnections').
        let (warning, said) = tracked_connections_said(Some(262_144), Some(10_000), Some(64 * GIB)).expect("said");
        assert!(!warning && said.contains("262144"), "{said}");
        // What is said names the number and the setting.
        let (_, said) = tracked_connections_said(Some(262_144), most, Some(32 * GIB)).expect("said");
        assert!(
            said.contains("262144") && said.contains("net.netfilter.nf_conntrack_max") && said.contains("table full"),
            "{said}"
        );
        // A server with no limit of its own, a machine whose memory is not known : the table is the limit.
        assert_eq!(tracked_connections_said(Some(262_144), None, None).map(|(warning, _)| warning), Some(true));
        // Nothing tracks the connections (no firewall, another system) : nothing is said.
        assert_eq!(tracked_connections_said(None, most, Some(16 * GIB)), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_most_open_files_are_asked_for_first() {
        let asked = |current: u64, maximum: Option<u64>| open_files_to_ask_for(current, maximum).collect::<Vec<_>>();
        // A process started with 1,024 which may have 524,288 (a container) : all of them, then less if they are refused.
        assert_eq!(asked(1024, Some(524_288)), [524_288, 262_144, 131_072, 65_536, 32_768, 16_384, 8192, 4096, 2048]);
        // No more than what a server needs, however many it may have.
        assert_eq!(asked(1024, Some(1 << 30)).first(), Some(&MOST_OPEN_FILES));
        assert_eq!(asked(256, None).first(), Some(&MOST_OPEN_FILES));
        assert_eq!(asked(256, None).last(), Some(&512));
        // A process which has all it may have, or as many as a server needs (the service of the install script), asks for nothing.
        assert_eq!(asked(4096, Some(4096)), [] as [u64; 0]);
        assert_eq!(asked(MOST_OPEN_FILES, None), [] as [u64; 0]);
        assert_eq!(asked(MOST_OPEN_FILES, Some(MOST_OPEN_FILES * 2)), [] as [u64; 0]);
        assert_eq!(asked(8192, Some(2048)), [] as [u64; 0]);
    }

    #[cfg(unix)]
    #[test]
    fn the_process_takes_as_many_open_files_as_it_is_allowed() {
        use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
        let Rlimit { current: before, maximum } = getrlimit(Resource::Nofile);
        let before = before.expect("a limit");
        // A process which was started with few (the tests of this crate need fewer) takes more by itself.
        let few = 2048.min(before);
        setrlimit(Resource::Nofile, Rlimit { current: Some(few), maximum })
            .expect("fewer open files are always allowed");
        assert_eq!(open_files_limit(), Some(few));
        let after = raise_open_files_limit().expect("a limit");
        assert_eq!(open_files_limit(), Some(after));
        if maximum.is_none_or(|maximum| maximum > few) {
            assert!(after > few, "{after} open files after, {few} before, {maximum:?} allowed");
        }
        // Raising it again changes nothing.
        assert_eq!(raise_open_files_limit(), Some(after));
        const { assert!(BACKLOG >= 4096) };
    }
}
