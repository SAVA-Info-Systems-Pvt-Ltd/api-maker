//! What each system API does (`SystemApiCUtils`).

use std::sync::Arc;

use am_crypto::passphrase::{self, Cipher};
use am_value::js::value::{is_empty, is_nullish, is_truthy, to_text};
use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use super::tables::{Named, reached, request_of_table};
use super::{SystemApi, invalid_value, plain};
use crate::app::{App, collection};
use crate::consts::{InstanceApi, InstanceApiKind, status};
use crate::engine::Family;
use crate::error::{Outcome, Thrown};
use crate::instance::to_row::{self, Mode};
use crate::instance::to_schema::Table;
use crate::instance::{context, statements, write};
use crate::messages::message_with;
use crate::request::{ApiRequest, Common};
use crate::validation;

/// What the keys an account keeps in the cache start with, after the account
/// (`getRedisKeyForSystemAPIForUserTempSection`).
const KEY_OF_ACCOUNTS: &str = "AM:temp:user";
const KEYS_OF_CODE: &str = "system-api:CUSTOM_USER_CACHING";

/// Runs an API on the body of a request, and gives its output.
///
/// An API which did a part of what it was asked leaves what it made as the output of the request, and throws
/// the errors of the rest : both are answered.
#[am_boxed::boxed]
pub(super) async fn run(app: &Arc<App>, request: &ApiRequest, am: &mut Common, api: SystemApi) -> Outcome<Bson> {
    match api {
        SystemApi::ResetRedisCacheDb => reset(app, am, &request.body, KeptFor::Tables).await,
        SystemApi::ResetRedisCacheCustomApis => reset(app, am, &request.body, KeptFor::CustomApis).await,
        SystemApi::ResetRedisCacheSystemApis => reset(app, am, &request.body, KeptFor::SystemApis).await,
        SystemApi::GetToken => super::token::run(app, request, am).await,
        SystemApi::EmitEvent => super::events::emit(app, request, am).await,
        SystemApi::EmitEventWs => super::ws::emit(app, request, am).await,
        SystemApi::IsValidDataForTable => valid_for_table(app, request, am).await,
        SystemApi::IsValidDataForCustomApi => valid_for_custom_api(app, request, am).await,
        SystemApi::GetTableMeta => super::tables::meta(app, request, am).await,
        SystemApi::ExecutePlainQuery => super::tables::plain(app, request, am).await,
        SystemApi::CreateIndexes => super::indexes::create(app, request, am).await,
        SystemApi::DropIndexes => super::indexes::drop(app, request, am).await,
        SystemApi::GetIndexes => super::indexes::list(app, request, am).await,
        SystemApi::IsValidConnectionString => super::connections::valid(app, request, am).await,
        SystemApi::EncryptData => encrypt(app, Crypt::of(am), &request.body),
        SystemApi::DecryptData => decrypt(app, Crypt::of(am), &request.body),
        SystemApi::HashData => hash(app, Crypt::of(am), &request.body),
        SystemApi::GetSecret => secret(app, am, &request.body).await,
        SystemApi::GetRedisKey => get_keys(app, am.user_id(), &request.body).await,
        SystemApi::SetRedisKey => set_keys(app, am.user_id(), &request.body).await,
        SystemApi::RemoveRedisKey => remove_keys(app, am.user_id(), &request.body).await,
        // The requests leave from where the code which asks for them runs. For a caller outside they leave from
        // this machine : the runner of this machine sends them. The files a call sends and downloads are the ones
        // of the folder of the uploads the code works with, for a caller outside the one of the account.
        SystemApi::CallExternalApi => {
            let uploads = uploads_of(app, am)?;
            match &request.there {
                Some(there) => super::external::run(there, &uploads, &request.body).await,
                None => {
                    let here: Arc<dyn am_sandbox::There> = Arc::new(super::external::Here);
                    super::external::run(&here, &uploads, &request.body).await
                }
            }
        }
    }
}

/// The folder of the uploads the files are in which a call names : the one of the account of the request, the one of the
/// server for code which runs on its machine (`runOnNativeProcess`). In a sandbox, whose agent this process is then, there
/// is one folder of the uploads : the one of the account, where every sandbox has it.
pub(super) fn uploads_of(app: &App, am: &Common) -> Outcome<std::path::PathBuf> {
    let uploads = crate::files::folder_of(&app.settings.app_root);
    if am.internals.on_the_machine || app.agent.is_some() {
        return Ok(uploads);
    }
    let Some(account) = am.user_id() else { return Err(Thrown::exception("The request has no account.")) };
    Ok(crate::files::own_folder(&uploads, account))
}

