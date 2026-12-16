//! The repository of an account, cloned into memory (`GitUtils.getFileSystemOfGit`) : its objects, and its files
//! checked out into a [`MemFs`] under [`REPO`].

use std::time::Duration;

use bson::{Bson, Document, doc};

use am_git::{Remote, Repo};

use super::kinds::REPO;
use super::memfs::{MemFs, join};
use crate::error::Thrown;

/// How long one request to a remote may take. isomorphic-git waits as long as it takes; a remote which never
/// answers would hold the request of the panel for ever.
const TIMEOUT: Duration = Duration::from_secs(600);
/// The largest answer of a remote, a pack of a whole repository.
const MOST: usize = 2 * 1024 * 1024 * 1024;

/// The HTTP of isomorphic-git (`isomorphic-git/http/node`, `simple-get`).
#[derive(Debug, Clone, Copy, Default)]
pub struct GitHttp;

impl am_git::Http for GitHttp {
    async fn send(&self, request: am_git::Request) -> Result<am_git::Response, String> {
        let asked = crate::fetch::Asked {
            method: request.method.to_owned(),
            url: request.url,
            headers: request.headers,
            body: request.body,
        };
        let answered = crate::fetch::request(asked, TIMEOUT, MOST).await?;
        Ok(am_git::Response {
            status: answered.status,
            status_text: answered.status_text,
            headers: answered.headers,
            body: answered.body,
        })
    }
}

/// A clone : the remote, its objects and its files.
#[derive(Debug, Clone)]
pub struct Clone {
    /// Where it was cloned from.
    pub remote: Remote,
    /// The objects and the branch.
    pub repo: Repo,
    /// The files of the branch under [`REPO`] (none when it was not checked out).
    pub fs: MemFs,
}

/// The address of the repository of a user with its credentials (`setGitCredentialsDecrypted`), `None` when the
/// user has none.
#[must_use]
pub fn url_of(user: &Document, db_secret: &str) -> Option<String> {
    if let Some(Bson::String(url)) =
        user.get("gitUrlWithCredentialsDecrypted").filter(|url| am_value::js::value::is_truthy(url))
    {
        return Some(url.clone());
    }
    let Some(Bson::String(stored)) =
        user.get("gitUrlWithCredentials").filter(|url| am_value::js::value::is_truthy(url))
    else {
        return None;
    };
    Some(am_crypto::fixed_iv::decrypt(stored, db_secret).unwrap_or_default())
}

/// Clones a branch (`getFileSystemOfGit`), `depth` commits deep, its files checked out unless `no_checkout`.
/// `branch` `None` takes what the remote's `HEAD` is.
///
/// # Errors
///
/// Every error of the clone, as the Node.js backend throws it : `Invalid git url provided.` with what went wrong
/// as `systemMessage`.
pub async fn clone(url: Option<&str>, branch: Option<&str>, no_checkout: bool, depth: u32) -> Result<Clone, Thrown> {
    let started = std::time::Instant::now();
    let Some(url) = url else {
        return Err(missing_url());
    };
    let remote = Remote::of(url);
    let repo = am_git::remote::clone(&GitHttp, &remote, branch, Some(depth))
        .await
        .map_err(|error| invalid_git(&error, "git.clone"))?;
    let mut fs = MemFs::new();
    fs.mkdir_all(REPO);
    if !no_checkout {
        let files = repo.head_files().map_err(|error| invalid_url(&error.to_string()))?;
        for (path, entry) in files {
            let content = repo.blob(&entry.oid).map_err(|error| invalid_url(&error.to_string()))?;
            fs.write(&join(&[REPO, &path]), content.to_vec());
        }
    }
    tracing::info!(
        "[GIT] : [{}ms] : Repository is cloned{}{}.",
        started.elapsed().as_millis(),
        branch.map(|branch| format!(" for the branch '{branch}'")).unwrap_or_default(),
        if depth > 1 { format!(" with the last {depth} commit(s)") } else { String::new() }
    );
    Ok(Clone { remote, repo, fs })
}

/// The error of a clone which failed (`Invalid git url provided.`).
pub(crate) fn invalid_url(message: &str) -> Thrown {
    invalid_with(message, None)
}

/// The error of a call of git which failed (`Invalid git url provided.`), with the error isomorphic-git threw as
/// its `value` (`BaseError.toJSON` : code, data, caller, message, stack).
pub(crate) fn invalid_git(error: &am_git::Error, caller: &str) -> Thrown {
    invalid_with(&error.to_string(), Some(error_json(error, caller)))
}

/// The `MissingParameterError` of a clone without an address.
fn missing_url() -> Thrown {
    let message = "The function requires a \"url\" parameter but none was provided.";
    let value = doc! {
        "code": "MissingParameterError",
        "data": { "parameter": "url" },
        "caller": "git.clone",
        "message": message,
        "stack": format!("MissingParameterError: {message}"),
    };
    invalid_with(message, Some(value))
}

fn invalid_with(message: &str, value: Option<Document>) -> Thrown {
    let mut error = doc! {
        "code": 400,
        "message": "Invalid git url provided.",
        "systemMessage": message,
        "action": "Please provide valid git url.",
    };
    if let Some(value) = value {
        error.insert("value", value);
    }
    Thrown::Errors(vec![error])
}

/// An error of git as isomorphic-git writes its own as JSON; one of the transport as Node.js writes an `Error`.
fn error_json(error: &am_git::Error, caller: &str) -> Document {
    use am_git::Error;
    let message = error.to_string();
    let (code, data) = match error {
        Error::Http { status, status_text, body } => {
            ("HttpError", doc! { "statusCode": i32::from(*status), "statusMessage": status_text, "response": body })
        }
        Error::NotFound(what) => ("NotFoundError", doc! { "what": what }),
        Error::SmartHttp(preview) => ("SmartHttpError", doc! { "preview": preview, "response": preview }),
        Error::EmptyResponse => ("EmptyServerResponseError", Document::new()),
        Error::RemoteCapability { capability, parameter } => {
            ("RemoteCapabilityError", doc! { "capability": capability, "parameter": parameter })
        }
        Error::Parse { expected, received } => ("ParseError", doc! { "expected": expected, "actual": received }),
        Error::NotFastForward => ("PushRejectedError", doc! { "reason": "not-fast-forward" }),
        Error::Push(_) => ("GitPushError", Document::new()),
        Error::Corrupt(_) | Error::Remote(_) | Error::Transport(_) => {
            return doc! { "stack": format!("Error: {message}"), "message": message, "caller": caller };
        }
    };
    doc! { "code": code, "data": data, "caller": caller, "message": message.as_str(), "stack": format!("{code}: {message}") }
}
