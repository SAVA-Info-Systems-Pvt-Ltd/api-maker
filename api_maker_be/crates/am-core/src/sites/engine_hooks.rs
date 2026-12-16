//! The engine webhooks of an account (`am_engine_hooks`) : an address of this installation which upgrades or downgrades
//! API Maker itself, for a pipeline, with the token and the secret of a webhook the administrator made on the page
//! Upgrade/Downgrade Engine. Open without the token of the panel. A webhook belongs to the installation it was made on :
//! it is never written to git, and a pull never brings one.
//!
//! - `POST` (or `GET`) `/api/sites/engine-update/:apiPath/:hookUrl`, with `token`, `secret`, `version` (an exact version
//!   of npm, or `latest`) and `dryRun` in a JSON body or the query : every server installs the version, as the page
//!   does, and starts on it. It answers at once with the `deployId` of the run : a deployment takes longer than a
//!   proxy waits. `dryRun` checks everything and installs nothing.
//! - `POST` (or `GET`) `…/status`, with `token`, `secret` and `deployId` (the last run without it) : how the run goes.
//!   `RUNNING` while the servers install it, `RESTARTING` until every server answers on the new version, then `DONE`, or
//!   `FAILED` and why. A server which does not start on the new version goes back to the one it ran : `FAILED` too.
//!
//! The calls are kept for the page, refused ones too, with the address they came from.

use std::sync::Arc;
use std::time::Duration;

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use super::deploy::{caller_address, same_address};
use crate::app::{App, collection};
use crate::consts::status;
use crate::error::Thrown;
use crate::request::ApiRequest;
use crate::self_update;

/// The routes of the webhooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Name {
    /// `POST /api/sites/engine-update/:apiPath/:hookUrl` : installs a version on every server, open to all.
    Start,
    /// The same with `GET`, for a tool which can only open an address.
    StartByGet,
    /// `POST /api/sites/engine-update/:apiPath/:hookUrl/status` : how a run goes, open to all.
    Status,
    /// The same with `GET`.
    StatusByGet,
    /// `POST /api/sites/engine-hooks/:apiPath/recent-calls` : the calls of a webhook, for the page.
    RecentCalls,
    /// `POST /api/sites/engine-hooks/:apiPath/clear-recent-calls`
    ClearCalls,
}

impl Name {
    /// Whether the route is answered without the token of the panel : the token and the secret of the webhook are the
    /// check.
    #[must_use]
    pub fn is_public(self) -> bool {
        matches!(self, Self::Start | Self::StartByGet | Self::Status | Self::StatusByGet)
    }
}

/// How many calls of a webhook are kept.
const MOST_CALLS: usize = 50;
/// How long the calls of a webhook stay.
const CALLS_FOR_SECONDS: u64 = 90 * 24 * 60 * 60;
/// One run at a time in the installation : the lock is gone after this long when the server which held it stopped.
const RUN_AT_MOST: Duration = Duration::from_secs(30 * 60);
/// How long a run which did not say how it ended is believed.
const RUN_AT_MOST_MS: i64 = 30 * 60 * 1000;
/// How long the servers have to answer on the new version once they installed it : the time the way back takes (two and
/// a half minutes of a watchdog), and more.
const START_AT_MOST_MS: i64 = 5 * 60 * 1000;

/// What a call became. `RESTARTING` is never kept : it is what `INSTALLED` is while the servers come back.
mod state {
    /// `dryRun` : everything was checked, nothing was installed.
    pub(super) const CHECKED: &str = "CHECKED";
    /// Refused : a wrong secret, an address which is not allowed, a version which can not be installed.
    pub(super) const REFUSED: &str = "REFUSED";
    /// Every server runs that version already.
    pub(super) const UNCHANGED: &str = "UNCHANGED";
    pub(super) const RUNNING: &str = "RUNNING";
    /// Every server has the new version and starts on it.
    pub(super) const INSTALLED: &str = "INSTALLED";
    pub(super) const RESTARTING: &str = "RESTARTING";
    pub(super) const DONE: &str = "DONE";
    pub(super) const FAILED: &str = "FAILED";
}

