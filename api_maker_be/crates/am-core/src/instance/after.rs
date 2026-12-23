//! What follows every call of an API which writes rows (`apiCallEndCommon`).
//!
//! What was kept and depends on the rows of the table is dropped before the answer goes out : the caller can
//! send its next request at once, and must not be served what this call made stale. It is done for a call which
//! failed too, once it sent a write : a call can fail after it changed the table.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use am_value::js::value::is_truthy;
use bson::{Bson, Document, doc};

use super::pipeline::Named;
use crate::app::{App, collection};
use crate::consts::{InstanceApiKind, text};
use crate::db_tokens;
use crate::engine::Family;
use crate::error::Outcome;
use crate::request::AmData;

/// A table, by the names of its instance, its database and itself.
pub type TableName = (String, String, String);

/// Drops what was kept and depends on the rows of the table of the request, when that was not done right after the write : a
/// call which failed once it had sent one. A call which sent no write (refused on the way, answered by a hook) changed
/// nothing : what was kept is still true. It never fails the call.
pub async fn cleanup(app: &App, am: &mut AmData) {
    if am.common.wrote && !am.common.is_told {
        super::written::tell(app, am).await;
    }
}

/// Drops what is kept of a collection a pipeline of the request wrote (`$out`, `$merge`) : the answers of the collection, the
/// ones of others which hold its rows ([`crate::cache::MadeOf`]), and the ones of the custom APIs which name it.
pub(super) async fn collection_written(app: &App, am: &AmData, written: &Named) {
    super::written::tell_of_collection(app, am, written.database(am), &written.collection).await;
}

/// The names a table goes by where a person names it : its own, and the one without its schema when that schema is the one
/// of a name which gives none (`public.tasks` and `tasks`).
fn names_of<'a>(table: &'a str, default_schema: Option<&str>) -> impl Iterator<Item = &'a str> {
    let short = default_schema.and_then(|schema| table.strip_prefix(schema)?.strip_prefix('.'));
    std::iter::once(table).chain(short)
}

/// The schema a table of the instance of the request is in when its name gives none.
fn default_schema(app: &App, am: &AmData) -> Option<&'static str> {
    app.engines.kind_of(&am.instance).and_then(|kind| kind.default_schema)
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

    /// What an entry of `resetCacheOnModificationOf` names, when it is one of this kind.
    pub(crate) fn named_by(self, entry: &str) -> Option<String> {
        let prefix = self.prefix();
        entry.trim().starts_with(prefix).then(|| entry.replacen(&format!("{prefix}:"), "", 1).trim().to_owned())
    }

    /// An entry of `resetCacheOnModificationOf` names what goes by `names` as what the answers depend on
    /// (`buildResetCacheMap`).
    pub(crate) fn is_named_by(self, entry: &str, names: &[String]) -> bool {
        self.named_by(entry).is_some_and(|named| names.contains(&named))
    }
}

/// The kept answers ([`crate::cache::Answers::drop_kept`]) of the custom APIs of an account which say that they depend on
/// what goes by `names`.
pub(crate) async fn answers_depending_on(
    app: &App,
    user: bson::oid::ObjectId,
    on: DependsOn,
    names: &[String],
) -> Outcome<Vec<String>> {
    let custom_apis = app.find(collection::CUSTOM_APIS, doc! { "active": true, "user": user }).await?;
    let mut answers = Vec::new();
    for custom_api in custom_apis.iter() {
        let Ok(resets) = custom_api.get_array("resetCacheOnModificationOf") else { continue };
        let depends = resets.iter().filter_map(Bson::as_str).any(|entry| on.is_named_by(entry, names));
        if !depends {
            continue;
        }
        let (Ok(owner), Ok(id)) = (custom_api.get_object_id("user"), custom_api.get_object_id("_id")) else {
            continue;
        };
        answers.push(format!("AM:temp:user:{}:custom-api:{}:*", owner.to_hex(), id.to_hex()));
    }
    Ok(answers)
}

