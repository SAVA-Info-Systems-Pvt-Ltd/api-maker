//! The system APIs which ask a database about its tables (`SystemApiCUtils`) : what a table is made of.

use std::sync::Arc;

use am_value::js::value::{is_truthy, to_text};
use bson::{Bson, Document, doc};

use crate::app::App;
use crate::consts::{InstanceApi, InstanceApiKind, status};
use crate::engine::{Engine, catalog};
use crate::error::{Outcome, Thrown};
use crate::instance::context;
use crate::instance::hooks::{Coded, Hooks};
use crate::instance::statements;
use crate::messages::message_with;
use crate::request::{AmData, ApiRequest, Common, Sender};

/// The names an API which is asked about a table by its body knows the table by.
#[derive(Debug, Clone)]
pub(crate) struct Named {
    /// The instance as the body names it.
    pub instance: String,
    /// The database.
    pub database: String,
    /// The table.
    pub table: String,
}

/// What an API of a table would know about its request, for an API which is asked about a table by its body :
/// what reads and writes tables is given this.
pub(crate) fn request_of_table(
    am: &Common,
    named: Named,
    instance: Arc<Document>,
    engine: Arc<dyn Engine>,
    kind: InstanceApi,
    schema: Option<Arc<Document>>,
) -> AmData {
    let mut base_params = am.base_params.clone();
    base_params.insert("instanceName", named.instance);
    base_params.insert("database", named.database.clone());
    base_params.insert("dbEnvironment", named.database.clone());
    base_params.insert("dbUser", named.database);
    base_params.insert("collection", named.table);
    AmData {
        common: Common {
            api_category: am.api_category,
            secret: am.secret.clone(),
            internals: am.internals.clone(),
            meta: Document::new(),
            is_having_meta_header: false,
            base_params,
            user: Arc::clone(&am.user),
            api: am.api.clone(),
            api_user: am.api_user.clone(),
            api_settings: Arc::default(),
            api_access_type: am.api_access_type,
            is_caching_enabled: false,
            making: None,
            request_time: am.request_time,
            request_id: am.request_id.clone(),
            auth: am.auth.clone(),
            db_query_execution_time_ms: 0,
            wrote: false,
            rows: crate::instance::written::Rows::default(),
            is_told: false,
            hooks: Hooks::default(),
            code: Coded::default(),
            functions: crate::functions::Place::of(am.functions.there()),
        },
        kind,
        schema,
        instance,
        engine,
        deep_errors: Vec::new(),
        to_caller: false,
        to_code: false,
        rendered: None,
        fills: crate::instance::fills::Fills::default(),
    }
}

/// Leaves a request for a database to the server, in the agent of a sandbox which does not reach that database
/// ([`crate::agent::reaches`]) : before anything is done for it. A server answers itself.
///
/// # Errors
///
/// [`Thrown::NotDone`] : the server of the agent does it.
pub(super) async fn reached(app: &App, am: &AmData) -> Outcome<()> {
    if app.agent.is_some() && !crate::agent::reaches(app, am).await {
        return Err(Thrown::NotDone(crate::agent::NOT_REACHED));
    }
    Ok(())
}

/// What the tables the body names are made of (`getTableMeta`) : each item of the body names a table of an
/// instance, and is answered with the fields its database knows of it. An instance nobody knows is an error,
/// and `null` in the place of its fields : both are answered.
pub(super) async fn meta(app: &Arc<App>, request: &ApiRequest, am: &mut Common) -> Outcome<Bson> {
    let Some(user) = am.user_id() else { return Err(Thrown::exception("The request has no account.")) };
    let (many, items) = match &request.body {
        Bson::Array(items) => (true, items.clone()),
        one => (false, vec![one.clone()]),
    };
    let mut output = Vec::with_capacity(items.len());
    let mut errors = Vec::new();
    for item in &items {
        let named = |name: &str| -> String {
            let value = item.as_document().and_then(|item| item.get(name)).filter(|value| is_truthy(value));
            value.map(to_text).unwrap_or_default()
        };
        let instance_name = named("instance");
        let Some(instance) = context::instance_by_name(app, &instance_name, user).await? else {
            let places = [("field", "instance"), ("type", "string")];
            errors.push(doc! {
                "type": "invalidValue",
                "field": "instance",
                "message": message_with("AM_00001", &places),
                "code": status::NOT_FOUND,
            });
            output.push(Bson::Null);
            continue;
        };
        let Some(engine) = app.engines.of_instance(&instance).cloned() else {
            return Err(Thrown::NotDone("instance of an unknown kind"));
        };
        let database = named("database");
        let table = Some(named("collection")).filter(|name| !name.is_empty()).unwrap_or_else(|| named("table"));
        let names = Named { instance: instance_name.clone(), database: database.clone(), table: table.clone() };
        let kind = InstanceApi { kind: InstanceApiKind::GetAll, schema: false };
        let of_table = request_of_table(am, names, instance, Arc::clone(&engine), kind, None);
        reached(app, &of_table).await?;
        statements::reads_structure(app, am, &of_table, &database).await;
        // (The documents of a collection say what they hold : there is no catalog.)
        if !engine.is_sql() {
            statements::reads_rows(app, am, &of_table).await;
        }
        let mut fields = engine.catalog().fields(app, &of_table, &database, &table).await?;
        for field in &mut fields {
            for name in catalog::NOT_ANSWERED {
                field.remove(name);
            }
        }
        output.push(Bson::Array(fields.into_iter().map(Bson::Document).collect()));
    }
    let output = if many { Bson::Array(output) } else { output.into_iter().next().unwrap_or(Bson::Undefined) };
    if errors.is_empty() {
        return Ok(output);
    }
    // What was found is answered next to the errors.
    am.code.res.insert("output", output);
    Err(Thrown::Errors(errors))
}

