//! What API Maker reads from the web itself : the public keys the issuers of tokens publish (AWS Cognito, Google,
//! Azure AD). A GET over HTTP/1.1, TLS checked against the authorities Node.js trusts (Mozilla's), redirects not
//! followed, the answer at most 4 MiB.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use http_body_util::{BodyExt as _, Empty, Limited};
use hyper::body::Bytes;
use hyper_util::rt::TokioIo;

/// The longest answer read.
const MOST: usize = 4 * 1024 * 1024;

/// Why a request to another server gave no answer. Its text is the message which is handed on (the words Node.js
/// has for it, where it has some : they reach the code of an account as the message of its error) ; its kind is
/// what a caller decides by, where the text of an error said it only to who read it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The address is none of HTTP : the code of an account often passes a text which is no address at all.
    #[error("Invalid URL '{0}' : an address starts with http:// or https://.")]
    NotAnAddress(String),
    /// The address names no host.
    #[error("Invalid URL {0}")]
    NoHost(String),
    /// No address is known for the host.
    #[error("getaddrinfo ENOTFOUND {0}")]
    HostNotFound(String),
    /// No address of the host took the connection : the code Node.js names the last failure by, and where to.
    #[error("connect {code} {ip}:{port}")]
    Connect {
        /// `ECONNREFUSED`, `ETIMEDOUT`…
        code: String,
        /// The address which was tried last.
        ip: std::net::IpAddr,
        /// Its port.
        port: u16,
    },
    /// TLS : the name of the server, its certificate, the handshake. What the library says of it.
    #[error("{0}")]
    Tls(String),
    /// The exchange over HTTP : the request could not be written, or the answer not read. What the library says.
    #[error("{0}")]
    Http(String),
    /// The answer is longer than it may be, as it came or inflated.
    #[error("{0}")]
    TooLong(String),
    /// More redirects than are followed.
    #[error("too many redirects")]
    TooManyRedirects,
    /// The whole took longer than it may : so many milliseconds.
    #[error("timeout of {0}ms exceeded")]
    TimedOut(u128),
    /// The file the body of the answer goes into could not be written : what the system says of it.
    #[error("{0}")]
    File(String),
    /// The host is on this computer or a private network, and only public addresses may be asked ([`once_public`]).
    #[error("{0} is no public address : it is not asked")]
    NotPublic(String),
}

impl Error {
    /// Whether the server could not be reached at all (no address, no connection, no time left) : what is worth
    /// another try later, where an answer which is wrong is not.
    #[must_use]
    pub fn is_unreachable(&self) -> bool {
        matches!(self, Self::HostNotFound(_) | Self::Connect { .. } | Self::TimedOut(_))
    }

    /// What reading a body of a limited length failed with : too long, or what the connection said.
    fn of_body(error: &(dyn std::error::Error + Send + Sync + 'static)) -> Self {
        if error.downcast_ref::<http_body_util::LengthLimitError>().is_some() {
            Self::TooLong(error.to_string())
        } else {
            Self::Http(error.to_string())
        }
    }
}

/// The message of an error, for what hands on the text alone.
impl From<Error> for String {
    fn from(error: Error) -> Self {
        error.to_string()
    }
}

/// TLS checked against the authorities Node.js trusts (Mozilla's). Built once : it is the same for every request,
/// and making it copies every one of those authorities.
static TLS: LazyLock<Result<Arc<rustls::ClientConfig>, Error>> = LazyLock::new(|| {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    let tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| Error::Tls(error.to_string()))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(tls))
});

/// What a GET was answered.
#[derive(Debug, Clone, PartialEq)]
pub struct Fetched {
    /// The status.
    pub status: u16,
    /// The body.
    pub body: Vec<u8>,
    /// `max-age` of `Cache-Control`, in seconds.
    pub max_age: Option<u64>,
}

/// GETs an address (`http://` or `https://`).
///
/// # Errors
///
/// What went wrong : the address, the connection, TLS, the time, the answer.
pub async fn get(url: &str, timeout: Duration) -> Result<Fetched, Error> {
    tokio::time::timeout(timeout, fetched(url)).await.map_err(|_| Error::TimedOut(timeout.as_millis()))?
}

fn not_a_url(url: &str) -> Error {
    Error::NotAnAddress(url.to_owned())
}

async fn fetched(url: &str) -> Result<Fetched, Error> {
    let uri: hyper::Uri = url.parse().map_err(|_: hyper::http::uri::InvalidUri| not_a_url(url))?;
    let secure = match uri.scheme_str() {
        Some("https") => true,
        Some("http") => false,
        _ => return Err(not_a_url(url)),
    };
    let host = uri
        .host()
        .ok_or_else(|| Error::NoHost(url.to_owned()))?
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_owned();
    let port = uri.port_u16().unwrap_or(if secure { 443 } else { 80 });
    let path = uri.path_and_query().map_or("/", hyper::http::uri::PathAndQuery::as_str).to_owned();
    let stream = connect(&host, port).await?;
    let _ = stream.set_nodelay(true);
    let request = hyper::Request::get(path)
        .header(hyper::header::HOST, uri.authority().map_or(host.as_str(), hyper::http::uri::Authority::as_str))
        .header(hyper::header::ACCEPT, "application/json, text/plain, */*")
        .header(hyper::header::USER_AGENT, "api-maker")
        .body(Empty::<Bytes>::new())
        .map_err(|error| Error::Http(error.to_string()))?;
    let response = if secure {
        let name =
            rustls::pki_types::ServerName::try_from(host.clone()).map_err(|error| Error::Tls(error.to_string()))?;
        let secured = tokio_rustls::TlsConnector::from(tls_config()?)
            .connect(name, stream)
            .await
            .map_err(|error| Error::Tls(error.to_string()))?;
        send(TokioIo::new(secured), request).await?
    } else {
        send(TokioIo::new(stream), request).await?
    };
    let status = response.status().as_u16();
    let max_age =
        response.headers().get(hyper::header::CACHE_CONTROL).and_then(|value| value.to_str().ok()).and_then(max_age_of);
    let body = Limited::new(response.into_body(), MOST)
        .collect()
        .await
        .map_err(|error| Error::of_body(error.as_ref()))?
        .to_bytes()
        .to_vec();
    Ok(Fetched { status, body, max_age })
}

async fn send<T>(
    io: TokioIo<T>,
    request: hyper::Request<Empty<Bytes>>,
) -> Result<hyper::Response<hyper::body::Incoming>, Error>
where
    T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let (mut sender, connection) =
        hyper::client::conn::http1::handshake(io).await.map_err(|error| Error::Http(error.to_string()))?;
    tokio::spawn(async move {
        let _ = connection.await;
    });
    sender.send_request(request).await.map_err(|error| Error::Http(error.to_string()))
}

/// A request of [`request`].
#[derive(Debug, Clone)]
pub struct Asked {
    /// `GET`, `POST`…
    pub method: String,
    /// The address (`http://` or `https://`).
    pub url: String,
    /// The headers.
    pub headers: Vec<(String, String)>,
    /// The body, empty for none.
    pub body: Vec<u8>,
}

