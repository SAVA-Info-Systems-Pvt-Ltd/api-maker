//! The secrets of an account (`Secrets`, `SecretsMUtils`) : the code of the keys arrives encrypted for the way,
//! is compiled and run by the server itself ([`super::code`]), and what it exports is kept as the keys; the keys, the code
//! and its JavaScript are kept encrypted for the database. One secret of an account is its default : the first
//! one is, and a new default takes the place of the old one once its code ran; the default can not be removed, a
//! save which fails gives the default back, and a save which leaves the account without one makes one again. API
//! users whose password is a value of the keys which changed have their password changed from then on. Every save
//! drops every cache. The code goes back to the panel encrypted for the way, the keys never. Inside the encrypted channel
//! of the panel the code comes and goes as it is.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use super::common;
use crate::app::App;
use crate::consts::status;
use crate::error::Thrown;
use crate::response::Envelope;
use crate::sites::generic::{self, Call, Hooked, Operation};
use crate::sites::models::Model;

fn encrypt_for_database(app: &App, text: &str) -> Result<String, Thrown> {
    app.encrypt_for_database(text).map_err(|error| Thrown::exception(error.to_string()))
}

/// The steps before a route.
pub(crate) async fn pre(app: &Arc<App>, call: &mut Call) -> Hooked {
    common::guid_to_id(app, call).await?;
    if call.operation.saves() {
        keys_of_code(app, call).await?;
        common::validate(app, call, "MongooseSecrets").await?;
    }
    if call.operation == Operation::Remove {
        // `secretDeleteBefore` : the default secret stays. The id is read as `{ _id: id }` by `findById`, which
        // takes the id of an object : no id is an object which is no id.
        let Some(id) = call.id.clone() else {
            let message = "Cast to ObjectId failed for value \"{ _id: undefined }\" (type Object) at path \"_id\" for model \"am_secrets\"";
            let reason = "input must be a 24 character hex string, 12 byte Uint8Array, or an integer";
            return Err(Thrown::Errors(vec![doc! {
                "stringValue": "\"{ _id: undefined }\"", "valueType": "Object", "kind": "ObjectId", "value": {}, "path": "_id",
                "reason": { "stack": format!("BSONError: {reason}"), "message": reason }, "name": "CastError", "message": message,
            }]));
        };
        let Some(secret) = generic::find_one(app, Model::Secrets, &doc! { "_id": id }, None).await? else {
            return Err(common::read_of_nothing("null", "isDefault"));
        };
        if secret.get("isDefault").is_some_and(is_truthy) {
            return Ok(Some(generic::refusal(
                status::BAD_REQUEST,
                "Delete operation is not allowed for default secret.",
            )));
        }
    }
    Ok(None)
}

/// `modelDataChangePreHook` : the default, the code run, the encryption, the passwords of API users.
async fn keys_of_code(app: &Arc<App>, call: &mut Call) -> Result<(), Thrown> {
    let secure = call.secure;
    let account = common::account_of_save(app, call).await?;
    let id = call
        .body_document()
        .and_then(|body| body.get("_id"))
        .filter(|id| is_truthy(id))
        .cloned()
        .or_else(|| call.id.clone().map(Bson::String));
    let creates = call.operation == Operation::Create;
    let Some(body) = call.body_document_mut() else { return Ok(()) };
    if creates && !body.get("isDefault").is_some_and(is_truthy) {
        let filter = generic::cast_filter(
            Model::Secrets,
            &doc! { "user": body.get("user").cloned().unwrap_or(Bson::Undefined), "isDefault": true },
        )?;
        let default = generic::documents(app, Model::Secrets)
            .await
            .find_one(filter)
            .await
            .map_err(|error| Thrown::exception(error.to_string()))?;
        if default.is_none() {
            // The first secret of an account is its default.
            body.insert("isDefault", true);
        }
    }
    if creates && !body.get("keysCode").is_some_and(is_truthy) {
        return Err(Thrown::Errors(vec![
            doc! { "code": status::BAD_REQUEST, "message": "Please provide 'keysCode' field." },
        ]));
    }
    if let Some(sent) = body.get("keysCode").filter(|code| is_truthy(code)).map(to_text) {
        let code = crate::sites::from_the_panel(app, secure, &sent).unwrap_or_default();
        if code.is_empty() {
            return Err(Thrown::Errors(vec![
                doc! { "code": status::BAD_REQUEST, "message": "Invalid 'keysCode' provided." },
            ]));
        }
        // The code of a secret is TypeScript, and the server runs it itself, as all settings.
        let made = common::compiled(&code).await?;
        let user = account.or_thrown()?;
        let output = super::code::exported(app, "SECRET_JSON", user, &made).await?;
        match output {
            // `JSON.stringify(undefined)` is no text : no keys are kept.
            Bson::Undefined => {
                body.remove("keys");
            }
            output => {
                body.insert("keys", encrypt_for_database(app, &am_value::json::to_string(&output))?);
            }
        }
        body.insert("keysCode", encrypt_for_database(app, &code)?);
        body.insert("keysCodeJS", encrypt_for_database(app, &made.code)?);
        body.insert("keysCodeMap", encrypt_for_database(app, &made.map)?);
    }
    let from_request = body.clone();
    passwords_changed_at(app, &from_request, id.as_ref()).await?;
    // Last, once the code of the new default ran : what failed before this leaves the old default as it was.
    if from_request.get("isDefault").is_some_and(is_truthy) {
        // The account the body names, else the one of the stored secret : a save of `{ isDefault: true }` alone, by
        // the id of the secret, names none.
        let owner = from_request
            .get("user")
            .filter(|user| is_truthy(user))
            .cloned()
            .or_else(|| account.found().and_then(|user| user.get("_id")).cloned());
        call.took_default_from = remove_default_from_all(app, owner, id.as_ref()).await?;
    }
    Ok(())
}

