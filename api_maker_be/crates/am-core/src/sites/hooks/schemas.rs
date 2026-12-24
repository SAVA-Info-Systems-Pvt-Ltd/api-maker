//! The schemas of the tables (`Schemas`, `SchemasMUtils`) : the code of a schema is settings, which the server runs
//! itself ([`super::code`]), and what it exports is the schema; what it says of other tables is looked for; a schema
//! which is removed takes the settings, hooks and names of the APIs of its schema along.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{get_path, is_truthy, strict_equals, to_text, type_of};

use super::common;
use crate::app::{App, collection};
use crate::error::Thrown;
use crate::response::Envelope;
use crate::sites::generic::{self, Call, Hooked, Operation, Origin};
use crate::sites::models::Model;

/// The APIs of a table which need its schema (`AllSchemaApiIds`).
const SCHEMA_API_IDS: [&str; 17] = [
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
];

/// The names of those APIs (`AllSchemaApiNameMap`, `EAPIIdToName`).
const SCHEMA_API_NAMES: [&str; 17] = [
    "Get all - schema",
    "Get all by stream - schema",
    "Get by id - schema",
    "Save single-multiple - schema",
    "Master save-update single-multiple - schema",
    "Array operations - schema",
    "Update many - schema",
    "Update by id - schema",
    "Replace by id - schema",
    "Remove by id - schema",
    "Query for get data - schema",
    "Query for get data by stream - schema",
    "Query for delete data - schema",
    "Aggregate - schema",
    "Count - schema",
    "Distinct - schema",
    "Distinct query - schema",
];

/// What a property of a schema may say (`ValidateDBSchema.validProps`).
const VALID_PROPERTIES: [&str; 17] = [
    "__type",
    "conversions",
    "validations",
    "uim",
    "instance",
    "database",
    "collection",
    "table",
    "column",
    "isPrimaryKey",
    "isAutoIncrementByDB",
    "isVirtualField",
    "s_columnVirtualLinker",
    "t_columnVirtualLinker",
    "isAutoIncrementByAM",
    "isAutoGenerateByAM",
    "isConcurrencyControlField",
];

/// What `validations` of a property may say (`schema_validations_value` of the validator).
const VALID_VALIDATIONS: [&str; 9] =
    ["required", "min", "max", "minLength", "maxLength", "email", "enum", "validatorFun", "unique"];

/// What `conversions` of a property may say (`schema_conversions` of the validator).
const VALID_CONVERSIONS: [&str; 10] = [
    "trim",
    "trimStart",
    "trimEnd",
    "toLowerCase",
    "toUpperCase",
    "conversionFun",
    "defaults",
    "encryption",
    "decryption",
    "hashing",
];

/// A key of `validations` or `conversions` which is none of them, named. The validator refuses it too, but with
/// a message per pattern a property can have, none of which names the key : an invented key, which an AI
/// assistant writes as easily as a person, is told by its name here.
fn unknown_rule(key: &str, property: &Bson) -> Option<String> {
    let groups: [(&str, &[&str], &str); 2] =
        [("validations", &VALID_VALIDATIONS, "validation"), ("conversions", &VALID_CONVERSIONS, "conversion")];
    for (group, valid, what) in groups {
        let Some(Bson::Document(rules)) = get_path(property, group) else { continue };
        if let Some(name) = rules.keys().find(|name| !valid.contains(&name.as_str())) {
            return Some(format!(
                "Please provide valid {what}. '{name}' is not valid {what} of '{key}', valid ones are [{}].",
                valid.join(", ")
            ));
        }
    }
    None
}

/// The steps before a route.
pub(crate) async fn pre(app: &Arc<App>, call: &mut Call) -> Hooked {
    common::guid_to_id(app, call).await?;
    if !call.operation.saves() {
        return Ok(None);
    }
    model_data_change(app, call).await?;
    // `SchemasMUtils.validation` : what the properties say of other tables is looked for, the warnings are answered
    // with the saved schema.
    let mut warnings = Vec::new();
    match &call.body {
        Bson::Array(items) => {
            for item in items.clone() {
                let item = item.as_document().cloned().unwrap_or_default();
                validate_properties(app, &item, &mut warnings).await?;
            }
        }
        body => {
            let body = body.as_document().cloned().unwrap_or_default();
            validate_properties(app, &body, &mut warnings).await?;
        }
    }
    call.warnings = warnings;
    if let Some(validation) = call.spec().validation {
        common::validate(app, call, validation).await?;
    }
    // `schemaSavePreHook` : the instance has to be one of the account.
    let body = call.body.as_document();
    common::instance_named(app, body.and_then(|body| body.get("instanceName")), body.and_then(|body| body.get("user")))
        .await?;
    Ok(None)
}