/// What is wrong with data for tables (`isValidDataForTable`) : each item of the body names a table and gives
/// data, a row or a list of rows, which is checked as a write of the table checks it. The output is, for each
/// item, the errors of its row, or for a list the errors of each row; no error is an empty list.
async fn valid_for_table(app: &Arc<App>, request: &ApiRequest, am: &mut Common) -> Outcome<Bson> {
    let Some(user) = am.user_id() else { return Err(Thrown::exception("The request has no account.")) };
    let api_path = am.api_path().to_owned();
    let (many, items) = match request.body.clone() {
        Bson::Array(items) => (true, items),
        one => (false, vec![one]),
    };
    let mut output = Vec::with_capacity(items.len());
    for item in items {
        let named = |name: &str| -> String {
            let value = item.as_document().and_then(|item| item.get(name)).filter(|value| is_truthy(value));
            value.map(to_text).unwrap_or_default()
        };
        let instance_name = named("instance");
        let instance = context::instance_by_name(app, &instance_name, user).await?;
        let database = named("database");
        let table = named("collection");
        let schema = context::schema(app, &api_path, &instance_name, &database, &table).await?;
        let Some(schema) = schema else {
            let places = [
                ("instanceName", instance_name.as_str()),
                ("databaseName", database.as_str()),
                ("collectionName", table.as_str()),
            ];
            return Err(Thrown::bad_request(message_with("AM_00067", &places)));
        };
        if schema.get("properties").is_none_or(is_empty) {
            output.push(Bson::Array(Vec::new()));
            continue;
        }
        let mode = match named("sendingTo").as_str() {
            "" | "SAVE" => Mode::Save,
            "UPDATE" => Mode::Update,
            _ => return Err(Thrown::NotDone("rows checked as a query or as an answer")),
        };
        let engine = instance.as_ref().and_then(|instance| app.engines.of_instance(instance)).cloned();
        let (Some(instance), Some(engine)) = (instance, engine) else {
            return Err(Thrown::NotDone("instance of an unknown kind"));
        };
        // What the checks ask the table itself (values which have to be unique) is asked by these names.
        let names = Named { instance: instance_name, database, table };
        let kind = InstanceApi { kind: InstanceApiKind::BulkInsert, schema: true };
        let of_table = request_of_table(am, names, instance, engine, kind, Some(schema));
        reached(app, &of_table).await?;
        // (A value which has to be unique is looked for in the table.)
        statements::reads_rows(app, am, &of_table).await;
        let data = item.as_document().and_then(|item| item.get("data")).cloned().unwrap_or(Bson::Undefined);
        let checked = match data {
            Bson::Array(rows) => {
                let mut of_rows = Vec::with_capacity(rows.len());
                for mut row in rows {
                    let errors = write::errors_of_rows(app, &request.headers, &of_table, mode, &mut row).await;
                    let errors = errors.map_err(as_type_error)?;
                    of_rows.push(Bson::Array(errors.into_iter().map(Bson::Document).collect()));
                }
                of_rows
            }
            mut row => {
                let errors = write::errors_of_rows(app, &request.headers, &of_table, mode, &mut row).await;
                errors.map_err(as_type_error)?.into_iter().map(Bson::Document).collect()
            }
        };
        output.push(Bson::Array(checked));
    }
    Ok(if many { Bson::Array(output) } else { output.into_iter().next().unwrap_or(Bson::Undefined) })
}

/// What JavaScript throws while it reads data which is not what it takes it for is a `TypeError`, which says
/// so on the first line of where it happened.
fn as_type_error(thrown: Thrown) -> Thrown {
    match thrown {
        Thrown::Exception(mut exception) => {
            if exception.stack.is_none() {
                exception.stack = Some(format!("TypeError: {}", exception.message));
            }
            Thrown::Exception(exception)
        }
        other => other,
    }
}

/// What is wrong with data for custom APIs (`isValidDataForCustomAPI`) : each item of the body names a custom
/// API and gives data for its body or its query, which is checked against what the API asks of it.
async fn valid_for_custom_api(app: &Arc<App>, request: &ApiRequest, am: &mut Common) -> Outcome<Bson> {
    let Some(user) = am.user_id() else { return Err(Thrown::exception("The request has no account.")) };
    let (many, items) = match request.body.clone() {
        Bson::Array(items) => (true, items),
        one => (false, vec![one]),
    };
    let mut output = Vec::with_capacity(items.len());
    // What an item which names no kind of data is checked against : what the item before it was.
    let mut properties: Option<Bson> = None;
    for item in items {
        let of_item = |name: &str| item.as_document().and_then(|item| item.get(name));
        let name = of_item("name").cloned().unwrap_or(Bson::Undefined);
        let filter = doc! { "user": user, "name": name.clone(), "active": true };
        let Some(custom_api) = app.find_one(collection::CUSTOM_APIS, filter).await? else {
            // Nothing more is looked at : the output is what the API made before it was asked.
            let message = message_with("AM_00073", &[("name", &to_text(&name))]);
            return Err(Thrown::bad_request(message));
        };
        match of_item("type").and_then(Bson::as_str) {
            Some("BODY") => properties = custom_api.get("reqBodySchema").cloned(),
            Some("QUERY_PARAMS") => properties = custom_api.get("reqQueryParametersSchema").cloned(),
            _ => {}
        }
        let Some(properties) = properties.as_ref().filter(|properties| !is_empty(properties)) else {
            output.push(Bson::Array(Vec::new()));
            continue;
        };
        let schema = doc! { "properties": properties.clone() };
        let table = Table { schema: &schema, family: Family::Documents };
        let functions = crate::functions::OfRequest { app, am, headers: &request.headers };
        let functions = Some(&functions as &dyn to_row::Functions);
        let keys = am.secret.as_ref().map(|secret| app.keys_of_secret(secret));
        let with = to_row::With { functions, secret: Some(to_row::Secret::of(keys.as_ref())), json: &[] };
        let check = async |row: &mut Bson| -> Outcome<Bson> {
            match to_row::rows(table, Mode::Save, row, with).await {
                Ok(()) => Ok(Bson::Array(Vec::new())),
                Err(Thrown::Errors(errors)) => Ok(Bson::Array(errors.into_iter().map(Bson::Document).collect())),
                Err(thrown) => Err(as_type_error(thrown)),
            }
        };
        let data = of_item("data").cloned().unwrap_or(Bson::Undefined);
        let checked = match data {
            Bson::Array(rows) => {
                let mut of_rows = Vec::with_capacity(rows.len());
                for mut row in rows {
                    of_rows.push(check(&mut row).await?);
                }
                Bson::Array(of_rows)
            }
            mut row => check(&mut row).await?,
        };
        output.push(checked);
    }
    Ok(if many { Bson::Array(output) } else { output.into_iter().next().unwrap_or(Bson::Undefined) })
}