/// Answers a route.
///
/// # Errors
///
/// What the caller is told : credentials which are wrong, an address which is not allowed, a version which can not be
/// installed, an account which is not there.
pub async fn handle(
    app: &Arc<App>,
    request: &ApiRequest,
    name: Name,
    person: Option<&Document>,
) -> Result<Bson, Thrown> {
    match name {
        Name::Start | Name::StartByGet => start(app, request).await,
        Name::Status | Name::StatusByGet => run_status(app, request).await,
        Name::RecentCalls | Name::ClearCalls => {
            if person.is_some_and(|person| person.get_str("userType").ok() == Some("DEVELOPER")) {
                return Err(Thrown::forbidden(NOT_FOR_DEVELOPERS));
            }
            calls_of_the_page(app, request, name).await
        }
    }
}

/// What a developer of an account is told : the version of the engine is the business of the administrator, as the page
/// is.
pub(crate) const NOT_FOR_DEVELOPERS: &str = "Engine webhooks belong to the administrator of the account.";

/// A value the caller sent, in a JSON body or the query.
fn sent(request: &ApiRequest, name: &str) -> Option<String> {
    let found = |holder: &Bson| holder.as_document().and_then(|holder| holder.get(name)).cloned();
    found(&request.body).or_else(|| found(&request.query)).filter(is_truthy).map(|value| to_text(&value))
}

/// The webhook of a call, its credentials checked : the same answer for a token which is wrong and a secret which is
/// wrong, compared whole.
async fn hook_of_call(app: &App, request: &ApiRequest) -> Result<(Document, Document), Thrown> {
    let wrong = || Thrown::unauthorized("Invalid credentials provided for the engine webhook.");
    let (Some(token), Some(secret)) = (sent(request, "token"), sent(request, "secret")) else {
        return Err(Thrown::bad_request("Please provide 'token' and 'secret' of the engine webhook."));
    };
    let api_path = request.param("apiPath").unwrap_or_default();
    let hook_url = request.param("hookUrl").unwrap_or_default();
    let Some(user) = app.account_of_path(api_path).await? else { return Err(wrong()) };
    let user_id = user.get_object_id("_id").map_err(|_| wrong())?;
    let filter = doc! { "hookUrl": hook_url, "hookAccessToken": token, "user": user_id };
    let Some(hook) = app.find_one(collection::ENGINE_HOOKS, filter).await? else { return Err(wrong()) };
    let stored = hook.get_str("hookSecret").unwrap_or_default();
    let plain = am_crypto::fixed_iv::decrypt(stored, &app.settings.am.pass_db_encrypt_decrypt).unwrap_or_default();
    if plain.is_empty() || !same_secret(&plain, &secret) {
        keep_refused(app, &hook, request, "A wrong secret.").await;
        return Err(wrong());
    }
    Ok((Document::clone(&hook), Document::clone(&user)))
}

/// Whether two secrets are the same, in the same time wherever they differ.
fn same_secret(stored: &str, sent: &str) -> bool {
    use sha2::Digest as _;
    let digest = |text: &str| sha2::Sha256::digest(text.as_bytes());
    digest(stored).iter().zip(digest(sent).iter()).fold(0_u8, |difference, (a, b)| difference | (a ^ b)) == 0
}

/// What the webhook itself refuses from this caller : one which is switched off, or an address it does not name.
fn refused_by_hook(hook: &Document, caller: &str) -> Option<String> {
    if hook.get("active").is_some_and(|active| !is_truthy(active)) {
        return Some("This engine webhook is switched off.".to_owned());
    }
    let allowed: Vec<String> = hook
        .get_array("allowedIPs")
        .into_iter()
        .flatten()
        .filter_map(Bson::as_document)
        .filter_map(|allowed| allowed.get("hookAllowedIP").filter(|address| is_truthy(address)).map(to_text))
        .collect();
    (!allowed.is_empty() && !allowed.iter().any(|address| same_address(address, caller)))
        .then(|| format!("You are not allowed to call this engine webhook. The request came from IP : {caller}"))
}

