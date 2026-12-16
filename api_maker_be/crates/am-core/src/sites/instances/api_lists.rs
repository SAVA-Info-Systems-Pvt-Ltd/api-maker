//! The lists of APIs of the instances pages (`getSupportedAPIList`, `getSystemAPIArr`) : the APIs of tables, and
//! the system APIs of an account, as the admin panel shows them and tries them.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use super::{account, active_instance, errors_of, id_of, js_error};
use crate::app::{App, collection};
use crate::error::Thrown;
use crate::request::ApiRequest;
use crate::sites::api_docs::{OfTable, has_written_docs, set_auth_flags, system_apis, table_apis};

/// The default secret of an account (`getDefaultSecretOfUser`).
pub(crate) async fn default_secret(app: &App, user: &Bson) -> Result<Option<Arc<Document>>, Thrown> {
    let filter = crate::sites::generic::cast_filter(
        crate::sites::models::Model::Secrets,
        &doc! { "isDefault": true, "active": true, "user": user.clone() },
    )?;
    app.find_one(collection::SECRETS, filter).await
}

/// The keys of a secret, when there is one : what can not be read is the error of the list.
pub(crate) fn keys_of(app: &App, secret: Option<&Arc<Document>>) -> Result<Option<Document>, Thrown> {
    let Some(secret) = secret else { return Ok(None) };
    let keys = app.keys_of_secret(secret)?;
    Ok(keys.as_ref().as_ref().ok().cloned())
}

/// `POST /:apiPath/instance-api-list` (`getSupportedAPIList`) : the APIs of the tables of the body.
pub(super) async fn instance_apis(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let user = app.account_of_path(api_path).await?;
    let Bson::Array(tables) = &request.body else { return Err(js_error("TypeError", "collections is not iterable")) };
    let mut apis: Vec<Document> = Vec::new();
    let mut failed: Option<Thrown> = None;
    for table in tables {
        let table = table.as_document().cloned().unwrap_or_default();
        let Some(user) = &user else {
            return Err(js_error("TypeError", "Cannot read properties of null (reading '_id')"));
        };
        let name = table.get("instanceName").cloned().unwrap_or(Bson::Undefined);
        let Some(instance) = active_instance(app, &name, id_of(user)?).await? else {
            let shown = table.get("instanceName").map_or_else(|| "undefined".to_owned(), to_text);
            return Err(Thrown::exception(format!("Unable to find instance with name [{shown}].")));
        };
        let owner = instance.get("user").cloned().unwrap_or(Bson::Null);
        let filter = crate::sites::generic::cast_filter(crate::sites::models::Model::Users, &doc! { "_id": owner })?;
        let Some(admin) = app.find_one(collection::USERS, filter).await? else {
            return Err(js_error("TypeError", "Cannot read properties of null (reading '_id')"));
        };
        let secret = default_secret(app, admin.get("_id").unwrap_or(&Bson::Null)).await?;
        let database = table.get("databaseName").map_or_else(|| "undefined".to_owned(), to_text);
        let instance_name = instance.get_str("name").unwrap_or_default().to_owned();
        let listed = async {
            let keys = keys_of(app, secret.as_ref())?;
            let of = OfTable {
                user: &admin,
                kind: instance.get_str("type").unwrap_or_default(),
                instance: &instance_name,
                database: &database,
                table: &table.get("name").map_or_else(|| "undefined".to_owned(), to_text),
                without_streams: table.get("removeStreamApisInResponse").is_some_and(is_truthy),
                level_hooks: true,
            };
            table_apis(app, &of, secret.as_ref(), keys.as_ref()).await
        };
        match listed.await {
            Ok(found) => apis.extend(found),
            Err(thrown) => {
                failed = Some(thrown);
                break;
            }
        }
    }
    if let Some(thrown) = failed {
        return Err(Thrown::Errors(errors_of(thrown)));
    }
    for api in &mut apis {
        set_auth_flags(api);
    }
    Ok(Bson::Array(apis.into_iter().map(Bson::Document).collect()))
}

/// `POST /:apiPath/system-api-list` (`getSystemAPIArr`) : the system APIs of an account, the hidden ones too
/// with `gh`.
pub(super) async fn system_api_list(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let user = account(app, api_path, "_id").await?;
    let secret = default_secret(app, user.get("_id").unwrap_or(&Bson::Null)).await?;
    let listed = async {
        let hidden_too = match &request.body {
            Bson::Document(body) => body.get("gh").is_some_and(is_truthy),
            Bson::Null => return Err(js_error("TypeError", "Cannot read properties of null (reading 'gh')")),
            Bson::Undefined => return Err(js_error("TypeError", "Cannot read properties of undefined (reading 'gh')")),
            _ => false,
        };
        let keys = keys_of(app, secret.as_ref())?;
        let mut apis = system_apis(app, &user, secret.as_ref(), keys.as_ref(), hidden_too).await?;
        for api in &mut apis {
            set_auth_flags(api);
        }
        Ok(Bson::Array(apis.into_iter().map(Bson::Document).collect()))
    };
    listed.await.map_err(|thrown| Thrown::Errors(errors_of(thrown)))
}

// ───────────────────────────── the lists of code the API testing page tries ─────────────────────────────