/// The instance, the database and the table an entry of `resetCacheOnModificationOf` names (`DB:instance:database:table`), as
/// the account calls them.
pub(super) fn table_named_by(entry: &str) -> Option<TableName> {
    let named = DependsOn::Table.named_by(entry)?;
    let (instance, rest) = named.split_once(':')?;
    let (database, table) = rest.split_once(':')?;
    Some((instance.trim().to_owned(), database.trim().to_owned(), table.trim().to_owned()))
}

/// The tables, by what the keys of their kept answers start with, whose schemas refer to the table of the request
/// (`resetPrimaryKeyDependentData`), after an
/// update or a removal by the APIs of its schema : for the rows of the table which are in what was kept for the others. The
/// ones without a schema (`/api/gen`) leave that to the answers themselves, which know what they are made of
/// ([`crate::cache::MadeOf`]) : an answer which holds none of these rows stays.
///
/// And whoever removed rows of an SQL database : the ones of the tables whose rows can have gone with them.
pub(super) async fn referring_tables(app: &App, am: &AmData) -> Outcome<Vec<String>> {
    use InstanceApiKind as K;
    let removes = match am.kind.kind {
        K::DeleteById | K::QueryDelete => true,
        K::UpdateMany | K::UpdateById | K::ReplaceById => false,
        _ => return Ok(Vec::new()),
    };
    let refer = am.kind.schema;
    let cascades = removes && am.family() == Family::Sql;
    let Some(user) = am.common.user_id().filter(|_| refer || cascades) else { return Ok(Vec::new()) };
    let api = &am.common.api;
    let parent = match am.schema.as_deref() {
        Some(schema) => table_of(schema),
        None => (api.instance_name.clone(), api.database_name.clone(), api.collection_name.clone()),
    };
    let user_hex = user.to_hex();
    let default_schema = default_schema(app, am);
    // (With what the instance is : a request can know the one of before a change.)
    let schema = default_schema.unwrap_or_default();
    let key = |what: &str| [user_hex.as_str(), &parent.0, &parent.1, &parent.2, schema, what].join(":");
    let mut tables = BTreeSet::new();
    if refer {
        let found = tables_referring_to(app, user, &parent, default_schema);
        tables.extend(remembered(app, key("refer"), found).await?.iter().cloned());
    }
    if cascades {
        let found = tables_removed_with(app, user, &parent, default_schema);
        tables.extend(remembered(app, key("removed"), found).await?.iter().cloned());
    }
    let answers = tables.iter().map(|(instance, database, table)| {
        let parts = ["AM:temp:user", &user_hex, "instance-api", instance, database, table];
        parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(":")
    });
    Ok(answers.collect())
}

/// Tables which follow from the schemas and the settings : they are looked for (`find`) once, and again when one of these
/// changed.
async fn remembered(
    app: &App,
    key: String,
    find: impl Future<Output = Outcome<Vec<TableName>>>,
) -> Outcome<Arc<[TableName]>> {
    if let Some(tables) = app.referring_tables.get(&key) {
        return Ok(tables);
    }
    let generation = app.referring_tables.generation();
    let found: Arc<[TableName]> = Arc::from(find.await?);
    app.referring_tables.put(key, Arc::clone(&found), generation);
    Ok(found)
}

/// The schemas of the tables whose answers are kept.
async fn schemas_with_kept_answers(app: &App, user: bson::oid::ObjectId) -> Outcome<Vec<Arc<Document>>> {
    let settings = app.find(collection::INSTANCE_API_SETTINGS, doc! { "enableCaching": true, "user": user }).await?;
    let mut schemas = Vec::new();
    for setting in settings.iter() {
        let instance = setting.get_str("instanceName").unwrap_or_default();
        let database = setting.get("databaseName").cloned().unwrap_or(Bson::Null);
        let mut filter = doc! { "instanceName": instance, "databaseName": database };
        if setting.get_str("collectionName").ok() == Some(text::DATABASE_SETTINGS) {
            // Answers are kept for every table of the database.
            filter.insert("user", user);
            schemas.extend(app.find(collection::SCHEMAS, filter).await?.iter().cloned());
        } else {
            filter.insert("collectionName", setting.get("collectionName").cloned().unwrap_or(Bson::Null));
            filter.insert("user", user);
            schemas.extend(app.find_one(collection::SCHEMAS, filter).await?);
        }
    }
    Ok(schemas)
}