/// Installs a version on every server, or says why not.
async fn start(app: &Arc<App>, request: &ApiRequest) -> Result<Bson, Thrown> {
    let (hook, user) = hook_of_call(app, request).await?;
    let caller = caller_address(request);
    let dry_run = sent(request, "dryRun").is_some_and(|said| said != "false");
    let refuse = async |code: i32, message: String, asked: Option<&str>| {
        keep(app, &hook, &new_call(&caller, asked, state::REFUSED, &message)).await;
        Thrown::error(code, message)
    };
    if let Some(message) = refused_by_hook(&hook, &caller) {
        return Err(refuse(status::FORBIDDEN, message, sent(request, "version").as_deref()).await);
    }
    let Some(asked) = sent(request, "version") else {
        let message = "Please provide 'version' : a version of npm, or latest.".to_owned();
        return Err(refuse(status::BAD_REQUEST, message, None).await);
    };
    let version = match self_update::version_of_registry(&asked).await {
        Ok(version) => version,
        Err(message) => return Err(refuse(status::BAD_REQUEST, message, Some(&asked)).await),
    };
    let servers = crate::servers::live(app).await;
    let from = app.server.version.clone();
    if self_update::is_older(&version, &from) && hook.get("allowDowngrade").is_some_and(|allow| !is_truthy(allow)) {
        let message = format!("Version {version} is older than {from}, and this engine webhook does not downgrade.");
        return Err(refuse(status::FORBIDDEN, message, Some(&asked)).await);
    }
    let direction = direction_of(&from, &version, &servers);
    let mut call = new_call(&caller, Some(&asked), state::CHECKED, "");
    call.insert("version", version.as_str());
    call.insert("from", from.as_str());
    call.insert("direction", direction);
    if dry_run {
        let what = if direction == "NONE" {
            format!("every server runs {version} already")
        } else {
            format!("{} from {from} to {version}", direction.to_lowercase())
        };
        call.insert("message", format!("Checked : {what}. Nothing was installed."));
        keep(app, &hook, &call).await;
        return Ok(answer_of(&call));
    }
    if direction == "NONE" {
        call.insert("state", state::UNCHANGED);
        call.insert("message", format!("Every server runs {version} already."));
        keep(app, &hook, &call).await;
        return Ok(answer_of(&call));
    }
    let lock = format!("{}:engine-hook-running", crate::kv::TEMP_INTERNAL);
    let Some(held) = crate::locks::try_take(&app.events, &lock, RUN_AT_MOST, 1).await else {
        let message = "A deployment started by an engine webhook runs already : wait for its end.".to_owned();
        return Err(refuse(status::BAD_REQUEST, message, Some(&asked)).await);
    };
    call.insert("state", state::RUNNING);
    call.insert("message", format!("Installing {version} on {} server(s).", servers.len()));
    keep(app, &hook, &call).await;
    tracing::info!("🚀 [ENGINE WEBHOOK] {caller} asked for {version} : this installation runs {from}.");
    let user_id = user.get("_id").map(to_text).unwrap_or_default();
    let (app_of_run, hook_of_run, call_of_run) = (Arc::clone(app), hook, call.clone());
    tokio::spawn(async move {
        let mut call = call_of_run;
        let deploy_id = call.get_str("deployId").unwrap_or_default().to_owned();
        let answers = self_update::deploy_version(&app_of_run, &user_id, &deploy_id, &version).await;
        settle_answers(&mut call, &answers, &version);
        // Before this process starts again, in a few seconds.
        keep(&app_of_run, &hook_of_run, &call).await;
        crate::locks::release(&app_of_run.events, held).await;
    });
    Ok(answer_of(&call))
}

/// Which way a version goes from what the servers run : `NONE` when every one of them runs it.
fn direction_of(from: &str, version: &str, servers: &[crate::servers::Server]) -> &'static str {
    if !servers.is_empty() && servers.iter().all(|server| server.version == version) {
        "NONE"
    } else if self_update::is_older(version, from) {
        "DOWNGRADE"
    } else {
        "UPGRADE"
    }
}

/// A new call, named by the moment it came : its name is the `deployId` of its run.
fn new_call(caller: &str, asked: Option<&str>, state: &str, message: &str) -> Document {
    let now = crate::instance::now_millis();
    let chance = uuid::Uuid::new_v4().simple().to_string();
    let mut call = doc! {
        "deployId": format!("{now:013}-{}", &chance[..8]),
        "at": now,
        "caller": caller,
        "state": state,
        "message": message,
    };
    if let Some(asked) = asked {
        call.insert("asked", asked);
    }
    call
}

