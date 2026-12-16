//! The events, the web socket events and the schedulers of the accounts (`AmEvents`, `WebSocketEvents`,
//! `Schedulers`) : their names, what they are triggered by, their code in versions, and what names them in the
//! log profiles and groups.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, strict_equals, to_text};

use super::common;
use crate::app::{App, collection};
use crate::error::Thrown;
use crate::response::Envelope;
use crate::sites::generic::{self, Call, Hooked, Operation, Origin};
use crate::sites::models::Model;

/// The category web socket events carry in the names of log profiles and groups (`EAPICategoryNames`).
const WEB_SOCKET_EVENT: &str = "WebSocket Events";

/// An error of the request with the status of a bad request, as the hooks throw them (a list of errors).
fn refused(message: impl Into<String>) -> Thrown {
    common::bad_request(message)
}

/// The steps before a route.
pub(crate) async fn pre(app: &Arc<App>, call: &mut Call) -> Hooked {
    common::guid_to_id(app, call).await?;
    if !call.operation.saves() {
        return Ok(None);
    }
    match call.model {
        Model::AmEvents => {
            event_data_change(app, call).await?;
            validate(app, call).await?;
            event_names(app, call).await?;
            warm_up_listeners(app, call);
        }
        Model::WebSocketEvents => {
            validate(app, call).await?;
            web_socket_data_change(app, call).await?;
            web_socket_names(app, call).await?;
        }
        _ => {
            scheduler_data_change(app, call).await?;
            validate(app, call).await?;
            run_on_of_save(call)?;
            if let Some(body) = call.body_document() {
                crate::code::warm_up(
                    app,
                    crate::code::Saved {
                        user: body.get("user").cloned().unwrap_or(Bson::Null),
                        language: crate::code::language_of(body),
                        runtime: crate::code::runtime_of(body),
                        separate: None,
                        saving: None,
                        what: format!("scheduler {}", body.get_str("name").unwrap_or_default()),
                        native: body.get("runOnNativeProcess").is_some_and(is_truthy),
                    },
                );
            }
        }
    }
    Ok(None)
}

/// `runOn` of a scheduler which is saved : where it runs ([`crate::jobs::schedulers::RUN_ON`]), or nothing (one server).
fn run_on_of_save(call: &Call) -> Result<(), Thrown> {
    let Some(body) = call.body_document() else { return Ok(()) };
    let given = body.get("runOn").or_else(|| body.get_document("$set").ok().and_then(|set| set.get("runOn")));
    match given {
        None | Some(Bson::Null | Bson::Undefined) => Ok(()),
        Some(Bson::String(run_on)) if crate::jobs::schedulers::RUN_ON.contains(&run_on.as_str()) => Ok(()),
        Some(_) => Err(refused("runOn of a scheduler is ONE_SERVER, EVERY_SERVER or EVERY_RUNNER.")),
    }
}

/// The images the listeners of an event name are made ready now, in the background.
fn warm_up_listeners(app: &Arc<App>, call: &Call) {
    let Some(body) = call.body_document() else { return };
    let user = body.get("user").cloned().unwrap_or(Bson::Null);
    let event = body.get_str("name").unwrap_or_default();
    for listener in body
        .get_array("eventListeners")
        .map(|listeners| listeners.as_slice())
        .unwrap_or_default()
        .iter()
        .filter_map(Bson::as_document)
    {
        crate::code::warm_up(
            app,
            crate::code::Saved {
                user: user.clone(),
                language: crate::code::language_of(listener),
                runtime: crate::code::runtime_of(listener),
                separate: None,
                saving: None,
                what: format!("listener {} of the event {event}", listener.get_str("name").unwrap_or_default()),
                native: listener.get("runOnNativeProcess").is_some_and(is_truthy),
            },
        );
    }
}

async fn validate(app: &App, call: &mut Call) -> Result<(), Thrown> {
    if let Some(validation) = call.spec().validation {
        common::validate(app, call, validation).await?;
    }
    Ok(())
}

