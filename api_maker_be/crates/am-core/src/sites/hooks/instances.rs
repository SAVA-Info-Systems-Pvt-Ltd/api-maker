//! The instances of an account (`Instances`, `InstancesMUtils.modelDataChangePost`, `InstanceRenameUtils`,
//! `InstanceDeleteUtils`) : a renamed instance is renamed everywhere its name is written (events, groups, hooks,
//! settings, log profiles, web socket events, schemas, index logs); a removed one is removed from all of it. After a
//! change the connections to its servers are made anew in every process and its kept answers go.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use super::common;
use crate::app::App;
use crate::error::Thrown;
use crate::response::Envelope;
use crate::sites::generic::{self, Call, Hooked, Operation, Origin};
use crate::sites::models::Model;

/// The lists of `queryParams` of groups and log profiles whose items start with the name of an instance.
const PREFIXED_LISTS: [&str; 3] = ["databaseNames", "collectionNames", "supportedApiNames"];

/// The kinds of database an instance can be.
pub(crate) const KINDS: [&str; 4] = ["MONGO_DB", "MYSQL_DB", "MARIA_DB", "POSTGRE_SQL_DB"];

/// The steps before a route.
pub(crate) async fn pre(app: &Arc<App>, call: &mut Call) -> Hooked {
    common::guid_to_id(app, call).await?;
    if call.operation.saves() {
        common::validate(app, call, "MongooseInstances").await?;
        let instances = match &call.body {
            Bson::Document(instance) => vec![instance],
            Bson::Array(list) => list.iter().filter_map(Bson::as_document).collect(),
            _ => Vec::new(),
        };
        if let Some(refusal) = instances.into_iter().find_map(refusal_of) {
            return Err(common::js_error("Error", refusal));
        }
    }
    Ok(None)
}

/// Why an instance can not be saved : a kind of database no engine connects to. `None` when it can.
fn refusal_of(instance: &Document) -> Option<String> {
    if let Some(kind) = instance.get("type").filter(|kind| is_truthy(kind)) {
        let kind = to_text(kind);
        if !KINDS.contains(&kind.as_str()) {
            return Some(format!("Please provide valid instance type from [{}].", KINDS.join(", ")));
        }
    }
    None
}

/// The steps after a route.
pub(crate) async fn post(app: &Arc<App>, call: &mut Call, answer: &mut Envelope) -> Hooked {
    let worked = answer.get_bool("success").unwrap_or(false);
    match call.operation {
        Operation::Change | Operation::Replace if worked => changed(app, call).await?,
        Operation::Remove if worked && call.origin != Origin::GitPull => {
            if let Some(instance) = answer.get("data").and_then(Bson::as_document).cloned() {
                remove_from_dependencies(app, &instance).await?;
            }
        }
        _ => {}
    }
    super::local_client::data_modified(app, call, answer).await
}

/// `modelDataChangePost` : the name everywhere, the connections, the kept answers.
async fn changed(app: &App, call: &Call) -> Result<(), Thrown> {
    let Some(old) = call.old.clone() else { return Err(common::read_of_nothing("undefined", "name")) };
    let id = call.id.clone().map_or(Bson::Null, Bson::String);
    let Some(new) = generic::find_by_id_in_database(app, Model::Instances, &id).await? else {
        return Err(common::read_of_nothing("null", "name"));
    };
    let user = new.get("user").cloned().unwrap_or(Bson::Undefined);
    let (old_name, new_name) = (common::js_text(old.get("name")), common::js_text(new.get("name")));
    rename_in_dependencies(app, &old_name, &new_name, &user).await?;
    let instance_id = new.get("_id").map(to_text).unwrap_or_default();
    app.events.pool_destroyed(&instance_id).await;
    app.meta.cache().pools_destroyed(&instance_id);
    // Every answer kept for the instance.
    let owner = common::js_text(old.get("user"));
    let key = ["AM:temp:user", &owner, "instance-api", &old_name]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(":");
    app.answers.remove(&format!("{key}:*")).await;
    Ok(())
}

/// A text of a list which starts with the name of the instance, with the new name in its place.
fn renamed(text: &str, prefix: &str, new_prefix: &str) -> Option<String> {
    text.strip_prefix(prefix).map(|rest| format!("{new_prefix}{rest}"))
}

