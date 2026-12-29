//! The custom APIs of the accounts (`CustomApis`, `CustomApiMUtils`) : their basic info is settings, which the
//! server runs itself and which say what the API is ([`super::code`]), their code is in versions, their sandbox of
//! their own is made anew when its packages change, and what names them follows a rename or a removal.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, strict_equals, to_text};

use super::common;
use crate::app::App;
use crate::error::Thrown;
use crate::response::Envelope;
use crate::sites::generic::{self, Call, Hooked, Operation, Origin};
use crate::sites::models::Model;

/// What the basic info of a custom API says, taken into the document (`fillOutputDataInRequestBody`). The
/// `label` is left out, as the Node.js backend leaves it out.
const FROM_BASIC_INFO: [&str; 15] = [
    "name",
    "path",
    "enableCaching",
    "acceptOnlyEncryptedData",
    "apiAccessType",
    "requestMethod",
    "reqBodySchema",
    "reqQueryParametersSchema",
    "resetCacheOnModificationOf",
    "runOnNativeProcess",
    "separateSandboxSettings",
    "fileUpload",
    "authProviders",
    "customApiTimeoutInSeconds",
    PUBLIC_ACCESS,
];

/// How an API without a token knows who calls it, for the security report. Kept only when the basic info gives it : what a
/// saved API was stays as it was.
const PUBLIC_ACCESS: &str = "publicAccess";

/// Settings of the basic info the Node.js backend did not have : `ownAuthorizationHeader` (the `Authorization` header
/// is the caller's own, for the code) and `keepRawBody` (`g.req.rawBody`). Kept only when they are on.
const OWN_SETTINGS: [&str; 2] = ["ownAuthorizationHeader", "keepRawBody"];

/// Every setting the basic info gives.
pub(super) fn given_by_basic_info() -> impl Iterator<Item = &'static str> {
    FROM_BASIC_INFO.into_iter().chain(OWN_SETTINGS)
}

/// What is wrong with what the settings of a custom API say of its callers (`publicAccess`). `None` when they say nothing.
fn public_access_problem(said: Option<&Bson>) -> Option<String> {
    let said = said.filter(|said| !matches!(said, Bson::Null | Bson::Undefined))?;
    let text = |name: &str| said.as_document().and_then(|said| said.get_str(name).ok()).unwrap_or_default().trim();
    let checks = crate::security::PUBLIC_CHECKS;
    if !checks.contains(&text("check")) {
        return Some(format!("publicAccess.check is one of '{}'.", checks.join("', '")));
    }
    if text("reason").is_empty() {
        return Some(
            "publicAccess.reason says who calls the API, and why it sends no token : 'Called by Stripe'.".to_owned(),
        );
    }
    let is_stored = text("check") == crate::security::STORED_KEY;
    (is_stored && (text("table").is_empty() || text("column").is_empty())).then(|| {
        "publicAccess.table and publicAccess.column say where the keys of the callers stand : 'users' and 'apiTokenHash'.".to_owned()
    })
}

/// What is wrong with a path which holds values (`/users/:id`) : a part named `:` without a name, a name which is no
/// name or which every custom API has already, a name twice. `None` for a right path, and for a path without values.
#[must_use]
pub(super) fn path_problem(path: &str) -> Option<String> {
    let mut names: Vec<&str> = Vec::new();
    for part in path.split('/') {
        let Some(name) = part.strip_prefix(':') else { continue };
        if crate::custom::RESERVED_PATH_NAMES.contains(&name) {
            return Some(format!(
                "The path {path} names a value {name}, which every custom API has already : name it otherwise."
            ));
        }
        if !crate::custom::is_path_name(name) {
            return Some(format!(
                "The path {path} has a part :{name} : a part which takes a value is : and a name of letters, digits and _, like /users/:id."
            ));
        }
        if names.contains(&name) {
            return Some(format!("The path {path} names the value {name} twice."));
        }
        names.push(name);
    }
    None
}

