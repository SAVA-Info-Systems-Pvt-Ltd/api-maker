//! A cursor : the documents of a find or of an aggregation, as a `Stream` (`try_next`, `try_collect`), or one by one
//! with `advance` and `deserialize_current` as the driver's cursor gives them.

use std::collections::VecDeque;
use std::pin::Pin;
use std::task::{Context, Poll};

use bson::Document;
use futures_util::Stream;
use futures_util::future::BoxFuture;

use crate::Result;

/// The next batch of an embedded store : the documents, and how to read the batch after (`None` : the last).
pub(crate) type Batch = Result<(Vec<Document>, Option<NextBatch>)>;

/// How to read the next batch.
pub(crate) struct NextBatch(Box<dyn FnOnce() -> BoxFuture<'static, Batch> + Send>);

impl NextBatch {
    /// The read of the next batch.
    #[cfg_attr(not(feature = "sqlite"), allow(dead_code))]
    pub(crate) fn new(read: impl FnOnce() -> BoxFuture<'static, Batch> + Send + 'static) -> Self {
        Self(Box::new(read))
    }

    fn read(self) -> BoxFuture<'static, Batch> {
        (self.0)()
    }
}

/// The documents of a read.
pub struct Cursor<T = Document> {
    source: Source,
    current: Option<Document>,
    _type: std::marker::PhantomData<fn() -> T>,
}

enum Source {
    /// The driver's cursor (the MongoDB store, outside a transaction) : documents come in batches from the server.
    Driver(Box<mongodb::Cursor<Document>>),
    /// Documents read already, and the batch after.
    Buffer { documents: VecDeque<Document>, next: Option<NextBatch>, pending: Option<BoxFuture<'static, Batch>> },
}

impl std::fmt::Debug for Cursor<Document> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let kind = match &self.source {
            Source::Driver(_) => "driver",
            Source::Buffer { .. } => "buffer",
        };
        formatter.debug_struct("Cursor").field("source", &kind).finish()
    }
}

impl Cursor<Document> {
    /// A cursor of documents read already.
    #[must_use]
    pub fn from_documents(documents: Vec<Document>) -> Self {
        Self::from_batches(documents, None)
    }

    /// A cursor of a first batch, and how to read the next.
    pub(crate) fn from_batches(documents: Vec<Document>, next: Option<NextBatch>) -> Self {
        Self {
            source: Source::Buffer { documents: documents.into(), next, pending: None },
            current: None,
            _type: std::marker::PhantomData,
        }
    }

    /// A cursor of the driver.
    pub(crate) fn from_driver(cursor: mongodb::Cursor<Document>) -> Self {
        Self { source: Source::Driver(Box::new(cursor)), current: None, _type: std::marker::PhantomData }
    }

    /// Moves to the next document : `false` at the end.
    ///
    /// # Errors
    ///
    /// When the store fails to read the next batch.
    pub async fn advance(&mut self) -> Result<bool> {
        use futures_util::TryStreamExt as _;
        self.current = self.try_next().await?;
        Ok(self.current.is_some())
    }

    /// The document [`Cursor::advance`] moved to.
    ///
    /// # Errors
    ///
    /// When [`Cursor::advance`] was not called, or gave `false`.
    pub fn deserialize_current(&self) -> Result<Document> {
        self.current.clone().ok_or_else(|| crate::Error::store("the cursor has no current document"))
    }
}

impl Stream for Cursor<Document> {
    type Item = Result<Document>;

    fn poll_next(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        match &mut this.source {
            Source::Driver(cursor) => Pin::new(cursor.as_mut())
                .poll_next(context)
                .map(|item| item.map(|result| result.map_err(crate::Error::from))),
            Source::Buffer { documents, next, pending } => loop {
                if let Some(document) = documents.pop_front() {
                    return Poll::Ready(Some(Ok(document)));
                }
                if pending.is_none() {
                    match next.take() {
                        Some(read) => *pending = Some(read.read()),
                        None => return Poll::Ready(None),
                    }
                }
                let Some(reading) = pending.as_mut() else { return Poll::Ready(None) };
                match reading.as_mut().poll(context) {
                    Poll::Pending => return Poll::Pending,
                    Poll::Ready(Err(error)) => {
                        *pending = None;
                        return Poll::Ready(Some(Err(error)));
                    }
                    Poll::Ready(Ok((batch, following))) => {
                        *pending = None;
                        documents.extend(batch);
                        *next = following;
                    }
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use bson::doc;
    use futures_util::TryStreamExt as _;

    use super::*;

    #[tokio::test]
    async fn a_cursor_gives_its_batches_one_after_the_other() {
        let second = NextBatch::new(|| Box::pin(async { Ok((vec![doc! { "n": 3 }], None)) }));
        let first = NextBatch::new(move || Box::pin(async move { Ok((vec![doc! { "n": 2 }], Some(second))) }));
        let cursor = Cursor::from_batches(vec![doc! { "n": 1 }], Some(first));
        let all: Vec<Document> = cursor.try_collect().await.expect("documents");
        assert_eq!(all, vec![doc! { "n": 1 }, doc! { "n": 2 }, doc! { "n": 3 }]);
    }

    #[tokio::test]
    async fn advance_and_the_current_document() {
        let mut cursor = Cursor::from_documents(vec![doc! { "n": 1 }]);
        assert!(cursor.deserialize_current().is_err());
        assert!(cursor.advance().await.expect("advanced"));
        assert_eq!(cursor.deserialize_current().expect("a document"), doc! { "n": 1 });
        assert!(!cursor.advance().await.expect("advanced"));
    }

    #[tokio::test]
    async fn an_error_of_a_batch_is_given_once() {
        let failing = NextBatch::new(|| Box::pin(async { Err(crate::Error::store("gone")) }));
        let mut cursor = Cursor::from_batches(Vec::new(), Some(failing));
        assert!(cursor.try_next().await.is_err());
        assert_eq!(cursor.try_next().await.expect("the end"), None);
    }
}
