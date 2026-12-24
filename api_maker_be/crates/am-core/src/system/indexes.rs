//! The system APIs of the indexes of tables (`createIndexes`, `dropIndexes`, `getIndexes`) : an index is asked for in
//! words every kind of database understands, made once, and noted in the log of the indexes of the account.

use std::sync::Arc;

use am_value::js::value::{is_truthy, to_text, trim};
use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use super::tables::{Named, reached, request_of_table};
use crate::app::{App, collection};
use crate::consts::{InstanceApi, InstanceApiKind, status};
use crate::engine::Engine;
use crate::engine::indexes::{self, Column, Index, Wanted};
use crate::error::{Exception, Outcome, Thrown};
use crate::instance::{context, statements};
use crate::request::{AmData, ApiRequest, Common};

/// What happened to an index which was asked for (`EIndexApplyStatus`).
mod state {
    pub(super) const CREATED: &str = "CREATED";
    pub(super) const EXISTS: &str = "EXISTS";
    pub(super) const DROPPED: &str = "DROPPED";
    pub(super) const NOT_FOUND: &str = "NOT_FOUND";
    pub(super) const SKIPPED: &str = "SKIPPED";
    pub(super) const FAILED: &str = "FAILED";
}

/// Who asks for an index, as the log keeps it (`EIndexCreateSource`).
const BY_SYSTEM_API: &str = "SYSTEM_API";
const BY_MIGRATION_SCRIPT: &str = "MIGRATION_SCRIPT";

/// Where an index goes (`IResolvedTarget`).
pub(crate) struct Target {
    /// The table as an API of tables would see it : the instance, and how its database is reached.
    pub(crate) of_table: AmData,
    pub(crate) engine: Arc<dyn Engine>,
    /// The instance.
    pub(crate) plain: String,
    pub(crate) database: String,
    pub(crate) table: String,
}

/// An error of JavaScript with this message.
fn error(message: impl Into<String>) -> Thrown {
    let message = message.into();
    let mut exception = Exception::new(message.clone());
    exception.stack = Some(format!("Error: {message}"));
    Thrown::from(exception)
}

/// What is said about something thrown (`errorMessage`).
pub fn said(thrown: &Thrown) -> String {
    match thrown {
        Thrown::Exception(exception) if !exception.message.is_empty() => exception.message.clone(),
        Thrown::Exception(exception) => {
            exception.fields.get_str("sqlMessage").ok().filter(|said| !said.is_empty()).unwrap_or("Error").to_owned()
        }
        Thrown::Errors(errors) => {
            let said = errors.iter().map(|error| match error.get("message").filter(|message| is_truthy(message)) {
                Some(message) => to_text(message),
                None => "[object Object]".to_owned(),
            });
            said.collect::<Vec<String>>().join(" | ")
        }
        Thrown::NotDone(what) => format!("This server does not do it yet : {what}."),
    }
}

/// A text of a definition, without white space around it. Empty when it is none.
fn text_of(definition: &Document, name: &str) -> String {
    let value = definition.get(name).filter(|value| is_truthy(value));
    value.map(|value| trim(&to_text(value)).to_owned()).unwrap_or_default()
}

/// A value of a definition as it is, for an answer.
fn given(definition: &Document, name: &str) -> Bson {
    definition.get(name).cloned().unwrap_or(Bson::Undefined)
}

/// The instance and the database of a definition (`resolveTarget`), for the admin panel and the code of the account
/// (`sys.system.createIndexes`, `dropIndexes`, `getIndexes`, the migration scripts which every environment runs).
pub(crate) async fn target(app: &Arc<App>, am: &Common, user: ObjectId, definition: &Document) -> Outcome<Target> {
    let instance_given = text_of(definition, "instance");
    if instance_given.is_empty() {
        return Err(error("Please provide the instance of the index."));
    }
    let database = text_of(definition, "database");
    if database.is_empty() {
        return Err(error("Please provide the database of the index."));
    }
    let table = indexes::table_of(definition);
    if table.is_empty() {
        return Err(error("Please provide the collection (or table) of the index."));
    }
    let Some(instance) = context::instance_by_name(app, &instance_given, user).await? else {
        return Err(error(format!("Unable to get instance with name '{instance_given}'.")));
    };
    let Some(engine) = app.engines.of_instance(&instance).cloned() else {
        return Err(Thrown::NotDone("instance of an unknown kind"));
    };
    let names = Named { instance: instance_given.clone(), database: database.clone(), table: table.clone() };
    let kind = InstanceApi { kind: InstanceApiKind::GetAll, schema: false };
    let of_table = request_of_table(am, names, instance, Arc::clone(&engine), kind, None);
    reached(app, &of_table).await?;
    Ok(Target { of_table, engine, plain: instance_given, database, table })
}

