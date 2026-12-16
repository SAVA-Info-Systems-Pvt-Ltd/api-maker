//! The store of an agent : the agent of a sandbox (or of a runner of native code) does not open API Maker's store
//! itself (no password of a database in a container, no file of an embedded store to share) : it asks its server,
//! through the pipe it already has, and its server answers from its own store.
//!
//! - The agent sends an [`Operation`] as a document ([`Operation::to_document`]) and reads the [`Reply`].
//! - The server checks what the agent may ask first (the account of its sandbox, the collections and operations of an
//!   agent : `data_store::agents` of `am-core`), then runs it on its store. [`serve`] runs a request with no check.
//! - An error crosses the pipe with its code, its text and its labels.

use std::sync::Arc;

use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;

use crate::{Error, ErrorKind, Operation, Reply, Result, Store};

/// What sends a request of an agent to its server and gives the answer back.
pub trait Asker: Send + Sync {
    /// Sends a request ; the answer of the server.
    fn ask(&self, request: Document) -> BoxFuture<'_, std::result::Result<Document, String>>;
}

/// The store of an agent.
#[derive(Clone)]
pub(crate) struct RemoteBackend {
    asker: Arc<dyn Asker>,
}

impl RemoteBackend {
    pub(crate) fn new(asker: Arc<dyn Asker>) -> Self {
        Self { asker }
    }

    pub(crate) async fn execute(&self, operation: Operation) -> Result<Reply> {
        let answer = self
            .asker
            .ask(operation.to_document())
            .await
            .map_err(|message| Error::store(format!("the server of the agent : {message}")))?;
        answer_to_reply(&answer)
    }
}

/// A reply, or the error the server sent.
fn answer_to_reply(answer: &Document) -> Result<Reply> {
    if let Ok(error) = answer.get_document("error") {
        return Err(error_from_document(error));
    }
    Reply::from_document(answer)
}

/// An error as it crosses the pipe.
#[must_use]
pub fn error_to_document(error: &Error) -> Document {
    let labels: Vec<Bson> =
        [crate::error::TRANSIENT_TRANSACTION_ERROR, crate::error::UNKNOWN_TRANSACTION_COMMIT_RESULT]
            .iter()
            .filter(|label| error.contains_label(label))
            .map(|label| Bson::String((*label).to_owned()))
            .collect();
    let kind = match error.kind() {
        ErrorKind::Write { .. } => "write",
        ErrorKind::Unsupported(_) => "unsupported",
        ErrorKind::InvalidArgument(_) => "invalid",
        ErrorKind::Store(_) | ErrorKind::Url(_) => "store",
        _ => "command",
    };
    doc! {
        "kind": kind,
        "code": error.code().map_or(Bson::Null, Bson::Int32),
        "message": error.message(),
        "labels": labels,
    }
}

/// The error a server sent.
#[must_use]
pub fn error_from_document(document: &Document) -> Error {
    let message = document.get_str("message").unwrap_or_default().to_owned();
    let code = document.get_i32("code").ok();
    let error = match (document.get_str("kind").unwrap_or_default(), code) {
        ("write", Some(code)) => Error::write(code, message),
        ("unsupported", _) => Error::new(ErrorKind::Unsupported(message), &[]),
        ("invalid", _) => Error::invalid_argument(message),
        ("command", Some(code)) => Error::command(code, "", message),
        _ => Error::store(message),
    };
    let labels = document
        .get_array("labels")
        .map(|labels| labels.iter().filter_map(Bson::as_str).map(str::to_owned).collect::<Vec<_>>())
        .unwrap_or_default();
    labels.iter().fold(error, |error, label| error.with_label(label))
}

/// Runs a request of an agent on the store of its server : the reply, or the error, as a document. It checks nothing :
/// the server of an agent answers it only with what the agent may ask (`data_store::agents` of `am-core`).
pub async fn serve(store: &Store, request: &Document) -> Document {
    let operation = match Operation::from_document(request) {
        Ok(operation) => operation,
        Err(error) => return doc! { "error": error_to_document(&error) },
    };
    match store.execute(operation).await {
        Ok(reply) => reply.to_document(),
        Err(error) => doc! { "error": error_to_document(&error) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_crosses_the_pipe_with_its_code_its_text_and_its_labels() {
        for error in [
            Error::write(11000, "E11000 duplicate key error"),
            Error::command(50, "MaxTimeMSExpired", "operation exceeded time limit"),
            Error::transient("conflict"),
            Error::store("gone"),
            Error::new(
                ErrorKind::Unsupported("This stage needs MongoDB as the store of API Maker : $graphLookup.".into()),
                &[],
            ),
            Error::invalid_argument("update document must not be empty"),
        ] {
            let crossed = error_from_document(&error_to_document(&error));
            assert_eq!(crossed.code(), error.code(), "{error}");
            assert_eq!(crossed.message(), error.message(), "{error}");
            assert_eq!(crossed.is_transient(), error.is_transient(), "{error}");
            assert_eq!(crossed.is_duplicate_key(), error.is_duplicate_key(), "{error}");
        }
    }
}
