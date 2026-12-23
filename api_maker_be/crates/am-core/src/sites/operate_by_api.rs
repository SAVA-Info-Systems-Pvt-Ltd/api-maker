//! API Maker operated by another program (`POST /api/sites/root-user-settings/operate-api-maker-using-api`,
//! `OperateApiMakerUsingApi`) : admin accounts made, changed and removed, and the default secret of one changed, with
//! the communication token of the root settings (`rootUserCommunicationToken`, when `operateUsingApi` is on). Open
//! without the token of the panel : the communication token is the check.
//!
//! `{ token, operation, payload }`, or a list of them (the token of the first is the one checked) :
//! - `CREATE_ADMIN_USER` `{ user, secret }` : the account (as the panel makes one : its default group, API user…), its
//!   branch pulled without secrets with its migration scripts run, `secret` as its only secret, and a deployment
//!   hook, whose address comes back.
//! - `UPDATE_ADMIN_USER` `{ find: { apiPath }, updateData }`, `DELETE_ADMIN_USER` `{ apiPath }`,
//!   `UPDATE_SECRET` `{ apiPath, keysCode }`.
//!
//! The secrets of the payloads come plain : they are encrypted for the way, as the panel sends them, and the routes of
//! the models encrypt them for the database. Two messages of api_maker_be are corrected : an account which is not
//! there is said so (it said "User already exists"), and a change keeps the stored password (api_maker_be encrypted
//! the stored one again when none was sent). And `DELETE_ADMIN_USER` removes the account with everything it owns, as
//! the panel removes one (api_maker_be takes the account away and leaves its secrets, API users and items).

use std::sync::Arc;

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use super::generic::{Call, Operation};
use super::hooks::common;
use super::models::Model;
use crate::app::{App, collection};
use crate::consts::status;
use crate::error::Thrown;
use crate::request::ApiRequest;

/// The operations (`EAMOperation`).
const CREATE_ADMIN_USER: &str = "CREATE_ADMIN_USER";
const DELETE_ADMIN_USER: &str = "DELETE_ADMIN_USER";
const UPDATE_ADMIN_USER: &str = "UPDATE_ADMIN_USER";
const UPDATE_SECRET: &str = "UPDATE_SECRET";

/// What the API refuses : its status (the ones its documentation names) and its message.
fn refused_with(code: i32, message: impl Into<String>) -> Thrown {
    Thrown::Errors(vec![doc! { "code": code, "message": message.into() }])
}

/// What fails while an operation runs.
fn refused(message: impl Into<String>) -> Thrown {
    Thrown::exception(message.into())
}

/// Does what the body asks : the answer of each operation, a list for a list.
///
/// # Errors
///
/// A body which is not valid, the feature off, a wrong token, an operation which fails.
pub async fn handle(app: &Arc<App>, request: &ApiRequest) -> Result<Bson, Thrown> {
    let body = &request.body;
    if !is_truthy(body) {
        return Ok(Bson::String(super::NOTHING.to_owned()));
    }
    crate::validation::validate("OperateApiMakerUsingApi", body, true).map_err(Thrown::validation)?;
    let settings = app.find_one(collection::ROOT_USER_SETTINGS, doc! { "active": true }).await?.unwrap_or_default();
    if !settings.get("operateUsingApi").is_some_and(is_truthy) {
        return Err(refused_with(status::FORBIDDEN, "Operate using API feature is not enabled."));
    }
    let stored = settings.get("rootUserCommunicationToken").filter(|token| is_truthy(token)).map(to_text);
    let Some(stored) = stored else {
        return Err(refused_with(status::FORBIDDEN, "Please set communication token from root user settings."));
    };
    let token = am_crypto::fixed_iv::decrypt(&stored, &app.settings.am.pass_db_encrypt_decrypt).unwrap_or_default();
    let sent = match body {
        Bson::Array(items) => {
            items.first().and_then(Bson::as_document).and_then(|first| first.get("token")).map(to_text)
        }
        Bson::Document(one) => one.get("token").map(to_text),
        _ => None,
    };
    if token.is_empty() || sent.as_deref() != Some(token.as_str()) {
        return Err(refused_with(status::UNAUTHORIZED, "Unauthorized. Invalid communication token."));
    }
    match body {
        Bson::Array(items) => {
            let mut answers = Vec::with_capacity(items.len());
            for item in items {
                answers.push(operation(app, item.as_document().cloned().unwrap_or_default()).await?);
            }
            Ok(Bson::Array(answers))
        }
        other => operation(app, other.as_document().cloned().unwrap_or_default()).await,
    }
}

