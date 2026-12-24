//! The utility classes of the accounts (`UtilityClasses`) : their code in versions, compiled and declared for the
//! editors, their folder, the test cases which name them, and the answers of the code which may use them.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use super::common::{self, Declarations};
use crate::app::{App, collection};
use crate::error::Thrown;
use crate::response::Envelope;
use crate::sites::generic::{self, Call, Hooked, Operation, Origin};
use crate::sites::models::Model;

/// The folder of a utility class which names none (`EvalUtils.UTILITY_INITIAL`).
pub(crate) const UTILITY_INITIAL: &str = "utils/";
/// The folder of the class a test case tests ([`folder_of`]), next to its name : two classes of one name are told apart by
/// it. A test case which says none tests the class which has the name.
pub(crate) const CLASS_FOLDER: &str = "utilityClassFolderPath";

/// The steps before a route.
pub(crate) async fn pre(app: &Arc<App>, call: &mut Call) -> Hooked {
    common::guid_to_id(app, call).await?;
    if !call.operation.saves() {
        return Ok(None);
    }
    if let Some(validation) = call.spec().validation {
        common::validate(app, call, validation).await?;
    }
    model_data_change(app, call).await?;
    Ok(None)
}

/// `UtilityClasses.modelDataChange` : the folder it is in, its versions compiled and declared, its name a name of
/// JavaScript.
async fn model_data_change(app: &App, call: &mut Call) -> Result<(), Thrown> {
    // A pull of git does not make the declarations of what it writes (`DH.isGitPullStarted`); the local client,
    // which saves as a pull saves, gets them made.
    let declarations = if common::of_a_pull(call) { Declarations::OfGitPull } else { Declarations::Made };
    let operation = call.operation;
    let id = call.id.clone();
    // A change which does not say the language of the class is in the language the class has : its code is compiled
    // (or kept as written) as that language.
    let stored_language = call.old.as_ref().and_then(crate::code::language_of);
    let Some(body) = call.body.as_document_mut() else {
        // A list : the Node.js backend fails on the versions of the list itself.
        return common::settle_versions_declaring(operation, &mut Document::new(), "utilityClassCode", declarations)
            .await;
    };
    if matches!(operation, Operation::Change | Operation::Replace)
        && crate::code::language_of(body).is_none()
        && let Some(language) = stored_language
    {
        body.insert("codeLanguage", language);
    }
    match operation {
        Operation::Change | Operation::Replace => {
            let filter =
                generic::cast_filter(Model::UtilityClasses, &doc! { "_id": id.map_or(Bson::Undefined, Bson::String) })?;
            if let Some(stored) = app.find_one(collection::UTILITY_CLASSES, filter).await? {
                match body.get("folderPath").filter(|folder| is_truthy(folder)) {
                    None => {
                        if !stored.get("folderPath").is_some_and(is_truthy) {
                            body.insert("folderPath", UTILITY_INITIAL);
                        }
                    }
                    Some(folder) => {
                        if am_value::js::value::trim(&to_text(folder)) == "/" {
                            body.insert("folderPath", UTILITY_INITIAL);
                        }
                    }
                }
            }
        }
        Operation::Create => match body.get("folderPath") {
            Some(folder) if is_truthy(folder) => {
                if let Bson::String(text) = folder {
                    if am_value::js::value::trim(text) == "/" {
                        body.insert("folderPath", UTILITY_INITIAL);
                    }
                } else {
                    return Err(common::js_error("TypeError", "body?.folderPath?.trim is not a function"));
                }
            }
            _ => {
                body.insert("folderPath", UTILITY_INITIAL);
            }
        },
        _ => {}
    }
    common::settle_versions_declaring(operation, body, "utilityClassCode", declarations).await?;
    // Whether the name is one JavaScript takes is the parser's to say : the program `am_tools` reads it, as it
    // compiled the code of the class above.
    let valid = match body.get("name") {
        Some(Bson::String(name)) => crate::tools::tools().is_variable_name(name).await.map_err(|unavailable| {
            crate::tools::unavailable("The name of the class could not be checked", &unavailable)
        })?,
        _ => false,
    };
    if !valid {
        return Err(common::bad_request("Please provide valid class name."));
    }
    Ok(())
}

/// The folder of a utility class as code imports it from there (`cloud/`, [`UTILITY_INITIAL`] when it names none), however
/// it is written.
pub(crate) fn folder_of(said: Option<&Bson>) -> String {
    let said = said.filter(|folder| is_truthy(folder)).map(to_text).unwrap_or_default();
    match said.trim().trim_matches('/') {
        "" => UTILITY_INITIAL.to_owned(),
        folder => format!("{folder}/"),
    }
}

