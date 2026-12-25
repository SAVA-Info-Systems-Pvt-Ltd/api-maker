//! The descriptions of APIs the admin panel shows and tries APIs with (`SupportedAPIListUtils`,
//! `SupportedSystemAPIListUtils`) : for each API its path, its method, its headers, its parameters, and how it is
//! reached (public, token, no access).
//!
//! What every description is made of is kept as data (`assets/api_lists.json`, the descriptions the Node.js backend
//! made, where a new one is added) : each builder of an API as it made it, with marks where the names of the
//! request, the headers and the settings go.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use crate::app::{App, collection};
use crate::error::Thrown;

/// The builders of the Node.js backend, as they made their APIs : kept while the pages of the admin panel ask for them
/// ([`crate::kept`]).
static LISTS: crate::kept::Kept<Document> =
    crate::kept::Kept::new(|| match am_value::json::parse(&am_packed::packed!("assets/api_lists.json").text()) {
        Ok(Bson::Document(lists)) => lists,
        _ => Document::new(),
    });

/// The mark of the headers of an API in a description.
const HEADERS_MARK: &str = "\u{0}headers";
/// The mark of a field of the settings : `{ "\u{0}setting": field, default }`.
const SETTING_MARK: &str = "\u{0}setting";

/// Whether a text is the id of an API API Maker knows (`EAPIId[id]`).
#[must_use]
pub fn is_api_id(id: &str) -> bool {
    LISTS.value().get_array("apiIds").is_ok_and(|ids| ids.iter().any(|known| known.as_str() == Some(id)))
}

/// The categories of APIs (`EAPICategory`) the headers depend on.
pub mod category {
    #![allow(missing_docs, reason = "the names say what they are")]
    pub const INSTANCES: &str = "INSTANCES";
    pub const CUSTOM_APIS: &str = "CUSTOM_APIS";
    pub const SYSTEM_APIS: &str = "SYSTEM_APIS";
    pub const EVENTS: &str = "EVENTS";
    pub const SCHEDULERS: &str = "SCHEDULERS";
    pub const MIGRATION_SCRIPT: &str = "MIGRATION_SCRIPT";
    pub const PROCESS_INITIALIZER: &str = "PROCESS_INITIALIZER";
    pub const UTILITY_CLASS: &str = "UTILITY_CLASS";
    pub const TOKEN_GENERATORS: &str = "TOKEN_GENERATORS";
}

/// The values an API has when its settings say nothing (`MergeApiAndCollectionSettings.default*`) :
/// `apiAccessType`, `apiAccessTypeSystemApis`, `enableCaching`, `acceptOnlyEncryptedData`.
pub(crate) fn defaults() -> Document {
    LISTS.value().get_document("defaults").cloned().unwrap_or_default()
}

/// A header the descriptions use (`HeadersUtils.HeadersPreBuilt`), by its name there. The timeout of the sandbox
/// says the one of the settings.
pub(crate) fn prebuilt(app: &App, name: &str) -> Option<Bson> {
    let mut header = LISTS.value().get_document("headers").ok()?.get_document(name).ok()?.clone();
    if name == "SandboxRequestTimeout" {
        #[expect(clippy::cast_precision_loss, reason = "a JavaScript number is a double")]
        let timeout = am_value::json5::number_value(app.settings.am.sandbox.sandbox_req_timeout as f64);
        header.insert("value", timeout);
    }
    Some(Bson::Document(header))
}

/// The kinds of token generators (`ETokenGeneratorType`), in the order the descriptions ask for them.
const GENERATOR_KINDS: [&str; 5] = ["DB_TOKEN_GENERATOR", "CUSTOM_TOKEN_GENERATOR", "AWS", "AZURE", "GOOGLE"];

/// The token generators some settings name, of one kind (`getAuthTokenInfoFromArray`) : `None` without settings.
fn named_generators<'a>(
    generators: &'a [Arc<Document>],
    keys: Option<&Document>,
    settings: Option<&Document>,
    kind: &str,
) -> Option<Vec<&'a Arc<Document>>> {
    let settings = settings?;
    let names: Vec<Bson> = match settings.get("authProviders") {
        Some(Bson::String(path)) => match keys {
            // The path of a list of names in the keys of the secret : what is no list names nobody.
            Some(keys) if !path.is_empty() => {
                match am_value::js::value::get_path(&Bson::Document(keys.clone()), path) {
                    Some(Bson::Array(names)) => names.clone(),
                    _ => Vec::new(),
                }
            }
            _ => vec![Bson::String(path.clone())],
        },
        Some(Bson::Array(names)) => names.clone(),
        _ => Vec::new(),
    };
    // `getAuthItemFromArray` : the last generator with a name is the one the name stands for.
    let found = names
        .iter()
        .filter_map(|name| {
            let Bson::String(name) = name else { return None };
            let generator = generators.iter().rev().find(|generator| generator.get_str("name").ok() == Some(name))?;
            (generator.get_str("generatorType").ok() == Some(kind)).then_some(generator)
        })
        .collect();
    Some(found)
}

