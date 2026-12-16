//! The deployment hook of an account (`GET|POST /api/sites/deploy/:apiPath/:deploymentURL`,
//! `InstancesMUtils.deployUserCode`) : what a pipeline or a Git host calls, with the token and the secret of a hook the
//! account made (`am_deployment_hooks`, kept on the page CI/CD Integration). Open without the token of the panel.
//!
//! A hook pulls the branch of the API Maker project into the server : the one repository of the account, the one its
//! Git settings name (`gitUrlWithCredentials`, `gitBranch`).
//!
//! `?token=…&secret=…[&branch=…][&syncMode=SYNC_ALL|SYNC_WITHOUT_SECRET][&runMigrationScripts=false]` : the branch is
//! pulled (`gitPullAndSyncBranch`), then the migration scripts which did not run on this server yet run, unless
//! `runMigrationScripts=false`. The address the hook was called from is kept (the last 100, the page lists them), and a
//! hook which names addresses is refused from any other.
//!
//! A Git host proves the secret its own way instead of `secret` in the address ([`crate::git::webhooks::proof`]) : the
//! signature of the body (GitHub, Gitea, Forgejo, Gogs, Bitbucket), the token of GitLab, a basic authorization (Azure
//! DevOps). Its body says which branch was pushed : a push of another branch than the one the hook follows, a tag, a
//! ping, any other event, is answered with what was not done (`skipped`), and nothing happens.
//!
//! The address is the one of the caller, or, when the caller is the reverse proxy of the server (an address of the
//! machine itself), the last one of `X-Forwarded-For` : the address the proxy saw. api_maker_be compares the address
//! of the socket only, which behind the proxy is always the one of the machine.

use std::sync::Arc;

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use crate::app::{App, collection};
use crate::error::Thrown;
use crate::git::webhooks::{self as triggers, Event, Proof};
use crate::request::ApiRequest;

/// How many addresses of callers are kept (`STORE_MAXIMUM_ENTRIES`) : the set starts again when it is full.
const MOST_HITS: usize = 100;
/// The default of the field of the branch of the page of the hooks (`DEPLOY_FROM_BRANCH`) : the branch of the
/// account.
const BRANCH_OF_ACCOUNT: &str = "DEPLOY_FROM_BRANCH";
/// What a call without its credentials is answered.
const NO_CREDENTIALS: &str = "Please provide valid credentials for deployment hook.";

/// Whether the headers of a call try to prove a secret the way a Git host does.
fn tries_a_proof(request: &ApiRequest) -> bool {
    [
        "x-hub-signature-256",
        "x-hub-signature",
        "x-gitea-signature",
        "x-forgejo-signature",
        "x-gogs-signature",
        "x-gitlab-token",
        "x-am-secret",
        "authorization",
    ]
    .iter()
    .any(|name| request.header(name).is_some_and(|value| !value.trim().is_empty()))
}

/// Pulls what the hook follows : `{ gitPullStatus, migrationErrors }`, or what was not done (`skipped`).
///
/// # Errors
///
/// What the Node.js backend throws before it looks for the hook (missing credentials, an unknown account, a wrong
/// `syncMode`) reaches the error handler of the server; what fails after is answered as errors, without a stack.
pub async fn handle(app: &Arc<App>, request: &ApiRequest) -> Result<Bson, Thrown> {
    let query = request.query.as_document().cloned().unwrap_or_default();
    let text = |name: &str| query.get(name).filter(|value| is_truthy(value)).map(to_text);
    let (secret, token) = (text("secret"), text("token"));
    let hook_url = request.param("deploymentURL").unwrap_or_default().to_owned();
    let Some(token) = token else { return Err(Thrown::exception(NO_CREDENTIALS)) };
    if hook_url.is_empty() || (secret.is_none() && !tries_a_proof(request)) {
        return Err(Thrown::exception(NO_CREDENTIALS));
    }
    let api_path = request.param("apiPath").unwrap_or_default();
    let Some(user) = app.account_of_path(api_path).await? else {
        return Err(Thrown::exception(format!("Invalid user path '{api_path}' provided.")));
    };
    let mode = text("syncMode").unwrap_or_else(|| "SYNC_ALL".to_owned()).to_uppercase();
    if mode != "SYNC_ALL" && mode != "SYNC_WITHOUT_SECRET" {
        return Err(Thrown::exception(
            "Please provide valid value of 'syncMode' parameter. Valid values are [SYNC_ALL, SYNC_WITHOUT_SECRET]",
        ));
    }
    let call = Call {
        hook_url,
        token,
        secret,
        caller: caller_address(request),
        branch: text("branch").filter(|branch| branch != BRANCH_OF_ACCOUNT),
        without_secrets: mode == "SYNC_WITHOUT_SECRET",
        run_migrations: text("runMigrationScripts").as_deref() != Some("false"),
        event: triggers::event_of(&request.headers, &triggers::body_of(&request.body)),
    };
    let raw = request.internals.raw_body.as_deref();
    deploy(app, &user, &call, &request.headers, raw).await.map_err(Thrown::Errors)
}

