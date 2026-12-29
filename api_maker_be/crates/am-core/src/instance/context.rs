//! What an API of a table is made of : the account, the instance, the schema, the settings and the hooks.
//!
//! All of it is read from API Maker's own collections, through the cache, with the filters the Node.js backend
//! reads them with (`FillDataUtils.resolveInstanceApiContext`).

use std::sync::Arc;

use am_meta::Is;
use am_value::js::value::is_truthy;
use bson::{Bson, Document, doc, oid::ObjectId};

use crate::app::{App, collection};
use crate::consts::{AccessType, InstanceApi, text};
use crate::error::{Exception, Outcome, Thrown};
use crate::messages::message_with;
use crate::request::{Api, Common};

/// What was read for an API. What comes after something which was not found is not read.
#[derive(Debug, Clone, Default)]
pub struct Context {
    /// The account the path names, when it is active.
    pub user: Option<Arc<Document>>,
    /// Its default secret.
    pub secret: Option<Arc<Document>>,
    /// The instance the path names, when it is active.
    pub instance: Option<Arc<Document>>,
    /// The real name of the database : an account can call a database by another name.
    pub db_user: String,
    /// The collection, with its schema for PostgreSQL (`public.customers`).
    pub collection: String,
    /// The schema of the table, for a request below `/api/schema`.
    pub schema: Option<Arc<Document>>,
    /// The hooks of the API, of the instance, of the database and of the collection.
    pub api_hooks: Option<Arc<Document>>,
    #[allow(missing_docs, reason = "see api_hooks")]
    pub instance_hooks: Option<Arc<Document>>,
    #[allow(missing_docs, reason = "see api_hooks")]
    pub database_hooks: Option<Arc<Document>>,
    #[allow(missing_docs, reason = "see api_hooks")]
    pub collection_hooks: Option<Arc<Document>>,
    /// Whose the rows of the table are, when its settings say it.
    pub(crate) row_owner: Option<Arc<super::row_owner::Declared>>,
    /// The columns its server writes, when its settings name some.
    pub(crate) server_writes: Option<Arc<super::server_writes::Declared>>,
    /// The columns those settings name, where the database takes more than one spelling of them.
    pub(crate) spelling: Option<Arc<super::spelling::Spelling>>,
    /// The settings of the API, merged with the ones of its collection and of its database.
    pub api_settings: Arc<Document>,
    /// The API.
    pub api: Option<Api>,
    /// The web socket event which is sent when the API is called.
    pub ws_event: Option<Arc<Document>>,
}

/// The names a request gives.
#[derive(Debug, Clone, Copy)]
pub struct Names<'a> {
    /// The path of the account.
    pub api_path: &'a str,
    /// The instance.
    pub instance: &'a str,
    /// The database, as the caller calls it.
    pub database: &'a str,
    /// The table or collection.
    pub collection: &'a str,
}

/// The collections a [`Context`] is read from : what was resolved is resolved again once one of them changed.
pub const READ_FROM: [&str; 10] = [
    collection::USERS,
    collection::SECRETS,
    collection::INSTANCES,
    collection::SCHEMAS,
    collection::INSTANCE_API_HOOKS,
    collection::INSTANCE_HOOKS,
    collection::DATABASE_HOOKS,
    collection::COLLECTION_HOOKS,
    collection::INSTANCE_API_SETTINGS,
    collection::WEB_SOCKET_EVENTS,
];

/// What the API of `names` is made of ([`resolve`]), as it was resolved for an earlier request while none of the
/// collections it is read from changed. Around a dozen cached reads, each with its key, are one lookup then.
///
/// # Errors
///
/// See [`resolve`]. A failure is not kept.
pub async fn resolve_kept(app: &App, names: Names<'_>, kind: InstanceApi) -> Outcome<Arc<Context>> {
    // While the cache of the collections is off (the changes of the other processes can not be heard), neither
    // is this one.
    if !app.meta.cache().is_enabled() {
        return resolve(app, names, kind).await.map(Arc::new);
    }
    let key = format!(
        "{}\u{1}{}\u{1}{}\u{1}{}\u{1}{}",
        names.api_path,
        names.instance,
        names.database,
        names.collection,
        kind.id()
    );
    if let Some(context) = app.contexts.get(&key) {
        return Ok(context);
    }
    let generation = app.contexts.generation();
    let context = Arc::new(resolve(app, names, kind).await?);
    app.contexts.put(key, Arc::clone(&context), generation);
    Ok(context)
}

