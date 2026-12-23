//! The pages of the instances of an account (`Instances.ts`, `InstancesMUtils`) : the databases of a server and
//! their tables, the indexes of the tables, how many rows they hold, the fields an index can name.
//!
//! Every page names the account by its path (`/:apiPath/...`), and an instance by its name. A person of the panel was
//! let through to the account of the path before a page runs (`sites::reach::Asker::admit_page`), and the few pages
//! which name their account in the body ask the same there (`Asker::admit_account`) ; what a page is given by an id
//! is looked for among the documents of that account.

pub(crate) mod api_lists;
mod catalog;
mod databases;
pub(crate) mod designer;
#[cfg(test)]
mod drop_database_tests;
#[cfg(test)]
mod kept_answers_tests;
pub(crate) mod schema_code;
mod schema_sync;
mod summary;
mod tools;
mod trees;
pub(crate) mod ws_events;

use std::sync::Arc;

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use am_value::js::value::to_text;

use crate::app::{App, collection};
use crate::consts::{InstanceApi, InstanceApiKind};
use crate::engine::Engine;
use crate::error::Thrown;
use crate::request::{AmData, ApiRequest};

/// A page of the instances.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Name {
    /// `POST /:apiPath/get-databases` : the databases of instances, with their sizes.
    GetDatabases,
    /// `POST /:apiPath/get-collections` : the tables of databases, with what API Maker keeps of them.
    GetCollections,
    /// `POST /:apiPath/get-indexes` : the indexes of tables.
    GetIndexes,
    /// `POST /:apiPath/create-indexes`
    CreateIndexes,
    /// `POST /:apiPath/drop-indexes`
    DropIndexes,
    /// `POST /:apiPath/get-index-fields` : the paths of the schema of a table.
    GetIndexFields,
    /// `POST /:apiPath/get-table-count` : how many rows tables hold.
    GetTableCount,
    /// `GET /cache/reset` : every cache of the installation dropped.
    ResetCache,
    /// `GET /settings/backend-settings` : what the admin panel starts with.
    BackendSettings,
    /// `GET /settings/engine-version` : the version of this server and the latest one of npm.
    EngineVersion,
    /// `GET /get-external-setup-status` : whether the kept answers and the logs have their stores.
    ExternalSetupStatus,
    /// `GET /get-redis-keys-tree` : the keys of the Redis of the kept answers.
    RedisKeysTree,
    /// `POST /save-redis-keys`
    SaveRedisKeys,
    /// `PUT /update-redis-keys`
    UpdateRedisKeys,
    /// `POST /get-redis-value`
    RedisValue,
    /// `POST /redis-keys-delete`
    DeleteRedisKeys,
    /// `POST /:apiPath/get-all-auto-increment` : the counters of the auto increment fields.
    AutoIncrements,
    /// `PUT /:apiPath/update-auto-increment-key`
    UpdateAutoIncrement,
    /// `POST /:apiPath/delete-auto-increment-key`
    DeleteAutoIncrement,
    /// `GET /:apiPath/get-console-logs` : what the code of an account printed.
    ConsoleLogs,
    /// `DELETE /:apiPath/clear-console-logs`
    ClearConsoleLogs,
    /// `POST /:apiPath/get-all-connected-servers` : the servers of the cluster.
    ConnectedServers,
    /// `POST /test-instance` : whether the instance of the form of an instance connects.
    TestInstance,
    /// `GET /summary-dashboard` : the Redis of the installation and the database of the logs.
    SummaryDashboard,
    /// `POST /:apiPath/restart-all-backend-processes`
    RestartAllProcesses,
    /// `POST /:apiPath/restart-all-sandbox`
    RestartSandboxes,
    /// `POST /:apiPath/get-generated-interface-code` : the interfaces of the tables of the account.
    GeneratedInterfaceCode,
    /// `POST /execute-data-migration-script` : migration scripts run now.
    ExecuteMigrationScripts,
    /// `POST /settings/get-installed-packages-and-schemas` : the packages of the sandboxes.
    InstalledPackages,
    /// `POST /web-socket-events/:apiPath/get-ws-event-kendo-grid` : the web socket events with their names.
    WsEventGrid,
    /// `POST /functions/:apiPath/get-ws-event-kendo-tree` : the web socket events by their names.
    WsEventTree,
    /// `POST /web-socket-events/:apiPath/web-socket-user-can-connect-api-list` : the code of the events which
    /// says who may connect, as APIs to try.
    WsCanConnectList,
    /// `GET /:apiPath/get-connection-string-secret` : the paths of the default secret which hold a text.
    ConnectionStringSecrets,
    /// `POST /:apiPath/get-diagram-image` : the schemas of the diagram of the tables.
    DiagramSchemas,
    /// `POST /api/sites/instance-api-settings/:apiPath/get-instance-api-settings`
    InstanceApiSettings,
    /// `POST /api/sites/types/get-api-logs` : what the code of a request being tried printed.
    ApiLogs,
    /// `POST /:apiPath/:instanceName/databases`
    CreateDatabase,
    /// `POST /:apiPath/remove-database`
    DropDatabase,
    /// `POST /:apiPath/get-database-compact-stats` : the storage of the collections of a database of MongoDB.
    CompactStats,
    /// `POST /:apiPath/compact-database`
    CompactDatabase,
    /// `POST /:apiPath/get-instance-compact-stats` : the storage of the collections of every database of an
    /// instance of MongoDB.
    InstanceCompactStats,
    /// `POST /:apiPath/compact-instance`
    CompactInstance,
    /// `POST /:apiPath/:instanceName/:database/collections`
    CreateCollection,
    /// `PUT /:apiPath/:instanceName/:database/collections`
    RenameCollection,
    /// `DELETE /:apiPath/:instanceName/:database/collections/:collection`
    DropCollection,
    /// `GET /:apiPath/:instanceName/:database/:collection/get-schema` : the schema of a table as code.
    TableSchema,
    /// `GET /:apiPath/table-designer/:instanceName/meta` : the types and what the tables of the kind of database of
    /// an instance can have, for the designer of tables.
    DesignerMeta,
    /// `POST /:apiPath/table-designer/:instanceName/generate` : the script of a design of a table.
    DesignerGenerate,
    /// `POST /:apiPath/table-designer/:instanceName/database-script` : the script of a design of a database.
    DesignerDatabaseScript,
    /// `POST /:apiPath/table-designer/:instanceName/split` : the statements of a script, without running them.
    DesignerSplit,
    /// `POST /:apiPath/table-designer/:instanceName/run-script` : a script run on a database of an instance.
    DesignerRunScript,
    /// `POST /:apiPath/table-designer/:instanceName/describe` : a table there is, as the designer edits it.
    DesignerDescribe,
    /// `POST /:apiPath/table-designer/:instanceName/alter` : the statements which change a table into a new design.
    DesignerAlter,
    /// `POST /:apiPath/table-designer/:instanceName/drop-table` : the statement which removes a table, run or not.
    DesignerDropTable,
    /// `POST /:apiPath/table-designer/:instanceName/describe-database` : a database there is, with its options.
    DesignerDescribeDatabase,
    /// `POST /:apiPath/table-designer/:instanceName/alter-database` : a database renamed or given other options.
    DesignerAlterDatabase,
    /// `POST /:apiPath/table-designer/:instanceName/drop-database` : the statements which remove a database.
    DesignerDropDatabase,
    /// `POST /:apiPath/table-designer/:instanceName/sync-status` : whether the tables say what their schemas say.
    DesignerSyncStatus,
    /// `POST /:apiPath/table-designer/:instanceName/sync-schema` : the code of a schema changed to follow its table.
    DesignerSyncSchema,
    /// `POST /:apiPath/migration-recorder/<name>` : the migration scripts the changes of the panel are recorded into
    /// ([`crate::recorder::pages`]).
    Recorder(crate::recorder::pages::Name),
    /// `POST /:apiPath/schemas` : the schemas kept for tables.
    Schemas,
    /// `POST /:apiPath/instance-api-list` : the APIs of tables.
    InstanceApiList,
    /// `POST /:apiPath/system-api-list` : the system APIs of an account.
    SystemApiList,
    /// `POST /functions/:apiPath/custom-api-list-arr` : the custom APIs of an account, to list and try them.
    CustomApiListArr,
    /// `POST /token-generators/:apiPath/token-generators-api-list-arr` : the functions of the token generators.
    TokenGeneratorListArr,
    /// `POST /am-events/:apiPath/:amEvent/events-api-list-arr` : the listeners of an event.
    EventListArr,
    /// `POST /schedulers/:apiPath/schedulers-list-arr` : the schedulers of an account.
    SchedulerListArr,
    /// `POST /databases-migration/:apiPath/db-migration-scripts-list-arr` : the migrations of the databases.
    MigrationListArr,
    /// `POST /process-initializers/:apiPath/process-initializers-list-arr` : the process initializers.
    InitializerListArr,
    /// `POST /instance-hooks/:apiPath/instance-hooks-list-arr` : the hooks of an instance.
    InstanceHookListArr,
    /// `POST /database-hooks/:apiPath/database-hooks-list-arr` : the hooks of a database.
    DatabaseHookListArr,
    /// `POST /collection-hooks/:apiPath/collection-hooks-list-arr` : the hooks of a table.
    CollectionHookListArr,
    /// `POST /functions/:apiPath/get-custom-apis-tree` : the custom APIs by their paths.
    CustomApisTree,
    /// `POST /functions/:apiPath/get-utility-class-kendo-tree` : the utility classes by their folders.
    UtilityClassTree,
    /// `POST /functions/:apiPath/get-event-kendo-tree` : the events by their names.
    EventTree,
    /// `POST /:apiPath/get-all-schemas-tree` : the schemas by instance, database and table.
    SchemasTree,
    /// `POST /generate-payload-for-api` : an example body of an API.
    GeneratePayload,
    /// `POST /:apiPath/deploy-api-maker` : a version of API Maker installed on every server.
    DeployApiMaker,
}