/// What [`request`] was answered.
#[derive(Debug, Clone)]
pub struct Answered {
    /// The status.
    pub status: u16,
    /// The text of the status as the server sent it (`statusMessage`).
    pub status_text: String,
    /// The headers, by their names in small letters.
    pub headers: Vec<(String, String)>,
    /// The body, inflated when it came compressed.
    pub body: Vec<u8>,
}

/// Sends a request as `simple-get` (4.0) sends it for isomorphic-git : compressed answers asked for and inflated,
/// up to 10 redirects followed (the authorization is not sent to another host, a POST redirected by 301 or 302 is a
/// GET), the answer at most `most` bytes.
///
/// # Errors
///
/// What went wrong : the address, the connection, TLS, the time, the answer, `too many redirects`.
pub async fn request(asked: Asked, timeout: Duration, most: usize) -> Result<Answered, Error> {
    let budget = async move {
        let original_host = host_of(&asked.url);
        let mut asked = asked;
        let mut redirects = 10;
        loop {
            let answered = requested(&asked, most).await?;
            let location = answered.headers.iter().find(|(name, _)| name == "location").map(|(_, value)| value.clone());
            match location {
                Some(location) if (300..400).contains(&answered.status) => {
                    if redirects == 0 {
                        return Err(Error::TooManyRedirects);
                    }
                    redirects -= 1;
                    let next = resolve_location(&asked.url, &location);
                    if host_of(&next) != original_host {
                        asked.headers.retain(|(name, _)| {
                            !name.eq_ignore_ascii_case("authorization") && !name.eq_ignore_ascii_case("cookie")
                        });
                    }
                    // `simple-get` deletes the body of its options before the first request : a redirected request has none.
                    asked.body.clear();
                    if asked.method == "POST" && matches!(answered.status, 301 | 302) {
                        "GET".clone_into(&mut asked.method);
                        asked.headers.retain(|(name, _)| !name.eq_ignore_ascii_case("content-type"));
                    }
                    asked.url = next;
                }
                _ => return Ok(answered),
            }
        }
    };
    tokio::time::timeout(timeout, budget).await.map_err(|_| Error::TimedOut(timeout.as_millis()))?
}

/// Sends one request, as the client of the runner of JavaScript sends it for `callExternalApi` : no redirect is
/// followed, the answer at most `most` bytes.
///
/// # Errors
///
/// What went wrong : the address, the connection, TLS, the time, the answer.
pub async fn once(asked: Asked, timeout: Duration, most: usize) -> Result<Answered, Error> {
    tokio::time::timeout(timeout, async move { requested(&asked, most).await })
        .await
        .map_err(|_| Error::TimedOut(timeout.as_millis()))?
}

/// [`once`] to a host whose every address is a public one, over HTTP or HTTPS : for an address somebody typed. It is looked up
/// once, and the connection goes to the address which was looked at.
///
/// # Errors
///
/// [`Error::NotPublic`] for a host with an address which is not public, and for a name nobody knows : which names there are in
/// the network of this server is nobody's business. Else what [`once`] fails with.
pub async fn once_on_the_internet(asked: Asked, timeout: Duration, most: usize) -> Result<Answered, Error> {
    tokio::time::timeout(timeout, async move {
        let Opened { status, status_text, headers, body } =
            opened_with(&asked, "gzip, deflate", true).await.map_err(says_no_names)?;
        let body = whole(body, &headers, most).await?;
        Ok(Answered { status, status_text, headers, body })
    })
    .await
    .map_err(|_| Error::TimedOut(timeout.as_millis()))?
}

fn says_no_names(error: Error) -> Error {
    match error {
        Error::HostNotFound(host) => Error::NotPublic(host),
        other => other,
    }
}

/// Sends one request as [`once`] sends it, and writes the body of an answer which says that the request went well (a
/// status from 200 to 299) into the file at `into`, piece by piece as it arrives : nothing of it is kept in memory,
/// however long it is. Gives the answer without its body, and how many bytes the file holds. Any other answer is
/// read as [`once`] reads it, and no file is written : `None` stands for the bytes.
///
/// A file which could not be written whole is removed.
///
/// # Errors
///
/// What went wrong : the address, the connection, TLS, the time, the answer, the file. [`Error::TooLong`] for a body
/// of more than `most_saved` bytes, and for another answer of more than `most` bytes.
pub async fn once_into(
    asked: Asked,
    timeout: Duration,
    most: usize,
    into: &std::path::Path,
    most_saved: u64,
) -> Result<(Answered, Option<u64>), Error> {
    into_a_file(asked, timeout, most, into, most_saved, false).await
}

/// [`once_into`] as [`once_on_the_internet`] asks for an answer.
///
/// # Errors
///
/// See both.
pub async fn once_into_from_the_internet(
    asked: Asked,
    timeout: Duration,
    most: usize,
    into: &std::path::Path,
    most_saved: u64,
) -> Result<(Answered, Option<u64>), Error> {
    into_a_file(asked, timeout, most, into, most_saved, true).await
}

async fn into_a_file(
    asked: Asked,
    timeout: Duration,
    most: usize,
    into: &std::path::Path,
    most_saved: u64,
    on_the_internet: bool,
) -> Result<(Answered, Option<u64>), Error> {
    let work = async {
        let Opened { status, status_text, headers, body } = if on_the_internet {
            opened_with(&asked, "gzip, deflate", true).await.map_err(says_no_names)?
        } else {
            opened(&asked).await?
        };
        if !(200..300).contains(&status) {
            let body = whole(body, &headers, most).await?;
            return Ok((Answered { status, status_text, headers, body }, None));
        }
        let saved = saved(body, &headers, into, most_saved).await?;
        Ok((Answered { status, status_text, headers, body: Vec::new() }, Some(saved)))
    };
    let done = tokio::time::timeout(timeout, work).await.unwrap_or(Err(Error::TimedOut(timeout.as_millis())));
    if done.is_err() {
        // Whatever arrived of a body which did not arrive whole is no file anybody asked for.
        let _ = tokio::fs::remove_file(into).await;
    }
    done
}

/// An answer which is read while it arrives ([`live`]) : its head is there, its body comes piece by piece.
pub struct Live {
    /// The status.
    pub status: u16,
    /// The headers, by their names in small letters.
    pub headers: Vec<(String, String)>,
    body: hyper::body::Incoming,
    inflating: Inflating,
    silence: Duration,
}

impl std::fmt::Debug for Live {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Live")
            .field("status", &self.status)
            .field("headers", &self.headers)
            .finish_non_exhaustive()
    }
}

