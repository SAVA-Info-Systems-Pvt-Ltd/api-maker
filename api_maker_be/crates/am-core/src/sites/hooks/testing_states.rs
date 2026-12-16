//! The states the page of API testing keeps (`AmApiTestingStatesMUtils`) : the ones recorded on their own are
//! kept few, and the ones of an item which is removed go with it.

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use crate::app::App;
use crate::error::Thrown;
use crate::sites::generic::{self, Call};
use crate::sites::models::Model;

/// The states recorded on their own which are kept for one API.
const AUTO_LIMIT_PER_API: usize = 25;
/// The states recorded on their own which are kept for one account, all APIs together.
const AUTO_LIMIT_PER_USER: usize = 500;

/// The models whose items the page of API testing can point at.
pub(crate) const OWNING_TESTED_ITEMS: [Model; 12] = [
    Model::CustomApis,
    Model::Schedulers,
    Model::DatabasesMigrations,
    Model::ProcessInitializers,
    Model::TokenGenerators,
    Model::AmEvents,
    Model::WebSocketEvents,
    Model::InstanceHooks,
    Model::DatabaseHooks,
    Model::CollectionHooks,
    Model::Instances,
    Model::Schemas,
];

/// What the states of the API testing page know an item of a model by, as the fields of a state : the name of an
/// instance, the table of a schema, the `guid` of anything else. `None` for an item no state can point at (another
/// model, an item without what names it).
pub(crate) fn states_of(model: Model, item: &Document) -> Option<Document> {
    if !OWNING_TESTED_ITEMS.contains(&model) {
        return None;
    }
    let text = |key: &str| item.get(key).filter(|value| is_truthy(value)).cloned();
    Some(match model {
        Model::Instances => doc! { "instanceName": text("name")? },
        Model::Schemas => {
            let (instance, table) = (text("instanceName")?, text("collectionName")?);
            doc! { "instanceName": instance, "databaseName": item.get("databaseName").cloned().unwrap_or(Bson::Undefined), "collectionName": table }
        }
        _ => doc! { "apiGuid": text("guid")? },
    })
}

/// Removes the states of an item which was removed (`removeStatesOfDeletedItem`). Nothing fails : the item is
/// gone, a few states which can not be reached any more are the smaller problem.
pub(crate) async fn remove_states_of_deleted_item(app: &App, model: Model, removed: Option<&Document>) {
    let Some(removed) = removed else { return };
    let Some(user) = removed.get("user").filter(|user| is_truthy(user)).cloned() else { return };
    let Some(of_item) = states_of(model, removed) else { return };
    let mut filter = doc! { "user": user };
    filter.extend(of_item);
    remove_states(app, filter).await;
}

/// Removes the states a filter finds (the account, and what the states know an item by : [`states_of`]).
pub(crate) async fn remove_states(app: &App, filter: Document) {
    let Ok(filter) = generic::cast_filter(Model::AmApiTestingStates, &filter) else { return };
    let states = generic::documents(app, Model::AmApiTestingStates).await;
    match states.delete_many(filter).await {
        Ok(removed) if removed.deleted_count > 0 => generic::written(app, Model::AmApiTestingStates).await,
        Ok(_) => {}
        Err(error) => tracing::warn!(%error, "the states of a removed item could not be removed"),
    }
}

/// After a state was recorded on its own : the oldest of its API and of its account go, favourites stay
/// (`trimAutoEntriesPostHook`).
pub(crate) async fn trim_auto_entries(app: &App, created: Option<&Document>) {
    let Some(created) = created else { return };
    if created.get_str("kind").ok() != Some("AUTO") {
        return;
    }
    let Some(user) = created.get("user").filter(|user| is_truthy(user)).cloned() else { return };
    if let Some(target) = created.get("targetKey").filter(|target| is_truthy(target)) {
        let find = doc! { "user": user.clone(), "kind": "AUTO", "targetKey": target.clone() };
        if let Err(error) = delete_oldest(app, find, AUTO_LIMIT_PER_API).await {
            tracing::warn!(?error, "old states of an API could not be removed");
        }
    }
    if let Err(error) = delete_oldest(app, doc! { "user": user, "kind": "AUTO" }, AUTO_LIMIT_PER_USER).await {
        tracing::warn!(?error, "old states of an account could not be removed");
    }
}

async fn delete_oldest(app: &App, find: Document, keep: usize) -> Result<(), Thrown> {
    let select = Bson::Document(doc! { "_id": 1, "isFavorite": 1, "createdAt": 1 });
    let sort = Bson::Document(doc! { "createdAt": -1 });
    let rows = generic::find(app, Model::AmApiTestingStates, &find, Some(&select), Some(&sort), None, None).await?;
    let removable: Vec<Bson> = rows
        .iter()
        .filter(|row| !row.get("isFavorite").is_some_and(is_truthy))
        .filter_map(|row| row.get("_id").cloned())
        .collect();
    if removable.len() <= keep {
        return Ok(());
    }
    let ids: Vec<Bson> = removable[keep..].to_vec();
    let states = generic::documents(app, Model::AmApiTestingStates).await;
    states.delete_many(doc! { "_id": { "$in": ids } }).await.map_err(|error| Thrown::exception(error.to_string()))?;
    generic::written(app, Model::AmApiTestingStates).await;
    Ok(())
}

/// Whether a state is one which is kept in git : saved under a name, for everybody of the account.
pub(crate) fn is_shared_saved_state(state: Option<&Document>) -> bool {
    state.is_some_and(|state| {
        state.get("kind").map(to_text).as_deref() == Some("SAVED")
            && state.get("scope").map(to_text).as_deref() == Some("SHARED")
    })
}

/// Whether a change of a state is one the local client hears about (`dataModifiedPostHookOfSharedStates`).
pub(crate) fn concerns_git(call: &Call, answer: &Document) -> bool {
    let new = answer.get("data").and_then(Bson::as_document).or_else(|| call.body_document());
    is_shared_saved_state(new) || is_shared_saved_state(call.old.as_ref())
}