/// A document as a cached read of the Node.js backend gives it : with the hashes its compiled code is kept under.
fn hashed(model: crate::sites::models::Model, document: &Document) -> Document {
    let mut document = document.clone();
    crate::sites::generic::add_hash_fields(model, &mut document);
    document
}

/// The account a list page names by its path, as those pages read it (`findOneCacheOriginal(Users, { apiPath })`).
pub(super) async fn account_of_path(app: &App, api_path: &str) -> Result<Option<Arc<Document>>, Thrown> {
    app.person_of_path(api_path).await
}

/// The id of the account of a list : what reading it on nothing throws.
fn user_id(user: Option<&Arc<Document>>) -> Result<Bson, Thrown> {
    match user {
        Some(user) => Ok(user.get("_id").cloned().unwrap_or(Bson::Undefined)),
        None => Err(js_error("TypeError", "Cannot read properties of null (reading '_id')")),
    }
}

/// The path of an account in the addresses of its APIs (`getUserPath`) : the one of an administrator or a
/// developer, `undefined` for anyone else.
fn user_path(user: Option<&Arc<Document>>) -> String {
    let Some(user) = user else { return String::new() };
    match user.get_str("userType").ok() {
        Some("ADMIN" | "DEVELOPER") => user.get("apiPath").map_or_else(|| "undefined".to_owned(), to_text),
        _ => "undefined".to_owned(),
    }
}

/// `${value}` of JavaScript.
fn text_of(value: Option<&Bson>) -> String {
    value.map_or_else(|| "undefined".to_owned(), to_text)
}

/// `value || otherwise` of JavaScript.
fn or(value: Option<&Bson>, otherwise: Bson) -> Bson {
    value.filter(|value| is_truthy(value)).cloned().unwrap_or(otherwise)
}

/// A value of a document, `undefined` (not written) when it is not there.
fn field(document: &Document, name: &str) -> Bson {
    document.get(name).cloned().unwrap_or(Bson::Undefined)
}

/// The header of the timeout of the sandbox with a value of its own.
fn timeout_header(app: &App, value: Bson) -> Bson {
    match crate::sites::api_docs::prebuilt(app, "SandboxRequestTimeout") {
        Some(Bson::Document(mut header)) => {
            header.insert("value", value);
            Bson::Document(header)
        }
        other => other.unwrap_or(Bson::Null),
    }
}

/// `((minutes || 0) * 60 * 1000) || sandboxReqTimeout`
fn minutes_or_default(app: &App, minutes: Option<&Bson>) -> Bson {
    let minutes = minutes.and_then(am_value::js::value::as_number).filter(|minutes| !minutes.is_nan()).unwrap_or(0.0);
    let millis = minutes * 60.0 * 1000.0;
    if millis != 0.0 && !millis.is_nan() {
        return am_value::json5::number_value(millis);
    }
    #[expect(clippy::cast_precision_loss, reason = "a JavaScript number is a double")]
    am_value::json5::number_value(app.settings.am.sandbox.sandbox_req_timeout as f64)
}

/// The milliseconds the code of an item is given when it runs by itself ([`crate::code::Timed`]) : what it is tried
/// with on the page of the tests of the APIs is what it runs with.
fn timeout_of_item(app: &App, kind: crate::code::Timed, item: &Document) -> Bson {
    #[expect(clippy::cast_precision_loss, reason = "a JavaScript number is a double")]
    am_value::json5::number_value(kind.timeout_ms(app, item) as f64)
}

/// The fields every code of the list is tried with (`ISupportedAPI`), in the order Node.js writes them.
fn tried(api: &mut Document) {
    api.insert("reqBodyFormData", Bson::Array(Vec::new()));
    api.insert("autoAddReqBodyFormData", true);
    api.insert("requestBodyTypeSupported", vec![Bson::from("JSON"), Bson::from("FORM_DATA")]);
    api.insert("categoryRedis", "GET_DATA");
}

/// How a custom API asks for its list (`EApiListResponseFor`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResponseFor {
    Grid,
    Dropdown,
    Testing,
    Full,
}

