//! The tokens the admin panel tries APIs with (`ApiUsersMUtils.getTokenPrivate`, `getUserAuthorizationUsersList`) :
//! private tokens of an API user, of a user of a table and of the test data of the other providers, made for the
//! account of the person of the panel only, and the users of the tables of the providers an API asks for, to pick
//! the one to try the API as.
//!
//! The panel sends what it asks for encrypted for the way (`{ data }`); the tokens go back encrypted for the way
//! too. Inside the encrypted channel of the panel both are plain. A request which is no private one gets an empty
//! answer.

use std::sync::Arc;

use bson::{Bson, Document, doc};
use serde_json::{Map, Value};

use am_value::js::value::{is_truthy, to_text};

use super::instances::{errors_of, js_error};
use crate::app::{App, collection};
use crate::consts::header;
use crate::error::Thrown;
use crate::request::ApiRequest;

/// A page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Name {
    /// `POST /api/sites/api-users/token/is-server-ready-t` : private tokens to try APIs with.
    PrivateTokens,
    /// `POST /api/sites/api-users/token/user-authorization-user-list` : the users an API can be tried as.
    TestUsers,
    /// `POST /api/sites/functions/:apiPath/is-server-ready` : code the panel runs to test it, kept for a few seconds
    /// under its hash (`getCodeHash` of the Node.js backend).
    CodeHash,
}

impl Name {
    /// What is thrown before the body is read reaches the error handler of the server; the work after it catches
    /// what it throws (see [`handle`]).
    #[must_use]
    pub fn catches(self) -> bool {
        false
    }
}

/// The value of the test data of a provider (`CS.__TOKEN_FROM_TEST_DATA__`).
const FROM_TEST_DATA: &str = "__TOKEN_FROM_TEST_DATA__";

/// Does what a page asks : [`super::NOTHING`] when the body is no private request.
///
/// # Errors
///
/// A body which is not what the panel sends (thrown as JavaScript throws it), or what the work of the page threw,
/// as errors.
pub async fn handle(
    app: &Arc<App>,
    request: &ApiRequest,
    name: Name,
    person: Option<&Document>,
) -> Result<Bson, Thrown> {
    if name == Name::CodeHash {
        let account = request.param("apiPath").unwrap_or_default();
        return code_hash(app, account, &request.body, request.secure).await;
    }
    let jwt_secret = if name == Name::PrivateTokens { crate::instance::access::jwt_secret(app).await? } else { None };
    let data = match &request.body {
        Bson::Document(body) => body.get("data").cloned().unwrap_or(Bson::Undefined),
        Bson::Null => return Err(js_error("TypeError", "Cannot read properties of null (reading 'data')")),
        Bson::Undefined => return Err(js_error("TypeError", "Cannot read properties of undefined (reading 'data')")),
        _ => Bson::Undefined,
    };
    let asked = match from_the_way(app, request.secure, &data) {
        None => return Err(js_error("TypeError", "Cannot read properties of undefined (reading 'isPrvTknReq')")),
        Some(Bson::Null) => {
            return Err(js_error("TypeError", "Cannot read properties of null (reading 'isPrvTknReq')"));
        }
        Some(asked) => asked,
    };
    let empty = Document::new();
    let asked = asked.as_document().unwrap_or(&empty);
    if !asked.get("isPrvTknReq").is_some_and(is_truthy) {
        return Ok(Bson::String(super::NOTHING.to_owned()));
    }
    let admin = person.and_then(|person| person.get("_id")).filter(|id| is_truthy(id)).map(to_text);
    let done = match name {
        Name::PrivateTokens => {
            private_tokens(app, asked, admin.as_deref(), jwt_secret.as_deref(), request.secure).await
        }
        Name::TestUsers => test_users(app, asked, admin.as_deref()).await,
        Name::CodeHash => Ok(Bson::Undefined),
    };
    // `catch (e)` : the errors of the work are the errors of the answer.
    done.map_err(|thrown| match thrown {
        Thrown::NotDone(what) => Thrown::NotDone(what),
        thrown => Thrown::Errors(errors_of(thrown)),
    })
}

/// How long code to test is kept (`expireCodeHashAfterSeconds`).
const CODE_KEPT_SECONDS: u64 = 5;

