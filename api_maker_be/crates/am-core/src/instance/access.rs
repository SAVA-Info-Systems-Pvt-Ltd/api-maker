//! Who may call an API.
//!
//! An API is public, closed to the outside, or open to the API users whose groups give them access. An API user
//! proves who it is with a token in the `x-am-authorization` header. An API can ask for the users of
//! authentication providers on top of that ([`providers`](super::providers)).

use std::sync::Arc;

use am_crypto::jwt::{self, VerifyOptions};
use am_value::js::date::iso_string;
use am_value::js::value::is_truthy;
use bson::{Bson, Document, doc, oid::ObjectId};

use super::{across, providers};
use crate::app::{App, collection};
use crate::consts::{AccessType, ApiCategory, header, status};
use crate::error::{Outcome, Thrown};
use crate::messages::{message, message_with};
use crate::request::{ApiRequest, ApiUser, Common};

/// What the check of a request gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checked {
    /// The sender may call the API.
    Allowed,
    /// The token is of a kind which is not checked here, named here.
    NotDone(&'static str),
}

/// Checks that the sender of the request may call the API, and notes who it is.
///
/// # Errors
///
/// Errors for the client : not known (401), not allowed (403).
pub async fn check(app: &Arc<App>, request: &ApiRequest, am: &mut Common) -> Outcome<Checked> {
    // An API closed to the outside is still open to the admin panel and to API Maker itself. Closed is what the
    // description of the API says, and what the settings the request is answered with say : a system API describes
    // itself with its settings whatever their state, and settings which are not in use never open it (the checks
    // below let a closed API through, this is where it is closed).
    if am.api.access_type == AccessType::NoAccess || am.api_access_type == AccessType::NoAccess {
        // A call API Maker makes in the place of an outside caller (the rows of a `deep`, of a master save) is the
        // caller's : it is not let in as API Maker's own.
        let from_inside = request.header(header::AUTHORIZATION).is_some_and(|value| !value.is_empty())
            || (am.internals.is_internal_api_call && !am.internals.as_the_caller())
            || am.internals.skip_api_access_check;
        if !from_inside {
            return Err(Thrown::unauthorized(message("AM_00113", &[])));
        }
    }

    let token = request.header(header::AUTHORIZATION_AM).unwrap_or_default();
    let claims = claims_of(app, token).await?;
    // A project moved from Supabase : an API key of the project (`apikey`) stands for the API user of the group of its
    // role, as Supabase's gateway takes it, when no API user's token came ; the user's JWT gives the claims (a public
    // API gets them too).
    if claims.is_none()
        && let Checked::NotDone(what) = supabase_caller(app, request, am).await?
    {
        return Ok(Checked::NotDone(what));
    }
    if let Some(claims) = &claims
        && am.api.access_type != AccessType::Public
    {
        // A token made by the admin panel for testing (`isPrvTknReq`) is taken from the admin panel only, and for
        // the APIs of its own account.
        let private = claims.get("isPrvTknReq").is_some_and(is_truthy);
        if private {
            let from_panel = request.header(header::AUTHORIZATION).is_some_and(|value| !value.is_empty());
            if !from_panel && !am.internals.is_internal_api_call {
                let origin = request.headers.get("origin").cloned().unwrap_or(Bson::Undefined);
                let text = message("AM_00032", &[("origin", &origin)]);
                return Err(Thrown::Errors(vec![doc! { "code": status::INTERNAL_SERVER_ERROR, "message": text }]));
            }
            if !am.user_id().is_some_and(|admin| providers::is_made_for(claims, admin)) {
                return Err(Thrown::unauthorized(message_with("AM_00093", &[("name", header::AUTHORIZATION_AM)])));
            }
        }
        let Some(api_user) = api_user_of(app, am, claims, private).await? else {
            return Err(Thrown::unauthorized("API user not found."));
        };
        // A token made before the password of its API user changed is refused, and so is the token of an API user of
        // another account, unless the root user allows tokens across accounts and both API users are one.
        if !private
            && !is_token_of(&api_user, claims)
            && !is_allowed_across_accounts(app, token, claims, &api_user).await?
        {
            let id = claims.get("_id").cloned().unwrap_or(Bson::Undefined);
            return Err(Thrown::unauthorized(message("AM_00084", &[("field", &id)])));
        }

        let mut group_names = Document::new();
        for name in api_user.get_array("groupNames").into_iter().flatten().filter_map(Bson::as_str) {
            group_names.insert(name, 1);
        }
        am.auth.insert(
            "authAMUser",
            doc! {
                "_id": api_user.get("_id").cloned().unwrap_or(Bson::Undefined),
                "name": api_user.get("name").cloned().unwrap_or(Bson::Undefined),
                "username": api_user.get("username").cloned().unwrap_or(Bson::Undefined),
                "apiPath": api_user.get("apiPath").cloned().unwrap_or(Bson::Undefined),
                "groupNameMap": group_names,
            },
        );

        let groups = match api_user.get("groupNames") {
            Some(names) if is_truthy(names) => {
                let user = api_user.get("user").cloned().unwrap_or(Bson::Null);
                app.find(collection::GROUPS, doc! { "name": { "$in": names.clone() }, "user": user }).await?
            }
            _ => Arc::from(Vec::new()),
        };
        am.api_user = Some(ApiUser { document: api_user, groups });
    }

    if am.internals.skip_api_access_check || matches!(am.api_access_type, AccessType::Public | AccessType::NoAccess) {
        return Ok(Checked::Allowed);
    }
    if let Some(groups) = am.api_user.as_ref().map(|api_user| Arc::clone(&api_user.groups))
        && has_api_access(am, &groups)
    {
        // The API user may call the API : the users of the authentication providers the API asks for are next.
        return providers::check(app, request, am, claims.is_some()).await;
    }
    if claims.is_none() && am.api_user.is_some() {
        // The API key of a project whose role's group may not call the API.
        let username = am.api_user.as_ref().and_then(|user| user.document.get_str("username").ok()).unwrap_or_default();
        let text = message_with(
            "AM_00034",
            &[("url", &request.url), ("name", &format!("Supabase {username}")), ("username", username)],
        );
        return Err(Thrown::forbidden(text));
    }
    if claims.is_some() {
        let user = am.api_user.as_ref().map(|user| &user.document);
        let field = |name: &str| user.and_then(|user| user.get_str(name).ok()).unwrap_or_default().to_owned();
        let (name, username) = (field("name"), field("username"));
        let text = message_with("AM_00034", &[("url", &request.url), ("name", &name), ("username", &username)]);
        return Err(Thrown::forbidden(text));
    }
    Err(Thrown::unauthorized(message("AM_00035", &[])))
}