/// What a list of custom APIs reads of each (`getCustomApiListSelect`).
fn custom_api_select(response_for: ResponseFor) -> Document {
    let hook = |prefix: &str| -> Document {
        [
            "_id",
            "name",
            "hookCode",
            "hookCodeJS",
            "isActive",
            "runOnNativeProcess",
            "groupNames",
            "codeLanguage",
            "codeRuntime",
        ]
        .iter()
        .map(|name| (format!("{prefix}.{name}"), Bson::Int32(1)))
        .collect()
    };
    let common = || -> Document {
        let mut select = Document::new();
        for name in [
            "guid",
            "name",
            "user",
            "path",
            "apiAccessType",
            "enableCaching",
            "acceptOnlyEncryptedData",
            "authProviders",
            "requestMethod",
            "reqBodySchema",
            "fileUpload",
            "reqQueryParametersSchema",
            "apiDocs",
            "runOnNativeProcess",
            "separateSandboxSettings",
            "customApiTimeoutInSeconds",
            "createdAt",
            "updatedAt",
            // The language and the runtime of the code : what tries it tries it in them.
            "codeLanguage",
            "codeRuntime",
        ] {
            select.insert(name, 1);
        }
        select
    };
    match response_for {
        ResponseFor::Dropdown => doc! { "guid": 1, "name": 1 },
        ResponseFor::Grid => {
            let mut select = Document::new();
            for name in [
                "guid",
                "name",
                "user",
                "path",
                "apiAccessType",
                "enableCaching",
                "acceptOnlyEncryptedData",
                "authProviders",
                "requestMethod",
                "reqBodySchema",
                "reqQueryParametersSchema",
                "fileUpload.enable",
                "apiDocs",
                "runOnNativeProcess",
                "separateSandboxSettings.enableSeparateSandboxForThis",
                "customApiTimeoutInSeconds",
                "createdAt",
                "updatedAt",
                "versions.name",
                "versions.version",
                "versions.isActive",
                "versions.preHooks.name",
                "versions.postHooks.name",
                "codeLanguage",
                "codeRuntime",
            ] {
                select.insert(name, 1);
            }
            select
        }
        ResponseFor::Testing => {
            let mut select = common();
            select.insert("functionCode", 1);
            for name in ["_id", "version", "name", "apiCodeStr", "isActive"] {
                select.insert(format!("versions.{name}"), 1);
            }
            select.extend(hook("versions.preHooks"));
            select.extend(hook("versions.postHooks"));
            select
        }
        ResponseFor::Full => {
            let mut select = common();
            select.insert("functionCode", 1);
            select.insert("versions", 1);
            select
        }
    }
}

/// `POST /functions/:apiPath/custom-api-list-arr` (`getFunctionsAsAPI`) : the custom APIs of an account as the
/// pages which list and try them want them (`responseFor` of the body).
pub(super) async fn custom_api_list(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let asked = match &request.body {
        Bson::Document(body) => body.get("responseFor").map(to_text),
        _ => None,
    };
    let response_for = match asked.as_deref() {
        Some("FE_GRID") => ResponseFor::Grid,
        Some("FE_DROPDOWN") => ResponseFor::Dropdown,
        Some("FE_TESTING") => ResponseFor::Testing,
        _ => ResponseFor::Full,
    };
    custom_apis(app, api_path, response_for).await
}

