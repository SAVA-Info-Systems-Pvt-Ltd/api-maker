//! The pages of the instances which change or describe the databases of a server (`InstancesMUtils`) : databases
//! made and removed, collections of MongoDB made, renamed and removed, the storage of MongoDB compacted (a
//! database, or every database of an instance), the schema of a table as code and the schemas kept for tables.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::number::to_fixed;
use am_value::js::value::{is_truthy, to_text};
use am_value::json5::number_value;

use super::schema_code::{code_of_fields, schema_name, tree_of_properties, with_schema_name};
use super::{account, active_instance, body_of, id_of, js_error, reach};
use crate::app::{App, collection};
use crate::engine::script;
use crate::error::Thrown;
use crate::request::{AmData, ApiRequest};
use crate::sites::definitions::{self, Defined};
use crate::sites::generic;
use crate::sites::models::Model;

/// The sample schema of an empty collection of MongoDB (`src/json/DefaultEmptyMongoSchema.ts`).
static DEFAULT_EMPTY_MONGO_SCHEMA: &str = include_str!("../../../assets/DefaultEmptyMongoSchema.ts");

/// The error a page answers for what failed in its `try` : the message only, with the status of a failure.
fn failed(thrown: &Thrown) -> Thrown {
    Thrown::Errors(vec![doc! { "message": crate::system::indexes::said(thrown), "code": 500 }])
}

/// The instance of a page, the one of the path or of the body, which the page changes the clone of : JavaScript
/// fails setting the parameters of the request on an instance which is not there.
async fn instance_for(app: &App, name: &Bson, user: bson::oid::ObjectId) -> Result<Arc<Document>, Thrown> {
    active_instance(app, name, user)
        .await?
        .ok_or_else(|| js_error("TypeError", "Cannot set properties of null (setting 'baseParams')"))
}

/// What a request of the account knows about a database of an instance.
async fn database_request(
    app: &App,
    user: &Arc<Document>,
    instance: Arc<Document>,
    database: &str,
) -> Result<(AmData, Arc<dyn crate::engine::Engine>), Thrown> {
    reach(app, user, instance, database, "").await
}

/// `POST /:apiPath/:instanceName/databases` (`createDatabase`) : a database made with the options of the body
/// (`{ name, charset, collation, owner, template, encoding, locale, firstCollection, ifNotExists }`, see
/// `am_ddl::database`). A database of MongoDB is made with its first
/// collection. What is wrong with the body, and what the server refused, is answered as the error.
pub(super) async fn create_database(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let user = account(app, api_path, "_id").await?;
    let body = body_of(request);
    let name = Bson::String(request.param("instanceName").unwrap_or_default().to_owned());
    let instance = instance_for(app, &name, id_of(&user)?).await?;
    let kind_name = instance.get_str("type").unwrap_or_default().to_owned();
    let Some(kind) = am_ddl::Kind::of(&kind_name) else {
        return Err(failed(&Thrown::exception(format!("This database type is not supported : {kind_name}"))));
    };
    let first = app.settings.am.db.mongo.default_first_collection_name.clone();
    let made = am_ddl::database::generate(kind, &body, &first);
    if let Some(issue) = made.issues.iter().find(|issue| issue.is_error()) {
        let message =
            if issue.path.is_empty() { issue.message.clone() } else { format!("{} : {}", issue.path, issue.message) };
        return Err(Thrown::Errors(vec![doc! { "message": message, "field": &issue.path, "code": 400 }]));
    }
    let (design, _) = am_ddl::database::read(&body);
    // The statements run in no database of the server, the new one is not there yet; MongoDB makes a database with
    // its first collection, in it.
    let (database, statements) = if kind == am_ddl::Kind::MongoDb {
        let collection = am_ddl::database::first_collection(&design, &first);
        (design.name.clone(), vec![script::Statement::Command(doc! { "create": collection })])
    } else {
        (String::new(), made.statements.into_iter().map(script::Statement::Sql).collect())
    };
    let run = async {
        let (am, engine) = database_request(app, &user, instance, &database).await?;
        let options = script::RunOptions { stop_on_error: true, atomic: false };
        let report = engine.catalog().run_script(app, &am, &database, &statements, options).await?;
        match report.first_error() {
            Some(error) => Err(Thrown::Errors(vec![error.clone()])),
            None => Ok(Bson::Boolean(true)),
        }
    };
    answered(run.await)
}