impl Name {
    /// Whether the Node.js backend catches what the page throws and answers it as errors (`getErrorResponse`).
    /// Else what is thrown reaches the error handler of the server ([`uncaught`]) : such a page answers only the
    /// errors it makes itself as errors, and what it catches in part it turns into errors where it catches it.
    #[must_use]
    pub fn catches(self) -> bool {
        matches!(
            self,
            Self::GetDatabases
                | Self::GetCollections
                | Self::GetIndexes
                | Self::CreateIndexes
                | Self::DropIndexes
                | Self::GetIndexFields
                | Self::GetTableCount
                | Self::AutoIncrements
                | Self::UpdateAutoIncrement
                | Self::DeleteAutoIncrement
                | Self::ConnectionStringSecrets
                | Self::GeneratePayload
                | Self::DeployApiMaker
                | Self::DesignerMeta
                | Self::DesignerGenerate
                | Self::DesignerDatabaseScript
                | Self::DesignerSplit
                | Self::DesignerRunScript
                | Self::DesignerDescribe
                | Self::DesignerAlter
                | Self::DesignerDropTable
                | Self::DesignerDescribeDatabase
                | Self::DesignerAlterDatabase
                | Self::DesignerDropDatabase
                | Self::DesignerSyncStatus
                | Self::DesignerSyncSchema
                | Self::Recorder(_)
        )
    }
}

