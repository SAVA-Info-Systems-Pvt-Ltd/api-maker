//! The routes of the Git page (`GitApi`, `GitApiCUtils`) : `POST /api/sites/git/:apiPath/<name>`.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::is_truthy;

use crate::app::{App, collection};
use crate::error::Thrown;
use crate::request::ApiRequest;

/// A route of the Git page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Name {
    /// `get-git-branch-list`
    BranchList,
    /// `commit-changes-to-branch`
    Commit,
    /// `get-git-status`
    Status,
    /// `sync-branch` : the pull.
    Sync,
    /// `create-branch`
    CreateBranch,
    /// `delete-branch`
    DeleteBranch,
    /// `revert-git-changes`
    Revert,
    /// `get-git-item-history`
    ItemHistory,
    /// `revert-git-item-to-version`
    RevertItem,
}

impl Name {
    /// The route of a request : `POST /api/sites/git/:apiPath/<name>`, with its `apiPath`.
    #[must_use]
    pub fn of_path(method: &str, path: &str) -> Option<(Self, String)> {
        if method != "POST" {
            return None;
        }
        let rest = path.strip_prefix("/api/sites/git/")?;
        let (api_path, name) = rest.split_once('/')?;
        if api_path.is_empty() || api_path.contains('/') {
            return None;
        }
        let name = match name {
            "get-git-branch-list" => Self::BranchList,
            "commit-changes-to-branch" => Self::Commit,
            "get-git-status" => Self::Status,
            "sync-branch" => Self::Sync,
            "create-branch" => Self::CreateBranch,
            "delete-branch" => Self::DeleteBranch,
            "revert-git-changes" => Self::Revert,
            "get-git-item-history" => Self::ItemHistory,
            "revert-git-item-to-version" => Self::RevertItem,
            _ => return None,
        };
        Some((name, api_path.to_owned()))
    }

    /// The name the requests of the route are counted under.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::BranchList => "POST /api/sites/git/:apiPath/get-git-branch-list",
            Self::Commit => "POST /api/sites/git/:apiPath/commit-changes-to-branch",
            Self::Status => "POST /api/sites/git/:apiPath/get-git-status",
            Self::Sync => "POST /api/sites/git/:apiPath/sync-branch",
            Self::CreateBranch => "POST /api/sites/git/:apiPath/create-branch",
            Self::DeleteBranch => "POST /api/sites/git/:apiPath/delete-branch",
            Self::Revert => "POST /api/sites/git/:apiPath/revert-git-changes",
            Self::ItemHistory => "POST /api/sites/git/:apiPath/get-git-item-history",
            Self::RevertItem => "POST /api/sites/git/:apiPath/revert-git-item-to-version",
        }
    }
}

/// `getUserFromAPIPath(apiPath, true)` : the active user of a path, from the database.
async fn user_of(app: &App, api_path: &str) -> Result<Option<Document>, Thrown> {
    let found = app
        .meta
        .database()
        .collection::<Document>(collection::USERS)
        .find_one(doc! { "apiPath": api_path, "active": true })
        .await;
    found.map_err(crate::engine::mongo::exception)
}

/// `getUserOfApiPath` of the history : the user of a path, or the error which says there is none.
async fn user_of_path(app: &App, api_path: &str) -> Result<Document, Thrown> {
    user_of(app, api_path).await?.ok_or_else(|| {
        Thrown::Errors(vec![doc! { "code": 400, "message": format!("Can not find user with apiPath '{api_path}'.") }])
    })
}

/// The `TypeError` of a user which is not there, read on the way (`user.gitUrlWithCredentials`).
fn no_user() -> Thrown {
    crate::sites::hooks::common::read_of_nothing("null", "gitUrlWithCredentials")
}

/// A value of the body, `undefined` when there is none (the `TypeError` of a body which is `null`).
fn body_value(request: &ApiRequest, key: &str) -> Result<Bson, Thrown> {
    match &request.body {
        Bson::Document(body) => Ok(body.get(key).cloned().unwrap_or(Bson::Undefined)),
        Bson::Null => Err(crate::sites::hooks::common::read_of_nothing("null", key)),
        Bson::Undefined => Err(crate::sites::hooks::common::read_of_nothing("undefined", key)),
        _ => Ok(Bson::Undefined),
    }
}

/// The marker of the errors `sync-branch` answers as it caught them : status 400, the errors as they are.
pub const RAW_400: &str = "__amRaw400";

/// What `syncBranchApi` answers for what it caught which is no list : `errors: [e]`, status 400.
fn caught(errors: Vec<Document>) -> Thrown {
    let mut errors = errors;
    if let Some(first) = errors.first_mut() {
        first.insert(RAW_400, true);
    }
    Thrown::Errors(errors)
}

/// An `Error` as JSON (`Error.prototype.toJSON` of the Node.js backend) : its stack, its message.
fn error_of(name: &str, message: &str) -> Document {
    doc! { "stack": format!("{name}: {message}"), "message": message }
}

