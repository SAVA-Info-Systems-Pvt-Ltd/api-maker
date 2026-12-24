//! The token generators of the accounts (`AuthProviders`, `AuthProviderMUtils`) : their basic info is code which
//! says what the generator is, their other functions are compiled to run when tokens are made and checked.
//!
//! The basic info is settings : TypeScript for every generator, run by the server itself when it is saved
//! ([`super::code`]). The functions are written in the language of the generator (`codeLanguage`), and run in the
//! sandboxes of the account, or on the machine of the server when the generator says so (`runOnNativeProcess`).

use std::sync::Arc;

use bson::{Bson, Document};

use am_value::js::value::is_truthy;

use super::common;
use crate::app::App;
use crate::error::Thrown;
use crate::response::Envelope;
use crate::sites::generic::{Call, Hooked, Operation};

/// What the basic info of a generator says, taken into the document (`fillOutputDataInRequestBody`).
pub(super) const FROM_BASIC_INFO: [&str; 29] = [
    "name",
    "instance",
    "database",
    "collection",
    "table",
    "usernameColumn",
    "passwordColumn",
    "passwordChangedAtColumn",
    "runOnNativeProcess",
    "groupsColumn",
    "countOfUsersForTesting",
    "condition",
    "sortUsersForTesting",
    "select",
    "expiresInSeconds",
    "apiAccessType",
    // AWS
    "cognitoUserPoolId",
    "region",
    "tokenUse",
    "tokenExpiration",
    // Azure AD
    "appId",
    "tenant",
    "audience",
    "issuer",
    "maxRetries",
    // Google
    "clientId",
    // The groups of AWS, Azure and Google.
    "sourceFieldOfUniqueId",
    "groupsDataSource",
    "testObj",
];

/// `ETokenGeneratorType.CUSTOM_TOKEN_GENERATOR`
const CUSTOM: &str = "CUSTOM_TOKEN_GENERATOR";
/// `ETokenGeneratorType.DB_TOKEN_GENERATOR`
const DATABASE: &str = "DB_TOKEN_GENERATOR";
/// The kind of settings the basic info of a generator is (`EAPICategory.TOKEN_GENERATOR_JSON`).
const BASIC_INFO: &str = "TOKEN_GENERATOR_JSON";

/// The steps before a route.
pub(crate) async fn pre(app: &Arc<App>, call: &mut Call) -> Hooked {
    common::guid_to_id(app, call).await?;
    if !call.operation.saves() {
        return Ok(None);
    }
    model_data_change(app, call).await?;
    if let Some(validation) = call.spec().validation {
        common::validate(app, call, validation).await?;
    }
    Ok(None)
}

/// The steps after a route : the local clients of the account hear what changed.
pub(crate) async fn post(app: &Arc<App>, call: &mut Call, answer: &mut Envelope) -> Hooked {
    if matches!(
        call.operation,
        Operation::Create | Operation::Change | Operation::Replace | Operation::Remove | Operation::RemoveMany
    ) {
        return super::local_client::data_modified(app, call, answer).await;
    }
    Ok(None)
}

/// `AuthProviderMUtils.modelDataChange` : the generator compiled, its basic info run.
async fn model_data_change(app: &Arc<App>, call: &mut Call) -> Result<(), Thrown> {
    let account = common::account_of_save(app, call).await?;
    // `body.generatorType` of a list, or of what is no object, is nothing : a list is handled as a generator of
    // the database, whose code it does not have.
    let kind = call.body_document().and_then(|body| body.get("generatorType")).cloned();
    let mut empty = Document::new();
    let body = call.body.as_document_mut().unwrap_or(&mut empty);
    if matches!(&kind, Some(Bson::String(kind)) if kind == CUSTOM) {
        custom_generator(app, &account, body).await
    } else {
        // Every other kind (database, AWS, Azure, Google) is compiled and run the same way; nothing named is a
        // generator of the database.
        if !kind.as_ref().is_some_and(is_truthy) {
            body.insert("generatorType", DATABASE);
        }
        database_generator(app, &account, body).await
    }
}