/// The tables with kept answers whose schemas have a column which refers to the table `parent`, whose name may leave out
/// `default_schema`. (What is kept of `parent` itself was dropped with the write.)
async fn tables_referring_to(
    app: &App,
    user: bson::oid::ObjectId,
    parent: &TableName,
    default_schema: Option<&str>,
) -> Outcome<Vec<TableName>> {
    let schemas = schemas_with_kept_answers(app, user).await?;
    let tables = schemas.iter().filter_map(|child| table_of_referring(parent, child, default_schema));
    Ok(tables.filter(|table| table != parent).collect())
}

/// The tables an SQL database may have removed rows of with the ones which were removed of `parent` (`ON DELETE CASCADE`), as
/// far as the schemas say it ([`tables_which_follow`]) : the ones of its database, and the ones of others whose answers are
/// kept. Of the first nothing needs to be kept : the answer of another table can hold such a row.
async fn tables_removed_with(
    app: &App,
    user: bson::oid::ObjectId,
    parent: &TableName,
    default_schema: Option<&str>,
) -> Outcome<Vec<TableName>> {
    let kept = app.find(collection::INSTANCE_API_SETTINGS, doc! { "enableCaching": true, "user": user }).await?;
    if kept.is_empty() {
        return Ok(Vec::new());
    }
    let of_database = doc! { "instanceName": &parent.0, "databaseName": &parent.1, "user": user };
    let schemas = app.find(collection::SCHEMAS, of_database).await?;
    let elsewhere = schemas_with_kept_answers(app, user).await?;
    Ok(tables_which_follow(parent, schemas.iter().chain(&elsewhere).map(Arc::as_ref), default_schema))
}

/// The tables of the instance of `parent` which have a column which refers to it, the ones which refer to one of these, and
/// so on : each once, `parent` is none of them. A column can leave out the schema of the table, when it is `default_schema`.
/// (A virtual field is no column : the table it names refers to its own, no row goes the other way.)
fn tables_which_follow<'a>(
    parent: &TableName,
    schemas: impl Iterator<Item = &'a Document>,
    default_schema: Option<&str>,
) -> Vec<TableName> {
    let mut referring: BTreeMap<TableName, Vec<TableName>> = BTreeMap::new();
    for schema in schemas {
        let table = table_of(schema);
        if table.0 == parent.0 {
            for named in named_by(schema, false) {
                referring.entry(named).or_default().push(table.clone());
            }
        }
    }
    let mut tables = vec![parent.clone()];
    let mut met = BTreeSet::from([parent.clone()]);
    let mut at = 0;
    while let Some((instance, database, table)) = tables.get(at).cloned() {
        for name in names_of(&table, default_schema) {
            let named = (instance.clone(), database.clone(), name.to_owned());
            let found = referring.get(&named).into_iter().flatten();
            tables.extend(found.filter(|table| met.insert((*table).clone())).cloned());
        }
        at += 1;
    }
    tables.remove(0);
    tables
}

/// The table of `child`, when one of its columns, at any depth, refers to the table of `parent`
/// (`HasAnyFieldWhichDependsOnGivenSchema`). A column can leave out the schema of the table, when it is `default_schema`.
pub(crate) fn table_of_referring(
    (instance, database, table): &TableName,
    child: &Document,
    default_schema: Option<&str>,
) -> Option<TableName> {
    let named = tables_named_by(child);
    names_of(table, default_schema)
        .any(|table| named.contains(&(instance.clone(), database.clone(), table.to_owned())))
        .then(|| table_of(child))
}

/// The table of a schema.
pub(crate) fn table_of(schema: &Document) -> TableName {
    let name = |part: &str| schema.get_str(part).unwrap_or_default().to_owned();
    (name("instanceName"), name("databaseName"), name("collectionName"))
}