/// Whether two paths take the same requests, and none is surer than the other : as many parts, each part the same
/// text or a value in one of them, as many parts of text in each. `/users/:id` and `/users/:name` do ; `/users/:id`
/// and `/users/me` do not (the text wins for `/users/me`).
#[must_use]
pub(super) fn paths_clash(one: &str, other: &str) -> bool {
    let (a, b): (Vec<&str>, Vec<&str>) = (one.split('/').collect(), other.split('/').collect());
    let texts = |parts: &[&str]| parts.iter().filter(|part| !part.starts_with(':')).count();
    a.len() == b.len()
        && texts(&a) == texts(&b)
        && a.iter().zip(&b).all(|(x, y)| x == y || x.starts_with(':') || y.starts_with(':'))
}

/// Another active API of the account with the method whose path holds values and takes the requests of this one.
async fn clash_of(
    app: &Arc<App>,
    user: &Document,
    body: &Document,
    id: Option<&Bson>,
) -> Result<Option<String>, Thrown> {
    let path = body.get_str("path").unwrap_or_default();
    let (Ok(user_id), Ok(method)) = (user.get_object_id("_id"), body.get_str("requestMethod")) else { return Ok(None) };
    if !path.contains("/:") {
        return Ok(None);
    }
    let others = app
        .find(
            crate::app::collection::CUSTOM_APIS,
            doc! { "user": user_id, "requestMethod": method, "active": true, "path": { "$regex": "/:" } },
        )
        .await?;
    let this = id.map(to_text).unwrap_or_default();
    Ok(others
        .iter()
        .filter(|other| other.get("_id").map(to_text).unwrap_or_default() != this)
        .find(|other| other.get_str("path").is_ok_and(|theirs| theirs != path && paths_clash(theirs, path)))
        .map(|other| {
            format!(
                "The path {path} takes the same requests as the path {} of the custom API {} : make one of them surer, like /users/me before /users/:id.",
                other.get_str("path").unwrap_or_default(),
                other.get_str("name").unwrap_or_default()
            )
        }))
}

/// The category the names of custom APIs carry in the names of web socket events (`EAPICategoryNames.CUSTOM_APIS`).
const CUSTOM_APIS: &str = "Custom APIs";

/// The steps before a route.
pub(crate) async fn pre(app: &Arc<App>, call: &mut Call) -> Hooked {
    common::guid_to_id(app, call).await?;
    if !call.operation.saves() {
        return Ok(None);
    }
    model_data_change(app, call).await?;
    if let Some(validation) = call.spec().validation {
        common::validate(app, call, validation).await?;
    }
    Ok(None)
}