/// The key code to test is kept under (`getRedisKeyForTestingCode`) : the one of the account (`apiPath`) whose panel tests it.
/// It runs as code of that account, and of no other : who may keep code for one account runs none in another.
#[must_use]
pub fn testing_code_key(account: &str, hash: &str) -> String {
    format!("AM:temp:internal:temp-code:{account}:{hash}")
}

/// The code to test an account (`apiPath`) kept under a hash.
pub(crate) async fn testing_code(app: &App, account: &str, hash: &str) -> Option<Document> {
    let kept = crate::kv::get(app, &testing_code_key(account, hash)).await?;
    match am_value::json::parse(&kept) {
        Ok(Bson::Document(kept)) => Some(kept),
        _ => None,
    }
}

/// `getCodeHash` : the code and its category (`a`) the panel sent encrypted for the way (as they are inside its
/// encrypted channel, `secure`), kept with whether it runs on the machine of the backend (`n`), the language it is
/// written in (`l`) and the runtime which runs it (`r`) under the hash of the code; the hash goes back encrypted for
/// the way, or as it is.
async fn code_hash(app: &App, account: &str, body: &Bson, secure: bool) -> Result<Bson, Thrown> {
    let field = |name: &str| match body {
        Bson::Document(body) => Ok(body.get(name).cloned().unwrap_or(Bson::Undefined)),
        Bson::Null => Err(js_error("TypeError", format!("Cannot read properties of null (reading '{name}')"))),
        _ if matches!(body, Bson::Undefined) => {
            Err(js_error("TypeError", format!("Cannot read properties of undefined (reading '{name}')")))
        }
        _ => Ok(Bson::Undefined),
    };
    let read = |value: Bson| match value {
        Bson::String(sent) => super::from_the_panel(app, secure, &sent).filter(|text| !text.is_empty()),
        _ => None,
    };
    let code = read(field("code")?);
    let category = read(field("a")?);
    let native = match field("n")? {
        Bson::Undefined => None,
        value => Some(Bson::Boolean(value == Bson::String("true".to_owned()))),
    };
    let (Some(code), Some(category)) = (code, category) else {
        return Err(Thrown::Errors(vec![
            doc! { "code": crate::consts::status::INTERNAL_SERVER_ERROR, "message": "Unable to decrypt sent data." },
        ]));
    };
    let hash = crate::code::hash_code(&code);
    let mut kept = doc! { "code": code, "a": category };
    if let Some(native) = native {
        kept.insert("n", native);
    }
    // The language and the runtime the editor shows for the code : plain names, kept only when they are names.
    for name in ["l", "r"] {
        if let Bson::String(said) = field(name)?
            && !said.trim().is_empty()
            && said.len() <= 32
            && said.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'#' || byte == b'-' || byte == b'_')
        {
            kept.insert(name, said.trim().to_ascii_lowercase());
        }
    }
    let text = am_value::json::document_to_string(&kept);
    crate::kv::set(app, &testing_code_key(account, &hash), &text, CODE_KEPT_SECONDS).await;
    Ok(Bson::Document(doc! { "data": super::for_the_panel(app, secure, &hash)? }))
}

/// `getDecryptedObjectAESRandom` : what the panel sent encrypted for the way, as JSON reads it; nothing when it can
/// not be read. Inside the encrypted channel of the panel (`secure`) it is sent as it is : an object (or its JSON).
fn from_the_way(app: &App, secure: bool, data: &Bson) -> Option<Bson> {
    if secure {
        return match data {
            Bson::Document(_) | Bson::Null => Some(data.clone()),
            Bson::String(text) => am_value::json::parse(text).ok(),
            _ => None,
        };
    }
    let Bson::String(sent) = data else { return None };
    let text = super::from_the_panel(app, false, sent)?;
    am_value::json::parse(&text).ok()
}

/// A value as JSON writes it, for the claims of a token.
fn json_of(value: &Bson) -> Value {
    serde_json::from_str(&am_value::json::to_string(value)).unwrap_or(Value::Null)
}