/// Renames an instance in every list and map of a group or a log profile which names it. Gives whether something
/// changed.
fn rename_in_query_params(holder: &mut Document, old: &str, new: &str) -> bool {
    let mut changed = false;
    let Ok(params) = holder.get_document_mut("queryParams") else { return false };
    if let Ok(names) = params.get_array_mut("instanceNames") {
        for name in names.iter_mut() {
            if matches!(name, Bson::String(text) if text == old) {
                *name = Bson::String(new.to_owned());
                changed = true;
            }
        }
    }
    let (prefix, new_prefix) = (format!("{old}:"), format!("{new}:"));
    for list in PREFIXED_LISTS {
        if let Ok(items) = params.get_array_mut(list) {
            for item in items.iter_mut() {
                if let Bson::String(text) = item
                    && let Some(replaced) = renamed(text, &prefix, &new_prefix)
                {
                    *text = replaced;
                    changed = true;
                }
            }
        }
    }
    let (ws_prefix, ws_new_prefix) = (format!("Instance APIs:{old}:"), format!("Instance APIs:{new}:"));
    if let Ok(items) = params.get_array_mut("webSocketEventNames") {
        for item in items.iter_mut() {
            if let Bson::String(text) = item
                && let Some(replaced) = renamed(text, &ws_prefix, &ws_new_prefix)
            {
                *text = replaced;
                changed = true;
            }
        }
    }
    changed
}

/// Renames the keys of a map which start with the name of the instance : each one goes to the end, as `delete`
/// and a new key do in JavaScript.
fn rename_keys(map: &mut Document, prefix: &str, new_prefix: &str) -> bool {
    rename_keys_by(map, |key| renamed(key, prefix, new_prefix))
}

/// Renames the keys of a map a function gives new names for, each one going to the end.
fn rename_keys_by(map: &mut Document, new_name: impl Fn(&str) -> Option<String>) -> bool {
    let keys: Vec<String> = map.keys().cloned().collect();
    let mut changed = false;
    for key in keys {
        let new_key = new_name(&key);
        if let Some(new_key) = new_key
            && let Some(value) = map.remove(&key)
        {
            map.insert(new_key, value);
            changed = true;
        }
    }
    changed
}

/// `renameInstanceInDependencies`.
pub(crate) async fn rename_in_dependencies(app: &App, old: &str, new: &str, user: &Bson) -> Result<(), Thrown> {
    if old == new {
        return Ok(());
    }
    let (prefix, new_prefix) = (format!("{old}:"), format!("{new}:"));
    // Events : the APIs they are triggered by.
    for mut event in common::of_account(app, Model::AmEvents, user).await? {
        let mut changed = false;
        if let Ok(triggers) = event.get_array_mut("triggerOnApis") {
            for trigger in triggers.iter_mut().filter_map(Bson::as_document_mut) {
                if trigger.get_str("instanceName").ok() == Some(old) {
                    trigger.insert("instanceName", new);
                    changed = true;
                }
            }
        }
        if changed {
            let id = event.get("_id").cloned().unwrap_or(Bson::Null);
            common::update_one(app, Model::AmEvents, &id, event).await?;
        }
    }
    // Groups : the columns they allow, and their lists.
    for mut group in common::of_account(app, Model::Groups, user).await? {
        let mut changed = false;
        if let Ok(fields) = group.get_document_mut("fields") {
            changed |= rename_keys_by(fields, |key| (key == old).then(|| new.to_owned()));
        }
        changed |= rename_in_query_params(&mut group, old, new);
        if let Ok(params) = group.get_document_mut("queryParams")
            && let Ok(fields) = params.get_array_mut("fields")
        {
            for field in fields.iter_mut() {
                if let Bson::String(text) = field
                    && let Some(replaced) = renamed(text, &prefix, &new_prefix)
                {
                    *text = replaced;
                    changed = true;
                }
            }
        }
        if changed {
            let id = group.get("_id").cloned().unwrap_or(Bson::Null);
            common::update_one(app, Model::Groups, &id, group).await?;
        }
    }
    for model in [
        Model::InstanceApiHooks,
        Model::InstanceHooks,
        Model::DatabaseHooks,
        Model::CollectionHooks,
        Model::InstanceApiSettings,
    ] {
        common::update_many(
            app,
            model,
            doc! { "instanceName": old, "user": user.clone() },
            doc! { "instanceName": new },
        )
        .await?;
    }
    // Log profiles : what they log, and their lists.
    for mut profile in common::of_account(app, Model::LogProfiles, user).await? {
        let mut changed = false;
        if let Ok(logged) = profile.get_document_mut("supportedApiLog") {
            changed |= rename_keys(logged, &prefix, &new_prefix);
        }
        changed |= rename_in_query_params(&mut profile, old, new);
        if let Ok(logged) = profile.get_document_mut("webSocketEventsLog") {
            changed |= rename_keys(logged, &format!("Instance APIs:{old}:"), &format!("Instance APIs:{new}:"));
        }
        if changed {
            let id = profile.get("_id").cloned().unwrap_or(Bson::Null);
            common::update_one(app, Model::LogProfiles, &id, profile).await?;
        }
    }
    common::update_many(
        app,
        Model::WebSocketEvents,
        doc! { "instanceName": old, "user": user.clone() },
        doc! { "instanceName": new },
    )
    .await?;
    let plain = old;
    common::update_many(
        app,
        Model::Schemas,
        doc! { "instanceName": plain, "user": user.clone() },
        doc! { "instanceName": new },
    )
    .await?;
    for model in [] {
        common::update_many(
            app,
            model,
            doc! { "instanceName": old, "user": user.clone() },
            doc! { "instanceName": new },
        )
        .await?;
    }
    Ok(())
}

