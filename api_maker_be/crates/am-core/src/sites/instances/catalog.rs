//! The databases, tables and indexes of the instances of an account, as the pages of the instances show them.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use super::{account, body_of, id_of, items_of, js_error, named_instance, reach};
use crate::app::{App, collection};
use crate::consts::text;
use crate::engine::Engine;
use crate::engine::indexes::Index;
use crate::error::Thrown;
use crate::request::{AmData, ApiRequest};
use crate::sites::generic;
use crate::sites::models::Model;

/// What JavaScript throws when it sets a property of nothing : the instance the body names is not there.
fn no_instance() -> Thrown {
    js_error("TypeError", "Cannot set properties of null (setting 'baseParams')")
}

/// What JavaScript throws when it iterates what is no list.
fn not_iterable(name: &str) -> Thrown {
    js_error("TypeError", format!("{name} is not iterable"))
}

/// A list of the body, or the error of iterating what is no list.
fn list_of(request: &ApiRequest, name: &str) -> Result<Vec<Document>, Thrown> {
    if matches!(request.body, Bson::Array(_)) { Ok(items_of(request)) } else { Err(not_iterable(name)) }
}

/// A text of an object as a template of JavaScript writes it (`undefined` for what is not there).
fn shown(object: &Document, name: &str) -> String {
    object.get(name).map_or_else(|| "undefined".to_owned(), to_text)
}

/// Orders documents by a text in small letters, as `_.orderBy` with `toLowerCase()` does : the order of
/// JavaScript (UTF-16 code units), equal ones as they were.
fn by_lower_case(items: &mut [Document], name: &str) {
    let key = |item: &Document| -> Vec<u16> { shown_or_empty(item, name).to_lowercase().encode_utf16().collect() };
    items.sort_by_cached_key(key);
}

fn shown_or_empty(object: &Document, name: &str) -> String {
    object.get(name).filter(|value| is_truthy(value)).map(to_text).unwrap_or_default()
}

/// The names API Maker keeps its own data under : they are no databases of an account.
pub(super) async fn own_databases(app: &App) -> Vec<String> {
    let mut names = vec![app.meta.database().name().to_owned()];
    if let Some(logs) = app.logs.database(app).await {
        names.push(logs.name().to_owned());
    }
    names
}

/// `POST /:apiPath/get-databases` (`getDatabases`) : for every instance of the body, its databases with their
/// sizes, as the account calls them, and whether settings were made for each.
pub(super) async fn databases(app: &Arc<App>, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let body = body_of(request);
    let user = account(app, api_path, "_id").await?;
    let user_id = id_of(&user)?;
    let Some(Bson::Array(ids)) = body.get("instanceIds") else { return Err(not_iterable("arrOfInstanceIds")) };
    let own = own_databases(app).await;
    let mut lists = Vec::with_capacity(ids.len());
    for id in ids {
        // An instance of the account : the id of an instance of another account finds none.
        let filter = generic::cast_filter(Model::Instances, &doc! { "_id": id.clone(), "user": user_id })?;
        let Some(instance) = app.find_one(collection::INSTANCES, filter).await? else {
            return Err(js_error("TypeError", "Cannot read properties of null (reading 'type')"));
        };
        let name = instance.get_str("name").unwrap_or_default().to_owned();
        let (am, engine) = reach(app, &user, Arc::clone(&instance), "", "").await?;
        let mut databases = engine.catalog().databases_with_stats(app, &am).await?;
        for database in &mut databases {
            database.insert("instanceId", instance.get("_id").cloned().unwrap_or(Bson::Undefined));
            database.insert("instanceName", name.as_str());
            database.insert("_id", format!("{name}:{}", shown(database, "db")));
        }
        if instance.get_str("type").ok() == Some("MONGO_DB") {
            databases.retain(|database| !own.contains(&shown(database, "db")));
        }
        by_lower_case(&mut databases, "db");

        let settings = generic::find(
            app,
            Model::InstanceApiSettings,
            &doc! {
                "instanceName": &name, "collectionName": text::DATABASE_SETTINGS, "apiId": text::DATABASE_SETTINGS,
                "active": true, "user": user_id,
            },
            Some(&Bson::Document(doc! { "instanceName": 1, "databaseName": 1, "collectionName": 1 })),
            None,
            None,
            None,
        )
        .await?;
        let with_settings: HashSet<String> = settings.iter().map(|setting| shown(setting, "databaseName")).collect();
        for database in &mut databases {
            let made = with_settings.contains(&shown(database, "db"));
            database.insert("databaseSettingIsCreated", made);
        }
        lists.push(Bson::Array(databases.into_iter().map(Bson::Document).collect()));
    }
    Ok(Bson::Array(lists))
}