/// The tables the columns of a schema refer to, at any depth, and the ones its virtual fields name : its own for a column
/// which names none.
pub(crate) fn tables_named_by(schema: &Document) -> BTreeSet<TableName> {
    named_by(schema, true)
}

/// [`tables_named_by`], with the ones the virtual fields name or without them.
fn named_by(schema: &Document, by_virtual_fields: bool) -> BTreeSet<TableName> {
    fn walk(own: &TableName, property: &Bson, by_virtual_fields: bool, found: &mut BTreeSet<TableName>) {
        match property {
            Bson::Array(items) => items.iter().for_each(|item| walk(own, item, by_virtual_fields, found)),
            Bson::Document(property) if !property.get("__type").is_some_and(is_truthy) => {
                property.values().for_each(|inner| walk(own, inner, by_virtual_fields, found));
            }
            Bson::Document(property) if !by_virtual_fields && property.get("isVirtualField").is_some_and(is_truthy) => {
            }
            Bson::Document(property) => {
                // A column names the table it refers to as far as it is another one than its own.
                let named = |names: &[&str], own: &str| -> String {
                    let named = names.iter().filter_map(|name| property.get(*name)).find(|value| is_truthy(value));
                    named.map_or_else(|| own.to_owned(), am_value::js::value::to_text)
                };
                found.insert((
                    named(&["instance"], &own.0),
                    named(&["database"], &own.1),
                    named(&["collection", "table"], &own.2),
                ));
            }
            _ => {}
        }
    }
    let (own, mut found) = (table_of(schema), BTreeSet::new());
    if let Ok(properties) = schema.get_document("properties") {
        properties.values().for_each(|property| walk(&own, property, by_virtual_fields, &mut found));
    }
    found
}

/// The tables the users of the tokens of an account are read from ([`db_tokens::table_key`]).
pub(super) async fn tables_of_tokens(app: &App, user: bson::oid::ObjectId) -> Outcome<BTreeSet<String>> {
    let user_hex = user.to_hex();
    let providers = app.find(collection::AUTH_PROVIDERS, doc! { "user": user }).await?;
    let tables = providers.iter().filter_map(|provider| {
        let kind = provider.get_str("generatorType").unwrap_or_default();
        if !kind.is_empty() && kind != "DB_TOKEN_GENERATOR" {
            return None;
        }
        let text = |name: &str| provider.get_str(name).ok().filter(|value| !value.is_empty());
        let table = text("collection").or_else(|| text("table")).unwrap_or_default();
        db_tokens::table_key(&user_hex, text("instance").unwrap_or_default(), table)
    });
    Ok(tables.collect())
}