/// `POST /:apiPath/remove-database` (`dropDatabase`)
pub(super) async fn drop_database(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let body = body_of(request);
    let user = account(app, api_path, "_id").await?;
    let name = body.get("instanceName").cloned().unwrap_or(Bson::Undefined);
    let instance = instance_for(app, &name, id_of(&user)?).await?;
    let database = body.get("databaseName").map(to_text).unwrap_or_else(|| "undefined".to_owned());
    let removed = async {
        let (am, engine) = database_request(app, &user, instance, &database).await?;
        engine.catalog().drop_database(app, &am, &database).await
    };
    answered(removed.await)
}

/// What a page answers for what a database said : it as the data when it is something, else as the error; what
/// failed as its message.
fn answered(said: Result<Bson, Thrown>) -> Result<Bson, Thrown> {
    match said {
        Ok(said) if is_truthy(&said) => Ok(said),
        Ok(said) => Err(Thrown::Errors(vec![said.as_document().cloned().unwrap_or_default()])),
        Err(thrown) => Err(failed(&thrown)),
    }
}

/// The client of MongoDB for a request : what the driver of Node.js says of a connection string of another kind
/// of database.
async fn mongo_client(
    app: &App,
    am: &AmData,
    engine: &Arc<dyn crate::engine::Engine>,
) -> Result<mongodb::Client, Thrown> {
    let Some(driver) = engine.documents() else {
        return Err(Thrown::exception(
            r#"Invalid scheme, expected connection string to start with "mongodb://" or "mongodb+srv://""#,
        ));
    };
    driver.client(app, am).await
}

/// What a command of MongoDB which failed gives the page : the error as data when the server answered it, else
/// the failure.
fn said_by_mongo(error: &mongodb::error::Error) -> Result<Bson, Thrown> {
    match error.kind.as_ref() {
        mongodb::error::ErrorKind::Command(_) => Ok(crate::engine::mongo::error_as_data(error)),
        _ => Err(Thrown::exception(error.to_string())),
    }
}

/// The names of a collection page : the account, its instance, the database as the server calls it.
struct OfCollection {
    user: Arc<Document>,
    instance: Arc<Document>,
    database: String,
}

async fn of_collection(app: &App, request: &ApiRequest, api_path: &str) -> Result<OfCollection, Thrown> {
    let user = account(app, api_path, "_id").await?;
    let name = Bson::String(request.param("instanceName").unwrap_or_default().to_owned());
    let instance = instance_for(app, &name, id_of(&user)?).await?;
    let database = request.param("database").unwrap_or_default().to_owned();
    Ok(OfCollection { user, instance, database })
}

/// `POST /:apiPath/:instanceName/:database/collections` (`createCollection`) : a collection of MongoDB.
pub(super) async fn create_collection(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let OfCollection { user, instance, database } = of_collection(app, request, api_path).await?;
    let body = body_of(request);
    let name = body.get("name").map(to_text).unwrap_or_else(|| "undefined".to_owned());
    let made = async {
        let (am, engine) = database_request(app, &user, instance, &database).await?;
        let client = mongo_client(app, &am, &engine).await?;
        let made = client.database(&database).create_collection(&name).await;
        crate::links::changed(app, &am, Some(&database)).await;
        match made {
            Ok(()) => Ok(Bson::Boolean(true)),
            Err(error) => said_by_mongo(&error),
        }
    };
    answered(made.await)
}

/// `PUT /:apiPath/:instanceName/:database/collections` (`renameCollection`) : a collection of MongoDB renamed, and
/// the schema of the account for it.
pub(super) async fn rename_collection(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let OfCollection { user, instance, database } = of_collection(app, request, api_path).await?;
    let body = body_of(request);
    let from = body.get("oldName").map(to_text).unwrap_or_else(|| "undefined".to_owned());
    let to = body.get("newName").map(to_text).unwrap_or_else(|| "undefined".to_owned());
    let instance_name = instance.get_str("name").unwrap_or_default().to_owned();
    let renamed = async {
        let (am, engine) = database_request(app, &user, instance, &database).await?;
        let client = mongo_client(app, &am, &engine).await?;
        let command = doc! { "renameCollection": format!("{database}.{from}"), "to": format!("{database}.{to}"), "dropTarget": false };
        let said = client.database("admin").run_command(command).await;
        crate::links::changed(app, &am, Some(&database)).await;
        let said = match said {
            Ok(_) => Bson::Boolean(true),
            Err(error) => return said_by_mongo(&error),
        };
        // The Node.js backend renames the schema for an error of the server too : only a rename which was made
        // renames it here.
        let owner = id_of(&user)?;
        let filter =
            doc! { "instanceName": &instance_name, "databaseName": &database, "collectionName": &from, "user": owner };
        rename_schema(app, filter, &to).await?;
        for table in [&from, &to] {
            definitions::tell(app, owner, Defined::of_table(&instance_name, &database, table)).await;
        }
        Ok(said)
    };
    answered(renamed.await)
}

