//! The listening sockets kept across a restart.
//!
//! API Maker restarts with `exec`, in the same process (a restart asked from the admin panel, a deployment in place).
//! Before the `exec`, the listening sockets are given to the next program instead of being closed : their
//! `FD_CLOEXEC` is cleared and `AM_LISTEN_FDS=38246:3,443:7` names them. The next program looks a port up there before
//! it binds it, and checks the socket first (a TCP socket bound to that port, listening). New connections wait in
//! the queue of the kernel meanwhile : none is refused, and clients resume their TLS sessions after.
//!
//! Unix only. A crash or a real stop still closes the sockets, unless systemd holds them : a service of systemd with
//! sockets of its own (socket activation, `LISTEN_FDS` and `LISTEN_PID`) gets them at every start, so while API Maker
//! starts again for any reason, new connections wait in the queue of the kernel and none is refused. Those are taken
//! by their port as well ([`take`]).

use std::collections::HashMap;
use std::net::TcpListener;

use parking_lot::Mutex;

/// The variable which names the sockets given to the next program.
pub const ENV: &str = "AM_LISTEN_FDS";

/// The sockets this process was given, by port, not taken yet.
static GIVEN: Mutex<Option<HashMap<u16, i32>>> = Mutex::new(None);

/// What the program before gave, read once. The variable stays in the environment : the programs this process starts
/// do not have the descriptors (they are closed on `exec` again once taken), and the next restart names its own.
fn given() -> parking_lot::MappedMutexGuard<'static, HashMap<u16, i32>> {
    parking_lot::MutexGuard::map(GIVEN.lock(), |given| {
        given.get_or_insert_with(|| {
            let mut all = std::env::var(ENV).map(|text| parse(&text)).unwrap_or_default();
            // What the program before gave wins : after its `exec` the descriptors of systemd may be others.
            for (port, fd) in
                of_systemd(std::env::var("LISTEN_PID").ok().as_deref(), std::env::var("LISTEN_FDS").ok().as_deref())
            {
                all.entry(port).or_insert(fd);
            }
            all
        })
    })
}

/// The sockets systemd gave this process (`LISTEN_FDS` of them from descriptor 3, for the process `LISTEN_PID`), by
/// the port each is bound to.
fn of_systemd(pid: Option<&str>, count: Option<&str>) -> Vec<(u16, i32)> {
    if pid.and_then(|pid| pid.trim().parse::<u32>().ok()) != Some(std::process::id()) {
        return Vec::new();
    }
    let count = count.and_then(|count| count.trim().parse::<i32>().ok()).unwrap_or(0).clamp(0, 64);
    (3..3 + count).filter_map(|fd| imp::port_of(fd).map(|port| (port, fd))).collect()
}

/// `38246:3,443:7` : the descriptor of each port.
#[must_use]
pub fn parse(text: &str) -> HashMap<u16, i32> {
    text.split(',')
        .filter_map(|pair| {
            let (port, fd) = pair.trim().split_once(':')?;
            Some((port.parse().ok()?, fd.parse().ok()?))
        })
        .filter(|(_, fd): &(u16, i32)| *fd > 2)
        .collect()
}

/// The listener the program before gave for a port, when it gave one and it is what it says.
#[must_use]
pub fn take(port: u16) -> Option<TcpListener> {
    let fd = given().remove(&port)?;
    match imp::adopt(fd, port) {
        Ok(listener) => Some(listener),
        Err(error) => {
            tracing::warn!(port, fd, %error, "a listening socket given by the program before is not used");
            None
        }
    }
}

/// Closes the sockets given for ports this process does not listen on any more.
pub fn close_the_rest() {
    let rest = std::mem::take(&mut *given());
    for (port, fd) in rest {
        if let Ok(listener) = imp::adopt(fd, port) {
            drop(listener);
        }
    }
}

/// Makes the listeners inheritable by the next program : the value of [`ENV`] which names them, for the environment of
/// the `exec` (never set in this process's own). A listener which can not be made inheritable is left out : its port
/// is bound anew.
#[must_use]
pub fn hand_over(listeners: &[(u16, &TcpListener)]) -> String {
    let mut named = Vec::with_capacity(listeners.len());
    for (port, listener) in listeners {
        match imp::inheritable(listener) {
            Ok(fd) => named.push(format!("{port}:{fd}")),
            Err(error) => tracing::warn!(port, %error, "a listening socket can not be kept across the restart"),
        }
    }
    named.join(",")
}