/// `SchemasMUtils.modelDataChange` : the code of the schema is run, what it exports is the schema (`properties`),
/// its validations and its name in git; what is worked out of it is `calculated`.
async fn model_data_change(app: &Arc<App>, call: &mut Call) -> Result<(), Thrown> {
    let account = common::account_of_save(app, call).await?;
    // The code runs for its account, which is needed first (`SandboxUtils.runCode`).
    let user = Document::clone(account.or_thrown()?);
    let from_git = call.origin == Origin::GitPull;
    let from_test_case = call
        .query
        .get("__runningFromTestCase")
        .is_some_and(|value| matches!(value, Bson::String(text) if text == "true"));
    let Some(body) = call.body.as_document_mut() else {
        // A list : the Node.js backend reads the properties of the list itself.
        return Err(common::js_error("TypeError", "Cannot convert undefined or null to object"));
    };
    // The code of a schema is TypeScript, and the server runs it itself, as all settings.
    if body.get("propertiesCode").is_some_and(is_truthy) {
        common::compile_settings(body, "propertiesCode").await?;
    }
    let made = am_tools_client::Compiled {
        code: body.get_str("propertiesCodeJS").unwrap_or_default().to_owned(),
        map: body.get_str("propertiesCodeMap").unwrap_or_default().to_owned(),
    };
    let output = super::code::exported(app, "SCHEMA_JSON", &user, &made).await?;
    if let Some(name) = get_path(&output, "name").filter(|name| is_truthy(name)) {
        body.insert("name", name.clone());
    }
    match get_path(&output, "schema").filter(|schema| is_truthy(schema)) {
        Some(schema) if is_truthy(&output) => {
            body.insert("properties", schema.clone());
            let validations = get_path(&output, "validations").cloned().unwrap_or(Bson::Undefined);
            let sent = body.get("validations").cloned().unwrap_or(Bson::Undefined);
            // A test case may send the validations of its own.
            let kept = if from_test_case
                && am_value::js::value::is_empty(&validations)
                && !am_value::js::value::is_empty(&sent)
            {
                sent
            } else {
                validations
            };
            set_or_remove(body, "validations", kept);
            if !from_git {
                table_change_times(app, body).await?;
            }
        }
        _ => set_or_remove(body, "properties", output),
    }
    let properties = match body.get("properties") {
        Some(Bson::Document(properties)) => properties.clone(),
        Some(Bson::Array(_)) => Document::new(),
        None | Some(Bson::Null | Bson::Undefined) => {
            return Err(common::js_error("TypeError", "Cannot convert undefined or null to object"));
        }
        Some(_) => Document::new(),
    };
    let mut calculated = Document::new();
    calculated.insert("primaryKey", primary_key_of(&properties)?.map_or(Bson::Null, Bson::String));
    calculated.insert(
        "concurrencyControlField",
        concurrency_control_field(&properties)?.map_or(Bson::Undefined, Bson::String),
    );
    let has_super_key = matches!(body.get("validations"), Some(Bson::Array(validations))
        if validations.iter().any(|validation| validation.as_document().and_then(|validation| validation.get("type")).is_some_and(|kind| strict_equals(kind, &Bson::String("SUPER_KEY".to_owned())))));
    calculated.insert("hasSuperKey", has_super_key);
    let json = crate::instance::json_columns(&properties);
    if !json.is_empty() {
        calculated.insert("jsonColumns", json);
    }
    body.insert("calculated", calculated);
    // New fields of a test : `_.set(body.properties, path, value)`.
    if let Some(Bson::Array(overrides)) = body.get("overrides").cloned()
        && let Some(properties) = body.get_mut("properties")
    {
        for item in overrides {
            let Some(item) = item.as_document() else { continue };
            let path = item.get("path").map(to_text).unwrap_or_default();
            let keys: Vec<String> = path.split('.').map(str::to_owned).collect();
            crate::system::external::set(properties, &keys, item.get("value").unwrap_or(&Bson::Undefined));
        }
    }
    // What the processes keep of the answers of the table is dropped.
    if !from_git {
        let parts = [
            Bson::String("AM:temp:user".to_owned()),
            user.get("_id").cloned().unwrap_or(Bson::Null),
            Bson::String("instance-api".to_owned()),
            body.get("instanceName").cloned().unwrap_or(Bson::Undefined),
            body.get("databaseName").cloned().unwrap_or(Bson::Undefined),
            body.get("collectionName").cloned().unwrap_or(Bson::Undefined),
        ];
        let key: Vec<String> = parts.iter().filter(|part| is_truthy(part)).map(to_text).collect();
        app.events.keys_removed(&format!("{}*", key.join(":")), collection::SCHEMAS).await;
    }
    Ok(())
}