impl Live {
    /// A header of the answer, by its name in small letters.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(known, _)| known == name).map(|(_, value)| value.as_str())
    }

    /// The next piece of the body, `None` once it is whole.
    ///
    /// # Errors
    ///
    /// [`Error::TimedOut`] when nothing came for as long as the answer may be silent; what the connection said.
    pub async fn piece(&mut self) -> Result<Option<Bytes>, Error> {
        loop {
            let frame = tokio::time::timeout(self.silence, self.body.frame())
                .await
                .map_err(|_| Error::TimedOut(self.silence.as_millis()))?;
            let Some(frame) = frame else { return Ok(None) };
            // What is no data (the trailers) is no part of the body.
            let Ok(came) = frame.map_err(|error| Error::Http(error.to_string()))?.into_data() else { continue };
            let piece = self.inflating.piece(came)?;
            if !piece.is_empty() {
                return Ok(Some(piece));
            }
        }
    }

    /// The rest of the body at once : the words of a refusal. `most` bytes at most.
    ///
    /// # Errors
    ///
    /// [`Error::TooLong`]; what [`Live::piece`] fails with.
    pub async fn rest(mut self, most: usize) -> Result<Vec<u8>, Error> {
        let mut whole = Vec::new();
        while let Some(piece) = self.piece().await? {
            whole.extend_from_slice(&piece);
            if whole.len() > most {
                return Err(Error::TooLong("length limit exceeded".to_owned()));
            }
        }
        whole.extend_from_slice(&self.inflating.rest()?);
        if whole.len() > most { Err(Error::TooLong("length limit exceeded".to_owned())) } else { Ok(whole) }
    }
}

/// Sends one request and gives the answer once its head is there : its body is read while it arrives
/// ([`Live::piece`]). The answer is asked for uncompressed : what compresses it would keep its pieces back. Dropping
/// the answer closes its connection.
///
/// `head` is how long the head may take, `silence` the longest time between two pieces : the whole may take as long
/// as it likes.
///
/// # Errors
///
/// What went wrong before the head was there : the address, the connection, TLS, the time.
pub async fn live(asked: &Asked, head: Duration, silence: Duration) -> Result<Live, Error> {
    let opened = tokio::time::timeout(head, opened_as(asked, "identity"))
        .await
        .map_err(|_| Error::TimedOut(head.as_millis()))??;
    let inflating = Inflating::of(Packed::of(&opened.headers));
    Ok(Live { status: opened.status, headers: opened.headers, body: opened.body, inflating, silence })
}

/// The host of an address, `None` for what is no address.
fn host_of(url: &str) -> Option<String> {
    url.parse::<hyper::Uri>().ok().and_then(|uri| uri.host().map(str::to_owned))
}

/// Where a `Location` leads from an address : itself when it is absolute, on the same server else.
fn resolve_location(from: &str, location: &str) -> String {
    if location.starts_with("http://") || location.starts_with("https://") {
        return location.to_owned();
    }
    let Ok(uri) = from.parse::<hyper::Uri>() else { return location.to_owned() };
    let scheme = uri.scheme_str().unwrap_or("http");
    let authority = uri.authority().map_or("", hyper::http::uri::Authority::as_str);
    if location.starts_with('/') {
        format!("{scheme}://{authority}{location}")
    } else {
        let path = uri.path();
        let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
        format!("{scheme}://{authority}{folder}/{location}")
    }
}

/// A connection to a server, its errors told as Node.js tells them (`connect ECONNREFUSED 127.0.0.1:1`,
/// `getaddrinfo ENOTFOUND example.invalid`) : they reach the caller as the message of the error.
async fn connect(host: &str, port: u16) -> Result<tokio::net::TcpStream, Error> {
    let addresses: Vec<std::net::SocketAddr> = match tokio::net::lookup_host((host, port)).await {
        Ok(found) => found.collect(),
        Err(_) => return Err(Error::HostNotFound(host.to_owned())),
    };
    let mut last = Error::HostNotFound(host.to_owned());
    for address in addresses {
        match tokio::net::TcpStream::connect(address).await {
            Ok(stream) => return Ok(stream),
            Err(error) => last = Error::Connect { code: code_of(&error), ip: address.ip(), port: address.port() },
        }
    }
    Err(last)
}

/// The code Node.js names an error of a connection by.
fn code_of(error: &std::io::Error) -> String {
    use std::io::ErrorKind;
    let code = match error.kind() {
        ErrorKind::ConnectionRefused => "ECONNREFUSED",
        ErrorKind::TimedOut => "ETIMEDOUT",
        ErrorKind::HostUnreachable => "EHOSTUNREACH",
        ErrorKind::NetworkUnreachable => "ENETUNREACH",
        ErrorKind::ConnectionReset => "ECONNRESET",
        ErrorKind::AddrNotAvailable => "EADDRNOTAVAIL",
        ErrorKind::PermissionDenied => "EACCES",
        _ => return error.raw_os_error().map_or_else(|| error.to_string(), |code| format!("E{code}")),
    };
    code.to_owned()
}

/// An answer whose head arrived : its body is still on its way.
struct Opened {
    status: u16,
    status_text: String,
    headers: Vec<(String, String)>,
    body: hyper::body::Incoming,
}

/// Sends a request which takes a compressed answer, and gives the answer once its head is there.
async fn opened(asked: &Asked) -> Result<Opened, Error> {
    opened_as(asked, "gzip, deflate").await
}

/// Sends one request as [`once`] sends it, to a host whose every address is a public one : what an address a caller
/// gave reads (the document of an AI app which signs in), so it never reaches this computer or its private network. The
/// address is looked up once, and the connection goes to the address which was looked at : a name which points
/// elsewhere the second time it is asked changes nothing. HTTPS only.
///
/// # Errors
///
/// [`Error::NotPublic`] for a host with an address which is not public, else what [`once`] fails with.
pub async fn once_public(asked: Asked, timeout: Duration, most: usize) -> Result<Answered, Error> {
    tokio::time::timeout(timeout, async move { requested_public(&asked, most).await })
        .await
        .map_err(|_| Error::TimedOut(timeout.as_millis()))?
}

async fn requested_public(asked: &Asked, most: usize) -> Result<Answered, Error> {
    if !asked.url.starts_with("https://") {
        return Err(not_a_url(&asked.url));
    }
    let Opened { status, status_text, headers, body } = opened_with(asked, "gzip, deflate", true).await?;
    let body = whole(body, &headers, most).await?;
    Ok(Answered { status, status_text, headers, body })
}

/// Reads an address as [`once_public`] does, and follows up to 10 redirects, each to a public address too.
///
/// # Errors
///
/// What [`once_public`] fails with, [`Error::TooManyRedirects`].
pub async fn request_public(mut asked: Asked, timeout: Duration, most: usize) -> Result<Answered, Error> {
    let budget = async move {
        for _ in 0..=10 {
            let answered = requested_public(&asked, most).await?;
            let location = answered.headers.iter().find(|(name, _)| name == "location");
            match location {
                Some((_, location)) if (300..400).contains(&answered.status) => {
                    asked.url = resolve_location(&asked.url, location);
                }
                _ => return Ok(answered),
            }
        }
        Err(Error::TooManyRedirects)
    };
    tokio::time::timeout(timeout, budget).await.map_err(|_| Error::TimedOut(timeout.as_millis()))?
}