/// A private token for an API user or a person of the account (`id`), as the panel tries an API with it.
///
/// A token says who it is for and nothing of a password : the Node.js backend wrote the password of the API user into
/// it, as the database keeps it, and nothing ever read it there. A token is read by whoever holds it.
pub(crate) fn signed(
    app: &App,
    secret: Option<&str>,
    lifetime: f64,
    id: &Bson,
    admin: Option<&str>,
) -> Result<String, Thrown> {
    let Some(secret) = secret else { return Err(Thrown::exception("secretOrPrivateKey must have a value")) };
    let mut claims = Map::new();
    claims.insert("isPrvTknReq".to_owned(), Value::Bool(true));
    claims.insert("_id".to_owned(), json_of(id));
    if let Some(admin) = admin {
        claims.insert("adminUserId".to_owned(), Value::String(admin.to_owned()));
    }
    let now = bson::DateTime::now().timestamp_millis();
    claims.insert("time".to_owned(), Value::String(am_value::js::date::iso_string(now).unwrap_or_default()));
    claims.insert("expiresIn".to_owned(), Value::Null);
    am_crypto::jwt::sign(&claims, secret.as_bytes(), &super::users::sign_options(app, lifetime), now / 1000)
        .map_err(|error| Thrown::exception(error.to_string()))
}

/// `getTokenPrivate` : a private token for each header the panel asks one for, encrypted for the way (as they are
/// inside the encrypted channel of the panel, `secure`).
async fn private_tokens(
    app: &App,
    asked: &Document,
    admin: Option<&str>,
    jwt_secret: Option<&str>,
    secure: bool,
) -> Result<Bson, Thrown> {
    let lifetime = super::users::token_lifetime(app).await?;
    let token_of = |id: &Bson| signed(app, jwt_secret, lifetime, id, admin);
    let mut tokens = Document::new();
    if let Some(api_user) = asked.get(header::AUTHORIZATION_AM).filter(|value| is_truthy(value)) {
        tokens.insert(header::AUTHORIZATION_AM, token_of(api_user)?);
    }
    if let Some(user) = asked.get(header::AUTHORIZATION_AM_USER).filter(|value| is_truthy(value)) {
        tokens.insert(header::AUTHORIZATION_AM_USER, token_of(user)?);
    }
    for name in [
        header::AUTHORIZATION_AWS,
        header::AUTHORIZATION_GOOGLE,
        header::AUTHORIZATION_AZURE,
        header::AUTHORIZATION_CUSTOM,
    ] {
        let Some(value) = asked.get(name).filter(|value| is_truthy(value)) else { continue };
        let token = if value.as_str() == Some(FROM_TEST_DATA) { Bson::String(token_of(value)?) } else { value.clone() };
        tokens.insert(name, token);
    }
    if secure {
        return Ok(Bson::Document(tokens));
    }
    let text = am_value::json::to_string(&Bson::Document(tokens));
    Ok(Bson::String(super::for_the_panel(app, false, &text)?))
}

/// The settings an API of the panel is tried with, by its category (`getAuthTokenSharedInfoForAPI`) : `None` when
/// the API asks no token of a provider (it is public, or its list of providers is empty).
async fn settings_of(app: &App, category: Option<&str>, api: &Bson, admin: &str) -> Result<Option<Document>, Thrown> {
    let field = |name: &str| -> Result<Bson, Thrown> {
        match api {
            Bson::Document(api) => Ok(api.get(name).cloned().unwrap_or(Bson::Undefined)),
            Bson::Null => Err(js_error("TypeError", format!("Cannot read properties of null (reading '{name}')"))),
            Bson::Undefined => {
                Err(js_error("TypeError", format!("Cannot read properties of undefined (reading '{name}')")))
            }
            _ => Ok(Bson::Undefined),
        }
    };
    let one = |model: super::models::Model, filter: Document| async move {
        let filter = super::generic::cast_filter(model, &filter)?;
        Ok::<Document, Thrown>(
            app.find_one(model.spec().collection, filter).await?.map(|found| (*found).clone()).unwrap_or_default(),
        )
    };
    use super::models::Model;
    let settings = match category {
        Some("INSTANCES") => {
            let (instance, database, table) =
                (field("instanceName")?, field("databaseName")?, field("collectionName")?);
            let api_settings = one(Model::InstanceApiSettings, doc! {
                "instanceName": instance.clone(), "databaseName": database.clone(), "collectionName": table.clone(), "apiId": field("id")?, "user": admin,
            }).await?;
            let table_settings = one(Model::InstanceApiSettings, doc! {
                "instanceName": instance.clone(), "databaseName": database.clone(), "collectionName": table, "apiId": "__COLLECTION_SETTINGS__", "user": admin,
            }).await?;
            let database_settings = one(Model::InstanceApiSettings, doc! {
                "instanceName": instance, "databaseName": database, "collectionName": "__DATABASE_SETTINGS__", "apiId": "__DATABASE_SETTINGS__", "user": admin,
            }).await?;
            crate::instance::context::merge_settings(
                Some(&api_settings),
                Some(&table_settings),
                Some(&database_settings),
            )
        }
        Some("CUSTOM_APIS") => one(Model::CustomApis, doc! { "_id": field("id")? }).await?,
        Some("SYSTEM_APIS") => one(Model::SystemApiSettings, doc! { "apiId": field("id")?, "user": admin }).await?,
        // Any other kind of API names no providers itself.
        _ => doc! { "authProviders": Bson::Null, "authTokenInfo": Bson::Null },
    };
    match settings.get("apiAccessType").filter(|kind| is_truthy(kind)) {
        None => {}
        Some(Bson::String(kind)) if kind == "TOKEN_ACCESS" => {}
        Some(_) => return Ok(None),
    }
    if matches!(settings.get("authProviders"), Some(Bson::Array(names)) if names.is_empty()) {
        return Ok(None);
    }
    Ok(Some(settings))
}

