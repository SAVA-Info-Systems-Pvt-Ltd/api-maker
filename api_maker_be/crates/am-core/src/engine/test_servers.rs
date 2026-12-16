//! Servers which speak just enough of the protocol of a kind of database for its driver to go through its first
//! exchange, for the tests : MySQL refuses the client in its greeting, PostgreSQL and MongoDB make the handshake of
//! TLS of the version a test asks for, read what the client sends over it, and close the connection.
//!
//! A driver compiled wrong dies in such an exchange : rustls built by cranelift took the process down with SIGSEGV
//! at the end of every handshake of TLS 1.2 (see the workspace `Cargo.toml`).

use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rustls::pki_types::pem::PemObject as _;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

/// A certificate which signed itself, of the name `localhost`, good until 2126, with its key : made for these
/// tests alone (`openssl req -x509 -newkey ec ... -subj /CN=localhost -addext subjectAltName=DNS:localhost`).
pub(crate) const CERTIFICATE: &str = "-----BEGIN CERTIFICATE-----\n\
     MIIBkjCCATigAwIBAgIUB2CdOEipLnhAedYq1KFOuIfVmZIwCgYIKoZIzj0EAwIw\n\
     FDESMBAGA1UEAwwJbG9jYWxob3N0MCAXDTI2MTAxMjIzNDAyOFoYDzIxMjYwOTE4\n\
     MjM0MDI4WjAUMRIwEAYDVQQDDAlsb2NhbGhvc3QwWTATBgcqhkjOPQIBBggqhkjO\n\
     PQMBBwNCAATdEj344MnjsVllSrjs6M+fAhstHhtv/PgbblrhGlHyzrCFyL87yZpc\n\
     irL7F5/gKrgK5D74NCiCKnhYcptF5wkUo2YwZDAdBgNVHQ4EFgQU6u8ilAU/R+Dp\n\
     borIjdhsZZEzCdAwHwYDVR0jBBgwFoAU6u8ilAU/R+DpborIjdhsZZEzCdAwFAYD\n\
     VR0RBA0wC4IJbG9jYWxob3N0MAwGA1UdEwEB/wQCMAAwCgYIKoZIzj0EAwIDSAAw\n\
     RQIhAN4GX9W/vq/8SzD4BU6/hT4da4YbMJBS0sj+ZANrRBP4AiAobpBf7Mxd+J+l\n\
     Elx7nkSsDcTBFxijhsr/yovtg2H/gg==\n\
     -----END CERTIFICATE-----";
/// The key of [`CERTIFICATE`].
pub(crate) const KEY: &str = "-----BEGIN PRIVATE KEY-----\n\
     MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgFYdCR2cswqkGnGU6\n\
     PPEo5HZInlMlta6sCSA7p2+qZPOhRANCAATdEj344MnjsVllSrjs6M+fAhstHhtv\n\
     /PgbblrhGlHyzrCFyL87yZpcirL7F5/gKrgK5D74NCiCKnhYcptF5wkU\n\
     -----END PRIVATE KEY-----";

/// The version of TLS a server takes, and no other.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Version {
    Tls12,
    Tls13,
}

/// How many clients of a server came through the handshake of TLS and sent something over it : a client sends
/// nothing before it read the last message of the handshake, so each one went through all of it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Spoke(Arc<AtomicUsize>);

impl Spoke {
    /// The count so far.
    pub(crate) fn count(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }

    fn one(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// The TLS of the servers : [`CERTIFICATE`], one version, and a session id for every client (what real servers
/// give, and what a client of TLS 1.2 then keeps).
fn tls_config(version: Version) -> Arc<rustls::ServerConfig> {
    let certs: Vec<CertificateDer<'static>> =
        CertificateDer::pem_slice_iter(CERTIFICATE.as_bytes()).filter_map(Result::ok).collect();
    let key = PrivateKeyDer::from_pem_slice(KEY.as_bytes()).expect("a key");
    let versions: &[&rustls::SupportedProtocolVersion] = match version {
        Version::Tls12 => &[&rustls::version::TLS12],
        Version::Tls13 => &[&rustls::version::TLS13],
    };
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_protocol_versions(versions)
        .expect("versions")
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .expect("a certificate with its key");
    Arc::new(config)
}

/// Listens on a free port of `127.0.0.1` and hands each connection to `serve` : where it listens.
async fn listen<F, Fut>(serve: F) -> SocketAddr
where
    F: Fn(TcpStream) -> Fut + Send + 'static,
    Fut: Future<Output = io::Result<()>> + Send + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a free port");
    let address = listener.local_addr().expect("an address");
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            tokio::spawn(serve(tcp));
        }
    });
    address
}