/// Runs what the body wrote as it is, on the database server of an instance (`executePlainQuery`) : a statement,
/// or a command for a database which takes commands. The answer is what the driver of the Node.js backend gives
/// for it.
pub(super) async fn plain(app: &Arc<App>, request: &ApiRequest, am: &mut Common) -> Outcome<Bson> {
    let Some(user) = am.user_id() else { return Err(Thrown::exception("The request has no account.")) };
    let empty = Document::new();
    let body = request.body.as_document().unwrap_or(&empty);
    // A name which is no text is no name.
    let instance_name = match body.get("instance") {
        Some(Bson::String(name)) if !name.is_empty() => name.clone(),
        _ => String::new(),
    };
    let found =
        if instance_name.is_empty() { None } else { context::instance_by_name(app, &instance_name, user).await? };
    let Some(instance) = found else {
        let named = if instance_name.is_empty() { "undefined" } else { instance_name.as_str() };
        let message = format!("Unable to get instance with name '{named}'.");
        return Err(Thrown::Errors(vec![doc! { "code": status::NOT_FOUND, "message": message }]));
    };
    let Some(engine) = app.engines.of_instance(&instance).cloned() else {
        return Err(Thrown::NotDone("instance of an unknown kind"));
    };
    let text = |name: &str| body.get(name).filter(|value| is_truthy(value)).map(to_text).unwrap_or_default();
    let database = text("database");
    let names = Named { instance: instance_name.clone(), database: database.clone(), table: text("collection") };
    let kind = InstanceApi { kind: InstanceApiKind::Query, schema: false };
    let mut of_table = request_of_table(am, names, instance, Arc::clone(&engine), kind, None);
    if engine.connections_stay() {
        // (What no code sends, the caller of the request wrote themself.)
        of_table.common.internals.sender.get_or_insert_with(|| Sender::of_caller(request));
    }
    reached(app, &of_table).await?;
    let query = body.get("query").cloned().unwrap_or(Bson::Undefined);
    // A command of MongoDB names its database and its collection in the body : the request is about them from
    // here on (`runCommand`).
    if !engine.is_sql() {
        for (param, named) in [("dbUser", "database"), ("collection", "collection")] {
            am.base_params.insert(param, body.get(named).cloned().unwrap_or(Bson::Undefined));
        }
    }
    // What can change a database is never run twice : from here on the request is answered here.
    if engine.writes(&query) {
        am.wrote = true;
    }
    // Rows are read for an answer which can be kept.
    if let Some(made_of) = crate::cache::noted_with(am).cloned()
        && !statements::begins(app, &made_of, &of_table, &database, &query).await
    {
        // What does something is done each time : its answer is not kept.
        am.making = None;
    }
    match engine.plain(app, &of_table, &database, &query).await {
        Ok(answer) => {
            // One which went elsewhere (`USE two`) is run each time as well : what its sender runs next is there.
            if am.making.is_some() && crate::engine::is_away(|| of_table.common.internals.sender) {
                am.making = None;
            }
            Ok(answer)
        }
        // A database of documents says what went wrong in the words API Maker has for it.
        Err(Thrown::Exception(exception)) if !engine.is_sql() => {
            let words = crate::instance::write::mongo_error(&exception);
            Err(Thrown::exception(words.get("message").map(to_text).unwrap_or_default()))
        }
        Err(thrown) => Err(thrown),
    }
}