/// Whose kept answers a reset drops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeptFor {
    /// The APIs of a table (`resetRedisCacheDB`) : `{ instance, database, collection }`.
    Tables,
    /// A custom API (`resetRedisCacheCustomAPIs`) : `{ name }`.
    CustomApis,
    /// A system API (`resetRedisCacheSystemAPIs`) : `{ name }`, by the name the admin panel shows.
    SystemApis,
}

/// The name of a table as the keys of its answers have it : with the schema a name which gives none is in, for an instance
/// whose database puts its tables in schemas. No name, a pattern and what is no name of a table stay as they are.
fn whole_name(app: &App, instance: &Document, table: &str) -> String {
    let default_schema = app.engines.kind_of(instance).and_then(|kind| kind.default_schema);
    let is_name = !table.is_empty() && !table.contains(['*', '?', '[', '\\']);
    let whole = default_schema.filter(|_| is_name).and_then(|schema| context::with_schema(table, schema).ok());
    whole.unwrap_or_else(|| table.to_owned())
}

/// Drops the answers which were kept for what the body names, one or several. The output is the number of keys
/// which were removed for each. What is not there is `-1`, and an error : both are answered.
async fn reset(app: &App, am: &mut Common, body: &Bson, kept_for: KeptFor) -> Outcome<Bson> {
    let Some(user) = am.user_id() else { return Err(Thrown::exception("The request has no account.")) };
    let items: Vec<&Bson> = match body {
        Bson::Array(items) => items.iter().collect(),
        one => vec![one],
    };
    let mut counts = Vec::with_capacity(items.len());
    let mut errors = Vec::new();
    for item in items {
        let named = |name: &str| -> String {
            let value = item.as_document().and_then(|item| item.get(name)).filter(|value| is_truthy(value));
            value.map(to_text).unwrap_or_default()
        };
        let not_there = |id: &str, place: &str, value: &str| {
            doc! { "code": status::NOT_FOUND, "message": message_with(id, &[(place, value)]) }
        };
        let answers = match kept_for {
            KeptFor::Tables => {
                let instance_name = named("instance");
                match context::instance_by_name(app, &instance_name, user).await? {
                    Some(instance) => {
                        // The keys have the table with its schema. What the names say as they are given is dropped too.
                        // A connection string of PostgreSQL can name the database itself : the changes are counted for
                        // that one.
                        let (database, table) = (named("database"), named("collection"));
                        let whole = whole_name(app, &instance, &table);
                        let served = if app.answers.is_configured() {
                            crate::instance::written::real_database(app, &am.user, &instance_name, &database).await
                        } else {
                            database.clone()
                        };
                        let mut answers = std::collections::BTreeSet::new();
                        for (database, table) in
                            [&database, &served].into_iter().flat_map(|of| [(of, &table), (of, &whole)])
                        {
                            let parts =
                                [KEY_OF_ACCOUNTS, &user.to_hex(), "instance-api", &instance_name, database, table];
                            let key = parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(":");
                            answers.insert(format!("{key}:*"));
                        }
                        Ok(answers.into_iter().collect::<Vec<String>>())
                    }
                    None => Err(not_there("AM_00031", "instanceName", &instance_name)),
                }
            }
            KeptFor::CustomApis => {
                let name = named("name");
                let filter = doc! { "name": &name, "user": user, "active": true };
                match app.find_one(collection::CUSTOM_APIS, filter).await? {
                    Some(custom_api) => {
                        let owner = custom_api.get_object_id("user").map(|id| id.to_hex()).unwrap_or_default();
                        let id = custom_api.get_object_id("_id").map(|id| id.to_hex()).unwrap_or_default();
                        let mut key = format!("{KEY_OF_ACCOUNTS}:{owner}:custom-api");
                        if !id.is_empty() {
                            key.push(':');
                            key.push_str(&id);
                        }
                        Ok(vec![format!("{key}:*")])
                    }
                    None => Err(not_there("AM_00073", "name", &name)),
                }
            }
            KeptFor::SystemApis => {
                let name = named("name");
                match SystemApi::of_name(&name) {
                    Some(api) => {
                        let parts = [KEY_OF_ACCOUNTS, &user.to_hex(), "system-api", api.id()];
                        let key = parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(":");
                        Ok(vec![format!("{key}:*")])
                    }
                    None => Err(not_there("AM_00096", "name", &name)),
                }
            }
        };
        match answers {
            Ok(answers) => {
                let made_for = crate::cache::for_answers(am);
                let change = crate::cache::Change::Written(made_for.as_deref());
                let removed = app.answers.drop_kept(&answers, change).await;
                // A count is a whole number : the one of JavaScript when it is beyond 32 bits.
                counts.push(i32::try_from(removed).map_or(Bson::Double(removed as f64), Bson::Int32));
            }
            Err(error) => {
                errors.push(error);
                counts.push(Bson::Int32(-1));
            }
        }
    }
    let output = match body {
        Bson::Array(_) => Bson::Array(counts),
        _ => counts.into_iter().next().unwrap_or(Bson::Undefined),
    };
    if errors.is_empty() {
        return Ok(output);
    }
    am.code.res.insert("output", output);
    Err(Thrown::Errors(errors))
}

/// What is asked of a value (`handleEncryptionDecryptionHashing`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Work {
    Encrypt,
    Decrypt,
    Hash,
}

