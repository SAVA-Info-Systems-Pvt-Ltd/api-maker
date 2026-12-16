//! The steps many models share (`MongooseModelUtils.convertGuidToIdAndSetOldData`, `commonValidateMongooseModel`,
//! `validateVersion`, `InstancesMUtils.generateJSFromTSHookCodes`, `CrudHelperUtils.resetRedisCacheOnSettingsCrud`,
//! `throwErrorForInstanceName`).

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use crate::app::{App, collection};
use crate::consts::status;
use crate::error::Thrown;
use crate::sites::generic::{self, Call, Operation};
use crate::sites::models::Model;
use crate::sites::{id_of, new_guid};

/// An error of a step for the caller : its message and the status of a bad request.
pub(crate) fn bad_request(message: impl Into<String>) -> Thrown {
    Thrown::Errors(vec![doc! { "message": message.into(), "code": status::BAD_REQUEST }])
}

/// An error JavaScript throws (`new Error(message)`, a `TypeError`…), as the Node.js backend answers it : its
/// stack (here only its first line : the others name the files of that backend) and its message, status 500.
pub(crate) fn js_error(name: &str, message: impl Into<String>) -> Thrown {
    let message = message.into();
    Thrown::Errors(vec![doc! { "stack": [format!("{name}: {message}")], "message": message }])
}

/// The error JavaScript throws when it reads a property of nothing.
pub(crate) fn read_of_nothing(nothing: &str, property: &str) -> Thrown {
    js_error("TypeError", format!("Cannot read properties of {nothing} (reading '{property}')"))
}

/// What `@swc/core` throws for code which is no text : `undefined` is no text for its binding, anything else is
/// handed to it as the JSON of an AST, which it can not read (the words of its reader : the program `am_tools`
/// says them).
pub(crate) async fn not_a_text(value: Option<&Bson>) -> Thrown {
    let Some(value) = value.filter(|value| !matches!(value, Bson::Undefined)) else {
        let message = "Failed to convert JavaScript value `Undefined` into rust type `String`";
        return Thrown::Errors(vec![
            doc! { "stack": [format!("Error: {message}")], "message": message, "code": "StringExpected" },
        ]);
    };
    let message = match crate::tools::tools().non_text(&am_value::json::to_string(value)).await {
        Ok(message) => message,
        Err(unavailable) => format!("The code is no text ({unavailable})"),
    };
    let stack: Vec<Bson> = format!("Error: {message}").split('\n').map(|line| Bson::String(line.to_owned())).collect();
    Thrown::Errors(vec![doc! { "stack": stack, "message": message, "code": "GenericFailure" }])
}

/// The id of the URL is an id, or `guid:user` : the document is read from the database as it is before the
/// request (`__oldData`), and a `guid:user` becomes the id of the document it names
/// (`convertGuidToIdAndSetOldData`, for `GET /:id`, `PUT`, `PUT /replace` and `DELETE`).
pub(crate) async fn guid_to_id(app: &App, call: &mut Call) -> Result<(), Thrown> {
    if !matches!(call.operation, Operation::ById | Operation::Change | Operation::Replace | Operation::Remove) {
        return Ok(());
    }
    // API Maker itself hands over the document it read a moment ago (a pull, which takes away every row it read) :
    // it is not read a second time. A request never has one.
    if call.old.is_some() && call.origin != generic::Origin::Request {
        return Ok(());
    }
    let Some(id) = call.id.clone().filter(|id| !id.is_empty()) else { return Ok(()) };
    if let Some((guid, user)) = id.split_once(':') {
        let user = user.split(':').next().unwrap_or_default();
        let filter = generic::cast_filter(call.model, &doc! { "guid": guid, "user": user })?;
        let documents = generic::documents(app, call.model).await;
        let found = documents.find_one(filter).await.map_err(|error| Thrown::exception(error.to_string()))?;
        call.id = found.as_ref().and_then(|found| found.get("_id")).map(to_text);
        call.old = found;
    } else {
        call.old = generic::find_by_id_in_database(app, call.model, &Bson::String(id)).await.ok().flatten();
    }
    Ok(())
}

/// Gives the documents of a body which have none a `guid` (`generateGUIDIfNotPresent`).
pub(crate) fn guid_if_missing(body: &mut Bson) {
    match body {
        Bson::Array(items) => {
            for item in items.iter_mut().filter_map(Bson::as_document_mut) {
                if !item.get("guid").is_some_and(is_truthy) {
                    item.insert("guid", new_guid());
                }
            }
        }
        Bson::Document(document) if !document.get("guid").is_some_and(is_truthy) => {
            document.insert("guid", new_guid());
        }
        _ => {}
    }
}

