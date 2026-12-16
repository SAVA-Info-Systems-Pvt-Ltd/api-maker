//! Models whose steps are few : security reports, the log of made indexes, deployment hooks, engine webhooks, the
//! tokens of local clients, the states of the page of API testing, and the models without steps (logs, system logs,
//! dashboards).

use std::sync::Arc;

use bson::{Bson, Document};

use am_value::js::value::{is_truthy, to_text};

use super::common;
use crate::app::App;
use crate::error::Thrown;
use crate::response::Envelope;
use crate::sites::generic::{Call, Hooked, Operation};
use crate::sites::models::Model;

/// A secret value the panel sends encrypted for the way (plain inside its encrypted channel, `secure`), kept
/// encrypted for the database (`decryptAndEncryptUserPassBeforeSave`). What can not be read is left out.
pub(crate) fn reencrypt_for_database(app: &App, secure: bool, document: &mut Document, field: &str) {
    let plain = if secure {
        document.get(field).filter(|value| !am_value::js::value::is_nullish(value)).map(to_text)
    } else {
        let sent = document.get(field).map(to_text).unwrap_or_else(|| "undefined".to_owned());
        crate::sites::from_the_panel(app, false, &sent)
    };
    match plain.and_then(|plain| app.encrypt_for_database(&plain).ok()) {
        Some(encrypted) => {
            document.insert(field, encrypted);
        }
        None => {
            document.remove(field);
        }
    }
}

/// Re-encrypts a secret field of the body of a save : of every document of a `POST`, and of a change or a
/// replacement when it carries one.
pub(crate) fn reencrypt_body(app: &App, call: &mut Call, field: &str) {
    let secure = call.secure;
    match call.operation {
        Operation::Create => match &mut call.body {
            Bson::Array(items) => {
                for item in items.iter_mut().filter_map(Bson::as_document_mut) {
                    reencrypt_for_database(app, secure, item, field);
                }
            }
            Bson::Document(document) => reencrypt_for_database(app, secure, document, field),
            _ => {}
        },
        Operation::Change | Operation::Replace if call.id.is_some() => {
            if let Some(document) = call.body_document_mut()
                && document.get(field).is_some_and(is_truthy)
            {
                reencrypt_for_database(app, secure, document, field);
            }
        }
        _ => {}
    }
}

/// The secret of an engine webhook, kept encrypted. What is empty or can not be read is left out, so that the webhook is
/// refused for having no secret (or keeps the one it has when it is edited) : a webhook whose secret reads as nothing could
/// never be called, and whoever made it would not be told.
fn engine_hook_secret(app: &App, call: &mut Call) {
    if let Some(document) = call.body_document_mut()
        && !document.get("hookSecret").is_some_and(is_truthy)
    {
        document.remove("hookSecret");
    }
    reencrypt_body(app, call, "hookSecret");
    let Ok(empty) = app.encrypt_for_database("") else { return };
    let mut leave_out_what_reads_as_nothing = |document: &mut Document| {
        if document.get_str("hookSecret").is_ok_and(|secret| secret == empty) {
            document.remove("hookSecret");
        }
    };
    match &mut call.body {
        Bson::Array(items) => {
            items.iter_mut().filter_map(Bson::as_document_mut).for_each(&mut leave_out_what_reads_as_nothing);
        }
        Bson::Document(document) => leave_out_what_reads_as_nothing(document),
        _ => {}
    }
}

/// Leaves a secret field out of the documents of an answer (`deletePass`).
pub(crate) fn leave_out(answer: &mut Envelope, field: &str) {
    if !crate::sites::generic::has_data(answer) {
        return;
    }
    match answer.get_mut("data") {
        Some(Bson::Array(items)) => {
            for item in items.iter_mut().filter_map(Bson::as_document_mut) {
                if item.get(field).is_some_and(is_truthy) {
                    item.remove(field);
                }
            }
        }
        Some(Bson::Document(document)) if document.get(field).is_some_and(is_truthy) => {
            document.remove(field);
        }
        _ => {}
    }
}

/// The steps before a route.
pub(crate) async fn pre(app: &Arc<App>, call: &mut Call) -> Hooked {
    match call.model {
        Model::Logs | Model::AmSystemLogs | Model::AdminDashboards => return Ok(None),
        _ => common::guid_to_id(app, call).await?,
    }
    // The version of the engine is the business of the administrator of the account, as its page is.
    if call.model == Model::EngineHooks
        && call.person.as_ref().is_some_and(|person| person.get_str("userType").ok() == Some("DEVELOPER"))
    {
        return Err(Thrown::forbidden(crate::sites::engine_hooks::NOT_FOR_DEVELOPERS));
    }
    if !call.operation.saves() {
        return Ok(None);
    }
    match call.model {
        Model::DeploymentHooks => reencrypt_body(app, call, "hookSecret"),
        Model::EngineHooks => engine_hook_secret(app, call),
        Model::LocalClientSyncTokens => reencrypt_body(app, call, "syncToken"),
        _ => {}
    }
    if let Some(validation) = call.spec().validation {
        common::validate(app, call, validation).await?;
    }
    Ok(None)
}

/// The steps after a route.
pub(crate) async fn post(app: &Arc<App>, call: &mut Call, answer: &mut Envelope) -> Hooked {
    match call.model {
        Model::EngineHooks => {
            leave_out(answer, "hookSecret");
            Ok(None)
        }
        Model::DeploymentHooks => {
            if matches!(
                call.operation,
                Operation::ById
                    | Operation::All
                    | Operation::Query
                    | Operation::Change
                    | Operation::Replace
                    | Operation::Remove
            ) {
                leave_out(answer, "hookSecret");
            }
            Ok(None)
        }
        Model::LocalClientSyncTokens => {
            if matches!(
                call.operation,
                Operation::ById
                    | Operation::All
                    | Operation::Query
                    | Operation::Change
                    | Operation::Replace
                    | Operation::Remove
            ) {
                leave_out(answer, "syncToken");
            }
            Ok(None)
        }
        Model::AmApiTestingStates => {
            if call.operation == Operation::Create {
                super::testing_states::trim_auto_entries(app, answer.get("data").and_then(Bson::as_document)).await;
            }
            if super::testing_states::concerns_git(call, answer) {
                return super::local_client::data_modified(app, call, answer).await;
            }
            Ok(None)
        }
        Model::AmSecurityReports => super::local_client::data_modified(app, call, answer).await,
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    #[test]
    fn secret_fields_are_left_out_of_answers() {
        let mut answer = doc! { "success": true, "data": [{ "hookSecret": "s", "a": 1 }, { "a": 2 }] };
        leave_out(&mut answer, "hookSecret");
        assert_eq!(answer.get_array("data").expect("data")[0], Bson::Document(doc! { "a": 1 }));
    }
}