/// `getUserAuthorizationUsersList` : the names of the users of the tables of the providers of users of tables the
/// API asks for, each name once per provider.
async fn test_users(app: &Arc<App>, asked: &Document, admin: Option<&str>) -> Result<Bson, Thrown> {
    let mut users = Vec::new();
    let account = match admin {
        Some(admin) => {
            let filter =
                super::generic::cast_filter(super::models::Model::Users, &doc! { "_id": admin, "active": true })?;
            app.find_one(collection::USERS, filter).await?
        }
        None => None,
    };
    if let (Some(account), Some(admin)) = (account, admin) {
        let admin_id = bson::oid::ObjectId::parse_str(admin)
            .map_err(|_| Thrown::exception("The id of the person of the token is no id."))?;
        let providers = app.find(collection::AUTH_PROVIDERS, doc! { "user": admin_id, "active": true }).await?;
        let category = asked.get_str("apiCategory").ok();
        let api = asked.get("api").cloned().unwrap_or(Bson::Undefined);
        if let Some(settings) = settings_of(app, category, &api, admin).await? {
            let secret =
                app.find_one(collection::SECRETS, doc! { "user": admin_id, "isDefault": true, "active": true }).await?;
            let keys = match &secret {
                Some(secret) => Some(app.keys_of_secret(secret)?),
                None => None,
            };
            let keys = keys.as_deref().and_then(|keys| keys.as_ref().ok());
            for provider in
                crate::instance::providers::database_providers(&providers, &settings, keys, secret.is_some())
            {
                let read = crate::instance::providers::Read {
                    provider: Arc::clone(provider),
                    api_path: account.get_str("apiPath").unwrap_or_default().to_owned(),
                    admin: admin_id,
                    login: Document::new(),
                    private: true,
                    jwt_secret: None,
                    most: app.settings.am.maximum_test_user_count,
                    plain: false,
                    source: crate::instance::providers::Source::Token,
                    secret: None,
                    // Every user the table has (up to `most`), not the one of a token : several are no error
                    many: true,
                };
                let rows = crate::instance::providers::read(Arc::clone(app), read).await?;
                let Some(column) = crate::instance::providers::field(provider, "usernameColumn") else { continue };
                // `_.uniqBy(rows, column)` : the first row of every name; an object is never the same as another.
                let mut seen: Vec<Bson> = Vec::new();
                for row in rows {
                    let name = row.as_document().and_then(|row| row.get(column)).cloned().unwrap_or(Bson::Undefined);
                    let is_object = matches!(name, Bson::Document(_) | Bson::Array(_));
                    if !is_object && seen.iter().any(|other| same_value_zero(other, &name)) {
                        continue;
                    }
                    seen.push(name.clone());
                    users.push(Bson::Document(doc! { "name": name }));
                }
            }
        }
    }
    Ok(Bson::Document(doc! { "users": users }))
}

/// `SameValueZero` of JavaScript for values which are no objects : numbers by their value, texts by their text.
pub(crate) fn same_value_zero(left: &Bson, right: &Bson) -> bool {
    match (am_value::js::value::as_number(left), am_value::js::value::as_number(right)) {
        (Some(left), Some(right)) => left == right || (left.is_nan() && right.is_nan()),
        _ => am_value::js::value::strict_equals(left, right),
    }
}