/// The indexes the table of a target has (`existingIndexes`).
pub(crate) async fn existing(app: &Arc<App>, target: &Target) -> Outcome<Vec<Index>> {
    target.engine.catalog().indexes(app, &target.of_table, &target.database, &target.table).await
}

/// Why a plain index can not hold a field of a request, when it can not (`unindexableReason`). The fields of
/// the request are named as the catalog names the columns.
async fn unindexable(app: &Arc<App>, target: &Target, request: &mut Document) -> Option<String> {
    let catalog = target.engine.catalog();
    let Some(Bson::Array(fields)) = request.get_mut("fields") else { return None };
    if !target.engine.is_sql() {
        // Documents have no columns : a field is known by its name alone.
        for field in fields.iter().filter_map(Bson::as_document) {
            let name = field.get_str("fieldName").unwrap_or_default();
            let column = Column { name: name.to_owned(), ..Column::default() };
            if let Some(reason) = indexes::unindexable(catalog, &column) {
                return Some(format!("\"{name}\" : {reason}."));
            }
        }
        return None;
    }
    // When the catalog can not be read, the database decides.
    let columns = catalog.fields(app, &target.of_table, &target.database, &target.table).await.ok()?;
    let columns: Vec<Column> = columns.iter().filter_map(Column::of_field).collect();
    for field in fields.iter_mut().filter_map(Bson::as_document_mut) {
        let name = field.get_str("fieldName").unwrap_or_default().to_owned();
        // Of two columns whose names differ by their letters being small or big, the later one counts.
        let Some(column) = columns.iter().rev().find(|column| column.name.to_lowercase() == name.to_lowercase()) else {
            return Some(format!("\"{name}\" is not a column of {}.", target.table));
        };
        field.insert("fieldName", column.name.clone());
        if let Some(reason) = indexes::unindexable(catalog, column) {
            return Some(format!("\"{}\" : {reason}.", column.name));
        }
    }
    None
}

/// What became of a definition.
enum Applied {
    Created,
    Exists(String),
    Skipped(String),
}

/// Makes the index of a definition, unless it is there or can not be made. The name of the index is told as
/// soon as it is known.
async fn apply(
    app: &Arc<App>,
    am: &mut Common,
    user: ObjectId,
    definition: &Document,
    options: &Options,
    name: &mut Option<String>,
) -> Outcome<Applied> {
    let target = target(app, am, user, definition).await?;
    let wanted = Wanted::of(definition);
    let user_text = user.to_hex();
    let place =
        indexes::Target { instance: &target.plain, database: &target.database, table: &target.table, user: &user_text };
    let mut request = indexes::request(target.engine.catalog(), &wanted, &place).map_err(error)?;
    *name = request.get_str("name").ok().map(str::to_owned);
    if options.skip_unindexable
        && let Some(reason) = unindexable(app, &target, &mut request).await
    {
        return Ok(Applied::Skipped(reason));
    }
    if options.if_not_exists {
        // An index the database does not use is not there : one of the name is made again in its place (the engine
        // removes it first).
        let existing = existing(app, &target).await?;
        let usable = existing.iter().filter(|index| !index.invalid);
        let asked = request.get_str("name").unwrap_or_default();
        if let Some(same) = usable.clone().find(|index| index.name == asked) {
            return Ok(Applied::Exists(format!("The index \"{}\" exists already.", same.name)));
        }
        // One of a part of the rows is another index than one of all of them, and is known by its name.
        if wanted.condition.is_none()
            && let Some(same) = usable.clone().find(|index| !index.partial && index.has_fields(&wanted.fields))
        {
            return Ok(Applied::Exists(format!("The index \"{}\" has the same fields.", same.name)));
        }
    }
    request.insert("source", options.source.clone());
    request.insert("reason", given(definition, "reason"));
    // From here on the request changed a database : it is answered here, whatever follows.
    am.wrote = true;
    target.engine.catalog().create_index(app, &target.of_table, &request).await?;
    log::created(app, &request, &target.database).await?;
    Ok(Applied::Created)
}