/// The messages of a failed check, as the errors of an answer.
pub(crate) fn told(messages: Vec<String>) -> Thrown {
    Thrown::Errors(
        messages.into_iter().map(|message| doc! { "message": message, "code": status::BAD_REQUEST }).collect(),
    )
}

/// Checks a body before it is saved (`commonValidateMongooseModel`) : a new or replacing document as it is (with a
/// `guid` given when it has none); a change as the stored document with the body over it.
pub(crate) async fn validate(app: &App, call: &mut Call, validation: &str) -> Result<(), Thrown> {
    match call.operation {
        Operation::Create | Operation::Replace => {
            guid_if_missing(&mut call.body);
            crate::validation::validate(validation, &call.body, true).map_err(told)
        }
        Operation::Change => {
            let Some(id) = call.id.clone() else {
                return Err(js_error("Error", "Unable to find record with id undefined"));
            };
            let stored = generic::find_by_id_in_database(app, call.model, &Bson::String(id.clone())).await?;
            let Some(stored) = stored else {
                return Err(js_error("Error", format!("Unable to find record with id {id}")));
            };
            // As JSON : ids and dates as texts, which is what the checks expect.
            let Ok(Bson::Document(mut merged)) = am_value::json::parse(&am_value::json::document_to_string(&stored))
            else {
                return Err(Thrown::exception("The stored document can not be read.".to_owned()));
            };
            if !merged.get("guid").is_some_and(is_truthy) {
                let guid = new_guid();
                if let Some(body) = call.body_document_mut() {
                    body.insert("guid", guid.clone());
                }
                merged.insert("guid", guid);
            }
            if let Some(body) = call.body_document() {
                for (key, value) in body {
                    merged.insert(key.clone(), value.clone());
                }
            }
            crate::validation::validate(validation, &Bson::Document(merged), true).map_err(told)
        }
        _ => Ok(()),
    }
}

/// TypeScript as the JavaScript and the source map which are kept next to it, compiled by the program `am_tools` :
/// whether the JavaScript is lean is sealed into it then, which a request reads in the code (`am_code::lean`).
/// What the compiler refuses is the error of the request, as the Node.js backend answers an error of `@swc/core`.
pub(crate) async fn compiled(code: &str) -> Result<am_tools_client::Compiled, Thrown> {
    match crate::tools::tools().compile_to_run(code).await {
        Ok(Ok(compiled)) => Ok(compiled),
        Ok(Err(message)) => {
            let stack: Vec<Bson> =
                format!("Error: {message}").split('\n').map(|line| Bson::String(line.to_owned())).collect();
            Err(Thrown::Errors(vec![doc! { "stack": stack, "message": message, "code": "GenericFailure" }]))
        }
        Err(unavailable) => Err(crate::tools::unavailable("The code could not be compiled", &unavailable)),
    }
}

/// The code of a language as its runner takes it : TypeScript and JavaScript compiled to JavaScript with its source
/// map.
///
/// # Errors
///
/// What the compiler of TypeScript refuses, and a language API Maker does not run.
pub(crate) async fn compiled_in(code: &str, language: Option<&str>) -> Result<am_tools_client::Compiled, Thrown> {
    match am_sandbox::Family::of_language(language) {
        Some(am_sandbox::Family::JavaScript) => compiled(code).await,
        None => Err(bad_request(format!(
            "'{}' is no supported language : typescript or javascript.",
            language.unwrap_or_default()
        ))),
    }
}

/// Compiles the code of a text field into `<field>JS` and `<field>Map`, the text itself as it is, in the language of
/// the document (`codeLanguage`) : TypeScript is compiled to JavaScript with its source map ; a language API Maker does
/// not run is refused. A field which is no text is refused as `@swc/core` refuses it.
pub(crate) async fn compile_field(document: &mut Document, field: &str) -> Result<(), Thrown> {
    let language = crate::code::language_of(document);
    compile_field_in(document, field, language.as_deref()).await
}

/// [`compile_field`] for settings (the settings of an API, a schema, the Basic Info of a
/// custom API) : TypeScript, whatever language the code of the item is written in. What is compiled here is what
/// the server then runs itself ([`super::code::exported`]).
pub(crate) async fn compile_settings(document: &mut Document, field: &str) -> Result<(), Thrown> {
    compile_field_in(document, field, None).await
}

/// [`compile_field`] for code whose language is not the one its document names : `language` (TypeScript for none).
pub(crate) async fn compile_field_in(
    document: &mut Document,
    field: &str,
    language: Option<&str>,
) -> Result<(), Thrown> {
    let code = match document.get(field) {
        Some(Bson::String(code)) => code.clone(),
        other => return Err(not_a_text(other).await),
    };
    let made = compiled_in(&code, language).await?;
    document.insert(format!("{field}JS"), made.code);
    document.insert(format!("{field}Map"), made.map);
    Ok(())
}