/// The field of an exception which says that it is written as it is ([`thrown_as_is`]).
const AS_IS: &str = "\u{0}as is";

/// What a page throws as it is, when it is no `Error` of JavaScript (a `CastError` of mongoose) : the error handler
/// of the server writes it as its JSON, without a stack ([`uncaught`]).
pub(crate) fn thrown_as_is(thrown: Thrown) -> Thrown {
    match thrown {
        Thrown::Errors(mut errors) if errors.len() == 1 => {
            let mut error = errors.remove(0);
            let message = error.get("message").map(to_text).unwrap_or_default();
            error.insert(AS_IS, true);
            let mut exception = crate::error::Exception::new(message);
            exception.fields = error;
            Thrown::Exception(Box::new(exception))
        }
        other => other,
    }
}

/// What the error handler of the server answers for an exception a page did not catch : the `Error` of
/// JavaScript as it is, its stack as one text, then what the driver set on it.
#[must_use]
pub fn uncaught(exception: crate::error::Exception) -> crate::response::Answer {
    let first_line = exception.first_line();
    let crate::error::Exception { message, stack, mut fields } = exception;
    if fields.remove(AS_IS).is_some() {
        return crate::response::uncaught(fields);
    }
    let mut error = doc! { "stack": stack.unwrap_or(first_line), "message": message };
    for (name, value) in fields {
        if !error.contains_key(&name) {
            error.insert(name, value);
        }
    }
    crate::response::uncaught(error)
}

