//! What follows every call of an API which writes rows (`apiCallEndCommon`).
//!
//! What was kept and depends on the rows of the table is dropped before the answer goes out : the caller can
//! send its next request at once, and must not be served what this call made stale. It is done for a call which
//! failed too, once it sent a write : a call can fail after it changed the table.

use std::sync::Arc;

use am_value::js::value::is_truthy;
use bson::{Bson, Document, doc};

use crate::app::{App, collection};
use crate::consts::{InstanceApiKind, text};
use crate::db_tokens;
use crate::error::Outcome;
use crate::request::AmData;

/// A table, by the names of its instance, its database and itself.
pub type TableName = (String, String, String);

/// Drops what was kept and depends on the rows of the table of the request. Each part runs on its own : one
/// which fails does not leave the others undone, and never fails the call. A call which sent no write (refused on
/// the way, answered by a hook) changed nothing : what was kept is still true, and no key of Redis is looked for.
pub async fn cleanup(app: &App, am: &AmData) {
    if !am.common.wrote {
        return;
    }
    let parts = [
        ("custom APIs", dependent_custom_apis(app, am).await),
        ("tables which refer to it", referring_tables(app, am).await),
        ("database tokens", database_tokens(app, am).await),
    ];
    for (what, done) in parts {
        if let Err(thrown) = done {
            tracing::error!(?thrown, what, table = %am.common.api.collection_id, "what was kept could not be dropped");
        }
    }
}

/// The custom APIs which say that their kept answers depend on the table (`resetCacheOnModificationOf` with
/// `DB:instance:database:table`) lose them (`resetCacheOfDependentsOnModification`).
async fn dependent_custom_apis(app: &App, am: &AmData) -> Outcome<()> {
    let Some(user) = am.common.user_id() else { return Ok(()) };
    let api = &am.common.api;
    let table = [api.instance_name.as_str(), api.database_name.as_str(), api.collection_name.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(":");
    drop_answers_depending_on(app, user, DependsOn::Table, &table).await
}

/// What the kept answers of an API can depend on, as `resetCacheOnModificationOf` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DependsOn {
    /// The rows of a table : `DB:instance:database:table`.
    Table,
    /// The calls of a custom API : `CA:name`.
    CustomApi,
}

impl DependsOn {
    /// What an entry of `resetCacheOnModificationOf` of this kind starts with.
    pub(crate) fn prefix(self) -> &'static str {
        match self {
            Self::Table => "DB",
            Self::CustomApi => "CA",
        }
    }

    /// An entry of `resetCacheOnModificationOf` names `name` as what the answers depend on
    /// (`buildResetCacheMap`).
    pub(crate) fn is_named_by(self, entry: &str, name: &str) -> bool {
        let prefix = self.prefix();
        entry.trim().starts_with(prefix) && entry.replacen(&format!("{prefix}:"), "", 1).trim() == name
    }
}

/// The custom APIs of an account which say that their kept answers depend on `name` lose them.
pub(crate) async fn drop_answers_depending_on(
    app: &App,
    user: bson::oid::ObjectId,
    on: DependsOn,
    name: &str,
) -> Outcome<()> {
    let custom_apis = app.find(collection::CUSTOM_APIS, doc! { "active": true, "user": user }).await?;
    for custom_api in custom_apis.iter() {
        let Ok(resets) = custom_api.get_array("resetCacheOnModificationOf") else { continue };
        let depends = resets.iter().filter_map(Bson::as_str).any(|entry| on.is_named_by(entry, name));
        if !depends {
            continue;
        }
        let (Ok(owner), Ok(id)) = (custom_api.get_object_id("user"), custom_api.get_object_id("_id")) else {
            continue;
        };
        app.answers.remove(&format!("AM:temp:user:{}:custom-api:{}:*", owner.to_hex(), id.to_hex())).await;
    }
    Ok(())
}