/// How definitions are applied (`IApplyOptions`).
#[derive(Debug, Clone)]
pub(crate) struct Options {
    pub(crate) if_not_exists: bool,
    pub(crate) continue_on_error: bool,
    pub(crate) skip_unindexable: bool,
    /// Who asks for the indexes, as the log keeps it (`EIndexCreateSource`).
    pub(crate) source: String,
}

impl Options {
    /// The options of the admin panel and of the migrations : every index once, failures and fields which can not be
    /// indexed told without stopping the others.
    pub(crate) fn of_the_panel(source: &str) -> Self {
        Self { if_not_exists: true, continue_on_error: true, skip_unindexable: true, source: source.to_owned() }
    }

    /// The options of `sys.system.createIndexes` (`createIndexes`) : what its body says, every flag on when it
    /// says nothing.
    fn of_code(body: &Document) -> Self {
        Self {
            if_not_exists: flag(body, "ifNotExists", true),
            continue_on_error: flag(body, "continueOnError", true),
            skip_unindexable: flag(body, "skipUnindexable", true),
            source: if body.get_str("source").ok() == Some(BY_MIGRATION_SCRIPT) {
                BY_MIGRATION_SCRIPT.to_owned()
            } else {
                BY_SYSTEM_API.to_owned()
            },
        }
    }
}

/// A flag of a body, `usual` when the body does not say.
fn flag(body: &Document, name: &str, usual: bool) -> bool {
    match body.get(name) {
        None | Some(Bson::Null | Bson::Undefined) => usual,
        Some(value) => is_truthy(value),
    }
}

/// The objects of a body which is one object or a list of them.
fn items_of(body: &Bson) -> (bool, Vec<Document>) {
    match body {
        Bson::Array(items) => (true, items.iter().filter_map(Bson::as_document).cloned().collect()),
        Bson::Document(one) => (false, vec![one.clone()]),
        _ => (false, Vec::new()),
    }
}

/// Makes indexes (`createIndexes`) : one result per definition, in the order of the definitions. An index
/// whose name or whose very fields the table has already is not made again.
pub(crate) async fn create(app: &Arc<App>, request: &ApiRequest, am: &mut Common) -> Outcome<Bson> {
    let Some(user) = am.user_id() else { return Err(Thrown::exception("The request has no account.")) };
    let empty = Document::new();
    let body = request.body.as_document().unwrap_or(&empty);
    let definitions: Vec<Document> = match body.get("indexes") {
        Some(Bson::Array(definitions)) => definitions.iter().filter_map(Bson::as_document).cloned().collect(),
        _ => Vec::new(),
    };
    let options = Options::of_code(body);
    Ok(Bson::Array(apply_all(app, am, user, &definitions, &options).await?.into_iter().map(Bson::Document).collect()))
}

/// Makes the indexes of definitions (`applyDefinitions`) : one result per definition, in their order. An index
/// whose name or whose very fields the table has already is not made again.
///
/// # Errors
///
/// What stops the definitions after it when `continue_on_error` is off, and [`Thrown::NotDone`] before
/// anything was made.
pub(crate) async fn apply_all(
    app: &Arc<App>,
    am: &mut Common,
    user: ObjectId,
    definitions: &[Document],
    options: &Options,
) -> Outcome<Vec<Document>> {
    let mut results = Vec::with_capacity(definitions.len());
    for definition in definitions {
        let mut result = Document::new();
        result.insert("instance", given(definition, "instance"));
        result.insert("database", given(definition, "database"));
        result.insert("collection", indexes::table_of(definition));
        let named = definition.get("name").filter(|name| is_truthy(name)).cloned();
        result.insert("name", named.unwrap_or_else(|| Bson::String(String::new())));
        let fields: Vec<Bson> =
            indexes::fields_of(definition).into_iter().map(|field| Bson::String(field.name)).collect();
        result.insert("fields", fields);
        result.insert("status", state::FAILED);

        let mut name = None;
        let applied = apply(app, am, user, definition, options, &mut name).await;
        if let Some(name) = name {
            result.insert("name", name);
        }
        match applied {
            Ok(Applied::Created) => {
                result.insert("status", state::CREATED);
            }
            Ok(Applied::Exists(message)) => {
                result.insert("status", state::EXISTS);
                result.insert("message", message);
            }
            Ok(Applied::Skipped(reason)) => {
                result.insert("status", state::SKIPPED);
                result.insert("message", reason);
            }
            // Nothing was written yet : the request is given back untouched.
            Err(Thrown::NotDone(what)) if !am.wrote => return Err(Thrown::NotDone(what)),
            Err(thrown) => {
                let message = said(&thrown);
                if !options.continue_on_error {
                    let name =
                        result.get("name").filter(|name| is_truthy(name)).map_or_else(|| "?".to_owned(), to_text);
                    let of = |name: &str| result.get(name).map_or_else(|| "undefined".to_owned(), to_text);
                    let message = format!(
                        "Index \"{name}\" on {} / {} / {} failed : {message}",
                        of("instance"),
                        of("database"),
                        of("collection")
                    );
                    return Err(Thrown::Errors(vec![doc! { "code": status::BAD_REQUEST, "message": message }]));
                }
                result.insert("message", message);
            }
        }
        results.push(result);
    }
    Ok(results)
}