/// The id of the document a save is about (`body?._id || params.id`).
fn id_of_save(call: &Call) -> Option<Bson> {
    call.body_document()
        .and_then(|body| body.get("_id"))
        .filter(|id| is_truthy(id))
        .cloned()
        .or_else(|| call.id.clone().map(Bson::String))
}

/// A name without a `/` at its start and its end (`body.name = body.name || ''` and the replacements).
fn tidy_name(body: &mut Document) -> Result<String, Thrown> {
    let name = match body.get("name") {
        Some(value) if is_truthy(value) => match value {
            Bson::String(text) => text.clone(),
            _ => return Err(common::js_error("TypeError", "body.name.startsWith is not a function")),
        },
        _ => String::new(),
    };
    let mut name = name;
    if name.starts_with('/') {
        name = name.replacen('/', "", 1);
    }
    if name.ends_with('/') {
        name.pop();
    }
    body.insert("name", name.as_str());
    Ok(name)
}

/// The other documents of the model of an account, all of them, active or not (`findCacheOriginal`).
async fn others(
    app: &App,
    model: Model,
    user: Option<&Bson>,
    id: Option<&Bson>,
) -> Result<Arc<[Arc<Document>]>, Thrown> {
    let mut filter = doc! { "user": user.cloned().unwrap_or(Bson::Undefined) };
    if let Some(id) = id {
        filter.insert("_id", doc! { "$ne": id.clone() });
    }
    let filter = generic::cast_filter(model, &filter)?;
    app.find(model.spec().collection, filter).await
}

/// Whether two names of events of an account can not both be there : one holds the other.
pub(crate) fn names_clash(name: &str, other: &str) -> bool {
    other.contains(name) || name.contains(other)
}

/// `AMEventsMUtils.modelDataChange`.
async fn event_data_change(app: &App, call: &mut Call) -> Result<(), Thrown> {
    let operation = call.operation;
    let id = id_of_save(call);
    let Some(body) = call.body.as_document_mut() else {
        return Err(common::js_error("TypeError", "body.name.startsWith is not a function"));
    };
    let name = tidy_name(body)?;
    if let Ok(listeners) = body.get_array_mut("eventListeners") {
        for listener in listeners.iter_mut() {
            let Bson::Document(listener) = listener else {
                return Err(common::js_error("TypeError", "Cannot read properties of null (reading 'versions')"));
            };
            if !listener.get("versions").is_some_and(is_truthy) {
                listener.insert("versions", Vec::<Bson>::new());
            }
            common::settle_versions(operation, listener, "apiCodeStr").await?;
        }
    }
    // A name which holds another one, or is held by one, can not be told apart in the tree of events.
    let user = body.get("user").cloned();
    for other in others(app, Model::AmEvents, user.as_ref(), id.as_ref()).await?.iter() {
        let other_name = other.get("name").filter(|name| is_truthy(name)).map(to_text).unwrap_or_default();
        if names_clash(&name, &other_name) {
            return Err(refused("Please provide valid event name. Event name can not contain another event name."));
        }
    }
    // What a new event is triggered by has to be there.
    if operation == Operation::Create
        && let Ok(triggers) = body.get_array("triggerOnApis")
    {
        let user = user.unwrap_or(Bson::Undefined);
        for trigger in triggers.clone() {
            let Some(trigger) = trigger.as_document() else { continue };
            let field = |name: &str| trigger.get(name).cloned().unwrap_or(Bson::Undefined);
            match trigger.get_str("apiCategory").unwrap_or_default() {
                "INSTANCES" => {
                    let filter = generic::cast_filter(
                        Model::Instances,
                        &doc! { "name": field("instanceName"), "user": user.clone(), "active": true },
                    )?;
                    if app.find_one(collection::INSTANCES, filter).await?.is_none() {
                        return Err(refused(format!(
                            "Unable to find instance with name [{}].",
                            common::js_text(trigger.get("instanceName"))
                        )));
                    }
                }
                "CUSTOM_APIS" => {
                    let filter = generic::cast_filter(
                        Model::CustomApis,
                        &doc! { "name": field("customApiName"), "user": user.clone() },
                    )?;
                    if app.find_one(collection::CUSTOM_APIS, filter).await?.is_none() {
                        // The Node.js backend names what it did not find : `null`.
                        return Err(refused("Unable to find custom api with name [null]."));
                    }
                }
                "SYSTEM_APIS" => {
                    let name = common::js_text(trigger.get("systemApiName"));
                    if !crate::sites::api_docs::is_api_id(&name) {
                        return Err(refused(format!("Unable to find system api [{name}].")));
                    }
                }
                _ => {}
            }
        }
    }
    Ok(())
}

