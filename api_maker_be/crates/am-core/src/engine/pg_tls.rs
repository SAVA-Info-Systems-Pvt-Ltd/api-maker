//! PostgreSQL over TLS, as `pg` makes such a connection : what the connection string asks for (`pg-connection-string`
//! reads it, then `ConnectionParameters`), the `SSLRequest` before the handshake, and the checks Node.js makes on the
//! certificate of the server, with the words of Node.js when one fails.
//!
//! The certificate authorities trusted by default are the ones Node.js carries (Mozilla's list,
//! `webpki-roots`). `sslrootcert` replaces them, as `ca` does in Node.js. The name of the server is checked the
//! way `tls.checkServerIdentity` checks it, not the way `rustls` would : the names of the certificate first, its
//! common name when it has none.

use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::{Arc, LazyLock};
use std::task::{Context, Poll};

use bson::{Bson, Document, doc};
use parking_lot::Mutex;
use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::pem::PemObject as _;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{CertificateError, DigitallySignedStruct, RootCertStore, SignatureScheme};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _, ReadBuf};
use tokio::net::TcpStream;

use crate::error::Exception;

/// What `SSLRequest` is : its length, and the code which asks for TLS.
const SSL_REQUEST: [u8; 8] = [0, 0, 0, 8, 0x04, 0xd2, 0x16, 0x2f];

/// How the connections of a connection string are made, as `pg` reads it.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Tls {
    /// The files the connection string names (`sslcert`, `sslkey`, `sslrootcert`, in that order) :
    /// `pg-connection-string` reads them for every connection, before anything else.
    files: [Option<String>; 3],
    mode: Mode,
    /// What was built for its connections, kept with it.
    kept: Kept,
}

/// What the connections of a connection string are made with over TLS, built once : the authorities of its file
/// read, the check of the chains and the configuration of rustls made of them. That is the dear part of a
/// connection over TLS, and the same for every connection of a pool : each takes it as it is.
struct Built {
    /// The files it was built from : it is built anew when one of them holds something else.
    read: [Option<Vec<u8>>; 3],
    /// The configuration. Its verifier is of no connection : each connection puts its own into its copy.
    config: rustls::ClientConfig,
    checks: Arc<Checks>,
}

/// What a connection string keeps of what was built for it. Every copy of the connection string keeps the same
/// one : a pool has the one of its target. It says nothing of what the connection string asks for : two which ask
/// the same are the same, whatever was built for either.
#[derive(Clone, Default)]
struct Kept(Arc<Mutex<Option<Arc<Built>>>>);

impl PartialEq for Kept {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for Kept {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(if self.0.lock().is_some() { "Kept(built)" } else { "Kept(nothing)" })
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
enum Mode {
    /// Without TLS.
    #[default]
    Off,
    /// Over TLS.
    On(Secured),
    /// `pg` throws this for the connection string, once it read the files.
    Fails(Box<Exception>),
}

/// What a connection over TLS checks.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Secured {
    /// The certificate of the server has to be one an authority signed (`rejectUnauthorized`).
    verify_chain: bool,
    /// It has to name the server (`checkServerIdentity`), when its authority is checked.
    verify_name: bool,
    /// TLS from the first byte (`sslnegotiation=direct`), without asking the server first.
    direct: bool,
    /// `ssl` was a text `pg` knows nothing of : the connection fails once the server takes TLS.
    text: Option<String>,
}

/// The value `ssl` has on the way through `pg-connection-string` and `ConnectionParameters`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ssl {
    Undefined,
    Flag(bool),
    Text(String),
    Object { reject_unauthorized: bool, check_identity: bool },
}

impl Ssl {
    fn is_truthy(&self) -> bool {
        match self {
            Self::Undefined => false,
            Self::Flag(flag) => *flag,
            Self::Text(text) => !text.is_empty(),
            Self::Object { .. } => true,
        }
    }
}

impl Tls {
    /// What the options of a connection string (what follows `?`) ask for.
    pub(super) fn parse(options: &str) -> Self {
        // `URLSearchParams` : the last value of a name is the one, `+` is a space.
        let mut params: Vec<(String, String)> = Vec::new();
        for pair in options.split('&').filter(|pair| !pair.is_empty()) {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            let (name, value) = (form_decode(name), form_decode(value));
            params.retain(|(known, _)| *known != name);
            params.push((name, value));
        }
        let get = |name: &str| params.iter().find(|(known, _)| known == name).map(|(_, value)| value.clone());
        let given = |name: &str| get(name).filter(|value| !value.is_empty());

        let mut ssl = match get("ssl") {
            None => Ssl::Undefined,
            Some(text) if text == "true" || text == "1" => Ssl::Flag(true),
            Some(text) if text == "0" => Ssl::Flag(false),
            Some(text) => Ssl::Text(text),
        };
        let files = [given("sslcert"), given("sslkey"), given("sslrootcert")];
        let mode = given("sslmode");
        if files.iter().any(Option::is_some) || mode.is_some() {
            ssl = Ssl::Object { reject_unauthorized: true, check_identity: true };
        }
        // What the connection string says : the environment of the process (`PGSSLNEGOTIATION`) is not read.
        let negotiation = get("sslnegotiation");
        if negotiation.as_deref() == Some("direct") && ssl == Ssl::Undefined {
            ssl = Ssl::Flag(true);
        }
        let fails = |message: String| Self {
            files: files.clone(),
            mode: Mode::Fails(Box::new(error(&message))),
            kept: Kept::default(),
        };

        // A mode is given : `ssl` is an object by now.
        let libpq = get("uselibpqcompat").as_deref() == Some("true");
        let has_ca = files[2].is_some();
        match mode.as_deref() {
            Some("disable") => ssl = Ssl::Flag(false),
            Some(mode) => {
                let Ssl::Object { reject_unauthorized, check_identity } = &mut ssl else {
                    unreachable!("a mode makes an object")
                };
                match (libpq, mode) {
                    // What libpq means by each mode.
                    (true, "prefer") => *reject_unauthorized = false,
                    (true, "require") if has_ca => *check_identity = false,
                    (true, "require") => *reject_unauthorized = false,
                    (true, "verify-ca") if !has_ca => return fails(VERIFY_CA_WITHOUT_CA.to_owned()),
                    (true, "verify-ca") => *check_identity = false,
                    // Every other mode checks everything (`prefer`, `require` and `verify-ca` warn that they do).
                    (false, "no-verify") => *reject_unauthorized = false,
                    _ => {}
                }
            }
            None => {}
        }

        // `ConnectionParameters` : a connection string which says nothing of TLS has none (the environment of the
        // process, `PGSSLMODE`, is not read).
        if ssl == Ssl::Undefined {
            ssl = Ssl::Flag(false);
        }
        if let Ssl::Text(text) = &ssl {
            if text == "true" {
                ssl = Ssl::Flag(true);
            } else if text == "no-verify" {
                ssl = Ssl::Object { reject_unauthorized: false, check_identity: true };
            }
        }
        if let Some(negotiation) = negotiation.as_deref()
            && negotiation != "postgres"
            && negotiation != "direct"
        {
            return fails(format!(
                "Invalid sslnegotiation value: \"{negotiation}\". Valid values are \"postgres\" and \"direct\"."
            ));
        }
        let direct = negotiation.as_deref() == Some("direct");
        if direct && !ssl.is_truthy() {
            return fails("sslnegotiation=direct requires SSL to be enabled".to_owned());
        }

        let mode = match ssl {
            ssl if !ssl.is_truthy() => Mode::Off,
            Ssl::Object { reject_unauthorized, check_identity } => {
                Mode::On(Secured { verify_chain: reject_unauthorized, verify_name: check_identity, direct, text: None })
            }
            Ssl::Text(text) => Mode::On(Secured { verify_chain: true, verify_name: true, direct, text: Some(text) }),
            _ => Mode::On(Secured { verify_chain: true, verify_name: true, direct, text: None }),
        };
        Self { files, mode, kept: Kept::default() }
    }