/// Takes the default away from the other secrets of the account `user` (`removeDefaultFromAllSecrets`) : the ids of
/// those it was taken from. `id` is the secret which is saved.
async fn remove_default_from_all(app: &App, user: Option<Bson>, id: Option<&Bson>) -> Result<Vec<Bson>, Thrown> {
    let mut filter = doc! { "user": user.unwrap_or(Bson::Undefined), "isDefault": true };
    if let Some(id) = id {
        filter.insert("_id", doc! { "$nin": [id.clone()] });
    }
    let filter = generic::cast_filter(Model::Secrets, &filter)?;
    let secrets = generic::documents(app, Model::Secrets).await;
    let defaults = crate::db::all(secrets.find(filter).projection(doc! { "_id": 1 }))
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    let taken: Vec<Bson> = defaults.iter().filter_map(|secret| secret.get("_id")).cloned().collect();
    if taken.is_empty() {
        return Ok(taken);
    }
    set_default(app, &taken, false).await?;
    Ok(taken)
}

/// Sets the default of secrets, by their ids.
async fn set_default(app: &App, ids: &[Bson], default: bool) -> Result<(), Thrown> {
    let Some(mongoose) = am_models::model(Model::Secrets.spec().collection) else { return Ok(()) };
    let update =
        crate::sites::with_models(|context| am_models::update(&mongoose, &doc! { "isDefault": default }, context))
            .map_err(|error| generic::cast_error(&error))?;
    let filter = doc! { "_id": { "$in": ids.to_vec() } };
    generic::documents(app, Model::Secrets)
        .await
        .update_many(filter, update)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    generic::written(app, Model::Secrets).await;
    Ok(())
}

/// Makes a secret of an account its default when none is : the active one named `Default`, else the oldest active
/// one, else the oldest one. `false` when the account has no secret at all.
///
/// # Errors
///
/// What the database said.
pub(crate) async fn ensure_default(app: &App, user: &Bson) -> Result<bool, Thrown> {
    let filter = generic::cast_filter(Model::Secrets, &doc! { "user": user.clone() })?;
    let secrets = generic::documents(app, Model::Secrets).await;
    let found = crate::db::all(secrets.find(filter).projection(doc! { "name": 1, "isDefault": 1, "active": 1 }))
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    if found.iter().any(|secret| secret.get("isDefault").is_some_and(is_truthy)) {
        return Ok(true);
    }
    // The ids of objects grow with time : the smallest is the oldest.
    let oldest = |secrets: &mut dyn Iterator<Item = &Document>| {
        secrets.filter_map(|secret| secret.get_object_id("_id").ok()).min()
    };
    let active = |secret: &&Document| secret.get("active").is_none_or(is_truthy);
    let chosen = oldest(
        &mut found.iter().filter(active).filter(|secret| secret.get_str("name").is_ok_and(|name| name == "Default")),
    )
    .or_else(|| oldest(&mut found.iter().filter(active)))
    .or_else(|| oldest(&mut found.iter()));
    let Some(chosen) = chosen else { return Ok(false) };
    set_default(app, &[Bson::ObjectId(chosen)], true).await?;
    tracing::warn!(
        user = %to_text(user),
        secret = %chosen,
        "the account had no default secret : one is made its default"
    );
    Ok(true)
}

/// A save which did not write : the secrets it took the default from get it back.
pub(crate) async fn failed(app: &Arc<App>, call: &mut Call) {
    let taken = std::mem::take(&mut call.took_default_from);
    if taken.is_empty() {
        return;
    }
    if let Err(thrown) = set_default(app, &taken, true).await {
        tracing::error!(?thrown, "the default secret could not be given back after a save which failed");
    }
}

