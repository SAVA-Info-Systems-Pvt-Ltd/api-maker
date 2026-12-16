//! Connections as Node.js makes them (`net.connect`) : the addresses of a name in the order the system gives them,
//! tried one after the other, and what went wrong said in the words of Node.js (`connect ECONNREFUSED
//! 127.0.0.1:6379`, `getaddrinfo ENOTFOUND nowhere`), as the pages of the admin panel show it.

use std::io::ErrorKind;
use std::net::SocketAddr;
use std::time::Duration;

use tokio::net::TcpStream;

/// Why no connection was made, as Node.js says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failed {
    /// The message of each address tried : one, or one per address of a name which has several.
    pub errors: Vec<String>,
}

impl Failed {
    /// The message of the error Node.js gives : the one of the only address, empty for an `AggregateError` (every
    /// address of a name failed).
    #[must_use]
    pub fn message(&self) -> String {
        match self.errors.as_slice() {
            [only] => only.clone(),
            _ => String::new(),
        }
    }

    /// The messages one after the other, as the driver of MongoDB writes an `AggregateError` (`a, b`).
    #[must_use]
    pub fn joined(&self) -> String {
        self.errors.join(", ")
    }
}

/// The code Node.js names a failed connection with.
fn code_of(error: &std::io::Error) -> &'static str {
    match error.kind() {
        ErrorKind::ConnectionRefused => "ECONNREFUSED",
        ErrorKind::TimedOut => "ETIMEDOUT",
        ErrorKind::HostUnreachable => "EHOSTUNREACH",
        ErrorKind::NetworkUnreachable => "ENETUNREACH",
        ErrorKind::ConnectionReset => "ECONNRESET",
        ErrorKind::AddrNotAvailable => "EADDRNOTAVAIL",
        ErrorKind::PermissionDenied => "EACCES",
        _ => "ECONNREFUSED",
    }
}

/// Connects to a host : each of its addresses in turn, `patience` for each (`connect ETIMEDOUT` when it is
/// over).
///
/// # Errors
///
/// What Node.js says when no address answers.
pub async fn connect(host: &str, port: u16, patience: Duration) -> Result<TcpStream, Failed> {
    let not_found = || Failed { errors: vec![format!("getaddrinfo ENOTFOUND {host}")] };
    let mut addresses: Vec<SocketAddr> = match tokio::net::lookup_host((host, port)).await {
        Ok(found) => found.collect(),
        Err(_) => return Err(not_found()),
    };
    let mut seen = std::collections::HashSet::new();
    addresses.retain(|address| seen.insert(*address));
    if addresses.is_empty() {
        return Err(not_found());
    }
    let mut errors = Vec::with_capacity(addresses.len());
    for address in addresses {
        let code = match tokio::time::timeout(patience, TcpStream::connect(address)).await {
            Ok(Ok(stream)) => return Ok(stream),
            Ok(Err(error)) => code_of(&error),
            Err(_) => "ETIMEDOUT",
        };
        errors.push(format!("connect {code} {}:{port}", address.ip()));
    }
    Err(Failed { errors })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_closed_port_is_refused_as_node_says_it() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").ok();
        let port =
            listener.as_ref().and_then(|listener| listener.local_addr().ok()).map_or(0, |address| address.port());
        drop(listener);
        let failed = connect("127.0.0.1", port, Duration::from_secs(5)).await.err();
        let expected = format!("connect ECONNREFUSED 127.0.0.1:{port}");
        assert_eq!(failed.as_ref().map(Failed::message), Some(expected.clone()));
        assert_eq!(failed.as_ref().map(Failed::joined), Some(expected));
        let several = Failed { errors: vec!["a".to_owned(), "b".to_owned()] };
        assert_eq!(several.message(), "");
        assert_eq!(several.joined(), "a, b");
    }

    #[tokio::test]
    async fn an_unknown_name_is_not_found() {
        let failed = connect("nowhere.invalid", 6379, Duration::from_secs(5)).await.err();
        assert_eq!(failed.map(|failed| failed.message()), Some("getaddrinfo ENOTFOUND nowhere.invalid".to_owned()));
    }
}
