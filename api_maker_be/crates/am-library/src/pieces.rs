//! What comes in pieces : the body of an answer which is made while it is sent (an Edge Function which streams, a
//! download), the lines of a call of `g.sys` which hands its rows over, the messages of a socket of Realtime. Each is
//! kept under a number until the app took its last piece or let it go ([`forget`]) : a piece is made when the app
//! asks for it ([`next`]), so nothing is read ahead of the app.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use am_core::supabase::{Pieces, g_sys, realtime};
use http_body_util::BodyExt as _;
use parking_lot::Mutex;
use tokio::sync::mpsc;

use crate::wire::{self, BINARY, DATA, END, FAILED};

/// Where the pieces come from.
pub enum Source {
    /// The lines of a call of `g.sys`, the first one read already.
    Lines(Option<Vec<u8>>, g_sys::Lines),
    /// The body of an answer of the Supabase-compatible endpoints.
    Endpoint(Pieces),
    /// The body of an answer of the server's router.
    Routed(am_server::body::Body),
    /// What a socket of Realtime is sent.
    Socket(mpsc::Receiver<realtime::Out>),
}

impl std::fmt::Debug for Source {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Lines(..) => "Lines",
            Self::Endpoint(_) => "Endpoint",
            Self::Routed(_) => "Routed",
            Self::Socket(_) => "Socket",
        })
    }
}

impl Source {
    /// The lines of a call of `g.sys`.
    #[must_use]
    pub fn lines(first: Vec<u8>, lines: g_sys::Lines) -> Self {
        Self::Lines(Some(first), lines)
    }

    /// The body of an answer of the endpoints.
    #[must_use]
    pub fn endpoint(body: Pieces) -> Self {
        Self::Endpoint(body)
    }

    /// The body of an answer of the router.
    #[must_use]
    pub fn routed(body: am_server::body::Body) -> Self {
        Self::Routed(body)
    }

    /// The next piece : `END` once there is none.
    async fn next(&mut self) -> Vec<u8> {
        match self {
            Self::Lines(first, lines) => match first.take() {
                Some(line) => wire::piece(DATA, &line),
                None => match lines.next().await {
                    Some(line) => wire::piece(DATA, &line),
                    None => wire::piece(END, b""),
                },
            },
            Self::Endpoint(body) => loop {
                match body.frame().await {
                    Some(Ok(frame)) => match frame.into_data() {
                        Ok(data) if !data.is_empty() => return wire::piece(DATA, &data),
                        _ => {}
                    },
                    Some(Err(error)) => return wire::piece(FAILED, error.to_string().as_bytes()),
                    None => return wire::piece(END, b""),
                }
            },
            Self::Routed(body) => loop {
                match body.frame().await {
                    Some(Ok(frame)) => match frame.into_data() {
                        Ok(data) if !data.is_empty() => return wire::piece(DATA, &data),
                        _ => {}
                    },
                    Some(Err(error)) => return wire::piece(FAILED, error.to_string().as_bytes()),
                    None => return wire::piece(END, b""),
                }
            },
            Self::Socket(outbox) => match outbox.recv().await {
                Some(realtime::Out::Text(text)) => wire::piece(DATA, text.as_bytes()),
                Some(realtime::Out::Binary(bytes)) => wire::piece(BINARY, &bytes),
                None => wire::piece(END, b""),
            },
        }
    }
}

/// What the app says on a socket.
#[derive(Debug)]
pub enum Command {
    /// A message of text.
    Text(String),
    /// A message of bytes.
    Binary(Vec<u8>),
}

/// A stream the app takes the pieces of.
struct Stream {
    /// `None` once its last piece was taken.
    source: tokio::sync::Mutex<Option<Source>>,
    /// What the app says on a socket : taken when the app lets the socket go, which closes it.
    commands: Mutex<Option<mpsc::UnboundedSender<Command>>>,
    /// The app let the stream go : a piece which is being made is not waited for any more.
    gone: tokio::sync::watch::Sender<bool>,
}

static STREAMS: OnceLock<Mutex<HashMap<u64, Arc<Stream>>>> = OnceLock::new();

fn streams() -> &'static Mutex<HashMap<u64, Arc<Stream>>> {
    STREAMS.get_or_init(Mutex::default)
}

/// Keeps a stream : its number.
pub fn keep(source: Source, commands: Option<mpsc::UnboundedSender<Command>>) -> u64 {
    let id = crate::engine::next_number();
    let (gone, _) = tokio::sync::watch::channel(false);
    let stream =
        Arc::new(Stream { source: tokio::sync::Mutex::new(Some(source)), commands: Mutex::new(commands), gone });
    streams().lock().insert(id, stream);
    id
}

/// How many streams and sockets are kept : what the tests look at.
#[must_use]
pub fn count() -> usize {
    streams().lock().len()
}

/// A socket of Realtime : what reads what the app says on it, in its order (on a task of its own, which closes it once
/// the app let it go), and the stream of what it is sent.
pub fn socket(
    mut socket: realtime::Socket,
    outbox: mpsc::Receiver<realtime::Out>,
) -> (mpsc::UnboundedSender<Command>, Source) {
    let (commands, mut heard) = mpsc::unbounded_channel::<Command>();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                command = heard.recv() => match command {
                    Some(Command::Text(text)) => socket.text(&text).await,
                    Some(Command::Binary(bytes)) => socket.binary(&bytes).await,
                    None => break,
                },
                () = realtime::until(socket.due()) => socket.on_time().await,
            }
        }
        socket.closed().await;
    });
    (commands, Source::Socket(outbox))
}

/// The next piece of a stream ([`wire::piece`]) : `END` once there is none, for a number which names none, and as soon
/// as the app lets the stream go while the piece is being made. The stream is let go with its last piece.
pub async fn next(id: u64) -> Vec<u8> {
    let Some(stream) = streams().lock().get(&id).cloned() else { return wire::piece(END, b"") };
    let mut gone = stream.gone.subscribe();
    let mut source = tokio::select! {
        source = stream.source.lock() => source,
        _ = gone.wait_for(|gone| *gone) => return wire::piece(END, b""),
    };
    let Some(taken) = source.as_mut() else { return wire::piece(END, b"") };
    let piece = tokio::select! {
        piece = taken.next() => piece,
        _ = gone.wait_for(|gone| *gone) => {
            // Let go meanwhile : what makes the pieces goes now (the rows are read no more, the socket closes).
            *source = None;
            return wire::piece(END, b"");
        }
    };
    if matches!(piece.first(), Some(&END | &FAILED)) {
        *source = None;
        drop(source);
        forget(id);
    }
    piece
}

/// Says a message on a socket : `false` when it is closed.
pub fn send(id: u64, command: Command) -> bool {
    let Some(stream) = streams().lock().get(&id).cloned() else { return false };
    let commands = stream.commands.lock();
    commands.as_ref().is_some_and(|commands| commands.send(command).is_ok())
}

/// Lets a stream go : a piece which is being made ends at once (`END`), and what makes the pieces goes with the
/// stream : a call stops handing its rows over, a body is no more read, a socket closes.
pub fn forget(id: u64) {
    let Some(stream) = streams().lock().remove(&id) else { return };
    stream.gone.send_replace(true);
    let commands = stream.commands.lock().take();
    drop(commands);
    // No piece is being made : the source goes now. (Else the one which makes it lets it go.)
    if let Ok(mut source) = stream.source.try_lock() {
        *source = None;
    }
}
