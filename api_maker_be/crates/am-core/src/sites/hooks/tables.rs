//! The hooks and the settings of APIs : of an instance, a database, a table, one API of a table
//! (`InstanceHooks`, `DatabaseHooks`, `CollectionHooks`, `InstanceApiHooks`, `InstanceApiSettings`), and of system
//! APIs (`SystemApiHooks`, `SystemApiSettings`).
//!
//! Before a save the code is compiled (and for settings run : what it exports is the settings), the name of the
//! table gets its schema where the database has schemas, the document is checked, and what it names has to be
//! there. After a save or a removal the answers kept for the APIs it is about are dropped
//! ([`crate::sites::definitions`]).

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use super::common;
use crate::app::{App, collection};
use crate::consts::text::COLLECTION_SETTINGS;
use crate::error::Thrown;
use crate::instance::row_owner::{self, ROW_ACCESS, ROW_OWNER};
use crate::instance::server_writes::{self, SERVER_WRITES};
use crate::response::Envelope;
use crate::sites::generic::{Call, Hooked};
use crate::sites::models::Model;

/// The name the settings of a whole database are kept under, in place of a table and of an API.
pub(crate) const DATABASE_SETTINGS: &str = "__DATABASE_SETTINGS__";

/// The ids of the APIs API Maker knows (`EAPIId`), which a system API names.
const API_IDS: [&str; 58] = [
    "__COLLECTION_SETTINGS__",
    "__DATABASE_SETTINGS__",
    "SCHEMA_GET_ALL",
    "SCHEMA_GET_ALL_STREAM",
    "SCHEMA_GET_BY_ID",
    "SCHEMA_POST_BULK_INSERT",
    "SCHEMA_MASTER_SAVE",
    "SCHEMA_ARRAY_OPERATIONS",
    "SCHEMA_UPDATE_MANY",
    "SCHEMA_PUT_UPDATE_BY_ID",
    "SCHEMA_PUT_REPLACE_BY_ID",
    "SCHEMA_DEL_DELETE_BY_ID",
    "SCHEMA_POST_QUERY",
    "SCHEMA_POST_QUERY_STREAM",
    "SCHEMA_POST_QUERY_DELETE",
    "SCHEMA_POST_AGGREGATE",
    "SCHEMA_POST_COUNT",
    "SCHEMA_GET_DISTINCT",
    "SCHEMA_POST_DISTINCT_QUERY",
    "GEN_GET_ALL",
    "GEN_GET_ALL_STREAM",
    "GEN_GET_BY_ID",
    "GEN_POST_BULK_INSERT",
    "GEN_MASTER_SAVE",
    "GEN_ARRAY_OPERATIONS",
    "GEN_UPDATE_MANY",
    "GEN_PUT_UPDATE_BY_ID",
    "GEN_PUT_REPLACE_BY_ID",
    "GEN_DEL_DELETE_BY_ID",
    "GEN_POST_QUERY",
    "GEN_POST_QUERY_STREAM",
    "GEN_POST_QUERY_DELETE",
    "GEN_POST_AGGREGATE",
    "GEN_POST_COUNT",
    "GEN_GET_DISTINCT",
    "GEN_POST_DISTINCT_QUERY",
    "EXECUTE_PLAIN_QUERY",
    "ENCRYPT_DATA",
    "DECRYPT_DATA",
    "HASH_DATA",
    "GET_TOKEN",
    "CALL_EXTERNAL_API",
    "GET_SECRET",
    "GET_REDIS_KEY",
    "SET_REDIS_KEY",
    "REMOVE_REDIS_KEY",
    "RESET_REDIS_CACHE_DB",
    "RESET_REDIS_CACHE_CUSTOM_APIS",
    "RESET_REDIS_CACHE_SYSTEM_APIS",
    "GET_TABLE_META",
    "CREATE_INDEXES",
    "DROP_INDEXES",
    "GET_INDEXES",
    "EMIT_EVENT",
    "EMIT_EVENT_WS",
    "IS_VALID_DATA_FOR_TABLE",
    "IS_VALID_DATA_FOR_CUSTOM_API",
    "IS_VALID_CONNECTION_STRING",
];

/// Whether a text is the id of an API API Maker knows (`EAPIId[id]`).
pub(crate) fn is_api_id(id: &str) -> bool {
    API_IDS.contains(&id)
}

/// The system API a body names has to be one API Maker knows (`throwErrorForSystemApiId`).
pub(crate) fn system_api_must_exist(id: Option<&Bson>) -> Result<(), Thrown> {
    let Some(id) = id.filter(|id| !matches!(id, Bson::Undefined)) else { return Ok(()) };
    let id = to_text(id);
    if is_api_id(&id) {
        return Ok(());
    }
    Err(common::js_error("Error", format!("Unable to find system api with id [{id}].")))
}

