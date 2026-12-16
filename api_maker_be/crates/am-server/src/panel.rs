//! The admin panel (built), served by this server on a port of its own (`adminPanel.folder`, `adminPanel.port`).
//!
//! - A path which names no file is the page of the panel (`index.html`), so a route of the panel loads on a reload;
//!   a path with an extension which names no file is a 404 : a bundle which is missing must not come back as HTML.
//!   A folder with an `index.html` of its own is that page.
//! - `index.html` is never kept by browsers (`no-store`) : a new release is seen on the next load. Bundles whose names
//!   carry a hash are kept for a year (`immutable`); the other files are asked again each time (`no-cache`, `ETag`).
//! - The panel is built with `____BE_HOST_PORT____` and `____VERSION____` in its code : they are the settings of this
//!   server (`BE_HOST_PORT`, `version`), with `__ip_address__` the host the browser asked for. The panel reaches the web
//!   sockets at the same address, with `ws` or `wss`. A file which holds them is never kept for a year : the settings
//!   can change.
//! - The files are read once and kept, with their compressed forms (Brotli, gzip) made on the first request which
//!   takes them, until nothing asked for a file of the panel for ten minutes ([`Files::forget_unused`]) : the next
//!   visit reads them again. A new release is a new process.

use std::collections::HashMap;
use std::convert::Infallible;
use std::future::Future;
use std::hash::{Hash as _, Hasher as _};
use std::io;
use std::net::SocketAddr;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use bytes::Bytes;
use http::header::{
    ACCEPT_ENCODING, ALLOW, CACHE_CONTROL, CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_TYPE, ETAG, HOST, IF_NONE_MATCH,
    VARY, X_CONTENT_TYPE_OPTIONS,
};
use http::{HeaderMap, HeaderValue, Method, Request, Response, StatusCode};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::TcpListener;

use crate::body::Body;
use crate::compress::{Encoding, compressed};

/// The placeholders the panel is built with, by the setting each one is.
const BE_HOST_PORT: &str = "____BE_HOST_PORT____";
const VERSION: &str = "____VERSION____";
/// What `BE_HOST_PORT` says for "the host the browser asked for".
const IP_ADDRESS: &str = "__ip_address__";

/// Files smaller than this are sent as they are.
const COMPRESS_FROM: usize = 1024;
/// How many hosts files are kept for when the settings name `__ip_address__` : one per name of the server a browser
/// uses, more are let go (a client can send any `Host`).
const MOST_HOSTS: usize = 32;

const NO_STORE: HeaderValue = HeaderValue::from_static("no-store");
const NO_CACHE: HeaderValue = HeaderValue::from_static("no-cache");
const IMMUTABLE: HeaderValue = HeaderValue::from_static("public, max-age=31536000, immutable");
const NOSNIFF: HeaderValue = HeaderValue::from_static("nosniff");

/// The panel : a bound socket and the files it serves.
#[derive(Debug)]
pub struct Panel {
    listener: TcpListener,
    files: Arc<Files>,
}

impl Panel {
    /// The panel of the settings, bound on every address of the machine, `None` when the settings name no folder or
    /// no port (port 0).
    ///
    /// # Errors
    ///
    /// When the folder has no `index.html`, or the port can not be bound.
    pub fn bind(settings: &am_settings::Settings) -> io::Result<Option<Self>> {
        let panel = &settings.am.admin_panel;
        if panel.folder.trim().is_empty() || panel.port == 0 {
            return Ok(None);
        }
        let files = Files::new(PathBuf::from(panel.folder.trim()), &settings.am)?;
        let bound = crate::server::listen_everywhere(panel.port)?;
        bound.set_nonblocking(true)?;
        Ok(Some(Self { listener: TcpListener::from_std(bound)?, files: Arc::new(files) }))
    }

    /// A panel of the files of `folder` with these settings on `address` (port `0` takes a free one).
    ///
    /// # Errors
    ///
    /// When the folder has no `index.html`, or the address can not be bound.
    pub fn bind_to(folder: PathBuf, am: &am_settings::AmSettings, address: SocketAddr) -> io::Result<Self> {
        Ok(Self { listener: bind(address)?, files: Arc::new(Files::new(folder, am)?) })
    }