/// The schema a filter finds named for another collection (`MR.updateOne`, `$set: { collectionName }`).
async fn rename_schema(app: &App, filter: Document, to: &str) -> Result<(), Thrown> {
    let filter = generic::cast_filter(Model::Schemas, &filter)?;
    let Some(mongoose) = am_models::model(Model::Schemas.spec().collection) else { return Ok(()) };
    let update =
        crate::sites::with_models(|context| am_models::update(&mongoose, &doc! { "collectionName": to }, context))
            .map_err(|error| generic::cast_error(&error))?;
    generic::documents(app, Model::Schemas)
        .await
        .update_one(filter, update)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    generic::written(app, Model::Schemas).await;
    Ok(())
}

/// `DELETE /:apiPath/:instanceName/:database/collections/:collection` (`dropCollection`)
pub(super) async fn drop_collection(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let OfCollection { user, instance, database } = of_collection(app, request, api_path).await?;
    let name = request.param("collection").unwrap_or_default().to_owned();
    let removed = async {
        let (am, engine) = database_request(app, &user, instance, &database).await?;
        let client = mongo_client(app, &am, &engine).await?;
        let removed = client.database(&database).collection::<Document>(&name).drop().await;
        crate::links::changed(app, &am, Some(&database)).await;
        match removed {
            Ok(()) => Ok(Bson::Boolean(true)),
            Err(error) => said_by_mongo(&error),
        }
    };
    answered(removed.await)
}

/// What a step of the compact pages throws : `{ message, code }` as the page answers it.
fn refused(message: impl Into<String>, code: i32) -> Thrown {
    Thrown::Errors(vec![doc! { "message": message.into(), "code": code }])
}

/// The instance and the database of the compact pages (`getInstanceAndDatabaseForCompact`) : an instance of
/// MongoDB only.
async fn compacted(
    app: &App,
    request: &ApiRequest,
    api_path: &str,
) -> Result<(mongodb::Client, Arc<Document>, String), Thrown> {
    let body = body_of(request);
    let user = account(app, api_path, "_id").await?;
    let name = body.get("instanceName").cloned().unwrap_or(Bson::Undefined);
    let Some(instance) = active_instance(app, &name, id_of(&user)?).await? else {
        let shown = body.get("instanceName").map_or_else(|| "undefined".to_owned(), to_text);
        return Err(refused(format!("Unable to get instance with name '{shown}'."), 404));
    };
    if instance.get_str("type").ok() != Some("MONGO_DB") {
        return Err(refused("Database compact is supported on MongoDB instances only.", 400));
    }
    let database = body.get("database").map(to_text).unwrap_or_else(|| "undefined".to_owned());
    let (am, engine) = database_request(app, &user, Arc::clone(&instance), &database).await?;
    let client = mongo_client(app, &am, &engine).await?;
    Ok((client, instance, database))
}

/// What the compact pages answer for what failed : `{ message, code }`, the code of what threw when it has one.
fn compact_failed(thrown: Thrown) -> Thrown {
    match thrown {
        Thrown::Errors(errors) if errors.first().is_some_and(|error| error.contains_key("code")) => {
            Thrown::Errors(errors)
        }
        other => failed(&other),
    }
}

/// `POST /:apiPath/get-database-compact-stats` (`getDatabaseCompactStats`) : the storage of every collection of a
/// database of MongoDB, before a compact.
pub(super) async fn compact_stats(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let read = async {
        let (client, instance, database) = compacted(app, request, api_path).await?;
        let mut stats = stats_before(&client, &database).await?;
        by_storage(&mut stats);
        Ok(report(instance.get("name"), &database, stats, false, 0))
    };
    read.await.map_err(compact_failed)
}