/// `APISchemaUtils.getCustomAPIList` : the custom APIs of the account of a path, as a kind of page wants them.
pub(crate) async fn custom_apis(app: &App, api_path: &str, response_for: ResponseFor) -> Result<Bson, Thrown> {
    let user = account_of_path(app, api_path).await?;
    let user_base = user_path(user.as_ref());
    let filter = doc! { "user": user_id(user.as_ref())?, "active": true };
    let filter = crate::sites::generic::cast_filter(crate::sites::models::Model::CustomApis, &filter)?;
    let apis = app.find_projected(collection::CUSTOM_APIS, filter, custom_api_select(response_for)).await?;
    let apis: Vec<Document> = apis.iter().map(|api| hashed(crate::sites::models::Model::CustomApis, api)).collect();
    let mut listed = Vec::with_capacity(apis.len());
    if response_for == ResponseFor::Dropdown {
        for api in &apis {
            let id = field(api, "_id");
            listed.push(Bson::Document(doc! {
                "_id": id.clone(), "guid": field(api, "guid"), "id": id.clone(), "name": text_of(api.get("name")),
                "customApiId": id, "customApiName": field(api, "name"),
            }));
        }
        return Ok(Bson::Array(listed));
    }
    let secret =
        default_secret(app, user.as_ref().and_then(|user| user.get("_id")).unwrap_or(&Bson::Undefined)).await?;
    let keys = keys_of(app, secret.as_ref())?;
    let defaults = crate::sites::api_docs::defaults();
    for api in &apis {
        let path = match api.get("path") {
            Some(Bson::String(path)) => path.strip_prefix('/').unwrap_or(path).to_owned(),
            _ => return Err(js_error("TypeError", "Cannot read properties of undefined (reading 'startsWith')")),
        };
        let id = field(api, "_id");
        let generators = crate::sites::api_docs::generators_of(app, Some(api), secret.as_ref()).await?;
        let asked =
            crate::sites::api_docs::Asked { secret: secret.as_ref(), keys: keys.as_ref(), generators: &generators };
        let mut headers = crate::sites::api_docs::headers(
            app,
            &asked,
            &to_text(&id),
            crate::sites::api_docs::category::CUSTOM_APIS,
            &[],
            Some(api),
        );
        if let Some(seconds) = api.get("customApiTimeoutInSeconds").filter(|seconds| is_truthy(seconds)) {
            let millis = am_value::js::value::as_number(seconds).unwrap_or(f64::NAN) * 1000.0;
            for header in &mut headers {
                if let Bson::Document(header) = header
                    && header.get_str("name").ok() == Some(crate::consts::header::SANDBOX_TIMEOUT)
                {
                    header.insert("value", am_value::json5::number_value(millis));
                }
            }
        }
        // The flags of how the API is reached, from its headers (`setAuthBooleanInObjFromHeaders`).
        let mut flags = doc! { "apiAccessType": field(api, "apiAccessType"), "headers": headers.clone() };
        set_auth_flags(&mut flags);
        let flag = |name: &str| flags.get(name).cloned().unwrap_or(Bson::Undefined);
        let versions: Vec<&Document> = api
            .get_array("versions")
            .map(|versions| versions.iter().filter_map(Bson::as_document).collect())
            .unwrap_or_default();
        let active = versions.iter().find(|version| version.get("isActive").is_some_and(is_truthy));
        let count_of = |kind: &str| -> i32 {
            active
                .and_then(|version| version.get_array(kind).ok())
                .map_or(0, |hooks| i32::try_from(hooks.len()).unwrap_or(i32::MAX))
        };
        let active_name = active.map_or(Bson::Undefined, |version| or(version.get("name"), field(version, "version")));
        let has_upload = am_value::js::value::get_path(&Bson::Document(Document::clone(api)), "fileUpload.enable")
            .is_some_and(is_truthy);
        let separate = am_value::js::value::get_path(
            &Bson::Document(Document::clone(api)),
            "separateSandboxSettings.enableSeparateSandboxForThis",
        )
        .cloned()
        .unwrap_or(Bson::Undefined);
        let access = or(api.get("apiAccessType"), defaults.get("apiAccessType").cloned().unwrap_or(Bson::Undefined));
        let caching = or(api.get("enableCaching"), defaults.get("enableCaching").cloned().unwrap_or(Bson::Undefined));
        let encrypted = or(
            api.get("acceptOnlyEncryptedData"),
            defaults.get("acceptOnlyEncryptedData").cloned().unwrap_or(Bson::Undefined),
        );
        let method = or(api.get("requestMethod"), Bson::from("POST"));
        if response_for == ResponseFor::Grid {
            let mut entry = doc! {
                "_id": id.clone(), "guid": field(api, "guid"), "id": id.clone(), "name": text_of(api.get("name")),
                "path": format!("/{path}"), "customApiId": id.clone(), "customApiName": field(api, "name"),
                "requestMethod": method, "apiAccessType": access, "enableCaching": caching,
                "acceptOnlyEncryptedData": encrypted, "runOnNativeProcess": field(api, "runOnNativeProcess"),
                // The language and the runtime of the code : the grid shows them, with their logos.
                "codeLanguage": field(api, "codeLanguage"), "codeRuntime": field(api, "codeRuntime"),
            };
            entry.extend(doc! {
                "hasAmAuth": flag("hasAmAuth"), "isPublic": flag("isPublic"), "noAccess": flag("noAccess"),
                "hasAmDBAuth": flag("hasAmDBAuth"), "hasAwsAuth": flag("hasAwsAuth"), "hasAzureAuth": flag("hasAzureAuth"),
                "hasGoogleAuth": flag("hasGoogleAuth"),
                "hasReqBodySchema": api.get("reqBodySchema").is_some_and(is_truthy),
                "hasReqQueryParametersSchema": api.get("reqQueryParametersSchema").is_some_and(is_truthy),
                "hasSeparateSandboxSettings": separate,
            });
            entry.extend(doc! {
                "customApiTimeoutInSeconds": field(api, "customApiTimeoutInSeconds"),
                "versionCount": i32::try_from(versions.len()).unwrap_or(i32::MAX), "activeVersionName": active_name,
                "preHookCount": count_of("preHooks"), "postHookCount": count_of("postHooks"),
                "hasFileUpload": has_upload, "hasApiDocs": has_written_docs(api),
                "createdAt": field(api, "createdAt"), "updatedAt": field(api, "updatedAt"),
            });
            listed.push(Bson::Document(entry));
            continue;
        }
        let all_versions: Vec<Bson> = api.get_array("versions").cloned().unwrap_or_default();
        let hooks_of = |kind: &str| -> Vec<Bson> {
            versions.iter().flat_map(|version| version.get_array(kind).cloned().unwrap_or_default()).collect()
        };
        let groups = crate::sites::api_docs::group_names(&hooks_of("preHooks"), &hooks_of("postHooks"));
        let mut entry = doc! {
            "_id": id.clone(), "guid": field(api, "guid"), "id": id.clone(), "name": text_of(api.get("name")),
            "url": format!("/custom-api/{user_base}/{path}"), "path": format!("/{path}"),
            "customApiId": id.clone(), "customApiName": field(api, "name"), "requestMethod": method,
            "apiAccessType": access, "enableCaching": caching, "acceptOnlyEncryptedData": encrypted,
        };
        tried(&mut entry);
        entry.extend(doc! {
            "codeVersions": all_versions, "code": field(api, "functionCode"),
            "codeLanguage": field(api, "codeLanguage"), "codeRuntime": field(api, "codeRuntime"),
            "runOnNativeProcess": field(api, "runOnNativeProcess"), "reqBodySchema": field(api, "reqBodySchema"),
            "reqQueryParametersSchema": field(api, "reqQueryParametersSchema"),
            "headers": headers, "params": [], "queryParams": [], "isHavingBody": true, "autoAddHeaders": true,
            "autoAddParams": false, "autoAddQueryParams": true, "isHavingCode": false, "apiDocs": field(api, "apiDocs"),
        });
        entry.extend(doc! {
            "hasAmAuth": flag("hasAmAuth"), "isPublic": flag("isPublic"), "noAccess": flag("noAccess"),
            "hasAmDBAuth": flag("hasAmDBAuth"), "hasAwsAuth": flag("hasAwsAuth"), "hasAzureAuth": flag("hasAzureAuth"),
            "hasGoogleAuth": flag("hasGoogleAuth"), "fileUpload": field(api, "fileUpload"),
            "separateSandboxSettings": field(api, "separateSandboxSettings"),
            "hasReqBodySchema": api.get("reqBodySchema").is_some_and(is_truthy),
            "hasReqQueryParametersSchema": api.get("reqQueryParametersSchema").is_some_and(is_truthy),
            "hasSeparateSandboxSettings": separate,
        });
        entry.extend(doc! {
            "customApiTimeoutInSeconds": field(api, "customApiTimeoutInSeconds"),
            "versionCount": i32::try_from(versions.len()).unwrap_or(i32::MAX), "activeVersionName": active_name,
            "preHookCount": count_of("preHooks"), "postHookCount": count_of("postHooks"),
            "hasFileUpload": has_upload, "hasApiDocs": has_written_docs(api),
            "createdAt": field(api, "createdAt"), "updatedAt": field(api, "updatedAt"),
            "groupNames": groups.map_or(Bson::Undefined, Bson::Array),
        });
        listed.push(Bson::Document(entry));
    }
    Ok(Bson::Array(listed))
}