/// What encrypting, decrypting and hashing need of a request : the default secret of the account, whose keys name the
/// algorithm and the secret to use when the call names none.
#[derive(Clone, Copy)]
pub(super) struct Crypt<'a> {
    secret: Option<&'a Arc<Document>>,
}

impl<'a> Crypt<'a> {
    /// What the request has of it.
    fn of(am: &'a Common) -> Self {
        Self { secret: am.secret.as_ref() }
    }
}

/// Encrypts, decrypts or hashes `data` with the algorithm and the secret of `body`, or else with the ones the
/// default secret of the account names for what it exchanges with its frontends
/// (`common.encryptionAlgorithmFETransfer`, `common.secretFETransfer`), or for hashing (`common.hashingAlgorithm`,
/// `common.nonce`, `common.secret`).
fn crypt(app: &App, of: Crypt<'_>, work: Work, body: &Document, data: &str, field: &str) -> Outcome<Bson> {
    let given = |name: &str| body.get(name).filter(|value| is_truthy(value)).map(to_text);
    let (algorithm, pass) = match (given("algorithm"), given("pass")) {
        (None, None) => {
            let Some(secret) = of.secret else {
                return Err(Thrown::Errors(vec![invalid_value(field, "AM_00025", "")]));
            };
            let keys = app.keys_of_secret(secret).ok();
            let common =
                keys.as_deref().and_then(|keys| keys.as_ref().ok()).and_then(|keys| keys.get_document("common").ok());
            let of =
                |name: &str| common.and_then(|common| common.get(name)).filter(|value| is_truthy(value)).map(to_text);
            let (algorithm, pass) = match work {
                Work::Encrypt | Work::Decrypt => (of("encryptionAlgorithmFETransfer"), of("secretFETransfer")),
                Work::Hash => (of("hashingAlgorithm"), of("nonce").or_else(|| of("secret"))),
            };
            (algorithm.unwrap_or_default().to_uppercase(), pass.unwrap_or_default())
        }
        // What a request names is taken as it is : an algorithm in small letters is not known.
        (algorithm, pass) => (algorithm.unwrap_or_default(), pass.unwrap_or_default()),
    };
    if algorithm.is_empty() || pass.is_empty() {
        let (no_algorithm, no_pass) =
            if work == Work::Hash { ("AM_00028", "AM_00030") } else { ("AM_00027", "AM_00029") };
        let mut errors = Vec::new();
        if algorithm.is_empty() {
            errors.push(invalid_value(field, no_algorithm, ""));
        }
        if pass.is_empty() {
            errors.push(invalid_value(field, no_pass, ""));
        }
        return Err(Thrown::Errors(errors));
    }
    let cipher = match algorithm.as_str() {
        "AES" => Some(Cipher::Aes),
        "RC4" => Some(Cipher::Rc4),
        "TRIPLEDES" => Some(Cipher::TripleDes),
        "SHA256" => None,
        _ => return Err(Thrown::Errors(vec![invalid_value(field, "AM_00026", &algorithm)])),
    };
    let failed = |operation: &str, system: &str| {
        Thrown::Errors(vec![doc! {
            "message": format!("Unable to perform '{operation}' operation."), "systemMessage": system,
        }])
    };
    Ok(match (work, cipher) {
        (Work::Encrypt, Some(cipher)) => Bson::String(
            passphrase::encrypt(cipher, data, &pass).map_err(|_| failed("encryption", "Malformed UTF-8 data"))?,
        ),
        (Work::Decrypt, Some(cipher)) => Bson::String(
            passphrase::decrypt(cipher, data, &pass).map_err(|_| failed("decryption", "Malformed UTF-8 data"))?,
        ),
        (Work::Hash, None) => Bson::String(am_crypto::hash::hmac_sha256_hex(pass.as_bytes(), data.as_bytes())),
        // A hash is not taken back : the text is given as it came.
        (Work::Decrypt, None) => Bson::String(data.to_owned()),
        // An algorithm which does not do what is asked gives nothing.
        (Work::Encrypt, None) | (Work::Hash, Some(_)) => Bson::Undefined,
    })
}

/// `encrypt-data` : the text of the JSON of `data`, encrypted. A text is written as JSON too, so that what is
/// decrypted is what was sent.
fn encrypt(app: &App, of: Crypt<'_>, body: &Bson) -> Outcome<Bson> {
    validation::validate("SysInternalEncryptData_Vali", body, false).map_err(Thrown::validation)?;
    let empty = Document::new();
    let body = body.as_document().unwrap_or(&empty);
    // `JSON.stringify(undefined)` is `undefined`, which is given back as it is.
    let Some(data) = body.get("data").filter(|data| !matches!(data, Bson::Undefined)) else {
        return Ok(Bson::Undefined);
    };
    crypt(app, of, Work::Encrypt, body, &am_value::json::to_string(data), "")
}

/// The body of a request as its API left it, when the API changes it : that is what the entry of the request in
/// the logs shows. `encrypt-data` puts the text of the JSON of `data` in its place, once the body is found
/// valid, and `set-redis-key` names every key as it is kept.
pub(super) fn body_left(api: SystemApi, am: &Common, body: &Bson) -> Option<Bson> {
    match api {
        SystemApi::EncryptData => {
            validation::validate("SysInternalEncryptData_Vali", body, false).ok()?;
            let mut left = body.as_document()?.clone();
            let text = am_value::json::to_string(left.get("data").filter(|data| !matches!(data, Bson::Undefined))?);
            left.insert("data", text);
            Some(Bson::Document(left))
        }
        SystemApi::SetRedisKey => {
            let Bson::Array(items) = body else { return None };
            let named = |item: &Bson| match item {
                Bson::Document(item) => {
                    let mut item = item.clone();
                    let key = item.get("key").filter(|key| is_truthy(key)).map(to_text).unwrap_or_default();
                    item.insert("key", key_of(am.user_id(), &key));
                    Bson::Document(item)
                }
                other => other.clone(),
            };
            Some(Bson::Array(items.iter().map(named).collect()))
        }
        _ => None,
    }
}