/// `CustomApiMUtils.modelDataChange`.
async fn model_data_change(app: &Arc<App>, call: &mut Call) -> Result<(), Thrown> {
    // A list has no basic info of its own : the Node.js backend finds no account to fail on before it.
    if !matches!(call.body, Bson::Document(_)) {
        return Err(common::js_error("Error", "Please provide custom API BasicInfo."));
    }
    let account = common::account_of_save(app, call).await?;
    let user = Document::clone(account.or_thrown()?);
    let operation = call.operation;
    // A save which is only checked ends no sandbox and compiles nothing for later.
    let checking = call.checking;
    let id = call
        .body_document()
        .and_then(|body| body.get("_id"))
        .filter(|id| is_truthy(id))
        .cloned()
        .or_else(|| call.id.clone().map(Bson::String));
    let of_a_pull = common::of_a_pull(call);
    let Some(body) = call.body.as_document_mut() else {
        return Err(common::js_error("Error", "Please provide custom API BasicInfo."));
    };
    // A custom API is saved with its basic info : without it the compiler would refuse `undefined`.
    if !matches!(body.get("functionBasicInfo"), Some(Bson::String(info)) if !am_value::js::value::trim(info).is_empty())
    {
        return Err(common::js_error("Error", "Please provide custom API BasicInfo."));
    }
    // The Basic Info is TypeScript, whatever the code of the API is written in : the server runs it itself.
    common::compile_settings(body, "functionBasicInfo").await?;
    let made = am_tools_client::Compiled {
        code: body.get_str("functionBasicInfoJS").unwrap_or_default().to_owned(),
        map: body.get_str("functionBasicInfoMap").unwrap_or_default().to_owned(),
    };
    let output = super::code::exported(app, "CUSTOM_API_JSON", &user, &made).await?;
    if !is_truthy(&output) {
        return Err(common::js_error("Error", "Unable to retrieve data from basic info."));
    }
    for key in FROM_BASIC_INFO {
        if key == PUBLIC_ACCESS {
            match am_value::js::value::get_path(&output, key) {
                Some(Bson::Document(given)) => body.insert(key, given.clone()),
                _ => body.remove(key),
            };
            continue;
        }
        let value = am_value::js::value::get_path(&output, key)
            .cloned()
            .filter(|value| !matches!(value, Bson::Undefined))
            .unwrap_or(Bson::Null);
        body.insert(key, value);
    }
    if !body.get("authProviders").is_some_and(is_truthy) {
        body.insert("authProviders", Bson::Null);
    }
    common::clear_removed(app, Model::CustomApis, operation, id.as_ref(), body, &[PUBLIC_ACCESS]).await?;
    // Settings the basic info gives only when they are on : an API which never had one is saved as it always was.
    for key in OWN_SETTINGS {
        if am_value::js::value::get_path(&output, key) == Some(&Bson::Boolean(true)) {
            body.insert(key, true);
        } else {
            body.remove(key);
        }
    }
    // Who calls an API without a token is said in words API Maker knows. (A pull of git takes what the repository holds as
    // it is : the security report tells it then.)
    if !of_a_pull && let Some(refused) = public_access_problem(am_value::js::value::get_path(&output, "publicAccess")) {
        return Err(common::bad_request(refused));
    }
    // A path which holds values (`/users/:id`) : its names are names, and no other API of the account with its method
    // takes the same requests. A pull of git takes what the repository holds as it is.
    if let Some(refused) = path_problem(body.get_str("path").unwrap_or_default()) {
        return Err(common::bad_request(refused));
    }
    if call.origin != Origin::GitPull
        && let Some(refused) = clash_of(app, &user, body, id.as_ref()).await?
    {
        return Err(common::bad_request(refused));
    }
    // The sandboxes of its own an API names can be made : a runtime of the language of its code, a version API Maker
    // runs it in, packages of its registry, a Dockerfile, a sandbox count, a restart. They are the sandboxes of its
    // group : what they are made of is said once among the custom APIs of the group (a pull of git takes what the
    // repository holds as it is).
    if let Some(family) = am_sandbox::Family::of_language(crate::code::language_of(body).as_deref()) {
        let runtime = crate::code::runtime_of(body);
        let separate = body.get_document("separateSandboxSettings").ok();
        if call.origin != Origin::GitPull
            && let Some(refused) =
                crate::sandbox_env::refuse_conflict(app, &user, family, runtime.as_deref(), separate, id.as_ref())
                    .await?
        {
            return Err(common::bad_request(refused));
        }
        // The group as it is once the API is saved : its version and packages are the ones of the runtime it runs.
        let saving = id.clone().unwrap_or(Bson::Null);
        let group =
            crate::sandbox_env::group_settings(app, &user, family, runtime.as_deref(), separate, Some(&saving)).await?;
        if let Some(refused) =
            crate::sandbox_env::refuse_separate(app, &user, family, runtime.as_deref(), separate, group.as_ref())
        {
            return Err(common::bad_request(refused));
        }
    }

    let old: Option<Document> = match &id {
        Some(id) => {
            let filter = generic::cast_filter(Model::CustomApis, &doc! { "_id": id.clone() })?;
            generic::documents(app, Model::CustomApis)
                .await
                .find_one(filter)
                .await
                .map_err(|error| Thrown::exception(error.to_string()))?
        }
        None => None,
    };
    // A setting turned off is written off : the change does not keep what the API had.
    if let (Some(old), Some(body)) = (&old, call.body.as_document_mut()) {
        for key in OWN_SETTINGS {
            if !body.contains_key(key) && old.get_bool(key).unwrap_or(false) {
                body.insert(key, false);
            }
        }
    }
    let Some(body) = call.body.as_document_mut() else {
        return Err(common::js_error("Error", "Please provide custom API BasicInfo."));
    };
    let old_settings =
        |old: &Option<Document>| old.as_ref().and_then(|old| old.get_document("separateSandboxSettings").ok()).cloned();
    let admin = user.get("_id").map(to_text).unwrap_or_default();
    let removal = |settings: &Document| {
        let separate = settings.get("enableSeparateSandboxForThis").cloned().unwrap_or(Bson::Undefined);
        let all = settings
            .get_document("packages")
            .ok()
            .and_then(|packages| packages.get("allowAllPackagesOfAdmin"))
            .filter(|all| !am_value::js::value::is_nullish(all))
            .cloned()
            .unwrap_or(Bson::Boolean(false));
        serde_json::json!({
            "adminId": admin,
            "enableSeparateSandboxForThisClusterParam": json_of(&separate),
            "allowAllPackagesOfAdmin": json_of(&all),
        })
    };
    let separate_now = body
        .get_document("separateSandboxSettings")
        .ok()
        .is_some_and(|settings| settings.get("enableSeparateSandboxForThis").is_some_and(is_truthy));
    let mut removals = Vec::new();
    if separate_now {
        let mut remove = false;
        if id.is_some() {
            let Some(old) = &old else {
                return Err(common::js_error(
                    "TypeError",
                    "Cannot read properties of null (reading 'separateSandboxSettings')",
                ));
            };
            // The packages of both, with what is not said as `false`.
            let packages_of = |settings: Option<&Document>| -> Document {
                let mut packages =
                    settings.and_then(|settings| settings.get_document("packages").ok()).cloned().unwrap_or_default();
                if packages.get("allowAllPackagesOfAdmin").is_none_or(am_value::js::value::is_nullish) {
                    packages.insert("allowAllPackagesOfAdmin", false);
                }
                packages
            };
            let new_packages = packages_of(body.get_document("separateSandboxSettings").ok());
            if let Ok(settings) = body.get_document_mut("separateSandboxSettings") {
                settings.insert("packages", new_packages.clone());
            }
            let old_settings_value = old.get_document("separateSandboxSettings").ok().cloned();
            let old_packages = packages_of(old_settings_value.as_ref());
            if am_value::json::to_string(&Bson::Document(old_packages.clone()))
                != am_value::json::to_string(&Bson::Document(new_packages.clone()))
            {
                remove = true;
            }
            let old_separate = old_settings_value
                .as_ref()
                .and_then(|settings| settings.get("enableSeparateSandboxForThis"))
                .cloned()
                .unwrap_or(Bson::Undefined);
            let new_separate = body
                .get_document("separateSandboxSettings")
                .ok()
                .and_then(|settings| settings.get("enableSeparateSandboxForThis"))
                .cloned()
                .unwrap_or(Bson::Undefined);
            if !strict_equals(&old_separate, &new_separate)
                || !strict_equals(
                    old_packages.get("allowAllPackagesOfAdmin").unwrap_or(&Bson::Undefined),
                    new_packages.get("allowAllPackagesOfAdmin").unwrap_or(&Bson::Undefined),
                )
            {
                remove = true;
            }
        }
        if remove {
            if let Some(settings) = old_settings(&old)
                .filter(|settings| settings.get("enableSeparateSandboxForThis").is_some_and(is_truthy))
            {
                removals.push(removal(&settings));
            }
            if let Ok(settings) = body.get_document("separateSandboxSettings") {
                removals.push(removal(settings));
            }
        }
    } else if let Some(settings) =
        old_settings(&old).filter(|settings| settings.get("enableSeparateSandboxForThis").is_some_and(is_truthy))
    {
        removals.push(removal(&settings));
    }
    if !checking {
        for data in removals {
            app.events.cluster_event("REMOVE_SANDBOX_OF_ADMIN_USER", data).await;
        }
    }
    common::settle_versions(operation, body, "functionCode").await?;
    if checking {
        return Ok(());
    }
    // The image of its own group of separate sandboxes is made ready now, in the background : its first request does
    // not wait for it.
    crate::code::warm_up(
        app,
        crate::code::Saved {
            user: user.get("_id").cloned().unwrap_or(Bson::Null),
            language: crate::code::language_of(body),
            runtime: crate::code::runtime_of(body),
            separate: body.get_document("separateSandboxSettings").ok().cloned(),
            saving: Some(id.clone().unwrap_or(Bson::Null)),
            what: format!("custom API {}", body.get_str("name").unwrap_or_default()),
            native: body.get("runOnNativeProcess").is_some_and(is_truthy),
        },
    );
    Ok(())
}