/// Whether an API with these settings takes tokens of a kind of generator (`getThirdPartyAuthInfo`) : named by its
/// settings, else by the common settings of the secret.
fn takes_kind(
    generators: &[Arc<Document>],
    keys: Option<&Document>,
    has_secret: bool,
    settings: Option<&Document>,
    kind: &str,
) -> bool {
    if let Some(Bson::Array(names)) = settings.and_then(|settings| settings.get("authProviders"))
        && names.is_empty()
    {
        return false;
    }
    let keys_if_secret = if has_secret { keys } else { None };
    if named_generators(generators, keys_if_secret, settings, kind).is_some_and(|found| !found.is_empty()) {
        return true;
    }
    if !has_secret {
        return false;
    }
    let common = keys.and_then(|keys| keys.get_document("common").ok());
    named_generators(generators, keys, common, kind).is_some_and(|found| !found.is_empty())
}

/// What an API asks of its callers, worked out once per secret and settings.
pub struct Asked<'a> {
    /// The default secret of the account, when it has one.
    pub secret: Option<&'a Arc<Document>>,
    /// Its keys, when they can be read.
    pub keys: Option<&'a Document>,
    /// The token generators of the account of the settings or the secret.
    pub generators: &'a [Arc<Document>],
}

/// The token generators of the account an API belongs to (`getThirdPartyAuthInfoFullObj`) : the one of its
/// settings, else the one of the secret.
pub async fn generators_of(
    app: &App,
    settings: Option<&Document>,
    secret: Option<&Arc<Document>>,
) -> Result<Arc<[Arc<Document>]>, Thrown> {
    let user = settings
        .and_then(|settings| settings.get("user"))
        .filter(|user| is_truthy(user))
        .or_else(|| secret.and_then(|secret| secret.get("user")).filter(|user| is_truthy(user)));
    let Some(user) = user else { return Ok(Arc::from(Vec::new())) };
    let filter = crate::sites::generic::cast_filter(
        crate::sites::models::Model::TokenGenerators,
        &doc! { "user": user.clone(), "active": true },
    )?;
    app.find(collection::AUTH_PROVIDERS, filter).await
}

/// The headers of an API (`getDefaultHeaders`) : the ones every API of its category takes, the ones of the tokens
/// it asks for, less the ones named in `exclude` (names of `HeadersPreBuilt`).
pub fn headers(
    app: &App,
    asked: &Asked<'_>,
    id: &str,
    category: &str,
    exclude: &[String],
    settings: Option<&Document>,
) -> Vec<Bson> {
    let mut names: Vec<&str> = vec!["ResponseCase", "ResponseObjectType", "Meta", "RunInSandbox"];
    let answering = [
        category::INSTANCES,
        category::CUSTOM_APIS,
        category::SYSTEM_APIS,
        category::EVENTS,
        category::TOKEN_GENERATORS,
    ];
    if answering.contains(&category) {
        let streams =
            ["GEN_GET_ALL_STREAM", "GEN_POST_QUERY_STREAM", "SCHEMA_GET_ALL_STREAM", "SCHEMA_POST_QUERY_STREAM"];
        if category != category::INSTANCES || !streams.contains(&id) {
            names.extend(["ContentTypeResponseText", "CacheControl", "GetEncryptedData"]);
        }
    }
    let in_sandbox = [
        category::CUSTOM_APIS,
        category::SYSTEM_APIS,
        category::EVENTS,
        category::SCHEDULERS,
        category::MIGRATION_SCRIPT,
        category::PROCESS_INITIALIZER,
        category::UTILITY_CLASS,
        category::TOKEN_GENERATORS,
    ];
    if in_sandbox.contains(&category) {
        names.push("SandboxRequestTimeout");
    }
    // The API which gives tokens is public until its own settings name providers.
    let names_providers = settings
        .is_some_and(|settings| matches!(settings.get("authProviders"), Some(Bson::Array(_) | Bson::String(_))));
    if id != "GET_TOKEN" || names_providers {
        let access = settings.and_then(|settings| settings.get("apiAccessType")).filter(|access| is_truthy(access));
        if access.is_none_or(|access| to_text(access) == "TOKEN_ACCESS") {
            names.push("AuthorizationAM");
            let has_secret = asked.secret.is_some();
            let takes = |kind: &str| takes_kind(asked.generators, asked.keys, has_secret, settings, kind);
            let [db, custom, aws, azure, google] = GENERATOR_KINDS.map(takes);
            for (wanted, name) in [
                (db, "AuthorizationAMUser"),
                (aws, "AuthorizationAWS"),
                (google, "AuthorizationGoogle"),
                (azure, "AuthorizationAzure"),
                (custom, "AuthorizationCustom"),
            ] {
                if wanted {
                    names.push(name);
                }
            }
        }
    }
    names.push("NoCompressionStandard");
    names.retain(|name| !exclude.iter().any(|excluded| excluded == name));
    names.into_iter().filter_map(|name| prebuilt(app, name)).collect()
}