/// Removes indexes by their names (`dropIndexes`) : one result per name. A name the table does not have is
/// `NOT_FOUND`, and a failure for a request which says the index has to be there.
pub(crate) async fn drop(app: &Arc<App>, request: &ApiRequest, am: &mut Common) -> Outcome<Bson> {
    let Some(user) = am.user_id() else { return Err(Thrown::exception("The request has no account.")) };
    let (_, requests) = items_of(&request.body);
    let continue_on_error =
        requests.iter().all(|request| !matches!(request.get("continueOnError"), Some(Bson::Boolean(false))));
    let refused = |message: String| Thrown::Errors(vec![doc! { "code": status::BAD_REQUEST, "message": message }]);
    let mut results = Vec::new();
    for request in &requests {
        let names: Vec<String> = match request.get("indexes") {
            Some(Bson::Array(names)) => names
                .iter()
                .filter_map(|name| name.as_str().map(trim).filter(|name| !name.is_empty()).map(str::to_owned))
                .collect(),
            _ => Vec::new(),
        };
        let result_of = |table: &str, name: &str| {
            let mut result = Document::new();
            result.insert("instance", given(request, "instance"));
            result.insert("database", given(request, "database"));
            result.insert("collection", table);
            result.insert("name", name);
            result.insert("fields", Vec::<Bson>::new());
            result.insert("status", state::FAILED);
            result
        };
        let found = async {
            let target = target(app, am, user, request).await?;
            let existing = existing(app, &target).await?;
            Outcome::Ok((target, existing))
        };
        let (target, existing) = match found.await {
            Ok(found) => found,
            Err(Thrown::NotDone(what)) if !am.wrote => return Err(Thrown::NotDone(what)),
            Err(thrown) => {
                let message = said(&thrown);
                for name in &names {
                    let mut result = result_of(&indexes::table_of(request), name);
                    result.insert("message", message.clone());
                    results.push(Bson::Document(result));
                }
                if !continue_on_error {
                    return Err(refused(message));
                }
                continue;
            }
        };
        for name in &names {
            let mut result = result_of(&target.table, name);
            let Some(index) = existing.iter().find(|index| index.name == *name) else {
                let message = format!("The index \"{name}\" does not exist.");
                if matches!(request.get("ifExists"), Some(Bson::Boolean(false))) {
                    if !continue_on_error {
                        return Err(refused(message));
                    }
                } else {
                    result.insert("status", state::NOT_FOUND);
                }
                result.insert("message", message);
                results.push(Bson::Document(result));
                continue;
            };
            let fields: Vec<Bson> = index.key.keys().cloned().map(Bson::String).collect();
            result.insert("fields", fields);
            am.wrote = true;
            let dropped = async {
                let catalog = target.engine.catalog();
                catalog.drop_index(app, &target.of_table, &target.database, &target.table, name).await?;
                log::dropped(app, &target.plain, &target.database, &target.table, name, user, BY_SYSTEM_API).await
            };
            match dropped.await {
                Ok(()) => {
                    result.insert("status", state::DROPPED);
                }
                Err(thrown) => {
                    let message = said(&thrown);
                    if !continue_on_error {
                        return Err(refused(format!("Index \"{name}\" failed : {message}")));
                    }
                    result.insert("message", message);
                }
            }
            results.push(Bson::Document(result));
        }
    }
    Ok(Bson::Array(results))
}