/// What the triggers of an event name has to be there (`EventSaveUtils.eventSavePreHook`).
async fn event_names(app: &App, call: &Call) -> Result<(), Thrown> {
    let Some(body) = call.body_document() else { return Ok(()) };
    let Some(Bson::Array(triggers)) = body.get("triggerOnApis").filter(|triggers| is_truthy(triggers)) else {
        return Ok(());
    };
    let user = body.get("user");
    for trigger in triggers {
        named_target(app, trigger.as_document(), user).await?;
    }
    Ok(())
}

/// What an event or a web socket event is about has to be there, by its category.
async fn named_target(app: &App, target: Option<&Document>, user: Option<&Bson>) -> Result<(), Thrown> {
    let field = |name: &str| target.and_then(|target| target.get(name));
    match field("apiCategory").and_then(Bson::as_str).unwrap_or_default() {
        "INSTANCES" => common::instance_named(app, field("instanceName"), user).await,
        "CUSTOM_APIS" => common::custom_api_named(app, field("customApiName"), user).await,
        "SYSTEM_APIS" => common::system_api_with_id(field("systemApiName")),
        _ => Ok(()),
    }
}

/// `WebSocketEventsMUtils.modelDataChange`.
async fn web_socket_data_change(app: &App, call: &mut Call) -> Result<(), Thrown> {
    let operation = call.operation;
    let id = id_of_save(call);
    let Some(body) = call.body.as_document_mut() else {
        return Err(common::js_error("TypeError", "body.name.startsWith is not a function"));
    };
    // Not every web socket event has code.
    if body.get("canUserConnectViaWSCode").is_some_and(is_truthy) {
        common::settle_versions(operation, body, "canUserConnectViaWSCode").await?;
    }
    let mut name = tidy_name(body)?;
    // The name is the folder in git : an older event without one is named by its guid.
    if name.is_empty() {
        if let Some(guid) = body.get("guid").filter(|guid| is_truthy(guid)).cloned() {
            name = to_text(&guid);
            body.insert("name", guid);
        } else {
            body.insert("name", body.get("guid").cloned().unwrap_or(Bson::Undefined));
        }
    }
    if name.is_empty() {
        return Err(Thrown::Errors(vec![doc! { "message": "Please provide websocket events name." }]));
    }
    let category = body.get_str("apiCategory").ok().map(str::to_owned);
    let user = body.get("user").cloned();
    for other in others(app, Model::WebSocketEvents, user.as_ref(), id.as_ref()).await?.iter() {
        let other_name = other.get("name").filter(|name| is_truthy(name)).map(to_text).unwrap_or_default();
        if other_name == name {
            return Err(refused(
                "Please provide valid websocket event name. Event name is already used by another event.",
            ));
        }
        let both_trees = category.as_deref() == Some("WEB_SOCKET_EVENT")
            && other.get_str("apiCategory").ok() == Some("WEB_SOCKET_EVENT");
        if both_trees && !other_name.is_empty() && (other_name.contains(&name) || name.contains(&other_name)) {
            return Err(refused(
                "Please provide valid websocket event name. Event name can not contain another event name.",
            ));
        }
    }
    Ok(())
}