    /// Whether connections are made over TLS (or fail on the way to it).
    #[cfg(test)]
    pub(super) fn is_on(&self) -> bool {
        !matches!(self.mode, Mode::Off)
    }

    /// What a connection needs before it is made : the files are read, and what `pg` throws for the connection
    /// string is thrown. `None` for a connection without TLS.
    ///
    /// # Errors
    ///
    /// The error `fs.readFileSync` throws for a file, then the one `pg` throws for the connection string.
    pub(super) fn prepare(&self) -> Result<Option<Prepared>, Box<Exception>> {
        let mut read: [Option<Vec<u8>>; 3] = [None, None, None];
        for (slot, path) in read.iter_mut().zip(&self.files) {
            if let Some(path) = path {
                *slot = Some(std::fs::read(path).map_err(|error| Box::new(file_error(&error, path)))?);
            }
        }
        let secured = match &self.mode {
            Mode::Off => return Ok(None),
            Mode::Fails(exception) => return Err(exception.clone()),
            Mode::On(secured) => secured.clone(),
        };
        // What the files made the last time is what they make now, as long as they hold the same : nothing is
        // built for a connection but the first of them, and the first after a file changed. The files themselves are
        // read every time, as `pg` reads them : a file which is gone is said for the connection which misses it.
        let kept = self.kept.0.lock().as_ref().filter(|built| built.read == read).cloned();
        let built = match kept {
            Some(built) => built,
            None => {
                let built = Arc::new(Built::of(read, &secured)?);
                *self.kept.0.lock() = Some(Arc::clone(&built));
                built
            }
        };
        Ok(Some(Prepared { built, secured }))
    }
}

impl Built {
    /// Builds what the connections are made with, from what the files of the connection string hold (`sslcert`,
    /// `sslkey`, `sslrootcert`).
    ///
    /// # Errors
    ///
    /// What Node.js throws for a file which holds no certificate or no key.
    fn of(read: [Option<Vec<u8>>; 3], secured: &Secured) -> Result<Self, Box<Exception>> {
        let [cert, key, ca] = &read;
        let provider = Arc::clone(&PROVIDER);
        let mut trusted: Vec<Vec<u8>> = Vec::new();
        let roots = match ca {
            None => Arc::clone(&DEFAULT_ROOTS),
            Some(pem) => {
                let mut roots = RootCertStore::empty();
                for found in CertificateDer::pem_slice_iter(pem) {
                    let found = found.map_err(|_| Box::new(error("error:0480006C:PEM routines::no start line")))?;
                    trusted.push(found.as_ref().to_vec());
                    // A certificate which is no authority (the one of the server itself) is trusted as it is.
                    let _ = roots.add(found);
                }
                Arc::new(roots)
            }
        };
        let chain = WebPkiServerVerifier::builder_with_provider(roots, Arc::clone(&provider)).build().ok();
        let checks = Arc::new(Checks {
            provider: Arc::clone(&provider),
            chain,
            trusted,
            verify_chain: secured.verify_chain,
            verify_name: secured.verify_name,
        });
        // The verifier of no connection : every connection has one of its own, with the host it is made to.
        let of_none = Arc::new(Verifier::of(Arc::clone(&checks), ""));
        let builder = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|problem| Box::new(error(&problem.to_string())))?
            .dangerous()
            .with_custom_certificate_verifier(of_none as Arc<dyn ServerCertVerifier>);
        let mut config = match (cert, key) {
            (Some(cert), Some(key)) => {
                let certs: Vec<CertificateDer<'static>> =
                    CertificateDer::pem_slice_iter(cert).filter_map(Result::ok).collect();
                let key = PrivateKeyDer::from_pem_slice(key)
                    .map_err(|_| Box::new(error("error:1E08010C:DECODER routines::unsupported")))?;
                builder.with_client_auth_cert(certs, key).map_err(|problem| Box::new(error(&problem.to_string())))?
            }
            _ => builder.with_no_client_auth(),
        };
        if secured.direct {
            config.alpn_protocols = vec![b"postgresql".to_vec()];
        }
        // Every connection makes its whole handshake, as `pg` does : a session is never taken up again, so the
        // certificate of the server is checked for each of them, and what is wrong with it is said for each.
        config.resumption = rustls::client::Resumption::disabled();
        Ok(Self { read, config, checks })
    }
}

/// What a connection over TLS is made with.
pub(super) struct Prepared {
    built: Arc<Built>,
    secured: Secured,
}

