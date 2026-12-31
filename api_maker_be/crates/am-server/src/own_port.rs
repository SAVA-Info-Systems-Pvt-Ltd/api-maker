//! The port of API Maker is its own, also while API Maker is down for a moment.
//!
//! Linux gives an outgoing connection a port between 32768 and 60999, and 38246 is one of them. While API Maker starts
//! again (an update, a restart), any connection of the machine can get it : even one which only asks whether API Maker is
//! there, which is then connected to itself. The port is taken until a minute after its end, and API Maker could not
//! start : "Address already in use", and nobody listens there.
//!
//! - **Kept** ([`keep`]) : from its first start on the kernel gives this port to no outgoing connection, when API Maker may
//!   say so (root, as most installations run it).
//! - **Waited for** ([`Waiting`]) : a port which is taken and nobody listens on is taken by such a connection. It is
//!   waited for. A port somebody listens on is an error at once, as before.

use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

/// How long a connection of the machine is waited for : it is remembered for a minute after its end.
const MOST: Duration = Duration::from_secs(65);
/// How often the port is tried meanwhile.
const EVERY: Duration = Duration::from_millis(500);

/// The ports of outgoing connections : `32768	60999`.
#[cfg(target_os = "linux")]
const RANGE: &str = "/proc/sys/net/ipv4/ip_local_port_range";
/// The ports the kernel gives to nobody by itself : `8080,9148-9150`.
#[cfg(target_os = "linux")]
const RESERVED: &str = "/proc/sys/net/ipv4/ip_local_reserved_ports";

/// The list of reserved ports with this one, when it has to be on it and is not.
#[cfg_attr(not(target_os = "linux"), allow(dead_code, reason = "Linux has this list"))]
fn with_port(reserved: &str, range: &str, port: u16) -> Option<String> {
    let mut bounds = range.split_whitespace().map(str::parse::<u16>);
    let (Some(Ok(first)), Some(Ok(last))) = (bounds.next(), bounds.next()) else { return None };
    if !(first..=last).contains(&port) {
        return None;
    }
    let reserved = reserved.trim();
    let has_it = reserved.split(',').any(|part| {
        let (from, to) = part.split_once('-').unwrap_or((part, part));
        matches!((from.trim().parse::<u16>(), to.trim().parse::<u16>()), (Ok(from), Ok(to)) if (from..=to).contains(&port))
    });
    if has_it {
        return None;
    }
    Some(if reserved.is_empty() { port.to_string() } else { format!("{reserved},{port}") })
}

/// Keeps the port for API Maker, as long as this machine runs. Without the rights to say so nothing changes.
#[cfg(target_os = "linux")]
pub(crate) fn keep(port: u16) {
    let (Ok(reserved), Ok(range)) = (std::fs::read_to_string(RESERVED), std::fs::read_to_string(RANGE)) else { return };
    let Some(wanted) = with_port(&reserved, &range, port) else { return };
    match std::fs::write(RESERVED, &wanted) {
        Ok(()) => tracing::info!("the kernel keeps port {port} for API Maker (net.ipv4.ip_local_reserved_ports)"),
        Err(error) => tracing::debug!(%error, "the kernel can not be told to keep port {port} for API Maker"),
    }
}

/// Only Linux takes the ports of outgoing connections from a range this port is in.
#[cfg(not(target_os = "linux"))]
pub(crate) fn keep(_port: u16) {}

/// Whether nobody listens on a port of this machine.
fn nobody_listens(port: u16) -> bool {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    match TcpStream::connect_timeout(&address, Duration::from_millis(300)) {
        // This very question can be connected to itself.
        Ok(stream) => stream.local_addr().ok() == stream.peer_addr().ok(),
        Err(error) => error.kind() == std::io::ErrorKind::ConnectionRefused,
    }
}

/// The wait for a port which only a connection of the machine has.
#[derive(Debug)]
pub(crate) struct Waiting {
    port: u16,
    began: Instant,
    is_said: bool,
}

impl Waiting {
    pub(crate) fn new(port: u16) -> Self {
        Self { port, began: Instant::now(), is_said: false }
    }

    /// The port could not be opened. Whether it is worth another try, which is some moments later then.
    pub(crate) async fn again(&mut self, error: &std::io::Error) -> bool {
        if error.kind() != std::io::ErrorKind::AddrInUse || self.began.elapsed() > MOST || !nobody_listens(self.port) {
            return false;
        }
        if !self.is_said {
            self.is_said = true;
            tracing::warn!(
                "port {} is taken by an outgoing connection of this machine, and nobody listens there : waiting for its end, \
                 a minute at the most. `sysctl -w net.ipv4.ip_local_reserved_ports={}` keeps the port free",
                self.port,
                self.port
            );
        }
        tokio::time::sleep(EVERY).await;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_port_is_added_to_the_ports_the_kernel_keeps() {
        let range = "32768\t60999\n";
        assert_eq!(with_port("\n", range, 38246).as_deref(), Some("38246"));
        assert_eq!(with_port("8080,9148-9150\n", range, 38246).as_deref(), Some("8080,9148-9150,38246"));
        for has_it in ["38246", "80,38246\n", "38000-39000", "1,38246-38246,9"] {
            assert_eq!(with_port(has_it, range, 38246), None, "{has_it}");
        }
        // Not one of the ports of outgoing connections, or what the kernel says is not known.
        assert_eq!(with_port("", range, 4626), None);
        assert_eq!(with_port("", "49152 65535", 38246), None);
        assert_eq!(with_port("", "", 38246), None);
    }

    /// A connection of the machine to one of its other ports, and the port it got for itself.
    fn outgoing() -> (TcpStream, std::net::TcpListener, u16) {
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bound");
        let stream = TcpStream::connect(listener.local_addr().expect("an address")).expect("connected");
        let port = stream.local_addr().expect("an address").port();
        (stream, listener, port)
    }

    fn taken() -> std::io::Error {
        std::io::Error::from(std::io::ErrorKind::AddrInUse)
    }

    #[tokio::test]
    async fn a_port_is_waited_for_when_nobody_listens_there() {
        let (_stream, listener, port) = outgoing();
        let mut waiting = Waiting::new(port);
        assert!(waiting.again(&taken()).await && waiting.again(&taken()).await);
        // Not for ever.
        waiting.began = Instant::now().checked_sub(MOST + EVERY).expect("a time");
        assert!(!waiting.again(&taken()).await);
        // Somebody listens there : that is an error at once, as is anything but a port which is taken.
        let heard = listener.local_addr().expect("an address").port();
        assert!(!Waiting::new(heard).again(&taken()).await);
        assert!(!Waiting::new(port).again(&std::io::Error::from(std::io::ErrorKind::PermissionDenied)).await);
    }

    /// As it happened on a server : the connection which asked API Maker whether it is there was connected to itself.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn a_connection_to_itself_is_nobody_who_listens() {
        use socket2::{Domain, Protocol, Socket, Type};
        let socket = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP)).expect("a socket");
        socket.bind(&SocketAddr::from((Ipv4Addr::LOCALHOST, 0)).into()).expect("a free port");
        let own = socket.local_addr().expect("an address");
        socket.connect(&own).expect("It connects to itself.");
        let port = own.as_socket().expect("an address").port();
        // Its end is a reset : the port is free at once, and not a minute later.
        socket.set_linger(Some(Duration::ZERO)).expect("set");
        let mut waiting = Waiting::new(port);
        let error = crate::server::listen_everywhere(port).expect_err("It is taken.");
        assert!(waiting.again(&error).await);
        drop(socket);
        crate::server::listen_everywhere(port).expect("It is free again.");
    }
}
