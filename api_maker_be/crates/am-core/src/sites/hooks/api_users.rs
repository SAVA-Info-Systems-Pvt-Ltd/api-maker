//! The API users of an account (`ApiUsers`, `ApiUsersMUtils`, `ApiUserSaveUtils`) : the password of an API user is a
//! key of the default secret of the account, which a request has to name (`apiUserPasswordPath`) : no request types a
//! password. Another key notes when the password changed (the tokens made before are refused from then on); a user
//! whose password is in the default secret keeps none; the groups it names have to be there.
//!
//! An API user which still holds a password of its own (made before passwords had to be in the secret, or read from a
//! repository written then) keeps it, encrypted for the database and never answered, until a save names a key.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::is_truthy;

use super::common::{self, list_of};
use super::simple::{leave_out, reencrypt_for_database};
use crate::app::App;
use crate::error::Thrown;
use crate::response::Envelope;
use crate::sites::generic::{self, Call, Hooked, Operation, Origin};
use crate::sites::models::Model;

/// The key of the secret a request has to name.
const NAME_THE_KEY: &str =
    "Please select the password path of the API user : the key of your default secret which holds its password.";
/// The password a request may not type.
const NO_PASSWORD: &str = "The password of an API user can not be sent : keep it in your default secret and send its key as 'apiUserPasswordPath'.";

/// What a request may save of the password of an API user : never a password, and a key of the secret whenever it says
/// nothing else about the password (a new API user, a whole document). A request which changes other fields names no key.
fn refused_password(item: &Document, whole: bool) -> Option<&'static str> {
    if item.get("password").is_some_and(is_truthy) {
        return Some(NO_PASSWORD);
    }
    let named = item.get("apiUserPasswordPath");
    (named.is_some_and(|path| !is_truthy(path)) || (whole && named.is_none())).then_some(NAME_THE_KEY)
}

/// A key of the secret named : that is where the password is from now on, none is kept.
fn password_from_the_secret(item: &mut Document) {
    if item.get("apiUserPasswordPath").is_some_and(is_truthy) {
        item.insert("enablePasswordPath", true);
        item.insert("password", Bson::Null);
    }
}

/// The steps before a route.
pub(crate) async fn pre(app: &Arc<App>, call: &mut Call) -> Hooked {
    common::guid_to_id(app, call).await?;
    if !call.operation.saves() {
        return Ok(None);
    }
    // A pull and the local client save what a repository holds, which may be older than this rule.
    if call.origin == Origin::Request {
        let whole = matches!(call.operation, Operation::Create | Operation::Replace);
        let refused = match &call.body {
            Bson::Array(items) => {
                items.iter().filter_map(Bson::as_document).find_map(|item| refused_password(item, whole))
            }
            Bson::Document(item) => refused_password(item, whole),
            _ => None,
        };
        if let Some(message) = refused {
            return Err(Thrown::bad_request(message));
        }
    }
    // `validation` : the password, encrypted for the database.
    let secure = call.secure;
    match call.operation {
        Operation::Create => match &mut call.body {
            Bson::Array(items) => {
                for item in items.iter_mut().filter_map(Bson::as_document_mut) {
                    if item.get("password").is_some_and(is_truthy) {
                        reencrypt_for_database(app, secure, item, "password");
                    }
                }
            }
            Bson::Document(item) if item.get("password").is_some_and(is_truthy) => {
                reencrypt_for_database(app, secure, item, "password");
            }
            _ => {}
        },
        _ if call.id.is_some() => {
            if let Some(item) = call.body_document_mut()
                && item.get("password").is_some_and(is_truthy)
            {
                reencrypt_for_database(app, secure, item, "password");
            }
        }
        _ => {}
    }
    common::validate(app, call, "MongooseApiUsers").await?;
    // `apiUserSavePreHook`.
    let key_changed = key_of_the_secret_changed(app, call).await?;
    if let Bson::Array(items) = &mut call.body {
        items.iter_mut().filter_map(Bson::as_document_mut).for_each(password_from_the_secret);
    }
    if let Some(body) = call.body_document_mut() {
        if body.get("password").is_some_and(is_truthy) || key_changed {
            body.insert("apiUserPasswordChangedAt", bson::DateTime::now());
        }
        password_from_the_secret(body);
        if body.get("enablePasswordPath").is_some_and(is_truthy) {
            body.insert("password", Bson::Null);
        }
    }
    if let Some(body) = call.body_document().cloned() {
        for name in list_of(Some(&body), &["groupNames"]) {
            group_must_exist(app, name, body.get("user")).await?;
        }
    }
    Ok(None)
}