impl Prepared {
    /// Asks the server for TLS (unless it is spoken from the first byte) and makes the handshake.
    ///
    /// # Errors
    ///
    /// What the connection failed with, as `pg` and Node.js say it : an error of the stream, or an exception.
    pub(super) async fn secure(self, mut tcp: TcpStream, host: &str) -> Result<Stream, Refused> {
        if !self.secured.direct {
            tcp.write_all(&SSL_REQUEST).await.map_err(Refused::Io)?;
            let mut answer = [0_u8; 1];
            if tcp.read(&mut answer).await.map_err(Refused::Io)? == 0 {
                return Err(Refused::Io(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "Connection terminated unexpectedly",
                )));
            }
            match answer[0] {
                b'S' => {}
                b'N' => return Err(Refused::Exception(Box::new(error("The server does not support SSL connections")))),
                _ => {
                    return Err(Refused::Exception(Box::new(error(
                        "There was an error establishing an SSL connection",
                    ))));
                }
            }
        }
        if let Some(text) = &self.secured.text {
            let message = format!("Cannot use 'in' operator to search for 'key' in {text}");
            let mut exception = Exception::new(message.clone());
            exception.stack = Some(format!("TypeError: {message}"));
            return Err(Refused::Exception(Box::new(exception)));
        }

        // The name the server is asked for (SNI) : none for an address, as Node.js does. The certificate is
        // checked against that name (`servername`), and against `localhost` without one : the socket `pg` hands
        // to `tls.connect` has no host of its own.
        let (name, checked) = match host.parse::<IpAddr>() {
            Ok(address) => (ServerName::IpAddress(address.into()), "localhost"),
            // A name which is no name of the DNS is not sent (it is checked below all the same).
            Err(_) => (
                ServerName::try_from(host.to_owned())
                    .unwrap_or(ServerName::IpAddress(std::net::Ipv4Addr::LOCALHOST.into())),
                host,
            ),
        };
        // What is of this connection alone stays with it : the host its certificate has to name, and what Node.js
        // would have thrown for it. The configuration is a copy of the one which was built, with that verifier.
        let verifier = Arc::new(Verifier::of(Arc::clone(&self.built.checks), checked));
        let mut config = self.built.config.clone();
        config.dangerous().set_certificate_verifier(Arc::clone(&verifier) as Arc<dyn ServerCertVerifier>);
        let connector = tokio_rustls::TlsConnector::from(Arc::new(config));
        match connector.connect(name, tcp).await {
            Ok(stream) => Ok(Stream::Tls(Box::new(stream))),
            Err(problem) => Err(match verifier.failure.lock().take() {
                Some(exception) => Refused::Exception(Box::new(exception)),
                // The server went away during the handshake.
                None if matches!(
                    problem.kind(),
                    std::io::ErrorKind::UnexpectedEof
                        | std::io::ErrorKind::ConnectionReset
                        | std::io::ErrorKind::ConnectionAborted
                        | std::io::ErrorKind::BrokenPipe
                ) =>
                {
                    let mut exception =
                        error("Client network socket disconnected before secure TLS connection was established");
                    exception.fields = doc! { "code": "ECONNRESET" };
                    Refused::Exception(Box::new(exception))
                }
                None => Refused::Io(problem),
            }),
        }
    }
}

/// Why a connection over TLS was not made.
pub(super) enum Refused {
    /// The stream failed.
    Io(std::io::Error),
    /// What `pg` or Node.js throws.
    Exception(Box<Exception>),
}

/// A connection, over TLS or not.
#[derive(Debug)]
pub(super) enum Stream {
    Plain(TcpStream),
    Tls(Box<tokio_rustls::client::TlsStream<TcpStream>>),
}

impl Stream {
    /// The connection underneath.
    pub(super) fn tcp(&self) -> &TcpStream {
        match self {
            Self::Plain(tcp) => tcp,
            Self::Tls(stream) => stream.get_ref().0,
        }
    }

    /// Whether the server sent something or closed the connection, looked at without reading it.
    pub(super) fn has_news(&self) -> bool {
        let mut probe = [0_u8; 1];
        let mut buffer = ReadBuf::new(&mut probe);
        let mut context = Context::from_waker(std::task::Waker::noop());
        !matches!(self.tcp().poll_peek(&mut context, &mut buffer), Poll::Pending)
    }

    /// Writes the last bytes and closes the connection, without waiting for it : a connection over TLS says
    /// goodbye in a task of its own.
    pub(super) fn close_with(self, last: Vec<u8>) {
        match self {
            Self::Plain(tcp) => {
                // The socket takes these few bytes at once, or the connection is beyond a goodbye anyway.
                let _ = tcp.try_write(&last);
            }
            Self::Tls(mut stream) => {
                if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                    runtime.spawn(async move {
                        let goodbye = async {
                            let _ = stream.write_all(&last).await;
                            let _ = stream.shutdown().await;
                        };
                        let _ = tokio::time::timeout(std::time::Duration::from_secs(5), goodbye).await;
                    });
                }
            }
        }
    }
}

impl AsyncRead for Stream {
    fn poll_read(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(tcp) => Pin::new(tcp).poll_read(context, buffer),
            Self::Tls(stream) => Pin::new(stream.as_mut()).poll_read(context, buffer),
        }
    }
}

impl AsyncWrite for Stream {
    fn poll_write(self: Pin<&mut Self>, context: &mut Context<'_>, bytes: &[u8]) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            Self::Plain(tcp) => Pin::new(tcp).poll_write(context, bytes),
            Self::Tls(stream) => Pin::new(stream.as_mut()).poll_write(context, bytes),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(tcp) => Pin::new(tcp).poll_flush(context),
            Self::Tls(stream) => Pin::new(stream.as_mut()).poll_flush(context),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(tcp) => Pin::new(tcp).poll_shutdown(context),
            Self::Tls(stream) => Pin::new(stream.as_mut()).poll_shutdown(context),
        }
    }
}

static PROVIDER: LazyLock<Arc<CryptoProvider>> = LazyLock::new(|| Arc::new(rustls::crypto::ring::default_provider()));

/// The authorities Node.js trusts when it is given none.
static DEFAULT_ROOTS: LazyLock<Arc<RootCertStore>> =
    LazyLock::new(|| Arc::new(RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() }));

const VERIFY_CA_WITHOUT_CA: &str = "SECURITY WARNING: Using sslmode=verify-ca requires specifying a CA with sslrootcert. If a public CA is used, verify-ca allows connections to a server that somebody else may have registered with the CA, making you vulnerable to Man-in-the-Middle attacks. Either specify a custom CA certificate with sslrootcert parameter or use sslmode=verify-full for proper security.";