/// One operation (`operationController`).
async fn operation(app: &Arc<App>, item: Document) -> Result<Bson, Thrown> {
    let payload = item.get_document("payload").cloned().unwrap_or_default();
    match item.get_str("operation").unwrap_or_default() {
        // Making an account (its person, its secret, its first pull) is a future of 17 KB : on the heap by itself.
        CREATE_ADMIN_USER => crate::boxed(create_admin(app, &payload)).await,
        DELETE_ADMIN_USER => delete_admin(app, &payload).await,
        UPDATE_ADMIN_USER => {
            let find = payload.get_document("find").cloned().unwrap_or_default();
            let changes = payload.get_document("updateData").cloned().unwrap_or_default();
            update_admin(app, &find, changes).await
        }
        UPDATE_SECRET => update_secret(app, &payload).await,
        _ => Ok(Bson::Undefined),
    }
}

/// A secret encrypted for the way, as the panel sends it : the routes of the models take it from there.
fn for_the_way(app: &App, plain: &str) -> Result<String, Thrown> {
    super::for_the_panel(app, false, plain)
}

/// The active account of an API path.
async fn account(app: &App, api_path: &Bson) -> Result<Option<Arc<Document>>, Thrown> {
    // A path is a text : anything else would be a condition for the database, and names no account.
    match api_path {
        Bson::String(api_path) => app.account_of_path(api_path).await,
        _ => Ok(None),
    }
}

/// Runs a route of a model for API Maker itself.
async fn internal(
    app: &Arc<App>,
    model: Model,
    operation: Operation,
    id: Option<String>,
    body: Document,
) -> Result<Bson, Thrown> {
    let mut call = Call::internal(model, operation, Bson::Document(body));
    call.id = id;
    common::internal(app, call).await
}

/// What a saved account says of itself, without its secrets.
fn without_secrets(saved: Bson) -> Bson {
    match saved {
        Bson::Document(mut user) => {
            user.remove("password");
            user.remove("gitUrlWithCredentials");
            Bson::Document(user)
        }
        other => other,
    }
}