/// The folders of the classes of an account which have one name ([`folder_of`]) : more than one for classes which are told
/// apart by their folders.
pub(super) async fn folders_named(app: &App, user: Bson, name: Bson) -> Result<Vec<String>, Thrown> {
    let select = Bson::Document(doc! { "folderPath": 1 });
    let filter = doc! { "name": name, "user": user };
    let classes = generic::find(app, Model::UtilityClasses, &filter, Some(&select), None, None, None).await?;
    Ok(classes.iter().map(|class| folder_of(class.get("folderPath"))).collect())
}

/// The test cases of a class which is gone, or has another name or folder now (`class` : as it was) : the ones which name its
/// folder, and the ones which name none while no other class of the account has its name.
async fn test_cases_of(app: &App, class: &Document) -> Result<Vec<Document>, Thrown> {
    let given = |key: &str| class.get(key).cloned().unwrap_or(Bson::Undefined);
    let of = |folder: Bson| doc! { "utilityClassName": given("name"), "user": given("user"), CLASS_FOLDER: folder };
    let mut filters = vec![of(Bson::String(folder_of(class.get("folderPath"))))];
    if folders_named(app, given("user"), given("name")).await?.is_empty() {
        filters.push(of(Bson::Null));
    }
    Ok(filters)
}

/// The test cases of a class which was renamed or put into another folder name it as it is called now.
async fn test_cases_follow(app: &App, old: &Document, new: &Document) -> Result<(), Thrown> {
    let name = |class: &Document| class.get("name").cloned().unwrap_or(Bson::Undefined);
    let is_renamed = !am_value::js::value::strict_equals(&name(old), &name(new));
    let folder = folder_of(new.get("folderPath"));
    if !is_renamed && folder_of(old.get("folderPath")) == folder {
        return Ok(());
    }
    let mut was = old.clone();
    was.insert("user", new.get("user").cloned().unwrap_or(Bson::Undefined));
    for filter in test_cases_of(app, &was).await? {
        let mut now = doc! { "utilityClassName": name(new) };
        if !matches!(filter.get(CLASS_FOLDER), Some(Bson::Null)) {
            now.insert(CLASS_FOLDER, folder.as_str());
        }
        common::update_many(app, Model::AmTestCases, filter, now).await?;
    }
    Ok(())
}

/// The steps after a route.
pub(crate) async fn post(app: &Arc<App>, call: &mut Call, answer: &mut Envelope) -> Hooked {
    let succeeded = answer.get("success").is_some_and(is_truthy);
    let from_git = call.origin == Origin::GitPull;
    // `renameUtilityClassInDependenciesHook` : the test cases which name it follow its new name, and its new folder.
    if matches!(call.operation, Operation::Change | Operation::Replace) && succeeded {
        let old = call.old.clone().unwrap_or_default();
        let filter = generic::cast_filter(
            Model::UtilityClasses,
            &doc! { "_id": call.id.clone().map_or(Bson::Undefined, Bson::String) },
        )?;
        let stored = generic::documents(app, Model::UtilityClasses)
            .await
            .find_one(filter)
            .await
            .map_err(|error| Thrown::exception(error.to_string()))?;
        if let Some(stored) = stored {
            test_cases_follow(app, &old, &stored).await?;
        }
    }
    // `utilityClassDeletedPost` : the test cases of a removed class go with it.
    if call.operation == Operation::Remove
        && succeeded
        && !from_git
        && let Some(Bson::Document(removed)) = answer.get("data")
        && is_truthy(&Bson::Document(removed.clone()))
    {
        for filter in test_cases_of(app, removed).await? {
            common::delete_many(app, Model::AmTestCases, filter).await?;
        }
    }
    // `postProcessData` : the processes of the Node.js backend refresh the classes in their sandboxes. Read again after a
    // removal, the class is not there any more : nothing happens then.
    if matches!(call.operation, Operation::Create | Operation::Change | Operation::Replace | Operation::Remove)
        && succeeded
    {
        let class = match call.operation {
            Operation::Create => answer.get_document("data").ok().cloned(),
            _ => {
                let id = answer
                    .get_document("data")
                    .ok()
                    .and_then(|data| data.get("_id").cloned())
                    .or_else(|| call.id.clone().map(Bson::String));
                let filter =
                    generic::cast_filter(Model::UtilityClasses, &doc! { "_id": id.unwrap_or(Bson::Undefined) })?;
                app.find_one(collection::UTILITY_CLASSES, filter).await?.map(|class| Document::clone(&class))
            }
        };
        if let Some(user) =
            class.as_ref().and_then(|class| class.get("user")).filter(|user| is_truthy(user)).map(to_text)
            && !from_git
        {
            app.events.cluster_event("REFRESH_UTILITY_CLASSES", serde_json::json!({ "adminId": user })).await;
        }
    }
    if matches!(
        call.operation,
        Operation::Create | Operation::Change | Operation::Replace | Operation::Remove | Operation::RemoveMany
    ) {
        return super::local_client::data_modified(app, call, answer).await;
    }
    Ok(None)
}