/// `POST /token-generators/:apiPath/token-generators-api-list-arr` (`getTokenGeneratorsAsAPI`) : the functions
/// of the token generators of an account, each tried on its own.
pub(super) async fn token_generator_list(app: &App, api_path: &str) -> Result<Bson, Thrown> {
    let user = account_of_path(app, api_path).await?;
    let user_base = user_path(user.as_ref());
    let filter = doc! { "user": user_id(user.as_ref())?, "active": true };
    let filter = crate::sites::generic::cast_filter(crate::sites::models::Model::TokenGenerators, &filter)?;
    let select = doc! {
        "guid": 1, "name": 1, "generatorType": 1, "runOnNativeProcess": 1, "codeLanguage": 1, "codeRuntime": 1, "fieldsGeneratorFunCode": 1,
        "customTokenGeneratorFunCode": 1, "customTokenValidatorFunCode": 1, "apiAccessType": 1, "authProviders": 1,
    };
    let generators = app.find_projected(collection::AUTH_PROVIDERS, filter, select).await?;
    let secret =
        default_secret(app, user.as_ref().and_then(|user| user.get("_id")).unwrap_or(&Bson::Undefined)).await?;
    let keys = keys_of(app, secret.as_ref())?;
    let mut listed = Vec::new();
    for generator in generators.iter() {
        let custom = generator.get_str("generatorType").ok() == Some("CUSTOM_TOKEN_GENERATOR");
        let mut entries: Vec<(&str, &str, &str)> = Vec::new();
        if generator.get("fieldsGeneratorFunCode").is_some_and(is_truthy) {
            entries.push(("fields-generator", "Fields Generator", "fieldsGeneratorFunCode"));
        }
        if custom && generator.get("customTokenGeneratorFunCode").is_some_and(is_truthy) {
            entries.push(("token-generator", "Token Generator", "customTokenGeneratorFunCode"));
        }
        if custom && generator.get("customTokenValidatorFunCode").is_some_and(is_truthy) {
            entries.push(("token-validator", "Token Validator", "customTokenValidatorFunCode"));
        }
        for (sub_key, label, code) in entries {
            let id = format!("{}:{sub_key}", text_of(generator.get("_id")));
            let owned = crate::sites::api_docs::generators_of(app, Some(generator), secret.as_ref()).await?;
            let asked =
                crate::sites::api_docs::Asked { secret: secret.as_ref(), keys: keys.as_ref(), generators: &owned };
            let headers = crate::sites::api_docs::headers(
                app,
                &asked,
                &id,
                crate::sites::api_docs::category::TOKEN_GENERATORS,
                &[],
                Some(generator),
            );
            let name = text_of(generator.get("name"));
            let defaults = crate::sites::api_docs::defaults();
            let mut entry = doc! {
                "_id": id.as_str(), "guid": format!("{}:{sub_key}", text_of(generator.get("guid"))), "id": id.as_str(),
                "generatorType": field(generator, "generatorType"), "tokenGeneratorId": field(generator, "_id"),
                "tokenGeneratorGuid": field(generator, "guid"), "tokenGeneratorName": field(generator, "name"),
                "tokenGeneratorSubKey": sub_key, "name": format!("{name} ({label})"),
                "url": format!("/custom-api/{user_base}/test--hook"), "path": format!("/{name}/{sub_key}"),
                "customApiId": id.as_str(), "customApiName": format!("{name} :: {label}"), "requestMethod": "POST",
            };
            entry.extend(doc! {
                "apiAccessType": defaults.get("apiAccessTypeSystemApis").cloned().unwrap_or(Bson::Undefined),
                "enableCaching": false, "acceptOnlyEncryptedData": false, "reqBodyFormData": [], "autoAddReqBodyFormData": true,
                "requestBodyTypeSupported": ["JSON"], "categoryRedis": "GET_DATA", "codeVersions": [],
                "code": field(generator, code), "runOnNativeProcess": generator.get("runOnNativeProcess").is_some_and(is_truthy),
                "codeLanguage": field(generator, "codeLanguage"), "codeRuntime": field(generator, "codeRuntime"),
            });
            entry.extend(doc! {
                "headers": headers, "params": [], "queryParams": [], "isHavingBody": true, "autoAddHeaders": true,
                "autoAddParams": false, "autoAddQueryParams": true, "isHavingCode": true, "apiCategory": "TOKEN_GENERATORS",
            });
            listed.push(Bson::Document(entry));
        }
    }
    Ok(Bson::Array(listed))
}