/// `createAdminUser`.
async fn create_admin(app: &Arc<App>, payload: &Document) -> Result<Bson, Thrown> {
    let mut user = payload.get_document("user").cloned().unwrap_or_default();
    let mut secret = payload.get_document("secret").cloned().unwrap_or_default();
    let user_id = ObjectId::new().to_hex();
    user.insert("_id", user_id.as_str());
    user.insert("userType", "ADMIN");
    user.insert("active", true);
    secret.insert("_id", ObjectId::new().to_hex());
    secret.insert("user", user_id.as_str());
    secret.insert("isDefault", true);
    crate::validation::validate("OperateApiMakerUsingApi_MongooseUsers", &Bson::Document(user.clone()), false)
        .map_err(Thrown::validation)?;
    crate::validation::validate("MongooseSecrets", &Bson::Document(secret.clone()), false)
        .map_err(Thrown::validation)?;
    let api_path = user.get("apiPath").cloned().unwrap_or(Bson::Undefined);
    if account(app, &api_path).await?.is_some() {
        return Err(refused_with(
            status::BAD_REQUEST,
            format!("User already exists with apiPath : '{}'", to_text(&api_path)),
        ));
    }
    let (hook_url, hook_token, hook_secret) = (super::random_text(32), super::random_text(32), super::random_text(32));
    // Only what was sent : an empty git address would be one to clone.
    for field in ["gitUrlWithCredentials", "password"] {
        if let Some(plain) = user.get(field).filter(|value| is_truthy(value)).map(to_text) {
            user.insert(field, for_the_way(app, &plain)?);
        }
    }
    if let Some(keys) = secret.get("keysCode").filter(|value| is_truthy(value)).map(to_text) {
        secret.insert("keysCode", for_the_way(app, &keys)?);
    }
    let created = internal(app, Model::Users, Operation::Create, None, user).await?;
    let user = account(app, &api_path)
        .await?
        .ok_or_else(|| refused(format!("Unable to find the user of apiPath '{}' just made.", to_text(&api_path))))?;
    // Its branch, without the secrets of the branch, and its migration scripts.
    let mut migration_errors = Vec::new();
    let pulled = if user.get("gitUrlWithCredentials").is_some_and(is_truthy) {
        let done = crate::git::pull::pull(app, &user, true, "").await.map_err(|failed| match failed {
            crate::git::pull::Failed::Message(message) => refused(message),
            crate::git::pull::Failed::Errors(map) => Thrown::Errors(vec![map]),
            crate::git::pull::Failed::List(list) => Thrown::Errors(list),
        })?;
        let id = user.get_object_id("_id").map_err(|_| refused("The account has no id."))?;
        super::deploy::run_pending_migrations(app, id, &mut migration_errors).await?;
        Bson::Boolean(done)
    } else {
        Bson::Null
    };
    if !migration_errors.is_empty() {
        tracing::warn!(?migration_errors, "migration scripts of an account made by API failed");
    }
    // Its secret replaces the default one the account was made with.
    let owner = user.get("_id").cloned().unwrap_or(Bson::Undefined);
    let secrets = super::generic::documents(app, Model::Secrets).await;
    secrets.delete_many(doc! { "user": owner.clone() }).await.map_err(|error| Thrown::exception(error.to_string()))?;
    super::generic::written(app, Model::Secrets).await;
    let secret_saved =
        internal(app, Model::Secrets, Operation::Create, None, secret).await.is_ok_and(|saved| is_truthy(&saved));
    // A deployment hook for it.
    let hook = doc! {
        "hookUrl": hook_url.as_str(),
        "hookAccessToken": hook_token.as_str(),
        "hookSecret": for_the_way(app, &hook_secret)?,
        "active": true,
        // As JSON carries it : the route of the model checks it is a text.
        "user": to_text(&owner),
        "allowedIPs": [],
    };
    if let Err(thrown) = internal(app, Model::DeploymentHooks, Operation::Create, None, hook).await {
        tracing::warn!(?thrown, "the deployment hook of an account made by API could not be saved");
    }
    let branch = user
        .get("gitBranch")
        .filter(|branch| is_truthy(branch))
        .map_or_else(|| "DEPLOY_FROM_BRANCH".to_owned(), to_text);
    let address = format!(
        "{}/api/sites/deploy/{}/{hook_url}?token={hook_token}&secret={hook_secret}&branch={branch}",
        app.settings.am.be_host_port,
        to_text(&api_path),
    );
    Ok(Bson::Document(doc! {
        "userResponse": without_secrets(created),
        "gitPullResponse": pulled,
        "secretSaveResponse": secret_saved,
        "deploymentHookResponse": {
            "hookUrl": hook_url,
            "hookAccessToken": hook_token,
            "hookSecret": hook_secret,
            "deploymentUrl": address,
        },
    }))
}

/// `updateAdminUser` : the fields sent change, the others stay.
async fn update_admin(app: &Arc<App>, find: &Document, mut changes: Document) -> Result<Bson, Thrown> {
    let api_path = find.get("apiPath").cloned().unwrap_or(Bson::Undefined);
    let Some(existing) = account(app, &api_path).await? else {
        return Err(refused_with(status::NOT_FOUND, format!("User not found with apiPath : '{}'", to_text(&api_path))));
    };
    // The account as it would be, checked as a whole.
    let mut merged = Document::clone(&existing);
    merged.extend(changes.clone());
    crate::validation::validate("OperateApiMakerUsingApi_MongooseUsers", &Bson::Document(merged), false)
        .map_err(Thrown::validation)?;
    for field in ["gitUrlWithCredentials", "password"] {
        if let Some(plain) = changes.get(field).filter(|value| is_truthy(value)).map(to_text) {
            changes.insert(field, for_the_way(app, &plain)?);
        }
    }
    let id = existing.get("_id").map(to_text);
    let saved = internal(app, Model::Users, Operation::Change, id, changes).await?;
    Ok(without_secrets(saved))
}