/// `decrypt-data` : the text which was encrypted, as the value its JSON stands for when it is JSON.
fn decrypt(app: &App, of: Crypt<'_>, body: &Bson) -> Outcome<Bson> {
    validation::validate("SysInternalDecryptData_Vali", body, false).map_err(Thrown::validation)?;
    let empty = Document::new();
    let body = body.as_document().unwrap_or(&empty);
    let Some(data) = body.get("data").filter(|data| !is_nullish(data)) else {
        return Ok(Bson::Null);
    };
    let text = match crypt(app, of, Work::Decrypt, body, &to_text(data), "data")? {
        Bson::String(text) if !text.is_empty() => text,
        _ => return Ok(Bson::Null),
    };
    Ok(am_value::json::parse(&text).unwrap_or(Bson::String(text)))
}

/// `hash-data` : the hash of a text as it is, of anything else as its JSON. A text hashes to what a column with
/// `hashing` stores for it.
fn hash(app: &App, of: Crypt<'_>, body: &Bson) -> Outcome<Bson> {
    let data = match body {
        Bson::String(text) => std::borrow::Cow::Borrowed(text.as_str()),
        other => std::borrow::Cow::Owned(am_value::json::to_string(other)),
    };
    crypt(app, of, Work::Hash, &Document::new(), &data, "data")
}

/// What encrypting, decrypting or hashing (`api`) answers code at once for `body`, the body the call made
/// ([`super::at_once`]) : with the default secret of the account `secret`. `None` for what the API refuses : the call
/// goes the whole way, which says it in its own words.
pub(super) fn crypt_for_code(app: &App, secret: Option<&Arc<Document>>, api: SystemApi, body: &Bson) -> Option<Bson> {
    let of = Crypt { secret };
    let made = match api {
        SystemApi::EncryptData => encrypt(app, of, body),
        SystemApi::DecryptData => decrypt(app, of, body),
        SystemApi::HashData => hash(app, of, body),
        _ => return None,
    };
    made.ok()
}

/// `get-secret-by-name` : values of the default secret of the account by their paths. Code of the account can
/// name another secret to read from. A name the default secret has no value for is read from the secrets of the
/// environment of the account ([`crate::env_secrets`]).
async fn secret(app: &App, am: &Common, body: &Bson) -> Outcome<Bson> {
    let empty = Document::new();
    let asked = body.as_document().unwrap_or(&empty);
    let Some(user_id) = am.user_id() else { return Ok(Bson::Undefined) };
    let other =
        asked.get_str("fromSecretName").ok().filter(|name| !name.is_empty() && am.internals.skip_api_access_check);
    let found = match other {
        Some(name) => app.find_one(collection::SECRETS, doc! { "name": name, "user": user_id, "active": true }).await?,
        None => context::default_secret(app, user_id).await?,
    };
    let Some(found) = found else {
        return Err(Thrown::unauthorized(plain("AM_00059")));
    };
    let parsed = app.keys_of_secret(&found)?;
    let empty_keys = Document::new();
    // The keys are read where the cache keeps them : only the values asked for are copied.
    let keys = parsed.as_ref().as_ref().unwrap_or(&empty_keys);
    validation::validate("GetSecretKeys", body, true).map_err(Thrown::validation)?;
    let answer = secret_at(keys, asked.get("keys"), asked.get_document("parentParams").ok(), false);
    Ok(match other {
        None => from_environment(app, &user_id, answer, asked.get("keys"))?,
        Some(_) => answer,
    })
}

/// What the default secret answered, with the names it had no value for read from the environment of the account
/// `user` ([`crate::env_secrets`]) : the environment is read only when a value is missing.
///
/// # Errors
///
/// [`Thrown::NotDone`] in a sandbox whose server runs a project, for a name nobody has here : the project may have it.
fn from_environment(app: &App, user: &ObjectId, answer: Bson, paths: Option<&Bson>) -> Outcome<Bson> {
    use crate::env_secrets::{is_at_the_server, needs_environment, of_account, with_environment};
    if !needs_environment(&answer, paths) {
        return Ok(answer);
    }
    let answer = with_environment(answer, paths, &of_account(app, user));
    if is_at_the_server(app) && needs_environment(&answer, paths) {
        return Err(Thrown::NotDone("a secret of the environment of the project"));
    }
    Ok(answer)
}

/// What `get-secret-by-name` answers code of the account `user` with, read at once from the secret the cache keeps
/// ([`super::at_once`]) : `body` is the body the call made (the paths it asks for, the other secret it names), `parent`
/// what `g.req.params` is for the code (an installed bundle of APIs reads its own keys first). `None` for a secret which
/// is not there, or whose keys can not be read : the call goes the whole way, which says so in its own words.
pub(super) async fn secret_for_code(app: &App, user: ObjectId, body: &Bson, parent: &Document) -> Option<Bson> {
    let asked = body.as_document()?;
    let paths = asked.get("keys")?;
    let other = asked.get_str("fromSecretName").ok().filter(|name| !name.is_empty());
    let found = match other {
        Some(name) => app.find_one(collection::SECRETS, doc! { "name": name, "user": user, "active": true }).await,
        None => context::default_secret(app, user).await,
    };
    let found = found.ok()??;
    let parsed = app.keys_of_secret(&found).ok()?;
    let keys = parsed.as_ref().as_ref().ok()?;
    let answer = secret_at(keys, Some(paths), Some(parent), false);
    Some(match other {
        None => from_environment(app, &user, answer, Some(paths)).ok()?,
        Some(_) => answer,
    })
}