/// The expression a name of a database is found with in any case (`getDbNameRegexQueryForMongoDB`). The name
/// goes into it as it is.
pub(super) fn any_case(database: &str) -> Document {
    doc! { "$regex": format!("^({database})$"), "$options": "i" }
}

/// `POST /:apiPath/get-collections` (`getCollections`) : the tables of databases, with whether a schema was
/// made for each, settings were made for it, and it changed since its schema was made. Schemas whose table is
/// gone come last, marked so.
pub(super) async fn collections(app: &Arc<App>, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let user = account(app, api_path, "_id").await?;
    let user_id = id_of(&user)?;
    let items = list_of(request, "insDbArr")?;
    let mut lists = Vec::with_capacity(items.len());
    for item in &items {
        let given_instance = item.get("instanceName").cloned().unwrap_or(Bson::Undefined);
        let Some(instance) = named_instance(app, &given_instance, user_id).await? else { return Err(no_instance()) };
        let name = instance.get_str("name").unwrap_or_default().to_owned();
        let environment_db = shown(item, "database");

        let schemas = generic::find(
            app,
            Model::Schemas,
            &doc! {
                "instanceName": to_text(&given_instance), "databaseName": any_case(&environment_db), "user": user_id,
            },
            Some(&Bson::Document(doc! {
                "_id": 1, "instanceName": 1, "databaseName": 1, "collectionName": 1, "tableUpdateTime": 1, "tableCreateTime": 1,
            })),
            None,
            None,
            None,
        )
        .await?;
        let schema_of: HashMap<String, &Document> =
            schemas.iter().map(|schema| (shown(schema, "collectionName"), schema)).collect();
        let settings = generic::find(
            app,
            Model::InstanceApiSettings,
            &doc! {
                "instanceName": given_instance.clone(), "databaseName": any_case(&environment_db),
                "apiId": text::COLLECTION_SETTINGS, "active": true, "user": user_id,
            },
            Some(&Bson::Document(doc! { "instanceName": 1, "databaseName": 1, "collectionName": 1 })),
            None,
            None,
            None,
        )
        .await?;
        let with_settings: HashSet<String> = settings.iter().map(|setting| shown(setting, "collectionName")).collect();

        let (am, engine) = reach(app, &user, Arc::clone(&instance), &environment_db, "").await?;
        let mut tables = engine.catalog().collections(app, &am, &environment_db).await?;
        let changes = engine.catalog().table_changes(app, &am, &environment_db, None).await?;
        let change_of: HashMap<String, &Document> =
            changes.iter().map(|change| (shown(change, "collection"), change)).collect();
        let mut listed: HashSet<String> = HashSet::new();
        for table in &mut tables {
            let table_name = shown(table, "name");
            listed.insert(table_name.clone());
            table.insert("instanceName", name.as_str());
            table.insert("databaseName", environment_db.as_str());
            table.insert("_id", format!("{name}:{environment_db}:{table_name}"));
            let schema = schema_of.get(&table_name).copied();
            table.insert("schemaIsGenerated", schema.is_some());
            table.insert("collectionSettingIsCreated", with_settings.contains(&table_name));
            // The table changed when the times the database gives are not the ones the schema was made at.
            let defined =
                |schema: &Document, name: &str| schema.get(name).is_some_and(|value| !matches!(value, Bson::Undefined));
            let changed = match (change_of.get(&table_name), schema) {
                (Some(change), Some(schema))
                    if defined(schema, "tableUpdateTime") && defined(schema, "tableCreateTime") =>
                {
                    change.get("tableCreateTime") != schema.get("tableCreateTime")
                        || change.get("tableUpdateTime") != schema.get("tableUpdateTime")
                }
                _ => false,
            };
            table.insert("isChangeHappenedInTable", changed);
        }
        // The numbers of each table, for a caller which asks for them (the AI tools) : the pages do not.
        if item.get("withStats").is_some_and(is_truthy) {
            // In the order of the answer : the first tables of it get their numbers.
            by_lower_case(&mut tables, "name");
            with_stats(app, &am, engine.as_ref(), &environment_db, &mut tables).await;
        }
        for schema in &schemas {
            let table_name = shown(schema, "collectionName");
            if listed.contains(&table_name) {
                continue;
            }
            tables.push(doc! {
                "_id": format!("{}:{}:{table_name}", shown(schema, "instanceName"), shown(schema, "databaseName")),
                "name": schema.get("collectionName").cloned().unwrap_or(Bson::Undefined),
                "instanceName": schema.get("instanceName").cloned().unwrap_or(Bson::Undefined),
                "databaseName": schema.get("databaseName").cloned().unwrap_or(Bson::Undefined),
                "schemaIsGenerated": true,
                "isCollectionDeleted": true,
            });
        }
        by_lower_case(&mut tables, "name");
        lists.push(Bson::Array(tables.into_iter().map(Bson::Document).collect()));
    }
    Ok(Bson::Array(lists))
}

