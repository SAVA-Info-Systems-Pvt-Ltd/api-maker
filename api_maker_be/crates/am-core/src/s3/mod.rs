//! S3, and the stores which speak its language (Cloudflare R2, Backblaze B2, Wasabi, DigitalOcean Spaces, MinIO…) :
//! where the files of Storage of a project from Supabase may be kept ([`crate::supabase::storage_backend`]), and the
//! language of the S3 protocol of that Storage (`/storage/v1/s3`, [`crate::supabase::s3`]), which checks the requests
//! and answers with [`sign`] and [`xml`].
//!
//! - **The requests** : HTTP/1.1 over TLS, signed with Signature Version 4 ([`sign`]), their answers of XML read by
//!   [`xml`]. What a bucket is asked is [`client::Bucket`]'s.
//! - **The driver** ([`Driver`]) is what the requests go through : the configuration of TLS (the authorities of
//!   Mozilla, copied) and the connections kept open between two requests. It is made the first time a file needs it
//!   ([`Holder`]), and lets go of what nothing used for [`IDLE`]. The log says both (`🔌 [S3]`).

pub mod client;
pub mod sign;
pub mod xml;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use hyper::body::Bytes;
use hyper_util::rt::TokioIo;

pub use client::{Bucket, Head, Listing, ObjectInfo, S3Error, UploadOptions};
/// What a transfer stopped by a person ends with.
pub const STOPPED: &str = "Stopped by a person of the panel.";

/// How long the driver stays once nothing used it.
pub const IDLE: Duration = Duration::from_secs(120);
/// How long a connection waits for its next request.
const KEEP_FOR: Duration = Duration::from_secs(50);
/// The most connections kept.
const MOST_KEPT: usize = 8;
/// How long a connection may take to be made.
const CONNECT_PATIENCE: Duration = Duration::from_secs(20);

/// What sends the requests of a connection.
type Sender = hyper::client::conn::http1::SendRequest<http_body_util::Full<Bytes>>;

/// A connection kept for the next request to its store.
struct Kept {
    origin: String,
    sender: Sender,
    since: Instant,
}

/// What the requests of S3 go through : TLS and the connections kept open.
pub struct Driver {
    tls: Arc<rustls::ClientConfig>,
    kept: parking_lot::Mutex<Vec<Kept>>,
}

impl std::fmt::Debug for Driver {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Driver").field("kept", &self.kept.lock().len()).finish_non_exhaustive()
    }
}

/// Whatever a connection is made of : a socket, or TLS over one.
trait Io: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send {}
impl<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send> Io for T {}

impl Driver {
    /// A driver : TLS checked against the authorities of Mozilla.
    ///
    /// # Errors
    ///
    /// TLS could not be set up.
    pub fn new() -> Result<Self, S3Error> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
        let tls = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|error| S3Error::local(format!("TLS could not be set up : {error}")))?
            .with_root_certificates(roots)
            .with_no_client_auth();
        Ok(Self { tls: Arc::new(tls), kept: parking_lot::Mutex::new(Vec::new()) })
    }

    /// How many connections wait for a request.
    #[must_use]
    pub fn kept(&self) -> usize {
        self.kept.lock().len()
    }

    /// A connection to a store : one which was kept, else a new one.
    async fn connection(&self, origin: &client::Origin) -> Result<Sender, S3Error> {
        let name = origin.name();
        loop {
            let found = {
                let mut kept = self.kept.lock();
                kept.retain(|kept| kept.since.elapsed() < KEEP_FOR && !kept.sender.is_closed());
                kept.iter().position(|kept| kept.origin == name).map(|at| kept.swap_remove(at))
            };
            match found {
                Some(mut kept) => {
                    if kept.sender.ready().await.is_ok() {
                        return Ok(kept.sender);
                    }
                }
                None => break,
            }
        }
        let tcp =
            tokio::time::timeout(CONNECT_PATIENCE, tokio::net::TcpStream::connect((origin.host.as_str(), origin.port)))
                .await
                .map_err(|_| S3Error::way(format!("{name} did not take a connection within 20 seconds.")))?
                .map_err(|error| S3Error::way(format!("{name} could not be reached : {error}")))?;
        let _ = tcp.set_nodelay(true);
        let io: Box<dyn Io> = if origin.secure {
            let server = rustls::pki_types::ServerName::try_from(origin.host.clone())
                .map_err(|error| S3Error::local(format!("{} is no name of a server : {error}", origin.host)))?;
            let secured = tokio_rustls::TlsConnector::from(Arc::clone(&self.tls))
                .connect(server, tcp)
                .await
                .map_err(|error| S3Error::way(format!("TLS with {name} failed : {error}")))?;
            Box::new(secured)
        } else {
            Box::new(tcp)
        };
        let (sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(io))
            .await
            .map_err(|error| S3Error::way(format!("{name} : {error}")))?;
        tokio::spawn(async move {
            let _ = connection.await;
        });
        Ok(sender)
    }

    /// Sends a request on a connection to its store : the answer, once its head arrived, and the connection, to be
    /// kept once the body was read whole ([`Self::keep`]).
    async fn send(
        &self,
        origin: &client::Origin,
        request: hyper::Request<http_body_util::Full<Bytes>>,
    ) -> Result<(hyper::Response<hyper::body::Incoming>, Sender), S3Error> {
        let mut sender = self.connection(origin).await?;
        let response = sender
            .send_request(request)
            .await
            .map_err(|error| S3Error::way(format!("The request to the store failed : {error}")))?;
        Ok((response, sender))
    }

    /// Keeps a connection whose answer was read whole for the next request to its store.
    fn keep(&self, origin: &client::Origin, sender: Sender) {
        if sender.is_closed() {
            return;
        }
        let mut kept = self.kept.lock();
        if kept.len() >= MOST_KEPT {
            kept.remove(0);
        }
        kept.push(Kept { origin: origin.name(), sender, since: Instant::now() });
    }
}