/// Reads everything the API of `names` is made of.
///
/// # Errors
///
/// When MongoDB fails, or the instance of the schema is gone.
pub async fn resolve(app: &App, names: Names<'_>, kind: InstanceApi) -> Outcome<Context> {
    let mut context = Context::default();
    let Some(user) = app.account_of_path(names.api_path).await? else {
        return Ok(context);
    };
    let Ok(user_id) = user.get_object_id("_id") else { return Ok(context) };
    context.user = Some(Arc::clone(&user));
    context.secret = default_secret(app, user_id).await?;

    let Some(instance) = instance_by_name(app, names.instance, user_id).await? else { return Ok(context) };
    let instance_name = instance.get_str("name").unwrap_or_default().to_owned();
    // The schema a table is in when its name gives none, for a database which puts its tables in schemas : known
    // without the driver of the database, which is loaded when a statement is run.
    let default_schema = app.engines.kind_of(&instance).and_then(|kind| kind.default_schema);
    context.instance = Some(instance);

    context.db_user = names.database.to_owned();

    context.collection = match default_schema {
        Some(default_schema) => with_schema(names.collection, default_schema)?,
        None => names.collection.to_owned(),
    };

    if kind.schema {
        context.schema = schema(app, names.api_path, names.instance, names.database, &context.collection).await?;
        if context.schema.is_none() {
            return Ok(context);
        }
    }

    let api_id = kind.id();
    let of_collection = doc! {
        "instanceName": &instance_name, "databaseName": names.database, "collectionName": &context.collection,
    };
    let mut filter = of_collection.clone();
    filter.extend(doc! { "apiId": api_id, "user": user_id, "active": true });
    context.api_hooks = app.find_one(collection::INSTANCE_API_HOOKS, filter).await?;
    context.instance_hooks = app
        .find_one(collection::INSTANCE_HOOKS, doc! { "instanceName": &instance_name, "user": user_id, "active": true })
        .await?;
    context.database_hooks = app
        .find_one(
            collection::DATABASE_HOOKS,
            doc! { "instanceName": &instance_name, "databaseName": names.database, "user": user_id, "active": true },
        )
        .await?;
    let mut filter = of_collection.clone();
    filter.extend(doc! { "user": user_id, "active": true });
    context.collection_hooks = app.find_one(collection::COLLECTION_HOOKS, filter).await?;

    let mut filter = of_collection.clone();
    filter.extend(doc! { "apiId": api_id, "user": user_id });
    let of_api = app.find_one(collection::INSTANCE_API_SETTINGS, filter).await?;
    let mut filter = of_collection.clone();
    filter.extend(doc! { "apiId": text::COLLECTION_SETTINGS, "user": user_id });
    let of_table = app.find_one(collection::INSTANCE_API_SETTINGS, filter).await?;
    let of_database = app
        .find_one(
            collection::INSTANCE_API_SETTINGS,
            doc! {
                "instanceName": &instance_name, "databaseName": names.database,
                "collectionName": text::DATABASE_SETTINGS, "apiId": text::DATABASE_SETTINGS, "user": user_id,
            },
        )
        .await?;
    context.api_settings = Arc::new(merge_settings(of_api.as_deref(), of_table.as_deref(), of_database.as_deref()));
    context.row_owner = of_table.as_deref().and_then(super::row_owner::declared).map(Arc::new);
    context.server_writes = of_table.as_deref().and_then(super::server_writes::declared).map(|declared| {
        let key = context.schema.as_deref().and_then(super::schema::primary_key);
        Arc::new(declared.map(|writes| writes.of_a_table_with(key)))
    });
    if !kind.schema && context.instance.as_deref().is_some_and(super::spelling::are_many) {
        let owner = context.row_owner.as_deref().and_then(|owner| owner.as_ref().ok());
        let written = context.server_writes.as_deref().and_then(|writes| writes.as_ref().ok());
        let mut columns: Vec<String> =
            owner.map(|owner| owner.names().map(str::to_owned).collect()).unwrap_or_default();
        columns.extend(written.into_iter().flat_map(|writes| writes.names()).map(str::to_owned));
        if !columns.is_empty() {
            // (An API without a schema has none at hand. The table may have one all the same.)
            let described = schema(app, names.api_path, names.instance, names.database, &context.collection);
            context.spelling = super::spelling::Spelling::of(columns, described.await?.as_deref()).map(Arc::new);
        }
    }

    let api = describe(kind, &instance_name, names.database, &context.collection, &context.api_settings);
    let mut filter = of_collection;
    filter.extend(doc! { "apiCategory": "INSTANCES", "instanceApiName": &api.id, "user": user_id });
    context.ws_event = app.find_one(collection::WEB_SOCKET_EVENTS, filter).await?;
    context.api = Some(api);
    Ok(context)
}