/// What every connection of a connection string checks the same way : built once, and shared by all of them.
#[derive(Debug)]
struct Checks {
    provider: Arc<CryptoProvider>,
    /// The check of the chain. `None` when no authority can be trusted.
    chain: Option<Arc<WebPkiServerVerifier>>,
    /// The certificates `sslrootcert` gave, as they are : OpenSSL trusts a certificate of the server which is
    /// one of them, also one which signed itself.
    trusted: Vec<Vec<u8>>,
    verify_chain: bool,
    verify_name: bool,
}

/// Checks the certificate of the server of one connection as Node.js does, and keeps the words Node.js has for
/// what is wrong with it. One for each connection : what is of a connection alone is here, never in what the
/// connections share.
#[derive(Debug)]
struct Verifier {
    checks: Arc<Checks>,
    /// The host the connection is made to.
    host: String,
    /// What Node.js would have thrown, when the certificate was refused.
    failure: Mutex<Option<Exception>>,
}

impl Verifier {
    fn of(checks: Arc<Checks>, host: &str) -> Self {
        Self { checks, host: host.to_owned(), failure: Mutex::new(None) }
    }
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let checks = &*self.checks;
        // Without `rejectUnauthorized` nothing is refused.
        if !checks.verify_chain {
            return Ok(ServerCertVerified::assertion());
        }
        let refuse = |exception: Exception, problem: rustls::Error| {
            *self.failure.lock() = Some(exception);
            Err(problem)
        };
        let checked = match &checks.chain {
            Some(chain) => chain.verify_server_cert(end_entity, intermediates, server_name, ocsp_response, now),
            None => Err(rustls::Error::InvalidCertificate(CertificateError::UnknownIssuer)),
        };
        let is_trusted_itself = checks.trusted.iter().any(|trusted| trusted.as_slice() == end_entity.as_ref());
        let checked =
            match checked {
                Err(rustls::Error::InvalidCertificate(
                    CertificateError::UnknownIssuer | CertificateError::Other(_),
                )) if is_trusted_itself => Ok(ServerCertVerified::assertion()),
                other => other,
            };
        match checked {
            // The name is checked below, as Node.js checks it.
            Ok(_)
            | Err(rustls::Error::InvalidCertificate(
                CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. },
            )) => {}
            Err(problem) => {
                let mut presented = vec![end_entity.as_ref()];
                presented.extend(intermediates.iter().map(AsRef::as_ref));
                return refuse(chain_error(&problem, &presented), problem);
            }
        }
        if checks.verify_name
            && let Err(reason) = identity(&self.host, end_entity.as_ref())
        {
            let problem = rustls::Error::InvalidCertificate(CertificateError::NotValidForName);
            return refuse(altname_error(&reason, &self.host), problem);
        }
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            signed,
            &self.checks.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            signed,
            &self.checks.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.checks.provider.signature_verification_algorithms.supported_schemes()
    }
}

/// How long Node.js waits for an address before it tries the next one (`autoSelectFamilyAttemptTimeout`).
const ATTEMPT: std::time::Duration = std::time::Duration::from_millis(250);

/// `ETIMEDOUT` of the system.
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
const ETIMEDOUT: i32 = 60;
#[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "freebsd")))]
const ETIMEDOUT: i32 = 110;

/// Connects to the server as `net.connect` of Node.js does for `pg`, and fails with its errors : `getaddrinfo
/// ENOTFOUND` for a name nobody knows, `connect ECONNREFUSED address:port` (with its `errno`, `code`, `syscall`,
/// `address` and `port`) for one address, and an `AggregateError` of those when a name has several addresses :
/// they are tried one family after the other (`autoSelectFamily`), each but the last for 250 ms.
///
/// # Errors
///
/// What Node.js throws.
pub(super) async fn connect_tcp(host: &str, port: u16) -> Result<TcpStream, Box<Exception>> {
    let addresses: Vec<SocketAddr> = match host.parse::<IpAddr>() {
        Ok(address) => vec![SocketAddr::new(address, port)],
        Err(_) => {
            let found: Vec<SocketAddr> =
                tokio::net::lookup_host((host, port)).await.map(Iterator::collect).unwrap_or_default();
            // One family after the other, starting with the family of the first address; each address once.
            let first_is_v6 = found.first().is_some_and(SocketAddr::is_ipv6);
            let mut families: [Vec<SocketAddr>; 2] = [Vec::new(), Vec::new()];
            for address in found {
                let family = &mut families[usize::from(address.is_ipv6() != first_is_v6)];
                if !family.contains(&address) {
                    family.push(address);
                }
            }
            let mut ordered = Vec::new();
            for at in 0..families[0].len().max(families[1].len()) {
                ordered.extend(families[0].get(at));
                ordered.extend(families[1].get(at));
            }
            ordered
        }
    };
    match addresses.as_slice() {
        [] => Err(Box::new(not_found(host))),
        [address] => TcpStream::connect(*address).await.map_err(|problem| Box::new(connect_error(&problem, *address))),
        _ => {
            let mut errors: Vec<Exception> = Vec::new();
            let last = addresses.len() - 1;
            for (at, address) in addresses.iter().enumerate() {
                let attempt = TcpStream::connect(*address);
                let result = if at < last {
                    tokio::time::timeout(ATTEMPT, attempt)
                        .await
                        .unwrap_or_else(|_| Err(std::io::Error::from_raw_os_error(ETIMEDOUT)))
                } else {
                    attempt.await
                };
                match result {
                    Ok(stream) => return Ok(stream),
                    Err(problem) => errors.push(connect_error(&problem, *address)),
                }
            }
            let code =
                errors.first().and_then(|error| error.fields.get_str("code").ok()).unwrap_or("UNKNOWN").to_owned();
            let listed: Vec<Bson> = errors
                .into_iter()
                .map(|error| {
                    let mut listed = doc! { "stack": error.stack.unwrap_or_default(), "message": error.message };
                    listed.extend(error.fields);
                    Bson::Document(listed)
                })
                .collect();
            // An `AggregateError` without a message has none of its own.
            let mut exception = Exception::new(String::new());
            exception.stack = Some(format!("AggregateError [{code}]: "));
            exception.fields = doc! { "errors": listed, "code": code };
            Err(Box::new(exception))
        }
    }
}