/// A value of BSON as the JSON of an event.
fn json_of(value: &Bson) -> serde_json::Value {
    serde_json::from_str(&am_value::json::to_string(value)).unwrap_or(serde_json::Value::Null)
}

/// The steps after a route.
pub(crate) async fn post(app: &Arc<App>, call: &mut Call, answer: &mut Envelope) -> Hooked {
    let succeeded = answer.get("success").is_some_and(is_truthy);
    // `renameCustomApiInDependenciesHook`.
    if matches!(call.operation, Operation::Change | Operation::Replace) && succeeded {
        let old = call.old.as_ref().and_then(|old| old.get("name")).cloned().unwrap_or(Bson::Undefined);
        let filter = generic::cast_filter(
            Model::CustomApis,
            &doc! { "_id": call.id.clone().map_or(Bson::Undefined, Bson::String) },
        )?;
        let stored = generic::documents(app, Model::CustomApis)
            .await
            .find_one(filter)
            .await
            .map_err(|error| Thrown::exception(error.to_string()))?;
        if let Some(stored) = stored {
            let new = stored.get("name").cloned().unwrap_or(Bson::Undefined);
            if !strict_equals(&old, &new) {
                rename_in_dependencies(app, &old, &new, stored.get("user").unwrap_or(&Bson::Undefined)).await?;
            }
        }
    }
    // `customApiDeletedPost`.
    if call.operation == Operation::Remove && succeeded && call.origin != Origin::GitPull {
        match answer.get("data").cloned() {
            Some(Bson::Document(removed)) => {
                remove_from_dependencies(app, &removed).await?;
                if let Ok(settings) = removed.get_document("separateSandboxSettings")
                    && settings.get("enableSeparateSandboxForThis").is_some_and(is_truthy)
                {
                    let all = settings
                        .get_document("packages")
                        .ok()
                        .and_then(|packages| packages.get("allowAllPackagesOfAdmin"))
                        .filter(|all| !am_value::js::value::is_nullish(all))
                        .cloned()
                        .unwrap_or(Bson::Boolean(false));
                    let data = serde_json::json!({
                        "adminId": json_of(removed.get("user").unwrap_or(&Bson::Undefined)),
                        "enableSeparateSandboxForThisClusterParam": json_of(settings.get("enableSeparateSandboxForThis").unwrap_or(&Bson::Undefined)),
                        "allowAllPackagesOfAdmin": json_of(&all),
                    });
                    app.events.cluster_event("REMOVE_SANDBOX_OF_ADMIN_USER", data).await;
                }
            }
            _ => {
                return Err(common::js_error(
                    "TypeError",
                    "Cannot read properties of null (reading 'separateSandboxSettings')",
                ));
            }
        }
    }
    if matches!(
        call.operation,
        Operation::Create | Operation::Change | Operation::Replace | Operation::Remove | Operation::RemoveMany
    ) {
        return super::local_client::data_modified(app, call, answer).await;
    }
    Ok(None)
}