/// The default secret of an account.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn default_secret(app: &App, user_id: ObjectId) -> Outcome<Option<Arc<Document>>> {
    let fields = [("active", Is::Flag(true)), ("isDefault", Is::Flag(true)), ("user", Is::Id(user_id))];
    app.find_one_by(collection::SECRETS, &fields).await
}

/// What API Maker knows when it works for an account on its own ([`Common::of_account`]), with the default
/// secret of the account : the connection strings of its instances are read from it.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn of_account(app: &App, user: Arc<Document>) -> Outcome<Common> {
    let mut am = Common::of_account(Arc::clone(&user));
    if let Ok(id) = user.get_object_id("_id") {
        am.secret = default_secret(app, id).await?;
    }
    Ok(am)
}

/// The active instance of an account with this name.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn instance_by_name(app: &App, name: &str, user_id: ObjectId) -> Outcome<Option<Arc<Document>>> {
    // The name of an instance is kept without white space around it, and is looked for the same way.
    let name = am_value::js::value::trim(name);
    let fields = [("active", Is::Flag(true)), ("name", Is::Text(name)), ("user", Is::Id(user_id))];
    app.find_one_by(collection::INSTANCES, &fields).await
}

/// The schema of a table (`CrudHelperUtils.getSchema`).
///
/// # Errors
///
/// An error for the client when the instance does not exist.
pub async fn schema(
    app: &App,
    api_path: &str,
    instance_name: &str,
    database: &str,
    table: &str,
) -> Outcome<Option<Arc<Document>>> {
    let Some(user) = app.person_of_path(api_path).await? else { return Ok(None) };
    let Ok(user_id) = user.get_object_id("_id") else { return Ok(None) };

    let plain = instance_name;
    let Some(instance) = instance_by_name(app, plain, user_id).await? else {
        return Err(Thrown::bad_request(message_with("AM_00031", &[("instanceName", instance_name)])));
    };

    let table = match app.engines.kind_of(&instance).and_then(|kind| kind.default_schema) {
        Some(default_schema) => {
            if table_of(table).is_empty() {
                return Ok(None);
            }
            with_schema(table, default_schema)?
        }
        None => table.to_owned(),
    };
    if table.is_empty() {
        return Ok(None);
    }

    // The name of a database is found in any case. The name goes into the expression as it is.
    app.find_one(
        collection::SCHEMAS,
        doc! {
            "instanceName": instance.get_str("name").unwrap_or_default(),
            "databaseName": { "$regex": format!("^({database})$"), "$options": "i" },
            "collectionName": table,
            "user": user_id,
        },
    )
    .await
}

/// `schema.table` of a table name which may or may not name its schema (`getTableNameAndSchema`). A name of more
/// parts is none.
pub(crate) fn with_schema(table: &str, default_schema: &str) -> Outcome<String> {
    let mut parts = table.split('.');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(table), None, _) => Ok(format!("{default_schema}.{table}")),
        (Some(schema), Some(table), None) => Ok(format!("{schema}.{table}")),
        _ => {
            let mut exception = Exception::new("Unable to find valid table schema.");
            exception.stack = Some("Error: Unable to find valid table schema.".to_owned());
            Err(Thrown::from(exception))
        }
    }
}

fn table_of(table: &str) -> &str {
    table.split_once('.').map_or(table, |(_, table)| table)
}