/// `getaddrinfo ENOTFOUND host`.
fn not_found(host: &str) -> Exception {
    let mut exception = error(&format!("getaddrinfo ENOTFOUND {host}"));
    exception.fields = doc! { "errno": -3008, "code": "ENOTFOUND", "syscall": "getaddrinfo", "hostname": host };
    exception
}

/// `connect ECONNREFUSED address:port`, as libuv names what the system said.
fn connect_error(problem: &std::io::Error, address: SocketAddr) -> Exception {
    use std::io::ErrorKind as K;
    let code = match problem.kind() {
        K::ConnectionRefused => "ECONNREFUSED",
        K::TimedOut => "ETIMEDOUT",
        K::HostUnreachable => "EHOSTUNREACH",
        K::NetworkUnreachable => "ENETUNREACH",
        K::NetworkDown => "ENETDOWN",
        K::ConnectionReset => "ECONNRESET",
        K::AddrNotAvailable => "EADDRNOTAVAIL",
        K::PermissionDenied => "EACCES",
        _ if problem.raw_os_error() == Some(ETIMEDOUT) => "ETIMEDOUT",
        _ => "UNKNOWN",
    };
    let (ip, port) = (address.ip().to_string(), address.port());
    let mut exception = error(&format!("connect {code} {ip}:{port}"));
    exception.fields = doc! {
        "errno": -problem.raw_os_error().unwrap_or(0),
        "code": code,
        "syscall": "connect",
        "address": ip,
        "port": i32::from(port),
    };
    exception
}

/// An `Error` of JavaScript with a message.
fn error(message: &str) -> Exception {
    let mut exception = Exception::new(message.to_owned());
    exception.stack = Some(format!("Error: {message}"));
    exception
}

/// The error of a chain OpenSSL refuses, as Node.js throws it : its message and its code.
fn chain_error(problem: &rustls::Error, presented: &[&[u8]]) -> Exception {
    let (code, message) = match problem {
        // `Other` : a certificate of an authority used by the server itself (one which signed itself).
        rustls::Error::InvalidCertificate(
            CertificateError::UnknownIssuer | CertificateError::BadSignature | CertificateError::Other(_),
        ) => unknown_issuer(presented),
        rustls::Error::InvalidCertificate(CertificateError::Expired | CertificateError::ExpiredContext { .. }) => {
            ("CERT_HAS_EXPIRED", "certificate has expired")
        }
        rustls::Error::InvalidCertificate(
            CertificateError::NotValidYet | CertificateError::NotValidYetContext { .. },
        ) => ("CERT_NOT_YET_VALID", "certificate is not yet valid"),
        rustls::Error::InvalidCertificate(
            CertificateError::InvalidPurpose | CertificateError::InvalidPurposeContext { .. },
        ) => ("INVALID_PURPOSE", "unsupported certificate purpose"),
        rustls::Error::InvalidCertificate(CertificateError::Revoked) => ("CERT_REVOKED", "certificate revoked"),
        other => {
            let mut exception = error(&other.to_string());
            exception.fields = Document::new();
            return exception;
        }
    };
    let mut exception = error(message);
    exception.fields = doc! { "code": code };
    exception
}

/// What OpenSSL says of a chain none of whose authorities is trusted : by the shape of the chain the server sent.
fn unknown_issuer(presented: &[&[u8]]) -> (&'static str, &'static str) {
    let parsed: Vec<Parsed<'_>> = presented.iter().filter_map(|der| parse(der)).collect();
    let Some(leaf) = parsed.first() else {
        return ("UNABLE_TO_GET_ISSUER_CERT_LOCALLY", "unable to get local issuer certificate");
    };
    if leaf.issuer == leaf.subject {
        return ("DEPTH_ZERO_SELF_SIGNED_CERT", "self-signed certificate");
    }
    // The chain as OpenSSL builds it from the certificates the server sent.
    let mut current = leaf;
    let mut length = 1;
    while let Some(issuer) = parsed[1..].iter().find(|candidate| candidate.subject == current.issuer) {
        length += 1;
        if issuer.issuer == issuer.subject {
            return ("SELF_SIGNED_CERT_IN_CHAIN", "self-signed certificate in certificate chain");
        }
        if length > parsed.len() {
            break;
        }
        current = issuer;
    }
    if length == 1 {
        ("UNABLE_TO_VERIFY_LEAF_SIGNATURE", "unable to verify the first certificate")
    } else {
        ("UNABLE_TO_GET_ISSUER_CERT_LOCALLY", "unable to get local issuer certificate")
    }
}

/// The error of a certificate which does not name the server (`ERR_TLS_CERT_ALTNAME_INVALID`), with its
/// properties in the order Node.js gives them : its message comes last. Node.js also gives the certificate itself
/// (`cert`, before the message) : it is left out.
fn altname_error(reason: &str, host: &str) -> Exception {
    let message = format!("Hostname/IP does not match certificate's altnames: {reason}");
    let mut exception = Exception::new(message.clone());
    exception.stack = Some(format!("Error [ERR_TLS_CERT_ALTNAME_INVALID]: {message}"));
    let host = host.strip_suffix('.').unwrap_or(host);
    exception.fields =
        doc! { "code": "ERR_TLS_CERT_ALTNAME_INVALID", "reason": reason, "host": host, "message": message };
    exception
}

/// The error `fs.readFileSync` throws for a file it can not read.
fn file_error(problem: &std::io::Error, path: &str) -> Exception {
    let (errno, code, text) = match problem.kind() {
        std::io::ErrorKind::NotFound => (-2, "ENOENT", "no such file or directory"),
        std::io::ErrorKind::PermissionDenied => (-13, "EACCES", "permission denied"),
        std::io::ErrorKind::IsADirectory => {
            let message = "EISDIR: illegal operation on a directory, read";
            let mut exception = error(message);
            exception.fields = doc! { "errno": -21, "code": "EISDIR", "syscall": "read" };
            return exception;
        }
        _ => (-(problem.raw_os_error().unwrap_or(5)), "EIO", "i/o error"),
    };
    let message = format!("{code}: {text}, open '{path}'");
    let mut exception = error(&message);
    exception.fields = doc! { "errno": errno, "code": code, "syscall": "open", "path": path };
    exception
}