/// `handleDBTokenGenerator`.
async fn database_generator(app: &Arc<App>, account: &common::Account, body: &mut Document) -> Result<(), Thrown> {
    let basic = basic_info_into(body, false).await?;
    // The functions which make the fields of a token run when a token is made.
    compiled_into(body, "fieldsGeneratorFunCode", "fieldsGeneratorFun", true).await?;
    // What only a custom generator has.
    for field in [
        "customTokenGeneratorFunCode",
        "customTokenGeneratorFunJS",
        "customTokenGeneratorFunMap",
        "customTokenValidatorFunCode",
        "customTokenValidatorFunJS",
        "customTokenValidatorFunMap",
    ] {
        body.remove(field);
    }
    let user = Document::clone(account.or_thrown()?);
    let output = super::code::exported(app, BASIC_INFO, &user, &basic).await?;
    if !is_truthy(&output) {
        return Err(common::js_error("Error", "Unable to retrieve data from DB token generator code."));
    }
    fill_from_basic_info(body, &output);
    Ok(())
}

/// `handleCustomTokenGenerator`.
async fn custom_generator(app: &Arc<App>, account: &common::Account, body: &mut Document) -> Result<(), Thrown> {
    let basic = basic_info_into(body, true).await?;
    let user = Document::clone(account.or_thrown()?);
    let output = super::code::exported(app, BASIC_INFO, &user, &basic).await?;
    if !is_truthy(&output) {
        return Err(common::js_error("Error", "Unable to retrieve data from basic info code."));
    }
    fill_from_basic_info(body, &output);
    // The functions which make and check the tokens run when a token is made or checked.
    compiled_into(body, "customTokenGeneratorFunCode", "customTokenGeneratorFun", true).await?;
    compiled_into(body, "customTokenValidatorFunCode", "customTokenValidatorFun", true).await?;
    // The function of the fields is optional here : it is compiled when it is there.
    if body.get("fieldsGeneratorFunCode").is_some_and(is_truthy) {
        compiled_into(body, "fieldsGeneratorFunCode", "fieldsGeneratorFun", false).await?;
    } else {
        for field in ["fieldsGeneratorFunCode", "fieldsGeneratorFunJS", "fieldsGeneratorFunMap"] {
            body.remove(field);
        }
    }
    Ok(())
}

/// Compiles the basic info of a generator (`dbTokenGeneratorCode`) into `dbTokenGeneratorJS` and
/// `dbTokenGeneratorMap` : it is TypeScript, whatever the functions of the generator are written in.
async fn basic_info_into(body: &mut Document, or_empty: bool) -> Result<am_tools_client::Compiled, Thrown> {
    compiled_as(body, "dbTokenGeneratorCode", "dbTokenGenerator", or_empty, None).await
}

/// Compiles the code of a function of a generator (`source`) into `<base>JS` and `<base>Map` (`convertTsToJs`), in
/// the language of the generator (`codeLanguage` : every function of a generator is written in it; code which is no
/// TypeScript is kept as it was written). With `or_empty` what says nothing is compiled as an empty text
/// (`body.code || ''`), else what is no text is refused as `@swc/core` refuses it.
async fn compiled_into(
    body: &mut Document,
    source: &str,
    base: &str,
    or_empty: bool,
) -> Result<am_tools_client::Compiled, Thrown> {
    let language = crate::code::language_of(body);
    compiled_as(body, source, base, or_empty, language.as_deref()).await
}

/// Compiles the code of `source` into `<base>JS` and `<base>Map`, as code of `language` (TypeScript for none).
async fn compiled_as(
    body: &mut Document,
    source: &str,
    base: &str,
    or_empty: bool,
    language: Option<&str>,
) -> Result<am_tools_client::Compiled, Thrown> {
    let code = match body.get(source) {
        Some(Bson::String(code)) if !or_empty || !code.is_empty() => code.clone(),
        value if or_empty && !value.is_some_and(is_truthy) => String::new(),
        other => return Err(common::not_a_text(other).await),
    };
    let made = common::compiled_in(&code, language).await?;
    body.insert(format!("{base}JS"), made.code.clone());
    body.insert(format!("{base}Map"), made.map.clone());
    Ok(made)
}

/// What the basic info says, each field of it in the document : `null` for what it does not say.
fn fill_from_basic_info(body: &mut Document, output: &Bson) {
    for key in FROM_BASIC_INFO {
        let value = am_value::js::value::get_path(output, key)
            .cloned()
            .filter(|value| !matches!(value, Bson::Undefined))
            .unwrap_or(Bson::Null);
        body.insert(key, value);
    }
}