/// Removes the items of a list of `queryParams` which are the instance or start with its name.
fn remove_from_query_params(holder: &mut Document, name: &str) -> bool {
    let Ok(params) = holder.get_document_mut("queryParams") else { return false };
    let mut changed = false;
    let mut keep = |list: &str, keeps: &dyn Fn(&str) -> bool| {
        if let Ok(items) = params.get_array_mut(list) {
            let before = items.len();
            items.retain(|item| item.as_str().is_none_or(keeps));
            changed |= items.len() != before;
        }
    };
    keep("instanceNames", &|item| item != name);
    let prefix = format!("{name}:");
    for list in PREFIXED_LISTS {
        keep(list, &|item| !item.starts_with(&prefix));
    }
    let ws_prefix = format!("Instance APIs:{name}:");
    keep("webSocketEventNames", &|item| !item.starts_with(&ws_prefix));
    changed
}

/// `removeInstanceFromDependencies`.
pub(crate) async fn remove_from_dependencies(app: &App, instance: &Document) -> Result<(), Thrown> {
    let name = common::js_text(instance.get("name"));
    let user = instance.get("user").cloned().unwrap_or(Bson::Undefined);
    let prefix = format!("{name}:");
    for mut event in common::of_account(app, Model::AmEvents, &user).await? {
        let Ok(triggers) = event.get_array_mut("triggerOnApis") else { continue };
        let before = triggers.len();
        triggers.retain(|trigger| {
            let trigger = trigger.as_document();
            let category = trigger.and_then(|trigger| trigger.get_str("apiCategory").ok());
            !(category == Some("INSTANCES")
                && trigger.and_then(|trigger| trigger.get_str("instanceName").ok()) == Some(name.as_str()))
        });
        if triggers.len() != before {
            let id = event.get("_id").cloned().unwrap_or(Bson::Null);
            common::update_one(app, Model::AmEvents, &id, event).await?;
        }
    }
    for mut group in common::of_account(app, Model::Groups, &user).await? {
        let mut changed = false;
        if let Ok(fields) = group.get_document_mut("fields")
            && fields.remove(&name).is_some()
        {
            changed = true;
        }
        changed |= remove_from_query_params(&mut group, &name);
        if let Ok(params) = group.get_document_mut("queryParams")
            && let Ok(fields) = params.get_array_mut("fields")
        {
            let before = fields.len();
            fields.retain(|field| field.as_str().is_none_or(|field| !field.starts_with(&prefix)));
            changed |= fields.len() != before;
        }
        if changed {
            let id = group.get("_id").cloned().unwrap_or(Bson::Null);
            common::update_one(app, Model::Groups, &id, group).await?;
        }
    }
    for model in [
        Model::InstanceApiHooks,
        Model::InstanceHooks,
        Model::DatabaseHooks,
        Model::CollectionHooks,
        Model::InstanceApiSettings,
    ] {
        common::delete_many(app, model, doc! { "instanceName": name.clone(), "user": user.clone() }).await?;
    }
    for mut profile in common::of_account(app, Model::LogProfiles, &user).await? {
        let mut changed = false;
        if let Ok(logged) = profile.get_document_mut("supportedApiLog") {
            let keys: Vec<String> = logged
                .keys()
                .filter(|key| key.starts_with(&prefix) || key.split(':').next() == Some(name.as_str()))
                .cloned()
                .collect();
            for key in keys {
                logged.remove(&key);
                changed = true;
            }
        }
        changed |= remove_from_query_params(&mut profile, &name);
        if let Ok(logged) = profile.get_document_mut("webSocketEventsLog") {
            let keys: Vec<String> = logged
                .keys()
                .filter(|key| {
                    let parts: Vec<&str> = key.split(':').collect();
                    parts.first() == Some(&"Instance APIs") && parts.get(1) == Some(&name.as_str())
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
    common::delete_many(app, Model::WebSocketEvents, doc! { "instanceName": name.clone(), "user": user.clone() })
        .await?;
    common::delete_many(app, Model::Schemas, doc! { "instanceName": name.clone(), "user": user.clone() }).await?;
    Ok(())
}

#[cfg(test)]
mod edition_tests {
    use super::*;

    #[test]
    fn an_instance_is_one_of_four_kinds_of_database() {
        for kind in KINDS {
            assert_eq!(refusal_of(&doc! { "name": "shop", "type": kind }), None, "{kind}");
        }
        for kind in ["CASSANDRA_DB", "SQLITE_DB", "mysql_db"] {
            assert_eq!(
                refusal_of(&doc! { "name": "shop", "type": kind }).as_deref(),
                Some("Please provide valid instance type from [MONGO_DB, MYSQL_DB, MARIA_DB, POSTGRE_SQL_DB]."),
                "{kind}"
            );
        }
        // A change which does not name the kind keeps the one saved.
        assert_eq!(refusal_of(&doc! { "label": "Shop" }), None);
    }
}