#[cfg(unix)]
mod imp {
    use std::io;
    use std::net::TcpListener;
    use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd};

    pub(super) fn inheritable(listener: &TcpListener) -> io::Result<i32> {
        socket2::SockRef::from(listener).set_cloexec(false)?;
        Ok(listener.as_raw_fd())
    }

    /// Takes the descriptor the program before named for `port`. It is only looked at until it proves to be a TCP
    /// socket listening on that port : anything else is left alone, never closed.
    #[allow(
        unsafe_code,
        reason = "a descriptor the program before named in AM_LISTEN_FDS is borrowed to be checked, then owned : the only unsafe steps of the hand-over"
    )]
    pub(super) fn adopt(fd: i32, port: u16) -> io::Result<TcpListener> {
        if !is_open(fd) {
            return Err(io::Error::new(io::ErrorKind::NotFound, "no such descriptor"));
        }
        {
            // SAFETY : the descriptor is open (checked just above) and stays so while it is looked at : nothing of
            // this process closes a descriptor it does not own.
            let borrowed = unsafe { std::os::fd::BorrowedFd::borrow_raw(fd) };
            let socket = socket2::SockRef::from(&borrowed);
            if socket.r#type()? != socket2::Type::STREAM {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a TCP socket"));
            }
            let bound = socket.local_addr()?.as_socket().map(|address| address.port());
            if bound != Some(port) {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("bound to {bound:?}, not to {port}")));
            }
            #[cfg(any(target_os = "linux", target_os = "android"))]
            if !socket.is_listener()? {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "not listening"));
            }
        }
        // SAFETY : the listener the program before gave this process for this port, taken once (removed from the list
        // as it is taken) : nothing else owns it.
        let socket = socket2::Socket::from(unsafe { OwnedFd::from_raw_fd(fd) });
        socket.set_cloexec(true)?;
        socket.set_nonblocking(true)?;
        Ok(TcpListener::from(socket))
    }

    /// The port a descriptor is a TCP socket of.
    #[allow(
        unsafe_code,
        reason = "a descriptor systemd named in LISTEN_FDS is borrowed to read its port, and left alone"
    )]
    pub(super) fn port_of(fd: i32) -> Option<u16> {
        if !is_open(fd) {
            return None;
        }
        // SAFETY : the descriptor is open (checked just above) and stays so while its address is read : nothing of this
        // process closes a descriptor it does not own.
        let borrowed = unsafe { std::os::fd::BorrowedFd::borrow_raw(fd) };
        let socket = socket2::SockRef::from(&borrowed);
        if socket.r#type().ok()? != socket2::Type::STREAM {
            return None;
        }
        socket.local_addr().ok()?.as_socket().map(|address| address.port())
    }

    /// Whether a descriptor is open in this process, without touching it.
    fn is_open(fd: i32) -> bool {
        let folder = if cfg!(target_os = "linux") { "/proc/self/fd" } else { "/dev/fd" };
        std::fs::symlink_metadata(format!("{folder}/{fd}")).is_ok()
    }
}

#[cfg(not(unix))]
mod imp {
    use std::io;
    use std::net::TcpListener;

    pub(super) fn inheritable(_listener: &TcpListener) -> io::Result<i32> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "listeners are kept across a restart on Unix only"))
    }

    pub(super) fn adopt(_fd: i32, _port: u16) -> io::Result<TcpListener> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "listeners are kept across a restart on Unix only"))
    }

    pub(super) fn port_of(_fd: i32) -> Option<u16> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_variable_names_a_descriptor_per_port() {
        let parsed = parse("38246:3, 443:7,bad,80:x,8080:1");
        assert_eq!(parsed.get(&38246), Some(&3));
        assert_eq!(parsed.get(&443), Some(&7));
        assert_eq!(parsed.len(), 2, "standard input, output and error are never listeners");
    }

    #[cfg(unix)]
    #[test]
    fn a_listener_is_taken_back_when_it_is_what_it_says() {
        use std::os::fd::{AsRawFd as _, IntoRawFd as _};
        let listener = TcpListener::bind("127.0.0.1:0").expect("bound");
        let port = listener.local_addr().expect("an address").port();
        // What the next program reads.
        let text = hand_over(&[(port, &listener)]);
        assert_eq!(text, format!("{port}:{}", listener.as_raw_fd()));
        assert_eq!(parse(&text).get(&port), Some(&listener.as_raw_fd()));
        // As the next program : the descriptor is adopted for its port only, and left alone otherwise.
        let fd = listener.into_raw_fd();
        assert!(imp::adopt(fd, port.wrapping_add(1)).is_err(), "another port");
        let adopted = imp::adopt(fd, port).expect("adopted");
        assert_eq!(adopted.local_addr().expect("an address").port(), port);
        // A client of the old listener waits in its queue, and is accepted by the new one.
        let client = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connected");
        adopted.set_nonblocking(false).expect("blocking");
        let (accepted, _) = adopted.accept().expect("accepted");
        assert_eq!(accepted.peer_addr().expect("a peer"), client.local_addr().expect("an address"));
        // Not a listener.
        let not = std::net::UdpSocket::bind("127.0.0.1:0").expect("bound");
        let udp_port = not.local_addr().expect("an address").port();
        assert!(imp::adopt(not.into_raw_fd(), udp_port).is_err());
        assert!(imp::adopt(987_654, 1).is_err(), "a descriptor which is not open");
    }

    #[cfg(unix)]
    #[test]
    fn the_sockets_of_systemd_are_found_by_their_port_for_this_process_only() {
        use std::os::fd::AsRawFd as _;
        let listener = TcpListener::bind("127.0.0.1:0").expect("bound");
        let port = listener.local_addr().expect("an address").port();
        let fd = listener.as_raw_fd();
        // systemd gives them from 3 on : here the count reaches the descriptor of the listener.
        let count = (fd - 2).to_string();
        let found = of_systemd(Some(&std::process::id().to_string()), Some(&count));
        assert!(found.contains(&(port, fd)), "{found:?}");
        assert!(of_systemd(Some("1"), Some(&count)).is_empty(), "the sockets of another process");
        assert!(of_systemd(None, Some(&count)).is_empty());
        assert!(of_systemd(Some(&std::process::id().to_string()), None).is_empty());
    }
}