/// A call refused before anything was asked of the servers.
async fn keep_refused(app: &App, hook: &Document, request: &ApiRequest, why: &str) {
    keep(app, hook, &new_call(&caller_address(request), sent(request, "version").as_deref(), state::REFUSED, why))
        .await;
}

/// The key of the calls of a webhook.
fn calls_key(hook_id: &str) -> String {
    format!("{}:engine-hook-calls:{hook_id}", crate::kv::TEMP_INTERNAL)
}

fn id_of_hook(hook: &Document) -> String {
    hook.get("_id").map(to_text).unwrap_or_default()
}

/// Keeps a call of a webhook : the last ones stay.
async fn keep(app: &App, hook: &Document, call: &Document) {
    let key = calls_key(&id_of_hook(hook));
    let name = call.get_str("deployId").unwrap_or_default();
    let text = am_value::json::document_to_string(call);
    crate::kv::set_field(app, &key, name, &text, CALLS_FOR_SECONDS).await;
    let mut names: Vec<String> = crate::kv::fields(app, &key).await.into_iter().map(|(name, _)| name).collect();
    if names.len() > MOST_CALLS {
        names.sort_unstable();
        names.truncate(names.len() - MOST_CALLS);
        crate::kv::remove_fields(app, &key, &names).await;
    }
}

/// What the servers answered, on the call : `INSTALLED`, or `FAILED` and why. A server which runs that version already has
/// nothing to do.
fn settle_answers(call: &mut Document, answers: &[Option<Document>], version: &str) {
    let mut failures = Vec::new();
    for answer in answers {
        match answer {
            None => failures.push("A server did not answer in time.".to_owned()),
            Some(answer) => {
                let error = answer.get("error").filter(|error| is_truthy(error)).map(to_text);
                if let Some(error) = error.filter(|error| !error.contains("runs already on this server")) {
                    let server = answer.get_str("serverId").unwrap_or("A server");
                    failures.push(format!("{server} : {error}"));
                }
            }
        }
    }
    if answers.is_empty() {
        failures.push("No server could be asked.".to_owned());
    }
    call.insert("finishedAt", crate::instance::now_millis());
    if failures.is_empty() {
        call.insert("state", state::INSTALLED);
        call.insert("message", format!("{version} is installed : the servers restart on it."));
    } else {
        call.insert("state", state::FAILED);
        call.insert("message", failures.join(" "));
    }
}

/// A call as it stands now : a run which was installed is over once the servers answer on its version, or once they had
/// the time to and do not.
async fn settled(app: &App, hook: &Document, mut call: Document) -> Document {
    let now = crate::instance::now_millis();
    let number = |call: &Document, name: &str| call.get(name).map_or(0.0, am_value::js::value::to_number);
    #[expect(clippy::cast_possible_truncation, reason = "a time in milliseconds")]
    let since = |moment: f64| now - moment as i64;
    let version = call.get_str("version").unwrap_or_default().to_owned();
    match call.get_str("state").unwrap_or_default() {
        state::RUNNING if since(number(&call, "at")) > RUN_AT_MOST_MS => {
            call.insert("state", state::FAILED);
            call.insert("message", "The servers did not say how the deployment ended : see their logs.");
            keep(app, hook, &call).await;
        }
        state::INSTALLED => {
            let servers = crate::servers::live(app).await;
            let behind: Vec<String> = servers
                .iter()
                .filter(|server| server.version != version)
                .map(|server| format!("{} runs {}", server.name, server.version))
                .collect();
            if behind.is_empty() {
                call.insert("state", state::DONE);
                call.insert("message", format!("Every server runs {version}."));
                keep(app, hook, &call).await;
            } else if since(number(&call, "finishedAt")) > START_AT_MOST_MS {
                call.insert("state", state::FAILED);
                call.insert(
                    "message",
                    format!(
                        "{version} did not start everywhere : {}. A server which can not start on a new version goes back to the one it ran.",
                        behind.join(", ")
                    ),
                );
                keep(app, hook, &call).await;
            } else {
                call.insert("state", state::RESTARTING);
                call.insert("message", format!("The servers restart on {version} : {}.", behind.join(", ")));
            }
        }
        _ => {}
    }
    call
}