/// Whether an address of the internet is a public one : not this computer, not a private network, not a link, not
/// one of the ranges nobody routes. What an address somebody gave may be read from.
#[must_use]
pub fn is_public_ip(ip: std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_unspecified()
                || v4.is_multicast()
                || a == 0
                // 100.64.0.0/10 : the shared space of carriers.
                || (a == 100 && (64..=127).contains(&b))
                // 192.0.0.0/24 : protocol assignments.
                || (a == 192 && b == 0 && c == 0)
                // 198.18.0.0/15 : benchmarks.
                || (a == 198 && (b == 18 || b == 19))
                // 168.63.129.16 : a machine of Azure asks its host there.
                || v4.octets() == [168, 63, 129, 16]
                // 240.0.0.0/4 : reserved.
                || a >= 240)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_ip(IpAddr::V4(v4));
            }
            let segments = v6.segments();
            let first = segments[0];
            let embedded = |high: u16, low: u16| {
                let ([a, b], [c, d]) = (high.to_be_bytes(), low.to_be_bytes());
                is_public_ip(IpAddr::V4(std::net::Ipv4Addr::new(a, b, c, d)))
            };
            // 64:ff9b::/96 and 2002::/16 : an address of IPv4 in one of IPv6, which leads there.
            if segments[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                return embedded(segments[6], segments[7]);
            }
            if first == 0x2002 {
                return embedded(segments[1], segments[2]);
            }
            !(v6.is_loopback()
                // ::/96 : the old way to write an address of IPv4.
                || segments[..6] == [0; 6]
                // 2001::/32 : tunnels, whose address says nothing of where they lead.
                || segments[..2] == [0x2001, 0]
                // fec0::/10 : what fc00::/7 was before.
                || (first & 0xffc0) == 0xfec0
                || v6.is_unspecified()
                || v6.is_multicast()
                // fc00::/7 : unique local.
                || (first & 0xfe00) == 0xfc00
                // fe80::/10 : link local.
                || (first & 0xffc0) == 0xfe80
                // 2001:db8::/32 : documentation.
                || (first == 0x2001 && segments[1] == 0x0db8))
        }
    }
}

/// The public addresses of a host, or the refusal of one which has another : a host is asked once.
async fn public_addresses(host: &str, port: u16) -> Result<Vec<std::net::SocketAddr>, Error> {
    let addresses: Vec<std::net::SocketAddr> = match tokio::net::lookup_host((host, port)).await {
        Ok(found) => found.collect(),
        Err(_) => return Err(Error::HostNotFound(host.to_owned())),
    };
    if addresses.is_empty() {
        return Err(Error::HostNotFound(host.to_owned()));
    }
    all_public(host, addresses)
}

/// The addresses of a host when each of them is a public one. A single other one refuses it : a name which leads to both would
/// lead to that one the next time.
fn all_public(host: &str, addresses: Vec<std::net::SocketAddr>) -> Result<Vec<std::net::SocketAddr>, Error> {
    #[cfg(test)]
    let is_public =
        |address: &std::net::SocketAddr| tests::COUNT_AS_PUBLIC.lock().contains(address) || is_public_ip(address.ip());
    #[cfg(not(test))]
    let is_public = |address: &std::net::SocketAddr| is_public_ip(address.ip());
    if addresses.iter().all(is_public) { Ok(addresses) } else { Err(Error::NotPublic(host.to_owned())) }
}

/// Connects to one of the public addresses of a host.
async fn connect_public(host: &str, port: u16) -> Result<tokio::net::TcpStream, Error> {
    let mut last = Error::HostNotFound(host.to_owned());
    for address in public_addresses(host, port).await? {
        match tokio::net::TcpStream::connect(address).await {
            Ok(stream) => return Ok(stream),
            Err(error) => last = Error::Connect { code: code_of(&error), ip: address.ip(), port: address.port() },
        }
    }
    Err(last)
}

/// Sends a request which takes an answer in some encodings, and gives the answer once its head is there.
async fn opened_as(asked: &Asked, encodings: &'static str) -> Result<Opened, Error> {
    opened_with(asked, encodings, false).await
}

/// [`opened_as`], to a public address only when `public` is set.
async fn opened_with(asked: &Asked, encodings: &'static str, public: bool) -> Result<Opened, Error> {
    let url = asked.url.as_str();
    let uri: hyper::Uri = url.parse().map_err(|_: hyper::http::uri::InvalidUri| not_a_url(url))?;
    let secure = match uri.scheme_str() {
        Some("https") => true,
        Some("http") => false,
        _ => return Err(not_a_url(url)),
    };
    let host = uri
        .host()
        .ok_or_else(|| Error::NoHost(url.to_owned()))?
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_owned();
    let port = uri.port_u16().unwrap_or(if secure { 443 } else { 80 });
    let path = uri.path_and_query().map_or("/", hyper::http::uri::PathAndQuery::as_str).to_owned();
    let stream = if public { connect_public(&host, port).await? } else { connect(&host, port).await? };
    let _ = stream.set_nodelay(true);
    let mut builder = hyper::Request::builder()
        .method(asked.method.as_str())
        .uri(path)
        .header(hyper::header::HOST, uri.authority().map_or(host.as_str(), hyper::http::uri::Authority::as_str))
        .header(hyper::header::ACCEPT_ENCODING, encodings);
    for (name, value) in &asked.headers {
        builder = builder.header(name.as_str(), value.as_str());
    }
    if !asked.body.is_empty() {
        builder = builder.header(hyper::header::CONTENT_LENGTH, asked.body.len());
    }
    let request = builder
        .body(http_body_util::Full::new(Bytes::from(asked.body.clone())))
        .map_err(|error| Error::Http(error.to_string()))?;
    let response = if secure {
        let name =
            rustls::pki_types::ServerName::try_from(host.clone()).map_err(|error| Error::Tls(error.to_string()))?;
        let secured = tokio_rustls::TlsConnector::from(tls_config()?)
            .connect(name, stream)
            .await
            .map_err(|error| Error::Tls(error.to_string()))?;
        send_full(TokioIo::new(secured), request).await?
    } else {
        send_full(TokioIo::new(stream), request).await?
    };
    let status = response.status().as_u16();
    let status_text = response
        .extensions()
        .get::<hyper::ext::ReasonPhrase>()
        .map(|reason| String::from_utf8_lossy(reason.as_bytes()).into_owned())
        .or_else(|| response.status().canonical_reason().map(str::to_owned))
        .unwrap_or_default();
    let headers: Vec<(String, String)> = response
        .headers()
        .iter()
        .map(|(name, value)| (name.as_str().to_owned(), String::from_utf8_lossy(value.as_bytes()).into_owned()))
        .collect();
    Ok(Opened { status, status_text, headers, body: response.into_body() })
}

/// How the body of an answer came compressed (`Content-Encoding`) : the ways every request asks for (gzip, deflate),
/// and Brotli, which a caller asks for with a header of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Packed {
    Gzip,
    Zlib,
    Brotli,
}