/// Whether the validation of `get-secret-by-name` takes the body a call of code made : what it asks for is a path, or a
/// list of paths and of lists of the steps of a path ([`takes_paths`]).
pub(super) fn takes_secret(body: &Bson) -> bool {
    body.as_document().and_then(|body| body.get("keys")).is_some_and(takes_paths)
}

/// Whether the validation of `get-secret-by-name` takes what a call asks for : a path, or a list of paths and of
/// lists of the steps of a path (`GetSecretKeys`).
fn takes_paths(paths: &Bson) -> bool {
    match paths {
        Bson::String(_) => true,
        Bson::Array(items) => items.iter().all(|item| match item {
            Bson::String(_) => true,
            Bson::Array(steps) => steps.iter().all(|step| matches!(step, Bson::String(_))),
            _ => false,
        }),
        _ => false,
    }
}

/// Where a path of a secret is read from : the keys of the account, or a part of them (a bundle, its version).
#[derive(Clone, Copy)]
enum From<'a> {
    Keys(&'a Document),
    Value(&'a Bson),
}

impl<'a> From<'a> {
    /// The value at a path ([`get`]).
    fn at(self, path: &str) -> Option<&'a Bson> {
        match self {
            Self::Keys(keys) => get_in(keys, path),
            Self::Value(holder) => get(holder, path),
        }
    }
}

/// The values at one path, at each path of a list, or along a list of steps (`getSecretFromPath`). The keys of
/// an installed bundle of APIs come before the ones of the account.
fn secret_at(keys: &Document, paths: Option<&Bson>, parent: Option<&Document>, nested: bool) -> Bson {
    let name_of = |name: &str| parent.and_then(|parent| parent.get(name)).filter(|value| is_truthy(value)).map(to_text);
    let bundle = name_of("apiBundleName").and_then(|name| keys.get(&name));
    let bundle = bundle.filter(|bundle| is_truthy(bundle));
    let version = match (bundle, name_of("apiVersionName")) {
        (Some(Bson::Document(bundle)), Some(name)) if !bundle.is_empty() => bundle.get(&name),
        _ => None,
    };
    let at = |holder: Option<From<'_>>, path: &str| holder.and_then(|holder| holder.at(path)).cloned();
    match paths {
        Some(Bson::String(path)) => at(version.map(From::Value), path)
            .filter(|value| !matches!(value, Bson::Undefined))
            .or_else(|| at(bundle.map(From::Value), path).filter(|value| !matches!(value, Bson::Undefined)))
            .or_else(|| at(Some(From::Keys(keys)), path))
            .unwrap_or(Bson::Undefined),
        // A list inside the list : the steps of one path.
        Some(Bson::Array(steps)) if nested => {
            let along = |start: Option<From<'_>>| {
                let mut current = start;
                for step in steps {
                    current = current.and_then(|current| current.at(&to_text(step))).map(From::Value);
                }
                match current {
                    Some(From::Value(value)) if !matches!(value, Bson::Undefined) => Some(value.clone()),
                    // No step at all : the place itself.
                    Some(From::Keys(keys)) => Some(Bson::Document(keys.clone())),
                    _ => None,
                }
            };
            along(version.map(From::Value)).or_else(|| along(Some(From::Keys(keys)))).unwrap_or(Bson::Undefined)
        }
        Some(Bson::Array(paths)) => {
            Bson::Array(paths.iter().map(|path| secret_at(keys, Some(path), parent, true)).collect())
        }
        // Nothing is asked for : an installed API gets the keys of its version.
        None | Some(Bson::Null | Bson::Undefined)
            if name_of("apiBundleName").is_some() && name_of("apiVersionName").is_some() =>
        {
            version.cloned().unwrap_or(Bson::Document(Document::new()))
        }
        _ => Bson::Undefined,
    }
}

/// The value at a path of an object, as lodash reads paths (`_.get`) : `a.b`, `list[0].name`, `a['b c']`. A
/// path which is a key itself is that key.
pub(super) fn get<'a>(holder: &'a Bson, path: &str) -> Option<&'a Bson> {
    match holder {
        Bson::Document(object) => get_in(object, path),
        other => walk(other, &steps_of(path)),
    }
}

/// [`get`] in an object.
fn get_in<'a>(object: &'a Document, path: &str) -> Option<&'a Bson> {
    if let Some(value) = object.get(path) {
        return Some(value);
    }
    let steps = steps_of(path);
    let (first, rest) = steps.split_first()?;
    walk(object.get(first)?, rest)
}

/// The value along steps from a value : a key of an object, a place of a list.
fn walk<'a>(start: &'a Bson, steps: &[String]) -> Option<&'a Bson> {
    let mut current = start;
    for step in steps {
        current = match current {
            Bson::Document(object) => object.get(step)?,
            Bson::Array(items) => items.get(step.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(current)
}

/// The steps of a path, as lodash reads them : `a.b`, `list[0].name`, `a['b c']`.
fn steps_of(path: &str) -> Vec<String> {
    let mut steps: Vec<String> = Vec::new();
    let mut step = String::new();
    let mut letters = path.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '.' => steps.push(std::mem::take(&mut step)),
            '[' => {
                if !step.is_empty() {
                    steps.push(std::mem::take(&mut step));
                }
                let inside: String = letters.by_ref().take_while(|letter| *letter != ']').collect();
                let inside = inside.trim_matches(|quote| quote == '"' || quote == '\'');
                steps.push(inside.to_owned());
                // A dot after the bracket only separates.
                if letters.clone().next() == Some('.') {
                    letters.next();
                }
            }
            other => step.push(other),
        }
    }
    if !step.is_empty() || path.ends_with('.') || path.is_empty() {
        steps.push(step);
    }
    steps
}