/// `application/x-www-form-urlencoded` read back : `+` is a space, `%xx` a byte.
fn form_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'+' => {
                out.push(b' ');
                at += 1;
            }
            b'%' => match text.get(at + 1..at + 3).and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                Some(byte) => {
                    out.push(byte);
                    at += 3;
                }
                None => {
                    out.push(b'%');
                    at += 1;
                }
            },
            byte => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What a certificate says that the checks need : who issued it, whom it is for, and the names it holds.
struct Parsed<'a> {
    issuer: &'a [u8],
    subject: &'a [u8],
    /// The names of the certificate as Node.js writes them (`subjectaltname`) : `DNS:localhost`,
    /// `IP Address:127.0.0.1`.
    alt_names: Vec<String>,
    /// The common names of its subject.
    common_names: Vec<String>,
}

/// One element of DER : its tag, its value, and what follows it.
fn element(bytes: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, rest) = bytes.split_first()?;
    let (&first, rest) = rest.split_first()?;
    let (length, rest) = if first & 0x80 == 0 {
        (usize::from(first), rest)
    } else {
        let count = usize::from(first & 0x7f);
        if count == 0 || count > 4 || rest.len() < count {
            return None;
        }
        let length = rest[..count].iter().fold(0_usize, |length, byte| (length << 8) | usize::from(*byte));
        (length, &rest[count..])
    };
    if rest.len() < length {
        return None;
    }
    Some((tag, &rest[..length], &rest[length..]))
}

/// The elements of a sequence or a set.
fn elements(mut bytes: &[u8]) -> Vec<(u8, &[u8])> {
    let mut found = Vec::new();
    while let Some((tag, value, rest)) = element(bytes) {
        found.push((tag, value));
        bytes = rest;
    }
    found
}

const OID_COMMON_NAME: &[u8] = &[0x55, 0x04, 0x03];
const OID_SUBJECT_ALT_NAME: &[u8] = &[0x55, 0x1d, 0x11];

fn parse(der: &[u8]) -> Option<Parsed<'_>> {
    let (0x30, certificate, _) = element(der)? else { return None };
    let (0x30, tbs, _) = element(certificate)? else { return None };
    let mut parts = elements(tbs).into_iter().peekable();
    if parts.peek().is_some_and(|(tag, _)| *tag == 0xa0) {
        parts.next();
    }
    let _serial = parts.next()?;
    let _algorithm = parts.next()?;
    let (_, issuer) = parts.next()?;
    let _validity = parts.next()?;
    let (_, subject) = parts.next()?;
    let mut alt_names = Vec::new();
    for (tag, value) in parts {
        if tag != 0xa3 {
            continue;
        }
        let Some((0x30, extensions, _)) = element(value) else { continue };
        for (_, extension) in elements(extensions) {
            let fields = elements(extension);
            let Some((0x06, oid)) = fields.first().copied() else { continue };
            if oid != OID_SUBJECT_ALT_NAME {
                continue;
            }
            let Some((0x04, names)) = fields.last().copied() else { continue };
            let Some((0x30, names, _)) = element(names) else { continue };
            alt_names = elements(names).into_iter().filter_map(|(tag, name)| alt_name(tag, name)).collect();
        }
    }
    let mut common_names = Vec::new();
    for (_, set) in elements(subject) {
        for (_, attribute) in elements(set) {
            let fields = elements(attribute);
            if let [(0x06, oid), (_, value)] = fields.as_slice()
                && *oid == OID_COMMON_NAME
            {
                common_names.push(String::from_utf8_lossy(value).into_owned());
            }
        }
    }
    Some(Parsed { issuer, subject, alt_names, common_names })
}

/// A name of `subjectAltName` as Node.js writes it.
fn alt_name(tag: u8, value: &[u8]) -> Option<String> {
    let text = || String::from_utf8_lossy(value).into_owned();
    Some(match tag {
        0x82 => format!("DNS:{}", text()),
        0x81 => format!("email:{}", text()),
        0x86 => format!("URI:{}", text()),
        0x87 => match value.len() {
            4 => format!("IP Address:{}.{}.{}.{}", value[0], value[1], value[2], value[3]),
            16 => {
                let groups: Vec<String> = value
                    .chunks(2)
                    .map(|pair| format!("{:X}", (u16::from(pair[0]) << 8) | u16::from(pair[1])))
                    .collect();
                format!("IP Address:{}", groups.join(":"))
            }
            _ => "IP Address:<invalid>".to_owned(),
        },
        _ => return None,
    })
}

/// `tls.checkServerIdentity` : whether the certificate names the host, and why not.
fn identity(host: &str, der: &[u8]) -> Result<(), String> {
    let Some(parsed) = parse(der) else { return Err("Cert does not contain a DNS name".to_owned()) };
    let mut dns_names = Vec::new();
    let mut ips = Vec::new();
    for name in &parsed.alt_names {
        if let Some(dns) = name.strip_prefix("DNS:") {
            dns_names.push(dns.to_owned());
        } else if let Some(ip) = name.strip_prefix("IP Address:") {
            ips.push(ip.parse::<IpAddr>().map_or_else(|_| ip.to_owned(), |ip| ip.to_string()));
        }
    }
    let host = host.strip_suffix('.').unwrap_or(host);
    if let Ok(address) = host.parse::<IpAddr>() {
        if ips.contains(&address.to_string()) {
            return Ok(());
        }
        return Err(format!("IP: {host} is not in the cert's list: {}", ips.join(", ")));
    }
    if dns_names.is_empty() && parsed.common_names.is_empty() {
        return Err("Cert does not contain a DNS name".to_owned());
    }
    let host_parts = split_host(host);
    if !dns_names.is_empty() {
        if dns_names.iter().any(|pattern| matches_host(&host_parts, pattern)) {
            return Ok(());
        }
        return Err(format!("Host: {host}. is not in the cert's altnames: {}", parsed.alt_names.join(", ")));
    }
    if parsed.common_names.iter().any(|pattern| matches_host(&host_parts, pattern)) {
        return Ok(());
    }
    Err(format!("Host: {host}. is not cert's CN: {}", parsed.common_names.join(",")))
}

fn split_host(host: &str) -> Vec<String> {
    host.strip_suffix('.').unwrap_or(host).to_lowercase().split('.').map(str::to_owned).collect()
}