/// `POST /am-events/:apiPath/:amEvent/events-api-list-arr` (`getEventsAPIList`) : the listeners of an event of the
/// account. The event of another account is not there.
pub(super) async fn event_list(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let no_event = || js_error("TypeError", "Cannot read properties of null (reading 'eventListeners')");
    let Some(user) = account_of_path(app, api_path).await? else { return Err(no_event()) };
    let event_id = request.param("amEvent").map_or(Bson::Undefined, |id| Bson::String(id.to_owned()));
    let of_account = doc! { "_id": event_id, "user": user.get("_id").cloned().unwrap_or(Bson::Null) };
    let filter = crate::sites::generic::cast_filter(crate::sites::models::Model::AmEvents, &of_account)
        .map_err(super::thrown_as_is)?;
    let select = doc! {
        "eventListeners.apiCodeStrJS": 0, "eventListeners.apiCodeStrMap": 0,
        "eventListeners.versions.apiCodeStrJS": 0, "eventListeners.versions.apiCodeStrMap": 0,
        "eventListeners.versions.preHooks.hookCodeMap": 0, "eventListeners.versions.postHooks.hookCodeMap": 0,
    };
    let Some(event) = app.find_one_projected(collection::EVENTS, filter, select).await? else {
        return Err(no_event());
    };
    let event = hashed(crate::sites::models::Model::AmEvents, &event);
    let Some(Bson::Array(listeners)) = event.get("eventListeners") else {
        return Err(js_error("TypeError", "amEvent.eventListeners is not iterable"));
    };
    let access = crate::sites::api_docs::defaults().get("apiAccessTypeSystemApis").cloned().unwrap_or(Bson::Undefined);
    let mut listed = Vec::new();
    for listener in listeners {
        let listener = listener.as_document().cloned().unwrap_or_default();
        let minutes = listener
            .get("eventListenerTimeoutInMinutes")
            .and_then(am_value::js::value::as_number)
            .filter(|minutes| !minutes.is_nan());
        let minutes = Bson::Double(minutes.unwrap_or(0.0).min(5000.0));
        let timeout = minutes_or_default(app, Some(&minutes));
        let mut api = doc! {
            "guid": field(&event, "guid"), "id": text_of(listener.get("_id")), "name": text_of(listener.get("name")),
            "url": format!("/{}/{}", text_of(event.get("_id")), text_of(listener.get("_id"))),
            "eventId": field(&event, "_id"), "eventName": field(&event, "name"), "eventListenerName": field(&listener, "name"),
            "eventListenerId": field(&listener, "_id"), "apiAccessType": access.clone(), "requestMethod": "POST",
        };
        tried(&mut api);
        api.insert("codeVersions", field(&listener, "versions"));
        api.insert("code", field(&listener, "apiCodeStr"));
        api.insert("codeLanguage", field(&listener, "codeLanguage"));
        api.insert("codeRuntime", field(&listener, "codeRuntime"));
        api.insert("runOnNativeProcess", field(&listener, "runOnNativeProcess"));
        api.insert(
            "headers",
            vec![
                crate::sites::api_docs::prebuilt(app, "AuthorizationAM").unwrap_or(Bson::Null),
                timeout_header(app, timeout),
            ],
        );
        api.extend(doc! { "params": [], "queryParams": [], "isHavingBody": true, "autoAddHeaders": false, "autoAddParams": false, "autoAddQueryParams": false, "isHavingCode": false });
        listed.push(Bson::Document(api));
    }
    Ok(Bson::Array(listed))
}

/// What a list of code with versions reads of them for the web (`getVersionsSelectForWeb`).
fn versions_for_web(select: &mut Document) {
    for name in ["_id", "version", "name", "apiCodeStr", "isActive"] {
        select.insert(format!("versions.{name}"), 1);
    }
    for kind in ["preHooks", "postHooks"] {
        for name in [
            "_id",
            "name",
            "hookCode",
            "hookCodeJS",
            "isActive",
            "runOnNativeProcess",
            "groupNames",
            "codeLanguage",
            "codeRuntime",
        ] {
            select.insert(format!("versions.{kind}.{name}"), 1);
        }
    }
}