/// Settings which are kept only when the code gives them : what settings which never had one are stays as it was. Of a
/// table : whose its rows are ([`crate::instance::row_owner`]), which columns persons may write themselves and which ones its
/// server writes ([`crate::instance::server_writes`]). Of a database : what it is for.
const WHEN_GIVEN: [&str; 5] = [ROW_ACCESS, ROW_OWNER, PERSONS_MAY_WRITE, SERVER_WRITES, DATABASE_PURPOSE];
/// The columns of a table persons may write though they look like ones only the system decides : for the security report.
pub(crate) const PERSONS_MAY_WRITE: &str = "personsMayWrite";
/// What a database is for, and what it can be : for the security report.
pub(crate) const DATABASE_PURPOSE: &str = "databasePurpose";
const PURPOSES: [&str; 3] = ["production", "test", "unused"];

/// The kind of code which describes the settings of each model (`EAPICategory.*_JSON`), its field, and what of its
/// exports the settings take.
fn settings_code(model: Model) -> Option<(&'static str, &'static str, &'static [&'static str], bool)> {
    const COMMON: &[&str] = &["enableCaching", "acceptOnlyEncryptedData", "apiAccessType", "authProviders"];
    const OF_TABLES: &[&str] = &[
        "enableCaching",
        "acceptOnlyEncryptedData",
        "apiAccessType",
        "authProviders",
        ROW_ACCESS,
        ROW_OWNER,
        PERSONS_MAY_WRITE,
        SERVER_WRITES,
        DATABASE_PURPOSE,
    ];
    match model {
        Model::InstanceApiSettings => Some(("INSTANCE_API_SETTINGS_JSON", "instanceApiSettingCode", OF_TABLES, true)),
        Model::SystemApiSettings => Some(("SYSTEM_API_SETTINGS_JSON", "sysApiSettingCode", COMMON, false)),
        _ => None,
    }
}

/// The settings the code of a model gives. `None` for a model whose settings are no code.
pub(super) fn given_by_code(model: Model) -> Option<&'static [&'static str]> {
    settings_code(model).map(|(.., keys, _)| keys)
}

/// Compiles and runs the code of settings, and takes what it exports as the settings
/// (`fillOutputDataInRequestBody`). The code is TypeScript, and the server runs it itself, as all settings.
async fn settings_of_code(
    app: &Arc<App>,
    model: Model,
    account: &common::Account,
    body: &mut Document,
) -> Result<(), Thrown> {
    let Some((kind, field, keys, takes_name)) = settings_code(model) else { return Ok(()) };
    common::compile_settings(body, field).await?;
    let made = am_tools_client::Compiled {
        code: body.get_str(format!("{field}JS")).unwrap_or_default().to_owned(),
        map: body.get_str(format!("{field}Map")).unwrap_or_default().to_owned(),
    };
    // The settings run for their account : its utility classes, its console.
    let user = account.or_thrown()?;
    let output = super::code::exported(app, kind, user, &made).await?;
    let output = match output {
        Bson::Null => return Err(common::read_of_nothing("null", keys[0])),
        Bson::Undefined => return Err(common::read_of_nothing("undefined", keys[0])),
        Bson::Document(output) => output,
        // A number, a text, a list : none of the settings are read from it.
        _ => Document::new(),
    };
    let output = &output;
    for key in keys {
        if WHEN_GIVEN.contains(key) {
            match output.get(*key) {
                Some(value) if !matches!(value, Bson::Null | Bson::Undefined) => body.insert(*key, value.clone()),
                _ => body.remove(*key),
            };
            continue;
        }
        body.insert(
            *key,
            output.get(*key).filter(|value| !matches!(value, Bson::Undefined)).cloned().unwrap_or(Bson::Null),
        );
    }
    // The name is the folder of the settings in git : one which the code does not give stays as it is.
    if takes_name && let Some(name) = output.get("name").filter(|name| is_truthy(name)) {
        body.insert("name", name.clone());
    }
    if !body.get("authProviders").is_some_and(is_truthy) {
        body.insert("authProviders", Bson::Null);
    }
    Ok(())
}