/// The caller of a request to the account of the project a server runs, by the project's credentials : the API key
/// (`apikey` : `sb_publishable_…`, `sb_secret_…`, the legacy anon and service_role JWTs) stands for the API user of the
/// group named after its role, and the claims of the request (`g.req.auth.authSupabase`) are the user's JWT
/// (`x-supabase-authorization`), else the key's. Nothing for a request without a key, or to another account. The agent of
/// a sandbox has not the keys of the project its server runs : it leaves such a request to its server, rather than run it
/// as nobody.
///
/// # Errors
///
/// A key or a JWT the project does not take (401).
async fn supabase_caller(app: &Arc<App>, request: &ApiRequest, am: &mut Common) -> Outcome<Checked> {
    let Some(key) = request.header(header::SUPABASE_API_KEY).map(str::trim).filter(|key| !key.is_empty()) else {
        return Ok(Checked::Allowed);
    };
    let Some(admin) = am.user_id() else { return Ok(Checked::Allowed) };
    let Some(context) = crate::env_secrets::project_of(app, &admin) else {
        if crate::env_secrets::is_at_the_server(app) {
            return Ok(Checked::NotDone("a key of the project of the server"));
        }
        return Ok(Checked::Allowed);
    };
    let now = chrono::Utc::now().timestamp();
    let refused = |what: &str| Thrown::unauthorized(format!("The {what} is not one of the project."));
    let key_claims = match context.keys.api_key(key, now) {
        Some((_, claims)) => claims,
        None => context.keys.verify_own(key, now).map_err(|_| refused("API key"))?,
    };
    // `[api] enabled = false` : Supabase's Data API is off, so the keys of the project open no API of its tables here
    // either. The APIs of its code stay open, as its Edge Functions do.
    if !context.project.api_enabled && am.api_category == crate::consts::ApiCategory::Instances {
        return Err(Thrown::forbidden(crate::supabase::DATA_API_OFF.to_owned()));
    }
    let claims = match request.header(header::AUTHORIZATION_SUPABASE).map(str::trim).filter(|token| !token.is_empty()) {
        Some(token) => {
            let token = token.strip_prefix("Bearer ").or_else(|| token.strip_prefix("bearer ")).unwrap_or(token);
            context.keys.verify(token.trim(), now).map_err(|_| refused("token of the user"))?
        }
        None => key_claims.clone(),
    };
    // The role of the key decides the API user : a user's JWT with the anon key is `authenticated`, as Supabase's
    // gateway lets its role decide.
    let role = claims
        .get("role")
        .or_else(|| key_claims.get("role"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("anon")
        .to_owned();
    let groups = app.find(collection::GROUPS, doc! { "name": &role, "user": admin, "active": true }).await?;
    let document = doc! {
        "_id": format!("supabase:{role}"),
        "name": format!("Supabase {role}"),
        "username": &role,
        "apiPath": am.user.get("apiPath").cloned().unwrap_or(Bson::Undefined),
        "groupNames": [&role],
        "user": admin,
    };
    am.auth.insert(
        "authAMUser",
        doc! {
            "_id": format!("supabase:{role}"),
            "name": format!("Supabase {role}"),
            "username": &role,
            "apiPath": am.user.get("apiPath").cloned().unwrap_or(Bson::Undefined),
            "groupNameMap": { &role: 1 },
        },
    );
    am.auth.insert("authSupabase", am_value::json5::from_json(serde_json::Value::Object(claims)));
    am.api_user = Some(ApiUser { document: Arc::new(document), groups });
    Ok(Checked::Allowed)
}

/// Whether [`check`] lets a call of code of the account `admin` through, for an API which is no public one, with the
/// token of an API user `token` (`x-am-authorization`, empty for none) : a call of code is never asked who calls
/// (`skip_api_access_check`), but the token it carries is checked on the way. Asked for a call which carries no token
/// of the admin panel and which API Maker does not make itself. `false` where [`check`] refuses the call : the call
/// then goes the whole way, to be answered with the words of [`check`].
///
/// # Errors
///
/// What [`check`] throws for the token (a refresh token), and the failures of MongoDB.
pub(crate) async fn lets_code_through(app: &App, admin: ObjectId, token: &str) -> Outcome<bool> {
    let Some(claims) = claims_of(app, token).await? else { return Ok(true) };
    // A token the admin panel made for testing is taken from the admin panel only.
    if claims.get("isPrvTknReq").is_some_and(is_truthy) {
        return Ok(false);
    }
    let Some(api_user) = api_user_of_account(app, admin, &claims, false).await? else { return Ok(false) };
    Ok(is_token_of(&api_user, &claims) || is_allowed_across_accounts(app, token, &claims, &api_user).await?)
}

/// The claims of a token of an API user, when the token is one of this installation and still valid
/// (`getJWTObjectForAMAuthorization`).
pub(crate) async fn claims_of(app: &App, token: &str) -> Outcome<Option<Arc<Document>>> {
    if token.is_empty() {
        return Ok(None);
    }
    let Some(secret) = jwt_secret(app).await? else { return Ok(None) };
    let verify = verify_options(app);
    let now = bson::DateTime::now().timestamp_millis() / 1000;
    let claims = match app.verified_tokens.get(token, &secret) {
        Some(kept) if kept.is_in_time(&verify, now) => Arc::clone(&kept.claims),
        Some(_) => return Ok(None),
        None => {
            let Ok(payload) = jwt::verify(token, secret.as_bytes(), &verify, now) else { return Ok(None) };
            let seconds = |name: &str| payload.get(name).and_then(serde_json::Value::as_f64);
            let (not_before, expires) = (seconds("nbf"), seconds("exp"));
            let Bson::Document(claims) = am_value::json5::from_json(payload) else { return Ok(None) };
            let claims = Arc::new(claims);
            app.verified_tokens.put(token, Verified { secret, claims: Arc::clone(&claims), not_before, expires });
            claims
        }
    };
    if claims.get("__isRefreshToken").is_some_and(is_truthy) {
        return Err(Thrown::Errors(vec![
            doc! { "code": status::BAD_REQUEST, "message": "Refresh token can not be used for authorization." },
        ]));
    }
    Ok(Some(claims))
}

/// What is asked of a token of an API user beyond its signature and its time : the issuer, the subject and the
/// audience the tokens of this installation are made with ([`App::token_checks`]).
fn verify_options(app: &App) -> VerifyOptions {
    app.token_checks()
}

/// Whether a token is one `secret` signed : what [`claims_of`] asks of a token, but for its time, which is not
/// looked at. For a token which was let in, when the secret of the root user may have changed since : a token
/// which ran out meanwhile is still one of that secret.
pub(crate) fn is_signed_with(app: &App, token: &str, secret: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    if app.verified_tokens.get(token, secret).is_some() {
        return true;
    }
    let verify = VerifyOptions { ignore_expiration: true, ignore_not_before: true, ..verify_options(app) };
    jwt::verify(token, secret.as_bytes(), &verify, bson::DateTime::now().timestamp_millis() / 1000).is_ok()
}

/// Tokens of API users whose signature was found right, by the token itself : the signature, the algorithm and the
/// claims of a token never change, only time can make it invalid. A token which was refused is never kept.
#[derive(Debug, Default)]
pub struct VerifiedTokens {
    entries: parking_lot::Mutex<std::collections::HashMap<String, Arc<Verified>>>,
}

/// A token whose signature was found right.
#[derive(Debug)]
pub struct Verified {
    /// The secret it was signed with : a token checked with another secret is checked again.
    secret: String,
    /// What it carries.
    claims: Arc<Document>,
    /// Its `nbf` and `exp`, in seconds.
    not_before: Option<f64>,
    expires: Option<f64>,
}

impl Verified {
    /// Whether the token is valid at `now` (seconds) : the checks of time of [`jwt::verify`].
    fn is_in_time(&self, options: &VerifyOptions, now: i64) -> bool {
        #[expect(clippy::cast_precision_loss, reason = "seconds since 1970 are far below 2^53")]
        let (clock, tolerance) = (now as f64, options.clock_tolerance as f64);
        let started =
            options.ignore_not_before || self.not_before.is_none_or(|not_before| not_before <= clock + tolerance);
        let ended = !options.ignore_expiration && self.expires.is_some_and(|expires| clock >= expires + tolerance);
        started && !ended
    }
}

impl VerifiedTokens {
    /// The most tokens kept : past them, the kept ones go and are checked again as they come.
    const MOST: usize = 4096;

    fn get(&self, token: &str, secret: &str) -> Option<Arc<Verified>> {
        self.entries.lock().get(token).filter(|kept| kept.secret == secret).cloned()
    }

    fn put(&self, token: &str, verified: Verified) {
        let mut entries = self.entries.lock();
        if entries.len() >= Self::MOST {
            entries.clear();
        }
        entries.insert(token.to_owned(), Arc::new(verified));
    }
}

/// The secret the tokens of API users are signed with : a setting of the root user, stored encrypted. Kept until
/// the settings of the root user change.
pub(crate) async fn jwt_secret(app: &App) -> Outcome<Option<String>> {
    let kept = app.meta.cache().is_enabled();
    if kept && let Some(secret) = app.jwt_secret_kept.get("") {
        return Ok(secret.as_ref().clone());
    }
    let generation = app.jwt_secret_kept.generation();
    let Some(settings) = app.find_one(collection::ROOT_USER_SETTINGS, doc! { "active": true }).await? else {
        return Ok(None);
    };
    let key = &app.settings.am.pass_db_encrypt_decrypt;
    let secret = app.jwt_secrets.get_or_make(&settings, |settings| {
        let stored = settings.get_str("passJWTOfAPIUsers").ok().filter(|stored| !stored.is_empty())?;
        am_crypto::fixed_iv::decrypt(stored, key).ok().filter(|secret| !secret.is_empty())
    });
    if kept {
        app.jwt_secret_kept.put(String::new(), Arc::clone(&secret), generation);
    }
    Ok(secret.as_ref().clone())
}

/// The API user a token was made for : by its `guid` (by its id for a token of the admin panel), else by its
/// username.
async fn api_user_of(app: &App, am: &Common, claims: &Document, private: bool) -> Outcome<Option<Arc<Document>>> {
    let Some(admin) = am.user_id() else { return Ok(None) };
    api_user_of_account(app, admin, claims, private).await
}

/// [`api_user_of`], for the account `admin`.
async fn api_user_of_account(
    app: &App,
    admin: ObjectId,
    claims: &Document,
    private: bool,
) -> Outcome<Option<Arc<Document>>> {
    let mut filter = doc! { "user": admin, "active": true };
    if private {
        filter.insert("_id", claims.get("_id").cloned().unwrap_or(Bson::Null));
        filter = crate::sites::generic::cast_filter(crate::sites::models::Model::ApiUsers, &filter)?;
    } else {
        filter.insert("guid", claims.get("guid").cloned().unwrap_or(Bson::Null));
    }
    let mut found = app.find_one(collection::API_USERS, filter).await?;
    if found.is_none()
        && let Some(username) = claims.get("username").filter(|username| is_truthy(username))
    {
        found = app
            .find_one(collection::API_USERS, doc! { "username": username.clone(), "user": admin, "active": true })
            .await?;
    }
    Ok(found)
}

/// Whether the token of an API user of another account stands for the API user of the same name of this one
/// (`isApiUserTokenAllowedAcrossAdminUsers`) : the root user allows it, the token is the one of its own API user as
/// it is now, and both API users have the same password. The agent of a sandbox does not read the other account : it
/// hands `token` to its server, which checks it ([`across`]).
async fn is_allowed_across_accounts(app: &App, token: &str, claims: &Document, api_user: &Document) -> Outcome<bool> {
    let (Some(username), Some(owner)) =
        (claims.get("username").filter(|name| is_truthy(name)), claims.get("user").filter(|user| is_truthy(user)))
    else {
        return Ok(false);
    };
    if api_user.get("username") != Some(username) {
        return Ok(false);
    }
    let owner_text = am_value::js::value::to_text(owner);
    if api_user.get("user").map(am_value::js::value::to_text).as_deref() == Some(owner_text.as_str()) {
        return Ok(false);
    }
    if !providers::allows_tokens_across_accounts(app).await? {
        return Ok(false);
    }
    if let Some(agent) = across::agent_of_a_sandbox(app) {
        return across::api_user(agent, token, api_user).await;
    }
    let filter = doc! { "username": username.clone(), "user": owner.clone(), "active": true };
    let Ok(filter) = crate::sites::generic::cast_filter(crate::sites::models::Model::ApiUsers, &filter) else {
        return Ok(false);
    };
    let Some(of_token) = app.find_one(collection::API_USERS, filter).await? else { return Ok(false) };
    if of_token.get("guid") != claims.get("guid") {
        return Ok(false);
    }
    let changed = |value: Option<&Bson>| match value {
        Some(Bson::DateTime(date)) => iso_string(date.timestamp_millis()).unwrap_or_default(),
        Some(Bson::String(text)) => text.clone(),
        _ => String::new(),
    };
    let of_claims = changed(claims.get("apiUserPasswordChangedAt"));
    if of_claims.is_empty() || of_claims != changed(of_token.get("apiUserPasswordChangedAt")) {
        return Ok(false);
    }
    // A password a path of the default secret should lead to and does not : not the same API user.
    let (Ok(theirs), Ok(ours)) = (
        crate::system::token::password_of(app, &of_token).await,
        crate::system::token::password_of(app, api_user).await,
    ) else {
        return Ok(false);
    };
    Ok(is_truthy(&theirs) && theirs == ours)
}

/// [`is_allowed_across_accounts`] for the API user `id` of the account `admin`, as the server checks it for the agent of
/// a sandbox of that account ([`across`]) : the API user is read among the ones of the account only. A token of the
/// admin panel is never checked across accounts ([`check`]).
pub(super) async fn api_user_for_a_sandbox(
    app: &App,
    token: &str,
    claims: &Document,
    admin: ObjectId,
    id: ObjectId,
) -> Outcome<bool> {
    if claims.get("isPrvTknReq").is_some_and(is_truthy) {
        return Ok(false);
    }
    let filter = doc! { "_id": id, "user": admin, "active": true };
    let Some(api_user) = app.find_one(collection::API_USERS, filter).await? else { return Ok(false) };
    is_allowed_across_accounts(app, token, claims, &api_user).await
}

/// Whether the token is the one of this API user as it is now : a token made before its password changed, or
/// for an API user of another account, is not.
pub(crate) fn is_token_of(api_user: &Document, claims: &Document) -> bool {
    let changed_at = |value: Option<&Bson>| match value {
        Some(Bson::DateTime(date)) => iso_string(date.timestamp_millis()).unwrap_or_default(),
        Some(Bson::String(text)) => text.clone(),
        _ => String::new(),
    };
    let same_text = |name: &str| api_user.get_str(name).ok() == claims.get_str(name).ok();
    let user_of_token = claims.get_str("user").ok().and_then(|id| ObjectId::parse_str(id).ok());
    changed_at(api_user.get("apiUserPasswordChangedAt")) == changed_at(claims.get("apiUserPasswordChangedAt"))
        && same_text("username")
        && same_text("guid")
        && api_user.get_object_id("user").ok() == user_of_token
}

/// Whether one of these groups gives access to the API (`CheckAPIAccess`) : the groups of the API user, or the
/// ones of the user of an authentication provider. Every group is noted in the meta data of the answer, with
/// what it gives.
pub(crate) fn has_api_access(am: &mut Common, groups: &[Arc<Document>]) -> bool {
    let mut noted: Vec<Bson> = match am.meta.get("apiAccessGroups") {
        Some(Bson::Array(noted)) => noted.clone(),
        _ => Vec::new(),
    };
    if am.api.access_type == AccessType::NoAccess {
        am.meta.insert("apiAccessGroups", noted);
        return false;
    }

    let api = &am.api;
    let database_id = format!("{}:{}", api.instance_name, api.database_name);
    let mut has_access = false;
    for group in groups {
        let all =
            |name: &str| group.get_document("apisRegex").ok().and_then(|all| all.get(name)).is_some_and(is_truthy);
        let named = |list: &str, name: &str| {
            let names = group.get_document("queryParams").ok().and_then(|lists| lists.get_array(list).ok());
            names.is_some_and(|names| names.iter().any(|item| item.as_str() == Some(name)))
        };
        let group_access = match am.api_category {
            ApiCategory::Instances => {
                let instance = named("instanceNames", &api.instance_name);
                let database = instance && named("databaseNames", &database_id);
                let table = database && named("collectionNames", &api.collection_id);
                all("allInstances")
                    || (instance && all("allDatabases"))
                    || (database && all("allCollections"))
                    || (table && all("allInstanceApis"))
                    || (table && named("supportedApiNames", &api.unique_id))
            }
            // A group which names the API itself opens it at once : neither it nor the groups after it are
            // noted in the meta data (`CheckAPIAccess` returns there).
            ApiCategory::SystemApis | ApiCategory::CustomApis => {
                let (every, list, name) = if am.api_category == ApiCategory::SystemApis {
                    ("allSystemApis", "systemApiNames", &api.id)
                } else {
                    ("allCustomApis", "customApiNames", &api.name)
                };
                if !all(every) && named(list, name) {
                    am.meta.insert("apiAccessGroups", noted);
                    return true;
                }
                all(every)
            }
            // What is called as no API (a scheduler, the delivery of a web socket event) is opened by no group.
            ApiCategory::Schedulers | ApiCategory::WebSocketEvent => false,
        };
        has_access |= group_access;
        noted.push(Bson::Document(doc! {
            // The ids of API Maker's own documents are texts in the Node.js backend.
            "groupId": match group.get("_id") {
                Some(Bson::ObjectId(id)) => Bson::String(id.to_hex()),
                other => other.cloned().unwrap_or(Bson::Undefined),
            },
            "groupName": group.get("name").cloned().unwrap_or(Bson::Undefined),
            "hasAccess": group_access,
        }));
    }
    am.meta.insert("apiAccessGroups", noted);
    has_access
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_belongs_to_an_api_user_as_long_as_nothing_about_it_changed() {
        let user = ObjectId::parse_str("608ea15e890e0c4d20101a4d").expect("an id");
        let api_user = doc! {
            "guid": "01M42", "username": "testApiUser", "user": user,
            "apiUserPasswordChangedAt": bson::DateTime::from_millis(1_791_080_503_959),
        };
        let claims = doc! {
            "guid": "01M42", "username": "testApiUser", "user": "608ea15e890e0c4d20101a4d",
            "apiUserPasswordChangedAt": "2026-10-04T02:21:43.959Z",
        };
        assert!(is_token_of(&api_user, &claims));

        let mut other = claims.clone();
        other.insert("apiUserPasswordChangedAt", "2026-10-04T02:21:44.000Z");
        assert!(!is_token_of(&api_user, &other));
        let mut other = claims.clone();
        other.insert("user", "608ea15e890e0c4d20101a3d");
        assert!(!is_token_of(&api_user, &other));
        let mut other = claims;
        other.insert("guid", "another");
        assert!(!is_token_of(&api_user, &other));
    }

    #[tokio::test]
    async fn a_token_is_one_of_the_secret_which_signed_it_whatever_its_time() {
        let (app, _root) = crate::testing::app().await;
        let mut claims = serde_json::Map::new();
        claims.insert("guid".to_owned(), serde_json::json!("01M42"));
        let now = bson::DateTime::now().timestamp_millis() / 1000;
        let signed = |secret: &str, at: i64| {
            jwt::sign(&claims, secret.as_bytes(), &crate::sites::users::sign_options(&app, 3600.0), at).expect("signed")
        };

        let token = signed("the secret", now);
        assert!(is_signed_with(&app, &token, "the secret"));
        assert!(!is_signed_with(&app, &token, "another secret"));
        assert!(!is_signed_with(&app, &token, ""));
        // A token which ran out, and one which does not count yet, are still tokens of their secret : time closes
        // a client by itself.
        let ran_out = signed("the secret", now - 7200);
        assert!(jwt::verify(&ran_out, b"the secret", &verify_options(&app), now).is_err());
        assert!(is_signed_with(&app, &ran_out, "the secret"));
        assert!(!is_signed_with(&app, &ran_out, "another secret"));
        let not_yet = {
            let options =
                jwt::SignOptions { not_before: Some(600.0), ..crate::sites::users::sign_options(&app, 3600.0) };
            jwt::sign(&claims, b"the secret", &options, now).expect("signed")
        };
        assert!(jwt::verify(&not_yet, b"the secret", &verify_options(&app), now).is_err());
        assert!(is_signed_with(&app, &not_yet, "the secret"));
        // What was changed after it was signed, and what is no token.
        let (head, signature) = token.rsplit_once('.').expect("a signature");
        assert!(!is_signed_with(
            &app,
            &format!("{head}.{}", signature.chars().rev().collect::<String>()),
            "the secret"
        ));
        for none in ["", "not-a-token", "a.b.c"] {
            assert!(!is_signed_with(&app, none, "the secret"), "{none}");
        }
        // A token which was found right once is known by its secret, and by no other.
        app.verified_tokens.put(
            &token,
            Verified {
                secret: "the secret".to_owned(),
                claims: Arc::new(Document::new()),
                not_before: None,
                expires: None,
            },
        );
        assert!(is_signed_with(&app, &token, "the secret"));
        assert!(!is_signed_with(&app, &token, "another secret"));
    }
}

/// A project moved from Supabase : its API keys stand for the API user of the group of their role, and the user's JWT
/// gives the claims of the request. Needs `AM_TEST_REDIS` (a store of its own, groups in it).
#[cfg(test)]
mod supabase_tests {
    use std::sync::Arc;

    use bson::{Bson, doc, oid::ObjectId};

    use super::supabase_caller;
    use crate::request::{ApiRequest, Common};
    use crate::sites::generic::{self, Call, Operation};
    use crate::sites::models::Model;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_api_key_of_the_project_stands_for_the_api_user_of_its_role() {
        let Some((app, _root)) = crate::testing::installation("access_supabase").await else { return };
        let person = crate::testing::person(&app, "ADMIN", "project@example.com", "the password").await;
        let id = ObjectId::parse_str(person.get_str("_id").expect("an id")).expect("an id");
        let users = app.meta.database().collection::<bson::Document>(crate::app::collection::USERS);
        let user = Arc::new(users.find_one(doc! { "_id": id }).await.expect("read").expect("there"));
        let mut call = Call::new(Model::Groups, Operation::Create);
        call.body = Bson::Document(doc! { "name": "authenticated", "active": true, "user": id.to_hex() });
        let made = generic::run(&app, &mut call).await;
        assert!(made.get_document("data").is_ok(), "{made}");

        let folder = tempfile::tempdir().unwrap();
        let own = folder.path().join("api_maker");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(
            own.join("config.toml"),
            "[project]\nname = \"p\"\n\n[db]\nurl = \"postgresql://u:p@127.0.0.1:1/p\"\n",
        )
        .unwrap();
        let context = Arc::new(crate::supabase::Context::of_folder(&own, &|_| None).unwrap());
        context.set_account(id);
        app.supabase.set(Arc::clone(&context));
        let now = chrono::Utc::now().timestamp();
        let claims = serde_json::json!({ "sub": "u7", "role": "authenticated", "exp": now + 600 });
        let jwt = am_crypto::jws::sign_hs256(claims.as_object().unwrap(), context.keys.jwt_secret.as_bytes());
        let asked = |headers: bson::Document| ApiRequest { headers, ..ApiRequest::default() };

        // The anon key with a user's JWT : the API user of the group `authenticated`, the user's claims.
        let mut am = Common::of_account(Arc::clone(&user));
        let request =
            asked(doc! { "apikey": &context.keys.anon_key, "x-supabase-authorization": format!("Bearer {jwt}") });
        supabase_caller(&app, &request, &mut am).await.expect("taken");
        let api_user = am.api_user.as_ref().expect("an API user");
        assert_eq!(api_user.document.get_str("username").ok(), Some("authenticated"));
        let groups: Vec<&str> = api_user.groups.iter().filter_map(|group| group.get_str("name").ok()).collect();
        assert_eq!(groups, ["authenticated"]);
        assert_eq!(am.auth.get_document("authSupabase").ok().and_then(|claims| claims.get_str("sub").ok()), Some("u7"));

        // The anon key alone : anon, a group the account does not have.
        let mut am = Common::of_account(Arc::clone(&user));
        supabase_caller(&app, &asked(doc! { "apikey": &context.keys.anon_key }), &mut am).await.expect("taken");
        assert_eq!(am.api_user.as_ref().and_then(|user| user.document.get_str("username").ok()), Some("anon"));
        assert!(am.api_user.as_ref().is_some_and(|user| user.groups.is_empty()));

        // No key : nothing ; a key or a JWT the project does not take : refused.
        let mut am = Common::of_account(Arc::clone(&user));
        supabase_caller(&app, &asked(doc! {}), &mut am).await.expect("nothing");
        assert!(am.api_user.is_none());
        assert!(supabase_caller(&app, &asked(doc! { "apikey": "sb_publishable_nope" }), &mut am).await.is_err());
        let wrong = asked(doc! { "apikey": &context.keys.anon_key, "x-supabase-authorization": "Bearer nope" });
        assert!(supabase_caller(&app, &wrong, &mut Common::of_account(Arc::clone(&user))).await.is_err());

        // Another account of the server : the project's keys are nothing to it.
        let other = Arc::new(doc! { "_id": ObjectId::new(), "apiPath": "other" });
        let mut am = Common::of_account(other);
        supabase_caller(&app, &asked(doc! { "apikey": &context.keys.anon_key }), &mut am).await.expect("nothing");
        assert!(am.api_user.is_none());

        // `[api] enabled = false` : the keys open no API of the tables, the APIs of code stay open.
        std::fs::write(
            own.join("config.toml"),
            "[project]\nname = \"p\"\n\n[api]\nenabled = false\n\n[db]\nurl = \"postgresql://u:p@127.0.0.1:1/p\"\n",
        )
        .unwrap();
        let off = Arc::new(crate::supabase::Context::of_folder(&own, &|_| None).unwrap());
        off.set_account(id);
        app.supabase.set(Arc::clone(&off));
        for key in [off.keys.anon_key.clone(), off.keys.secret[0].clone()] {
            let mut am = Common::of_account(Arc::clone(&user));
            am.api_category = crate::consts::ApiCategory::Instances;
            let Err(thrown) = supabase_caller(&app, &asked(doc! { "apikey": &key }), &mut am).await else {
                panic!("an API of a table is open to {key}")
            };
            assert!(format!("{thrown:?}").contains(crate::supabase::DATA_API_OFF), "{thrown:?}");
            assert!(am.api_user.is_none());
            let mut am = Common::of_account(Arc::clone(&user));
            am.api_category = crate::consts::ApiCategory::CustomApis;
            supabase_caller(&app, &asked(doc! { "apikey": &key }), &mut am).await.expect("an API of code");
            assert!(am.api_user.is_some());
        }
        // A key the project does not take is still refused as such.
        let mut am = Common::of_account(Arc::clone(&user));
        am.api_category = crate::consts::ApiCategory::Instances;
        let refused = supabase_caller(&app, &asked(doc! { "apikey": "sb_publishable_nope" }), &mut am).await;
        assert!(refused.is_err_and(|thrown| !format!("{thrown:?}").contains("Data API")));
        crate::testing::drop_database(&app).await;
    }
}
