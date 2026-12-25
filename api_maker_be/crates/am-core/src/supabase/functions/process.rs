//! A function which runs : a process of Deno on this machine, or one in the sandbox of the functions. Whichever it is,
//! it is told things on its standard input, what it writes comes back line by line, and it is asked at a port of its own
//! ([`Reach`]).

use std::pin::Pin;
use std::process::Stdio;
use std::sync::Arc;
use std::task::{Context as Polled, Poll};

use am_sandbox::house::{Ended, Guest, House, NotStarted, Program};
use am_sandbox::through::Stream;
use hyper_util::client::legacy::connect::{Connected, Connection as IsConnection};
use hyper_util::rt::TokioIo;
use tokio::io::{AsyncBufReadExt as _, AsyncRead, AsyncWrite, AsyncWriteExt as _, BufReader, ReadBuf};
use tokio::process::{Child, ChildStdin, Command};

/// Takes the lines a function writes : whether it is one of its error output, and the line.
pub type Lines = Arc<dyn Fn(bool, &str) + Send + Sync>;
/// The longest line which is waited for : one without an end is told in pieces of this length.
const LONGEST: usize = 64 * 1024;

/// A function which runs. It ends when this is dropped.
#[derive(Debug)]
pub enum Process {
    /// A process of this machine.
    Here {
        /// The process.
        child: Child,
        /// Its end tells the function that the engine went.
        stdin: Option<ChildStdin>,
    },
    /// One in the sandbox of the functions.
    Sent {
        /// The process, in its sandbox.
        guest: Guest,
        /// The sandbox.
        house: House,
    },
}

impl Process {
    /// Starts a process of this machine. `input` : what it reads first.
    ///
    /// # Errors
    ///
    /// When its program can not be started.
    pub async fn here(mut command: Command, input: &[u8], lines: Lines) -> Result<Self, String> {
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        let program = command.as_std().get_program().to_string_lossy().into_owned();
        let mut child = command.spawn().map_err(|error| format!("{program} does not start : {error}"))?;
        let mut stdin = child.stdin.take().ok_or("it has no input")?;
        let stdout = child.stdout.take().ok_or("it has no output")?;
        let stderr = child.stderr.take().ok_or("it has no output")?;
        tokio::spawn(read_lines(BufReader::new(stdout), false, Arc::clone(&lines)));
        tokio::spawn(read_lines(BufReader::new(stderr), true, lines));
        // (One which ended already says why on its error output.)
        let _ = stdin.write_all(input).await;
        let _ = stdin.flush().await;
        Ok(Self::Here { child, stdin: Some(stdin) })
    }

    /// Starts one in the sandbox of the functions.
    ///
    /// # Errors
    ///
    /// When the sandbox does not answer, or can not start it.
    pub async fn sent(house: &House, program: &Program, lines: Lines) -> Result<Self, NotStarted> {
        let mut pieces = Pieces { lines, held: [Vec::new(), Vec::new()] };
        let guest = house.start(program, Box::new(move |error, piece| pieces.take(error, piece))).await?;
        Ok(Self::Sent { guest, house: house.clone() })
    }

    /// The sandbox it runs in.
    #[must_use]
    pub const fn house(&self) -> Option<&House> {
        match self {
            Self::Here { .. } => None,
            Self::Sent { house, .. } => Some(house),
        }
    }

    /// Whether it runs.
    pub fn is_running(&mut self) -> bool {
        match self {
            Self::Here { child, .. } => matches!(child.try_wait(), Ok(None)),
            Self::Sent { guest, .. } => guest.is_running(),
        }
    }

    /// Tells it a line.
    pub async fn tell(&mut self, line: &str) {
        let line = format!("{line}\n");
        match self {
            Self::Here { stdin: Some(stdin), .. } => {
                let _ = stdin.write_all(line.as_bytes()).await;
                let _ = stdin.flush().await;
            }
            Self::Here { stdin: None, .. } => {}
            Self::Sent { guest, .. } => guest.tell(line.as_bytes()),
        }
    }

    /// Tells it that the engine goes : its input ends.
    pub fn end_input(&mut self) {
        match self {
            Self::Here { stdin, .. } => drop(stdin.take()),
            Self::Sent { guest, .. } => guest.end_input(),
        }
    }

    /// Waits until it ended : how, in words.
    pub async fn ended(&mut self) -> String {
        match self {
            Self::Here { child, .. } => match child.wait().await {
                Ok(status) => status.to_string(),
                Err(error) => error.to_string(),
            },
            Self::Sent { guest, .. } => match guest.wait().await {
                Ended::With(code) => format!("exit status: {code}"),
                Ended::Cut => "it was ended (its sandbox went, or had no more memory)".to_owned(),
            },
        }
    }