/// Tables were written which the users of tokens are read from ([`db_tokens::table_key`],
/// `DBTokenCacheUtils.onInstanceDataModified`). Every process reads them again.
pub(super) async fn sources_written(app: &App, tokens: &[String]) {
    for key in tokens {
        app.db_tokens.remove_table(key);
        app.events.db_tokens_of_table_dropped(key).await;
    }
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;
    use crate::instance::kept_deep_tests::{Keeping, Shop};

    #[test]
    fn a_schema_refers_to_a_table_through_a_column_at_any_depth() {
        let table = |database: &str, table: &str| ("mysql".to_owned(), database.to_owned(), table.to_owned());
        let parent = table("shop", "customers");
        let child = |properties: Bson| {
            doc! { "instanceName": "mysql", "databaseName": "shop", "collectionName": "orders", "properties": properties }
        };
        let orders = table("shop", "orders");

        let direct =
            child(bson!({ "id": { "__type": "number" }, "customer_id": { "__type": "number", "table": "customers" } }));
        assert_eq!(table_of_referring(&parent, &direct, None), Some(orders.clone()));
        let nested =
            child(bson!({ "lines": [{ "by": { "who": { "__type": "number", "collection": "customers" } } }] }));
        assert_eq!(table_of_referring(&parent, &nested, None), Some(orders));
        // Another database, or another table, is another table.
        let elsewhere =
            child(bson!({ "customer_id": { "__type": "number", "database": "crm", "table": "customers" } }));
        assert_eq!(table_of_referring(&parent, &elsewhere, None), None);
        let other = child(bson!({ "product_id": { "__type": "number", "table": "products" } }));
        assert_eq!(table_of_referring(&parent, &other, None), None);
        // A column which names no table is one of its own table.
        let own = child(bson!({ "id": { "__type": "number" } }));
        assert_eq!(table_of_referring(&parent, &own, None), None);
    }

    #[test]
    fn a_table_goes_by_its_name_without_the_schema_a_name_without_one_is_in() {
        let names = |table: &'static str, default: Option<&str>| names_of(table, default).collect::<Vec<_>>();
        // PostgreSQL.
        assert_eq!(names("public.tasks", Some("public")), ["public.tasks", "tasks"]);
        // A table of another schema has one name : the short one is another table.
        assert_eq!(names("crm.tasks", Some("public")), ["crm.tasks"]);
        assert_eq!(names("publications.tasks", Some("public")), ["publications.tasks"]);
        // MySQL and MongoDB : their tables are in no schema.
        assert_eq!(names("tasks", None), ["tasks"]);
        assert_eq!(names("public.tasks", None), ["public.tasks"]);
    }

    #[test]
    fn the_tables_which_follow_another_one_refer_to_it_over_any_number_of_tables() {
        let schema = |name: &str, others: &[&str]| {
            let mut properties = doc! { "id": { "__type": "number" } };
            for other in others {
                properties.insert(format!("of_{other}"), doc! { "__type": "number", "table": *other });
            }
            // The rows which refer to its own ones, which are no column of it.
            let visits = doc! { "__type": "number", "isVirtualField": true, "table": "visits" };
            properties.insert("visits", bson!([{ "of_it": visits }]));
            doc! { "instanceName": "shop", "databaseName": "main", "collectionName": name, "properties": properties }
        };
        let of_another_server = doc! {
            "instanceName": "crm", "databaseName": "main", "collectionName": "public.calls",
            "properties": { "customer_id": { "__type": "number", "instance": "shop", "table": "customers" } },
        };
        let schemas = [
            schema("public.visits", &["customers", "public.cities"]),
            schema("public.customers", &["public.cities", "public.customers"]),
            schema("public.cities", &["countries"]),
            schema("public.countries", &[]),
            schema("public.teams", &["people"]),
            schema("public.people", &["public.teams"]),
            schema("public.notes", &[]),
            schema("crm.visits", &["crm.customers"]),
            of_another_server,
        ];
        let follow = |table: &str| {
            let parent = ("shop".to_owned(), "main".to_owned(), table.to_owned());
            let mut names: Vec<String> = tables_which_follow(&parent, schemas.iter(), Some("public"))
                .into_iter()
                .map(|(.., table)| table)
                .collect();
            names.sort();
            names
        };
        assert_eq!(follow("public.countries"), ["public.cities", "public.customers", "public.visits"]);
        assert_eq!(follow("public.cities"), ["public.customers", "public.visits"]);
        assert_eq!(follow("public.customers"), ["public.visits"]);
        assert_eq!(follow("crm.customers"), ["crm.visits"]);
        // Two which refer to each other.
        assert_eq!(follow("public.teams"), ["public.people"]);
        for alone in ["public.visits", "public.notes", "public.unknown"] {
            assert!(follow(alone).is_empty(), "{alone}");
        }
        // The same names in another database are other tables.
        let elsewhere = ("shop".to_owned(), "other".to_owned(), "public.countries".to_owned());
        assert!(tables_which_follow(&elsewhere, schemas.iter(), Some("public")).is_empty());
    }

    /// (It needs what the tests of `kept_deep_tests.rs` need.)
    #[tokio::test(flavor = "multi_thread")]
    async fn a_removal_reaches_tables_nothing_is_kept_of_and_the_kept_ones_of_another_database() {
        let Some(shop) = Shop::open_with("kept_removed_elsewhere", Keeping::TheDatabase, &[]).await else { return };
        let keeps_nothing = bson::oid::ObjectId::new();
        let table = |database: &str, table: &str| ("mysql".to_owned(), database.to_owned(), table.to_owned());
        for account in [shop.account, keeps_nothing] {
            let schema = |database: &str, table: &str, refers_to: &str| {
                doc! {
                    "user": account, "active": true, "instanceName": "mysql", "databaseName": database,
                    "collectionName": table, "properties": {
                        "id": { "__type": "number" },
                        "other_id": { "__type": "number", "database": "shop", "table": refers_to },
                    },
                }
            };
            let schemas = vec![
                schema("shop", "orders", "products"),
                schema("shop", "visits", "orders"),
                schema("stock", "items", "products"),
                schema("stock", "notes", "products"),
            ];
            shop.store(collection::SCHEMAS, schemas).await;
        }
        let kept = doc! {
            "user": shop.account, "instanceName": "mysql", "databaseName": "stock", "collectionName": "items",
            "apiId": "items", "enableCaching": true,
        };
        shop.store(collection::INSTANCE_API_SETTINGS, vec![kept]).await;

        let products = table("shop", "products");
        let reached = async |account| {
            let mut reached = tables_removed_with(&shop.app, account, &products, None).await.expect("read");
            reached.sort();
            reached
        };
        assert_eq!(
            reached(shop.account).await,
            [table("shop", "orders"), table("shop", "visits"), table("stock", "items")]
        );
        assert!(reached(keeps_nothing).await.is_empty(), "no answer can hold a row which was removed");
        shop.close().await;
    }

    #[test]
    fn a_column_refers_to_a_table_whose_schema_it_leaves_out() {
        let table = |name: &str| ("shop".to_owned(), "main".to_owned(), name.to_owned());
        let parent = table("public.customers");
        let child = |customers: &str| {
            doc! {
                "instanceName": "shop", "databaseName": "main", "collectionName": "public.orders",
                "properties": { "customer_id": { "__type": "number", "table": customers } },
            }
        };
        let orders = table("public.orders");
        let refers = |table: &str| table_of_referring(&parent, &child(table), Some("public"));
        assert_eq!(refers("customers"), Some(orders.clone()));
        assert_eq!(refers("public.customers"), Some(orders));
        assert_eq!(refers("crm.customers"), None);
        assert_eq!(refers("customers_old"), None);
        // Without a schema the table of another one is meant by its whole name only.
        assert_eq!(table_of_referring(&table("crm.customers"), &child("customers"), Some("public")), None);
    }

    #[test]
    fn an_entry_names_what_the_kept_answers_depend_on() {
        let names = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
        let (table, customers) = (DependsOn::Table, names(&["mongodb:inventory:customers"]));
        assert!(table.is_named_by("DB:mongodb:inventory:customers", &customers));
        assert!(table.is_named_by("  DB: mongodb:inventory:customers ", &customers));
        assert!(!table.is_named_by("DB:mongodb:inventory:orders", &customers));
        assert!(!table.is_named_by("CA:mongodb:inventory:customers", &customers));
        // Any of the names the table goes by.
        let tasks = names(&["pg:main:public.tasks", "pg:main:tasks"]);
        assert!(table.is_named_by("DB:pg:main:public.tasks", &tasks));
        assert!(table.is_named_by("DB:pg:main:tasks", &tasks));
        assert!(!table.is_named_by("DB:pg:main:crm.tasks", &tasks));

        let (custom_api, sleep_time) = (DependsOn::CustomApi, names(&["sleepTime"]));
        assert!(custom_api.is_named_by("CA:sleepTime", &sleep_time));
        assert!(!custom_api.is_named_by("CA:sleepTime2", &sleep_time));
        assert!(!custom_api.is_named_by("DB:sleepTime", &sleep_time));
        // What starts as an entry of the kind and has no `:` is taken as it is, as the Node.js backend takes it.
        assert!(custom_api.is_named_by("CAsleep", &names(&["CAsleep"])));
    }
}