/// `POST /schedulers/:apiPath/schedulers-list-arr` (`getSchedulerAsAPI`) : the schedulers of an account.
pub(super) async fn scheduler_list(app: &App, api_path: &str) -> Result<Bson, Thrown> {
    let user = account_of_path(app, api_path).await?;
    let filter = doc! { "user": user_id(user.as_ref())?, "active": true };
    let filter = crate::sites::generic::cast_filter(crate::sites::models::Model::Schedulers, &filter)?;
    let mut select = doc! { "guid": 1, "name": 1, "schedulerCode": 1, "runOnNativeProcess": 1, "schedulerTimeoutInMinutes": 1, "codeLanguage": 1, "codeRuntime": 1 };
    versions_for_web(&mut select);
    let schedulers = app.find_projected(collection::SCHEDULERS, filter, select).await?;
    let schedulers: Vec<Document> =
        schedulers.iter().map(|scheduler| hashed(crate::sites::models::Model::Schedulers, scheduler)).collect();
    let access = crate::sites::api_docs::defaults().get("apiAccessTypeSystemApis").cloned().unwrap_or(Bson::Undefined);
    let mut listed = Vec::new();
    for scheduler in &schedulers {
        let timeout = timeout_of_item(app, crate::code::Timed::Scheduler, scheduler);
        let id = text_of(scheduler.get("_id"));
        let mut api = doc! {
            "guid": field(scheduler, "guid"), "id": id.as_str(), "schedulersId": id.as_str(), "name": field(scheduler, "name"),
            "schedulersLabel": field(scheduler, "name"), "url": id.as_str(), "requestMethod": "POST", "apiAccessType": access.clone(),
        };
        tried(&mut api);
        api.insert("codeVersions", or(scheduler.get("versions"), Bson::Array(Vec::new())));
        api.insert("code", field(scheduler, "schedulerCode"));
        api.insert("codeLanguage", field(scheduler, "codeLanguage"));
        api.insert("codeRuntime", field(scheduler, "codeRuntime"));
        api.insert("runOnNativeProcess", field(scheduler, "runOnNativeProcess"));
        api.insert("headers", vec![timeout_header(app, timeout)]);
        api.extend(doc! { "params": [], "queryParams": [], "isHavingBody": true, "autoAddHeaders": true, "autoAddParams": true, "autoAddQueryParams": true, "isHavingCode": false });
        listed.push(Bson::Document(api));
    }
    Ok(Bson::Array(listed))
}

/// The scripts an account runs by itself (`getDbMigrationsScriptsAsAPI`, `getProcessInitializersAsAPI`).
pub(super) enum Script {
    /// `POST /databases-migration/:apiPath/db-migration-scripts-list-arr`
    Migrations,
    /// `POST /process-initializers/:apiPath/process-initializers-list-arr`
    Initializers,
}

/// The migrations of the databases, or the process initializers, of an account.
pub(super) async fn script_list(app: &App, api_path: &str, script: Script) -> Result<Bson, Thrown> {
    let (model, table, code, timed, is_having_code) = match script {
        Script::Migrations => (
            crate::sites::models::Model::DatabasesMigrations,
            collection::DATABASE_MIGRATIONS,
            "dbMigrationScriptCode",
            crate::code::Timed::MigrationScript,
            false,
        ),
        Script::Initializers => (
            crate::sites::models::Model::ProcessInitializers,
            collection::PROCESS_INITIALIZERS,
            "processInitializerCode",
            crate::code::Timed::ProcessInitializer,
            true,
        ),
    };
    let user = account_of_path(app, api_path).await?;
    let filter = crate::sites::generic::cast_filter(model, &doc! { "user": user_id(user.as_ref())?, "active": true })?;
    let mut select = doc! { "guid": 1, "name": 1, "codeLanguage": 1, "codeRuntime": 1 };
    select.insert(code, 1);
    select.insert(timed.field(), 1);
    let scripts = app.find_projected(table, filter, select).await?;
    let access = crate::sites::api_docs::defaults().get("apiAccessTypeSystemApis").cloned().unwrap_or(Bson::Undefined);
    let mut listed = Vec::new();
    for script in scripts.iter() {
        let timeout = timeout_of_item(app, timed, script);
        let id = text_of(script.get("_id"));
        let mut api = doc! {
            "guid": field(script, "guid"), "id": id.as_str(), "name": text_of(script.get("name")), "url": id.as_str(),
            "requestMethod": "POST", "apiAccessType": access.clone(),
        };
        tried(&mut api);
        api.insert("codeVersions", Bson::Array(Vec::new()));
        api.insert("code", field(script, code));
        api.insert("codeLanguage", field(script, "codeLanguage"));
        api.insert("codeRuntime", field(script, "codeRuntime"));
        api.insert(
            "headers",
            vec![
                crate::sites::api_docs::prebuilt(app, "AuthorizationAM").unwrap_or(Bson::Null),
                timeout_header(app, timeout),
            ],
        );
        api.extend(doc! { "params": [], "queryParams": [], "isHavingBody": true, "autoAddHeaders": true, "autoAddParams": true, "autoAddQueryParams": true, "isHavingCode": is_having_code });
        listed.push(Bson::Document(api));
    }
    Ok(Bson::Array(listed))
}

/// The level of hooks a list is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HookLevel {
    /// `POST /instance-hooks/:apiPath/instance-hooks-list-arr`
    Instance,
    /// `POST /database-hooks/:apiPath/database-hooks-list-arr`
    Database,
    /// `POST /collection-hooks/:apiPath/collection-hooks-list-arr`
    Collection,
}