/// `syncBranchApi` : the pull of the branch of the account, `true` when it is done, `null` without a repository.
async fn sync(app: &Arc<App>, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let mode = match &request.body {
        Bson::Document(body) => body.get("syncMode").cloned().unwrap_or(Bson::Undefined),
        Bson::Null | Bson::Undefined => {
            let nothing = if matches!(request.body, Bson::Null) { "null" } else { "undefined" };
            return Err(caught(vec![error_of(
                "TypeError",
                &format!("Cannot read properties of {nothing} (reading 'syncMode')"),
            )]));
        }
        _ => Bson::Undefined,
    };
    let mode = match mode {
        Bson::String(mode) if !mode.is_empty() => mode.to_uppercase(),
        other if is_truthy(&other) => {
            return Err(caught(vec![error_of(
                "TypeError",
                "(body.syncMode || EGitSyncMode.SYNC_ALL).toUpperCase is not a function",
            )]));
        }
        _ => "SYNC_ALL".to_owned(),
    };
    if mode != "SYNC_ALL" && mode != "SYNC_WITHOUT_SECRET" {
        return Err(caught(vec![error_of("Error", "Please provide valid syncMode.")]));
    }
    let pull_id = match &request.body {
        Bson::Document(body) => {
            body.get("pullId").filter(|id| is_truthy(id)).map(am_value::js::value::to_text).unwrap_or_default()
        }
        _ => String::new(),
    };
    let Some(user) = user_of(app, api_path).await? else {
        return Err(caught(vec![error_of(
            "TypeError",
            "Cannot read properties of null (reading 'gitUrlWithCredentials')",
        )]));
    };
    if !user.get("gitUrlWithCredentials").is_some_and(is_truthy) {
        return Ok(Bson::Null);
    }
    match super::pull::pull(app, &user, mode == "SYNC_WITHOUT_SECRET", &pull_id).await {
        Ok(done) => Ok(Bson::Boolean(done)),
        Err(super::pull::Failed::Message(message)) => Err(caught(vec![error_of("Error", &message)])),
        Err(super::pull::Failed::Errors(map)) => Err(caught(vec![map])),
        Err(super::pull::Failed::List(list)) => Err(Thrown::Errors(list)),
    }
}

/// Does what a route asks : the data of the answer, or the errors.
///
/// # Errors
///
/// What the route throws.
#[am_boxed::boxed]
pub async fn handle(app: &Arc<App>, request: &ApiRequest, name: Name, api_path: &str) -> Result<Bson, Thrown> {
    match name {
        Name::BranchList => {
            let Some(user) = user_of(app, api_path).await? else {
                return Err(Thrown::Errors(vec![
                    doc! { "code": 400, "message": format!("Can not find user with apiPath '{api_path}'.") },
                ]));
            };
            let mut list = Vec::new();
            if user.get("gitUrlWithCredentials").is_some_and(is_truthy) {
                let fresh = body_value(request, "takeFresh")?;
                let branches = super::status::branches(app, &user, is_truthy(&fresh)).await?;
                for branch in branches.get_array("remote").cloned().unwrap_or_default() {
                    list.push(Bson::Document(doc! { "name": branch.clone(), "value": branch }));
                }
            }
            Ok(Bson::Array(list))
        }
        Name::Commit => {
            let user = user_of(app, api_path).await?.ok_or_else(no_user)?;
            if !user.get("gitUrlWithCredentials").is_some_and(is_truthy) {
                return Ok(Bson::Null);
            }
            let message = body_value(request, "commitMessage")?;
            let items = body_value(request, "commitItems")?;
            // The changes picked on the Git page : the others are left out of the commit.
            let files = body_value(request, "commitFiles")?;
            super::status::commit(app, &user, &message, &items, &files).await
        }
        Name::Status => {
            let user = user_of(app, api_path).await?.ok_or_else(no_user)?;
            let status = super::status::status_of(app, &user).await?;
            Ok(Bson::Array(status.into_iter().map(Bson::Document).collect()))
        }
        Name::CreateBranch => {
            let user = user_of(app, api_path).await?.ok_or_else(no_user)?;
            if !user.get("gitUrlWithCredentials").is_some_and(is_truthy) {
                return Ok(Bson::Null);
            }
            let from = body_value(request, "from")?;
            let name = body_value(request, "name")?;
            super::status::create_branch(app, &user, &from, &name).await
        }
        Name::DeleteBranch => {
            let user = user_of(app, api_path).await?.ok_or_else(no_user)?;
            if !user.get("gitUrlWithCredentials").is_some_and(is_truthy) {
                return Ok(Bson::Null);
            }
            let name = body_value(request, "name")?;
            super::status::delete_branch(app, &user, &name).await
        }
        Name::Sync => sync(app, request, api_path).await,
        Name::Revert => super::revert::revert_changes(app, user_of(app, api_path).await?, &request.body).await,
        Name::ItemHistory => {
            let user = user_of_path(app, api_path).await?;
            let kind = body_value(request, "gitSyncType")?;
            let (id, guid, depth) =
                (body_value(request, "itemId")?, body_value(request, "guid")?, body_value(request, "depth")?);
            // One hook of a row of hooks (`hookId`) : the history of its folder.
            let hook_id = body_value(request, "hookId")?;
            Ok(Bson::Document(super::history::history(app, &user, &kind, &id, &guid, &depth, &hook_id).await?))
        }
        Name::RevertItem => {
            let user = user_of_path(app, api_path).await?;
            let kind = body_value(request, "gitSyncType")?;
            let (id, guid) = (body_value(request, "itemId")?, body_value(request, "guid")?);
            let (oid, depth) = (body_value(request, "oid")?, body_value(request, "depth")?);
            let hook_id = body_value(request, "hookId")?;
            Ok(Bson::Document(super::history::revert_to(app, &user, &kind, &id, &guid, &oid, &depth, &hook_id).await?))
        }
    }
}