/// The handshake of TLS on `tcp`, then the first bytes the client sends over it.
async fn over_tls(tcp: TcpStream, config: Arc<rustls::ServerConfig>, spoke: Spoke) -> io::Result<()> {
    let mut stream = tokio_rustls::TlsAcceptor::from(config).accept(tcp).await?;
    let mut first = [0_u8; 1];
    if stream.read(&mut first).await? > 0 {
        spoke.one();
    }
    Ok(())
}

/// A MySQL (or MariaDB) server with no room for one more client : its greeting is the error 1040.
pub(crate) async fn mysql() -> SocketAddr {
    listen(|mut tcp| async move {
        let mut payload = vec![0xff, 0x10, 0x04];
        // Before the handshake a server sends no state of SQL (`#08004`) with an error.
        payload.extend_from_slice(b"Too many connections");
        let length = u32::try_from(payload.len()).expect("a short packet").to_le_bytes();
        let mut packet = vec![length[0], length[1], length[2], 0];
        packet.extend_from_slice(&payload);
        tcp.write_all(&packet).await?;
        // The client reads the error before the connection closes.
        let mut rest = Vec::new();
        let _ = tcp.read_to_end(&mut rest).await;
        Ok(())
    })
    .await
}

/// A PostgreSQL server which takes TLS (it answers `S` to `SSLRequest`) of `version`.
pub(crate) async fn postgresql(version: Version) -> (SocketAddr, Spoke) {
    let (config, spoke) = (tls_config(version), Spoke::default());
    let counted = spoke.clone();
    let address = listen(move |mut tcp| {
        let (config, spoke) = (Arc::clone(&config), counted.clone());
        async move {
            let mut asked = [0_u8; 8];
            tcp.read_exact(&mut asked).await?;
            if asked != [0, 0, 0, 8, 0x04, 0xd2, 0x16, 0x2f] {
                return Ok(());
            }
            tcp.write_all(b"S").await?;
            over_tls(tcp, config, spoke).await
        }
    })
    .await;
    (address, spoke)
}

/// A MongoDB server of TLS `version` (`tls=true`).
pub(crate) async fn mongodb(version: Version) -> (SocketAddr, Spoke) {
    let (config, spoke) = (tls_config(version), Spoke::default());
    let counted = spoke.clone();
    let address = listen(move |tcp| over_tls(tcp, Arc::clone(&config), counted.clone())).await;
    (address, spoke)
}

#[cfg(test)]
mod tests {
    /// Every profile whose code generator is cranelift builds rustls with LLVM (the reason is in the workspace
    /// `Cargo.toml`). The tests of the drivers prove it only in a build of cranelift ; this one in every build. A
    /// profile which inherits another one has its packages too.
    #[test]
    fn every_profile_which_uses_cranelift_builds_rustls_with_llvm() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.toml");
        let manifest = std::fs::read_to_string(path).expect("the Cargo.toml of the workspace");
        // The sections, each with its lines.
        let mut sections: Vec<(String, Vec<String>)> = Vec::new();
        for line in manifest.lines() {
            let line = line.split('#').next().unwrap_or_default().trim();
            if line.starts_with('[') {
                sections.push((line.trim_matches(['[', ']']).to_owned(), Vec::new()));
            } else if let Some((_, lines)) = sections.last_mut()
                && !line.is_empty()
            {
                lines.push(line.replace(' ', ""));
            }
        }
        let says = |section: &str, line: &str| {
            sections.iter().any(|(name, lines)| name == section && lines.iter().any(|l| l == line))
        };
        let cranelift: Vec<&str> = sections
            .iter()
            .filter(|(name, lines)| {
                name.starts_with("profile.")
                    && !name.contains(".package.")
                    && lines.iter().any(|l| l == "codegen-backend=\"cranelift\"")
            })
            .map(|(name, _)| name.as_str())
            .collect();
        assert!(cranelift.contains(&"profile.dev"), "the profile dev uses cranelift : {cranelift:?}");
        for profile in cranelift {
            assert!(
                says(&format!("{profile}.package.rustls"), "codegen-backend=\"llvm\""),
                "{profile} builds rustls with LLVM"
            );
        }
    }
}