/// The settings of an API : its own, then the ones of its collection, then the ones of its database
/// (`MergeApiAndCollectionSettings`). Caching is a setting of the collection and of the database only.
#[must_use]
pub fn merge_settings(api: Option<&Document>, table: Option<&Document>, database: Option<&Document>) -> Document {
    let defined = |settings: Option<&Document>, field: &str| -> Option<Bson> {
        settings.and_then(|settings| settings.get(field)).filter(|value| !matches!(value, Bson::Undefined)).cloned()
    };
    let first =
        |field: &str| defined(api, field).or_else(|| defined(table, field)).or_else(|| defined(database, field));

    let mut merged = Document::new();
    for field in ["instanceName", "databaseName", "collectionName", "apiId", "user"] {
        merged.insert(field, first(field).unwrap_or(Bson::Undefined));
    }
    let access =
        first("apiAccessType").filter(is_truthy).unwrap_or_else(|| Bson::String(AccessType::Token.name().to_owned()));
    merged.insert("apiAccessType", access);
    merged.insert("authProviders", first("authProviders").filter(is_truthy).unwrap_or(Bson::Null));
    let caching = defined(table, "enableCaching").or_else(|| defined(database, "enableCaching"));
    merged.insert("enableCaching", caching.unwrap_or(Bson::Boolean(false)));
    merged.insert("acceptOnlyEncryptedData", first("acceptOnlyEncryptedData").unwrap_or(Bson::Boolean(false)));
    merged
}

/// What the API is (`SupportedAPIListUtils.getApiById`, the part requests use).
#[must_use]
pub fn describe(kind: InstanceApi, instance: &str, database: &str, table: &str, settings: &Document) -> Api {
    use crate::consts::InstanceApiKind as K;
    let base = format!("/{instance}/{database}/{table}");
    let (suffix, method) = match kind.kind {
        K::GetAll => ("", "GET"),
        K::GetAllStream => ("/stream", "GET"),
        K::GetById => ("/get-by-id/:id/:primaryKey", "GET"),
        K::BulkInsert => ("/save-single-or-multiple", "POST"),
        K::MasterSave => ("/master-save", "POST"),
        K::ArrayOperations => ("/array-operations", "PUT"),
        K::UpdateMany => ("/update-many", "PUT"),
        K::UpdateById => ("/update-by-id/:id/:primaryKey", "PUT"),
        K::ReplaceById => ("/replace-by-id/:id/:primaryKey", "PUT"),
        K::DeleteById => ("/:id/:primaryKey", "DELETE"),
        K::Query => ("/query", "POST"),
        K::QueryStream => ("/query-stream", "POST"),
        K::QueryDelete => ("/query/delete", "POST"),
        K::Aggregate => ("/aggregate", "POST"),
        K::Count => ("/count", "POST"),
        K::Distinct => ("/distinct/:field/:order", "GET"),
        K::DistinctQuery => ("/distinct/:field/:order", "POST"),
    };
    let access_type = settings
        .get_str("apiAccessType")
        .ok()
        .filter(|name| !name.is_empty())
        .and_then(AccessType::parse)
        .unwrap_or(AccessType::Token);
    Api {
        id: kind.id().to_owned(),
        name: kind.name(),
        unique_id: format!("{instance}:{database}:{table}:{}", kind.id()),
        collection_id: format!("{instance}:{database}:{table}"),
        schema_type: kind.schema_type(),
        modifies_data: kind.modifies_data(),
        access_type,
        instance_name: instance.to_owned(),
        database_name: database.to_owned(),
        collection_name: table.to_owned(),
        url: format!("{base}{suffix}"),
        request_method: method,
    }
}

#[cfg(test)]
mod tests {
    use crate::consts::InstanceApiKind;

    use super::*;

    #[test]
    fn settings_of_the_api_win_over_the_ones_of_its_collection_and_database() {
        let api = doc! { "apiAccessType": "IS_PUBLIC", "enableCaching": true };
        let table = doc! { "apiAccessType": "NO_ACCESS", "acceptOnlyEncryptedData": true, "authProviders": ["a"] };
        let database = doc! { "enableCaching": true, "instanceName": "i" };
        let merged = merge_settings(Some(&api), Some(&table), Some(&database));
        assert_eq!(
            merged,
            doc! {
                "instanceName": "i", "databaseName": Bson::Undefined, "collectionName": Bson::Undefined,
                "apiId": Bson::Undefined, "user": Bson::Undefined,
                "apiAccessType": "IS_PUBLIC", "authProviders": ["a"],
                // Caching is not a setting of an API.
                "enableCaching": true, "acceptOnlyEncryptedData": true,
            }
        );
        let merged = merge_settings(None, None, None);
        assert_eq!(merged.get_str("apiAccessType").ok(), Some("TOKEN_ACCESS"));
        assert_eq!(merged.get("authProviders"), Some(&Bson::Null));
        assert_eq!(merged.get("enableCaching"), Some(&Bson::Boolean(false)));
    }