/// What is wrong with the settings of a table which say whose its rows are, which columns persons may write, or what a
/// database is for : each at its own level, and in words API Maker knows. A table whose settings can not be read answers
/// nobody, so a save which would do that is refused.
fn refused_settings(body: &Document) -> Option<String> {
    let given = |name: &str| body.get(name).filter(|value| !matches!(value, Bson::Null | Bson::Undefined));
    let level = body.get_str("apiId").ok();
    let of_a_table = level.is_none_or(|level| level == COLLECTION_SETTINGS);
    let of_a_database = level.is_none_or(|level| level == DATABASE_SETTINGS);
    for name in [ROW_ACCESS, ROW_OWNER, PERSONS_MAY_WRITE, SERVER_WRITES] {
        if given(name).is_some() && !of_a_table {
            return Some(format!("{name} is a setting of a table : write it into the settings of the collection."));
        }
    }
    if let Some(purpose) = given(DATABASE_PURPOSE) {
        if !of_a_database {
            return Some(format!(
                "{DATABASE_PURPOSE} is a setting of a database : write it into the settings of the database."
            ));
        }
        if !purpose.as_str().is_some_and(|purpose| PURPOSES.contains(&purpose)) {
            return Some(format!("{DATABASE_PURPOSE} is one of '{}'.", PURPOSES.join("', '")));
        }
    }
    if let Some(columns) = given(PERSONS_MAY_WRITE)
        && !columns
            .as_array()
            .is_some_and(|names| names.iter().all(|name| name.as_str().is_some_and(|name| !name.is_empty())))
    {
        return Some(format!("{PERSONS_MAY_WRITE} is a list of the names of columns."));
    }
    match server_writes::declared(body) {
        Some(Err(problem)) => return Some(problem),
        Some(Ok(writes)) => {
            // One of the two is wrong : the server throws away what they may write.
            let may = given(PERSONS_MAY_WRITE).and_then(Bson::as_array).map(Vec::as_slice).unwrap_or_default();
            if let Some(column) = writes.names().find(|column| may.iter().any(|name| name.as_str() == Some(column))) {
                return Some(format!("{column} is in {PERSONS_MAY_WRITE} and in {SERVER_WRITES} : who writes it ?"));
            }
        }
        None => {}
    }
    match row_owner::declared(body) {
        Some(Err(problem)) => Some(problem),
        None if given(ROW_OWNER).is_some() => Some(format!("{ROW_OWNER} is for {ROW_ACCESS} 'owner'.")),
        _ => None,
    }
}

/// The name of the table as it is kept (`setCollectionName`) : with its schema where the database has schemas.
/// The instance has to be one of the account.
async fn set_collection_name(app: &App, account: &common::Account, body: &mut Document) -> Result<(), Thrown> {
    let is_database_settings = |key: &str| body.get_str(key).is_ok_and(|value| value == DATABASE_SETTINGS);
    if is_database_settings("collectionName") && is_database_settings("apiId") {
        return Ok(());
    }
    let Some(Bson::String(named)) = body.get("instanceName").cloned() else { return Ok(()) };
    if named.is_empty() {
        return Ok(());
    }
    let user_id = account.or_thrown()?.get("_id").cloned().unwrap_or(Bson::Null);
    let filter =
        crate::sites::generic::cast_filter(Model::Instances, &doc! { "name": named.as_str(), "user": user_id })?;
    let Some(instance) = app.find_one(collection::INSTANCES, filter).await? else {
        return Err(Thrown::Errors(vec![
            doc! { "code": crate::consts::status::BAD_REQUEST, "message": format!("Unable to find instance with name [{named}].") },
        ]));
    };
    // Known without the driver of the database : saving a hook connects to nothing.
    if let Some(default_schema) = app.engines.kind_of(&instance).and_then(|kind| kind.default_schema) {
        let table = body.get("collectionName").map(to_text).unwrap_or_else(|| "undefined".to_owned());
        let (schema, table) = crate::engine::schema_and_table(&table, default_schema)?;
        body.insert("collectionName", format!("{schema}.{table}"));
    }
    Ok(())
}

/// The steps before a route.
pub(crate) async fn pre(app: &Arc<App>, call: &mut Call) -> Hooked {
    common::guid_to_id(app, call).await?;
    if !call.operation.saves() {
        return Ok(None);
    }
    let model = call.model;
    // `modelDataChange`, on the body (a list of documents is the body of the Node.js backend too : its steps read
    // the first one's fields as missing).
    let mut body = call.body.clone();
    if let Bson::Document(document) = &mut body {
        match model {
            Model::InstanceHooks | Model::DatabaseHooks | Model::SystemApiHooks => {
                common::compile_hooks(document).await?;
            }
            Model::CollectionHooks | Model::InstanceApiHooks => {
                common::compile_hooks(document).await?;
                let account = common::account_of_save(app, call).await?;
                set_collection_name(app, &account, document).await?;
            }
            Model::InstanceApiSettings => {
                let account = common::account_of_save(app, call).await?;
                settings_of_code(app, model, &account, document).await?;
                set_collection_name(app, &account, document).await?;
                // (A pull of git takes what the repository holds as it is : a table whose owner can not be read answers
                // nobody, one whose settings are gone would answer everybody.)
                if !common::of_a_pull(call)
                    && let Some(refused) = refused_settings(document)
                {
                    return Err(common::bad_request(refused));
                }
                let id = call.id.clone().map(Bson::String);
                common::clear_removed(app, model, call.operation, id.as_ref(), document, &WHEN_GIVEN).await?;
            }
            Model::SystemApiSettings => {
                let account = common::account_of_save(app, call).await?;
                settings_of_code(app, model, &account, document).await?;
            }
            _ => {}
        }
    } else {
        common::compile_hooks_of_body(&mut body).await?;
    }
    call.body = body;
    if let Some(validation) = call.spec().validation {
        common::validate(app, call, validation).await?;
    }
    let body = call.body_document().cloned().unwrap_or_default();
    match model {
        Model::InstanceHooks
        | Model::DatabaseHooks
        | Model::CollectionHooks
        | Model::InstanceApiHooks
        | Model::InstanceApiSettings => {
            common::instance_must_exist(app, &body).await?;
        }
        Model::SystemApiHooks | Model::SystemApiSettings => system_api_must_exist(body.get("apiId"))?,
        _ => {}
    }
    Ok(None)
}