    /// The address the panel is served on.
    ///
    /// # Errors
    ///
    /// When the operating system can not tell.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// Serves the files until `shutdown` completes, then gives its listening socket back : the next program of a
    /// restart takes it ([`am_edge::handoff`]), anything else closes it.
    pub async fn serve(self, shutdown: impl Future<Output = ()>) -> Option<std::net::TcpListener> {
        let Self { listener, files } = self;
        let mut builder = http1::Builder::new();
        builder.timer(TokioTimer::new()).header_read_timeout(Duration::from_secs(30));
        let mut shutdown = std::pin::pin!(shutdown);
        // The files nobody asked for a while go (`Files::forget_unused`).
        let mut looks = tokio::time::interval(Duration::from_secs(60));
        loop {
            let accepted = tokio::select! {
                accepted = listener.accept() => accepted,
                _ = looks.tick() => {
                    files.forget_unused();
                    continue;
                }
                () = &mut shutdown => break,
            };
            let (stream, _) = match accepted {
                Ok(accepted) => accepted,
                Err(error) => {
                    tracing::warn!(%error, "a connection to the admin panel could not be accepted");
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                }
            };
            let _ = stream.set_nodelay(true);
            let files = Arc::clone(&files);
            let service = service_fn(move |request: Request<Incoming>| {
                let files = Arc::clone(&files);
                async move {
                    let mut response = files.answer(request.method(), request.uri().path(), request.headers());
                    // No other site shows the panel in a frame of its own, and a browser which reached it over TLS
                    // stays with TLS.
                    let over_tls = crate::security_headers::came_over_tls(request.headers());
                    crate::security_headers::of_a_panel_page(over_tls, response.headers_mut());
                    Ok::<_, Infallible>(response)
                }
            });
            let connection = builder.serve_connection(TokioIo::new(stream), service);
            tokio::spawn(async move {
                if let Err(error) = connection.await {
                    tracing::debug!(%error, "a connection to the admin panel ended with an error");
                }
            });
        }
        listener.into_std().ok()
    }
}

fn bind(address: SocketAddr) -> io::Result<TcpListener> {
    let socket = Socket::new(Domain::for_address(address), Type::STREAM, Some(Protocol::TCP))?;
    if address.is_ipv6() {
        socket.set_only_v6(false)?;
    }
    socket.set_reuse_address(true)?;
    socket.set_nonblocking(true)?;
    socket.bind(&address.into())?;
    socket.listen(1024)?;
    TcpListener::from_std(socket.into())
}

/// The files of the panel, read once.
#[derive(Debug)]
pub(crate) struct Files {
    folder: PathBuf,
    be_host_port: String,
    version: String,
    /// Whether a setting names the host of the browser : files with placeholders are then kept per host.
    per_host: bool,
    /// The files by their path in the folder, and the host when they depend on it.
    kept: parking_lot::Mutex<HashMap<(PathBuf, String), Arc<Served>>>,
    /// When a file was last asked for, in seconds after `made`.
    asked: AtomicU64,
    made: Instant,
}

/// A file as it is sent.
#[derive(Debug)]
struct Served {
    bytes: Bytes,
    kind: HeaderValue,
    etag: HeaderValue,
    cache: HeaderValue,
    compressible: bool,
    brotli: OnceLock<Option<Bytes>>,
    gzip: OnceLock<Option<Bytes>>,
}

impl Served {
    /// The bytes in an encoding, made once.
    fn encoded(&self, encoding: Encoding) -> Option<&Bytes> {
        let made = |encoding| {
            compressed(encoding, &self.bytes).ok().map(Bytes::from).filter(|made| made.len() < self.bytes.len())
        };
        match encoding {
            Encoding::Brotli => self.brotli.get_or_init(|| made(Encoding::Brotli)).as_ref(),
            Encoding::Gzip => self.gzip.get_or_init(|| made(Encoding::Gzip)).as_ref(),
            Encoding::Deflate | Encoding::Zstd => None,
        }
    }
}