/// What a web socket event is about has to be there (`WebSocketEventSaveUtils`).
async fn web_socket_names(app: &App, call: &Call) -> Result<(), Thrown> {
    let Some(body) = call.body_document() else { return Ok(()) };
    named_target(app, Some(body), body.get("user")).await
}

/// `Schedulers.modelDataChange`.
async fn scheduler_data_change(app: &App, call: &mut Call) -> Result<(), Thrown> {
    let operation = call.operation;
    let Some(body) = call.body.as_document_mut() else {
        return common::settle_versions(operation, &mut Document::new(), "schedulerCode").await;
    };
    common::settle_versions(operation, body, "schedulerCode").await?;
    let intervals = match body.get("intervalArr") {
        Some(Bson::Array(intervals)) if !intervals.is_empty() => intervals.clone(),
        _ => return Err(Thrown::Errors(vec![doc! { "message": "Please Provide Interval." }])),
    };
    if !intervals.iter().any(|interval| {
        interval.as_document().and_then(|interval| interval.get("active")) == Some(&Bson::Boolean(true))
    }) {
        return Err(Thrown::Errors(vec![doc! { "message": "Please specify at least one Active Interval." }]));
    }
    // The schedulers of a developer are marked as such.
    if let Some(user) = body.get("user").filter(|user| is_truthy(user)).cloned() {
        let filter = generic::cast_filter(Model::Users, &doc! { "_id": user, "active": true })?;
        if let Some(account) = app.find_one(collection::USERS, filter).await?
            && account.get_str("userType").ok() == Some("DEVELOPER")
        {
            body.insert("isDevUserItem", true);
        }
    }
    Ok(())
}

/// The steps after a route.
pub(crate) async fn post(app: &Arc<App>, call: &mut Call, answer: &mut Envelope) -> Hooked {
    let succeeded = answer.get("success").is_some_and(is_truthy);
    let changed = matches!(call.operation, Operation::Change | Operation::Replace) && succeeded;
    let removed = matches!(call.operation, Operation::Remove | Operation::RemoveMany) && succeeded;
    match call.model {
        Model::AmEvents => {
            if changed && let Some((old, new, user)) = renamed(app, call).await? {
                rename_in_profiles(app, &user, "eventNames", &old, &new).await?;
            }
            if call.operation == Operation::Remove
                && succeeded
                && call.origin != Origin::GitPull
                && let Some(Bson::Document(event)) = answer.get("data").cloned()
            {
                remove_from_profiles(app, &event, "eventNames").await?;
            }
        }
        Model::WebSocketEvents => {
            if changed
                && let Some((old, new, user)) = renamed(app, call).await?
                && call.old.as_ref().and_then(|old| old.get_str("apiCategory").ok()) == Some("WEB_SOCKET_EVENT")
                && stored_category(app, call).await?.as_deref() == Some("WEB_SOCKET_EVENT")
            {
                rename_web_socket_event(app, &user, &old, &new).await?;
            }
            if removed && call.origin != Origin::GitPull && answer.get("data").is_some_and(is_truthy) {
                web_socket_events_removed(app, answer.get("data").cloned().unwrap_or(Bson::Null)).await?;
            }
        }
        _ => scheduler_post(app, call, answer).await?,
    }
    // A scheduler which was saved is looked for in a moment : it may run here (`schedulerAdded`,
    // `schedulerUpdated`). One a pull of git wrote is found by the next look.
    if call.model == Model::Schedulers
        && succeeded
        && (changed || (call.operation == Operation::Create && call.origin != Origin::GitPull))
    {
        crate::jobs::schedulers::pick_up_soon(app);
    }
    if matches!(
        call.operation,
        Operation::Create | Operation::Change | Operation::Replace | Operation::Remove | Operation::RemoveMany
    ) {
        return super::local_client::data_modified(app, call, answer).await;
    }
    Ok(None)
}