/// Refuses a save of items whose code names a language API Maker does not run, or a runtime which is none of its
/// language, before anything of it is compiled : with what is wrong, in words.
pub(crate) fn languages_are_run(app: &App, body: &Bson) -> Result<(), Thrown> {
    let items: Vec<&Document> = match body {
        Bson::Document(item) => vec![item],
        Bson::Array(items) => items.iter().filter_map(Bson::as_document).collect(),
        _ => Vec::new(),
    };
    match items.into_iter().find_map(|item| crate::code::refusal_of(app, item)) {
        Some(refused) => Err(bad_request(refused)),
        None => Ok(()),
    }
}

/// Compiles every hook of a document's `preHooks` and `postHooks` (`generateJSFromTSHookCodes` : `for (const hook
/// of body.preHooks || [])`, so a text is walked letter by letter and anything else which is no list fails).
pub(crate) async fn compile_hooks(document: &mut Document) -> Result<(), Thrown> {
    for list in ["preHooks", "postHooks"] {
        match document.get_mut(list) {
            None | Some(Bson::Null | Bson::Undefined) => {}
            Some(Bson::Boolean(false) | Bson::Int32(0) | Bson::Int64(0)) => {}
            Some(Bson::Double(number)) if *number == 0.0 || number.is_nan() => {}
            Some(Bson::String(text)) => {
                if !text.is_empty() {
                    return Err(not_a_text(None).await);
                }
            }
            Some(Bson::Array(hooks)) => {
                for hook in hooks.iter_mut() {
                    match hook {
                        Bson::Document(hook) => compile_field(hook, "hookCode").await?,
                        Bson::Null => return Err(read_of_nothing("null", "hookCode")),
                        Bson::Undefined => return Err(read_of_nothing("undefined", "hookCode")),
                        _ => return Err(not_a_text(None).await),
                    }
                }
            }
            Some(_) => return Err(js_error("TypeError", format!("body.{list} is not iterable"))),
        }
    }
    Ok(())
}

