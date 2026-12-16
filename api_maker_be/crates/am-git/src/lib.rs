//! The git of API Maker : what the Node.js backend does with isomorphic-git (1.25.3), in memory.
//!
//! A repository of an account is cloned over smart HTTP (protocol version 1, `git-upload-pack`) into an
//! [`Repo`] which holds its objects; the files of a commit are read from it, new blobs, trees and commits are
//! written into it, and a branch is pushed back (`git-receive-pack`) with a pack of the objects the remote does
//! not have. The HTTP requests go through a [`Http`] the caller gives, so the transport (TLS, timeouts) is the
//! caller's.
//!
//! What a remote answers is read as isomorphic-git reads it, and what goes wrong is said in its words (the
//! Node.js backend answers its messages) : `HTTP Error: 401 Unauthorized`, `Could not find main.`.

pub mod object;
pub mod oid;
pub mod pack;
pub mod pkt;
pub mod remote;
pub mod repo;

pub use object::{Commit, Kind, Person, TreeEntry};
pub use oid::Oid;
pub use remote::{Discovered, Fetched, Http, PushResult, Remote, Request, Response};
pub use repo::{MOST_FOLDERS, Repo};

/// What can go wrong, with the messages of isomorphic-git.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The remote answered with a status which is no success (`HttpError`).
    #[error("HTTP Error: {status} {status_text}")]
    Http {
        /// The status of the answer.
        status: u16,
        /// The text of the status.
        status_text: String,
        /// The body of the answer.
        body: String,
    },
    /// A ref, an object or a file is not there (`NotFoundError`).
    #[error("Could not find {0}.")]
    NotFound(String),
    /// The remote answered what is no smart HTTP (`SmartHttpError`).
    #[error(
        "Remote did not reply using the \"smart\" HTTP protocol. Expected \"001e# service=git-upload-pack\" but received: {0}"
    )]
    SmartHttp(String),
    /// The remote answered nothing (`EmptyServerResponseError`).
    #[error("Empty response from git server.")]
    EmptyResponse,
    /// The remote does not do what is asked (`RemoteCapabilityError`).
    #[error("Remote does not support the \"{capability}\" so the \"{parameter}\" parameter cannot be used.")]
    RemoteCapability {
        /// What the remote does not do.
        capability: String,
        /// What asked for it.
        parameter: String,
    },
    /// What the remote sent could not be read (`ParseError` and the errors of a pack).
    #[error("Expected \"{expected}\" but received \"{received}\".")]
    Parse {
        /// What was expected.
        expected: String,
        /// What came.
        received: String,
    },
    /// A pack or an object is not what git writes.
    #[error("{0}")]
    Corrupt(String),
    /// The remote said why it failed, on the side band of errors.
    #[error("{0}")]
    Remote(String),
    /// The transport failed : the address, the connection, TLS, the time.
    #[error("{0}")]
    Transport(String),
    /// A push which is no fast-forward (`PushRejectedError`).
    #[error("Push rejected because it was not a simple fast-forward. Use \"force: true\" to override.")]
    NotFastForward,
    /// The remote refused to update a ref (`GitPushError`).
    #[error("One or more branches were not updated: {0}")]
    Push(String),
}

/// What the functions of this crate give.
pub type Result<T> = std::result::Result<T, Error>;