impl Packed {
    fn of(headers: &[(String, String)]) -> Option<Self> {
        let encoding = headers.iter().find(|(name, _)| name == "content-encoding")?.1.to_lowercase();
        match encoding.trim() {
            "gzip" | "x-gzip" => Some(Self::Gzip),
            "deflate" => Some(Self::Zlib),
            "br" => Some(Self::Brotli),
            _ => None,
        }
    }
}

/// The whole body of an answer, inflated when it came compressed : `most` bytes at most, as it came and inflated.
async fn whole(body: hyper::body::Incoming, headers: &[(String, String)], most: usize) -> Result<Vec<u8>, Error> {
    let body =
        Limited::new(body, most).collect().await.map_err(|error| Error::of_body(error.as_ref()))?.to_bytes().to_vec();
    match Packed::of(headers) {
        Some(Packed::Gzip) => inflate(flate2::read::MultiGzDecoder::new(body.as_slice()), most),
        Some(Packed::Zlib) => inflate(flate2::read::ZlibDecoder::new(body.as_slice()), most),
        Some(Packed::Brotli) => inflate(brotli::Decompressor::new(body.as_slice(), 4096), most),
        None => Ok(body),
    }
}

/// What inflates a body which is written to a file while it arrives : each piece which came gives the bytes it
/// holds.
enum Inflating {
    Plain,
    Gzip(flate2::write::MultiGzDecoder<Vec<u8>>),
    Zlib(flate2::write::ZlibDecoder<Vec<u8>>),
    Brotli(Box<brotli::DecompressorWriter<Vec<u8>>>),
}

impl Inflating {
    fn of(packed: Option<Packed>) -> Self {
        match packed {
            Some(Packed::Gzip) => Self::Gzip(flate2::write::MultiGzDecoder::new(Vec::new())),
            Some(Packed::Zlib) => Self::Zlib(flate2::write::ZlibDecoder::new(Vec::new())),
            Some(Packed::Brotli) => Self::Brotli(Box::new(brotli::DecompressorWriter::new(Vec::new(), 4096))),
            None => Self::Plain,
        }
    }

    /// The bytes a piece of the body holds.
    fn piece(&mut self, came: Bytes) -> Result<Bytes, Error> {
        use std::io::Write as _;
        let failed = |error: std::io::Error| Error::Http(error.to_string());
        match self {
            Self::Plain => Ok(came),
            Self::Gzip(inflating) => {
                inflating.write_all(&came).map_err(failed)?;
                Ok(Bytes::from(std::mem::take(inflating.get_mut())))
            }
            Self::Zlib(inflating) => {
                inflating.write_all(&came).map_err(failed)?;
                Ok(Bytes::from(std::mem::take(inflating.get_mut())))
            }
            Self::Brotli(inflating) => {
                inflating.write_all(&came).map_err(failed)?;
                Ok(Bytes::from(std::mem::take(inflating.get_mut())))
            }
        }
    }

    /// What is left once the last piece came.
    fn rest(self) -> Result<Vec<u8>, Error> {
        use std::io::Write as _;
        let failed = |error: std::io::Error| Error::Http(error.to_string());
        match self {
            Self::Plain => Ok(Vec::new()),
            Self::Gzip(inflating) => inflating.finish().map_err(failed),
            Self::Zlib(inflating) => inflating.finish().map_err(failed),
            Self::Brotli(mut inflating) => {
                inflating.flush().map_err(failed)?;
                // A body which ends before its last block is no whole body.
                inflating.into_inner().map_err(|_| Error::Http("the compressed body ends too early".to_owned()))
            }
        }
    }
}

/// Writes the body of an answer into a file, inflated when it came compressed. Gives how many bytes the file holds.
async fn saved(
    mut body: hyper::body::Incoming,
    headers: &[(String, String)],
    into: &std::path::Path,
    most: u64,
) -> Result<u64, Error> {
    use tokio::io::AsyncWriteExt as _;
    let failed = |error: std::io::Error| Error::File(format!("The file of the answer could not be written : {error}"));
    let mut file = tokio::fs::File::create(into).await.map_err(failed)?;
    let mut inflating = Inflating::of(Packed::of(headers));
    let mut written: u64 = 0;
    while let Some(frame) = body.frame().await {
        // What is no data (the trailers) is no part of the file.
        let Ok(came) = frame.map_err(|error| Error::Http(error.to_string()))?.into_data() else { continue };
        let piece = inflating.piece(came)?;
        written = written.saturating_add(u64::try_from(piece.len()).unwrap_or(u64::MAX));
        if written > most {
            return Err(Error::TooLong("length limit exceeded".to_owned()));
        }
        file.write_all(&piece).await.map_err(failed)?;
    }
    let rest = inflating.rest()?;
    written = written.saturating_add(u64::try_from(rest.len()).unwrap_or(u64::MAX));
    if written > most {
        return Err(Error::TooLong("length limit exceeded".to_owned()));
    }
    file.write_all(&rest).await.map_err(failed)?;
    file.flush().await.map_err(failed)?;
    Ok(written)
}

async fn requested(asked: &Asked, most: usize) -> Result<Answered, Error> {
    let Opened { status, status_text, headers, body } = opened(asked).await?;
    let body = whole(body, &headers, most).await?;
    Ok(Answered { status, status_text, headers, body })
}

fn inflate(reader: impl std::io::Read, most: usize) -> Result<Vec<u8>, Error> {
    use std::io::Read as _;
    let mut out = Vec::new();
    let limit = u64::try_from(most).unwrap_or(u64::MAX).saturating_add(1);
    reader.take(limit).read_to_end(&mut out).map_err(|error| Error::Http(error.to_string()))?;
    if out.len() > most { Err(Error::TooLong("length limit exceeded".to_owned())) } else { Ok(out) }
}

/// The configuration of TLS of every request ([`TLS`]).
fn tls_config() -> Result<Arc<rustls::ClientConfig>, Error> {
    TLS.clone()
}

async fn send_full<T>(
    io: TokioIo<T>,
    request: hyper::Request<http_body_util::Full<Bytes>>,
) -> Result<hyper::Response<hyper::body::Incoming>, Error>
where
    T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let (mut sender, connection) =
        hyper::client::conn::http1::handshake(io).await.map_err(|error| Error::Http(error.to_string()))?;
    tokio::spawn(async move {
        let _ = connection.await;
    });
    sender.send_request(request).await.map_err(|error| Error::Http(error.to_string()))
}

/// `max-age=<seconds>` of a `Cache-Control`.
fn max_age_of(value: &str) -> Option<u64> {
    value
        .split(',')
        .map(str::trim)
        .find_map(|part| part.strip_prefix("max-age="))
        .and_then(|seconds| seconds.trim().parse().ok())
}

#[cfg(test)]
pub(crate) mod tests {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    use super::*;

    /// Servers of the tests which stand for ones on the internet : nothing else of this computer does.
    pub(crate) static COUNT_AS_PUBLIC: parking_lot::Mutex<Vec<std::net::SocketAddr>> =
        parking_lot::Mutex::new(Vec::new());