/// `deleteAdminUser` : the account removed through the route of the people, whose steps take everything it owns
/// with it : its developers and what they own, its secrets, API users and items in every model, its logs, its
/// sandboxes, its counters and what is kept for it. `false` when no active account has the path.
async fn delete_admin(app: &Arc<App>, payload: &Document) -> Result<Bson, Thrown> {
    let api_path = payload
        .get("apiPath")
        .filter(|path| is_truthy(path))
        .cloned()
        .ok_or_else(|| refused_with(status::BAD_REQUEST, "Please provide apiPath to remove user"))?;
    // From the database itself : an account another server removed a moment ago is not removed twice.
    let users = super::generic::documents(app, Model::Users).await;
    let kept = users
        .find_one(doc! { "apiPath": api_path, "active": true })
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    let Some(id) = kept.as_ref().and_then(|kept| kept.get("_id")).map(to_text) else { return Ok(Bson::Boolean(false)) };
    let removed = internal(app, Model::Users, Operation::Remove, Some(id), Document::new()).await?;
    Ok(Bson::Boolean(is_truthy(&removed)))
}

/// `updateSecret` : the code of the default secret of an account.
async fn update_secret(app: &Arc<App>, payload: &Document) -> Result<Bson, Thrown> {
    let api_path = payload.get("apiPath").cloned().unwrap_or(Bson::Undefined);
    let Some(user) = account(app, &api_path).await? else {
        return Err(refused_with(status::NOT_FOUND, format!("User not found with apiPath : '{}'", to_text(&api_path))));
    };
    let owner = user.get("_id").cloned().unwrap_or(Bson::Undefined);
    let secret = app
        .find_one(collection::SECRETS, doc! { "user": owner, "active": true, "isDefault": true })
        .await?
        .ok_or_else(|| refused_with(status::NOT_FOUND, "Default secret not found in the system"))?;
    let keys = payload.get("keysCode").map(to_text).unwrap_or_default();
    let changes = doc! { "keysCode": for_the_way(app, &keys)? };
    let saved = internal(app, Model::Secrets, Operation::Change, secret.get("_id").map(to_text), changes).await?;
    Ok(Bson::Boolean(is_truthy(&saved)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_accounts_are_answered_without_their_secrets() {
        let saved =
            without_secrets(Bson::Document(doc! { "apiPath": "acme", "password": "x", "gitUrlWithCredentials": "y" }));
        assert_eq!(saved, Bson::Document(doc! { "apiPath": "acme" }));
        assert_eq!(without_secrets(Bson::Null), Bson::Null);
    }

    #[test]
    fn the_body_is_checked_by_the_schema_of_api_maker() {
        let wrong =
            |body: Bson| crate::validation::validate("OperateApiMakerUsingApi", &body, true).expect_err("refused");
        assert!(
            wrong(Bson::Document(doc! { "operation": "CREATE_ADMIN_USER" }))
                .iter()
                .any(|message| message.contains("token"))
        );
        assert!(
            wrong(Bson::Document(doc! { "token": "short", "operation": "CREATE_ADMIN_USER" }))
                .iter()
                .any(|message| message.contains("48"))
        );
        let token = "t".repeat(48);
        assert!(
            wrong(Bson::Document(doc! { "token": token.as_str(), "operation": "FORMAT_DISK" }))
                .iter()
                .any(|message| message.contains("operation"))
        );
        assert!(
            wrong(Bson::Document(doc! { "token": token.as_str(), "operation": "DELETE_ADMIN_USER", "more": 1 }))
                .iter()
                .any(|message| message.contains("additional"))
        );
        let fine = Bson::Array(vec![Bson::Document(
            doc! { "token": token.as_str(), "operation": "UPDATE_SECRET", "payload": {} },
        )]);
        assert!(crate::validation::validate("OperateApiMakerUsingApi", &fine, true).is_ok());
    }
}