/// A field set to a value, or left out for `undefined` (what mongoose does with it).
fn set_or_remove(body: &mut Document, field: &str, value: Bson) {
    if matches!(value, Bson::Undefined) {
        body.remove(field);
    } else {
        body.insert(field, value);
    }
}

/// When the table of a schema was made and last changed (`setTableChangeDetailsInSchema`).
async fn table_change_times(app: &App, body: &mut Document) -> Result<(), Thrown> {
    let no_instance = || common::js_error("TypeError", "Cannot read properties of null (reading 'type')");
    let Some(user_id) = crate::sites::id_of(body.get("user")) else { return Err(no_instance()) };
    let name = body.get("instanceName").cloned().unwrap_or(Bson::Undefined);
    let Some(instance) = crate::sites::instances::named_instance(app, &name, user_id).await? else {
        return Err(no_instance());
    };
    let Some(account) = app.find_one(collection::USERS, doc! { "_id": user_id }).await? else { return Ok(()) };
    // A database which does not say when its tables changed (MongoDB, PostgreSQL) answers nothing : it is not asked,
    // and its driver is not loaded for it.
    if app.engines.kind_of(&instance).is_some_and(|kind| !kind.tells_table_changes) {
        set_or_remove(body, "tableCreateTime", Bson::Undefined);
        set_or_remove(body, "tableUpdateTime", Bson::Undefined);
        return Ok(());
    }
    let database = body.get("databaseName").map(to_text).unwrap_or_default();
    let table = body.get("collectionName").map(to_text).unwrap_or_default();
    let (am, engine) = crate::sites::instances::reach(app, &account, instance, &database, &table).await?;
    let changes = engine.catalog().table_changes(app, &am, &database, Some(&table)).await?;
    let first = changes.first();
    set_or_remove(
        body,
        "tableCreateTime",
        first.and_then(|change| change.get("tableCreateTime")).cloned().unwrap_or(Bson::Undefined),
    );
    set_or_remove(
        body,
        "tableUpdateTime",
        first.and_then(|change| change.get("tableUpdateTime")).cloned().unwrap_or(Bson::Undefined),
    );
    Ok(())
}

/// The primary key of properties (`getPrimaryKeyColumn` of a schema without `calculated`) : the property marked
/// as one, else `_id`, else `id`. A property which is `null` is read as an object, and fails.
fn primary_key_of(properties: &Document) -> Result<Option<String>, Thrown> {
    for (name, property) in properties {
        match property {
            Bson::Null => {
                return Err(common::js_error("TypeError", "Cannot read properties of null (reading 'isPrimaryKey')"));
            }
            Bson::Document(property) if property.get("isPrimaryKey").is_some_and(is_truthy) => {
                return Ok(Some(name.clone()));
            }
            _ => {}
        }
    }
    Ok(["_id", "id"].into_iter().find(|name| properties.get(*name).is_some_and(is_truthy)).map(str::to_owned))
}

/// The property which counts the versions of a row (`getConcurrencyControlField`).
fn concurrency_control_field(properties: &Document) -> Result<Option<String>, Thrown> {
    for (name, property) in properties {
        match property {
            Bson::Null => {
                return Err(common::js_error(
                    "TypeError",
                    "Cannot read properties of null (reading 'isConcurrencyControlField')",
                ));
            }
            Bson::Document(property) if property.get("isConcurrencyControlField").is_some_and(is_truthy) => {
                return Ok(Some(name.clone()));
            }
            _ => {}
        }
    }
    Ok(None)
}

/// `ValidateDBSchema.main` : every property object of the properties of a schema is valid, and what it says of
/// other tables is looked for (warnings).
async fn validate_properties(app: &App, schema: &Document, warnings: &mut Vec<Document>) -> Result<(), Thrown> {
    let properties = schema.get("properties").cloned().unwrap_or(Bson::Undefined);
    walk_properties(app, schema, &properties, warnings).await
}