/// What a call of a hook asks.
#[derive(Debug, Clone)]
struct Call {
    hook_url: String,
    token: String,
    /// The secret written in the address, when it is.
    secret: Option<String>,
    caller: String,
    /// The branch the address names.
    branch: Option<String>,
    without_secrets: bool,
    run_migrations: bool,
    /// What the body says : a push of a Git host, or nothing.
    event: Event,
}

/// The hook checked, the address kept, then the pull.
async fn deploy(
    app: &Arc<App>,
    user: &Document,
    call: &Call,
    headers: &Document,
    raw: Option<&[u8]>,
) -> Result<Bson, Vec<Document>> {
    let failed = |message: String| vec![doc! { "message": message }];
    let user_id = user.get_object_id("_id").map_err(|_| failed("The account has no id.".to_owned()))?;
    let filter = doc! { "hookUrl": &call.hook_url, "hookAccessToken": &call.token, "user": user_id };
    let hook = app.find_one(collection::DEPLOYMENT_HOOKS, filter).await.map_err(|error| failed(message_of(error)))?;
    let hook = hook.ok_or_else(|| failed("Unable to find deployment hook.".to_owned()))?;
    let stored = hook.get_str("hookSecret").unwrap_or_default();
    let plain = am_crypto::fixed_iv::decrypt(stored, &app.settings.am.pass_db_encrypt_decrypt).unwrap_or_default();
    let proven = match &call.secret {
        Some(secret) => !plain.is_empty() && plain == *secret,
        None => triggers::proof(headers, raw, &plain) == Proof::Matches,
    };
    if plain.is_empty() || !proven {
        return Err(failed("Invalid credentials provided for deployment hook.".to_owned()));
    }
    if call.caller.is_empty() {
        return Err(failed("Unable to find IP address of deployment hook request.".to_owned()));
    }
    keep_hit(app, user_id, &call.caller).await;
    let allowed: Vec<String> = hook
        .get_array("allowedIPs")
        .into_iter()
        .flatten()
        .filter_map(Bson::as_document)
        .filter_map(|allowed| allowed.get("hookAllowedIP").filter(|address| is_truthy(address)).map(to_text))
        .collect();
    if !allowed.is_empty() && !allowed.iter().any(|address| same_address(address, &call.caller)) {
        return Err(failed(format!(
            "You are not allowed to perform deployment. Request came from IP : {}",
            call.caller
        )));
    }
    let target = call.branch.clone().or_else(|| user.get_str("gitBranch").ok().map(str::to_owned)).unwrap_or_default();
    if let Some(words) = call.event.nothing_to_do(&target) {
        return Ok(Bson::Document(doc! { "skipped": words }));
    }
    pull_project(app, user, call.branch.clone(), call.without_secrets, call.run_migrations).await
}

/// Pulls the branch of the API Maker project of an account into the installation (`branch` : another one than the
/// branch of the account), then runs the migration scripts which did not run here yet when asked :
/// `{ gitPullStatus, migrationErrors }`.
///
/// # Errors
///
/// What the pull or the scripts threw, as errors without stacks.
async fn pull_project(
    app: &Arc<App>,
    user: &Document,
    branch: Option<String>,
    without_secrets: bool,
    run_migrations: bool,
) -> Result<Bson, Vec<Document>> {
    let failed = |message: String| vec![doc! { "message": message }];
    let user_id = user.get_object_id("_id").map_err(|_| failed("The account has no id.".to_owned()))?;
    if !user.get("gitUrlWithCredentials").is_some_and(is_truthy) {
        return Err(failed("Please provide git credentials in user profile.".to_owned()));
    }
    let mut user = user.clone();
    if let Some(branch) = branch {
        user.insert("gitBranch", branch);
    }
    if !user.get("gitBranch").is_some_and(is_truthy) {
        return Err(failed("Please provide branch in query parameters".to_owned()));
    }
    // What the pull throws is answered as api_maker_be answers it : an `Error` as its message, the errors of the
    // items by their kinds as one error, a list as it is; without stacks.
    let pulled = match crate::git::pull::pull(app, &user, without_secrets, "").await {
        Ok(done) => done,
        Err(crate::git::pull::Failed::Message(message)) => return Err(failed(message)),
        Err(crate::git::pull::Failed::Errors(map)) => return Err(vec![map]),
        Err(crate::git::pull::Failed::List(list)) => return Err(without_stacks(list)),
    };
    let mut migration_errors = Vec::new();
    if run_migrations {
        run_pending_migrations(app, user_id, &mut migration_errors).await.map_err(|thrown| match thrown {
            Thrown::Errors(errors) => without_stacks(errors),
            other => failed(message_of(other)),
        })?;
    }
    Ok(Bson::Document(doc! {
        "gitPullStatus": pulled,
        "migrationErrors": migration_errors.into_iter().map(Bson::Document).collect::<Vec<_>>(),
    }))
}