/// How a run goes, for the caller which started it.
async fn run_status(app: &App, request: &ApiRequest) -> Result<Bson, Thrown> {
    let (hook, _) = hook_of_call(app, request).await?;
    let caller = caller_address(request);
    if let Some(message) = refused_by_hook(&hook, &caller) {
        return Err(Thrown::forbidden(message));
    }
    let key = calls_key(&id_of_hook(&hook));
    let text = match sent(request, "deployId") {
        Some(deploy_id) => crate::kv::field(app, &key, &deploy_id).await,
        None => last_run(crate::kv::fields(app, &key).await),
    };
    let call = text.as_deref().and_then(document_of);
    let Some(call) = call else { return Err(Thrown::not_found("This engine webhook started no such run.")) };
    let call = settled(app, &hook, call).await;
    let servers: Vec<Bson> = crate::servers::live(app)
        .await
        .into_iter()
        .map(|server| Bson::Document(doc! { "name": server.name, "version": server.version }))
        .collect();
    let Bson::Document(mut answer) = answer_of(&call) else { return Ok(Bson::Null) };
    answer.insert("servers", servers);
    Ok(Bson::Document(answer))
}

/// The newest call which started something.
fn last_run(mut calls: Vec<(String, String)>) -> Option<String> {
    calls.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    calls.into_iter().map(|(_, text)| text).find(|text| {
        document_of(text).is_some_and(|call| {
            !matches!(call.get_str("state").unwrap_or_default(), state::CHECKED | state::REFUSED | state::UNCHANGED)
        })
    })
}

fn document_of(text: &str) -> Option<Document> {
    am_value::json::parse(text).ok().and_then(|value| value.as_document().cloned())
}

/// What the caller is told of a call : not the address it came from, which it knows.
fn answer_of(call: &Document) -> Bson {
    let mut answer = call.clone();
    answer.remove("caller");
    Bson::Document(answer)
}

