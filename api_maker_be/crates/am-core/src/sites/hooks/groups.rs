//! The groups of API users (`Groups`, `GroupSaveUtils`, `GroupRenameUtils`, `GroupDeleteUtils`) : what a group
//! names has to be there, a renamed group is renamed where API users and hooks name it, a removed one is removed
//! from them.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use super::common::{self, list_of};
use crate::app::App;
use crate::error::Thrown;
use crate::response::Envelope;
use crate::sites::definitions::Changed;
use crate::sites::generic::{self, Call, Hooked, Operation, Origin};
use crate::sites::models::Model;

/// The lists and maps of a group which are made empty when they are missing (`setEmptyObjectsInGroup`).
const QUERY_PARAMS: [&str; 10] = [
    "instanceNames",
    "databaseNames",
    "collectionNames",
    "supportedApiNames",
    "customApiNames",
    "systemApiNames",
    "eventNames",
    "webSocketEventNames",
    "schedulerNames",
    "",
];

/// The models whose hooks name groups.
const HOOK_MODELS: [Model; 4] =
    [Model::InstanceHooks, Model::DatabaseHooks, Model::CollectionHooks, Model::InstanceApiHooks];

pub(crate) fn set_empty_objects(group: &mut Document) {
    for key in ["apisRegex", "fields"] {
        if !group.get(key).is_some_and(is_truthy) {
            group.insert(key, Document::new());
        }
    }
    for (holder, empty) in
        [("queryParams", Bson::Array(Vec::new())), ("queryParamsMap", Bson::Document(Document::new()))]
    {
        let mut inner = match group.get(holder) {
            Some(Bson::Document(inner)) => inner.clone(),
            Some(value) if is_truthy(value) => continue,
            _ => Document::new(),
        };
        for key in QUERY_PARAMS.iter().filter(|key| !key.is_empty()) {
            if !inner.get(*key).is_some_and(is_truthy) {
                inner.insert(*key, empty.clone());
            }
        }
        group.insert(holder, inner);
    }
}

/// What a group names has to be there for its account (`groupSavePreHook`).
async fn names_must_exist(app: &App, group: &Document) -> Result<(), Thrown> {
    let user = group.get("user");
    let first = |id: &Bson| Bson::String(to_text(id).split(':').next().unwrap_or_default().to_owned());
    for name in list_of(Some(group), &["queryParams", "instanceNames"]) {
        common::instance_named(app, Some(name), user).await?;
    }
    for list in ["databaseNames", "collectionNames", "supportedApiNames", "fields"] {
        for id in list_of(Some(group), &["queryParams", list]) {
            common::instance_named(app, Some(&first(id)), user).await?;
        }
    }
    if let Ok(fields) = group.get_document("fields") {
        for instance in fields.keys() {
            common::instance_named(app, Some(&Bson::String(instance.clone())), user).await?;
        }
    }
    for name in list_of(Some(group), &["queryParams", "customApiNames"]) {
        common::custom_api_named(app, Some(name), user).await?;
    }
    for name in list_of(Some(group), &["queryParams", "systemApiNames"]) {
        super::tables::system_api_must_exist(Some(name))?;
    }
    for event in list_of(Some(group), &["queryParams", "webSocketEventNames"]) {
        let parts: Vec<String> = to_text(event).split(':').map(str::to_owned).collect();
        let part = |index: usize| parts.get(index).map(|part| Bson::String(part.clone())).unwrap_or(Bson::Undefined);
        match parts.first().map(String::as_str) {
            Some("Instance APIs") => common::instance_named(app, Some(&part(1)), user).await?,
            Some("Custom APIs") => common::custom_api_named(app, Some(&part(1)), user).await?,
            Some("System APIs") => common::system_api_named(Some(&part(1)))?,
            Some("WebSocket Events") => common::web_socket_event_named(app, Some(&part(1)), user).await?,
            _ => {}
        }
    }
    Ok(())
}

/// The steps before a route.
pub(crate) async fn pre(app: &Arc<App>, call: &mut Call) -> Hooked {
    common::guid_to_id(app, call).await?;
    if !call.operation.saves() {
        return Ok(None);
    }
    match &mut call.body {
        Bson::Document(group) => set_empty_objects(group),
        Bson::Array(groups) => groups.iter_mut().filter_map(Bson::as_document_mut).for_each(set_empty_objects),
        _ => {}
    }
    common::validate(app, call, "MongooseGroups").await?;
    if let Some(group) = call.body_document().cloned() {
        names_must_exist(app, &group).await?;
    }
    Ok(None)
}

