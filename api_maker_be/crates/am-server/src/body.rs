//! The body of a response. The body of a request is read by [`crate::intake`].

use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::Bytes;
use http_body::{Frame, SizeHint};
use http_body_util::combinators::UnsyncBoxBody;
use tokio::sync::mpsc;

/// Error of a body which is produced while it is being sent.
pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// The body of a response.
///
/// Nearly every response is a buffer which is complete before the first byte is sent : that case, and the empty
/// one, cost no allocation and no dynamic dispatch. Streams (rows read from a database as they arrive, a file which
/// is sent) are the exception.
#[derive(Debug, Default)]
pub enum Body {
    /// No body.
    #[default]
    Empty,
    /// A complete buffer. `None` once it was sent.
    Full(Option<Bytes>),
    /// A body which is made while it is sent : what is made of it already, then the pieces as they come. It
    /// ends when the one who makes it is done, or gone.
    Pieces(Option<Bytes>, mpsc::Receiver<Bytes>),
    /// Any other stream.
    Stream(UnsyncBoxBody<Bytes, BoxError>),
}

impl Body {
    /// A body of the given bytes. An empty buffer is [`Body::Empty`].
    #[must_use]
    pub fn full(bytes: impl Into<Bytes>) -> Self {
        let bytes = bytes.into();
        if bytes.is_empty() { Self::Empty } else { Self::Full(Some(bytes)) }
    }

    /// A body which starts with `first` and goes on with the pieces of `rest`.
    #[must_use]
    pub fn pieces(first: Bytes, rest: mpsc::Receiver<Bytes>) -> Self {
        Self::Pieces(Some(first).filter(|first| !first.is_empty()), rest)
    }

    /// A body produced while it is being sent.
    pub fn stream<B>(body: B) -> Self
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        use http_body_util::BodyExt as _;
        Self::Stream(body.map_err(Into::into).boxed_unsync())
    }
}

impl From<Bytes> for Body {
    fn from(bytes: Bytes) -> Self {
        Self::full(bytes)
    }
}

impl From<Vec<u8>> for Body {
    fn from(bytes: Vec<u8>) -> Self {
        Self::full(bytes)
    }
}

impl From<String> for Body {
    fn from(text: String) -> Self {
        Self::full(text)
    }
}

impl From<&'static str> for Body {
    fn from(text: &'static str) -> Self {
        Self::full(Bytes::from_static(text.as_bytes()))
    }
}

impl http_body::Body for Body {
    type Data = Bytes;
    type Error = BoxError;

    fn poll_frame(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Result<Frame<Bytes>, BoxError>>> {
        match self.get_mut() {
            Self::Empty => Poll::Ready(None),
            Self::Full(bytes) => Poll::Ready(bytes.take().map(|bytes| Ok(Frame::data(bytes)))),
            Self::Pieces(first, rest) => match first.take() {
                Some(first) => Poll::Ready(Some(Ok(Frame::data(first)))),
                None => rest.poll_recv(cx).map(|piece| piece.map(|piece| Ok(Frame::data(piece)))),
            },
            Self::Stream(body) => Pin::new(body).poll_frame(cx),
        }
    }

    fn is_end_stream(&self) -> bool {
        match self {
            Self::Empty => true,
            Self::Full(bytes) => bytes.is_none(),
            Self::Pieces(..) => false,
            Self::Stream(body) => body.is_end_stream(),
        }
    }

    fn size_hint(&self) -> SizeHint {
        match self {
            Self::Empty => SizeHint::with_exact(0),
            Self::Full(bytes) => SizeHint::with_exact(bytes.as_ref().map_or(0, |bytes| bytes.len() as u64)),
            Self::Pieces(..) => SizeHint::default(),
            Self::Stream(body) => body.size_hint(),
        }
    }
}

/// What is still taken, and thrown away, of a body which is too long : a caller who is answered while it still
/// sends may find its connection ended instead of its answer. So much of it, for so long, and no longer than the
/// caller sends without a pause.
const MOST_THROWN_AWAY: usize = 16 << 20;
const THROWN_AWAY_FOR: Duration = Duration::from_secs(5);
const LONGEST_PAUSE: Duration = Duration::from_millis(250);

/// Reads what a caller still sends of a body nothing keeps, and throws it away, for a moment.
pub(crate) async fn throw_away<B>(mut body: Pin<&mut B>)
where
    B: http_body::Body<Data = Bytes>,
{
    use http_body_util::BodyExt as _;

    let throw_away = async {
        let mut thrown = 0_usize;
        while let Ok(Some(Ok(frame))) = tokio::time::timeout(LONGEST_PAUSE, body.frame()).await {
            thrown = thrown.saturating_add(frame.data_ref().map_or(0, Bytes::len));
            if thrown > MOST_THROWN_AWAY {
                break;
            }
        }
    };
    let _ = tokio::time::timeout(THROWN_AWAY_FOR, throw_away).await;
}

/// [`throw_away`], for the pieces of a body which was read while it arrived.
pub(crate) async fn throw_away_pieces<S, E>(mut pieces: Pin<&mut S>)
where
    S: futures_util::Stream<Item = Result<Bytes, E>>,
{
    use futures_util::StreamExt as _;

    let throw_away = async {
        let mut thrown = 0_usize;
        while let Ok(Some(Ok(piece))) = tokio::time::timeout(LONGEST_PAUSE, pieces.next()).await {
            thrown = thrown.saturating_add(piece.len());
            if thrown > MOST_THROWN_AWAY {
                break;
            }
        }
    };
    let _ = tokio::time::timeout(THROWN_AWAY_FOR, throw_away).await;
}

#[cfg(test)]
mod tests {
    use http_body::Body as _;
    use http_body_util::BodyExt as _;