    #[test]
    fn public_addresses_are_told_apart() {
        for public in ["8.8.8.8", "1.1.1.1", "2606:4700::1111", "64:ff9b::808:808", "2002:808:808::1"] {
            assert!(is_public_ip(public.parse().expect("an ip")), "{public}");
        }
        for private in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "0.1.2.3",
            "192.0.0.8",
            "198.18.0.1",
            "224.0.0.1",
            "240.0.0.1",
            "255.255.255.255",
            "192.0.2.1",
            "::1",
            "::",
            "fd00::1",
            "fe80::1",
            "::ffff:10.0.0.1",
            "::ffff:127.0.0.1",
            "2001:db8::1",
            "ff02::1",
            // The host of a machine of Azure, and addresses of IPv4 inside ones of IPv6.
            "168.63.129.16",
            "64:ff9b::a9fe:a9fe",
            "64:ff9b::7f00:1",
            "2002:7f00:1::",
            "2002:a00:5::1",
            "::7f00:1",
            "2001:0:1::1",
            "fec0::1",
        ] {
            assert!(!is_public_ip(private.parse().expect("an ip")), "{private}");
        }
    }

    /// Every address of a host has to be a public one, and a name nobody knows is told as one which is refused.
    #[tokio::test]
    async fn a_host_with_one_private_address_is_not_on_the_internet() {
        let at = |ip: &str| std::net::SocketAddr::new(ip.parse().expect("an ip"), 443);
        assert_eq!(all_public("one.com", vec![at("8.8.8.8"), at("1.1.1.1")]), Ok(vec![at("8.8.8.8"), at("1.1.1.1")]));
        for both in [["8.8.8.8", "10.0.0.5"], ["10.0.0.5", "8.8.8.8"], ["2606:4700::1111", "fd00::1"]] {
            assert_eq!(
                all_public("two.com", both.map(at).to_vec()),
                Err(Error::NotPublic("two.com".to_owned())),
                "{both:?}"
            );
        }
        let asked =
            |url: &str| Asked { method: "GET".to_owned(), url: url.to_owned(), headers: Vec::new(), body: Vec::new() };
        for (url, host) in [
            ("http://127.0.0.1:1/admin", "127.0.0.1"),
            ("http://2130706433/", "2130706433"),
            ("http://0x7f.1/", "0x7f.1"),
            ("http://[::1]:80/", "::1"),
            ("http://[::ffff:169.254.169.254]/latest", "::ffff:169.254.169.254"),
            ("http://169.254.169.254/latest/meta-data", "169.254.169.254"),
            ("https://10.0.0.5:8443/admin?x=", "10.0.0.5"),
            ("http://localhost:80/", "localhost"),
            ("http://name.invalid/", "name.invalid"),
        ] {
            let said = once_on_the_internet(asked(url), Duration::from_secs(20), 1024).await.expect_err("refused");
            assert_eq!(said, Error::NotPublic(host.to_owned()), "{url}");
            assert_eq!(said.to_string(), format!("{host} is no public address : it is not asked"));
        }
    }

    #[test]
    fn the_age_an_answer_may_be_kept() {
        assert_eq!(max_age_of("public, max-age=19876, must-revalidate"), Some(19876));
        assert_eq!(max_age_of("no-cache"), None);
    }

    #[tokio::test]
    async fn what_is_no_address_of_http_is_refused_in_words() {
        for url in ["full_url_here", "ftp://example.com/file", "example.com/path"] {
            let said = get(url, Duration::from_secs(1)).await.expect_err("no address of HTTP");
            assert_eq!(said, Error::NotAnAddress(url.to_owned()));
            assert_eq!(said.to_string(), format!("Invalid URL '{url}' : an address starts with http:// or https://."));
            let asked = Asked { method: "GET".to_owned(), url: url.to_owned(), headers: Vec::new(), body: Vec::new() };
            let said = request(asked, Duration::from_secs(1), 1024).await.expect_err("no address of HTTP");
            assert_eq!(said, Error::NotAnAddress(url.to_owned()));
        }
        // An address without a host.
        let said = get("http:///path", Duration::from_secs(1)).await.expect_err("no host");
        assert!(matches!(said, Error::NotAnAddress(_) | Error::NoHost(_)), "{said:?}");
        assert!(said.to_string().starts_with("Invalid URL") && !said.is_unreachable(), "{said}");
    }

    /// Why a request gave no answer is told by its kind, and written in the words it always had : what hands on the
    /// text alone (the code of an account reads it as the message of its error) reads the same text.
    #[tokio::test]
    async fn what_went_wrong_is_told_by_its_kind_and_in_the_words_it_always_had() {
        // A name which is no host. (A machine with much to do asks the servers of names for longer.)
        let said = get("http://name.invalid/", Duration::from_secs(60)).await.expect_err("no such host");
        assert_eq!(said, Error::HostNotFound("name.invalid".to_owned()));
        assert_eq!(String::from(said.clone()), "getaddrinfo ENOTFOUND name.invalid");
        assert!(said.is_unreachable());
        // A port nothing listens on.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a free port");
        let port = listener.local_addr().expect("an address").port();
        drop(listener);
        let said = get(&format!("http://127.0.0.1:{port}/"), Duration::from_secs(10)).await.expect_err("refused");
        let Error::Connect { code, ip, port: tried } = &said else { panic!("{said:?}") };
        assert_eq!((code.as_str(), ip.to_string().as_str(), *tried), ("ECONNREFUSED", "127.0.0.1", port));
        assert_eq!(said.to_string(), format!("connect ECONNREFUSED 127.0.0.1:{port}"));
        assert!(said.is_unreachable());
        // A server which takes the connection and says nothing : the time is over.
        let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a free port");
        let address = silent.local_addr().expect("an address");
        let held = tokio::spawn(async move {
            let _held = silent.accept().await;
            tokio::time::sleep(Duration::from_secs(5)).await;
        });
        let said = get(&format!("http://{address}/"), Duration::from_millis(200)).await.expect_err("too late");
        assert_eq!(said, Error::TimedOut(200));
        assert_eq!(said.to_string(), "timeout of 200ms exceeded");
        assert!(said.is_unreachable());
        held.abort();
        // An answer which is longer than it may be, and one which says what is no HTTP : wrong answers, not a
        // server which is not there.
        let serve = |answer: &'static [u8]| async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a free port");
            let address = listener.local_addr().expect("an address");
            tokio::spawn(async move {
                while let Ok((mut stream, _)) = listener.accept().await {
                    let mut asked = [0_u8; 1024];
                    let _ = stream.read(&mut asked).await;
                    let _ = stream.write_all(answer).await;
                }
            });
            address
        };
        let long = serve(b"HTTP/1.1 200 OK\r\ncontent-length: 20\r\n\r\n01234567890123456789").await;
        let asked = |address: std::net::SocketAddr| Asked {
            method: "GET".to_owned(),
            url: format!("http://{address}/"),
            headers: Vec::new(),
            body: Vec::new(),
        };
        let said = once(asked(long), Duration::from_secs(5), 10).await.expect_err("too long");
        assert!(matches!(said, Error::TooLong(_)), "{said:?}");
        assert_eq!(said.to_string(), "length limit exceeded");
        assert!(!said.is_unreachable());
        let noise = serve(b"this is no answer of HTTP\r\n\r\n").await;
        let said = once(asked(noise), Duration::from_secs(5), 1024).await.expect_err("no HTTP");
        assert!(matches!(said, Error::Http(_)), "{said:?}");
        assert!(!said.is_unreachable());
        // Every kind writes what it says.
        assert_eq!(Error::TooManyRedirects.to_string(), "too many redirects");
        assert_eq!(Error::NoHost("http:///x".to_owned()).to_string(), "Invalid URL http:///x");
        assert_eq!(
            Error::Tls("invalid peer certificate: UnknownIssuer".to_owned()).to_string(),
            "invalid peer certificate: UnknownIssuer"
        );
    }

    #[tokio::test]
    async fn a_request_follows_redirects_and_inflates_its_answer() {
        use std::io::Write as _;
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.expect("a free port");
        let address = listener.local_addr().expect("its address");
        tokio::spawn(async move {
            // First : a redirect of a POST by 302. Then : the answer, gzipped, to what is now a GET.
            let (mut socket, _) = listener.accept().await.expect("a connection");
            let mut asked = [0_u8; 1024];
            let _ = socket.read(&mut asked).await;
            assert!(String::from_utf8_lossy(&asked).starts_with("POST /a HTTP/1.1"));
            socket
                .write_all(b"HTTP/1.1 302 Moved\r\nLocation: /b\r\nContent-Length: 0\r\n\r\n")
                .await
                .expect("written");
            let (mut socket, _) = listener.accept().await.expect("a connection");
            let read = socket.read(&mut asked).await.expect("a request");
            let text = String::from_utf8_lossy(&asked[..read]).into_owned();
            assert!(text.starts_with("GET /b HTTP/1.1"), "{text}");
            assert!(text.contains("authorization: Basic x"), "the same host keeps the authorization");
            let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(b"inflated").expect("compressed");
            let body = encoder.finish().expect("compressed");
            let head = format!(
                "HTTP/1.1 404 Gone Fishing\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",
                body.len()
            );
            socket.write_all(head.as_bytes()).await.expect("written");
            socket.write_all(&body).await.expect("written");
        });
        let asked = Asked {
            method: "POST".to_owned(),
            url: format!("http://{address}/a"),
            headers: vec![("authorization".to_owned(), "Basic x".to_owned())],
            body: b"body".to_vec(),
        };
        let answered = request(asked, Duration::from_secs(5), 1024).await.expect("an answer");
        assert_eq!(
            (answered.status, answered.status_text.as_str(), answered.body.as_slice()),
            (404, "Gone Fishing", b"inflated".as_slice())
        );
        assert_eq!(resolve_location("https://h/x/info/refs", "y"), "https://h/x/info/y");
        assert_eq!(resolve_location("https://h/x", "https://o/z"), "https://o/z");
    }

    /// A server which answers every request with the same bytes.
    async fn answering(answer: Vec<u8>) -> std::net::SocketAddr {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.expect("a free port");
        let address = listener.local_addr().expect("its address");
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut asked = [0_u8; 2048];
                let _ = socket.read(&mut asked).await;
                let _ = socket.write_all(&answer).await;
                let _ = socket.shutdown().await;
            }
        });
        address
    }

    fn answer_with(head: &str, body: &[u8]) -> Vec<u8> {
        let mut answer =
            format!("HTTP/1.1 {head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).into_bytes();
        answer.extend_from_slice(body);
        answer
    }

    fn asked_of(address: std::net::SocketAddr) -> Asked {
        Asked { method: "GET".to_owned(), url: format!("http://{address}/file"), headers: Vec::new(), body: Vec::new() }
    }

    #[tokio::test]
    async fn the_body_of_an_answer_which_went_well_goes_into_a_file_as_it_was_before_it_was_compressed() {
        use std::io::Write as _;
        let content: Vec<u8> = (0..200_000_u32).flat_map(|at| (at % 251).to_le_bytes()).collect();
        let gzip = {
            let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(&content).expect("compressed");
            encoder.finish().expect("compressed")
        };
        let zlib = {
            let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(&content).expect("compressed");
            encoder.finish().expect("compressed")
        };
        let brotli = {
            let mut out = Vec::new();
            {
                let mut encoder = brotli::CompressorWriter::new(&mut out, 4096, 5, 22);
                encoder.write_all(&content).expect("compressed");
            }
            out
        };
        let folder = tempfile::tempdir().expect("a folder");
        let length = u64::try_from(content.len()).expect("a length");
        for (name, head, body) in [
            ("plain", "200 OK".to_owned(), &content),
            ("gzip", "200 OK\r\nContent-Encoding: gzip".to_owned(), &gzip),
            ("deflate", "201 Created\r\nContent-Encoding: deflate".to_owned(), &zlib),
            ("br", "200 OK\r\nContent-Encoding: BR".to_owned(), &brotli),
        ] {
            let address = answering(answer_with(&head, body)).await;
            let file = folder.path().join(name);
            let (answered, saved) =
                once_into(asked_of(address), Duration::from_secs(10), 1024, &file, length).await.expect("an answer");
            assert_eq!((saved, answered.body.len()), (Some(length), 0), "{name}");
            assert!(std::fs::read(&file).expect("the file") == content, "{name} : the file is what was sent");
            // Read whole, the same answer is the same bytes.
            let whole = once(asked_of(address), Duration::from_secs(10), content.len()).await.expect("an answer");
            assert!(whole.body == content, "{name} : the body is what was sent");
        }

        // A file which is longer than it may be is no file : as it came, and once it is inflated.
        for (name, head, body) in
            [("long", "200 OK".to_owned(), &content), ("long.gz", "200 OK\r\nContent-Encoding: gzip".to_owned(), &gzip)]
        {
            let address = answering(answer_with(&head, body)).await;
            let file = folder.path().join(name);
            let said = once_into(asked_of(address), Duration::from_secs(10), 1024, &file, length - 1)
                .await
                .expect_err("too long");
            assert!(matches!(said, Error::TooLong(_)), "{name} : {said:?}");
            assert!(!file.exists(), "{name} : nothing is left of it");
        }
        // An answer which did not go well is read as any answer, within what an answer may be : no file is made.
        let address = answering(answer_with("404 Not Found\r\nContent-Encoding: gzip", &{
            let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(b"no such file").expect("compressed");
            encoder.finish().expect("compressed")
        }))
        .await;
        let file = folder.path().join("missing");
        let (answered, saved) =
            once_into(asked_of(address), Duration::from_secs(10), 1024, &file, length).await.expect("an answer");
        assert_eq!((answered.status, answered.body.as_slice(), saved), (404, b"no such file".as_slice(), None));
        assert!(!file.exists());
        let address = answering(answer_with("500 Internal Server Error", &content)).await;
        let said =
            once_into(asked_of(address), Duration::from_secs(10), 1024, &file, length).await.expect_err("too long");
        assert!(matches!(said, Error::TooLong(_)), "{said:?}");

        // A body which ends before it is whole, a file which can not be written, and a server which says nothing.
        let address = answering(answer_with("200 OK\r\nContent-Encoding: gzip", &gzip[..gzip.len() / 2])).await;
        let file = folder.path().join("half");
        let said =
            once_into(asked_of(address), Duration::from_secs(10), 1024, &file, length).await.expect_err("half a body");
        assert!(matches!(said, Error::Http(_)), "{said:?}");
        assert!(!file.exists(), "half a file is no file");
        let address = answering(answer_with("200 OK", &content)).await;
        let nowhere = folder.path().join("no/such/folder/file");
        let said =
            once_into(asked_of(address), Duration::from_secs(10), 1024, &nowhere, length).await.expect_err("no folder");
        assert!(
            matches!(&said, Error::File(text) if text.starts_with("The file of the answer could not be written : ")),
            "{said:?}"
        );
        assert!(!said.is_unreachable());
        let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a free port");
        let address = silent.local_addr().expect("an address");
        let held = tokio::spawn(async move {
            let _held = silent.accept().await;
            tokio::time::sleep(Duration::from_secs(5)).await;
        });
        let file = folder.path().join("late");
        let said =
            once_into(asked_of(address), Duration::from_millis(200), 1024, &file, length).await.expect_err("too late");
        assert_eq!(said, Error::TimedOut(200));
        assert!(!file.exists());
        held.abort();
    }

    #[tokio::test]
    async fn an_answer_is_read_while_it_arrives() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.expect("a free port");
        let address = listener.local_addr().expect("its address");
        let (next, mut wait) = tokio::sync::mpsc::channel::<()>(1);
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("a connection");
            let mut asked = [0_u8; 2048];
            let read = socket.read(&mut asked).await.expect("a request");
            let text = String::from_utf8_lossy(&asked[..read]).into_owned();
            let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n";
            socket.write_all(head.as_bytes()).await.expect("written");
            for piece in ["5\r\nfirst\r\n", "6\r\nsecond\r\n"] {
                socket.write_all(piece.as_bytes()).await.expect("written");
                // The next piece is sent once this one was read : it was not kept back.
                let _ = wait.recv().await;
            }
            socket.write_all(b"0\r\n\r\n").await.expect("written");
            text
        });
        let asked = Asked {
            method: "POST".to_owned(),
            url: format!("http://{address}/messages"),
            headers: vec![("x-api-key".to_owned(), "k".to_owned())],
            body: b"{}".to_vec(),
        };
        let mut live = live(&asked, Duration::from_secs(5), Duration::from_secs(5)).await.expect("a head");
        assert_eq!((live.status, live.header("content-type")), (200, Some("text/event-stream")));
        assert_eq!(live.header("retry-after"), None);
        assert_eq!(live.piece().await.expect("a piece").as_deref(), Some(b"first".as_slice()));
        next.send(()).await.expect("the server waits");
        assert_eq!(live.piece().await.expect("a piece").as_deref(), Some(b"second".as_slice()));
        next.send(()).await.expect("the server waits");
        assert_eq!(live.piece().await.expect("the end"), None);
        let request = server.await.expect("the server");
        assert!(request.starts_with("POST /messages HTTP/1.1"), "{request}");
        assert!(request.contains("accept-encoding: identity"), "{request}");
        assert!(format!("{live:?}").contains("status: 200"));
    }

    #[tokio::test]
    async fn a_silent_answer_and_a_head_which_never_comes_are_out_of_time() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.expect("a free port");
        let address = listener.local_addr().expect("its address");
        let held = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("a connection");
            let mut asked = [0_u8; 2048];
            let _ = socket.read(&mut asked).await;
            let head = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nhi\r\n";
            socket.write_all(head.as_bytes()).await.expect("written");
            let (_second, _) = listener.accept().await.expect("a connection");
            tokio::time::sleep(Duration::from_secs(5)).await;
        });
        let mut silent =
            live(&asked_of(address), Duration::from_secs(5), Duration::from_millis(150)).await.expect("a head");
        assert_eq!(silent.piece().await.expect("a piece").as_deref(), Some(b"hi".as_slice()));
        assert_eq!(silent.piece().await.expect_err("silence"), Error::TimedOut(150));
        drop(silent);
        let late =
            live(&asked_of(address), Duration::from_millis(150), Duration::from_secs(5)).await.expect_err("no head");
        assert_eq!(late, Error::TimedOut(150));
        held.abort();
    }

    #[tokio::test]
    async fn the_words_of_a_refusal_are_read_whole_and_a_cut_answer_is_an_error() {
        use std::io::Write as _;
        // A refusal, compressed by a server which compresses whatever it is asked.
        let packed = {
            let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(b"{\"error\":{\"message\":\"no credit\"}}").expect("compressed");
            encoder.finish().expect("compressed")
        };
        let address = answering(answer_with("402 Payment Required\r\nContent-Encoding: gzip", &packed)).await;
        let refused = live(&asked_of(address), Duration::from_secs(5), Duration::from_secs(5)).await.expect("a head");
        assert_eq!(refused.status, 402);
        assert_eq!(refused.rest(1024).await.expect("its words"), b"{\"error\":{\"message\":\"no credit\"}}");
        let address = answering(answer_with("500 Internal Server Error", &[b'x'; 2000])).await;
        let long = live(&asked_of(address), Duration::from_secs(5), Duration::from_secs(5)).await.expect("a head");
        assert!(matches!(long.rest(1000).await.expect_err("too long"), Error::TooLong(_)));
        // The connection ends in the middle of the body.
        let address = answering(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhel".to_vec()).await;
        let mut cut = live(&asked_of(address), Duration::from_secs(5), Duration::from_secs(5)).await.expect("a head");
        let mut last = cut.piece().await;
        while matches!(last, Ok(Some(_))) {
            last = cut.piece().await;
        }
        assert!(matches!(last.expect_err("cut"), Error::Http(_)));
    }

    #[tokio::test]
    async fn an_answer_is_read_whole() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.expect("a free port");
        let address = listener.local_addr().expect("its address");
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("a connection");
            let mut asked = [0_u8; 1024];
            let _ = socket.read(&mut asked).await;
            let answer = "HTTP/1.1 200 OK\r\nCache-Control: max-age=60\r\nTransfer-Encoding: chunked\r\n\r\n5\r\n{\"a\":\r\n2\r\n1}\r\n0\r\n\r\n";
            socket.write_all(answer.as_bytes()).await.expect("written");
        });
        let fetched = get(&format!("http://{address}/keys?x=1"), Duration::from_secs(5)).await.expect("an answer");
        assert_eq!(fetched.status, 200);
        assert_eq!(fetched.body, br#"{"a":1}"#);
        assert_eq!(fetched.max_age, Some(60));
    }
}