/// The driver of a server : made when it is needed, let go when nothing used it for a while.
#[derive(Debug, Default)]
pub struct Holder {
    slot: parking_lot::Mutex<Option<(Arc<Driver>, Instant)>>,
    loads: AtomicU64,
}

impl Holder {
    /// The driver : the one which is loaded, else a new one.
    ///
    /// # Errors
    ///
    /// TLS could not be set up.
    pub fn driver(&self) -> Result<Arc<Driver>, S3Error> {
        let mut slot = self.slot.lock();
        if let Some((driver, used)) = slot.as_mut() {
            *used = Instant::now();
            return Ok(Arc::clone(driver));
        }
        let driver = Arc::new(Driver::new()?);
        *slot = Some((Arc::clone(&driver), Instant::now()));
        self.loads.fetch_add(1, Ordering::Relaxed);
        tracing::info!("🔌 [S3] the driver of S3 is loaded");
        Ok(driver)
    }

    /// Lets the driver go when nobody holds it and it was not used for `idle` : whether it went.
    pub fn sweep(&self, idle: Duration) -> bool {
        let mut slot = self.slot.lock();
        let unused =
            slot.as_ref().is_some_and(|(driver, used)| Arc::strong_count(driver) == 1 && used.elapsed() >= idle);
        if unused {
            *slot = None;
            tracing::info!("🔌 [S3] the driver of S3 is unloaded : nothing used it for {} seconds", idle.as_secs());
        }
        unused
    }

    /// Whether the driver is loaded.
    #[must_use]
    pub fn is_loaded(&self) -> bool {
        self.slot.lock().is_some()
    }

    /// How many times the driver was loaded since the server started.
    #[must_use]
    pub fn loads(&self) -> u64 {
        self.loads.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
pub mod fake;
#[cfg(test)]
mod store_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_driver_is_made_when_it_is_needed_and_goes_when_nothing_uses_it() {
        let holder = Holder::default();
        assert!(!holder.is_loaded());
        let driver = holder.driver().expect("a driver");
        assert!(holder.is_loaded());
        assert_eq!(holder.loads(), 1);
        // Held by a backup : it stays, however long it was not asked for.
        assert!(!holder.sweep(Duration::ZERO));
        let again = holder.driver().expect("the same driver");
        assert!(Arc::ptr_eq(&driver, &again));
        drop((driver, again));
        assert!(!holder.sweep(Duration::from_secs(3600)), "used a moment ago");
        assert!(holder.sweep(Duration::ZERO));
        assert!(!holder.is_loaded());
        let _ = holder.driver().expect("made again");
        assert_eq!(holder.loads(), 2);
    }
}