/// The key of the cache a key of code of the account `user` is kept under : the keys of an account are its own.
fn key_of(user: Option<ObjectId>, key: &str) -> String {
    let user = user.map(|id| id.to_hex()).unwrap_or_default();
    format!("{KEY_OF_ACCOUNTS}:{user}:{KEYS_OF_CODE}:{key}")
}

/// `get-redis-key` : the values of one key, or of a list of keys, of the account `user`.
async fn get_keys(app: &App, user: Option<ObjectId>, body: &Bson) -> Outcome<Bson> {
    let asked = body.as_document().and_then(|body| body.get("keys"));
    // The keys are read where they are : only their names are made.
    let undefined = Bson::Undefined;
    let (keys, as_list): (Vec<&Bson>, bool) = match asked {
        Some(Bson::Array(keys)) => (keys.iter().collect(), true),
        Some(key) => (vec![key], false),
        None => (vec![&undefined], false),
    };
    if keys.is_empty() {
        return Ok(Bson::Array(Vec::new()));
    }
    let names: Vec<String> = keys.iter().map(|key| key_of(user, &to_text(key))).collect();
    let values = app.answers.values(&names).await.unwrap_or_default();
    let values: Vec<Bson> = values.into_iter().map(|value| value.map_or(Bson::Null, Bson::String)).collect();
    Ok(if as_list { Bson::Array(values) } else { values.into_iter().next().unwrap_or(Bson::Undefined) })
}

/// `set-redis-key` : keeps values of the account `user`, each for good or for its `ttl` seconds. The answer is what the
/// cache said to each step (`pipeline.exec()` of the Node.js backend). What it refuses, it refuses before it writes.
async fn set_keys(app: &App, user: Option<ObjectId>, body: &Bson) -> Outcome<Bson> {
    let Bson::Array(items) = body else {
        // What is no list has nothing to go through : the Node.js backend fails on it in its own words.
        return Err(Thrown::exception("sandboxReq.body is not iterable"));
    };
    let items: Vec<&Document> = items.iter().filter_map(Bson::as_document).collect();
    let mut steps: Vec<redis::Cmd> = Vec::new();
    let key =
        |item: &Document| key_of(user, &item.get("key").filter(|key| is_truthy(key)).map(to_text).unwrap_or_default());
    let value = |item: &Document| item.get("value").filter(|value| !matches!(value, Bson::Undefined)).map(to_text);
    let ttl = |item: &Document| item.get("ttl").filter(|ttl| is_truthy(ttl)).map(to_text);

    // Everything which is kept for good goes first, in one step.
    let for_good: Vec<&&Document> = items.iter().filter(|item| ttl(item).is_none()).collect();
    if !for_good.is_empty() {
        let mut step = redis::cmd("MSET");
        // A key which comes twice is set once, with its last value.
        let mut pairs: Vec<(String, String)> = Vec::new();
        for item in for_good {
            let (name, text) = (key(item), value(item).unwrap_or_else(|| "undefined".to_owned()));
            match pairs.iter_mut().find(|(known, _)| *known == name) {
                Some(pair) => pair.1 = text,
                None => pairs.push((name, text)),
            }
        }
        for (name, text) in pairs {
            step.arg(name).arg(text);
        }
        steps.push(step);
    }
    for item in &items {
        let once = item.get("NX").is_some_and(is_truthy);
        match (ttl(item), value(item)) {
            (Some(seconds), Some(text)) => {
                let mut step = redis::cmd("SET");
                step.arg(key(item)).arg(text).arg("EX").arg(seconds);
                if once {
                    step.arg("NX");
                }
                steps.push(step);
            }
            (Some(seconds), None) => {
                let mut step = redis::cmd("EXPIRE");
                step.arg(key(item)).arg(seconds);
                steps.push(step);
            }
            // Only where the key is not there yet, but for good : the Node.js backend refuses that, and
            // answers nothing.
            (None, Some(_)) if once => return Ok(Bson::Undefined),
            (None, Some(text)) => {
                let mut step = redis::cmd("SET");
                step.arg(key(item)).arg(text);
                steps.push(step);
            }
            (None, None) => {}
        }
    }
    // Nothing to keep : the cache is not asked, and said nothing.
    if steps.is_empty() {
        return Ok(Bson::Array(Vec::new()));
    }
    let Some(said) = app.answers.steps(steps).await else { return Ok(Bson::Undefined) };
    // Each step : no error, and what the cache said.
    Ok(Bson::Array(said.into_iter().map(|said| Bson::Array(vec![Bson::Null, said])).collect()))
}

/// `remove-redis-key` : forgets keys of the account `user`. What it refuses, it refuses before it forgets.
async fn remove_keys(app: &App, user: Option<ObjectId>, body: &Bson) -> Outcome<Bson> {
    if is_empty(body) {
        return Ok(Bson::Array(Vec::new()));
    }
    let keys = match body.as_document().and_then(|body| body.get("keys")) {
        Some(Bson::Array(keys)) => keys.iter().map(|key| key_of(user, &to_text(key))).collect::<Vec<String>>(),
        // What is no list can not be gone through : the words of the Node.js backend for it.
        Some(Bson::String(_)) => return Err(Thrown::exception("body.keys.map is not a function")),
        _ => return Err(Thrown::exception("Cannot read properties of undefined (reading 'map')")),
    };
    app.answers.forget(&keys).await;
    Ok(Bson::Boolean(true))
}