/// Does what a page asks : the data of the answer, or its errors.
///
/// # Errors
///
/// What went wrong, as the errors of the answer.
#[am_boxed::boxed]
pub async fn handle(
    app: &Arc<App>,
    request: &ApiRequest,
    name: Name,
    person: Option<&Document>,
    asker: &crate::sites::reach::Asker,
    warnings: &mut Vec<Document>,
) -> Result<Bson, Thrown> {
    let api_path = request.param("apiPath").unwrap_or_default().to_owned();
    match name {
        Name::GetDatabases => catalog::databases(app, request, &api_path).await,
        Name::GetCollections => catalog::collections(app, request, &api_path).await,
        Name::GetIndexes => catalog::indexes(app, request, &api_path).await,
        Name::CreateIndexes => catalog::create_indexes(app, request, &api_path).await,
        Name::DropIndexes => catalog::drop_indexes(app, request, &api_path).await,
        Name::GetIndexFields => catalog::index_fields(app, request, &api_path).await,
        Name::GetTableCount => catalog::table_counts(app, request, &api_path).await,
        Name::ResetCache => tools::reset_cache(app).await,
        Name::BackendSettings => Ok(tools::backend_settings(app)),
        Name::EngineVersion => Ok(crate::self_update::engine_version().await),
        Name::ExternalSetupStatus => Ok(tools::external_setup_status(app).await),
        Name::RedisKeysTree => tools::redis_keys_tree(app).await,
        Name::SaveRedisKeys | Name::UpdateRedisKeys => tools::set_redis_key(app, request).await,
        Name::RedisValue => Ok(tools::redis_value(app, request).await),
        Name::DeleteRedisKeys => tools::delete_redis_keys(app, request).await,
        Name::AutoIncrements => tools::auto_increments(app, &api_path).await,
        Name::UpdateAutoIncrement => tools::update_auto_increment(app, request, &api_path).await,
        Name::DeleteAutoIncrement => tools::delete_auto_increment(app, request, &api_path).await,
        Name::ConsoleLogs => tools::console_logs(app, &api_path).await,
        Name::ClearConsoleLogs => tools::clear_console_logs(app, &api_path).await,
        Name::ConnectedServers => Ok(tools::connected_servers(app).await),
        Name::TestInstance => tools::test_instance(app, request, asker).await,
        Name::SummaryDashboard => summary::dashboard(app).await,
        Name::RestartAllProcesses => Ok(tools::restart_all_processes(app)),
        Name::RestartSandboxes => tools::restart_sandboxes(app, &api_path).await,
        Name::GeneratedInterfaceCode => tools::generated_interface_code(app, request, &api_path).await,
        Name::ExecuteMigrationScripts => tools::execute_migration_scripts(app, request, asker).await,
        Name::InstalledPackages => tools::installed_packages(app, request, asker).await,
        Name::WsEventGrid => ws_events::grid(app, request, &api_path).await,
        Name::WsEventTree => ws_events::tree(app, &api_path).await,
        Name::WsCanConnectList => ws_events::can_connect_list(app, &api_path).await,
        Name::ConnectionStringSecrets => tools::connection_string_secrets(app, &api_path).await,
        Name::DiagramSchemas => tools::diagram_schemas(app, request, &api_path).await,
        Name::InstanceApiSettings => tools::instance_api_settings(app, request, &api_path).await,
        Name::ApiLogs => Ok(tools::api_logs(app, request).await),
        Name::CreateDatabase => databases::create_database(app, request, &api_path).await,
        Name::DropDatabase => databases::drop_database(app, request, &api_path).await,
        Name::CompactStats => databases::compact_stats(app, request, &api_path).await,
        Name::CompactDatabase => databases::compact(app, request, &api_path).await,
        Name::InstanceCompactStats => databases::instance_compact_stats(app, request, &api_path).await,
        Name::CompactInstance => databases::compact_instance(app, request, &api_path).await,
        Name::CreateCollection => databases::create_collection(app, request, &api_path).await,
        Name::RenameCollection => databases::rename_collection(app, request, &api_path).await,
        Name::DropCollection => databases::drop_collection(app, request, &api_path).await,
        Name::TableSchema => databases::table_schema(app, request, &api_path, warnings).await,
        Name::DesignerMeta => designer::meta(app, request, &api_path).await,
        Name::DesignerGenerate => designer::generate(app, request, &api_path).await,
        Name::DesignerDatabaseScript => designer::database_script(app, request, &api_path).await,
        Name::DesignerSplit => designer::split(app, request, &api_path).await,
        Name::DesignerRunScript => designer::run_script(app, request, &api_path, person).await,
        Name::DesignerDescribe => designer::describe(app, request, &api_path).await,
        Name::DesignerAlter => designer::alter(app, request, &api_path).await,
        Name::DesignerDropTable => designer::drop_table(app, request, &api_path, person).await,
        Name::DesignerDescribeDatabase => designer::describe_database(app, request, &api_path).await,
        Name::DesignerAlterDatabase => designer::alter_database(app, request, &api_path, person).await,
        Name::DesignerDropDatabase => designer::drop_database(app, request, &api_path, person).await,
        Name::DesignerSyncStatus => designer::sync_status(app, request, &api_path).await,
        Name::DesignerSyncSchema => designer::sync_schema(app, request, &api_path).await,
        Name::Recorder(page) => recorder_page(app, request, &api_path, page, person).await,
        Name::Schemas => databases::schemas(app, request, &api_path).await,
        Name::InstanceApiList => api_lists::instance_apis(app, request, &api_path).await,
        Name::SystemApiList => api_lists::system_api_list(app, request, &api_path).await,
        Name::CustomApiListArr => api_lists::custom_api_list(app, request, &api_path).await,
        Name::TokenGeneratorListArr => api_lists::token_generator_list(app, &api_path).await,
        Name::EventListArr => api_lists::event_list(app, request, &api_path).await,
        Name::SchedulerListArr => api_lists::scheduler_list(app, &api_path).await,
        Name::MigrationListArr => api_lists::script_list(app, &api_path, api_lists::Script::Migrations).await,
        Name::InitializerListArr => api_lists::script_list(app, &api_path, api_lists::Script::Initializers).await,
        Name::InstanceHookListArr => {
            api_lists::hook_list(app, request, &api_path, api_lists::HookLevel::Instance).await
        }
        Name::DatabaseHookListArr => {
            api_lists::hook_list(app, request, &api_path, api_lists::HookLevel::Database).await
        }
        Name::CollectionHookListArr => {
            api_lists::hook_list(app, request, &api_path, api_lists::HookLevel::Collection).await
        }
        Name::CustomApisTree => trees::custom_apis(app, &api_path).await,
        Name::UtilityClassTree => trees::utility_classes(app, &api_path).await,
        Name::EventTree => trees::events(app, &api_path).await,
        Name::SchemasTree => trees::schemas(app, &api_path).await,
        Name::GeneratePayload => super::payload::generate(app, request, asker).await,
        Name::DeployApiMaker => crate::self_update::handle(app, request, &api_path).await,
    }
}