impl Files {
    /// The files of `folder`, the panel told to reach API Maker at `be_host_port` of the settings
    /// (`https://api.example.com`, `http://__ip_address__:8080`).
    fn new(folder: PathBuf, am: &am_settings::AmSettings) -> io::Result<Self> {
        if !folder.join("index.html").is_file() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("the folder of the admin panel has no index.html : {}", folder.display()),
            ));
        }
        let per_host = am.be_host_port.contains(IP_ADDRESS);
        Ok(Self {
            folder,
            be_host_port: am.be_host_port.clone(),
            version: am.version.clone(),
            per_host,
            kept: parking_lot::Mutex::default(),
            asked: AtomicU64::new(0),
            made: Instant::now(),
        })
    }

    /// Lets go of the files kept when nothing asked for one of them for ten minutes ([`am_core::kept::UNUSED`]) : the
    /// next visit of the panel reads them and compresses them again (milliseconds). For the loops which serve the
    /// files, about once a minute.
    pub(crate) fn forget_unused(&self) {
        self.forget_unused_at(self.made.elapsed().as_secs());
    }

    /// [`Files::forget_unused`], `now` seconds after `made`.
    fn forget_unused_at(&self, now: u64) {
        if now.saturating_sub(self.asked.load(Ordering::Relaxed)) < am_core::kept::UNUSED.as_secs() {
            return;
        }
        let mut kept = self.kept.lock();
        if !kept.is_empty() {
            *kept = HashMap::new();
        }
    }

    /// The answer to a request.
    pub(crate) fn answer(&self, method: &Method, path: &str, headers: &HeaderMap) -> Response<Body> {
        if method != Method::GET && method != Method::HEAD {
            let mut refused = plain(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed");
            refused.headers_mut().insert(ALLOW, HeaderValue::from_static("GET, HEAD"));
            return refused;
        }
        let Some(relative) = relative_path(path) else { return plain(StatusCode::BAD_REQUEST, "Bad Request") };
        let Some(file) = self.file_of(&relative) else { return plain(StatusCode::NOT_FOUND, "Not Found") };
        let host = if self.per_host { host_of(headers) } else { String::new() };
        let served = match self.served(&file, &host) {
            Ok(served) => served,
            Err(error) => {
                tracing::warn!(%error, file = %file.display(), "a file of the admin panel could not be read");
                return plain(StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error");
            }
        };
        let mut response = Response::new(Body::Empty);
        let out = response.headers_mut();
        out.insert(CONTENT_TYPE, served.kind.clone());
        out.insert(CACHE_CONTROL, served.cache.clone());
        out.insert(ETAG, served.etag.clone());
        out.insert(X_CONTENT_TYPE_OPTIONS, NOSNIFF);
        if served.compressible {
            out.insert(VARY, HeaderValue::from_static("Accept-Encoding"));
        }
        let unchanged = headers.get(IF_NONE_MATCH).is_some_and(|asked| asked.as_bytes() == served.etag.as_bytes());
        if unchanged {
            *response.status_mut() = StatusCode::NOT_MODIFIED;
            return response;
        }
        let encoding = if served.compressible { accepted(headers) } else { None };
        let (bytes, encoding) =
            match encoding.and_then(|encoding| served.encoded(encoding).map(|bytes| (bytes.clone(), encoding))) {
                Some((bytes, encoding)) => (bytes, Some(encoding)),
                None => (served.bytes.clone(), None),
            };
        let out = response.headers_mut();
        if let Some(encoding) = encoding {
            out.insert(CONTENT_ENCODING, HeaderValue::from_static(encoding.name()));
        }
        out.insert(CONTENT_LENGTH, HeaderValue::from(bytes.len()));
        if method == Method::GET {
            *response.body_mut() = Body::full(bytes);
        }
        response
    }

    /// The file a path is : the file itself, the `index.html` of a folder, else the page of the panel for a path
    /// without an extension. `None` for a file which is not there.
    fn file_of(&self, relative: &Path) -> Option<PathBuf> {
        let path = self.folder.join(relative);
        if path.is_file() {
            return Some(path);
        }
        if path.is_dir() && path.join("index.html").is_file() {
            return Some(path.join("index.html"));
        }
        let has_extension = relative
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.rfind('.').is_some_and(|at| at > 0));
        (!has_extension).then(|| self.folder.join("index.html"))
    }

    /// A file as it is sent, read the first time it is asked for. A file which holds the placeholders is kept per host
    /// when the settings name the host of the browser (`-` : no host was said), the others once.
    fn served(&self, file: &Path, host: &str) -> io::Result<Arc<Served>> {
        let host_key = match (self.per_host, host.is_empty()) {
            (false, _) => String::new(),
            (true, true) => "-".to_owned(),
            (true, false) => host.to_owned(),
        };
        self.asked.store(self.made.elapsed().as_secs(), Ordering::Relaxed);
        {
            let kept = self.kept.lock();
            let found = kept
                .get(&(file.to_path_buf(), String::new()))
                .or_else(|| kept.get(&(file.to_path_buf(), host_key.clone())));
            if let Some(served) = found {
                return Ok(Arc::clone(served));
            }
        }
        let read = std::fs::read(file)?;
        let name = file.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        let (bytes, filled) = self.filled(read, name, host);
        let kind = am_edge::sites::http_files::mime_type(name);
        let utf8 = kind.starts_with("text/")
            || kind.starts_with("application/javascript")
            || kind.starts_with("application/json");
        let kind_header = if utf8 { format!("{kind}; charset=utf-8") } else { kind.to_owned() };
        let cache = if name == "index.html" {
            NO_STORE
        } else if is_hashed(name) && !filled {
            IMMUTABLE
        } else {
            NO_CACHE
        };
        let served = Arc::new(Served {
            etag: HeaderValue::from_str(&format!("\"{:016x}\"", hash_of(&bytes)))
                .unwrap_or(HeaderValue::from_static("\"0\"")),
            kind: HeaderValue::from_str(&kind_header).unwrap_or(HeaderValue::from_static("application/octet-stream")),
            cache,
            compressible: crate::compress::compressible(kind) && bytes.len() >= COMPRESS_FROM,
            bytes: Bytes::from(bytes),
            brotli: OnceLock::new(),
            gzip: OnceLock::new(),
        });
        let mut kept = self.kept.lock();
        // Files are kept per host only when they depend on it.
        let key_host = if filled { host_key } else { String::new() };
        if !key_host.is_empty() && kept.keys().filter(|(_, host)| !host.is_empty()).count() >= MOST_HOSTS {
            kept.retain(|(_, host), _| host.is_empty());
        }
        kept.insert((file.to_path_buf(), key_host), Arc::clone(&served));
        Ok(served)
    }

    /// The bytes of a file with the settings in the place of the placeholders of the panel (in its scripts and
    /// pages), and whether there were any.
    fn filled(&self, read: Vec<u8>, name: &str, host: &str) -> (Vec<u8>, bool) {
        let text_kind = [".js", ".mjs", ".html", ".json"].iter().any(|ending| name.ends_with(ending));
        if !text_kind {
            return (read, false);
        }
        let text = match String::from_utf8(read) {
            Ok(text) => text,
            Err(not_text) => return (not_text.into_bytes(), false),
        };
        if ![BE_HOST_PORT, VERSION].iter().any(|placeholder| text.contains(placeholder)) {
            return (text.into_bytes(), false);
        }
        let host = if host.is_empty() { "127.0.0.1" } else { host };
        let filled =
            text.replace(BE_HOST_PORT, &self.be_host_port.replace(IP_ADDRESS, host)).replace(VERSION, &self.version);
        (filled.into_bytes(), true)
    }
}

