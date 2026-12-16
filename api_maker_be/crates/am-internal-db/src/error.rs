//! Why an operation of the store failed : what the engine needs to know, whatever the store is.
//!
//! - A **duplicate key** says MongoDB's text (`E11000 duplicate key error collection: …`), which the admin panel
//!   shows, and its code 11000.
//! - A **conflict which passes** carries the label `TransientTransactionError` : the work can be done again.
//! - A **commit whose answer was lost** carries `UnknownTransactionCommitResult` : the commit can be tried again.
//! - A **deadline** (`max_time`) is MongoDB's code 50, `MaxTimeMSExpired`.
//! - With the MongoDB store, the driver's own error is kept whole ([`Error::as_mongo`]) : everything the engine read
//!   from it before reads the same.

use std::sync::Arc;

use bson::Document;

/// The label of a failure of a transaction which passes : the same work done again goes through.
pub const TRANSIENT_TRANSACTION_ERROR: &str = "TransientTransactionError";
/// The label of a commit whose answer was lost : the commit can be tried again.
pub const UNKNOWN_TRANSACTION_COMMIT_RESULT: &str = "UnknownTransactionCommitResult";

/// What the embedded store does not run, and why : the page of the docs an error of it links to.
pub const UNSUPPORTED_DOCS: &str =
    "https://docs.apimaker.dev/v4/docs/features/where-api-maker-keeps-its-data.html#what-only-mongodb-runs";

/// The result of every operation of the store.
pub type Result<T> = std::result::Result<T, Error>;

/// Why an operation failed.
#[derive(Debug, Clone)]
pub struct Error {
    kind: Arc<ErrorKind>,
    labels: Arc<[String]>,
}

/// What kind of failure.
#[derive(Debug)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The MongoDB driver's own error (the MongoDB store).
    Mongo(mongodb::error::Error),
    /// A command the store refused, with MongoDB's code, its name and its text.
    Command {
        /// MongoDB's code.
        code: i32,
        /// MongoDB's name of the code.
        code_name: String,
        /// The text.
        message: String,
    },
    /// A write the store refused (a duplicate key…).
    Write {
        /// MongoDB's code (11000 for a duplicate key).
        code: i32,
        /// The text.
        message: String,
    },
    /// Some documents of an `insert_many` were refused.
    InsertMany {
        /// The place of each refused document, its code and its text.
        errors: Vec<(usize, i32, String)>,
        /// The ids of the documents which were inserted, by their place.
        inserted: Vec<(usize, bson::Bson)>,
    },
    /// What the embedded store does not run (a stage of a pipeline, an operator…).
    Unsupported(String),
    /// An argument the MongoDB driver refuses before it sends anything (an empty update…) : refused the same way on
    /// every store.
    InvalidArgument(String),
    /// The store itself failed : its file, its threads, the pipe of an agent.
    Store(String),
    /// A connection string the store can not use.
    Url(String),
}

impl Error {
    /// An error of a kind, with labels.
    #[must_use]
    pub fn new(kind: ErrorKind, labels: &[&str]) -> Self {
        Self { kind: Arc::new(kind), labels: labels.iter().map(|label| (*label).to_owned()).collect() }
    }