/// Replaces the texts of a list of the query parameters equal to `old` with `new` : whether one was.
fn rename_in_list(holder: &mut Document, list: &str, old: &str, new: &str) -> bool {
    let Ok(params) = holder.get_document_mut("queryParams") else { return false };
    let Ok(items) = params.get_array_mut(list) else { return false };
    let mut changed = false;
    for item in items.iter_mut() {
        if item.as_str() == Some(old) {
            *item = Bson::String(new.to_owned());
            changed = true;
        }
    }
    changed
}

/// Removes the texts of a list of the query parameters equal to `name` : whether one was.
fn remove_from_list(holder: &mut Document, list: &str, name: &str) -> bool {
    let Ok(params) = holder.get_document_mut("queryParams") else { return false };
    let Ok(items) = params.get_array_mut(list) else { return false };
    let before = items.len();
    items.retain(|item| item.as_str() != Some(name));
    items.len() != before
}

/// `renameCustomApiInDependencies` : events, web socket events, test cases, groups and log profiles name the new
/// name.
async fn rename_in_dependencies(app: &App, old: &Bson, new: &Bson, user: &Bson) -> Result<(), Thrown> {
    let (old_name, new_name) = (common::js_text(Some(old)), common::js_text(Some(new)));
    for mut event in common::of_account(app, Model::AmEvents, user).await? {
        let mut changed = false;
        if let Ok(triggers) = event.get_array_mut("triggerOnApis") {
            for trigger in triggers.iter_mut().filter_map(Bson::as_document_mut) {
                if trigger.get("customApiName").is_some_and(|name| strict_equals(name, old)) {
                    trigger.insert("customApiName", new.clone());
                    changed = true;
                }
            }
        }
        if changed {
            let id = event.get("_id").cloned().unwrap_or(Bson::Null);
            common::update_one(app, Model::AmEvents, &id, event).await?;
        }
    }
    for model in [Model::WebSocketEvents, Model::AmTestCases] {
        common::update_many(
            app,
            model,
            doc! { "customApiName": old.clone(), "user": user.clone() },
            doc! { "customApiName": new.clone() },
        )
        .await?;
    }
    let (old_ws, new_ws) = (format!("{CUSTOM_APIS}:{old_name}"), format!("{CUSTOM_APIS}:{new_name}"));
    for mut group in common::of_account(app, Model::Groups, user).await? {
        let mut changed = rename_in_list(&mut group, "customApiNames", &old_name, &new_name);
        changed |= rename_in_list(&mut group, "webSocketEventNames", &old_ws, &new_ws);
        if changed {
            let id = group.get("_id").cloned().unwrap_or(Bson::Null);
            common::update_one(app, Model::Groups, &id, group).await?;
        }
    }
    for mut profile in common::of_account(app, Model::LogProfiles, user).await? {
        let mut changed = rename_in_list(&mut profile, "customApiNames", &old_name, &new_name);
        changed |= rename_in_list(&mut profile, "webSocketEventNames", &old_ws, &new_ws);
        // A renamed key goes to the end of its object, as `delete` and a new key do in JavaScript.
        if let Ok(logged) = profile.get_document_mut("webSocketEventsLog") {
            let keys: Vec<String> = logged
                .keys()
                .filter(|key| {
                    let parts: Vec<&str> = key.split(':').collect();
                    parts.first() == Some(&CUSTOM_APIS) && parts.get(1) == Some(&old_name.as_str())
                })
                .cloned()
                .collect();
            for key in keys {
                let value = logged.remove(&key).unwrap_or(Bson::Undefined);
                logged.insert(key.replacen(&old_ws, &new_ws, 1), value);
                changed = true;
            }
        }
        if let Ok(logged) = profile.get_document_mut("functionsLog")
            && let Some(value) = logged.remove(&old_name)
        {
            logged.insert(new_name.clone(), value);
            changed = true;
        }
        if changed {
            let id = profile.get("_id").cloned().unwrap_or(Bson::Null);
            common::update_one(app, Model::LogProfiles, &id, profile).await?;
        }
    }
    Ok(())
}