/// What was thrown as the errors of an answer of these pages (`getErrorsArray`) : errors as they are, an
/// exception as the JSON of the `Error` of JavaScript, its stack in lines, then what the driver set on it.
#[must_use]
pub fn errors_of(thrown: Thrown) -> Vec<Document> {
    match thrown {
        Thrown::Errors(errors) => errors,
        Thrown::Exception(exception) => {
            let first_line = exception.first_line();
            let crate::error::Exception { message, stack, fields } = *exception;
            let stack = stack.unwrap_or(first_line);
            let mut error =
                doc! { "stack": stack.split('\n').map(Bson::from).collect::<Vec<Bson>>(), "message": message };
            for (name, value) in fields {
                if !error.contains_key(&name) {
                    error.insert(name, value);
                }
            }
            vec![error]
        }
        Thrown::NotDone(what) => {
            vec![doc! { "message": format!("This request needs what this server does not do yet : {what}.") }]
        }
    }
}

/// What JavaScript throws : an `Error` of a kind (`TypeError`). A page which catches it answers it as its errors
/// ([`errors_of`]), else the error handler of the server answers it ([`uncaught`]).
pub(crate) fn js_error(name: &str, message: impl Into<String>) -> Thrown {
    let message = message.into();
    Thrown::Exception(Box::new(crate::error::Exception {
        stack: Some(format!("{name}: {message}")),
        message,
        fields: Document::new(),
    }))
}