/// `ValidateDBSchema.processObject` : in depth, in the order of the keys, as the Node.js backend walks it.
fn walk_properties<'a>(
    app: &'a App,
    schema: &'a Document,
    properties: &'a Bson,
    warnings: &'a mut Vec<Document>,
) -> futures_util::future::BoxFuture<'a, Result<(), Thrown>> {
    Box::pin(async move {
        for key in am_value::js::object::keys(&ordered(properties)) {
            let value = am_value::js::object::get(properties, &key)
                .map(std::borrow::Cow::into_owned)
                .unwrap_or(Bson::Undefined);
            let object = match &value {
                Bson::Array(items) => match items.first() {
                    Some(first) if type_of(first) == "object" => first.clone(),
                    _ => continue,
                },
                other if type_of(other) == "object" => other.clone(),
                _ => continue,
            };
            if matches!(object, Bson::Null) {
                return Err(common::js_error("TypeError", "Cannot read properties of null (reading '__type')"));
            }
            if get_path(&object, "__type").is_some_and(is_truthy) {
                validate_property(app, schema, &key, &object, warnings).await?;
            } else {
                walk_properties(app, schema, &object, warnings).await?;
            }
        }
        Ok(())
    })
}

/// An object with its keys in the order JavaScript lists them.
fn ordered(value: &Bson) -> Bson {
    match value {
        Bson::Document(object) => Bson::Document(am_value::js::object::in_js_order(object.clone())),
        other => other.clone(),
    }
}

/// `ValidateDBSchema.validateFullPropertyObject`.
async fn validate_property(
    app: &App,
    schema: &Document,
    key: &str,
    property: &Bson,
    warnings: &mut Vec<Document>,
) -> Result<(), Thrown> {
    let field = |name: &str| get_path(property, name).filter(|value| is_truthy(value));
    if field("column").is_some() && field("table").is_none() && field("collection").is_none() {
        return Err(common::js_error("Error", format!("Please provide [collection | table] in [{key}] field.")));
    }
    for name in am_value::js::object::keys(&ordered(property)) {
        if !VALID_PROPERTIES.contains(&name.as_str()) {
            return Err(common::js_error(
                "Error",
                format!("Please provide valid property. '{name}' is not valid property."),
            ));
        }
    }
    if let Some(message) = unknown_rule(key, property) {
        return Err(common::js_error("Error", message));
    }
    if (field("collection").is_some() || field("table").is_some())
        && let Some(column) = field("column")
    {
        let of_schema = |name: &str| schema.get(name).filter(|value| is_truthy(value)).cloned();
        let instance_param = field("instance").cloned();
        let instance =
            instance_param.clone().or_else(|| schema.get("instanceName").cloned()).unwrap_or(Bson::Undefined);
        let database = field("database").cloned().or_else(|| of_schema("databaseName")).unwrap_or(Bson::Undefined);
        let table = field("collection")
            .or_else(|| field("table"))
            .cloned()
            .or_else(|| of_schema("collectionName"))
            .unwrap_or(Bson::Undefined);
        schema_exists(app, schema, instance_param.as_ref(), &instance, &database, &table, &to_text(column), warnings)
            .await?;
    }
    if let Some(counter) = get_path(property, "isAutoIncrementByAM").filter(|counter| type_of(counter) == "object") {
        if matches!(counter, Bson::Null) {
            return Err(common::js_error("TypeError", "Cannot read properties of null (reading 'step')"));
        }
        for (name, word) in [("step", "step"), ("start", "start")] {
            if let Some(value) = get_path(counter, name).filter(|value| !matches!(value, Bson::Undefined))
                && !(type_of(value) == "number"
                    && am_value::js::value::as_number(value).is_some_and(|number| number > 0.0))
            {
                return Err(common::js_error(
                    "Error",
                    format!("Please provide {word} value as positive number starting from 1 for field [{key}]."),
                ));
            }
        }
    }
    if let Some(generated) = get_path(property, "isAutoGenerateByAM").filter(|generated| type_of(generated) == "object")
    {
        let kind = get_path(generated, "valueGeneratorType").filter(|kind| is_truthy(kind));
        let Some(kind) = kind else {
            return Err(common::js_error(
                "Error",
                format!("Please provide valueGeneratorType value for field [{key}]."),
            ));
        };
        let known = ["GUID_UUID", "ObjectID", "ULID", "ShortUUID"];
        if !matches!(kind, Bson::String(kind) if known.contains(&kind.as_str())) {
            // `Object.keys(valueGeneratorType)` : the positions of a text.
            let positions = am_value::js::object::keys(kind).join(", ");
            return Err(common::js_error(
                "Error",
                format!("Please provide valueGeneratorType value for field [{key}] from [{positions}]."),
            ));
        }
    }
    if field("isConcurrencyControlField").is_some() {
        let kind = get_path(property, "__type").cloned().unwrap_or(Bson::Undefined);
        if !strict_equals(&kind, &Bson::String("number".to_owned()))
            && !strict_equals(&kind, &Bson::String("string".to_owned()))
        {
            return Err(common::js_error(
                "Error",
                format!("{key} has concurrency control enabled and it's type should be number or string."),
            ));
        }
    }
    if field("isVirtualField").is_some() && (field("validations").is_some() || field("conversions").is_some()) {
        return Err(common::js_error(
            "Error",
            format!("{key} is virtual field so it can not have validations and conversions."),
        ));
    }
    Ok(())
}