/// The name before a change and the one after, of the document of the route, when they differ, with its account.
async fn renamed(app: &App, call: &Call) -> Result<Option<(String, String, Bson)>, Thrown> {
    let old = call.old.as_ref().and_then(|old| old.get("name")).cloned().unwrap_or(Bson::Undefined);
    let filter =
        generic::cast_filter(call.model, &doc! { "_id": call.id.clone().map_or(Bson::Undefined, Bson::String) })?;
    let Some(stored) = generic::documents(app, call.model)
        .await
        .find_one(filter)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?
    else {
        return Err(common::js_error("TypeError", "Cannot read properties of null (reading 'name')"));
    };
    let new = stored.get("name").cloned().unwrap_or(Bson::Undefined);
    if strict_equals(&old, &new) {
        return Ok(None);
    }
    Ok(Some((
        common::js_text(Some(&old)),
        common::js_text(Some(&new)),
        stored.get("user").cloned().unwrap_or(Bson::Undefined),
    )))
}

/// The category of the document of the route as it is stored now.
async fn stored_category(app: &App, call: &Call) -> Result<Option<String>, Thrown> {
    let filter =
        generic::cast_filter(call.model, &doc! { "_id": call.id.clone().map_or(Bson::Undefined, Bson::String) })?;
    let stored = generic::documents(app, call.model)
        .await
        .find_one(filter)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    Ok(stored.and_then(|stored| stored.get_str("apiCategory").ok().map(str::to_owned)))
}

/// Replaces the texts equal to `old` of a list of the query parameters with `new` : whether one was.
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

/// Removes the texts equal to `name` of a list of the query parameters : whether one was.
fn remove_from_list(holder: &mut Document, list: &str, name: &str) -> bool {
    let Ok(params) = holder.get_document_mut("queryParams") else { return false };
    let Ok(items) = params.get_array_mut(list) else { return false };
    let before = items.len();
    items.retain(|item| item.as_str() != Some(name));
    items.len() != before
}

/// The log profiles of an account name the new name in a list of their query parameters.
async fn rename_in_profiles(app: &App, user: &Bson, list: &str, old: &str, new: &str) -> Result<(), Thrown> {
    for mut profile in common::of_account(app, Model::LogProfiles, user).await? {
        if rename_in_list(&mut profile, list, old, new) {
            let id = profile.get("_id").cloned().unwrap_or(Bson::Null);
            common::update_one(app, Model::LogProfiles, &id, profile).await?;
        }
    }
    Ok(())
}

/// The log profiles of the account of a removed document do not name it any more in a list of their query
/// parameters.
async fn remove_from_profiles(app: &App, removed: &Document, list: &str) -> Result<(), Thrown> {
    let user = removed.get("user").cloned().unwrap_or(Bson::Undefined);
    let name = common::js_text(removed.get("name"));
    for mut profile in common::of_account(app, Model::LogProfiles, &user).await? {
        if remove_from_list(&mut profile, list, &name) {
            let id = profile.get("_id").cloned().unwrap_or(Bson::Null);
            common::update_one(app, Model::LogProfiles, &id, profile).await?;
        }
    }
    Ok(())
}