/// The migration scripts of the account which did not run on this server yet, in their order
/// (`executeDataMigrationScriptInternal(user, null, errors)`).
pub(crate) async fn run_pending_migrations(
    app: &Arc<App>,
    user_id: ObjectId,
    errors: &mut Vec<Document>,
) -> Result<(), Thrown> {
    // Read again : the pull may have changed what ran (the script of Index Maker).
    let user = app.find_one(collection::USERS, doc! { "_id": user_id }).await?.unwrap_or_default();
    let executed = user.get_document("executedMigrationScripts").cloned().unwrap_or_default();
    let scripts = app.find(collection::DATABASE_MIGRATIONS, doc! { "user": user_id, "active": true }).await?;
    let mut pending: Vec<(f64, ObjectId)> = scripts
        .iter()
        .filter(|script| !executed.get(script.get_str("name").unwrap_or_default()).is_some_and(is_truthy))
        .filter_map(|script| {
            Some((script.get("order").map_or(0.0, am_value::js::value::to_number), script.get_object_id("_id").ok()?))
        })
        .collect();
    pending.sort_by(|a, b| a.0.total_cmp(&b.0));
    let ids: Vec<ObjectId> = pending.into_iter().map(|(_, id)| id).collect();
    if ids.is_empty() {
        return Ok(());
    }
    crate::migrations::run_migration_scripts(app, &ids, errors).await
}

/// The message of what was thrown.
fn message_of(thrown: Thrown) -> String {
    match thrown {
        Thrown::Errors(errors) => {
            errors.first().and_then(|error| error.get("message")).map_or_else(String::new, to_text)
        }
        Thrown::Exception(exception) => exception.message,
        Thrown::NotDone(what) => what.to_owned(),
    }
}

/// Errors without their stacks (`delete err.stack`).
fn without_stacks(mut errors: Vec<Document>) -> Vec<Document> {
    for error in &mut errors {
        error.remove("stack");
    }
    errors
}

/// Keeps the address of a call of the hook (`setValueInRedisSet` with a limit) : `address____time`.
async fn keep_hit(app: &App, user_id: ObjectId, caller: &str) {
    let key = format!("{}:{}:deployment-hook-ips", crate::kv::TEMP_INTERNAL, user_id.to_hex());
    if crate::kv::members(app, &key).await.len() >= MOST_HITS {
        crate::kv::remove(app, &[key.as_str()]).await;
    }
    let time = bson::DateTime::now().try_to_rfc3339_string().unwrap_or_default();
    crate::kv::add_member(app, &key, &format!("{caller}____{time}")).await;
}

/// The address of the caller : the one of the socket, or the last one of `X-Forwarded-For` when the socket is the
/// reverse proxy of the machine.
pub(crate) fn caller_address(request: &ApiRequest) -> String {
    let socket = request.remote_ip.as_str();
    if is_loopback(socket)
        && let Some(forwarded) = request.header("x-forwarded-for")
        && let Some(last) = forwarded.rsplit(',').map(str::trim).find(|address| !address.is_empty())
    {
        return last.to_owned();
    }
    socket.to_owned()
}

fn is_loopback(address: &str) -> bool {
    plain_address(address).parse::<std::net::IpAddr>().is_ok_and(|address| address.is_loopback())
}

/// An address of IPv4 written as one of IPv6 (`::ffff:1.2.3.4`, what Node.js gives) is the address of IPv4.
fn plain_address(address: &str) -> &str {
    address.strip_prefix("::ffff:").unwrap_or(address)
}

/// Whether an allowed address is the one of the caller, written either way.
pub(crate) fn same_address(allowed: &str, caller: &str) -> bool {
    plain_address(allowed.trim()) == plain_address(caller)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(remote: &str, forwarded: Option<&str>) -> ApiRequest {
        let mut request = ApiRequest { remote_ip: remote.to_owned(), ..ApiRequest::default() };
        if let Some(forwarded) = forwarded {
            request.headers.insert("x-forwarded-for", forwarded);
        }
        request
    }

    #[test]
    fn the_caller_is_the_socket_unless_it_is_the_proxy_of_the_machine() {
        assert_eq!(caller_address(&request("203.0.113.9", Some("10.0.0.1"))), "203.0.113.9");
        assert_eq!(caller_address(&request("127.0.0.1", Some("198.51.100.4"))), "198.51.100.4");
        // A client may send its own header : the proxy adds what it saw last.
        assert_eq!(caller_address(&request("127.0.0.1", Some("1.1.1.1, 198.51.100.4"))), "198.51.100.4");
        assert_eq!(caller_address(&request("::1", Some("2001:db8::7"))), "2001:db8::7");
        assert_eq!(caller_address(&request("::ffff:127.0.0.1", Some("198.51.100.4"))), "198.51.100.4");
        assert_eq!(caller_address(&request("127.0.0.1", None)), "127.0.0.1");
        assert_eq!(caller_address(&request("127.0.0.1", Some(" , "))), "127.0.0.1");
    }

    #[test]
    fn allowed_addresses_match_written_either_way() {
        assert!(same_address("198.51.100.4", "::ffff:198.51.100.4"));
        assert!(same_address("::ffff:198.51.100.4", "198.51.100.4"));
        assert!(same_address(" 198.51.100.4 ", "198.51.100.4"));
        assert!(!same_address("198.51.100.5", "198.51.100.4"));
    }
}