    /// Ends it now.
    pub async fn kill(&mut self) {
        match self {
            Self::Here { child, .. } => drop(child.kill().await),
            Self::Sent { guest, .. } => guest.kill(),
        }
    }
}

async fn read_lines(output: impl AsyncRead + Unpin + Send, error: bool, lines: Lines) {
    let mut output = BufReader::new(output);
    let mut line = Vec::new();
    while let Ok(read) = output.read_until(b'\n', &mut line).await {
        if read == 0 {
            return;
        }
        tell_line(&lines, error, &line);
        line.clear();
    }
}

fn tell_line(lines: &Lines, error: bool, line: &[u8]) {
    lines(error, String::from_utf8_lossy(line).trim_end_matches(['\r', '\n']));
}

/// What a guest writes comes in pieces : they are told line by line. What it wrote last without an end is told when it is
/// gone.
struct Pieces {
    lines: Lines,
    held: [Vec<u8>; 2],
}

impl Pieces {
    fn take(&mut self, error: bool, piece: &[u8]) {
        let held = &mut self.held[usize::from(error)];
        held.extend_from_slice(piece);
        let mut from = 0;
        while let Some(end) = held[from..].iter().position(|byte| *byte == b'\n') {
            tell_line(&self.lines, error, &held[from..from + end]);
            from += end + 1;
        }
        held.drain(..from);
        if held.len() > LONGEST {
            tell_line(&self.lines, error, held);
            held.clear();
        }
    }
}

impl Drop for Pieces {
    fn drop(&mut self) {
        for (error, held) in [false, true].into_iter().zip(&self.held) {
            if !held.is_empty() {
                tell_line(&self.lines, error, held);
            }
        }
    }
}

/// How a function is reached : at its port of this machine, or of the loopback of its sandbox.
#[derive(Debug, Clone)]
pub struct Reach {
    /// Its port.
    pub port: u16,
    /// Its sandbox.
    pub house: Option<House>,
}

impl Reach {
    /// A connection to the function.
    ///
    /// # Errors
    ///
    /// When it does not listen (any more).
    pub async fn connect(&self) -> std::io::Result<Connection> {
        match &self.house {
            Some(house) => house.connect(self.port).await.map(Connection),
            None => {
                let stream = tokio::net::TcpStream::connect(("127.0.0.1", self.port)).await?;
                let _ = stream.set_nodelay(true);
                Ok(Connection(Box::new(stream)))
            }
        }
    }
}

impl tower_service::Service<hyper::Uri> for Reach {
    type Response = TokioIo<Connection>;
    type Error = std::io::Error;
    type Future = Pin<Box<dyn Future<Output = std::io::Result<TokioIo<Connection>>> + Send>>;

    fn poll_ready(&mut self, _polled: &mut Polled<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, _address: hyper::Uri) -> Self::Future {
        let reach = self.clone();
        Box::pin(async move { reach.connect().await.map(TokioIo::new) })
    }
}

/// A connection to a function.
pub struct Connection(Box<dyn Stream>);

impl std::fmt::Debug for Connection {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Connection").finish_non_exhaustive()
    }
}

impl AsyncRead for Connection {
    fn poll_read(
        mut self: Pin<&mut Self>,
        polled: &mut Polled<'_>,
        into: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.0).poll_read(polled, into)
    }
}

impl AsyncWrite for Connection {
    fn poll_write(mut self: Pin<&mut Self>, polled: &mut Polled<'_>, from: &[u8]) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.0).poll_write(polled, from)
    }

    fn poll_flush(mut self: Pin<&mut Self>, polled: &mut Polled<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(polled)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, polled: &mut Polled<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(polled)
    }
}

impl IsConnection for Connection {
    fn connected(&self) -> Connected {
        Connected::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_guest_writes_is_told_line_by_line() {
        let told = Arc::new(parking_lot::Mutex::new(Vec::new()));
        let keeps = Arc::clone(&told);
        let lines: Lines = Arc::new(move |error, line: &str| keeps.lock().push((error, line.to_owned())));
        let mut pieces = Pieces { lines, held: [Vec::new(), Vec::new()] };
        pieces.take(false, b"one\ntw");
        pieces.take(true, b"wrong\r\n");
        pieces.take(false, b"o\n\nthree");
        let said = |error: bool, line: &str| (error, line.to_owned());
        assert_eq!(*told.lock(), [said(false, "one"), said(true, "wrong"), said(false, "two"), said(false, "")]);
        // One without an end is told when the guest is gone ; a very long one before.
        pieces.take(true, &vec![b'x'; LONGEST + 1]);
        assert_eq!(told.lock().last().map(|(error, line)| (*error, line.len())), Some((true, LONGEST + 1)));
        drop(pieces);
        assert_eq!(told.lock().last(), Some(&said(false, "three")));
    }
}