    /// A command refused with MongoDB's code and text.
    #[must_use]
    pub fn command(code: i32, code_name: &str, message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Command { code, code_name: code_name.to_owned(), message: message.into() }, &[])
    }

    /// A write refused.
    #[must_use]
    pub fn write(code: i32, message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Write { code, message: message.into() }, &[])
    }

    /// An argument refused as the MongoDB driver refuses it.
    #[must_use]
    pub fn invalid_argument(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::InvalidArgument(message.into()), &[])
    }

    /// A failure of the store itself.
    #[must_use]
    pub fn store(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Store(message.into()), &[])
    }

    /// A connection string which can not be used.
    #[must_use]
    pub fn url(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Url(message.into()), &[])
    }

    /// A deadline which passed (`max_time`) : MongoDB's code 50.
    #[must_use]
    pub fn deadline() -> Self {
        Self::command(50, "MaxTimeMSExpired", "operation exceeded time limit")
    }

    /// A conflict of a transaction which passes.
    #[must_use]
    pub fn transient(message: impl Into<String>) -> Self {
        Self::new(
            ErrorKind::Command { code: 112, code_name: "WriteConflict".to_owned(), message: message.into() },
            &[TRANSIENT_TRANSACTION_ERROR],
        )
    }

    /// What kind of failure.
    #[must_use]
    pub fn kind(&self) -> &ErrorKind {
        &self.kind
    }

    /// The driver's error, with the MongoDB store.
    #[must_use]
    pub fn as_mongo(&self) -> Option<&mongodb::error::Error> {
        match self.kind.as_ref() {
            ErrorKind::Mongo(error) => Some(error),
            _ => None,
        }
    }

    /// MongoDB's code of the error, when it has one.
    #[must_use]
    pub fn code(&self) -> Option<i32> {
        match self.kind.as_ref() {
            ErrorKind::Mongo(error) => mongo_code(error),
            ErrorKind::Command { code, .. } | ErrorKind::Write { code, .. } => Some(*code),
            ErrorKind::InsertMany { errors, .. } => errors.first().map(|(_, code, _)| *code),
            ErrorKind::Unsupported(_) | ErrorKind::InvalidArgument(_) | ErrorKind::Store(_) | ErrorKind::Url(_) => None,
        }
    }

    /// The text of the error, as MongoDB says it (without the words of the driver around it).
    #[must_use]
    pub fn message(&self) -> String {
        match self.kind.as_ref() {
            ErrorKind::Mongo(error) => mongo_message(error),
            ErrorKind::Command { message, .. } | ErrorKind::Write { message, .. } => message.clone(),
            ErrorKind::InsertMany { errors, .. } => {
                errors.first().map(|(_, _, message)| message.clone()).unwrap_or_default()
            }
            ErrorKind::Unsupported(message)
            | ErrorKind::InvalidArgument(message)
            | ErrorKind::Store(message)
            | ErrorKind::Url(message) => message.clone(),
        }
    }

    /// Whether a unique index refused a document (11000).
    #[must_use]
    pub fn is_duplicate_key(&self) -> bool {
        self.code() == Some(11000)
    }

    /// Whether the error carries a label (`TransientTransactionError`…).
    #[must_use]
    pub fn contains_label(&self, label: &str) -> bool {
        match self.kind.as_ref() {
            ErrorKind::Mongo(error) => error.contains_label(label),
            _ => self.labels.iter().any(|known| known == label),
        }
    }

    /// Whether the failure of a transaction passes : the work can be done again.
    #[must_use]
    pub fn is_transient(&self) -> bool {
        self.contains_label(TRANSIENT_TRANSACTION_ERROR)
    }

    /// The answer of the server, for a command the MongoDB store refused.
    #[must_use]
    pub fn server_response(&self) -> Option<Document> {
        self.as_mongo().and_then(|error| error.server_response().and_then(|raw| Document::try_from(raw).ok()))
    }

    /// The same error with one label more.
    #[must_use]
    pub fn with_label(self, label: &str) -> Self {
        let mut labels: Vec<String> = self.labels.iter().cloned().collect();
        labels.push(label.to_owned());
        Self { kind: self.kind, labels: labels.into() }
    }
}

fn mongo_code(error: &mongodb::error::Error) -> Option<i32> {
    use mongodb::error::{ErrorKind as Kind, WriteFailure};
    match error.kind.as_ref() {
        Kind::Command(command) => Some(command.code),
        Kind::Write(WriteFailure::WriteError(write)) => Some(write.code),
        Kind::Write(WriteFailure::WriteConcernError(concern)) => Some(concern.code),
        Kind::InsertMany(many) => many.write_errors.as_ref().and_then(|errors| errors.first()).map(|first| first.code),
        _ => None,
    }
}