/// The tables whose schemas refer to the table of the request lose their kept answers
/// (`resetPrimaryKeyDependentData`) : a row which was changed or removed is in what was kept for them, and the
/// database may have removed their rows with it. Only the APIs of a schema which update or remove do this.
async fn referring_tables(app: &App, am: &AmData) -> Outcome<()> {
    use InstanceApiKind as K;
    let changes =
        matches!(am.kind.kind, K::UpdateMany | K::UpdateById | K::ReplaceById | K::DeleteById | K::QueryDelete);
    if !am.kind.schema || !changes {
        return Ok(());
    }
    let (Some(user), Some(parent)) = (am.common.user_id(), am.schema.as_ref()) else { return Ok(()) };
    let user_hex = user.to_hex();
    let memo_key = format!("{user_hex}:{}", parent.get("_id").map(am_value::js::value::to_text).unwrap_or_default());
    let tables = match app.referring_tables.get(&memo_key) {
        Some(tables) => tables,
        None => {
            let generation = app.referring_tables.generation();
            let found: Arc<[TableName]> = Arc::from(tables_referring_to(app, user, parent).await?);
            app.referring_tables.put(memo_key, Arc::clone(&found), generation);
            found
        }
    };
    for (instance, database, table) in tables.iter() {
        let key = ["AM:temp:user", &user_hex, "instance-api", instance, database, table]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(":");
        app.answers.remove(&format!("{key}:*")).await;
    }
    Ok(())
}

/// The tables with kept answers whose schemas have a column which refers to the table of `parent`.
async fn tables_referring_to(app: &App, user: bson::oid::ObjectId, parent: &Document) -> Outcome<Vec<TableName>> {
    let parent_id = parent.get("_id").cloned().unwrap_or(Bson::Null);
    let settings = app.find(collection::INSTANCE_API_SETTINGS, doc! { "enableCaching": true, "user": user }).await?;
    let mut tables = Vec::new();
    for setting in settings.iter() {
        let instance = setting.get_str("instanceName").unwrap_or_default();
        let database = setting.get("databaseName").cloned().unwrap_or(Bson::Null);
        let mut filter = doc! { "instanceName": instance, "databaseName": database };
        if setting.get_str("collectionName").ok() == Some(text::DATABASE_SETTINGS) {
            // Answers are kept for every table of the database.
            filter.insert("user", user);
            filter.insert("_id", doc! { "$ne": parent_id.clone() });
            for child in app.find(collection::SCHEMAS, filter).await?.iter() {
                tables.extend(table_of_referring(parent, child));
            }
        } else {
            filter.insert("collectionName", setting.get("collectionName").cloned().unwrap_or(Bson::Null));
            filter.insert("user", user);
            filter.insert("_id", doc! { "$ne": parent_id.clone() });
            if let Some(child) = app.find_one(collection::SCHEMAS, filter).await? {
                tables.extend(table_of_referring(parent, &child));
            }
        }
    }
    Ok(tables)
}

/// The table of `child`, when one of its columns, at any depth, refers to the table of `parent`
/// (`HasAnyFieldWhichDependsOnGivenSchema`).
pub(crate) fn table_of_referring(parent: &Document, child: &Document) -> Option<TableName> {
    let name = |schema: &Document, part: &str| schema.get_str(part).unwrap_or_default().to_owned();
    let properties = child.get_document("properties").ok()?;
    properties
        .values()
        .any(|property| refers_to(parent, child, property))
        .then(|| (name(child, "instanceName"), name(child, "databaseName"), name(child, "collectionName")))
}

fn refers_to(parent: &Document, child: &Document, property: &Bson) -> bool {
    match property {
        Bson::Array(items) => items.iter().any(|item| refers_to(parent, child, item)),
        Bson::Document(property) => {
            if !property.get("__type").is_some_and(is_truthy) {
                return property.values().any(|inner| refers_to(parent, child, inner));
            }
            // A column names the table it refers to as far as it is another one than its own.
            let named = |names: &[&str], own: &str| -> Option<Bson> {
                names
                    .iter()
                    .filter_map(|name| property.get(*name))
                    .find(|value| is_truthy(value))
                    .or_else(|| child.get(own))
                    .cloned()
            };
            named(&["instance"], "instanceName").as_ref() == parent.get("instanceName")
                && named(&["database"], "databaseName").as_ref() == parent.get("databaseName")
                && named(&["collection", "table"], "collectionName").as_ref() == parent.get("collectionName")
        }
        _ => false,
    }
}