/// The calls of a webhook for the page, the newest first, or none any more.
async fn calls_of_the_page(app: &App, request: &ApiRequest, name: Name) -> Result<Bson, Thrown> {
    let api_path = request.param("apiPath").unwrap_or_default();
    let Some(user) = app.account_of_path(api_path).await? else {
        return Err(Thrown::exception(format!("Invalid user path '{api_path}' provided.")));
    };
    let hook_id = request.body.as_document().and_then(|body| body.get("hookId")).map(to_text).unwrap_or_default();
    let filter = doc! { "_id": ObjectId::parse_str(&hook_id).map_err(|_| Thrown::bad_request("Please provide 'hookId'."))?, "user": user.get("_id").cloned().unwrap_or(Bson::Null) };
    let Some(hook) = app.find_one(collection::ENGINE_HOOKS, filter).await? else {
        return Err(Thrown::not_found("This account has no such engine webhook."));
    };
    let key = calls_key(&hook_id);
    if name == Name::ClearCalls {
        crate::kv::remove(app, &[key.as_str()]).await;
        return Ok(Bson::Array(Vec::new()));
    }
    let mut kept = crate::kv::fields(app, &key).await;
    kept.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    let mut calls = Vec::with_capacity(kept.len());
    for (_, text) in kept {
        if let Some(call) = document_of(&text) {
            calls.push(Bson::Document(settled(app, &hook, call).await));
        }
    }
    Ok(Bson::Array(calls))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(version: &str) -> crate::servers::Server {
        crate::servers::Server { version: version.to_owned(), ..crate::servers::Server::default() }
    }

    #[test]
    fn no_part_of_git_is_about_engine_webhooks() {
        assert_eq!(crate::git::kind_of(crate::sites::models::Model::EngineHooks), None);
    }

    #[test]
    fn a_secret_is_the_same_only_when_it_is_the_same() {
        assert!(same_secret("the secret", "the secret"));
        assert!(!same_secret("the secret", "the secreT"));
        assert!(!same_secret("the secret", "the secret "));
        assert!(!same_secret("the secret", ""));
    }

    #[test]
    fn a_webhook_refuses_when_it_is_off_and_answers_only_the_addresses_it_names() {
        assert_eq!(refused_by_hook(&doc! {}, "203.0.113.9"), None, "any address");
        assert!(
            refused_by_hook(&doc! { "active": false }, "203.0.113.9").is_some_and(|said| said.contains("switched off"))
        );
        let named = doc! { "allowedIPs": [{ "hookAllowedIP": "203.0.113.9" }] };
        assert_eq!(refused_by_hook(&named, "203.0.113.9"), None);
        assert_eq!(refused_by_hook(&named, "::ffff:203.0.113.9"), None, "written either way");
        assert!(refused_by_hook(&named, "198.51.100.4").is_some_and(|said| said.contains("198.51.100.4")));
    }

    #[test]
    fn the_direction_is_what_the_servers_run() {
        assert_eq!(direction_of("4.0.0", "4.1.0", &[server("4.0.0")]), "UPGRADE");
        assert_eq!(direction_of("4.1.0", "4.0.0", &[server("4.1.0")]), "DOWNGRADE");
        assert_eq!(direction_of("4.1.0", "4.1.0", &[server("4.1.0"), server("4.1.0")]), "NONE");
        // A server which did not follow : the run brings it there.
        assert_eq!(direction_of("4.1.0", "4.1.0", &[server("4.1.0"), server("4.0.0")]), "UPGRADE");
    }

    #[test]
    fn what_the_servers_answer_ends_a_run_or_says_why_it_failed() {
        let new = || doc! { "state": state::RUNNING };
        let mut call = new();
        settle_answers(&mut call, &[Some(doc! { "serverId": "a", "deployedVersion": "4.1.0" })], "4.1.0");
        assert_eq!(call.get_str("state").ok(), Some(state::INSTALLED));
        assert!(call.contains_key("finishedAt"));

        let mut call = new();
        let error = doc! { "serverId": "b", "error": "The package is built for x64" };
        settle_answers(&mut call, &[Some(doc! { "serverId": "a" }), Some(error)], "4.1.0");
        assert_eq!(call.get_str("state").ok(), Some(state::FAILED));
        assert_eq!(call.get_str("message").ok(), Some("b : The package is built for x64"));

        let mut call = new();
        settle_answers(&mut call, &[None], "4.1.0");
        assert_eq!(call.get_str("message").ok(), Some("A server did not answer in time."));

        let mut call = new();
        settle_answers(&mut call, &[], "4.1.0");
        assert_eq!(call.get_str("state").ok(), Some(state::FAILED));

        // A server of a cluster which ran it already has nothing to do.
        let mut call = new();
        let already = doc! { "serverId": "a", "error": "Version 4.1.0 runs already on this server." };
        settle_answers(&mut call, &[Some(already)], "4.1.0");
        assert_eq!(call.get_str("state").ok(), Some(state::INSTALLED));
    }

    #[test]
    fn the_last_run_is_the_newest_call_which_started_something() {
        let call = |state: &str| am_value::json::document_to_string(&doc! { "state": state });
        let calls = vec![
            ("1".to_owned(), call(state::DONE)),
            ("3".to_owned(), call(state::REFUSED)),
            ("2".to_owned(), call(state::RUNNING)),
            ("4".to_owned(), call(state::CHECKED)),
        ];
        assert_eq!(last_run(calls).as_deref(), Some(call(state::RUNNING).as_str()));
        assert_eq!(last_run(vec![("1".to_owned(), call(state::REFUSED))]), None);
    }

    #[test]
    fn the_name_of_a_call_is_what_a_deployment_is_named_by() {
        let call = new_call("203.0.113.9", Some("latest"), state::CHECKED, "");
        let name = call.get_str("deployId").expect("a name");
        assert!(
            (8..=64).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'),
            "{name}"
        );
        assert_eq!(call.get_str("asked").ok(), Some("latest"));
        assert!(answer_of(&call).as_document().is_some_and(|answer| !answer.contains_key("caller")));
    }
}