/// `POST /:apiPath/compact-database` (`compactDatabase`) : `compact` on every collection of a database of MongoDB,
/// with the storage before and after.
pub(super) async fn compact(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let started = std::time::Instant::now();
    let run = async {
        let (client, instance, database) = compacted(app, request, api_path).await?;
        let mut stats = compact_collections(&client, &database).await?;
        by_storage(&mut stats);
        let took = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        Ok(report(instance.get("name"), &database, stats, true, took))
    };
    run.await.map_err(compact_failed)
}

/// The storage of every collection of a database, before a compact.
async fn stats_before(client: &mongodb::Client, database: &str) -> Result<Vec<Document>, Thrown> {
    let mut stats = Vec::new();
    for (name, skipped) in compactable(client, database).await? {
        stats.push(stat_before(client, database, &name, skipped).await);
    }
    Ok(stats)
}

/// `compact` on every collection of a database, one after the other : each with its storage before and after,
/// or why it was skipped or failed.
async fn compact_collections(client: &mongodb::Client, database: &str) -> Result<Vec<Document>, Thrown> {
    let mut stats = Vec::new();
    for (name, skipped) in compactable(client, database).await? {
        let mut stat = stat_before(client, database, &name, skipped).await;
        if stat.contains_key("skippedReason") || stat.get("success") == Some(&Bson::Boolean(false)) {
            stats.push(stat);
            continue;
        }
        let db = client.database(database);
        let mut done = db.run_command(doc! { "compact": &name }).await;
        if let Err(error) = &done
            && error.to_string().contains("force")
        {
            done = db.run_command(doc! { "compact": &name, "force": true }).await;
        }
        let after = match done {
            Ok(_) => collection_stats(client, database, &name).await,
            Err(error) => Err(error),
        };
        let number =
            |stat: &Document, name: &str| stat.get(name).and_then(am_value::js::value::as_number).unwrap_or(0.0);
        match after {
            Ok(after) => {
                let before = number(&stat, "storageSizeBefore");
                let freed = (before - after[2]).max(0.0);
                stat.insert("storageSizeAfter", number_value(after[2]));
                stat.insert("freeStorageSizeAfter", number_value(after[3]));
                stat.insert("totalIndexSizeAfter", number_value(after[4]));
                stat.insert("freedBytes", number_value(freed));
                stat.insert("freedPercentage", freed_percentage(before, freed));
                stat.insert("success", true);
            }
            Err(error) => {
                stat.insert("success", false);
                stat.insert("error", message_of(&error, "Unable to compact collection."));
                // The numbers after are the ones before, so the totals stay true.
                for (after, before) in [
                    ("storageSizeAfter", "storageSizeBefore"),
                    ("freeStorageSizeAfter", "freeStorageSizeBefore"),
                    ("totalIndexSizeAfter", "totalIndexSizeBefore"),
                ] {
                    let before = number(&stat, before);
                    stat.insert(after, number_value(before));
                }
                stat.insert("freedBytes", 0);
                stat.insert("freedPercentage", 0);
            }
        }
        stats.push(stat);
    }
    Ok(stats)
}

/// The databases of the server itself, which compacting a whole instance leaves alone : `local` holds the oplog,
/// `config` the sessions, `admin` the users.
const SERVER_DATABASES: [&str; 3] = ["admin", "config", "local"];

/// What the instance compact pages work on : the client of an instance of MongoDB, the instance, and the names of its
/// databases, in the order of their names in small letters. They are the databases the databases page lists, but for
/// the ones of API Maker itself.
struct InstanceCompact {
    client: mongodb::Client,
    instance: Arc<Document>,
    databases: Vec<String>,
}