/// The path of a request as a path in the folder : decoded, without its query, refused when it leaves the folder.
fn relative_path(path: &str) -> Option<PathBuf> {
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let decoded = percent_decoded(path)?;
    if decoded.contains('\0') || decoded.contains('\\') {
        return None;
    }
    let mut relative = PathBuf::new();
    for component in Path::new(decoded.trim_start_matches('/')).components() {
        match component {
            Component::Normal(part) => relative.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(relative)
}

/// `%xx` of a path decoded; `None` for an escape which is not one, or bytes which are no UTF-8.
fn percent_decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = std::str::from_utf8(bytes.get(at + 1..at + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The host the browser asked for, without its port : the name it reaches this server by. Only the letters of a host
/// name or address are taken, it goes into the code of the panel.
fn host_of(headers: &HeaderMap) -> String {
    let Some(host) = headers.get(HOST).and_then(|host| host.to_str().ok()) else { return String::new() };
    let name = if host.starts_with('[') {
        host.split_inclusive(']').next().unwrap_or_default()
    } else {
        host.rsplit_once(':').map_or(host, |(name, _)| name)
    };
    let fine = !name.is_empty()
        && name.len() <= 253
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b".-:[]_".contains(&byte));
    if fine { name.to_ascii_lowercase() } else { String::new() }
}

/// Whether the name of a bundle carries a hash of its content (`main.6c9e3b1a5f2d4e7c.js`, `chunk-4KDM2RXA.js`) : a new
/// content is a new name.
fn is_hashed(name: &str) -> bool {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let Some(at) = stem.rfind(['.', '-']) else { return false };
    let token = &stem[at + 1..];
    (8..=32).contains(&token.len())
        && token.bytes().all(|byte| byte.is_ascii_alphanumeric())
        && token.bytes().any(|byte| byte.is_ascii_digit())
}

/// The encoding the browser takes, Brotli first.
fn accepted(headers: &HeaderMap) -> Option<Encoding> {
    let header =
        headers.get_all(ACCEPT_ENCODING).iter().filter_map(|value| value.to_str().ok()).collect::<Vec<_>>().join(",");
    let offered = |name: &str| {
        header.split(',').any(|part| {
            let mut pieces = part.split(';');
            let token = pieces.next().unwrap_or_default().trim();
            let refused = pieces.any(|piece| matches!(piece.trim().strip_prefix("q="), Some(quality) if quality.trim().parse::<f32>().is_ok_and(|quality| quality <= 0.0)));
            token.eq_ignore_ascii_case(name) && !refused
        })
    };
    if offered("br") {
        Some(Encoding::Brotli)
    } else if offered("gzip") {
        Some(Encoding::Gzip)
    } else {
        None
    }
}

fn hash_of(bytes: &[u8]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

fn plain(status: StatusCode, text: &'static str) -> Response<Body> {
    let mut response = Response::new(Body::full(Bytes::from_static(text.as_bytes())));
    *response.status_mut() = status;
    response.headers_mut().insert(CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
    response.headers_mut().insert(CACHE_CONTROL, NO_STORE);
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn folder() -> tempfile::TempDir {
        let folder = tempfile::tempdir().expect("a folder");
        let write = |path: &str, content: &str| {
            let path = folder.path().join(path);
            std::fs::create_dir_all(path.parent().expect("a parent")).expect("made");
            std::fs::write(path, content).expect("written");
        };
        write("index.html", "<html><script src=\"main.6c9e3b1a5f2d4e7c.js\"></script></html>");
        let main =
            format!("const environment={{BE_HOST_PORT:'{BE_HOST_PORT}',VERSION:'{VERSION}'}};{}", "x".repeat(4000));
        write("main.6c9e3b1a5f2d4e7c.js", &main);
        write("chunk-4KDM2RXA.js", &"export const a = 1;".repeat(200));
        write("assets/logo.svg", "<svg/>");
        write("monaco/index.html", "<html>editor</html>");
        folder
    }

    #[test]
    fn the_files_go_when_nothing_asked_for_one_for_ten_minutes_and_come_back_when_asked() {
        let folder = folder();
        let files = files(folder.path(), "http://127.0.0.1:38246");
        let (status, _, first) = get(&files, "/chunk-4KDM2RXA.js", &[("accept-encoding", "br")]);
        assert_eq!(status, StatusCode::OK);
        let kept = || files.kept.lock().len();
        assert_eq!(kept(), 1);
        let asked = files.asked.load(Ordering::Relaxed);
        let unused = am_core::kept::UNUSED.as_secs();
        files.forget_unused_at(asked + unused - 1);
        assert_eq!(kept(), 1, "asked for less than ten minutes ago");
        files.forget_unused_at(asked + unused);
        assert_eq!(kept(), 0, "nothing asked for one for ten minutes");
        let (status, _, again) = get(&files, "/chunk-4KDM2RXA.js", &[("accept-encoding", "br")]);
        assert_eq!((status, again), (StatusCode::OK, first), "read again, the same");
        assert_eq!(kept(), 1);
    }

    fn files(folder: &Path, be: &str) -> Files {
        let am =
            am_settings::AmSettings { be_host_port: be.to_owned(), version: "4.0.0".to_owned(), ..Default::default() };
        Files::new(folder.to_path_buf(), &am).expect("a panel")
    }

    fn get(files: &Files, path: &str, headers: &[(&str, &str)]) -> (StatusCode, HeaderMap, Vec<u8>) {
        let mut map = HeaderMap::new();
        for (name, value) in headers {
            map.insert(
                http::HeaderName::from_bytes(name.as_bytes()).expect("a name"),
                HeaderValue::from_str(value).expect("a value"),
            );
        }
        let response = files.answer(&Method::GET, path, &map);
        let status = response.status();
        let headers = response.headers().clone();
        let body = match response.into_body() {
            Body::Full(Some(bytes)) => bytes.to_vec(),
            _ => Vec::new(),
        };
        (status, headers, body)
    }

    #[test]
    fn routes_of_the_panel_are_its_page_and_missing_files_are_not() {
        let folder = folder();
        let files = files(folder.path(), "https://api.example.com");
        for path in ["/", "/index.html", "/api-info/api-testing/testing", "/dashboard/summary-dashboard?x=1"] {
            let (status, headers, body) = get(&files, path, &[]);
            assert_eq!(status, StatusCode::OK, "{path}");
            assert!(String::from_utf8_lossy(&body).contains("<script"), "{path}");
            assert_eq!(headers.get(CACHE_CONTROL).map(HeaderValue::as_bytes), Some(&b"no-store"[..]), "{path}");
            assert!(
                headers
                    .get(CONTENT_TYPE)
                    .is_some_and(|kind| kind.to_str().is_ok_and(|kind| kind.starts_with("text/html")))
            );
        }
        assert_eq!(get(&files, "/missing.js", &[]).0, StatusCode::NOT_FOUND);
        assert_eq!(get(&files, "/assets/missing.png", &[]).0, StatusCode::NOT_FOUND);
        // A folder with a page of its own.
        assert_eq!(get(&files, "/monaco/", &[]).2, b"<html>editor</html>");
        assert_eq!(get(&files, "/assets/logo.svg", &[]).2, b"<svg/>");
    }

    #[test]
    fn nothing_outside_the_folder_is_sent() {
        let folder = folder();
        let files = files(folder.path(), "https://api.example.com");
        for path in ["/../secret", "/%2e%2e/secret", "/assets/..%2f..%2fsecret", "/a%00b", "/a\\b", "/%zz"] {
            assert_eq!(get(&files, path, &[]).0, StatusCode::BAD_REQUEST, "{path}");
        }
        let response = files.answer(&Method::POST, "/", &HeaderMap::new());
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    }

    #[test]
    fn the_panel_is_told_where_this_server_is() {
        let folder = folder();
        let files = files(folder.path(), "https://api.example.com");
        let (status, headers, body) = get(&files, "/main.6c9e3b1a5f2d4e7c.js", &[]);
        assert_eq!(status, StatusCode::OK);
        let text = String::from_utf8(body).expect("text");
        assert!(text.contains("BE_HOST_PORT:'https://api.example.com'"), "{}", &text[..120]);
        assert!(text.contains("VERSION:'4.0.0'"));
        // It depends on the settings : never kept for a year.
        assert_eq!(headers.get(CACHE_CONTROL).map(HeaderValue::as_bytes), Some(&b"no-cache"[..]));
        // A bundle with a hash and no placeholder is.
        let (_, headers, _) = get(&files, "/chunk-4KDM2RXA.js", &[]);
        assert_eq!(headers.get(CACHE_CONTROL), Some(&IMMUTABLE));

        // `__ip_address__` is the host the browser asked for.
        let files = super::tests::files(folder.path(), "http://__ip_address__:48246");
        let (_, _, body) = get(&files, "/main.6c9e3b1a5f2d4e7c.js", &[("host", "10.0.0.7:4626")]);
        let text = String::from_utf8(body).expect("text");
        assert!(text.contains("BE_HOST_PORT:'http://10.0.0.7:48246'"), "{}", &text[..120]);
        let (_, _, body) = get(&files, "/main.6c9e3b1a5f2d4e7c.js", &[("host", "panel.local")]);
        assert!(String::from_utf8(body).expect("text").contains("'http://panel.local:48246'"));
        // A host which is no host name goes nowhere near the code.
        let (_, _, body) = get(&files, "/main.6c9e3b1a5f2d4e7c.js", &[("host", "a'b")]);
        assert!(String::from_utf8(body).expect("text").contains("'http://127.0.0.1:48246'"));
    }

    #[test]
    fn files_are_compressed_and_not_sent_again_when_unchanged() {
        let folder = folder();
        let files = files(folder.path(), "https://api.example.com");
        let (_, plain_headers, plain_body) = get(&files, "/chunk-4KDM2RXA.js", &[]);
        let (_, headers, body) = get(&files, "/chunk-4KDM2RXA.js", &[("accept-encoding", "gzip, deflate, br")]);
        assert_eq!(headers.get(CONTENT_ENCODING).map(HeaderValue::as_bytes), Some(&b"br"[..]));
        assert!(body.len() < plain_body.len());
        let mut unpacked = Vec::new();
        brotli::BrotliDecompress(&mut io::Cursor::new(&body), &mut unpacked).expect("brotli");
        assert_eq!(unpacked, plain_body);
        let (_, headers, _) = get(&files, "/chunk-4KDM2RXA.js", &[("accept-encoding", "gzip")]);
        assert_eq!(headers.get(CONTENT_ENCODING).map(HeaderValue::as_bytes), Some(&b"gzip"[..]));
        let (_, headers, _) = get(&files, "/chunk-4KDM2RXA.js", &[("accept-encoding", "br;q=0, gzip;q=0")]);
        assert!(headers.get(CONTENT_ENCODING).is_none());
        // Small files go as they are.
        assert!(get(&files, "/assets/logo.svg", &[("accept-encoding", "br")]).1.get(CONTENT_ENCODING).is_none());
        let etag = plain_headers.get(ETAG).expect("an etag").to_str().expect("text").to_owned();
        let (status, _, body) = get(&files, "/chunk-4KDM2RXA.js", &[("if-none-match", &etag)]);
        assert_eq!(status, StatusCode::NOT_MODIFIED);
        assert!(body.is_empty());
        let head = files.answer(&Method::HEAD, "/chunk-4KDM2RXA.js", &HeaderMap::new());
        assert!(matches!(head.body(), Body::Empty));
        assert_eq!(
            head.headers().get(CONTENT_LENGTH).and_then(|length| length.to_str().ok()),
            Some(plain_body.len().to_string().as_str())
        );
    }

    #[test]
    fn names_with_hashes_are_told_apart() {
        for name in
            ["main.6c9e3b1a5f2d4e7c.js", "chunk-4KDM2RXA.js", "styles.0a1b2c3d4e5f6071.css", "polyfills-ABCD1234.js"]
        {
            assert!(is_hashed(name), "{name}");
        }
        for name in ["index.html", "favicon.ico", "main.js", "logo-dark.svg", "runtime.js", "abcdefgh.js"] {
            assert!(!is_hashed(name), "{name}");
        }
    }

    #[test]
    fn a_folder_without_the_page_is_no_panel() {
        let empty = tempfile::tempdir().expect("a folder");
        let am = am_settings::AmSettings::default();
        assert!(Files::new(empty.path().to_path_buf(), &am).is_err());
    }

    #[tokio::test]
    async fn the_panel_answers_on_its_port() {
        let folder = folder();
        let am =
            am_settings::AmSettings { be_host_port: "http://__ip_address__:48246".to_owned(), ..Default::default() };
        let panel = Panel::bind_to(folder.path().to_path_buf(), &am, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
            .expect("bound");
        let address = panel.local_addr().expect("an address");
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        tokio::spawn(panel.serve(async move {
            let _ = stopped.await;
        }));
        let mut stream = tokio::net::TcpStream::connect(address).await.expect("connected");
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        stream
            .write_all(b"GET /dashboard HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .await
            .expect("sent");
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.expect("read");
        assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");
        assert!(answer.contains("<script"));
        let _ = stop.send(());
    }
}