/// The flags of how an API is reached (`setAuthBooleanInObjFromHeaders`) : public, no access, or the tokens its
/// headers ask for.
pub fn set_auth_flags(api: &mut Document) {
    match api.get_str("apiAccessType").ok() {
        Some("IS_PUBLIC") => {
            api.insert("isPublic", true);
        }
        Some("NO_ACCESS") => {
            api.insert("noAccess", true);
        }
        _ => {
            let names: Vec<String> = api
                .get_array("headers")
                .map(|headers| {
                    headers
                        .iter()
                        .filter_map(|header| header.as_document()?.get_str("name").ok().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            let header_name = |prebuilt: &str| -> Option<String> {
                LISTS
                    .value()
                    .get_document("headers")
                    .ok()?
                    .get_document(prebuilt)
                    .ok()?
                    .get_str("name")
                    .ok()
                    .map(str::to_owned)
            };
            let flags = [
                ("AuthorizationAM", "hasAmAuth"),
                ("AuthorizationAMUser", "hasAmDBAuth"),
                ("AuthorizationAWS", "hasAwsAuth"),
                ("AuthorizationGoogle", "hasGoogleAuth"),
                ("AuthorizationAzure", "hasAzureAuth"),
                ("AuthorizationCustom", "hasCustomAuth"),
            ];
            for name in names {
                if let Some((_, flag)) =
                    flags.iter().find(|(prebuilt, _)| header_name(prebuilt).as_deref() == Some(name.as_str()))
                {
                    api.insert(*flag, true);
                }
            }
        }
    }
}

/// The text the panel puts in the documents of a new custom API (`### API **Documentation**`).
const DEFAULT_DOCS_TEXT: &str = "### API Documentation";

/// Whether the documents of an API say something : not empty, not only the text a new custom API starts with.
/// Documents are Quill ops (a list, or `{ ops }`) ; anything but text (an image, a formula) counts as written.
#[must_use]
pub fn has_written_docs(api: &Document) -> bool {
    let Some(docs) = api.get("apiDocs").filter(|docs| is_truthy(docs)) else { return false };
    let parsed = match docs {
        Bson::String(text) => match am_value::json::parse(text) {
            Ok(parsed) => parsed,
            Err(_) => return !text.trim().is_empty(),
        },
        other => other.clone(),
    };
    let ops = match &parsed {
        Bson::Array(ops) => ops.clone(),
        Bson::Document(delta) => delta.get_array("ops").cloned().unwrap_or_default(),
        _ => return true,
    };
    let mut text = String::new();
    for op in &ops {
        match op.as_document().and_then(|op| op.get("insert")) {
            Some(Bson::String(insert)) => text.push_str(insert),
            Some(_) => return true,
            None => {}
        }
    }
    let text = text.trim();
    !text.is_empty() && text != DEFAULT_DOCS_TEXT
}

/// The names of the groups the hooks of an API are in (`collectGroupNames`) : each once, `None` for none.
#[must_use]
pub fn group_names(pre: &[Bson], post: &[Bson]) -> Option<Vec<Bson>> {
    let mut names: Vec<Bson> = Vec::new();
    for hook in pre.iter().chain(post) {
        if let Some(Bson::Array(groups)) = hook.as_document().and_then(|hook| hook.get("groupNames")) {
            for group in groups {
                if !names.contains(group) {
                    names.push(group.clone());
                }
            }
        }
    }
    (!names.is_empty()).then_some(names)
}

/// The hooks of a document of hooks, each said to be of its kind (`hookType`, `GitUtils.preHooks`).
fn hooks_of(document: Option<&Arc<Document>>, field: &str, kind: &str) -> Vec<Bson> {
    let Some(Bson::Array(hooks)) = document.and_then(|document| document.get(field)) else { return Vec::new() };
    hooks
        .iter()
        .map(|hook| match hook {
            Bson::Document(hook) => {
                let mut hook = hook.clone();
                hook.insert("hookType", kind);
                Bson::Document(hook)
            }
            other => other.clone(),
        })
        .collect()
}

/// A document of hooks as a cached read of the Node.js backend gives it : with the hashes its compiled code is kept
/// under (`processObjectBeforeSettingIntoCache`).
fn with_hashes(model: crate::sites::models::Model, hooks: Option<Arc<Document>>) -> Option<Arc<Document>> {
    hooks.map(|hooks| {
        let mut hooks = Document::clone(&hooks);
        crate::sites::generic::add_hash_fields(model, &mut hooks);
        Arc::new(hooks)
    })
}

/// The one version of the code of an API of a table or a system API : its hooks.
fn code_versions(pre: Vec<Bson>, post: Vec<Bson>) -> Bson {
    Bson::Array(vec![Bson::Document(doc! {
        "version": "-1",
        "name": "Original",
        "apiCodeStr": "",
        "isActive": true,
        "preHooks": pre,
        "postHooks": post,
    })])
}

/// A description made of the template of its builder : the names put in, the headers worked out, the settings
/// read (`setting || the default of the builder`).
fn fill(app: &App, template: &Bson, names: &[(&str, &str)], asked: &Asked<'_>, settings: Option<&Document>) -> Bson {
    match template {
        Bson::String(text) => {
            let mut text = text.clone();
            for (mark, name) in names {
                text = text.replace(mark, name);
            }
            Bson::String(text)
        }
        Bson::Document(object) => {
            // `settings?.field || its default` : the default of the builder, which the mark carries.
            if let Ok(field) = object.get_str(SETTING_MARK) {
                let set = settings.and_then(|settings| settings.get(field)).filter(|value| is_truthy(value));
                return set.or_else(|| object.get("default")).cloned().unwrap_or(Bson::Undefined);
            }
            if let Ok(mark) = object.get_document(HEADERS_MARK) {
                let id = mark.get_str("id").unwrap_or_default();
                let category = mark.get_str("category").unwrap_or_default();
                let exclude: Vec<String> = mark
                    .get_array("exclude")
                    .map(|names| names.iter().filter_map(Bson::as_str).map(str::to_owned).collect())
                    .unwrap_or_default();
                return Bson::Array(headers(app, asked, id, category, &exclude, settings));
            }
            Bson::Document(
                object.iter().map(|(key, value)| (key.clone(), fill(app, value, names, asked, settings))).collect(),
            )
        }
        Bson::Array(items) => Bson::Array(items.iter().map(|item| fill(app, item, names, asked, settings)).collect()),
        other => other.clone(),
    }
}

/// The table a list of APIs is for, and the account it belongs to.
pub struct OfTable<'a> {
    /// The account.
    pub user: &'a Document,
    /// The kind of the instance (`MONGO_DB`).
    pub kind: &'a str,
    /// The name of the instance.
    pub instance: &'a str,
    /// The database, as the server calls it.
    pub database: &'a str,
    /// The table.
    pub table: &'a str,
    /// Whether the APIs which stream their answer are left out.
    pub without_streams: bool,
    /// Whether each API says the hooks of the instance, of the database and of the table which run for it
    /// (`levelHooks`) : the page of API testing shows them.
    pub level_hooks: bool,
}

/// The APIs of a table (`SupportedAPIListUtils.getList`) : the ones of its schema when it has one, then the
/// generic ones, as its kind of database has them, with their settings and hooks.
///
/// # Errors
///
/// When API Maker's own collections can not be read.
pub async fn table_apis(
    app: &App,
    of: &OfTable<'_>,
    secret: Option<&Arc<Document>>,
    keys: Option<&Document>,
) -> Result<Vec<Document>, Thrown> {
    use crate::sites::generic::cast_filter;
    use crate::sites::models::Model;
    let user_id = of.user.get("_id").cloned().unwrap_or(Bson::Null);
    let filter = doc! {
        "instanceName": of.instance,
        "databaseName": of.database,
        "collectionName": { "$in": [of.table, "__DATABASE_SETTINGS__"] },
        "user": user_id.clone(),
    };
    let settings =
        app.find(collection::INSTANCE_API_SETTINGS, cast_filter(Model::InstanceApiSettings, &filter)?).await?;
    let filter = doc! { "instanceName": of.instance, "databaseName": of.database, "collectionName": of.table, "user": user_id.clone() };
    let hooks = app.find(collection::INSTANCE_API_HOOKS, cast_filter(Model::InstanceApiHooks, &filter)?).await?;
    let by_id = |documents: &[Arc<Document>], id: &str| {
        documents.iter().rev().find(|document| document.get_str("apiId").ok() == Some(id)).cloned()
    };

    let plain_name = of.instance;
    let filter = doc! {
        "instanceName": plain_name,
        "databaseName": { "$regex": format!("^({})$", of.database), "$options": "i" },
        "collectionName": of.table,
        "user": user_id.clone(),
    };
    // A schema which can not be looked for is no schema.
    let schema = match cast_filter(Model::Schemas, &filter) {
        Ok(filter) => app.find_one(collection::SCHEMAS, filter).await.ok().flatten(),
        Err(_) => None,
    };

    const MONGO: [&str; 17] = [
        "GET_ALL",
        "GET_ALL_STREAM",
        "GET_BY_ID",
        "POST_BULK_INSERT",
        "MASTER_SAVE",
        "ARRAY_OPERATIONS",
        "PUT_UPDATE_BY_ID",
        "UPDATE_MANY",
        "PUT_REPLACE_BY_ID",
        "DEL_DELETE_BY_ID",
        "POST_QUERY",
        "POST_QUERY_STREAM",
        "POST_QUERY_DELETE",
        "POST_AGGREGATE",
        "POST_COUNT",
        "GET_DISTINCT",
        "POST_DISTINCT_QUERY",
    ];
    const SQL: [&str; 14] = [
        "GET_ALL",
        "GET_ALL_STREAM",
        "GET_BY_ID",
        "POST_BULK_INSERT",
        "MASTER_SAVE",
        "PUT_UPDATE_BY_ID",
        "UPDATE_MANY",
        "DEL_DELETE_BY_ID",
        "POST_QUERY",
        "POST_QUERY_STREAM",
        "POST_QUERY_DELETE",
        "POST_COUNT",
        "GET_DISTINCT",
        "POST_DISTINCT_QUERY",
    ];
    let kinds: &[&str] = match of.kind {
        "MONGO_DB" => &MONGO,
        "MYSQL_DB" | "POSTGRE_SQL_DB" | "MARIA_DB" => &SQL,
        _ => &[],
    };
    let mut ids: Vec<String> = Vec::new();
    for prefix in ["SCHEMA", "GEN"] {
        if prefix == "SCHEMA" && schema.is_none() {
            continue;
        }
        for kind in kinds {
            if of.without_streams && kind.contains("STREAM") {
                continue;
            }
            ids.push(format!("{prefix}_{kind}"));
        }
    }

    let level_hooks = if of.level_hooks { Some(level_hooks_of(app, of, &user_id, plain_name).await?) } else { None };
    let table_settings = by_id(&settings, "__COLLECTION_SETTINGS__");
    let database_settings = by_id(&settings, "__DATABASE_SETTINGS__");
    let primary_key = schema
        .as_ref()
        .and_then(|schema| schema.get_document("calculated").ok())
        .and_then(|calculated| calculated.get("primaryKey"))
        .cloned();
    let generators = generators_of(app, None, secret).await?;
    let names = [("\u{0}instance", of.instance), ("\u{0}database", of.database), ("\u{0}collection", of.table)];
    let templates = LISTS.value().get_document("tables").cloned().unwrap_or_default();
    let mut apis = Vec::with_capacity(ids.len());
    for id in ids {
        let Some(template) = templates.get(&id) else { continue };
        let own = by_id(&settings, &id);
        let merged = crate::instance::context::merge_settings(
            own.as_deref(),
            table_settings.as_deref(),
            database_settings.as_deref(),
        );
        // The generators are the ones of the account of the settings, the merged ones have it when any has.
        let generators = match merged.get("user").filter(|user| is_truthy(user)) {
            Some(_) => generators_of(app, Some(&merged), secret).await?,
            None => Arc::clone(&generators),
        };
        let asked = Asked { secret, keys, generators: &generators };
        let Bson::Document(mut api) = fill(app, template, &names, &asked, Some(&merged)) else { continue };
        if let Some(key) = &primary_key {
            api.insert("schemaPrimaryKey", key.clone());
        }
        let hook = with_hashes(Model::InstanceApiHooks, by_id(&hooks, &id));
        let pre = hooks_of(hook.as_ref(), "preHooks", "pre-hooks");
        let post = hooks_of(hook.as_ref(), "postHooks", "post-hooks");
        let groups = group_names(&pre, &post);
        api.insert("instanceName", of.instance);
        api.insert("databaseName", of.database);
        api.insert("collectionName", of.table);
        api.insert("instanceApiName", id.as_str());
        api.insert("_id", format!("{}:{}:{}:{id}", of.instance, of.database, of.table));
        api.insert("collectionId", format!("{}:{}:{}", of.instance, of.database, of.table));
        api.insert("codeVersions", code_versions(pre, post));
        api.insert("instanceApiSettings", own.as_ref().and_then(|own| own.get("_id")).cloned().unwrap_or(Bson::Null));
        let guid = hook.as_ref().and_then(|hook| hook.get("guid")).cloned().unwrap_or(Bson::Null);
        api.insert("instanceApiHooksGuid", guid.clone());
        api.insert("guid", guid);
        api.insert("groupNames", groups.map_or(Bson::Undefined, Bson::Array));
        if let Some(level_hooks) = &level_hooks {
            api.insert("levelHooks", level_hooks.clone());
        }
        apis.push(api);
    }
    Ok(apis)
}

/// The hooks of the instance, of the database and of the table which run for every API of a table (`levelHooks`),
/// in the order they run : before an API the ones of the instance, of the database and of the table, then its own;
/// after it its own, then the ones of the table, of the database and of the instance. They are found as a request
/// finds them (the rows which are active, the instance by its name, the table with its schema). Each
/// says its level (`INSTANCE`, `DATABASE`, `COLLECTION`), the row it is kept in (`documentId`, `guid`) and what the
/// list of the hooks of its level shows of it, never its code : the page of API testing shows them next to the hooks
/// of the API.
async fn level_hooks_of(app: &App, of: &OfTable<'_>, user_id: &Bson, instance: &str) -> Result<Document, Thrown> {
    use crate::sites::generic::cast_filter;
    use crate::sites::models::Model;
    let levels = [
        ("INSTANCE", Model::InstanceHooks, collection::INSTANCE_HOOKS, doc! { "instanceName": instance }),
        (
            "DATABASE",
            Model::DatabaseHooks,
            collection::DATABASE_HOOKS,
            doc! { "instanceName": instance, "databaseName": of.database },
        ),
        (
            "COLLECTION",
            Model::CollectionHooks,
            collection::COLLECTION_HOOKS,
            doc! { "instanceName": instance, "databaseName": of.database, "collectionName": of.table },
        ),
    ];
    let mut pre: Vec<Bson> = Vec::new();
    let mut post_of_levels: Vec<Vec<Bson>> = Vec::new();
    for (level, model, table, mut filter) in levels {
        filter.insert("user", user_id.clone());
        filter.insert("active", true);
        let Some(row) = app.find_one(table, cast_filter(model, &filter)?).await? else { continue };
        let shown = |hook: &Bson| -> Option<Bson> {
            let hook = hook.as_document()?;
            let mut out = doc! { "level": level };
            for key in ["_id", "name", "isActive", "runOnNativeProcess", "groupNames", "codeLanguage", "codeRuntime"] {
                if let Some(value) = hook.get(key) {
                    out.insert(key, crate::git::write::lean(value.clone()));
                }
            }
            out.insert("documentId", row.get("_id").cloned().map_or(Bson::Null, crate::git::write::lean));
            out.insert("guid", row.get("guid").cloned().unwrap_or(Bson::Null));
            Some(Bson::Document(out))
        };
        let of_list =
            |key: &str| row.get_array(key).map(|hooks| hooks.iter().filter_map(shown).collect()).unwrap_or_default();
        pre.extend(of_list("preHooks"));
        post_of_levels.push(of_list("postHooks"));
    }
    let post: Vec<Bson> = post_of_levels.into_iter().rev().flatten().collect();
    Ok(doc! { "preHooks": pre, "postHooks": post })
}

/// The system APIs of an account (`SupportedSystemAPIListUtils.getList`), the hidden ones too when asked, with
/// their settings and hooks.
///
/// # Errors
///
/// When API Maker's own collections can not be read.
pub async fn system_apis(
    app: &App,
    user: &Document,
    secret: Option<&Arc<Document>>,
    keys: Option<&Document>,
    hidden_too: bool,
) -> Result<Vec<Document>, Thrown> {
    let user_id = user.get("_id").cloned().unwrap_or(Bson::Null);
    let api_path = user.get("apiPath").map_or_else(|| "undefined".to_owned(), to_text);
    let filter = crate::sites::generic::cast_filter(
        crate::sites::models::Model::SystemApiSettings,
        &doc! { "user": user_id.clone() },
    )?;
    let settings = app.find(collection::SYSTEM_API_SETTINGS, filter).await?;
    let filter =
        crate::sites::generic::cast_filter(crate::sites::models::Model::SystemApiHooks, &doc! { "user": user_id })?;
    let hooks = app.find(collection::SYSTEM_API_HOOKS, filter).await?;
    let by_id = |documents: &[Arc<Document>], id: &str| {
        documents.iter().rev().find(|document| document.get_str("apiId").ok() == Some(id)).cloned()
    };
    let generators = generators_of(app, None, secret).await?;
    let names = [("\u{0}apiPath", api_path.as_str())];
    let templates = LISTS.value().get_array("systemApis").cloned().unwrap_or_default();
    let mut apis = Vec::with_capacity(templates.len());
    for template in &templates {
        let id = template.as_document().and_then(|template| template.get_str("id").ok()).unwrap_or_default().to_owned();
        if id == "EXECUTE_PLAIN_QUERY" && !hidden_too {
            continue;
        }
        let own = by_id(&settings, &id);
        let generators = match own.as_ref().and_then(|own| own.get("user")).filter(|user| is_truthy(user)) {
            Some(_) => generators_of(app, own.as_deref(), secret).await?,
            None => Arc::clone(&generators),
        };
        let asked = Asked { secret, keys, generators: &generators };
        let Bson::Document(mut api) = fill(app, template, &names, &asked, own.as_deref()) else { continue };
        let hook = with_hashes(crate::sites::models::Model::SystemApiHooks, by_id(&hooks, &id));
        let pre = hooks_of(hook.as_ref(), "preHooks", "pre-hooks");
        let post = hooks_of(hook.as_ref(), "postHooks", "post-hooks");
        let groups = group_names(&pre, &post);
        api.insert("_id", id.as_str());
        api.insert("systemApiId", id.as_str());
        api.insert("systemApiName", id.as_str());
        api.insert("codeVersions", code_versions(pre, post));
        api.insert("systemApiSettings", own.as_ref().and_then(|own| own.get("_id")).cloned().unwrap_or(Bson::Null));
        api.insert("systemApiHooks", hook.as_ref().and_then(|hook| hook.get("_id")).cloned().unwrap_or(Bson::Null));
        api.insert("guid", hook.as_ref().and_then(|hook| hook.get("guid")).cloned().unwrap_or(Bson::Null));
        api.insert("groupNames", groups.map_or(Bson::Undefined, Bson::Array));
        apis.push(api);
    }
    Ok(apis)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_templates_of_the_node_backend_are_there() {
        let lists = LISTS.value();
        let tables = lists.get_document("tables").expect("tables");
        assert_eq!(tables.len(), 34);
        assert_eq!(lists.get_array("systemApis").expect("system APIs").len(), 22);
        assert!(lists.get_document("headers").expect("headers").contains_key("AuthorizationAMUser"));
    }

    #[test]
    fn groups_are_named_once_in_their_order() {
        let pre = [bson::bson!({ "groupNames": ["a", "b"] }), bson::bson!({})];
        let post = [bson::bson!({ "groupNames": ["b", "c"] })];
        assert_eq!(group_names(&pre, &post), Some(vec![Bson::from("a"), Bson::from("b"), Bson::from("c")]));
        assert_eq!(group_names(&[], &[]), None);
    }

    #[test]
    fn default_or_empty_docs_are_not_written() {
        let of = |docs: &str| has_written_docs(&doc! { "apiDocs": docs });
        let default =
            r####"[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\n"}]"####;
        assert!(!of(default));
        assert!(!of(&format!(r#"{{"ops":{default}}}"#)));
        assert!(!of(""));
        assert!(!of("{}"));
        assert!(!of(r#"[{"insert":"\n"}]"#));
        assert!(!has_written_docs(&doc! {}));
        assert!(of(r####"[{"insert":"### API Documentation\nReturns the orders.\n"}]"####));
        assert!(of(r#"[{"insert":{"image":"a.png"}},{"insert":"\n"}]"#));
        assert!(of("plain notes"));
    }

    /// The hooks of the instance, of the database and of the table run for every API of the table : each API says
    /// them (`levelHooks`), in the order they run, so the page of API testing shows them next to the hooks of the API.
    #[tokio::test]
    async fn every_api_of_a_table_says_the_hooks_which_run_for_it() {
        let Some((app, _root)) = crate::testing::installation("api_docs_level_hooks").await else { return };
        let user = bson::oid::ObjectId::new();
        let db = app.meta.database();
        db.collection::<Document>(collection::INSTANCES)
            .insert_one(doc! { "name": "mongodb", "type": "MONGO_DB", "user": user, "active": true })
            .await
            .expect("an instance");
        let hook = |name: &str, active: bool| {
            doc! { "_id": bson::oid::ObjectId::new(), "name": name, "hookCode": format!("// {name}"), "hookCodeJS": "x", "isActive": active }
        };
        let rows = [
            (
                collection::INSTANCE_HOOKS,
                doc! { "instanceName": "mongodb", "active": true, "guid": "g1", "preHooks": [hook("instance before", true)], "postHooks": [hook("instance after", true)] },
            ),
            (
                collection::DATABASE_HOOKS,
                doc! { "instanceName": "mongodb", "databaseName": "shop", "active": true, "guid": "g2", "preHooks": [hook("database before", false)], "postHooks": [hook("database after", true)] },
            ),
            (
                collection::COLLECTION_HOOKS,
                doc! { "instanceName": "mongodb", "databaseName": "shop", "collectionName": "orders", "active": true, "guid": "g3", "preHooks": [hook("table before", true), hook("table before too", true)], "postHooks": [hook("table after", true)] },
            ),
            // Of another table, of a row which is switched off : they do not run for orders.
            (
                collection::COLLECTION_HOOKS,
                doc! { "instanceName": "mongodb", "databaseName": "shop", "collectionName": "customers", "active": true, "guid": "g4", "preHooks": [hook("of customers", true)] },
            ),
            (
                collection::DATABASE_HOOKS,
                doc! { "instanceName": "mongodb", "databaseName": "crm", "active": true, "guid": "g5", "preHooks": [hook("of crm", true)] },
            ),
            (
                collection::INSTANCE_API_HOOKS,
                doc! { "instanceName": "mongodb", "databaseName": "shop", "collectionName": "orders", "apiId": "GEN_GET_ALL", "active": true, "guid": "g6", "preHooks": [hook("of the API", true)] },
            ),
        ];
        for (table, mut row) in rows {
            row.insert("user", user);
            db.collection::<Document>(table).insert_one(row).await.expect("the hooks");
        }
        let account = doc! { "_id": user, "apiPath": "shop" };
        let of = |level_hooks: bool| OfTable {
            user: &account,
            kind: "MONGO_DB",
            instance: "mongodb",
            database: "shop",
            table: "orders",
            without_streams: false,
            level_hooks,
        };
        let apis = table_apis(&app, &of(true), None, None).await.expect("the APIs");
        let get_all =
            apis.iter().find(|api| api.get_str("instanceApiName").ok() == Some("GEN_GET_ALL")).expect("get all");
        let level_hooks = get_all.get_document("levelHooks").expect("the hooks of the levels");
        let shown = |list: &str| -> Vec<(String, String, bool)> {
            level_hooks
                .get_array(list)
                .expect("a list")
                .iter()
                .filter_map(Bson::as_document)
                .map(|hook| {
                    assert!(
                        hook.get("hookCode").is_none() && hook.get("hookCodeJS").is_none(),
                        "never the code : {hook}"
                    );
                    assert!(hook.get_str("documentId").is_ok() && hook.get_str("_id").is_ok(), "{hook}");
                    (
                        hook.get_str("level").unwrap_or_default().to_owned(),
                        hook.get_str("name").unwrap_or_default().to_owned(),
                        hook.get_bool("isActive").unwrap_or_default(),
                    )
                })
                .collect()
        };
        let owned = |level: &str, name: &str, active: bool| (level.to_owned(), name.to_owned(), active);
        assert_eq!(
            shown("preHooks"),
            [
                owned("INSTANCE", "instance before", true),
                owned("DATABASE", "database before", false),
                owned("COLLECTION", "table before", true),
                owned("COLLECTION", "table before too", true),
            ],
            "before the API : the instance, the database, the table, each list in its order"
        );
        assert_eq!(
            shown("postHooks"),
            [
                owned("COLLECTION", "table after", true),
                owned("DATABASE", "database after", true),
                owned("INSTANCE", "instance after", true)
            ],
            "after it the other way round"
        );
        // The hooks of the API itself are its own, as before.
        let own = get_all.get_array("codeVersions").expect("the versions")[0].as_document().expect("a version").clone();
        assert_eq!(own.get_array("preHooks").map(Vec::len).ok(), Some(1));
        // Every API of the table says the same; a list which does not ask for them does not get them.
        assert!(apis.iter().all(|api| api.get_document("levelHooks").ok() == Some(level_hooks)));
        let without = table_apis(&app, &of(false), None, None).await.expect("the APIs");
        assert!(without.iter().all(|api| api.get("levelHooks").is_none()));
        crate::testing::drop_database(&app).await;
    }
}