/// The instance of the instance compact pages, from `{ instanceName }` : an instance of MongoDB only.
async fn instance_compacted(app: &App, request: &ApiRequest, api_path: &str) -> Result<InstanceCompact, Thrown> {
    let body = body_of(request);
    let user = account(app, api_path, "_id").await?;
    let name = body.get("instanceName").cloned().unwrap_or(Bson::Undefined);
    let Some(instance) = active_instance(app, &name, id_of(&user)?).await? else {
        let shown = body.get("instanceName").map_or_else(|| "undefined".to_owned(), to_text);
        return Err(refused(format!("Unable to get instance with name '{shown}'."), 404));
    };
    if instance.get_str("type").ok() != Some("MONGO_DB") {
        return Err(refused("Instance compact is supported on MongoDB instances only.", 400));
    }
    let (am, engine) = database_request(app, &user, Arc::clone(&instance), "").await?;
    let client = mongo_client(app, &am, &engine).await?;
    let own = super::catalog::own_databases(app).await;
    let mut databases = Vec::new();
    for found in engine.catalog().databases_with_stats(app, &am).await? {
        let name = found.get("db").map(to_text).unwrap_or_default();
        if name.is_empty() || own.contains(&name) {
            continue;
        }
        databases.push(name);
    }
    databases.sort_by_cached_key(|name| name.to_lowercase().encode_utf16().collect::<Vec<u16>>());
    Ok(InstanceCompact { client, instance, databases })
}

/// `POST /:apiPath/get-instance-compact-stats` : the storage of every collection of every database of an
/// instance of MongoDB, before a compact.
pub(super) async fn instance_compact_stats(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let read = async {
        let InstanceCompact { client, instance, databases } = instance_compacted(app, request, api_path).await?;
        let mut done = Vec::with_capacity(databases.len());
        for name in databases {
            let stats = if SERVER_DATABASES.contains(&name.as_str()) {
                Ok(Vec::new())
            } else {
                stats_before(&client, &name).await
            };
            done.push((name, stats));
        }
        Ok(instance_report(instance.get("name"), done, false, 0))
    };
    read.await.map_err(compact_failed)
}

/// `POST /:apiPath/compact-instance` : `compact` on every collection of every database of an instance of MongoDB,
/// one database after the other, with the storage before and after. A database which fails does not stop the
/// others : its error is in its row of `databases`.
pub(super) async fn compact_instance(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let started = std::time::Instant::now();
    let run = async {
        let InstanceCompact { client, instance, databases } = instance_compacted(app, request, api_path).await?;
        let mut done = Vec::with_capacity(databases.len());
        for name in databases {
            let stats = if SERVER_DATABASES.contains(&name.as_str()) {
                Ok(Vec::new())
            } else {
                compact_collections(&client, &name).await
            };
            done.push((name, stats));
        }
        let took = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        Ok(instance_report(instance.get("name"), done, true, took))
    };
    run.await.map_err(compact_failed)
}

/// The totals of the compact of an instance : the ones of `report` over the collections of every database (each
/// collection with the `database` it is in), and `databases`, the totals of each database, with why it was skipped or
/// what failed in it.
fn instance_report(
    instance: Option<&Bson>,
    databases: Vec<(String, Result<Vec<Document>, Thrown>)>,
    compacted: bool,
    took: u64,
) -> Bson {
    const DATABASE_TOTALS: [&str; 8] = [
        "totalStorageSizeBefore",
        "totalStorageSizeAfter",
        "totalFreedBytes",
        "totalFreedPercentage",
        "compactedCount",
        "failedCount",
        "skippedCount",
        "collectionCount",
    ];
    let mut collections = Vec::new();
    let mut rows = Vec::with_capacity(databases.len());
    let mut failed_databases = 0;
    for (name, stats) in databases {
        let mut row = doc! { "name": name.as_str() };
        match stats {
            Ok(_) if SERVER_DATABASES.contains(&name.as_str()) => {
                row.insert("skippedReason", "Compact leaves the admin, config and local databases of MongoDB alone.");
            }
            Ok(mut stats) => {
                for stat in &mut stats {
                    stat.insert("database", name.as_str());
                }
                let count = stats.len();
                if let Bson::Document(mut totals) = report(instance, &name, stats.clone(), compacted, 0) {
                    totals.insert("collectionCount", i64::try_from(count).unwrap_or(i64::MAX));
                    for key in DATABASE_TOTALS {
                        if let Some(value) = totals.remove(key) {
                            row.insert(key, value);
                        }
                    }
                }
                collections.extend(stats);
            }
            Err(thrown) => {
                failed_databases += 1;
                row.insert("success", false);
                row.insert("error", crate::system::indexes::said(&thrown));
            }
        }
        rows.push(Bson::Document(row));
    }
    by_storage(&mut collections);
    let database_count = i64::try_from(rows.len()).unwrap_or(i64::MAX);
    let mut answer = match report(instance, "", collections, compacted, took) {
        Bson::Document(answer) => answer,
        _ => Document::new(),
    };
    answer.remove("database");
    answer.insert("databaseCount", database_count);
    answer.insert("failedDatabaseCount", failed_databases);
    answer.insert("databases", rows);
    Bson::Document(answer)
}