/// The most tables of one list which get their numbers ([`with_stats`]) : the others are named only.
const MOST_WITH_STATS: usize = 200;
/// The rows of a table are counted exactly up to this many ; past it, the estimate of the catalog stands.
const COUNTED_UP_TO: u32 = 10_000;
/// How many tables are asked about at once.
const STATS_AT_ONCE: usize = 4;

/// Adds to the first [`MOST_WITH_STATS`] tables of a list what the catalog says of each, as `stats` : the rows, the
/// bytes of the data and of the indexes ([`stats_of`]). The list never fails for a table which can not be read.
async fn with_stats(app: &App, am: &AmData, engine: &dyn Engine, database: &str, tables: &mut [Document]) {
    let names: Vec<String> = tables.iter().take(MOST_WITH_STATS).map(|table| shown(table, "name")).collect();
    let mut found = Vec::with_capacity(names.len());
    for some in names.chunks(STATS_AT_ONCE) {
        let asked = some.iter().map(|name| stats_of(app, am, engine, database, name));
        found.extend(futures_util::future::join_all(asked).await);
    }
    for (table, stats) in tables.iter_mut().zip(found) {
        table.insert("stats", stats);
    }
}

/// The numbers of a table : what its catalog keeps (never a scan), and `rows`, counted exactly up to
/// [`COUNTED_UP_TO`] (`rowsExact`), else the estimate of the catalog. What can not be read is left out.
async fn stats_of(app: &App, am: &AmData, engine: &dyn Engine, database: &str, table: &str) -> Document {
    let catalog = engine.catalog();
    let (stats, counted) = tokio::join!(
        catalog.stats(app, am, database, table),
        catalog.rows_up_to(app, am, database, table, u64::from(COUNTED_UP_TO) + 1),
    );
    let mut out = match stats {
        Ok(stats) => stats.to_document(),
        Err(thrown) => {
            tracing::debug!(error = %crate::system::indexes::said(&thrown), table, "the numbers of a table can not be read");
            Document::new()
        }
    };
    let estimate = out
        .get("rowCountEstimate")
        .and_then(am_value::js::value::as_number)
        .filter(|rows| rows.is_finite() && *rows >= 0.0);
    let most = f64::from(COUNTED_UP_TO);
    let (rows, exact) = match counted {
        Ok(counted) if counted.is_finite() && (0.0..=most).contains(&counted) => (Some(counted), true),
        // More than were counted : the estimate, when it says as many at least.
        Ok(counted) if counted > most => (Some(estimate.map_or(counted, |estimate| estimate.max(counted))), false),
        _ => (estimate, false),
    };
    if let Some(rows) = rows {
        out.insert("rows", am_value::json5::number_value(rows));
        out.insert("rowsExact", exact);
    }
    out
}

