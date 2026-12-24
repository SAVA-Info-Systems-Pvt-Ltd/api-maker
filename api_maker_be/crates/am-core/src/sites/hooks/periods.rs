//! The log profiles and the test cases (`LogProfiles`, `AmTestCases`) : what they name has to be there for their
//! account.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use super::common::{self, list_of};
use super::utility_classes::{CLASS_FOLDER, folder_of, folders_named};
use crate::app::App;
use crate::error::Thrown;
use crate::response::Envelope;
use crate::sites::generic::{Call, Hooked};
use crate::sites::models::Model;

/// The categories a log profile names APIs by (`EAPICategoryNames`).
mod category {
    pub(super) const INSTANCES: &str = "Instance APIs";
    pub(super) const CUSTOM_APIS: &str = "Custom APIs";
    pub(super) const SYSTEM_APIS: &str = "System APIs";
    pub(super) const WEB_SOCKET_EVENT: &str = "WebSocket Events";
}

/// The steps before a route.
pub(crate) async fn pre(app: &Arc<App>, call: &mut Call) -> Hooked {
    common::guid_to_id(app, call).await?;
    if !call.operation.saves() {
        return Ok(None);
    }
    // `modelDataChange`, before the validation as in the Node.js backend.
    match call.model {
        // A save which is only checked takes the default from no other.
        Model::LogProfiles if call.checking => {}
        Model::LogProfiles => only_default(app, call).await?,
        Model::AmTestCases => {
            // A change which does not say the language of the test case is in the language the test case has.
            let stored = call.old.as_ref().and_then(crate::code::language_of);
            compile_test_cases(&mut call.body, stored.as_deref()).await?;
        }
        _ => {}
    }
    if let Some(validation) = call.spec().validation {
        common::validate(app, call, validation).await?;
    }
    if call.model == Model::AmTestCases {
        test_case_names(app, call).await?;
        return Ok(None);
    }
    let body = call.body.as_document().cloned();
    let body = body.as_ref();
    let user = body.and_then(|body| body.get("user"));
    if call.model == Model::LogProfiles {
        log_profile_names(app, body, user).await?;
    }
    Ok(None)
}

/// A log profile which is the default one takes it from the others of its account (`LogProfiles.modelDataChange`).
async fn only_default(app: &App, call: &Call) -> Result<(), Thrown> {
    let Some(body) = call.body.as_document() else { return Ok(()) };
    if !body.get("isDefault").is_some_and(is_truthy) {
        return Ok(());
    }
    let filter = doc! {
        "_id": { "$nin": body.get("_id").cloned().unwrap_or(Bson::Undefined) },
        "user": body.get("user").cloned().unwrap_or(Bson::Undefined),
        "isDefault": true,
    };
    common::update_many(app, Model::LogProfiles, filter, doc! { "isDefault": false }).await
}

/// The code of the test cases of a body is compiled (`AmTestCases.modelDataChange`), each in the language it names :
/// TypeScript to JavaScript. `stored` is the language of the test case which is changed, for a body which names none.
async fn compile_test_cases(body: &mut Bson, stored: Option<&str>) -> Result<(), Thrown> {
    let one = matches!(body, Bson::Document(_));
    let cases: Vec<&mut Document> = match body {
        Bson::Array(items) => items.iter_mut().filter_map(Bson::as_document_mut).collect(),
        Bson::Document(document) => vec![document],
        _ => Vec::new(),
    };
    for case in cases {
        if case.get("testCaseCode").is_some_and(is_truthy) {
            let language = crate::code::language_of(case).or_else(|| stored.filter(|_| one).map(str::to_owned));
            common::compile_field_in(case, "testCaseCode", language.as_deref()).await?;
        }
    }
    Ok(())
}

/// The keys of an object of a body, in the order JavaScript lists them (`for (const key in object || {})`).
fn keys_of(body: Option<&Document>, field: &str) -> Vec<String> {
    match body.and_then(|body| body.get(field)) {
        Some(Bson::Document(object)) => am_value::js::object::in_js_order(object.clone()).keys().cloned().collect(),
        Some(Bson::Array(items)) => (0..items.len()).map(|index| index.to_string()).collect(),
        _ => Vec::new(),
    }
}

/// The texts of a list of the query parameters of a body.
fn texts_of(body: Option<&Document>, field: &str) -> Vec<String> {
    list_of(body, &["queryParams", field]).into_iter().map(to_text).collect()
}

/// The first part of a name made of parts (`name.split(':')[0] || ''`).
fn first_part(name: &str) -> Bson {
    Bson::String(name.split(':').next().unwrap_or_default().to_owned())
}

/// What a log profile names has to be there (`LogProfileSaveUtils.logProfileSavePreHook`) : instances, custom APIs,
/// system APIs, web socket events, events and schedulers.
async fn log_profile_names(app: &App, body: Option<&Document>, user: Option<&Bson>) -> Result<(), Thrown> {
    // The instances.
    for name in keys_of(body, "supportedApiLog") {
        common::instance_named(app, Some(&first_part(&name)), user).await?;
    }
    for name in texts_of(body, "instanceNames") {
        common::instance_named(app, Some(&Bson::String(name)), user).await?;
    }
    for field in ["databaseNames", "collectionNames", "supportedApiNames", "fields"] {
        for name in texts_of(body, field) {
            common::instance_named(app, Some(&first_part(&name)), user).await?;
        }
    }
    // The custom APIs.
    for name in keys_of(body, "functionsLog").into_iter().chain(texts_of(body, "customApiNames")).collect::<Vec<_>>() {
        common::custom_api_named(app, Some(&Bson::String(name)), user).await?;
    }
    // The system APIs, by their ids.
    for id in keys_of(body, "systemApisLog").into_iter().chain(texts_of(body, "systemApiNames")) {
        common::system_api_with_id(Some(&Bson::String(id)))?;
    }
    // The web socket events : `category:name...`.
    for event in
        keys_of(body, "webSocketEventsLog").into_iter().chain(texts_of(body, "webSocketEventNames")).collect::<Vec<_>>()
    {
        web_socket_event_target(app, &event, user).await?;
    }
    // The events.
    for name in keys_of(body, "eventLog").into_iter().chain(texts_of(body, "eventNames")).collect::<Vec<_>>() {
        common::event_named(app, Some(&Bson::String(name)), user).await?;
    }
    // The schedulers.
    for name in keys_of(body, "schedulersLog").into_iter().chain(texts_of(body, "schedulerNames")).collect::<Vec<_>>() {
        common::scheduler_named(app, Some(&Bson::String(name)), user).await?;
    }
    Ok(())
}