/// What the keys of the cache of code (`api` : `getKey`, `setKey`, `removeKey`) answer code of the account `user` at
/// once for `body`, the body the call made ([`super::at_once`]). The body is checked first, as the whole way checks it
/// ([`SystemApi::validation`]) : `None` for what is refused, and the call goes the whole way, which says it in its own
/// words. Nothing is written for a call which goes there : the APIs refuse before they write.
pub(super) async fn keys_for_code(app: &App, user: ObjectId, api: SystemApi, body: &Bson) -> Option<Bson> {
    validation::validate(api.validation()?, body, false).ok()?;
    let made = match api {
        SystemApi::GetRedisKey => get_keys(app, Some(user), body).await,
        SystemApi::SetRedisKey => set_keys(app, Some(user), body).await,
        SystemApi::RemoveRedisKey => remove_keys(app, Some(user), body).await,
        _ => return None,
    };
    made.ok()
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    #[test]
    fn a_secret_is_read_by_a_path_a_list_of_paths_or_the_steps_of_a_path() {
        let keys = bson!({
            "common": { "secret": "s3", "nested": { "deep": 7 } },
            "list": [{ "name": "first" }],
            "shop": { "v1": { "token": "of the version", "common": { "secret": "of the bundle" } }, "token": "of the bundle" },
        });
        let Bson::Document(keys) = keys else { panic!("keys") };
        let at = |paths: Bson, parent: Option<Document>| secret_at(&keys, Some(&paths), parent.as_ref(), false);
        assert_eq!(at(bson!("common.secret"), None), bson!("s3"));
        assert_eq!(at(bson!("list[0].name"), None), bson!("first"));
        assert_eq!(at(bson!("nothing.here"), None), Bson::Undefined);
        assert_eq!(at(bson!(["common.secret", "common.nested.deep", "no"]), None), bson!(["s3", 7, Bson::Undefined]));
        // A list inside the list is the steps of one path.
        assert_eq!(at(bson!([["common", "nested", "deep"], "common.secret"]), None), bson!([7, "s3"]));

        // An installed API reads the keys of its version first, then the ones of its bundle, then the account's.
        let installed = doc! { "apiBundleName": "shop", "apiVersionName": "v1" };
        assert_eq!(at(bson!("token"), Some(installed.clone())), bson!("of the version"));
        assert_eq!(at(bson!("common.secret"), Some(installed.clone())), bson!("of the bundle"));
        assert_eq!(at(bson!("common.nested.deep"), Some(installed.clone())), bson!(7));
        assert_eq!(
            secret_at(&keys, None, Some(&installed), false),
            bson!({ "token": "of the version", "common": { "secret": "of the bundle" } })
        );
        assert_eq!(secret_at(&keys, None, None, false), Bson::Undefined);
        // The steps of a path from the keys themselves, and none at all : the keys.
        assert_eq!(at(bson!([["list", "0", "name"]]), None), bson!(["first"]));
        assert_eq!(at(bson!([[]]), None), bson!([Bson::Document(keys.clone())]));
        assert_eq!(at(bson!([["nothing"]]), None), bson!([Bson::Undefined]));
    }

    /// The keys of the answers of a table have the schema it is in : who names it without one means the same table. What is
    /// no name of one table (nothing : the whole database, a pattern) stays what it was.
    #[tokio::test]
    async fn a_table_which_is_named_without_its_schema_is_the_one_of_the_default_schema() {
        let (app, _root) = crate::testing::app().await;
        let names = |kind: &str, table: &str| whole_name(&app, &doc! { "type": kind }, table);
        for (kind, table, whole) in [
            ("POSTGRE_SQL_DB", "tasks", "public.tasks"),
            ("POSTGRE_SQL_DB", "public.tasks", "public.tasks"),
            ("POSTGRE_SQL_DB", "crm.tasks", "crm.tasks"),
            ("MYSQL_DB", "tasks", "tasks"),
            ("MONGO_DB", "tasks", "tasks"),
            ("MONGO_DB", "system.views", "system.views"),
            ("NO_SUCH_KIND", "tasks", "tasks"),
        ] {
            assert_eq!(names(kind, table), whole, "{kind} {table}");
        }
        for as_given in ["", "*", "task*", "public.*", "ta?ks", "[ab]", "a.b.c", "task\\*"] {
            assert_eq!(names("POSTGRE_SQL_DB", as_given), as_given);
        }
    }

    #[test]
    fn paths_are_read_as_lodash_reads_them() {
        let holder = bson!({ "a": { "b": [{ "c": 1 }, { "c": 2 }], "d e": 3 }, "x.y": 4, "list": [5, 6] });
        assert_eq!(get(&holder, "a.b[1].c"), Some(&bson!(2)));
        assert_eq!(get(&holder, "a.b.0.c"), Some(&bson!(1)));
        assert_eq!(get(&holder, "a['d e']"), Some(&bson!(3)));
        assert_eq!(get(&holder, "x.y"), Some(&bson!(4)));
        assert_eq!(get(&holder, "list[1]"), Some(&bson!(6)));
        assert_eq!(get(&holder, "list[2]"), None);
        assert_eq!(get(&holder, "a.b.c"), None);
        assert_eq!(get(&holder, "nope.deep"), None);
    }
}