/// The table and the column a property names have to be there, else a warning (`isSchemaExists`).
#[expect(clippy::too_many_arguments, reason = "the arguments of isSchemaExists")]
async fn schema_exists(
    app: &App,
    schema: &Document,
    instance_param: Option<&Bson>,
    instance: &Bson,
    database: &Bson,
    table: &Bson,
    column: &str,
    warnings: &mut Vec<Document>,
) -> Result<(), Thrown> {
    let user = schema.get("user").cloned().unwrap_or(Bson::Undefined);
    let filter = generic::cast_filter(
        Model::Instances,
        &doc! { "name": instance.clone(), "user": user.clone(), "active": true },
    )?;
    let Some(found) = app.find_one(collection::INSTANCES, filter).await? else {
        let named = common::js_text(instance_param);
        warnings.push(doc! { "message": format!("In schema saving, unable to find instance with name '{named}'.") });
        return Ok(());
    };
    let name = found.get_str("name").unwrap_or_default();
    let plain = name;
    let filter = doc! { "instanceName": plain, "databaseName": database.clone(), "collectionName": table.clone(), "user": user, "active": true };
    let filter = generic::cast_filter(Model::Schemas, &filter)?;
    let (database, table) = (common::js_text(Some(database)), common::js_text(Some(table)));
    match app.find_one(collection::SCHEMAS, filter).await? {
        None => warnings.push(doc! { "message": format!("In schema saving, unable to find schema for '{name}' -> '{database}' -> '{table}'.") }),
        Some(other) => {
            let has_column = other.get_document("properties").ok().and_then(|properties| properties.get(column)).is_some_and(is_truthy);
            if !has_column {
                warnings.push(doc! { "message": format!("In schema saving, unable to find column for '{name}' -> '{database}' -> '{table}' -> '{column}'.") });
            }
        }
    }
    Ok(())
}

/// The steps after a route.
pub(crate) async fn post(app: &Arc<App>, call: &mut Call, answer: &mut Envelope) -> Hooked {
    let succeeded = answer.get("success").is_some_and(is_truthy);
    // `schemaSaved` : the warnings of the steps before.
    if call.operation.saves() && succeeded && generic::has_data(answer) && !call.warnings.is_empty() {
        answer.insert("warnings", call.warnings.iter().cloned().map(Bson::Document).collect::<Vec<_>>());
    }
    // `schemaDeletedPost`.
    if call.operation == Operation::Remove
        && succeeded
        && call.origin != Origin::GitPull
        && let Some(Bson::Document(removed)) = answer.get("data").cloned()
    {
        remove_dependencies(app, &removed).await?;
        let user = removed.get("user").cloned().unwrap_or(Bson::Undefined);
        let filter = generic::cast_filter(Model::Users, &doc! { "_id": user })?;
        if let Some(account) = app.find_one(collection::USERS, filter).await? {
            let text =
                |document: &Document, name: &str| document.get(name).map_or_else(|| "undefined".to_owned(), to_text);
            let key = format!(
                "AM:important:auto-increment:{}:{}:{}:{}:*",
                text(&account, "apiPath"),
                text(&removed, "instanceName"),
                text(&removed, "databaseName"),
                text(&removed, "collectionName"),
            );
            let keys = crate::kv::keys(app, &key, usize::MAX).await;
            let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
            crate::kv::remove(app, &keys).await;
        }
    }
    if matches!(
        call.operation,
        Operation::Create | Operation::Change | Operation::Replace | Operation::Remove | Operation::RemoveMany
    ) {
        return super::local_client::data_modified(app, call, answer).await;
    }
    Ok(None)
}