/// Compiles the hooks of the bodies of a save, one or several.
pub(crate) async fn compile_hooks_of_body(body: &mut Bson) -> Result<(), Thrown> {
    match body {
        Bson::Document(document) => compile_hooks(document).await,
        Bson::Array(items) => {
            for item in items.iter_mut().filter_map(Bson::as_document_mut) {
                compile_hooks(item).await?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// The versions of code of a document (`validateVersion`) : code without versions is the version `Original`
/// (`-1`) for a new or replacing document, and for a change which sends an empty list; exactly one version is
/// in use, an `Original` taking the place when none is; versions have different names; every version and its
/// hooks are compiled, and the one in use is the code of the document (`<field>`, `<field>JS`, `<field>Map`).
pub(crate) async fn settle_versions(operation: Operation, document: &mut Document, field: &str) -> Result<(), Thrown> {
    settle_versions_declaring(operation, document, field, Declarations::None).await
}

/// What the versions of code declare for the editors of the admin panel (`generateTypeDefinitions`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Declarations {
    /// Nothing : the code of a model whose code is not imported by other code.
    None,
    /// The declarations of TypeScript of the version in use (`<field>TD`, `apiCodeStrTD`).
    Made,
    /// What a pull of git writes in their place for the account it pulls : declarations are made later.
    OfGitPull,
}

/// The declarations of a pull of git (`isGitPullStarted`) : an empty source map.
const DECLARATIONS_OF_GIT_PULL: &str =
    r#"{"version":3,"sources":["main.ts"],"sourcesContent":[],"names":[],"mappings":""}"#;

/// The declarations of TypeScript of a piece of code (`convertTsToTypeDefinitions`). The utility class of the sample
/// data has known ones ([`super::users::known_declarations`]) : the compiler is not loaded for it.
pub(crate) async fn declarations_of(code: &str) -> Result<String, Thrown> {
    if let Some(known) = super::users::known_declarations(code) {
        return Ok(known.to_owned());
    }
    match crate::tools::tools().declarations(code).await {
        Ok(Ok(made)) => Ok(made),
        Ok(Err(message)) => Err(Thrown::exception(message)),
        Err(unavailable) => Err(crate::tools::unavailable("The declarations could not be made", &unavailable)),
    }
}

/// [`settle_versions`], with the declarations of the version in use (`validateVersion(..., true)`).
pub(crate) async fn settle_versions_declaring(
    operation: Operation,
    document: &mut Document,
    field: &str,
    declarations: Declarations,
) -> Result<(), Thrown> {
    if !operation.saves() {
        return Ok(());
    }
    let empty = document.get_array("versions").map_or(true, Vec::is_empty);
    let sent_empty_list = matches!(document.get("versions"), Some(Bson::Array(list)) if list.is_empty());
    let makes_original = match operation {
        Operation::Create | Operation::Replace => true,
        Operation::Change => sent_empty_list,
        _ => false,
    };
    if makes_original && empty && document.get(field).is_some_and(is_truthy) {
        let code = document.get(field).cloned().unwrap_or(Bson::Null);
        document.insert(
            "versions",
            vec![Bson::Document(doc! {
                "name": "Original", "version": "-1", "apiCodeStr": code, "apiCodeStrJS": "", "isActive": true, "preHooks": [], "postHooks": [],
            })],
        );
    }
    let has_versions = document.get_array("versions").is_ok_and(|versions| !versions.is_empty());
    let checks =
        matches!(operation, Operation::Create | Operation::Replace) || (operation == Operation::Change && has_versions);
    if !checks {
        return Ok(());
    }
    // Every version of an item is in the language of the item.
    let language = document.get_str("codeLanguage").ok().map(str::to_owned);
    let Ok(versions) = document.get_array_mut("versions") else {
        // `obj.versions` missing on a new document without code : the loop of the Node.js backend fails on it.
        return Err(js_error("TypeError", "obj.versions is not iterable"));
    };
    let mut active = 0;
    let mut original: Option<usize> = None;
    for (index, version) in versions.iter().enumerate() {
        let Bson::Document(version) = version else { continue };
        if version.get("version").is_some_and(|value| to_text(value) == "-1") {
            original = Some(index);
        }
        if version.get("isActive").is_some_and(is_truthy) {
            active += 1;
        }
    }
    if active == 0 {
        match original {
            Some(index) => {
                if let Some(Bson::Document(version)) = versions.get_mut(index) {
                    version.insert("isActive", true);
                }
            }
            None => return Err(bad_request("Original version not found.")),
        }
    }
    if active > 1 {
        return Err(bad_request("More than one active version found."));
    }
    let mut names: Vec<String> = Vec::new();
    for version in versions.iter() {
        let name = version
            .as_document()
            .and_then(|version| version.get("version"))
            .map_or_else(|| "undefined".to_owned(), to_text);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    if names.len() != versions.len() {
        return Err(bad_request("Duplicate version found with same name."));
    }
    for version in versions.iter_mut() {
        let Bson::Document(version) = version else { continue };
        let code = version
            .get("apiCodeStr")
            .map(|code| if is_truthy(code) { to_text(code) } else { String::new() })
            .unwrap_or_default();
        let made = compiled_in(&code, language.as_deref()).await?;
        version.insert("apiCodeStrJS", made.code);
        version.insert("apiCodeStrMap", made.map);
        // Only the version in use is kept at the top : only it is declared, and only TypeScript has declarations.
        let typescript = am_sandbox::Family::of_language(language.as_deref()) == Some(am_sandbox::Family::JavaScript);
        if declarations != Declarations::None && typescript && version.get("isActive").is_some_and(is_truthy) {
            let declared = match declarations {
                Declarations::OfGitPull => DECLARATIONS_OF_GIT_PULL.to_owned(),
                _ => declarations_of(&code).await?,
            };
            version.insert("apiCodeStrTD", declared);
        }
        compile_hooks(version).await?;
    }
    let in_use = versions
        .iter()
        .filter_map(Bson::as_document)
        .find(|version| version.get("isActive").is_some_and(|active| matches!(active, Bson::Boolean(true))))
        .cloned();
    let Some(in_use) = in_use else {
        return Err(js_error("TypeError", "Cannot read properties of undefined (reading 'apiCodeStr')"));
    };
    let value = |key: &str| in_use.get(key).cloned().unwrap_or(Bson::Null);
    document.insert(field, value("apiCodeStr"));
    document.insert(format!("{field}JS"), value("apiCodeStrJS"));
    document.insert(format!("{field}Map"), value("apiCodeStrMap"));
    if declarations != Declarations::None {
        document.insert(format!("{field}TD"), in_use.get("apiCodeStrTD").cloned().unwrap_or(Bson::Undefined));
    }
    Ok(())
}

/// The instance a body names has to be one of its account (`throwErrorForInstanceName`). Nothing to check when
/// the body names none.
pub(crate) async fn instance_must_exist(app: &App, body: &Document) -> Result<(), Thrown> {
    let Some(name) = body.get("instanceName").filter(|name| !matches!(name, Bson::Undefined)) else { return Ok(()) };
    let filter = generic::cast_filter(
        Model::Instances,
        &doc! { "name": name.clone(), "user": body.get("user").cloned().unwrap_or(Bson::Null) },
    )?;
    let instances = app.meta.database().collection::<Document>(collection::INSTANCES);
    let found = instances.find_one(filter).await.map_err(|error| Thrown::exception(error.to_string()))?;
    if found.is_none() {
        return Err(js_error("Error", format!("Unable to find instance with name [{}].", to_text(name))));
    }
    Ok(())
}

/// The ids a save touched : the documents a `POST` made, else the id of the URL.
fn ids_of_save(call: &Call, answer: &Document) -> Vec<Bson> {
    if call.operation == Operation::Create {
        return match answer.get("data") {
            Some(Bson::Array(items)) => {
                items.iter().filter_map(|item| item.as_document().and_then(|item| item.get("_id")).cloned()).collect()
            }
            Some(Bson::Document(item)) => item.get("_id").cloned().into_iter().collect(),
            _ => Vec::new(),
        };
    }
    call.id.clone().map(Bson::String).into_iter().collect()
}

/// What kind of API a document of settings or hooks is about (`EAPICategory` of `resetRedisCacheOnSettingsCrud`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Category {
    /// An instance, one of its databases, or one of its tables.
    Instances,
    /// A system API.
    SystemApis,
    /// A custom API.
    CustomApis,
}

/// Drops the answers kept for the APIs a saved or removed document of settings or hooks is about
/// (`resetRedisCacheOnSettingsCrud`) : after `POST`, `PUT`, `PUT /replace` and `DELETE`.
pub(crate) async fn forget_answers(
    app: &App,
    call: &Call,
    answer: &Document,
    category: Category,
) -> Result<(), Thrown> {
    let documents: Vec<Document> = match call.operation {
        Operation::Create | Operation::Change | Operation::Replace => {
            let ids = ids_of_save(call, answer);
            if ids.is_empty() {
                return Ok(());
            }
            generic::find(app, call.model, &doc! { "_id": { "$in": ids } }, None, None, None, None).await?
        }
        Operation::Remove => answer.get("data").and_then(Bson::as_document).cloned().into_iter().collect(),
        _ => return Ok(()),
    };
    for document in &documents {
        let Some(user_id) = id_of(document.get("user")) else { continue };
        let user = user_id.to_hex();
        let key = match category {
            Category::Instances => {
                let owner = app.find_one(collection::USERS, doc! { "_id": user_id, "active": true }).await?;
                match owner {
                    Some(owner) => {
                        crate::sites::forget_answers_of_table(app, document, &owner).await;
                    }
                    None => {
                        let parts = [
                            "AM:temp:user",
                            &user,
                            "instance-api",
                            document.get_str("instanceName").unwrap_or_default(),
                        ];
                        let key = parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(":");
                        app.answers.remove(&format!("{key}:*")).await;
                    }
                }
                continue;
            }
            Category::SystemApis => {
                let api = document.get("apiId").map(to_text).unwrap_or_default();
                ["AM:temp:user", &user, "system-api", &api]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(":")
            }
            Category::CustomApis => {
                let api = document.get("_id").map(to_text).unwrap_or_default();
                ["AM:temp:user", &user, "custom-api", &api]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(":")
            }
        };
        app.answers.remove(&format!("{key}:*")).await;
    }
    Ok(())
}

/// What was found of the account of a document (`getUserFromData`).
#[derive(Debug, Clone)]
pub(crate) enum Account {
    /// The account.
    Found(Arc<Document>),
    /// An account was named which is not there (`null`).
    Null,
    /// Nothing named an account (`undefined`).
    Undefined,
}

impl Account {
    /// The account, when there is one.
    pub(crate) fn found(&self) -> Option<&Arc<Document>> {
        match self {
            Self::Found(user) => Some(user),
            _ => None,
        }
    }

    /// The account, or what JavaScript throws when its `_id` is read.
    pub(crate) fn or_thrown(&self) -> Result<&Arc<Document>, Thrown> {
        match self {
            Self::Found(user) => Ok(user),
            Self::Null => Err(read_of_nothing("null", "_id")),
            Self::Undefined => Err(read_of_nothing("undefined", "_id")),
        }
    }
}

/// A person by its id, as `MR.findById(Users, id)` reads it : an id which is no id is a cast error.
async fn user_by_id(app: &App, id: &Bson) -> Result<Account, Thrown> {
    let filter = generic::cast_filter(Model::Users, &doc! { "_id": id.clone() })?;
    Ok(match app.find_one(collection::USERS, filter).await? {
        Some(user) => Account::Found(user),
        None => Account::Null,
    })
}

/// The account a document belongs to (`getUserFromData(_id, body, returnValue)`) : the `user` of the body or of
/// the data of the answer; else the stored document of `id`, which has to be there, and its account.
pub(crate) async fn account(
    app: &App,
    model: Model,
    body: Option<&Document>,
    answer: Option<&Document>,
    id: Option<Bson>,
) -> Result<Account, Thrown> {
    let data = answer.and_then(|answer| answer.get("data")).and_then(Bson::as_document);
    let named = body
        .and_then(|body| body.get("user"))
        .filter(|user| is_truthy(user))
        .or_else(|| data.and_then(|data| data.get("user")).filter(|user| is_truthy(user)));
    if let Some(user) = named {
        return user_by_id(app, user).await;
    }
    let Some(id) = id.filter(is_truthy) else { return Ok(Account::Undefined) };
    let Some(stored) = generic::find_by_id_in_database(app, model, &id).await? else {
        return Err(js_error("Error", "Record not found in the database"));
    };
    if model == Model::Users {
        return Ok(Account::Found(Arc::new(stored)));
    }
    user_by_id(app, stored.get("user").unwrap_or(&Bson::Undefined)).await
}

/// The account of the body of a save, as the steps before it read it (`getUserFromData(body?._id ||
/// params.id, body)`).
pub(crate) async fn account_of_save(app: &App, call: &Call) -> Result<Account, Thrown> {
    let body = call.body_document();
    let id = body
        .and_then(|body| body.get("_id"))
        .filter(|id| is_truthy(id))
        .cloned()
        .or_else(|| call.id.clone().map(Bson::String));
    account(app, call.model, body, None, id).await
}

/// Runs a route of a model for API Maker itself and gives its data, or its errors as what is thrown.
pub(crate) async fn internal(app: &Arc<App>, mut call: Call) -> Result<Bson, Thrown> {
    let answer = Box::pin(generic::run(app, &mut call)).await;
    if answer.get_bool("success").unwrap_or(false) {
        return Ok(answer.get("data").cloned().unwrap_or(Bson::Null));
    }
    let errors = answer.get_array("errors").cloned().unwrap_or_default();
    Err(Thrown::Errors(errors.into_iter().filter_map(|error| error.as_document().cloned()).collect()))
}

/// A value as JavaScript writes it into a text : `undefined` for what is missing.
pub(crate) fn js_text(value: Option<&Bson>) -> String {
    match value {
        None | Some(Bson::Undefined) => "undefined".to_owned(),
        Some(value) => to_text(value),
    }
}

/// A document of a model which has to be there for an account : a `name` (`throwErrorForCustomApiName` and the
/// others). Nothing is checked for a name which is not there (`undefined`).
async fn named_must_exist(
    app: &App,
    model: Model,
    filter: Document,
    what: &str,
    name: Option<&Bson>,
) -> Result<(), Thrown> {
    let Some(name) = name.filter(|name| !matches!(name, Bson::Undefined)) else { return Ok(()) };
    let filter = generic::cast_filter(model, &filter)?;
    let found = generic::documents(app, model)
        .await
        .find_one(filter)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    if found.is_none() {
        return Err(js_error("Error", format!("Unable to find {what} with name [{}].", to_text(name))));
    }
    Ok(())
}

/// The instance has to be one of the account (`throwErrorForInstanceName`), by its name as it is.
pub(crate) async fn instance_named(app: &App, name: Option<&Bson>, user: Option<&Bson>) -> Result<(), Thrown> {
    let filter =
        doc! { "name": name.cloned().unwrap_or(Bson::Undefined), "user": user.cloned().unwrap_or(Bson::Undefined) };
    named_must_exist(app, Model::Instances, filter, "instance", name).await
}

/// The custom API has to be one of the account (`throwErrorForCustomApiName`).
pub(crate) async fn custom_api_named(app: &App, name: Option<&Bson>, user: Option<&Bson>) -> Result<(), Thrown> {
    let filter =
        doc! { "name": name.cloned().unwrap_or(Bson::Undefined), "user": user.cloned().unwrap_or(Bson::Undefined) };
    named_must_exist(app, Model::CustomApis, filter, "custom api", name).await
}

/// The web socket event has to be one of the account (`throwErrorForWebSocketEventName`).
pub(crate) async fn web_socket_event_named(app: &App, name: Option<&Bson>, user: Option<&Bson>) -> Result<(), Thrown> {
    let filter = doc! { "apiCategory": "WEB_SOCKET_EVENT", "name": name.cloned().unwrap_or(Bson::Undefined), "user": user.cloned().unwrap_or(Bson::Undefined) };
    named_must_exist(app, Model::WebSocketEvents, filter, "web socket event", name).await
}

/// The event has to be one of the account (`throwErrorForEventName`).
pub(crate) async fn event_named(app: &App, name: Option<&Bson>, user: Option<&Bson>) -> Result<(), Thrown> {
    let filter =
        doc! { "name": name.cloned().unwrap_or(Bson::Undefined), "user": user.cloned().unwrap_or(Bson::Undefined) };
    named_must_exist(app, Model::AmEvents, filter, "event", name).await
}

/// The scheduler has to be one of the account (`throwErrorForSchedulerName`).
pub(crate) async fn scheduler_named(app: &App, name: Option<&Bson>, user: Option<&Bson>) -> Result<(), Thrown> {
    let filter =
        doc! { "name": name.cloned().unwrap_or(Bson::Undefined), "user": user.cloned().unwrap_or(Bson::Undefined) };
    named_must_exist(app, Model::Schedulers, filter, "scheduler", name).await
}

/// The utility class has to be one of the account (`throwErrorForUtilityClassName`) : checked for a name which is
/// not there too.
pub(crate) async fn utility_class_named(app: &App, name: Option<&Bson>, user: Option<&Bson>) -> Result<(), Thrown> {
    let filter =
        doc! { "name": name.cloned().unwrap_or(Bson::Undefined), "user": user.cloned().unwrap_or(Bson::Undefined) };
    let filter = generic::cast_filter(Model::UtilityClasses, &filter)?;
    let found = generic::documents(app, Model::UtilityClasses)
        .await
        .find_one(filter)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    if found.is_none() {
        return Err(js_error("Error", format!("Unable to find utility class with name [{}].", js_text(name))));
    }
    Ok(())
}

/// The system API has to be one API Maker knows by its id (`throwErrorForSystemApiId`).
pub(crate) fn system_api_with_id(id: Option<&Bson>) -> Result<(), Thrown> {
    let Some(id) = id.filter(|id| !matches!(id, Bson::Undefined)) else { return Ok(()) };
    let text = to_text(id);
    if crate::sites::api_docs::is_api_id(&text) {
        return Ok(());
    }
    Err(js_error("Error", format!("Unable to find system api with id [{text}].")))
}

/// The system API has to be one API Maker knows by its name (`throwErrorForSystemApiName`).
pub(crate) fn system_api_named(name: Option<&Bson>) -> Result<(), Thrown> {
    let Some(name) = name.filter(|name| !matches!(name, Bson::Undefined)) else { return Ok(()) };
    let text = to_text(name);
    // The names of the APIs API Maker knows (`EAPIIdToName`).
    if crate::consts::API_NAMES.iter().any(|(_, known)| *known == text) {
        return Ok(());
    }
    Err(js_error("Error", format!("Unable to find system api with name [{text}].")))
}

/// The items of a list of a document : nothing for what is no list (`for (const x of list || [])`).
pub(crate) fn list_of<'a>(document: Option<&'a Document>, path: &[&str]) -> Vec<&'a Bson> {
    let mut current = document;
    for key in &path[..path.len() - 1] {
        current = current.and_then(|current| current.get_document(key).ok());
    }
    match current.and_then(|current| current.get(path[path.len() - 1])) {
        Some(Bson::Array(items)) => items.iter().collect(),
        _ => Vec::new(),
    }
}

/// Drops every answer and every read kept anywhere (`resetAllCacheInternalRedis(false)` and
/// `resetAllCacheExternalRedis`) : what this process keeps, the keys of the Redis of the installation under
/// `AM:temp:internal`, what every other process keeps (`FLUSH_ALL`), and the kept answers of the APIs. The
/// connections to the databases of the instances are made anew.
pub(crate) async fn flush_all_caches(app: &App) {
    flush_internal_caches(app).await;
    flush_kept_answers(app).await;
}

/// `resetAllCacheInternalRedis(false)` : what this process keeps, the keys of the Redis of the installation under
/// `AM:temp:internal`, and what every other process keeps (`FLUSH_ALL`). The connections to the databases of the
/// instances are made anew.
pub(crate) async fn flush_internal_caches(app: &App) {
    // The tests share one Redis : a test which counts on its keys staying holds this lock meanwhile.
    #[cfg(test)]
    let _flushing = crate::testing::INTERNAL_KEYS.read().await;
    app.meta.cache().invalidate_all();
    for key in crate::kv::keys(app, &format!("{}*", crate::kv::TEMP_INTERNAL), usize::MAX).await.chunks(500) {
        let keys: Vec<&str> = key.iter().map(String::as_str).collect();
        crate::kv::remove(app, &keys).await;
    }
    app.events.flush_all().await;
    app.retire_pools();
    app.meta.cache().invalidate_all();
}

/// `resetAllCacheExternalRedis` : the kept answers of the APIs, and the keys code keeps (`AM:temp:user*`).
pub(crate) async fn flush_kept_answers(app: &App) {
    // The tests share one Redis : a test which counts on its keys staying holds this lock meanwhile.
    #[cfg(test)]
    let _flushing = crate::testing::INTERNAL_KEYS.read().await;
    app.answers.remove("AM:temp:user*").await;
}

/// Sets values of one document as `MR.updateOne({ _id }, { $set })` does : cast by mongoose, the time of the
/// change added. Every process is told the model was written.
pub(crate) async fn update_one(app: &App, model: Model, id: &Bson, mut values: Document) -> Result<(), Thrown> {
    values.remove("_id");
    let Some(mongoose) = am_models::model(model.spec().collection) else { return Ok(()) };
    let update = crate::sites::with_models(|context| am_models::update(&mongoose, &values, context))
        .map_err(|error| generic::cast_error(&error))?;
    if update.is_empty() {
        return Ok(());
    }
    let filter = generic::cast_filter(model, &doc! { "_id": id.clone() })?;
    generic::documents(app, model)
        .await
        .update_one(filter, update)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    generic::written(app, model).await;
    Ok(())
}

/// Sets values of every document a filter finds (`MR.updateMany` with `$set`).
pub(crate) async fn update_many(app: &App, model: Model, filter: Document, values: Document) -> Result<(), Thrown> {
    let Some(mongoose) = am_models::model(model.spec().collection) else { return Ok(()) };
    let update = crate::sites::with_models(|context| am_models::update(&mongoose, &values, context))
        .map_err(|error| generic::cast_error(&error))?;
    if update.is_empty() {
        return Ok(());
    }
    let filter = generic::cast_filter(model, &filter)?;
    generic::documents(app, model)
        .await
        .update_many(filter, update)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    generic::written(app, model).await;
    Ok(())
}

/// Removes every document a filter finds (`MR.deleteMany`).
pub(crate) async fn delete_many(app: &App, model: Model, filter: Document) -> Result<u64, Thrown> {
    let filter = generic::cast_filter(model, &filter)?;
    let removed = generic::documents(app, model)
        .await
        .delete_many(filter)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    generic::written(app, model).await;
    Ok(removed.deleted_count)
}

/// Every document of a model of an account, from the database itself (`MR.findFromDB(..., { user })`).
pub(crate) async fn of_account(app: &App, model: Model, user: &Bson) -> Result<Vec<Document>, Thrown> {
    let filter = generic::cast_filter(model, &doc! { "user": user.clone() })?;
    let documents = generic::documents(app, model).await;
    crate::db::all(documents.find(filter)).await.map_err(|error| Thrown::exception(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn code_without_versions_is_the_original_version() {
        let mut document = doc! { "functionCode": "export default 1;" };
        settle_versions(Operation::Create, &mut document, "functionCode").await.expect("versions");
        let versions = document.get_array("versions").expect("versions");
        assert_eq!(versions.len(), 1);
        let original = versions[0].as_document().expect("a version");
        assert_eq!(original.get_str("version").ok(), Some("-1"));
        let compiled = document.get_str("functionCodeJS").unwrap_or_default().to_owned();
        assert!(compiled.contains(r#"Object.defineProperty(exports, "default""#), "{compiled}");
    }

    #[tokio::test]
    async fn versions_are_checked() {
        let two = doc! { "versions": [{ "version": "1", "isActive": true, "apiCodeStr": "" }, { "version": "2", "isActive": true, "apiCodeStr": "" }] };
        let mut document = two.clone();
        let error = settle_versions(Operation::Create, &mut document, "code").await.expect_err("two in use");
        assert!(
            matches!(error, Thrown::Errors(errors) if errors[0].get_str("message").ok() == Some("More than one active version found."))
        );
        let mut none = doc! { "versions": [{ "version": "1", "apiCodeStr": "" }] };
        let error = settle_versions(Operation::Create, &mut none, "code").await.expect_err("none in use");
        assert!(
            matches!(error, Thrown::Errors(errors) if errors[0].get_str("message").ok() == Some("Original version not found."))
        );
        let mut same = doc! { "versions": [{ "version": "1", "isActive": true, "apiCodeStr": "" }, { "version": "1", "apiCodeStr": "" }] };
        let error = settle_versions(Operation::Create, &mut same, "code").await.expect_err("same names");
        assert!(
            matches!(error, Thrown::Errors(errors) if errors[0].get_str("message").ok() == Some("Duplicate version found with same name."))
        );
        let mut unchanged = doc! { "name": "x" };
        settle_versions(Operation::Change, &mut unchanged, "code").await.expect("a change without versions");
        assert_eq!(unchanged, doc! { "name": "x" });
    }
}