/// The indexes of a table as the pages show them (`GetIndexOutputInCommonFormat`) : the name, the fields and
/// whether it is unique, with what the kind of database adds, and an id.
fn shown_indexes(kind: &str, instance: &str, database: &str, table: &str, indexes: &[Index]) -> Vec<Document> {
    indexes
        .iter()
        .map(|index| {
            let mut shown = doc! {
                "name": index.name.as_str(),
                "key": index.key.clone(),
                "indexTypeCommon": if index.unique { "UNIQUE" } else { "NORMAL" },
            };
            if kind == "POSTGRE_SQL_DB" {
                shown.insert("indexMethodCommon", index.method.clone().unwrap_or(Bson::Undefined));
            }
            shown.insert("_id", format!("{instance}:{database}:{table}:{}", index.name));
            shown
        })
        .collect()
}

/// `POST /:apiPath/get-indexes` (`getIndexes`) : the indexes of tables. A table whose indexes can not be read
/// has none, the others are still listed.
pub(super) async fn indexes(app: &Arc<App>, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let user = account(app, api_path, "_id").await?;
    let user_id = id_of(&user)?;
    let items = list_of(request, "insDbArr")?;
    let mut lists = Vec::with_capacity(items.len());
    for item in &items {
        let given_instance = item.get("instanceName").cloned().unwrap_or(Bson::Undefined);
        let Some(instance) = named_instance(app, &given_instance, user_id).await? else { return Err(no_instance()) };
        let name = instance.get_str("name").unwrap_or_default().to_owned();
        let environment_db = shown(item, "databaseName");
        let table = shown(item, "collectionName");
        let (am, engine) = reach(app, &user, Arc::clone(&instance), &environment_db, &table).await?;
        let found = match engine.catalog().indexes(app, &am, &environment_db, &table).await {
            Ok(found) => found,
            Err(thrown) => {
                tracing::debug!(error = %crate::system::indexes::said(&thrown), table, "the indexes of a table can not be read");
                Vec::new()
            }
        };
        let kind = instance.get_str("type").unwrap_or_default();
        let mut shown = shown_indexes(kind, &name, &environment_db, &table, &found);
        by_lower_case(&mut shown, "name");
        lists.push(Bson::Array(shown.into_iter().map(Bson::Document).collect()));
    }
    Ok(Bson::Array(lists))
}

/// `POST /:apiPath/create-indexes` (`createIndexes`) : makes the indexes of the body, each noted in the log of
/// the indexes. The answer is what the drivers answered.
pub(super) async fn create_indexes(app: &Arc<App>, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let user = account(app, api_path, "_id").await?;
    let user_id = id_of(&user)?;
    let items = list_of(request, "createIndexArr")?;
    let mut answers = Vec::with_capacity(items.len());
    for item in &items {
        let given_instance = item.get("instanceName").cloned().unwrap_or(Bson::Undefined);
        let Some(instance) = named_instance(app, &given_instance, user_id).await? else { return Err(no_instance()) };
        let environment_db = shown(item, "databaseNameEnv");
        let mut wanted = item.clone();
        wanted.insert("databaseNameEnv", environment_db.as_str());
        wanted.insert("user", user_id);
        let table = shown(item, "collectionName");
        let (am, engine) = reach(app, &user, Arc::clone(&instance), &environment_db, &table).await?;
        let answer = engine.catalog().create_index(app, &am, &wanted).await?;
        crate::system::indexes::log::created(app, &wanted, &environment_db).await?;
        answers.push(answer);
    }
    Ok(Bson::Array(answers))
}