/// The users which were read for the tokens of a database token generator are read again once their table
/// changed (`DBTokenCacheUtils.onInstanceDataModified`) : every process is told to drop them.
async fn database_tokens(app: &App, am: &AmData) -> Outcome<()> {
    let Some(user) = am.common.user_id() else { return Ok(()) };
    let user_hex = user.to_hex();
    let (instance, table) = written_table(am);
    let Some(key) = db_tokens::table_key(&user_hex, instance, table) else { return Ok(()) };

    let providers = app.find(collection::AUTH_PROVIDERS, doc! { "user": user }).await?;
    let is_read_for_tokens = providers.iter().any(|provider| {
        let kind = provider.get_str("generatorType").unwrap_or_default();
        if !kind.is_empty() && kind != "DB_TOKEN_GENERATOR" {
            return false;
        }
        let text = |name: &str| provider.get_str(name).ok().filter(|value| !value.is_empty());
        let table = text("collection").or_else(|| text("table")).unwrap_or_default();
        db_tokens::table_key(&user_hex, text("instance").unwrap_or_default(), table).as_deref() == Some(key.as_str())
    });
    if is_read_for_tokens {
        app.db_tokens.remove_table(&key);
    }
    if is_read_for_tokens {
        app.events.db_tokens_of_table_dropped(&key).await;
    }
    Ok(())
}

/// The instance and the table a call wrote to, as the request names them.
fn written_table(am: &AmData) -> (&str, &str) {
    let instance =
        am.instance.get_str("name").ok().filter(|name| !name.is_empty()).unwrap_or(&am.common.api.instance_name);
    let table = Some(am.common.base_param("collection"))
        .filter(|name| !name.is_empty())
        .unwrap_or(&am.common.api.collection_name);
    (instance, table)
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    #[test]
    fn a_schema_refers_to_a_table_through_a_column_at_any_depth() {
        let parent = doc! { "instanceName": "mysql", "databaseName": "shop", "collectionName": "customers" };
        let child = |properties: Bson| {
            doc! { "instanceName": "mysql", "databaseName": "shop", "collectionName": "orders", "properties": properties }
        };
        let orders = ("mysql".to_owned(), "shop".to_owned(), "orders".to_owned());

        let direct =
            child(bson!({ "id": { "__type": "number" }, "customer_id": { "__type": "number", "table": "customers" } }));
        assert_eq!(table_of_referring(&parent, &direct), Some(orders.clone()));
        let nested =
            child(bson!({ "lines": [{ "by": { "who": { "__type": "number", "collection": "customers" } } }] }));
        assert_eq!(table_of_referring(&parent, &nested), Some(orders));
        // Another database, or another table, is another table.
        let elsewhere =
            child(bson!({ "customer_id": { "__type": "number", "database": "crm", "table": "customers" } }));
        assert_eq!(table_of_referring(&parent, &elsewhere), None);
        let other = child(bson!({ "product_id": { "__type": "number", "table": "products" } }));
        assert_eq!(table_of_referring(&parent, &other), None);
        // A column which names no table is one of its own table.
        let own = child(bson!({ "id": { "__type": "number" } }));
        assert_eq!(table_of_referring(&parent, &own), None);
    }

    #[test]
    fn an_entry_names_what_the_kept_answers_depend_on() {
        let table = DependsOn::Table;
        assert!(table.is_named_by("DB:mongodb:inventory:customers", "mongodb:inventory:customers"));
        assert!(table.is_named_by("  DB: mongodb:inventory:customers ", "mongodb:inventory:customers"));
        assert!(!table.is_named_by("DB:mongodb:inventory:orders", "mongodb:inventory:customers"));
        assert!(!table.is_named_by("CA:mongodb:inventory:customers", "mongodb:inventory:customers"));

        let custom_api = DependsOn::CustomApi;
        assert!(custom_api.is_named_by("CA:sleepTime", "sleepTime"));
        assert!(!custom_api.is_named_by("CA:sleepTime2", "sleepTime"));
        assert!(!custom_api.is_named_by("DB:sleepTime", "sleepTime"));
        // What starts as an entry of the kind and has no `:` is taken as it is, as the Node.js backend takes it.
        assert!(custom_api.is_named_by("CAsleep", "CAsleep"));
    }
}