    #[test]
    fn a_table_gets_its_schema() {
        assert_eq!(with_schema("customers", "dbo").as_deref(), Ok("dbo.customers"));
        assert_eq!(with_schema("sales.customers", "dbo").as_deref(), Ok("sales.customers"));
        assert!(matches!(with_schema("a.b.c", "dbo"), Err(Thrown::Exception(_))));
        assert_eq!(table_of("sales.customers"), "customers");
        assert_eq!(table_of("customers"), "customers");
    }

    #[test]
    fn an_api_is_described() {
        let kind = InstanceApi { kind: InstanceApiKind::GetById, schema: true };
        let api = describe(kind, "mongodb", "inventory", "customers", &doc! { "apiAccessType": "IS_PUBLIC" });
        assert_eq!(api.id, "SCHEMA_GET_BY_ID");
        assert_eq!(api.unique_id, "mongodb:inventory:customers:SCHEMA_GET_BY_ID");
        assert_eq!(api.collection_id, "mongodb:inventory:customers");
        assert_eq!(api.url, "/mongodb/inventory/customers/get-by-id/:id/:primaryKey");
        assert_eq!(api.access_type, AccessType::Public);
        assert_eq!(api.schema_type, "SCHEMA");
        let api = describe(kind, "m", "d", "c", &Document::new());
        assert_eq!(api.access_type, AccessType::Token);
    }

    /// What the API of a table is made of, and its schema, are read without the driver of its database
    /// (`AM_TEST_MONGODB`) : the schema a database puts a table in when its name gives none is known of its kind,
    /// and the driver is loaded when a statement is run.
    #[tokio::test]
    async fn what_the_api_of_a_table_is_made_of_is_read_without_the_driver_of_its_database() {
        let Some((app, _root)) = crate::testing::app_on_store_with("context_without_drivers", &[]).await else {
            return;
        };
        let database = app.meta.database();
        let user = ObjectId::new();
        let account = doc! { "_id": user, "apiPath": "shop", "active": true };
        database.collection::<Document>(collection::USERS).insert_one(account).await.expect("the account");
        let tables = [
            ("books", "POSTGRE_SQL_DB", "public.orders"),
            ("stock", "MYSQL_DB", "orders"),
            ("parts", "MARIA_DB", "orders"),
            ("docs", "MONGO_DB", "orders"),
        ];
        for (instance, kind, kept) in tables {
            let made = doc! { "name": instance, "type": kind, "user": user, "active": true };
            database.collection::<Document>(collection::INSTANCES).insert_one(made).await.expect("the instance");
            let schema = doc! {
                "instanceName": instance, "databaseName": "store", "collectionName": kept, "user": user,
                "properties": { "id": { "type": "number" } },
            };
            database.collection::<Document>(collection::SCHEMAS).insert_one(schema).await.expect("the schema");
        }
        for (instance, _, kept) in tables {
            let names = Names { api_path: "shop", instance, database: "store", collection: "orders" };
            let kind = InstanceApi { kind: InstanceApiKind::GetAll, schema: true };
            let context = resolve(&app, names, kind).await.expect("what the API is made of");
            assert_eq!(context.collection, kept, "{instance}");
            assert!(context.schema.is_some(), "{instance}");
            let found = schema(&app, "shop", instance, "store", "orders").await.expect("read");
            let found = found.and_then(|schema| schema.get_str("collectionName").ok().map(str::to_owned));
            assert_eq!(found.as_deref(), Some(kept), "{instance}");
        }
        assert!(app.engines.loaded().is_empty(), "loaded : {:?}", app.engines.loaded());
        crate::testing::drop_database(&app).await;
    }
}