/// `check` of `tls.checkServerIdentity`, with wildcards.
fn matches_host(host_parts: &[String], pattern: &str) -> bool {
    if pattern.is_empty() {
        return false;
    }
    let pattern_parts = split_host(pattern);
    if host_parts.len() != pattern_parts.len() || pattern_parts.iter().any(String::is_empty) {
        return false;
    }
    if pattern_parts.iter().any(|part| part.chars().any(|letter| !('\u{21}'..='\u{7f}').contains(&letter))) {
        return false;
    }
    for at in (1..host_parts.len()).rev() {
        if host_parts[at] != pattern_parts[at] {
            return false;
        }
    }
    let (host_first, pattern_first) = (&host_parts[0], &pattern_parts[0]);
    let pieces: Vec<&str> = pattern_first.splitn(3, '*').collect();
    if pieces.len() == 1 || pattern_first.contains("xn--") {
        return host_first == pattern_first;
    }
    if pieces.len() > 2 || pattern_parts.len() <= 2 {
        return false;
    }
    let (prefix, suffix) = (pieces[0], pieces[1]);
    prefix.len() + suffix.len() <= host_first.len() && host_first.starts_with(prefix) && host_first.ends_with(suffix)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(options: &str) -> Mode {
        Tls::parse(options).mode
    }

    fn on(verify_chain: bool, verify_name: bool) -> Mode {
        Mode::On(Secured { verify_chain, verify_name, direct: false, text: None })
    }

    #[test]
    fn a_connection_string_asks_for_tls_as_pg_reads_it() {
        assert_eq!(mode(""), Mode::Off);
        assert_eq!(mode("ssl=true"), on(true, true));
        assert_eq!(mode("ssl=1"), on(true, true));
        assert_eq!(mode("ssl=0"), Mode::Off);
        assert_eq!(mode("ssl="), Mode::Off);
        assert_eq!(mode("ssl=no-verify"), on(false, true));
        assert_eq!(
            mode("ssl=false"),
            Mode::On(Secured { verify_chain: true, verify_name: true, direct: false, text: Some("false".to_owned()) })
        );
        // Every mode but `disable` and `no-verify` checks everything.
        for checked in ["require", "prefer", "verify-ca", "verify-full", "bogus"] {
            assert_eq!(mode(&format!("sslmode={checked}")), on(true, true), "{checked}");
        }
        assert_eq!(mode("sslmode=disable"), Mode::Off);
        assert_eq!(mode("ssl=true&sslmode=disable"), Mode::Off);
        assert_eq!(mode("ssl=0&sslrootcert=%2Fx"), on(true, true));
        assert_eq!(mode("sslmode=no-verify"), on(false, true));
        // libpq.
        assert_eq!(mode("sslmode=require&uselibpqcompat=true"), on(false, true));
        assert_eq!(mode("sslmode=require&uselibpqcompat=true&sslrootcert=%2Fx"), on(true, false));
        assert_eq!(mode("sslmode=verify-ca&uselibpqcompat=true&sslrootcert=%2Fx"), on(true, false));
        assert!(matches!(mode("sslmode=verify-ca&uselibpqcompat=true"), Mode::Fails(_)));
        assert_eq!(mode("sslmode=verify-full&uselibpqcompat=true"), on(true, true));
        // The way of the handshake.
        assert!(matches!(mode("sslnegotiation=bogus&ssl=true"), Mode::Fails(_)));
        assert!(matches!(mode("sslnegotiation=direct&ssl=0"), Mode::Fails(_)));
        assert_eq!(
            mode("sslnegotiation=direct"),
            Mode::On(Secured { verify_chain: true, verify_name: true, direct: true, text: None })
        );
    }

    use crate::engine::test_servers::{CERTIFICATE, KEY};

    /// The certificate of an authority which signed nothing here.
    const OTHER_CERTIFICATE: &str = "-----BEGIN CERTIFICATE-----\n\
         MIIBjzCCATWgAwIBAgIUORaD1hTIA3GpPLIZKMl5LJb8XH4wCgYIKoZIzj0EAwIw\n\
         HDEaMBgGA1UEAwwRYW5vdGhlciBhdXRob3JpdHkwIBcNMjYxMDEyMjM0MTAwWhgP\n\
         MjEyNjA5MTgyMzQxMDBaMBwxGjAYBgNVBAMMEWFub3RoZXIgYXV0aG9yaXR5MFkw\n\
         EwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEA4iGAbPMsXYukZBDG/LPiySfgMQssUMw\n\
         leW67pD/aFv/5bR7Km1O64bLxeMrC1GQ7ADrNJyclKH7RPT84bBzOaNTMFEwHQYD\n\
         VR0OBBYEFDpuAyvvMi4tuQQLpSUp24+uLy7GMB8GA1UdIwQYMBaAFDpuAyvvMi4t\n\
         uQQLpSUp24+uLy7GMA8GA1UdEwEB/wQFMAMBAf8wCgYIKoZIzj0EAwIDSAAwRQIh\n\
         APmlMC4oGR+fnZB44MRPvLCQuvKCEVHieCo0jxvmebJvAiBlF/Jre9dlbJOf1KP3\n\
         dX5t0dxSAsiSLt1Itj/zE2vYqQ==\n\
         -----END CERTIFICATE-----";

    /// A server which takes TLS as PostgreSQL does (it answers `S` to `SSLRequest`), with [`CERTIFICATE`] : where
    /// it listens. Each connection is held until its client goes.
    async fn tls_server() -> SocketAddr {
        let certs: Vec<CertificateDer<'static>> =
            CertificateDer::pem_slice_iter(CERTIFICATE.as_bytes()).filter_map(Result::ok).collect();
        let key = PrivateKeyDer::from_pem_slice(KEY.as_bytes()).expect("a key");
        let config = rustls::ServerConfig::builder_with_provider(Arc::clone(&PROVIDER))
            .with_safe_default_protocol_versions()
            .expect("versions")
            .with_no_client_auth()
            .with_single_cert(certs, key)
            .expect("a certificate with its key");
        let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a free port");
        let address = listener.local_addr().expect("an address");
        tokio::spawn(async move {
            while let Ok((mut tcp, _)) = listener.accept().await {
                let acceptor = acceptor.clone();
                tokio::spawn(async move {
                    let mut asked = [0_u8; 8];
                    if tcp.read_exact(&mut asked).await.is_err() || asked != SSL_REQUEST {
                        return;
                    }
                    let _ = tcp.write_all(b"S").await;
                    if let Ok(mut stream) = acceptor.accept(tcp).await {
                        let mut rest = Vec::new();
                        let _ = stream.read_to_end(&mut rest).await;
                    }
                });
            }
        });
        address
    }

    /// The file of an authority, in a folder of its own.
    fn authority_file(pem: &str) -> (tempfile::TempDir, String) {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("root.crt");
        std::fs::write(&path, pem).expect("written");
        let path = path.display().to_string();
        (folder, path)
    }

    /// What a connection to `host` gives : nothing when it is made, else the message of what Node.js throws.
    async fn secured(tls: &Tls, server: SocketAddr, host: &str) -> Result<(), String> {
        let prepared = tls.prepare().map_err(|exception| exception.message.clone())?.expect("over TLS");
        let tcp = TcpStream::connect(server).await.expect("the server takes the connection");
        match prepared.secure(tcp, host).await {
            Ok(_) => Ok(()),
            Err(Refused::Exception(exception)) => Err(exception.message.clone()),
            Err(Refused::Io(problem)) => Err(format!("io : {problem}")),
        }
    }

    #[tokio::test]
    async fn what_the_connections_of_a_connection_string_share_is_built_once() {
        let (_folder, path) = authority_file(CERTIFICATE);
        let tls = Tls::parse(&format!("sslmode=verify-full&sslrootcert={path}"));
        let built = |tls: &Tls| tls.prepare().expect("prepared").expect("over TLS").built;
        // The first connection builds what the others take as it is, and so does a copy of the connection string
        // (the target of a pool is one).
        let first = built(&tls);
        assert!(Arc::ptr_eq(&first, &built(&tls)));
        let copy = tls.clone();
        assert!(Arc::ptr_eq(&first, &built(&copy)));
        assert_eq!(first.checks.trusted.len(), 1);
        // Another connection string builds its own, whatever it asks for.
        let other = Tls::parse(&format!("sslmode=verify-full&sslrootcert={path}"));
        assert_eq!(other, tls);
        assert!(!Arc::ptr_eq(&first, &built(&other)));
        // A file which holds something else : built anew, once.
        std::fs::write(&path, format!("{CERTIFICATE}\n{CERTIFICATE}\n")).expect("written");
        let anew = built(&tls);
        assert!(!Arc::ptr_eq(&first, &anew));
        assert_eq!(anew.checks.trusted.len(), 2);
        assert!(Arc::ptr_eq(&anew, &built(&tls)));
        // A file which holds no certificate, and one which is gone, are said for every connection which finds them
        // so : nothing of it is kept.
        std::fs::write(&path, "-----BEGIN CERTIFICATE-----\nno certificate\n-----END CERTIFICATE-----\n")
            .expect("written");
        for _ in 0..2 {
            let refused = tls.prepare().err().expect("refused");
            assert_eq!(refused.message, "error:0480006C:PEM routines::no start line");
        }
        std::fs::remove_file(&path).expect("removed");
        for _ in 0..2 {
            let refused = tls.prepare().err().expect("refused");
            assert!(refused.message.starts_with("ENOENT: no such file or directory"), "{}", refused.message);
        }
        // The file is back : the connections are made with it again.
        std::fs::write(&path, CERTIFICATE).expect("written");
        assert_eq!(built(&tls).checks.trusted.len(), 1);
        // Without TLS nothing is built at all.
        assert!(Tls::parse("sslmode=disable").prepare().expect("prepared").is_none());
    }

    #[tokio::test]
    async fn every_connection_checks_the_certificate_for_the_host_it_is_made_to() {
        let server = tls_server().await;
        let (_folder, path) = authority_file(CERTIFICATE);
        let tls = Tls::parse(&format!("sslmode=verify-full&sslrootcert={path}"));
        // The name of the certificate ; and an address, which Node.js checks as `localhost`.
        assert_eq!(secured(&tls, server, "localhost").await, Ok(()));
        assert_eq!(secured(&tls, server, "127.0.0.1").await, Ok(()));
        // Another name : what Node.js says of it, for this connection.
        let other = "Hostname/IP does not match certificate's altnames: Host: db.example.com. is not in the cert's altnames: DNS:localhost";
        assert_eq!(secured(&tls, server, "db.example.com").await, Err(other.to_owned()));
        // Many at the same time, made with what was built once, each to a host of its own : each is told what is
        // true of its own host, never what another one found.
        let made: Vec<_> = (0..40)
            .map(|at| {
                let tls = tls.clone();
                tokio::spawn(async move {
                    let host = if at % 2 == 0 { "localhost".to_owned() } else { format!("db{at}.example.com") };
                    (host.clone(), secured(&tls, server, &host).await)
                })
            })
            .collect();
        for made in made {
            let (host, outcome) = made.await.expect("a connection");
            match host.as_str() {
                "localhost" => assert_eq!(outcome, Ok(()), "{host}"),
                _ => assert_eq!(
                    outcome,
                    Err(format!(
                        "Hostname/IP does not match certificate's altnames: Host: {host}. is not in the cert's altnames: DNS:localhost"
                    )),
                ),
            }
        }
        // An authority which did not sign the certificate of the server : refused, in the words of Node.js. And
        // nothing is checked where the connection string says so.
        let (_other_folder, other_path) = authority_file(OTHER_CERTIFICATE);
        let stranger = Tls::parse(&format!("sslmode=verify-full&sslrootcert={other_path}"));
        let refused = secured(&stranger, server, "localhost").await.expect_err("refused");
        assert!(refused.contains("self-signed certificate") || refused.contains("unable to verify"), "{refused}");
        assert_eq!(secured(&Tls::parse("sslmode=no-verify"), server, "db.example.com").await, Ok(()));
    }

    #[test]
    fn a_name_is_checked_as_node_checks_it() {
        let host = |name: &str| split_host(name);
        assert!(matches_host(&host("db.example.com"), "*.example.com"));
        assert!(!matches_host(&host("a.db.example.com"), "*.example.com"));
        assert!(!matches_host(&host("example.com"), "*.com"));
        assert!(matches_host(&host("LOCALHOST."), "localhost"));
        assert!(matches_host(&host("db1.example.com"), "db*.example.com"));
        assert!(!matches_host(&host("x.example.com"), "db*.example.com"));
    }
}