/// The indexes of tables (`getIndexes`) : a list per table the body names.
pub(super) async fn list(app: &Arc<App>, request: &ApiRequest, am: &mut Common) -> Outcome<Bson> {
    let Some(user) = am.user_id() else { return Err(Thrown::exception("The request has no account.")) };
    let (many, requests) = items_of(&request.body);
    let mut lists = Vec::with_capacity(requests.len());
    for request in &requests {
        let target = target(app, am, user, request).await?;
        statements::reads_structure(app, am, &target.of_table, &target.database).await;
        let found = existing(app, &target).await?;
        lists.push(Bson::Array(found.iter().map(|index| Bson::Document(index.to_document())).collect()));
    }
    Ok(if many { Bson::Array(lists) } else { lists.into_iter().next().unwrap_or(Bson::Undefined) })
}

/// The log of the indexes of the accounts (`IndexCreateLogsMUtils`) : a document for every index which was made
/// or removed, as the model of the Node.js backend writes it.
pub(crate) mod log {
    use super::{App, Bson, Document, ObjectId, Outcome, collection, doc, is_truthy, trim};

    /// What a document of the log holds besides its id, in the order of its model.
    const KEPT: [&str; 16] = [
        "name",
        "instanceName",
        "databaseNameEnv",
        "collectionName",
        "indexOperation",
        "indexOperationDate",
        "isUniqueIndexMongo",
        "indexTypeMySQL",
        "indexMethodMySQL",
        "indexTypePostgreSQL",
        "isUniqueIndexPostgreSQL",
        "source",
        "reason",
        "fields",
        "user",
        "active",
    ];

    /// What a field of an index holds in the log, in the order of the model.
    const KEPT_OF_FIELD: [&str; 5] =
        ["fieldName", "indexOrderMongo", "indexOrderMySQL", "indexOrderPostgreSQL", "indexNullOrderPostgreSQL"];

    /// Whether a value is none : the model keeps nothing for it.
    fn is_absent(value: &Bson) -> bool {
        matches!(value, Bson::Undefined)
    }

    /// The document the model makes of what it is given : what the model knows, in its order, with its
    /// defaults, an id for the document and for each of its fields.
    pub(super) fn document(given: &Document) -> Document {
        let mut document = Document::new();
        document.insert("_id", ObjectId::new());
        for name in KEPT {
            let value = given.get(name).filter(|value| !is_absent(value)).cloned();
            let value = match (name, value) {
                ("name", Some(Bson::String(text))) => Some(Bson::String(trim(&text).to_owned())),
                // The account is kept by its id.
                ("user", Some(Bson::String(id))) => ObjectId::parse_str(&id).ok().map(Bson::ObjectId),
                ("fields", Some(Bson::Array(fields))) => Some(Bson::Array(
                    fields.iter().filter_map(Bson::as_document).map(|field| Bson::Document(field_of(field))).collect(),
                )),
                ("fields", None) => Some(Bson::Array(Vec::new())),
                ("isUniqueIndexMongo", None) => Some(Bson::Boolean(false)),
                ("active", None) => Some(Bson::Boolean(true)),
                (_, value) => value,
            };
            if let Some(value) = value {
                document.insert(name, value);
            }
        }
        document
            .insert("__v", given.get("__v").filter(|version| !is_absent(version)).cloned().unwrap_or(Bson::Int32(0)));
        document
    }

    fn field_of(given: &Document) -> Document {
        let mut field = Document::new();
        for name in KEPT_OF_FIELD {
            if let Some(value) = given.get(name).filter(|value| !is_absent(value)) {
                field.insert(name, value.clone());
            }
        }
        let id = match given.get("_id") {
            Some(Bson::ObjectId(id)) => *id,
            Some(Bson::String(id)) => ObjectId::parse_str(id).unwrap_or_default(),
            _ => ObjectId::new(),
        };
        field.insert("_id", id);
        field
    }

    async fn write(app: &App, document: Document) -> Outcome<()> {
        let logs = app.meta.database().collection::<Document>(collection::INDEX_CREATE_LOGS);
        logs.insert_one(document).await.map_err(crate::engine::mongo::exception)?;
        // The other processes of the installation keep what they read of the log.
        app.events.collection_written(collection::INDEX_CREATE_LOGS).await;
        Ok(())
    }