/// `WebSocketEventRenameUtils.renameWebSocketEventInDependencies` : groups and log profiles name the new name.
async fn rename_web_socket_event(app: &App, user: &Bson, old: &str, new: &str) -> Result<(), Thrown> {
    let (old_name, new_name) = (format!("{WEB_SOCKET_EVENT}:{old}"), format!("{WEB_SOCKET_EVENT}:{new}"));
    for mut group in common::of_account(app, Model::Groups, user).await? {
        if rename_in_list(&mut group, "webSocketEventNames", &old_name, &new_name) {
            let id = group.get("_id").cloned().unwrap_or(Bson::Null);
            common::update_one(app, Model::Groups, &id, group).await?;
        }
    }
    for mut profile in common::of_account(app, Model::LogProfiles, user).await? {
        let mut changed = rename_in_list(&mut profile, "webSocketEventNames", &old_name, &new_name);
        if let Ok(logged) = profile.get_document_mut("webSocketEventsLog") {
            let keys: Vec<String> = logged
                .keys()
                .filter(|key| {
                    let parts: Vec<&str> = key.split(':').collect();
                    parts.first() == Some(&WEB_SOCKET_EVENT) && parts.get(1) == Some(&old)
                })
                .cloned()
                .collect();
            for key in keys {
                let value = logged.remove(&key).unwrap_or(Bson::Undefined);
                logged.insert(key.replacen(&old_name, &new_name, 1), value);
                changed = true;
            }
        }
        if changed {
            let id = profile.get("_id").cloned().unwrap_or(Bson::Null);
            common::update_one(app, Model::LogProfiles, &id, profile).await?;
        }
    }
    Ok(())
}