/// The message of an error of the driver, or `fallback` when it has none.
fn message_of(error: &mongodb::error::Error, fallback: &str) -> String {
    let message = crate::engine::mongo::message_of(error);
    if message.is_empty() { fallback.to_owned() } else { message }
}

/// The collections of a database in the order of their names in small letters, each with why it can not be
/// compacted when it can not (`listCollectionsForCompact`).
async fn compactable(client: &mongodb::Client, database: &str) -> Result<Vec<(String, Option<String>)>, Thrown> {
    let said = client
        .database(database)
        .run_command(doc! { "listCollections": 1, "authorizedCollections": true })
        .await
        .map_err(|error| Thrown::exception(crate::engine::mongo::message_of(&error)))?;
    let batch = said
        .get_document("cursor")
        .ok()
        .and_then(|cursor| cursor.get_array("firstBatch").ok())
        .cloned()
        .unwrap_or_default();
    let mut found: Vec<(String, Option<String>)> = Vec::new();
    for collection in batch {
        let Bson::Document(collection) = collection else { continue };
        let name = collection.get("name").map(to_text).unwrap_or_default();
        let kind = collection.get("type").filter(|kind| is_truthy(kind)).map(to_text);
        let skipped = match kind {
            Some(kind) if kind != "collection" => Some(format!("Compact is not supported on a {kind}.")),
            _ if name.starts_with("system.") => Some("Compact is not supported on system collections.".to_owned()),
            _ => None,
        };
        found.push((name, skipped));
    }
    found.sort_by_cached_key(|(name, _)| name.to_lowercase().encode_utf16().collect::<Vec<u16>>());
    Ok(found)
}

/// The storage of a collection before it is compacted (`buildCollectionStatBeforeCompact`).
async fn stat_before(client: &mongodb::Client, database: &str, name: &str, skipped: Option<String>) -> Document {
    let mut stat = doc! {
        "name": name,
        "documentCount": 0,
        "dataSize": 0,
        "storageSizeBefore": 0,
        "freeStorageSizeBefore": 0,
        "totalIndexSizeBefore": 0,
    };
    if let Some(skipped) = &skipped {
        stat.insert("skippedReason", skipped.as_str());
    }
    match collection_stats(client, database, name).await {
        Ok([count, size, storage, free, indexes]) => {
            for (key, value) in [
                ("documentCount", count),
                ("dataSize", size),
                ("storageSizeBefore", storage),
                ("freeStorageSizeBefore", free),
                ("totalIndexSizeBefore", indexes),
            ] {
                stat.insert(key, number_value(value));
            }
        }
        // A view has no storage : the reason it is skipped says enough.
        Err(error) if skipped.is_none() => {
            stat.insert("success", false);
            stat.insert("error", message_of(&error, "Unable to read collection stats."));
        }
        Err(_) => {}
    }
    stat
}

/// The numbers of a collection (`readCollectionStats`) : count, size, storage size, free storage size, size of
/// the indexes. `collStats` first, `$collStats` where the command is not there.
async fn collection_stats(
    client: &mongodb::Client,
    database: &str,
    name: &str,
) -> Result<[f64; 5], mongodb::error::Error> {
    let db = client.database(database);
    let stats = match db.run_command(doc! { "collStats": name, "scale": 1 }).await {
        Ok(stats) => stats,
        Err(error) => {
            let pipeline = [doc! { "$collStats": { "storageStats": { "scale": 1 } } }];
            let fallback = async {
                use futures_util::TryStreamExt as _;
                let found: Vec<Document> =
                    db.collection::<Document>(name).aggregate(pipeline).await?.try_collect().await?;
                Ok::<_, mongodb::error::Error>(
                    found.into_iter().next().and_then(|first| first.get_document("storageStats").ok().cloned()),
                )
            };
            match fallback.await {
                Ok(Some(stats)) => stats,
                // The error of `collStats` says more than the one of the fallback.
                _ => return Err(error),
            }
        }
    };
    let number = |key: &str| {
        stats
            .get(key)
            .and_then(am_value::js::value::as_number)
            .filter(|value| *value != 0.0 && !value.is_nan())
            .unwrap_or(0.0)
    };
    Ok([number("count"), number("size"), number("storageSize"), number("freeStorageSize"), number("totalIndexSize")])
}