/// `POST /:apiPath/drop-indexes` (`dropIndexes`) : removes indexes of tables, each noted in the log of the
/// indexes. The answer is what the drivers answered.
pub(super) async fn drop_indexes(app: &Arc<App>, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let user = account(app, api_path, "_id").await?;
    let user_id = id_of(&user)?;
    let items = list_of(request, "insDbArr")?;
    let mut answers = Vec::with_capacity(items.len());
    for item in &items {
        let given_instance = item.get("instanceName").cloned().unwrap_or(Bson::Undefined);
        let Some(instance) = named_instance(app, &given_instance, user_id).await? else { return Err(no_instance()) };
        let name = instance.get_str("name").unwrap_or_default().to_owned();
        let environment_db = shown(item, "databaseName");
        let table = shown(item, "collectionName");
        let names: Vec<String> =
            item.get_array("indexNames").map(|names| names.iter().map(to_text).collect()).unwrap_or_default();
        let (am, engine) = reach(app, &user, Arc::clone(&instance), &environment_db, &table).await?;
        let answer = engine.catalog().drop_indexes(app, &am, &environment_db, &table, &names).await?;
        for index in &names {
            crate::system::indexes::log::dropped(app, &name, &environment_db, &table, index, user_id, "UI").await?;
        }
        answers.push(answer);
    }
    Ok(Bson::Array(answers))
}

/// `POST /:apiPath/get-index-fields` (`getIndexFields`) : every path of the schema of a table an index can name.
pub(super) async fn index_fields(app: &Arc<App>, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let body = body_of(request);
    let user = account(app, api_path, "_id").await?;
    let user_id = id_of(&user)?;
    let given_instance = body.get("instanceName").cloned().unwrap_or(Bson::Undefined);
    let instance = named_instance(app, &given_instance, user_id).await?;
    let environment_db = shown(&body, "databaseName");
    let Some(instance) = instance else {
        return Err(js_error("TypeError", "Cannot read properties of null (reading 'name')"));
    };
    let name = instance.get_str("name").unwrap_or_default();
    let schema = generic::find_one(
        app,
        Model::Schemas,
        &doc! {
            "instanceName": name, "databaseName": environment_db, "collectionName": body.get("collectionName").cloned().unwrap_or(Bson::Undefined),
            "active": true, "user": user_id,
        },
        None,
    )
    .await?;
    let paths = schema.map(|schema| crate::instance::schema::all_paths(&schema, true)).unwrap_or_default();
    Ok(Bson::Document(paths.into_iter().map(|path| (path, Bson::Int32(1))).collect()))
}

/// `POST /:apiPath/get-table-count` (`getTableCount`) : how many rows tables hold. A table which can not be
/// counted has no count, the others are still counted.
pub(super) async fn table_counts(app: &Arc<App>, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let user = account(app, api_path, "_id").await?;
    let user_id = id_of(&user)?;
    let items = list_of(request, "insDbArr")?;
    let mut counts = Vec::with_capacity(items.len());
    for item in &items {
        let given_instance = item.get("instanceName").cloned().unwrap_or(Bson::Undefined);
        let Some(instance) = named_instance(app, &given_instance, user_id).await? else { return Err(no_instance()) };
        let environment_db = shown(item, "databaseName");
        let table = shown(item, "collectionName");
        let (am, _) = reach(app, &user, Arc::clone(&instance), &environment_db, &table).await?;
        // Every row : `generateCountQuery` of an empty `find`.
        let everything = Bson::Document(Document::new());
        let count = match crate::instance::read::count_of(app, &am, Some(&everything)).await {
            Ok(count) => count,
            Err(thrown) => {
                tracing::debug!(error = %crate::system::indexes::said(&thrown), table, "a table can not be counted");
                Bson::Null
            }
        };
        counts.push(Bson::Document(doc! {
            "instanceName": given_instance,
            "databaseName": item.get("databaseName").cloned().unwrap_or(Bson::Undefined),
            "collectionName": item.get("collectionName").cloned().unwrap_or(Bson::Undefined),
            "count": count,
        }));
    }
    Ok(Bson::Array(counts))
}