    /// Notes an index which was made (`insertIndexCreateLog`). The database is noted as the request names it.
    pub(crate) async fn created(app: &App, request: &Document, given_db: &str) -> Outcome<()> {
        let mut given = request.clone();
        given.insert("databaseNameEnv", given_db);
        given.insert("indexOperationDate", bson::DateTime::now());
        given.insert("indexOperation", "CREATE");
        if !given.get("source").is_some_and(is_truthy) {
            given.insert("source", "UI");
        }
        // The fields of a request have no ids yet.
        if let Some(Bson::Array(fields)) = given.get_mut("fields") {
            for field in fields.iter_mut().filter_map(Bson::as_document_mut) {
                field.remove("_id");
            }
        }
        write(app, document(&given)).await
    }

    /// Notes an index which was removed (`insertIndexDropLog`) : with what the log knows of the index, when it
    /// was noted before. `source` : who removed it, the admin panel (`UI`) or a system API.
    pub(crate) async fn dropped(
        app: &App,
        instance: &str,
        given_db: &str,
        table: &str,
        name: &str,
        user: ObjectId,
        source: &str,
    ) -> Outcome<()> {
        let logs = app.meta.database().collection::<Document>(collection::INDEX_CREATE_LOGS);
        let noted = doc! {
            "instanceName": instance, "databaseNameEnv": given_db, "collectionName": table, "name": name, "user": user,
        };
        let known = logs.find_one(noted).await.map_err(crate::engine::mongo::exception)?;
        let given = match known {
            Some(mut known) => {
                known.remove("_id");
                known.remove("reason");
                known.insert("indexOperationDate", bson::DateTime::now());
                known.insert("indexOperation", "DELETE");
                known.insert("source", source);
                known
            }
            None => doc! {
                "instanceName": instance,
                "databaseNameEnv": given_db,
                "collectionName": table,
                "name": name,
                "indexOperationDate": bson::DateTime::now(),
                "indexOperation": "DELETE",
                "fields": [],
                "source": source,
                "user": user,
            },
        };
        write(app, document(&given)).await
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_document_of_the_log_is_what_the_model_makes_of_a_request() {
            let user = ObjectId::new();
            let request = doc! {
                "name": " ix_one ", "instanceName": "shop",
                "databaseNameEnv": "inventory", "collectionName": "orders", "user": user.to_hex(),
                "fields": [{ "fieldName": "status", "indexOrderMySQL": "ASC" }, { "fieldName": "at", "indexOrderMySQL": "DESC" }],
                "indexTypeMySQL": "UNIQUE", "source": "SYSTEM_API", "reason": Bson::Undefined,
                "indexOperation": "CREATE", "indexOperationDate": bson::DateTime::from_millis(5),
                "something": "else",
            };
            let made = document(&request);
            let keys: Vec<&str> = made.keys().map(String::as_str).collect();
            assert_eq!(
                keys,
                [
                    "_id",
                    "name",
                    "instanceName",
                    "databaseNameEnv",
                    "collectionName",
                    "indexOperation",
                    "indexOperationDate",
                    "isUniqueIndexMongo",
                    "indexTypeMySQL",
                    "source",
                    "fields",
                    "user",
                    "active",
                    "__v",
                ]
            );
            assert_eq!(made.get_str("name").ok(), Some("ix_one"));
            assert_eq!(made.get_object_id("user").ok(), Some(user));
            assert_eq!(made.get_bool("isUniqueIndexMongo").ok(), Some(false));
            assert_eq!(made.get_bool("active").ok(), Some(true));
            assert_eq!(made.get_i32("__v").ok(), Some(0));
            let fields = made.get_array("fields").expect("fields");
            let first = fields[0].as_document().expect("a field");
            assert_eq!(first.keys().map(String::as_str).collect::<Vec<_>>(), ["fieldName", "indexOrderMySQL", "_id"]);
            assert!(first.get_object_id("_id").is_ok());
        }

        #[test]
        fn what_the_log_knows_of_an_index_is_kept_when_the_index_is_removed() {
            let field = ObjectId::new();
            let known = doc! {
                "name": "ix_one", "instanceName": "shop", "databaseNameEnv": "inventory", "collectionName": "orders",
                "indexOperation": "DELETE", "indexOperationDate": bson::DateTime::from_millis(9),
                "isUniqueIndexMongo": true, "source": "SYSTEM_API",
                "fields": [{ "fieldName": "status", "indexOrderMongo": "ascending", "_id": field }],
                "user": ObjectId::new(), "active": false, "__v": 3,
            };
            let made = document(&known);
            assert_eq!(made.get_bool("isUniqueIndexMongo").ok(), Some(true));
            assert_eq!(made.get_bool("active").ok(), Some(false));
            assert_eq!(made.get_i32("__v").ok(), Some(3));
            let kept = made.get_array("fields").expect("fields")[0].as_document().expect("a field");
            assert_eq!(kept.get_object_id("_id").ok(), Some(field));
            // Nothing given : the model still has its defaults.
            let bare = document(&doc! {});
            assert_eq!(
                bare.keys().map(String::as_str).collect::<Vec<_>>(),
                ["_id", "isUniqueIndexMongo", "fields", "active", "__v"]
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    #[test]
    fn what_was_thrown_is_said_in_one_line() {
        assert_eq!(said(&error("no such table")), "no such table");
        let mut silent = Exception::new("");
        silent.fields.insert("sqlMessage", "said by the server");
        assert_eq!(said(&Thrown::from(silent)), "said by the server");
        assert_eq!(said(&Thrown::from(Exception::new(""))), "Error");
        let errors = Thrown::Errors(vec![doc! { "message": "one" }, doc! { "code": 400 }, doc! { "message": "two" }]);
        assert_eq!(said(&errors), "one | [object Object] | two");
    }

    /// The checks of the API take the condition of an index as an object, and nothing else.
    #[test]
    fn the_checks_take_the_condition_of_an_index() {
        let with = |condition: Bson| {
            bson!({ "indexes": [{
                "instance": "db", "database": "shop", "table": "orders", "fields": [{ "name": "total" }], "unique": true,
                "where": condition,
            }] })
        };
        let checked = |condition: Bson| crate::validation::validate("CreateIndexes", &with(condition), false);
        assert!(checked(bson!({ "state": "OPEN", "total": { "$gt": 0 } })).is_ok());
        let said = checked(bson!("state = 1")).expect_err("a text").join(" ");
        assert!(said.contains("Please provide where as an object"), "{said}");
    }

    #[test]
    fn a_body_is_one_request_or_a_list_of_them() {
        assert_eq!(items_of(&bson!({ "a": 1 })), (false, vec![doc! { "a": 1 }]));
        assert_eq!(items_of(&bson!([{ "a": 1 }, 5, { "b": 2 }])), (true, vec![doc! { "a": 1 }, doc! { "b": 2 }]));
        assert_eq!(items_of(&bson!("text")), (false, Vec::new()));
        let body = doc! { "ifNotExists": false, "continueOnError": Bson::Null, "skipUnindexable": true };
        assert!(!flag(&body, "ifNotExists", true));
        assert!(flag(&body, "continueOnError", true));
        assert!(flag(&body, "skipUnindexable", false));
        assert!(flag(&body, "nothing", true) && !flag(&body, "nothing", false));
    }

    /// `sys.system.createIndexes` takes what its body says, with every flag on when it says nothing ; a migration
    /// script says who it is.
    #[test]
    fn the_options_of_the_code_are_read_from_its_body() {
        let options = Options::of_code(&doc! {});
        assert!(options.if_not_exists && options.continue_on_error && options.skip_unindexable);
        assert_eq!(options.source, BY_SYSTEM_API);
        let options = Options::of_code(&doc! { "ifNotExists": false, "source": "MIGRATION_SCRIPT" });
        assert!(!options.if_not_exists);
        assert_eq!(options.source, BY_MIGRATION_SCRIPT);
        assert_eq!(
            Options::of_code(&doc! { "source": "AUTOMATIC" }).source,
            BY_SYSTEM_API,
            "a source code can not take"
        );
    }

    #[test]
    fn the_texts_of_a_definition_are_read_without_white_space_around_them() {
        let definition = doc! { "instance": "  shop::acme ", "database": 5, "table": "" };
        assert_eq!(text_of(&definition, "instance"), "shop::acme");
        assert_eq!(text_of(&definition, "database"), "5");
        assert_eq!(text_of(&definition, "table"), "");
        assert_eq!(text_of(&definition, "nothing"), "");
        assert_eq!(given(&definition, "instance"), bson!("  shop::acme "));
        assert_eq!(given(&definition, "nothing"), Bson::Undefined);
    }
}