/// `_.orderBy(stats, storageSizeBefore, desc)` : the largest first, equal ones as they were.
fn by_storage(stats: &mut [Document]) {
    let size = |stat: &Document| stat.get("storageSizeBefore").and_then(am_value::js::value::as_number).unwrap_or(0.0);
    stats.sort_by(|left, right| size(right).partial_cmp(&size(left)).unwrap_or(std::cmp::Ordering::Equal));
}

/// The share of the storage a compact freed, in percent with two decimals (`getFreedPercentage`).
fn freed_percentage(before: f64, freed: f64) -> Bson {
    if before == 0.0 || before.is_nan() {
        return Bson::Int32(0);
    }
    number_value(am_value::js::number::string_to_number(&to_fixed(freed / before * 100.0, 2)))
}

/// The totals of a compact (`buildCompactReport`).
fn report(instance: Option<&Bson>, database: &str, stats: Vec<Document>, compacted: bool, took: u64) -> Bson {
    let mut before = 0.0;
    let mut after = 0.0;
    let (mut done, mut failed, mut skipped) = (0, 0, 0);
    for stat in &stats {
        let size_before = stat
            .get("storageSizeBefore")
            .and_then(am_value::js::value::as_number)
            .filter(|size| *size != 0.0)
            .unwrap_or(0.0);
        before += size_before;
        after += match stat.get("storageSizeAfter") {
            Some(size) if am_value::js::value::type_of(size) == "number" => {
                am_value::js::value::as_number(size).unwrap_or(0.0)
            }
            _ => size_before,
        };
        if stat.contains_key("skippedReason") {
            skipped += 1;
        } else if stat.get("success") == Some(&Bson::Boolean(false)) {
            failed += 1;
        } else if compacted {
            done += 1;
        }
    }
    let freed = (before - after).max(0.0);
    #[expect(clippy::cast_precision_loss, reason = "a JavaScript number is a double")]
    let took = took as f64;
    Bson::Document(doc! {
        "instanceName": instance.cloned().unwrap_or(Bson::Undefined),
        "database": database,
        "collections": stats.into_iter().map(Bson::Document).collect::<Vec<_>>(),
        "totalStorageSizeBefore": number_value(before),
        "totalStorageSizeAfter": number_value(after),
        "totalFreedBytes": number_value(freed),
        "totalFreedPercentage": freed_percentage(before, freed),
        "isCompacted": compacted,
        "compactedCount": done,
        "failedCount": failed,
        "skippedCount": skipped,
        "durationMS": number_value(took),
    })
}

/// `GET /:apiPath/:instanceName/:database/:collection/get-schema` (`getSchema`) : the fields of a table and the
/// code of a schema for them, with the name the schema gets in git. A collection of MongoDB without documents
/// gets the sample schema. The code is TypeScript, as every schema is.
pub(super) async fn table_schema(
    app: &App,
    request: &ApiRequest,
    api_path: &str,
    warnings: &mut Vec<Document>,
) -> Result<Bson, Thrown> {
    let user = account(app, api_path, "_id").await?;
    let user_id = id_of(&user)?;
    let instance_name = request.param("instanceName").unwrap_or_default().to_owned();
    let instance = active_instance(app, &Bson::String(instance_name.clone()), user_id).await?;
    let database = request.param("database").unwrap_or_default().to_owned();
    let table = request.param("collection").unwrap_or_default().to_owned();
    let made = async {
        let name = generated_name(app, &instance_name, &database, &table, user_id).await?;
        let Some(instance) = instance else {
            return Err(js_error("TypeError", "Cannot read properties of null (reading 'type')"));
        };
        let kind = instance.get_str("type").unwrap_or_default().to_owned();
        let (am, engine) = reach(app, &user, instance, &database, &table).await?;
        let fields = engine.catalog().fields(app, &am, &database, &table).await?;
        let tables = if kind == "MONGO_DB" {
            engine.catalog().tables(app, &am, &database).await?.into_iter().map(Bson::String).collect()
        } else {
            Vec::new()
        };
        let fields_object = doc! { "fields": fields.iter().cloned().map(Bson::Document).collect::<Vec<_>>() };
        let mut code = code_of_fields(&kind, &fields_object, &tables, Some(&name))?;
        let mut found = Vec::new();
        if fields.is_empty() && kind == "MONGO_DB" {
            code = with_schema_name(DEFAULT_EMPTY_MONGO_SCHEMA, &name);
            found.push(doc! { "field": Bson::Null, "message": "Sample schema is generated as data is not present." });
        }
        for field in &fields {
            if field.get("isDBTypeSupportedByAM") == Some(&Bson::Boolean(false)) {
                let db_type = field.get("originalDBType").map_or_else(|| "undefined".to_owned(), to_text);
                found.push(doc! {
                    "field": field.get("name").cloned().unwrap_or(Bson::Undefined),
                    "message": format!("Unsupported database type '{db_type}' found."),
                });
            }
        }
        Ok((
            doc! { "fields": fields_object.get("fields").cloned().unwrap_or_default(), "fieldsString": code, "schemaName": name },
            found,
        ))
    };
    match made.await {
        Ok((schema, found)) => {
            warnings.extend(found);
            Ok(Bson::Document(schema))
        }
        Err(thrown) => Err(Thrown::Errors(super::errors_of(thrown))),
    }
}