/// The account of a path (`{ apiPath, active: true }`). The Node.js backend reads a property of what it found
/// right away : an account which is not there is that error.
async fn account(app: &App, api_path: &str, property: &str) -> Result<Arc<Document>, Thrown> {
    app.account_of_path(api_path)
        .await?
        .ok_or_else(|| js_error("TypeError", format!("Cannot read properties of null (reading '{property}')")))
}

/// The id of an account.
fn id_of(user: &Document) -> Result<ObjectId, Thrown> {
    user.get_object_id("_id").map_err(|_| js_error("TypeError", "Cannot read properties of null (reading '_id')"))
}

/// A page of the migration recorder, for the account of the path.
async fn recorder_page(
    app: &Arc<App>,
    request: &ApiRequest,
    api_path: &str,
    page: crate::recorder::pages::Name,
    person: Option<&Document>,
) -> Result<Bson, Thrown> {
    let Some(user) = app.account_of_path(api_path).await? else {
        let message = format!("Invalid user path '{api_path}' provided.");
        return Err(Thrown::Errors(vec![doc! { "message": message, "code": 404 }]));
    };
    crate::recorder::pages::handle(app, page, &user, person, &body_of(request)).await
}

/// The instance of an account with this name, active (`getInstanceByNameAndUser`).
pub(crate) async fn active_instance(app: &App, name: &Bson, user: ObjectId) -> Result<Option<Arc<Document>>, Thrown> {
    let filter = crate::sites::generic::cast_filter(
        crate::sites::models::Model::Instances,
        &doc! { "name": name.clone(), "user": user, "active": true },
    )?;
    app.find_one(collection::INSTANCES, filter).await
}

/// The instance of an account with this name, active or not (`MR.findByNameCacheOriginal`).
pub(crate) async fn named_instance(app: &App, name: &Bson, user: ObjectId) -> Result<Option<Arc<Document>>, Thrown> {
    let filter = crate::sites::generic::cast_filter(
        crate::sites::models::Model::Instances,
        &doc! { "name": name.clone(), "user": user },
    )?;
    app.find_one(collection::INSTANCES, filter).await
}

/// What a request of the account knows about a table of an instance : what connects to its database.
#[am_boxed::boxed]
pub(crate) async fn reach(
    app: &App,
    user: &Arc<Document>,
    instance: Arc<Document>,
    database: &str,
    table: &str,
) -> Result<(AmData, Arc<dyn Engine>), Thrown> {
    let Some(engine) = app.engines.of_instance(&instance).cloned() else {
        let kind = instance.get("type").map_or_else(|| "undefined".to_owned(), to_text);
        return Err(Thrown::exception(format!("This database type is not supported : {kind}")));
    };
    let common = crate::instance::context::of_account(app, Arc::clone(user)).await?;
    let named = crate::system::tables::Named {
        instance: instance.get_str("name").unwrap_or_default().to_owned(),
        database: database.to_owned(),
        table: table.to_owned(),
    };
    let kind = InstanceApi { kind: InstanceApiKind::GetAll, schema: false };
    let am = crate::system::tables::request_of_table(&common, named, instance, Arc::clone(&engine), kind, None);
    Ok((am, engine))
}

/// The body of a request as a list of objects : what is no object in it is an empty one.
fn items_of(request: &ApiRequest) -> Vec<Document> {
    match &request.body {
        Bson::Array(items) => items.iter().map(|item| item.as_document().cloned().unwrap_or_default()).collect(),
        _ => Vec::new(),
    }
}

/// The body of a request as an object.
fn body_of(request: &ApiRequest) -> Document {
    request.body.as_document().cloned().unwrap_or_default()
}
