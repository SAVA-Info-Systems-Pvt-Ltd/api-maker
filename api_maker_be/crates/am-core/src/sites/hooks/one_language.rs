//! One language and one runtime for the code of an API and all its hooks ([`crate::code::mixed_refusal`]), checked
//! wherever such code is saved : by the admin panel, by a pull of git, by the local client, by API Maker itself.
//!
//! - A custom API : its own code and the hooks of every version of it.
//! - The hooks of a system API.
//! - The hooks of the APIs of tables : the ones of an instance, of a database, of a table and of one API of a table
//!   run for the same request, so a document of one of these levels is checked with the documents of the levels
//!   above it, and with the ones below it. A pull of git writes all of them in one go : each document is checked for
//!   itself while it is written, and the levels together once everything is written ([`of_account`]).
//!
//! Every hook counts, in use or not : turning a hook on never makes an API whose code is written in two languages.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use super::common;
use crate::app::App;
use crate::code;
use crate::error::Thrown;
use crate::sites::generic::{self, Call, Operation, Origin};
use crate::sites::models::Model;

/// The levels the hooks of the APIs of tables are set on, from the instance down, each with what names a document
/// of it besides the instance.
const LEVELS: [(Model, &[&str]); 4] = [
    (Model::InstanceHooks, &[]),
    (Model::DatabaseHooks, &["databaseName"]),
    (Model::CollectionHooks, &["databaseName", "collectionName"]),
    (Model::InstanceApiHooks, &["databaseName", "collectionName", "apiId"]),
];

/// The level of a model, when its documents hold hooks of the APIs of tables.
fn level_of(model: Model) -> Option<usize> {
    LEVELS.iter().position(|(of, _)| *of == model)
}

/// Whose hooks a document of a level holds, in the words of a person : ` of the database 'shop'`.
fn whose(level: usize, document: &Document) -> String {
    let named = |field: &str| document.get(field).filter(|name| is_truthy(name)).map(to_text).unwrap_or_default();
    match level {
        0 => format!(" of the instance '{}'", named("instanceName")),
        1 => format!(" of the database '{}'", named("databaseName")),
        2 => format!(" of the table '{}'", named("collectionName")),
        _ => format!(" of the API {} of the table '{}'", named("apiId"), named("collectionName")),
    }
}

/// The step before a save : refuses a document whose code would be in more than one language or for more than one
/// runtime, by itself or with the documents its hooks run with. Called once the steps of the model made the body
/// what is stored (the name of a table with its schema).
pub(crate) async fn check(app: &Arc<App>, call: &Call) -> Result<(), Thrown> {
    let in_scope =
        call.model == Model::CustomApis || call.model == Model::SystemApiHooks || level_of(call.model).is_some();
    if !in_scope || !call.operation.saves() {
        return Ok(());
    }
    let items: Vec<&Document> = match &call.body {
        Bson::Document(item) => vec![item],
        Bson::Array(items) => items.iter().filter_map(Bson::as_document).collect(),
        _ => Vec::new(),
    };
    for item in items {
        // A save of some values of a document (`PUT /:id`) is checked as the document it makes.
        let id = item.get("_id").filter(|id| is_truthy(id)).cloned().or_else(|| call.id.clone().map(Bson::String));
        let stored = match (&id, call.operation) {
            (Some(id), Operation::Change) => generic::find_by_id_in_database(app, call.model, id).await?,
            _ => None,
        };
        let whole = match stored {
            Some(mut stored) => {
                stored.extend(item.clone());
                stored
            }
            None => item.clone(),
        };
        let Some(user) = common::account(app, call.model, Some(&whole), None, id).await?.found().cloned() else {
            continue;
        };
        let pieces = if call.model == Model::CustomApis {
            code::custom_api_pieces(&whole)
        } else {
            code::hook_pieces(&whole, "")
        };
        if let Some(refused) = code::mixed_refusal(app, &user, &pieces) {
            return Err(common::bad_request(refused));
        }
        // The levels together : a pull of git checks them once all of them are written.
        if let Some(level) = level_of(call.model)
            && call.origin != Origin::GitPull
            && let Some(refused) = with_the_other_levels(app, &user, level, &whole, true).await?
        {
            return Err(common::bad_request(refused));
        }
    }
    Ok(())
}

/// Why the hooks of a document of a level can not run with the hooks of the levels above it (and, with `below`, of
/// the ones below it) : `None` when all of them are one language on one runtime.
async fn with_the_other_levels(
    app: &App,
    user: &Document,
    level: usize,
    document: &Document,
    below: bool,
) -> Result<Option<String>, Thrown> {
    let own = code::hook_pieces(document, &whose(level, document));
    let Some(first) = own.first() else { return Ok(None) };
    let user_id = user.get("_id").cloned().unwrap_or(Bson::Null);
    let named = |field: &str| document.get(field).cloned().unwrap_or(Bson::Null);
    for (other, (model, names)) in LEVELS.iter().enumerate() {
        if other == level || (other > level && !below) {
            continue;
        }
        // A level above is the one document which names what this one names of it ; a level below every document
        // which names what this one names.
        let shared = if other < level { *names } else { LEVELS[level].1 };
        let mut filter = doc! { "user": user_id.clone(), "instanceName": named("instanceName") };
        for name in shared {
            filter.insert(*name, named(name));
        }
        for found in generic::find(app, *model, &filter, None, None, None, None).await? {
            if found.get("_id") == document.get("_id") && document.get("_id").is_some() {
                continue;
            }
            let of = whose(other, &found);
            let mut pieces = vec![first.clone()];
            pieces.extend(code::hook_pieces(&found, &of));
            if let Some(refused) = code::mixed_refusal(app, user, &pieces) {
                return Ok(Some(refused));
            }
        }
    }
    Ok(None)
}

/// Why the hooks of the APIs of tables of an account can not stay as they are : the first document whose hooks are
/// in another language, or for another runtime, than the ones of a level above it. `None` when every API of the
/// account has its hooks in one language on one runtime. For a pull of git, once everything is written.
pub(crate) async fn of_account(app: &App, user: &Document) -> Result<Option<String>, Thrown> {
    let user_id = user.get("_id").cloned().unwrap_or(Bson::Null);
    for (level, (model, _)) in LEVELS.iter().enumerate().skip(1) {
        for document in generic::find(app, *model, &doc! { "user": user_id.clone() }, None, None, None, None).await? {
            if let Some(refused) = with_the_other_levels(app, user, level, &document, false).await? {
                return Ok(Some(refused));
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_levels_go_from_the_instance_down() {
        assert_eq!(level_of(Model::InstanceHooks), Some(0));
        assert_eq!(level_of(Model::InstanceApiHooks), Some(3));
        assert_eq!(level_of(Model::CustomApis), None);
        // Each level names what the one above it names, and one thing more.
        for pair in LEVELS.windows(2) {
            assert!(pair[1].1.starts_with(pair[0].1) && pair[1].1.len() == pair[0].1.len() + 1);
        }
        let document =
            doc! { "instanceName": "main", "databaseName": "shop", "collectionName": "orders", "apiId": "GEN_GET_ALL" };
        assert_eq!(whose(0, &document), " of the instance 'main'");
        assert_eq!(whose(1, &document), " of the database 'shop'");
        assert_eq!(whose(2, &document), " of the table 'orders'");
        assert_eq!(whose(3, &document), " of the API GEN_GET_ALL of the table 'orders'");
    }
}