    use super::*;

    #[tokio::test]
    async fn what_is_too_long_is_thrown_away_for_a_moment_only() {
        // A caller which never stops sending : so much is thrown away, and the answer does not wait for the rest.
        let (sender, rest) = mpsc::channel(1);
        let endless = Body::pieces(Bytes::new(), rest);
        let sending = tokio::spawn(async move {
            let mut sent = 0_usize;
            while sender.send(Bytes::from(vec![0_u8; 1 << 20])).await.is_ok() {
                sent += 1 << 20;
            }
            sent
        });
        let started = tokio::time::Instant::now();
        throw_away(std::pin::pin!(endless)).await;
        assert!(started.elapsed() < THROWN_AWAY_FOR, "{:?}", started.elapsed());
        let sent = sending.await.expect("the sender ends with its body");
        assert!(sent <= MOST_THROWN_AWAY + (4 << 20), "{sent} bytes were taken");

        // A caller which sends nothing more, and does not end its body either : no longer than a pause.
        let (sender, rest) = mpsc::channel::<Bytes>(1);
        let silent = Body::pieces(Bytes::from_static(b"a body which is too long"), rest);
        let started = tokio::time::Instant::now();
        throw_away(std::pin::pin!(silent)).await;
        assert!(started.elapsed() < LONGEST_PAUSE * 4, "{:?}", started.elapsed());
        drop(sender);
    }

    #[tokio::test]
    async fn a_full_body_is_one_frame_of_known_size() {
        let mut body = Body::full("pong");
        assert_eq!(body.size_hint().exact(), Some(4));
        assert!(!body.is_end_stream());

        let frame = body.frame().await.expect("one frame").expect("no error");
        assert_eq!(frame.into_data().expect("data frame"), Bytes::from_static(b"pong"));
        assert!(body.is_end_stream());
        assert!(body.frame().await.is_none());
    }

    #[tokio::test]
    async fn empty_buffers_are_the_empty_body() {
        for mut body in [Body::Empty, Body::full(""), Body::from(Vec::new()), Body::default()] {
            assert!(matches!(body, Body::Empty));
            assert_eq!(body.size_hint().exact(), Some(0));
            assert!(body.is_end_stream());
            assert!(body.frame().await.is_none());
        }
    }

    #[tokio::test]
    async fn pieces_are_sent_as_they_come_until_their_maker_is_done() {
        let (pieces, rest) = mpsc::channel(1);
        let body = Body::pieces(Bytes::from_static(b"{ \"data\": ["), rest);
        assert!(!body.is_end_stream());
        assert_eq!(body.size_hint().exact(), None);
        let making = tokio::spawn(async move {
            for piece in ["{\"a\":1}", "]}"] {
                pieces.send(Bytes::from_static(piece.as_bytes())).await.expect("taken");
            }
        });
        let collected = body.collect().await.expect("pieces read").to_bytes();
        assert_eq!(collected, Bytes::from_static(b"{ \"data\": [{\"a\":1}]}"));
        making.await.expect("made");

        // Nothing made yet : the body is the pieces alone.
        let (pieces, rest) = mpsc::channel(1);
        let body = Body::pieces(Bytes::new(), rest);
        drop(pieces);
        assert!(body.collect().await.expect("pieces read").to_bytes().is_empty());
    }

    #[tokio::test]
    async fn a_stream_is_passed_through() {
        let source = http_body_util::Full::new(Bytes::from_static(b"streamed"));
        let body = Body::stream(source);
        let collected = body.collect().await.expect("stream reads").to_bytes();
        assert_eq!(collected, Bytes::from_static(b"streamed"));
    }
}