#[cfg(test)]
mod tests {
    use bson::oid::ObjectId;

    use super::*;
    use crate::app::collection;

    /// `getTableMeta` of the database `real` : the columns are the ones of its table. An item which names an instance
    /// nobody knows is an error and `null`, next to what the others found.
    ///
    /// Needs `AM_TEST_MONGODB` (the installation) and `AM_TEST_MYSQL`.
    #[tokio::test]
    async fn on_a_server_the_table_meta_of_a_database_is_read_from_its_catalog() {
        let Ok(server) = std::env::var("AM_TEST_MYSQL") else { return };
        let Some((app, _root)) = crate::testing::app_on_store_with("table_meta", &[]).await else { return };
        let real = format!("am_meta_{}", std::process::id());
        let user_id = ObjectId::new();
        let user = doc! {
            "_id": user_id, "apiPath": "meta", "email": "dev@shop.test", "userType": "ADMIN", "active": true,
        };
        let database = app.meta.database();
        database.collection::<Document>(collection::USERS).insert_one(user.clone()).await.expect("the account");
        let instance = doc! {
            "_id": ObjectId::new(), "user": user_id, "active": true, "name": "db", "type": "MYSQL_DB",
            "connectionStringForTesting": &server,
        };
        database
            .collection::<Document>(collection::INSTANCES)
            .insert_one(instance.clone())
            .await
            .expect("the instance");
        let user = Arc::new(user);
        let by_hand = async |sql: String| {
            let (am, engine) =
                crate::sites::instances::reach(&app, &user, Arc::new(instance.clone()), "", "").await.expect("reached");
            engine.plain(&app, &am, "", &Bson::String(sql)).await.expect("ran")
        };
        by_hand(format!("DROP DATABASE IF EXISTS `{real}`")).await;
        by_hand(format!("CREATE DATABASE `{real}`")).await;
        by_hand(format!(
            "CREATE TABLE `{real}`.`orders` (`id` INT NOT NULL AUTO_INCREMENT PRIMARY KEY, `code` VARCHAR(20) NOT NULL, `note` TEXT NULL)"
        ))
        .await;
        let asked = |body: Bson| ApiRequest { body, ..ApiRequest::default() };
        let mut am = Common::of_account(Arc::clone(&user));
        let names = |answer: &Bson| -> Vec<String> {
            answer
                .as_array()
                .map(|fields| {
                    fields
                        .iter()
                        .filter_map(|field| field.as_document()?.get_str("name").ok().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default()
        };
        let body = Bson::Document(doc! { "instance": "db", "database": real.as_str(), "table": "orders" });
        let answer = meta(&app, &asked(body), &mut am).await.expect("the fields");
        assert_eq!(names(&answer), ["id", "code", "note"], "{answer}");
        let first = answer.as_array().and_then(|fields| fields.first()).and_then(Bson::as_document).expect("id");
        assert_eq!(first.get_bool("isPrimaryKey").ok(), Some(true));
        assert_eq!(first.get_bool("isAutoIncrementByDB").ok(), Some(true));
        let code = &answer.as_array().expect("fields")[1];
        assert_eq!(
            code.as_document().and_then(|code| code.get_document("validations").ok()).cloned(),
            Some(doc! { "required": true, "maxLength": 20 })
        );
        // Several tables at once : one list per table ; an instance nobody knows is an error, and `null`.
        let body = Bson::Array(vec![
            Bson::Document(doc! { "instance": "db", "database": real.as_str(), "collection": "orders" }),
            Bson::Document(doc! { "instance": "nowhere", "database": real.as_str(), "collection": "orders" }),
            Bson::Document(doc! { "instance": "db", "database": real.as_str(), "collection": "missing" }),
        ]);
        let Err(Thrown::Errors(errors)) = meta(&app, &asked(body), &mut am).await else { panic!("an error") };
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].get_str("field").ok(), Some("instance"));
        let output = am.code.res.get("output").cloned().unwrap_or(Bson::Null);
        let lists = output.as_array().expect("a list per table");
        assert_eq!(names(&lists[0]), ["id", "code", "note"]);
        assert_eq!(lists[1], Bson::Null);
        assert_eq!(lists[2], Bson::Array(Vec::new()), "a table which is not there has no columns");
        by_hand(format!("DROP DATABASE IF EXISTS `{real}`")).await;
        let _ = app.meta.database().drop().await;
    }
}