/// `wsEventDeleted` : groups and log profiles do not name removed web socket events, and the clients registered on
/// them are let go.
async fn web_socket_events_removed(app: &App, data: Bson) -> Result<(), Thrown> {
    let events: Vec<Bson> = match data {
        Bson::Array(events) => events,
        other => vec![other],
    };
    for event in events {
        let event = event.as_document().cloned().unwrap_or_default();
        let user = event.get("user").cloned().unwrap_or(Bson::Undefined);
        let ws_name = format!("{WEB_SOCKET_EVENT}:{}", common::js_text(event.get("name")));
        let name = common::js_text(event.get("name"));
        for mut group in common::of_account(app, Model::Groups, &user).await? {
            if remove_from_list(&mut group, "webSocketEventNames", &ws_name) {
                let id = group.get("_id").cloned().unwrap_or(Bson::Null);
                common::update_one(app, Model::Groups, &id, group).await?;
            }
        }
        for mut profile in common::of_account(app, Model::LogProfiles, &user).await? {
            let mut changed = remove_from_list(&mut profile, "webSocketEventNames", &ws_name);
            if let Ok(logged) = profile.get_document_mut("webSocketEventsLog") {
                let keys: Vec<String> = logged
                    .keys()
                    .filter(|key| {
                        let parts: Vec<&str> = key.split(':').collect();
                        parts.first() == Some(&WEB_SOCKET_EVENT) && parts.get(1) == Some(&name.as_str())
                    })
                    .cloned()
                    .collect();
                for key in keys {
                    logged.remove(&key);
                    changed = true;
                }
            }
            if changed {
                let id = profile.get("_id").cloned().unwrap_or(Bson::Null);
                common::update_one(app, Model::LogProfiles, &id, profile).await?;
            }
        }
        // The clients registered on the event.
        let filter = generic::cast_filter(Model::Users, &doc! { "_id": user.clone(), "active": true })?;
        if app.find_one(collection::USERS, filter).await?.is_none() {
            return Err(common::js_error("TypeError", "Cannot read properties of null (reading 'apiPath')"));
        }
        let user_text = common::js_text(Some(&user));
        let keys = |prefix: &str| registered_key(prefix, &user_text, &event);
        let conditions = format!("{}*", keys("AM:important:ws:con"));
        let found = crate::kv::keys(app, &conditions, usize::MAX).await;
        let found: Vec<&str> = found.iter().map(String::as_str).collect();
        crate::kv::remove(app, &found).await;
        let message = serde_json::json!({
            "beType": "AM",
            "type": "REMOVE_KEYS_OF_PATTERN_WS",
            "pattern": conditions,
            "uniqueProcessId": app.settings.identity.unique_process_id,
        });
        app.events.publish("NODE_CACHE_EVENTS_WS", &message.to_string()).await;
        // This process does not hear its own message : what it keeps of the shapes goes here.
        app.ws_shapes.remove_prefix(&conditions);
        let clients = format!("{}*", keys("AM:important:ws:cli"));
        let registered = crate::kv::listed(app, &clients).await;
        for key in &registered {
            app.events.publish(key, r#"{"type":"UNREGISTER"}"#).await;
        }
        let registered = crate::kv::keys(app, &clients, usize::MAX).await;
        let registered: Vec<&str> = registered.iter().map(String::as_str).collect();
        crate::kv::remove(app, &registered).await;
    }
    Ok(())
}

/// The key of the registrations on a web socket event (`getRedisKeyWS` without a condition) : `undefined` for an
/// event of no category it knows, as JavaScript writes what the function did not return.
fn registered_key(prefix: &str, user: &str, event: &Document) -> String {
    let text = |name: &str| event.get(name).filter(|value| is_truthy(value)).map(to_text);
    let api = ["instanceApiName", "customApiName", "systemApiName", "name"].iter().find_map(|name| text(name));
    let mut key: Vec<Option<String>> = vec![Some(prefix.to_owned()), Some(user.to_owned())];
    match event.get_str("apiCategory").unwrap_or_default() {
        "INSTANCES" => key.extend([
            Some("instance-api".to_owned()),
            text("instanceName"),
            text("databaseName"),
            text("collectionName"),
            api,
        ]),
        "CUSTOM_APIS" => key.extend([Some("custom-api".to_owned()), api]),
        "SYSTEM_APIS" => key.extend([Some("system-api".to_owned()), api]),
        "WEB_SOCKET_EVENT" => key.extend([Some("custom-ws-event".to_owned()), api]),
        _ => return "undefined".to_owned(),
    }
    key.into_iter().flatten().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(":")
}

/// The steps after a route of the schedulers : their names in log profiles, the runs of a removed one, and the
/// processes told that one changed.
async fn scheduler_post(app: &App, call: &Call, answer: &Envelope) -> Result<(), Thrown> {
    let succeeded = answer.get("success").is_some_and(is_truthy);
    if !succeeded {
        return Ok(());
    }
    let data = answer.get_document("data").ok().cloned();
    if matches!(call.operation, Operation::Change | Operation::Replace)
        && let Some((old, new, user)) = renamed(app, call).await?
    {
        rename_in_profiles(app, &user, "schedulerNames", &old, &new).await?;
    }
    if call.operation == Operation::Remove {
        // Its recent runs have nothing to belong to any more.
        if let Some(id) = data.as_ref().and_then(|data| data.get("_id")).map(to_text) {
            let runs = [format!("AM:important:scheduler-runs:{id}"), format!("AM:important:scheduler-runs-now:{id}")];
            let runs: Vec<&str> = runs.iter().map(String::as_str).collect();
            crate::kv::remove(app, &runs).await;
        }
        if call.origin != Origin::GitPull {
            if let Some(scheduler) = &data {
                remove_from_profiles(app, scheduler, "schedulerNames").await?;
            }
            let Some(scheduler) = &data else {
                return Err(common::js_error("TypeError", "Cannot read properties of null (reading '_id')"));
            };
            scheduler_updated_event(app, scheduler).await;
        }
    }
    if matches!(call.operation, Operation::Change | Operation::Replace)
        && let Some(scheduler) = &data
    {
        let id = scheduler.get("_id").cloned().unwrap_or(Bson::Undefined);
        common::update_one(app, Model::Schedulers, &id, doc! { "isRunning": false }).await?;
        scheduler_updated_event(app, scheduler).await;
    }
    Ok(())
}

/// Tells every process that a scheduler changed (`SCHEDULER_UPDATED`) : the one which runs it stops.
async fn scheduler_updated_event(app: &App, scheduler: &Document) {
    let message = serde_json::json!({
        "_id": common::js_text(scheduler.get("_id")),
        "name": scheduler.get("name").map(to_text),
    });
    app.events.publish("SCHEDULER_UPDATED", &message.to_string()).await;
}