/// The account of a secret which was saved : the one of the body, else of what was saved, else of the stored one.
async fn account_of_saved(app: &App, call: &Call, answer: &Envelope) -> Result<Option<Bson>, Thrown> {
    let named = |document: Option<&Document>| {
        document.and_then(|document| document.get("user")).filter(|user| is_truthy(user)).cloned()
    };
    if let Some(user) = named(call.body_document()).or_else(|| named(answer.get_document("data").ok())) {
        return Ok(Some(user));
    }
    let Some(id) = call.id.clone() else { return Ok(None) };
    let stored = generic::find_by_id_in_database(app, Model::Secrets, &Bson::String(id)).await?;
    Ok(named(stored.as_ref()))
}

/// The parsed keys of a secret as it is stored (`setKeysParsedObjectInSecret`).
fn parsed_keys(app: &App, secret: &Document) -> Bson {
    let stored = secret.get_str("keys").unwrap_or_default();
    let text = am_crypto::fixed_iv::decrypt(stored, &app.settings.am.pass_db_encrypt_decrypt).unwrap_or_default();
    am_value::json::parse(&text).unwrap_or(Bson::Document(Document::new()))
}

/// API users whose password is a value of the keys which the save changes : their password changed now
/// (`setApiUsersPasswordChangedAtBasedOnSecretValues`).
async fn passwords_changed_at(app: &App, from_request: &Document, id: Option<&Bson>) -> Result<(), Thrown> {
    if !from_request.get("keysCode").is_some_and(is_truthy) {
        return Ok(());
    }
    let Some(id) = id else { return Ok(()) };
    let Some(stored) = generic::find_by_id_in_database(app, Model::Secrets, id).await? else { return Ok(()) };
    let (old, new) = (parsed_keys(app, &stored), parsed_keys(app, from_request));
    let filter = doc! { "user": from_request.get("user").cloned().unwrap_or(Bson::Undefined), "active": true };
    let api_users = generic::find(app, Model::ApiUsers, &filter, None, None, None, None).await?;
    let value = |keys: &Bson, path: &str| {
        crate::instance::schema::value_at(keys, path).filter(|value| is_truthy(value)).map(to_text).unwrap_or_default()
    };
    let mut changed: Vec<Bson> = Vec::new();
    for api_user in &api_users {
        let path = api_user.get("apiUserPasswordPath").filter(|path| is_truthy(path)).map(to_text);
        let (true, Some(path)) = (api_user.get("enablePasswordPath").is_some_and(is_truthy), path) else { continue };
        if value(&old, &path) != value(&new, &path) {
            changed.extend(api_user.get("_id").cloned());
        }
    }
    if changed.is_empty() {
        return Ok(());
    }
    let Some(mongoose) = am_models::model(Model::ApiUsers.spec().collection) else { return Ok(()) };
    let update = crate::sites::with_models(|context| {
        am_models::update(&mongoose, &doc! { "apiUserPasswordChangedAt": bson::DateTime::now() }, context)
    })
    .map_err(|error| generic::cast_error(&error))?;
    generic::documents(app, Model::ApiUsers)
        .await
        .update_many(doc! { "_id": { "$in": changed } }, update)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    generic::written(app, Model::ApiUsers).await;
    Ok(())
}

/// The steps after a route.
pub(crate) async fn post(app: &Arc<App>, call: &mut Call, answer: &mut Envelope) -> Hooked {
    let secure = call.secure;
    if call.operation.saves() {
        // A save which took the default away (`isDefault: false`, a replacement without it) : another is made it.
        call.took_default_from.clear();
        // What it wrote stays written : what fails here is logged.
        let user = account_of_saved(app, call, answer).await;
        let ensured = match user {
            Ok(Some(user)) => ensure_default(app, &user).await.map(|_| ()),
            Ok(None) => Ok(()),
            Err(thrown) => Err(thrown),
        };
        if let Err(thrown) = ensured {
            tracing::error!(?thrown, "the default secret of the account could not be checked after a save");
        }
        // `modelDataChangePostHook` : the users of tokens, the connection strings, the answers : all of it.
        common::flush_all_caches(app).await;
    }
    if matches!(call.operation, Operation::All | Operation::ById | Operation::Query) && generic::has_data(answer) {
        let transfer = |secret: &mut Document| {
            if let Some(stored) = secret.get("keysCode").filter(|code| is_truthy(code)).map(to_text) {
                let plain = am_crypto::fixed_iv::decrypt(&stored, &app.settings.am.pass_db_encrypt_decrypt)
                    .ok()
                    .filter(|plain| !plain.is_empty());
                let sent = plain.and_then(|plain| crate::sites::for_the_panel(app, secure, &plain).ok());
                secret.insert("keysCode", sent.unwrap_or_default());
            }
            secret.remove("keys");
            secret.remove("keysParsedObj");
        };
        match answer.get_mut("data") {
            Some(Bson::Array(secrets)) => secrets.iter_mut().filter_map(Bson::as_document_mut).for_each(transfer),
            Some(Bson::Document(secret)) => transfer(secret),
            _ => {}
        }
    }
    Ok(None)
}