/// Whether a name of an API is one of the APIs which need the schema of this table : `instance:database:table:API`.
fn names_api_of(schema: &Document, parts: &[&str], ids: &[&str]) -> bool {
    let text = |name: &str| schema.get(name).map_or_else(|| "undefined".to_owned(), to_text);
    parts.len() >= 4
        && parts[0] == text("instanceName")
        && parts[1] == text("databaseName")
        && parts[2] == text("collectionName")
        && ids.contains(&parts[3])
}

/// The settings, hooks, web socket events, events, groups and log profiles which name the APIs of the schema of
/// a removed schema (`removeSchemaRelatedDependencies`).
async fn remove_dependencies(app: &App, schema: &Document) -> Result<(), Thrown> {
    let value = |name: &str| schema.get(name).cloned().unwrap_or(Bson::Undefined);
    let user = value("user");
    let of_table = doc! {
        "instanceName": value("instanceName"),
        "databaseName": value("databaseName"),
        "collectionName": value("collectionName"),
        "user": user.clone(),
    };
    let ids: Vec<Bson> = SCHEMA_API_IDS.iter().map(|id| Bson::String((*id).to_owned())).collect();
    for model in [Model::InstanceApiHooks, Model::InstanceApiSettings] {
        let mut filter = of_table.clone();
        filter.insert("apiId", doc! { "$in": ids.clone() });
        common::delete_many(app, model, filter).await?;
    }
    let mut filter = of_table.clone();
    filter.insert("instanceApiName", doc! { "$in": ids });
    common::delete_many(app, Model::WebSocketEvents, filter).await?;

    // The events.
    for mut event in common::of_account(app, Model::AmEvents, &user).await? {
        let Ok(triggers) = event.get_array_mut("triggerOnApis") else { continue };
        let before = triggers.len();
        triggers.retain(|trigger| {
            let Some(trigger) = trigger.as_document() else { return true };
            let field = |name: &str| trigger.get(name).cloned().unwrap_or(Bson::Undefined);
            let same = |name: &str| strict_equals(&field(name), &value(name));
            !(trigger.get_str("apiCategory").ok() == Some("INSTANCES")
                && same("instanceName")
                && same("databaseName")
                && same("collectionName")
                && trigger.get_str("instanceApiName").is_ok_and(|id| SCHEMA_API_IDS.contains(&id)))
        });
        if triggers.len() != before {
            let id = event.get("_id").cloned().unwrap_or(Bson::Null);
            common::update_one(app, Model::AmEvents, &id, event).await?;
        }
    }
    // The groups.
    for mut group in common::of_account(app, Model::Groups, &user).await? {
        let mut changed = false;
        let (instance, database, table) = (
            common::js_text(schema.get("instanceName")),
            common::js_text(schema.get("databaseName")),
            common::js_text(schema.get("collectionName")),
        );
        if let Ok(fields) = group.get_document_mut("fields")
            && let Ok(of_instance) = fields.get_document_mut(&instance)
            && let Ok(of_database) = of_instance.get_document_mut(&database)
            && of_database.get(&table).is_some_and(|fields| !am_value::js::value::is_empty(fields))
        {
            of_database.remove(&table);
            changed = true;
        }
        changed |= keep_in_query_params(&mut group, "supportedApiNames", |name| {
            !names_api_of(schema, &name.split(':').collect::<Vec<_>>(), &SCHEMA_API_IDS)
        });
        let prefix = format!("{instance}:{database}:{table}:");
        changed |= keep_in_query_params(&mut group, "fields", |name| !name.starts_with(&prefix));
        changed |= keep_in_query_params(&mut group, "webSocketEventNames", |name| !names_web_socket_api(schema, name));
        if changed {
            let id = group.get("_id").cloned().unwrap_or(Bson::Null);
            common::update_one(app, Model::Groups, &id, group).await?;
        }
    }
    // The log profiles.
    for mut profile in common::of_account(app, Model::LogProfiles, &user).await? {
        let mut changed = false;
        if let Ok(logged) = profile.get_document_mut("supportedApiLog") {
            let keys: Vec<String> = logged
                .keys()
                .filter(|key| names_api_of(schema, &key.split(':').collect::<Vec<_>>(), &SCHEMA_API_IDS))
                .cloned()
                .collect();
            for key in keys {
                logged.remove(&key);
                changed = true;
            }
        }
        changed |= keep_in_query_params(&mut profile, "supportedApiNames", |name| {
            !names_api_of(schema, &name.split(':').collect::<Vec<_>>(), &SCHEMA_API_IDS)
        });
        changed |=
            keep_in_query_params(&mut profile, "webSocketEventNames", |name| !names_web_socket_api(schema, name));
        if let Ok(logged) = profile.get_document_mut("webSocketEventsLog") {
            let keys: Vec<String> = logged.keys().filter(|key| names_web_socket_api(schema, key)).cloned().collect();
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
    Ok(())
}

/// Whether a name of a web socket event names an API of the schema of a table : `Instance APIs:instance:database:
/// table:name of the API`.
fn names_web_socket_api(schema: &Document, name: &str) -> bool {
    let parts: Vec<&str> = name.split(':').collect();
    parts.len() >= 5 && parts[0] == "Instance APIs" && names_api_of(schema, &parts[1..5], &SCHEMA_API_NAMES)
}

/// Keeps the texts of a list of the query parameters which `keep` says : whether some were left out.
fn keep_in_query_params(holder: &mut Document, list: &str, keep: impl Fn(&str) -> bool) -> bool {
    let Ok(params) = holder.get_document_mut("queryParams") else { return false };
    let Ok(items) = params.get_array_mut(list) else { return false };
    if items.is_empty() {
        return false;
    }
    let before = items.len();
    items.retain(|item| item.as_str().is_none_or(&keep));
    items.len() != before
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_invented_key_of_validations_or_conversions_is_named() {
        let property =
            Bson::Document(doc! { "__type": "string", "validations": { "required": true, "isUnique": true } });
        assert_eq!(
            unknown_rule("subject", &property).as_deref(),
            Some(
                "Please provide valid validation. 'isUnique' is not valid validation of 'subject', valid ones are \
                 [required, min, max, minLength, maxLength, email, enum, validatorFun, unique]."
            )
        );
        let property = Bson::Document(doc! { "__type": "string", "conversions": { "trim": true, "capitalize": true } });
        assert!(
            unknown_rule("subject", &property)
                .is_some_and(|message| message.starts_with("Please provide valid conversion. 'capitalize' is not"))
        );
        let property = Bson::Document(
            doc! { "__type": "string", "validations": { "required": true }, "conversions": { "trim": true } },
        );
        assert_eq!(unknown_rule("subject", &property), None);
    }

    /// The times a schema keeps of its table are asked of its database only where the database tells them
    /// (`AM_TEST_MONGODB`) : MongoDB and PostgreSQL tell none, so the schema keeps none, and no driver is loaded.
    #[tokio::test]
    async fn a_schema_of_a_database_which_tells_no_table_changes_is_saved_without_its_driver() {
        let Some((app, _root)) = crate::testing::app_on_store_with("schema_times_without_drivers", &[]).await else {
            return;
        };
        let user = bson::oid::ObjectId::new();
        let database = app.meta.database();
        let account = doc! { "_id": user, "apiPath": "shop", "active": true };
        database.collection::<Document>(collection::USERS).insert_one(account).await.expect("the account");
        for (name, kind) in [("docs", "MONGO_DB"), ("books", "POSTGRE_SQL_DB")] {
            let made = doc! { "name": name, "type": kind, "user": user, "active": true };
            database.collection::<Document>(collection::INSTANCES).insert_one(made).await.expect("the instance");
            let mut body = doc! {
                "user": user, "instanceName": name, "databaseName": "store", "collectionName": "orders",
                "tableCreateTime": "2020-01-01T00:00:00.000Z", "tableUpdateTime": "2020-01-02T00:00:00.000Z",
            };
            table_change_times(&app, &mut body).await.expect("the times of the table");
            assert!(!body.contains_key("tableCreateTime") && !body.contains_key("tableUpdateTime"), "{name} : {body}");
        }
        assert!(app.engines.loaded().is_empty(), "loaded : {:?}", app.engines.loaded());
        crate::testing::drop_database(&app).await;
    }
}