/// Whether a save of a stored API user gives it another password : it names a key of the secret, and the API user held a
/// password of its own or the key of another one. The tokens made with the old password stop working then.
async fn key_of_the_secret_changed(app: &App, call: &Call) -> Result<bool, Thrown> {
    let (Some(id), Some(body)) = (call.id.as_ref(), call.body_document()) else { return Ok(false) };
    let Some(named) = body.get("apiUserPasswordPath").filter(|path| is_truthy(path)) else { return Ok(false) };
    let stored = generic::find_by_id_in_database(app, call.model, &Bson::String(id.clone())).await?;
    Ok(stored.is_some_and(|stored| {
        stored.get("password").is_some_and(is_truthy) || stored.get("apiUserPasswordPath") != Some(named)
    }))
}

/// The group has to be one of the account (`throwErrorForGroupName`).
async fn group_must_exist(app: &App, name: &Bson, user: Option<&Bson>) -> Result<(), Thrown> {
    let filter = doc! { "name": name.clone(), "user": user.cloned().unwrap_or(Bson::Undefined) };
    let filter = generic::cast_filter(Model::Groups, &filter)?;
    let found = generic::documents(app, Model::Groups)
        .await
        .find_one(filter)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    if found.is_none() {
        return Err(common::js_error(
            "Error",
            format!("Unable to find group with name [{}].", common::js_text(Some(name))),
        ));
    }
    Ok(())
}

/// The steps after a route.
pub(crate) async fn post(app: &Arc<App>, call: &mut Call, answer: &mut Envelope) -> Hooked {
    if matches!(
        call.operation,
        Operation::ById
            | Operation::All
            | Operation::Query
            | Operation::Change
            | Operation::Replace
            | Operation::Remove
    ) {
        leave_out(answer, "password");
    }
    super::local_client::data_modified(app, call, answer).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_names_a_key_of_the_secret_and_never_types_a_password() {
        // A new API user, or a whole document : a key, and no password.
        let key = doc! { "name": "App", "apiUserPasswordPath": "common.apiUserPasswords.app" };
        assert_eq!(refused_password(&key, true), None);
        assert_eq!(refused_password(&doc! { "name": "App" }, true), Some(NAME_THE_KEY));
        assert_eq!(refused_password(&doc! { "apiUserPasswordPath": "" }, true), Some(NAME_THE_KEY));
        assert_eq!(refused_password(&doc! { "apiUserPasswordPath": Bson::Null }, true), Some(NAME_THE_KEY));
        let typed = doc! { "apiUserPasswordPath": "common.a", "password": "secret" };
        assert_eq!(refused_password(&typed, true), Some(NO_PASSWORD));

        // A change of other fields says nothing about the password. It may not take the key away, or type a password.
        assert_eq!(refused_password(&doc! { "groupNames": ["Default"] }, false), None);
        assert_eq!(refused_password(&doc! { "apiUserPasswordPath": "" }, false), Some(NAME_THE_KEY));
        assert_eq!(refused_password(&doc! { "password": "secret" }, false), Some(NO_PASSWORD));
        // The form of the panel sends an empty password when it has none.
        assert_eq!(refused_password(&doc! { "password": Bson::Null, "apiUserPasswordPath": "common.a" }, false), None);
    }

    #[test]
    fn a_key_of_the_secret_named_is_where_the_password_is_and_none_is_kept() {
        let mut item = doc! { "password": "old", "enablePasswordPath": false, "apiUserPasswordPath": "common.a" };
        password_from_the_secret(&mut item);
        assert_eq!(item.get_bool("enablePasswordPath").ok(), Some(true));
        assert_eq!(item.get("password"), Some(&Bson::Null));

        // No key : what a stored API user says of its password stays.
        let mut item = doc! { "groupNames": ["Default"] };
        password_from_the_secret(&mut item);
        assert_eq!(item, doc! { "groupNames": ["Default"] });
    }
}