fn mongo_message(error: &mongodb::error::Error) -> String {
    use mongodb::error::{ErrorKind as Kind, WriteFailure};
    match error.kind.as_ref() {
        Kind::Command(command) => command.message.clone(),
        Kind::Write(WriteFailure::WriteError(write)) => write.message.clone(),
        Kind::Write(WriteFailure::WriteConcernError(concern)) => concern.message.clone(),
        Kind::InsertMany(many) => many
            .write_errors
            .as_ref()
            .and_then(|errors| errors.first())
            .map_or_else(|| error.to_string(), |first| first.message.clone()),
        Kind::InvalidArgument { message, .. } => message.clone(),
        _ => error.to_string(),
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.kind.as_ref() {
            ErrorKind::Mongo(error) => write!(formatter, "{error}"),
            ErrorKind::Command { code, code_name, message } => {
                write!(formatter, "Command failed: Error code {code} ({code_name}): {message}")
            }
            ErrorKind::Write { code, message } => write!(formatter, "Write failed: Error code {code}: {message}"),
            ErrorKind::InsertMany { errors, .. } => match errors.first() {
                Some((_, code, message)) => write!(formatter, "Insert failed: Error code {code}: {message}"),
                None => write!(formatter, "Insert failed"),
            },
            ErrorKind::InvalidArgument(message) => write!(formatter, "An invalid argument was provided: {message}"),
            ErrorKind::Unsupported(message) | ErrorKind::Store(message) | ErrorKind::Url(message) => {
                write!(formatter, "{message}")
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<mongodb::error::Error> for Error {
    fn from(error: mongodb::error::Error) -> Self {
        Self::new(ErrorKind::Mongo(error), &[])
    }
}

#[cfg(feature = "sqlite")]
impl From<am_docdb::Error> for Error {
    fn from(error: am_docdb::Error) -> Self {
        match error {
            am_docdb::Error::Refused { code, code_name, message } => Self::command(code, &code_name, message),
            unsupported @ am_docdb::Error::Unsupported { .. } => {
                Self::new(ErrorKind::Unsupported(format!("{unsupported} See {UNSUPPORTED_DOCS}")), &[])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_says_its_code_its_text_and_its_labels() {
        let error =
            Error::write(11000, "E11000 duplicate key error collection: db.c index: name_1 dup key: { name: \"x\" }");
        assert!(error.is_duplicate_key());
        assert_eq!(error.code(), Some(11000));
        assert!(error.message().starts_with("E11000"));
        assert!(!error.is_transient());
        let error = Error::transient("conflict");
        assert!(error.is_transient());
        assert_eq!(error.code(), Some(112));
        let error = Error::deadline();
        assert_eq!(error.code(), Some(50));
        assert_eq!(
            error.to_string(),
            "Command failed: Error code 50 (MaxTimeMSExpired): operation exceeded time limit"
        );
        let error = Error::store("the file is gone").with_label(UNKNOWN_TRANSACTION_COMMIT_RESULT);
        assert!(error.contains_label(UNKNOWN_TRANSACTION_COMMIT_RESULT));
        assert_eq!(error.code(), None);
    }

    #[cfg(feature = "sqlite")]
    #[test]
    fn what_the_embedded_store_does_not_run_says_what_and_links_the_docs() {
        let error = Error::from(am_docdb::Error::unsupported("stage", "$graphLookup"));
        assert!(matches!(error.kind(), ErrorKind::Unsupported(_)));
        assert_eq!(
            error.message(),
            format!("This stage needs MongoDB as the store of API Maker : $graphLookup. See {UNSUPPORTED_DOCS}")
        );
        assert_eq!(error.code(), None);
    }

    #[test]
    fn the_driver_s_error_is_kept_whole() {
        let driver = mongodb::error::Error::custom("refused");
        let error = Error::from(driver);
        assert!(error.as_mongo().is_some());
        assert_eq!(error.code(), None);
    }
}