/// What an entry of the web socket events of a log profile names has to be there (`validateWebSocketEventNames`).
async fn web_socket_event_target(app: &App, event: &str, user: Option<&Bson>) -> Result<(), Thrown> {
    let parts: Vec<&str> = event.split(':').collect();
    // `apiArr[n]` : `undefined` past the end.
    let part = |index: usize| parts.get(index).map_or(Bson::Undefined, |part| Bson::String((*part).to_owned()));
    match parts.first().copied().unwrap_or_default() {
        category::INSTANCES => common::instance_named(app, Some(&part(1)), user).await,
        category::CUSTOM_APIS => common::custom_api_named(app, Some(&part(1)), user).await,
        category::SYSTEM_APIS => common::system_api_named(Some(&part(1))),
        category::WEB_SOCKET_EVENT => common::web_socket_event_named(app, Some(&part(1)), user).await,
        _ => Ok(()),
    }
}

/// The custom API or the utility class a test case tests has to be there (`TestCaseSaveUtils`).
async fn test_case_names(app: &App, call: &mut Call) -> Result<(), Thrown> {
    let of_a_pull = common::of_a_pull(call);
    let Some(body) = call.body.as_document_mut() else { return Ok(()) };
    match body.get_str("testCaseType").ok() {
        Some("CUSTOM_APIS") => common::custom_api_named(app, body.get("customApiName"), body.get("user")).await,
        Some("UTILITY_CLASS") => class_of_test_case(app, body, call.old.as_ref(), of_a_pull).await,
        _ => Ok(()),
    }
}

/// The utility class a test case tests, by its name, or as code imports it (`cloud/AccessUtils`) : its name and its folder
/// ([`CLASS_FOLDER`]) are kept. Two classes of one name need the folder : a new test case, and one which gets another class,
/// says which one it is for (a pull takes what the repository holds, `of_a_pull`). `old` : the test case as it was.
async fn class_of_test_case(
    app: &App,
    body: &mut Document,
    old: Option<&Document>,
    of_a_pull: bool,
) -> Result<(), Thrown> {
    let given = body.get("utilityClassName").cloned().unwrap_or(Bson::Undefined);
    let said = given.as_str().unwrap_or_default().trim().trim_matches('/').to_owned();
    let (mut folder, name) = match said.rsplit_once('/') {
        Some((folder, name)) => (Some(folder_of(Some(&Bson::from(folder)))), Bson::from(name)),
        None => {
            (body.get(CLASS_FOLDER).filter(|said| is_truthy(said)).map(|said| folder_of(Some(said))), given.clone())
        }
    };
    let there = folders_named(app, body.get("user").cloned().unwrap_or(Bson::Undefined), name.clone()).await?;
    // The folder of another class than the one it names now : the panel sends the name alone.
    let is_of_old = |key: &str, value: &str| old.and_then(|old| old.get_str(key).ok()) == Some(value);
    let is_same = name.as_str().is_some_and(|name| is_of_old("utilityClassName", name));
    if folder.is_none() && is_same {
        folder = there.iter().find(|folder| is_of_old(CLASS_FOLDER, folder)).cloned();
    }
    let full = |folder: &String| format!("{folder}{}", to_text(&name));
    let not_found = || format!("Unable to find utility class with name [{}].", common::js_text(Some(&given)));
    match &folder {
        _ if there.is_empty() => return Err(common::js_error("Error", not_found())),
        Some(folder) if !there.contains(folder) => {
            let others = there.iter().map(full).collect::<Vec<_>>().join(", ");
            return Err(common::js_error("Error", format!("{} There is : {others}.", not_found())));
        }
        None if there.len() > 1 && !is_same && !of_a_pull => {
            let names = there.iter().map(full).collect::<Vec<_>>().join(" or ");
            return Err(common::bad_request(format!(
                "{} utility classes are named {} : say which one this test case is for with its folder, utilityClassName: {names}.",
                there.len(),
                to_text(&name)
            )));
        }
        _ => {}
    }
    body.insert("utilityClassName", name);
    match folder {
        Some(folder) => {
            body.insert(CLASS_FOLDER, folder);
        }
        None if old.is_some_and(|old| old.get(CLASS_FOLDER).is_some_and(is_truthy)) => {
            body.insert(CLASS_FOLDER, Bson::Null);
        }
        None => {
            body.remove(CLASS_FOLDER);
        }
    }
    Ok(())
}

/// The steps after a route.
pub(crate) async fn post(app: &Arc<App>, call: &mut Call, answer: &mut Envelope) -> Hooked {
    match call.model {
        Model::LogProfiles | Model::AmTestCases => super::local_client::data_modified(app, call, answer).await,
        _ => Ok(None),
    }
}