/// The hooks of an instance, a database or a table, before or after its APIs (`hookType` of the body).
pub(super) async fn hook_list(
    app: &App,
    request: &ApiRequest,
    api_path: &str,
    level: HookLevel,
) -> Result<Bson, Thrown> {
    // What the body is read for first : the database of a database or a table, the instance of an instance.
    let first = if level == HookLevel::Instance { "instanceName" } else { "database" };
    let mut body = match &request.body {
        Bson::Document(body) => body.clone(),
        Bson::Null => return Err(js_error("TypeError", format!("Cannot read properties of null (reading '{first}')"))),
        Bson::Undefined => {
            return Err(js_error("TypeError", format!("Cannot read properties of undefined (reading '{first}')")));
        }
        _ => Document::new(),
    };
    if level != HookLevel::Instance {
        body.insert("dbEnvironment", field(&body, "database"));
    }
    let user = account_of_path(app, api_path).await?;
    let given = |name: &str| field(&body, name);
    let mut filter = doc! { "instanceName": given("instanceName") };
    if level != HookLevel::Instance {
        filter.insert("databaseName", given("dbEnvironment"));
    }
    if level == HookLevel::Collection {
        filter.insert("collectionName", given("collection"));
    }
    filter.insert("user", user_id(user.as_ref())?);
    filter.insert("active", true);
    let (model, table) = match level {
        HookLevel::Instance => (crate::sites::models::Model::InstanceHooks, collection::INSTANCE_HOOKS),
        HookLevel::Database => (crate::sites::models::Model::DatabaseHooks, collection::DATABASE_HOOKS),
        HookLevel::Collection => (crate::sites::models::Model::CollectionHooks, collection::COLLECTION_HOOKS),
    };
    let kind = if body.get("hookType").map(to_text).as_deref() == Some("post")
        && matches!(body.get("hookType"), Some(Bson::String(_)))
    {
        "postHooks"
    } else {
        "preHooks"
    };
    let mut select = doc! { "guid": 1 };
    for name in
        ["_id", "name", "hookCode", "isActive", "runOnNativeProcess", "groupNames", "codeLanguage", "codeRuntime"]
    {
        select.insert(format!("{kind}.{name}"), 1);
    }
    let filter = crate::sites::generic::cast_filter(model, &filter).map_err(super::thrown_as_is)?;
    let Some(hooks) = app.find_one_projected(table, filter, select).await? else { return Ok(Bson::Array(Vec::new())) };
    let list = match hooks.get(kind) {
        Some(Bson::Array(list)) => list.clone(),
        _ => return Err(js_error("TypeError", "hooks is not iterable")),
    };
    let access = crate::sites::api_docs::defaults().get("apiAccessTypeSystemApis").cloned().unwrap_or(Bson::Undefined);
    let timeout = {
        let configured = app.settings.am.sandbox.sandbox_req_timeout;
        #[expect(clippy::cast_precision_loss, reason = "a JavaScript number is a double")]
        let millis = if configured == 0 { 13_000.0 } else { configured as f64 };
        am_value::json5::number_value(millis)
    };
    let mut listed = Vec::new();
    for (position, hook) in list.iter().enumerate() {
        let hook = hook.as_document().cloned().unwrap_or_default();
        let name = text_of(hook.get("name"));
        let mut parts = vec![format!(
            "<span class=\"font-monospaced\"><span class=\"mr-2\">{}</span> | </span><span class=\"ml-2\">{name}</span>",
            position + 1
        )];
        if !hook.get("isActive").is_some_and(is_truthy) {
            parts.push("<span class=\"ml-2 italic text-muted small\">Inactive</span>".to_owned());
        }
        if hook.get("runOnNativeProcess").is_some_and(is_truthy) {
            parts.push("<span class=\"ml-2 italic text-warning small\">Native</span>".to_owned());
        }
        let mut api = doc! {
            "guid": field(&hooks, "guid"), "id": text_of(hooks.get("_id")), "_id": field(&hook, "_id"), "name": name.as_str(),
            "nameForApiListUI": parts.concat(), "url": "", "requestMethod": "POST", "apiAccessType": access.clone(),
        };
        tried(&mut api);
        api.insert("codeVersions", Bson::Array(Vec::new()));
        api.insert("code", field(&hook, "hookCode"));
        api.insert("codeLanguage", field(&hook, "codeLanguage"));
        api.insert("codeRuntime", field(&hook, "codeRuntime"));
        api.insert("groupNames", field(&hook, "groupNames"));
        api.insert(
            "headers",
            vec![
                crate::sites::api_docs::prebuilt(app, "AuthorizationAM").unwrap_or(Bson::Null),
                timeout_header(app, timeout.clone()),
            ],
        );
        api.extend(doc! { "params": [], "queryParams": [], "isHavingBody": true, "autoAddHeaders": true, "autoAddParams": true, "autoAddQueryParams": true, "isHavingCode": true });
        api.insert("instanceName", given("instanceName"));
        if level != HookLevel::Instance {
            api.insert("databaseName", given("dbEnvironment"));
        }
        if level == HookLevel::Collection {
            api.insert("collectionName", given("collection"));
        }
        listed.push(Bson::Document(api));
    }
    Ok(Bson::Array(listed))
}