/// The name a schema of a table gets in git (`generateSchemaName`) : the one of its schema when it has one, else a
/// new one of the names of the instance, the database and the table.
pub(super) async fn generated_name(
    app: &App,
    instance: &str,
    database: &str,
    table: &str,
    user: bson::oid::ObjectId,
) -> Result<String, Thrown> {
    let filter = doc! { "instanceName": instance, "databaseName": database, "collectionName": table, "user": user };
    let filter = generic::cast_filter(Model::Schemas, &filter)?;
    let existing = generic::documents(app, Model::Schemas)
        .await
        .find_one(filter)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    if let Some(name) = existing.as_ref().and_then(|schema| schema.get("name")).filter(|name| is_truthy(name)) {
        return Ok(to_text(name));
    }
    let all = app.find(collection::SCHEMAS, doc! { "user": user }).await?;
    let taken: Vec<String> =
        all.iter().filter_map(|schema| schema.get("name").filter(|name| is_truthy(name)).map(to_text)).collect();
    Ok(schema_name(instance, database, table, &taken))
}

/// `POST /:apiPath/schemas` (`getSchemas`) : the schemas the account keeps for the tables of the body, each with
/// the tree of its properties.
pub(super) async fn schemas(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let user = account(app, api_path, "_id").await?;
    let user_id = id_of(&user)?;
    let found = async {
        let Bson::Array(items) = &request.body else { return Err(js_error("TypeError", "insDbArr is not iterable")) };
        let mut list = Vec::new();
        for item in items {
            let item = item.as_document().cloned().unwrap_or_default();
            let instance_name = item.get("instanceName").cloned().unwrap_or(Bson::Undefined);
            let database = item.get("databaseName").map_or_else(|| "undefined".to_owned(), to_text);
            let name = match &instance_name {
                Bson::String(name) if !name.is_empty() => Bson::String(name.clone()),
                _ => Bson::Undefined,
            };
            let filter = doc! {
                "instanceName": name,
                "databaseName": { "$regex": format!("^({database})$"), "$options": "i" },
                "collectionName": item.get("name").cloned().unwrap_or(Bson::Undefined),
                "user": user_id,
            };
            let filter = generic::cast_filter(Model::Schemas, &filter)?;
            let Some(schema) = app.find_one(collection::SCHEMAS, filter).await? else { continue };
            let mut schema = Document::clone(&schema);
            schema.insert("instanceName", instance_name.clone());
            let properties = schema.get("properties").cloned().unwrap_or(Bson::Undefined);
            let database_name = schema.get("databaseName").cloned().unwrap_or(Bson::Undefined);
            let table = schema.get("collectionName").cloned().unwrap_or(Bson::Undefined);
            let tree = tree_of_properties(&properties, &instance_name, &database_name, &table)?;
            schema.insert("propertyItems", tree);
            list.push(Bson::Document(schema));
        }
        Ok(Bson::Array(list))
    };
    found.await.map_err(|thrown| Thrown::Errors(super::errors_of(thrown)))
}