/// The steps after a route.
pub(crate) async fn post(app: &Arc<App>, call: &mut Call, answer: &mut Envelope) -> Hooked {
    let worked = answer.get_bool("success").unwrap_or(false);
    match call.operation {
        Operation::Change | Operation::Replace if worked => {
            let Some(old) = call.old.clone() else { return Err(common::read_of_nothing("null", "name")) };
            let id = call.id.clone().map_or(Bson::Null, Bson::String);
            let Some(new) = generic::find_by_id_in_database(app, Model::Groups, &id).await? else {
                return Err(common::read_of_nothing("null", "name"));
            };
            let (old_name, new_name) = (
                old.get("name").cloned().unwrap_or(Bson::Undefined),
                new.get("name").cloned().unwrap_or(Bson::Undefined),
            );
            if old_name != new_name {
                let user = new.get("user").cloned().unwrap_or(Bson::Undefined);
                rename_in_dependencies(app, &old_name, &new_name, &user).await?;
            }
        }
        Operation::Remove if worked && call.origin != Origin::GitPull => {
            if let Some(group) = answer.get("data").and_then(Bson::as_document).cloned() {
                remove_from_dependencies(app, &group).await?;
            }
        }
        _ => {}
    }
    super::local_client::data_modified(app, call, answer).await
}

/// Renames a group where the API users and the hooks of its account name it (`renameGroupInDependencies`).
pub(crate) async fn rename_in_dependencies(app: &App, old: &Bson, new: &Bson, user: &Bson) -> Result<(), Thrown> {
    replace_group_names(app, user, |names| {
        let mut changed = false;
        for name in names.iter_mut() {
            if name == old {
                *name = new.clone();
                changed = true;
            }
        }
        changed
    })
    .await
}

/// Removes a group from what the API users and the hooks of its account name (`removeGroupFromDependencies`).
pub(crate) async fn remove_from_dependencies(app: &App, group: &Document) -> Result<(), Thrown> {
    let name = group.get("name").cloned().unwrap_or(Bson::Undefined);
    let user = group.get("user").cloned().unwrap_or(Bson::Undefined);
    replace_group_names(app, &user, |names| {
        let before = names.len();
        names.retain(|value| *value != name);
        names.len() != before
    })
    .await
}

/// Changes the group names of the API users and of the hooks of an account, and saves what changed.
async fn replace_group_names(
    app: &App,
    user: &Bson,
    mut change: impl FnMut(&mut Vec<Bson>) -> bool,
) -> Result<(), Thrown> {
    let filter = doc! { "user": user.clone() };
    let api_users = generic::find(app, Model::ApiUsers, &filter, None, None, None, None).await?;
    let mut wrote = false;
    for api_user in api_users {
        let Ok(names) = api_user.get_array("groupNames") else { continue };
        if names.is_empty() {
            continue;
        }
        let mut names = names.clone();
        if change(&mut names) {
            set(app, Model::ApiUsers, &api_user, doc! { "groupNames": names }).await?;
            wrote = true;
        }
    }
    if wrote {
        generic::written(app, Model::ApiUsers).await;
    }
    // What was kept of the answers these hooks are part of goes, also when one of them could not be saved : a hook for the
    // callers of a group which is there no more is one for everybody.
    let mut changed = Changed::default();
    let done = replace_group_names_of_hooks(app, &filter, &mut change, &mut changed).await;
    changed.tell(app).await;
    done
}

/// [`replace_group_names`] of the hooks a filter finds. The ones which are saved are noted.
async fn replace_group_names_of_hooks(
    app: &App,
    filter: &Document,
    change: &mut impl FnMut(&mut Vec<Bson>) -> bool,
    noted: &mut Changed,
) -> Result<(), Thrown> {
    for model in HOOK_MODELS {
        let documents = generic::find(app, model, filter, None, None, None, None).await?;
        let mut wrote = false;
        for document in documents {
            let mut changed = false;
            let mut lists = Document::new();
            for list in ["preHooks", "postHooks"] {
                let mut hooks = document.get_array(list).cloned().unwrap_or_default();
                for hook in hooks.iter_mut().filter_map(Bson::as_document_mut) {
                    if let Ok(names) = hook.get_array_mut("groupNames") {
                        changed |= change(names);
                    }
                }
                lists.insert(list, hooks);
            }
            if changed {
                set(app, model, &document, lists).await?;
                noted.note(model, &document, None);
                wrote = true;
            }
        }
        if wrote {
            generic::written(app, model).await;
        }
    }
    Ok(())
}

/// Sets values of one document with what mongoose adds to an update (`MR.updateOne` with `$set`).
pub(crate) async fn set(app: &App, model: Model, document: &Document, values: Document) -> Result<(), Thrown> {
    let Some(id) = document.get("_id").cloned() else { return Ok(()) };
    let Some(mongoose) = am_models::model(model.spec().collection) else { return Ok(()) };
    let update = crate::sites::with_models(|context| am_models::update(&mongoose, &values, context))
        .map_err(|error| generic::cast_error(&error))?;
    if update.is_empty() {
        return Ok(());
    }
    generic::documents(app, model)
        .await
        .update_one(doc! { "_id": id }, update)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    Ok(())
}