/// `removeCustomApiFromDependencies` : the triggers of events, the web socket events, the names in groups and log
/// profiles, and the test cases of a removed custom API.
async fn remove_from_dependencies(app: &App, removed: &Document) -> Result<(), Thrown> {
    let user = removed.get("user").cloned().unwrap_or(Bson::Undefined);
    let name_value = removed.get("name").cloned().unwrap_or(Bson::Undefined);
    let name = common::js_text(Some(&name_value));
    for mut event in common::of_account(app, Model::AmEvents, &user).await? {
        let Ok(triggers) = event.get_array_mut("triggerOnApis") else { continue };
        let before = triggers.len();
        triggers.retain(|trigger| {
            let Some(trigger) = trigger.as_document() else { return true };
            !(trigger.get_str("apiCategory").ok() == Some("CUSTOM_APIS")
                && trigger.get("customApiName").is_some_and(|api| strict_equals(api, &name_value)))
        });
        if triggers.len() != before {
            let id = event.get("_id").cloned().unwrap_or(Bson::Null);
            common::update_one(app, Model::AmEvents, &id, event).await?;
        }
    }
    common::delete_many(
        app,
        Model::WebSocketEvents,
        doc! { "customApiName": name_value.clone(), "user": user.clone() },
    )
    .await?;
    let ws_name = format!("{CUSTOM_APIS}:{name}");
    for mut group in common::of_account(app, Model::Groups, &user).await? {
        let mut changed = remove_from_list(&mut group, "customApiNames", &name);
        changed |= remove_from_list(&mut group, "webSocketEventNames", &ws_name);
        if changed {
            let id = group.get("_id").cloned().unwrap_or(Bson::Null);
            common::update_one(app, Model::Groups, &id, group).await?;
        }
    }
    for mut profile in common::of_account(app, Model::LogProfiles, &user).await? {
        let mut changed = remove_from_list(&mut profile, "customApiNames", &name);
        changed |= remove_from_list(&mut profile, "webSocketEventNames", &ws_name);
        if let Ok(logged) = profile.get_document_mut("webSocketEventsLog") {
            let keys: Vec<String> = logged
                .keys()
                .filter(|key| {
                    let parts: Vec<&str> = key.split(':').collect();
                    parts.first() == Some(&CUSTOM_APIS) && parts.get(1) == Some(&name.as_str())
                })
                .cloned()
                .collect();
            for key in keys {
                logged.remove(&key);
                changed = true;
            }
        }
        if let Ok(logged) = profile.get_document_mut("functionsLog")
            && logged.remove(&name).is_some()
        {
            changed = true;
        }
        if changed {
            let id = profile.get("_id").cloned().unwrap_or(Bson::Null);
            common::update_one(app, Model::LogProfiles, &id, profile).await?;
        }
    }
    common::delete_many(app, Model::AmTestCases, doc! { "customApiName": name_value, "user": user }).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_calls_a_public_api_is_said_in_known_words() {
        let problem = |said: Bson| public_access_problem(Some(&said)).unwrap_or_default();
        for check in crate::security::PUBLIC_CHECKS {
            let said = bson::bson!({ "check": check, "reason": "Called by Stripe", "table": "users", "column": "apiTokenHash" });
            assert_eq!(problem(said), "", "{check}");
            // Only keys which stand in a table have to say where.
            let without_a_place = problem(bson::bson!({ "check": check, "reason": "Called by Stripe" }));
            assert_eq!(without_a_place.is_empty(), check != crate::security::STORED_KEY, "{check} : {without_a_place}");
        }
        let no_column = bson::bson!({ "check": "STORED_KEY", "reason": "Programs", "table": "users" });
        assert!(problem(no_column).starts_with("publicAccess.table and publicAccess.column say where"));
        assert_eq!((public_access_problem(None), public_access_problem(Some(&Bson::Null))), (None, None));
        for said in [
            bson::bson!("SIGNATURE"),
            bson::bson!({ "check": "signature", "reason": "x" }),
            bson::bson!({ "reason": "x" }),
        ] {
            assert_eq!(problem(said), "publicAccess.check is one of 'SIGNATURE', 'SHARED_KEY', 'STORED_KEY', 'NONE'.");
        }
        assert!(
            problem(bson::bson!({ "check": "NONE", "reason": " " })).starts_with("publicAccess.reason says who calls")
        );
    }

    #[test]
    fn a_path_with_values_names_each_value_once_with_a_name() {
        assert_eq!(path_problem("/users/5"), None);
        assert_eq!(path_problem("/users/:id/cards/:card"), None);
        assert!(path_problem("/users/:").is_some_and(|said| said.contains("letters, digits and _")));
        assert!(path_problem("/users/:9").is_some());
        assert!(path_problem("/users/:a-b").is_some());
        assert!(path_problem("/users/:tail").is_some_and(|said| said.contains("every custom API has already")));
        assert!(path_problem("/users/:id/x/:id").is_some_and(|said| said.contains("twice")));
    }

    #[test]
    fn two_paths_clash_when_they_take_the_same_requests_and_none_is_surer() {
        assert!(paths_clash("/users/:id", "/users/:name"));
        assert!(paths_clash("/a/:x/b", "/a/c/:y"));
        assert!(!paths_clash("/users/:id", "/users/me"), "the text is surer");
        assert!(!paths_clash("/users/:id", "/users/:id/cards"), "not as many parts");
        assert!(!paths_clash("/users/:id", "/orders/:id"));
    }
}