/// The steps after a route.
pub(crate) async fn post(app: &Arc<App>, call: &mut Call, answer: &mut Envelope) -> Hooked {
    super::local_client::data_modified(app, call, answer).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_apis_are_known_by_their_ids() {
        assert!(system_api_must_exist(Some(&Bson::String("GET_TOKEN".to_owned()))).is_ok());
        assert!(system_api_must_exist(None).is_ok());
        assert!(system_api_must_exist(Some(&Bson::String("NOPE".to_owned()))).is_err());
        let _ = Document::new();
    }

    /// A setting the server does not take from the code of the settings is one nobody can switch on.
    #[test]
    fn every_setting_of_a_table_is_taken_from_its_code() {
        let given = given_by_code(Model::InstanceApiSettings).expect("settings which are code");
        for name in WHEN_GIVEN {
            assert!(given.contains(&name), "{name}");
        }
    }

    /// What the server writes stands in the settings of a table, as an object of columns with values, and persons may not
    /// write the same column.
    #[test]
    fn what_the_server_writes_is_said_in_words_it_understands() {
        let refused = |settings: Document| {
            let mut body = doc! { "apiId": COLLECTION_SETTINGS };
            body.extend(settings);
            refused_settings(&body)
        };
        assert_eq!(refused(doc! { "serverWrites": { "status": "OPEN", "active": true, "created_at": "NOW" } }), None);
        assert_eq!(refused(doc! { "serverWrites": Bson::Null }), None);
        for wrong in [Bson::from("status"), Bson::from(vec!["status"]), Bson::from(true)] {
            let said = refused(doc! { "serverWrites": wrong.clone() });
            assert!(said.as_deref().is_some_and(|said| said.contains("serverWrites")), "{wrong} : {said:?}");
        }
        assert_eq!(
            refused(doc! { "serverWrites": { "status": "OPEN" }, "personsMayWrite": ["status"] }).as_deref(),
            Some("status is in personsMayWrite and in serverWrites : who writes it ?")
        );
        let of_an_api = doc! { "apiId": "SCHEMA_GET_ALL", "serverWrites": { "status": "OPEN" } };
        assert_eq!(
            refused_settings(&of_an_api).as_deref(),
            Some("serverWrites is a setting of a table : write it into the settings of the collection.")
        );
    }

    /// A hook of a table is kept with the name of the table in its schema, where its database puts tables in schemas
    /// (`AM_TEST_MONGODB`) : that schema is known of the kind of the database, so saving a hook loads no driver.
    #[tokio::test]
    async fn a_hook_names_its_table_in_its_schema_without_the_driver_of_its_database() {
        let Some((app, _root)) = crate::testing::app_on_store_with("hooks_without_drivers", &[]).await else {
            return;
        };
        let user = bson::oid::ObjectId::new();
        let instances = app.meta.database().collection::<Document>(collection::INSTANCES);
        for (name, kind) in [("books", "POSTGRE_SQL_DB"), ("stock", "MYSQL_DB")] {
            let made = doc! { "name": name, "type": kind, "user": user, "active": true };
            instances.insert_one(made).await.expect("the instance");
        }
        let account = common::Account::Found(Arc::new(doc! { "_id": user, "apiPath": "shop" }));
        for (instance, given, kept) in [
            ("books", "orders", "public.orders"),
            ("books", "archive.orders", "archive.orders"),
            ("stock", "orders", "orders"),
        ] {
            let mut body = doc! { "instanceName": instance, "collectionName": given };
            set_collection_name(&app, &account, &mut body).await.expect("the name of the table");
            assert_eq!(body.get_str("collectionName").ok(), Some(kept), "{instance} {given}");
        }
        assert!(app.engines.loaded().is_empty(), "loaded : {:?}", app.engines.loaded());
        crate::testing::drop_database(&app).await;
    }
}
