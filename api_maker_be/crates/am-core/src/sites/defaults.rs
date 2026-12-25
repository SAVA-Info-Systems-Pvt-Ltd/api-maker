//! What the admin panel starts a new item with (`DefaultContentCUtils`) : the code of every kind of item, with a name
//! for the items whose folder in git is named (`NameGeneratorUtils`), and the headers and bodies a request being tried
//! starts with.
//!
//! The texts are kept as data (`assets/default_content.json`, where the text of a new kind of item is added). What is made by chance in them is made anew for every answer : the
//! UUIDs of a default secret, and its password of the default API user comes from the settings.

use std::sync::Arc;

use bson::{Bson, Document};

use am_value::js::value::{is_truthy, to_number};

use super::instances::js_error;
use super::models::Model;
use crate::app::App;
use crate::error::Thrown;
use crate::request::ApiRequest;

/// A page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Name {
    /// `GET /api/sites/instances/get-default-content?apiCategory=…` : the code a new item starts with.
    DefaultContent,
    /// `GET /api/sites/instances/get-default-api-values-for-ui` : what a request being tried starts with.
    ApiValuesForUi,
}

impl Name {
    /// Whether the page catches what it throws and answers it as errors.
    #[must_use]
    pub fn catches(self) -> bool {
        self == Self::DefaultContent
    }
}

/// `assets/default_content.json`, read at each use : what reads it is rare (the code a new item starts with, two pages
/// of the admin panel), and read it holds half a megabyte, which a process would keep for nothing.
fn defaults() -> Document {
    let read: serde_json::Value =
        serde_json::from_str(&am_packed::packed!("assets/default_content.json").text()).unwrap_or_default();
    match am_value::json::parse(&read.to_string()) {
        Ok(Bson::Document(defaults)) => defaults,
        _ => Document::new(),
    }
}

/// Does what a page asks.
///
/// # Errors
///
/// What the page answers as errors.
pub async fn handle(
    app: &Arc<App>,
    request: &ApiRequest,
    name: Name,
    asker: &super::reach::Asker,
) -> Result<Bson, Thrown> {
    match name {
        Name::DefaultContent => {
            // The account whose items a new name is unlike (`user`) : for a person of the panel its own.
            let named = request.query.as_document().and_then(|query| query.get("user")).filter(|user| is_truthy(user));
            if named.is_some() {
                asker.admit_account(named)?;
            }
            default_content(app, request).await
        }
        Name::ApiValuesForUi => Ok(defaults().remove("apiValuesForUi").unwrap_or(Bson::Null)),
    }
}

/// The code of a kind of item (`getDefaultContentCode`), with the name of its folder in git when it has one :
/// every UUID new, the password of the default API user the one of the settings. `None` for a kind without one.
#[must_use]
pub fn code_of(category: &str, name: Option<&str>, api_user_pass: &str) -> Option<String> {
    let defaults = defaults();
    let template = defaults.get_document("templates").ok()?.get_document(category).ok()?;
    let text = match name.filter(|name| !name.is_empty()) {
        Some(name) => template.get_str("named").or_else(|_| template.get_str("code")).ok()?.replace("\u{0}name", name),
        None => template.get_str("code").ok()?.to_owned(),
    };
    let mut parts = text.split("\u{0}uuid");
    let mut code = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        code.push_str(&super::new_uuid());
        code.push_str(part);
    }
    Some(code.replace("\u{0}apiUserPass", api_user_pass))
}

/// `getDefaultContent` : `{ code, name }` when the kind of item is named in git and the query says enough to name
/// it, else the code alone (`null` for a kind which has none). `language` of the query is the language the code is
/// asked in (a `codeLanguage`) : TypeScript when none is named.
async fn default_content(app: &App, request: &ApiRequest) -> Result<Bson, Thrown> {
    let empty = Document::new();
    let query = request.query.as_document().unwrap_or(&empty);
    let field = |key: &str| query.get(key).cloned().unwrap_or(Bson::Undefined);
    let category = field("apiCategory");
    let name = default_name(app, query).await?;
    let pass = &app.settings.am.default_creation.api_user_pass;
    let language = query.get_str("language").ok().map(str::trim).filter(|language| !language.is_empty());
    let in_typescript = language
        .is_none_or(|language| am_sandbox::Family::of_language(Some(language)) == Some(am_sandbox::Family::JavaScript));
    let code = match (&category, language) {
        (Bson::String(_), Some(_)) if !in_typescript => None,
        (Bson::String(category), _) => code_of(category, name.as_deref(), pass),
        _ => None,
    };
    let code = code.map_or(Bson::Null, Bson::String);
    Ok(match name.filter(|name| !name.is_empty()) {
        Some(name) => Bson::Document(bson::doc! { "code": code, "name": name }),
        None => code,
    })
}

/// `getDefaultName` : the name of the folder of a new item in git, made of the names the query gives
/// (`NameGeneratorUtils.generate`), unlike the names the other items of the account have. `None` for a kind of item
/// which is not named, or a query which names nothing.
async fn default_name(app: &App, query: &Document) -> Result<Option<String>, Thrown> {
    let field = |key: &str| query.get(key).cloned().unwrap_or(Bson::Undefined);
    let with_length = |value: Bson, length: i32| Bson::Array(vec![value, Bson::Int32(length)]);
    let (parts, model) = match query.get_str("apiCategory").unwrap_or_default() {
        "INSTANCE_API_SETTINGS_JSON" => (
            vec![
                field("instanceName"),
                field("databaseName"),
                with_length(field("collectionName"), COLLECTION_LENGTH),
                field("apiId"),
            ],
            Model::InstanceApiSettings,
        ),
        "COLLECTION_SETTINGS_JSON" => (
            vec![
                field("instanceName"),
                field("databaseName"),
                with_length(field("collectionName"), COLLECTION_LENGTH),
                Bson::Undefined,
            ],
            Model::InstanceApiSettings,
        ),
        "DATABASE_SETTINGS_JSON" => (
            vec![
                field("instanceName"),
                field("databaseName"),
                with_length(Bson::Null, COLLECTION_LENGTH),
                Bson::Undefined,
            ],
            Model::InstanceApiSettings,
        ),
        _ => return Ok(None),
    };
    if !parts.iter().any(|part| is_truthy(first_of(part))) {
        return Ok(None);
    }
    let existing = match query.get("user").filter(|user| is_truthy(user)) {
        Some(user) => {
            let filter = bson::doc! { "user": user.clone() };
            let found = super::generic::find(app, model, &filter, None, None, None, None).await?;
            found
                .iter()
                .filter_map(|item| item.get("name").filter(|name| is_truthy(name)).map(am_value::js::value::to_text))
                .collect()
        }
        None => Vec::new(),
    };
    generated(&parts, &existing).map(Some)
}

/// How many characters of a part a name keeps (`maxPartLength`).
const PART_LENGTH: i32 = 6;
/// How many characters of the table or the API a name keeps : it says the most of the item (`maxCollectionLength`).
const COLLECTION_LENGTH: i32 = 22;

/// The value of a part : a list is `[value, length]`.
fn first_of(part: &Bson) -> &Bson {
    match part {
        Bson::Array(pair) => pair.first().unwrap_or(&Bson::Undefined),
        other => other,
    }
}

/// `generate` : the start of every part which has a value, without what a name of a folder may not hold, joined by
/// `_`, then made unlike the names which are there (`makeUnique`).
fn generated(parts: &[Bson], existing: &[String]) -> Result<String, Thrown> {
    let mut short = Vec::new();
    for part in parts {
        let (value, length) = match part {
            Bson::Array(pair) => {
                (pair.first().cloned().unwrap_or(Bson::Undefined), pair.get(1).cloned().unwrap_or(Bson::Undefined))
            }
            other => (other.clone(), Bson::Int32(PART_LENGTH)),
        };
        if !is_truthy(&value) {
            continue;
        }
        let Bson::String(text) = value else {
            return Err(js_error("TypeError", r#"(part || "").trim is not a function"#));
        };
        short.push(shortened(&text, &length));
    }
    let base = short.join("_");
    if base.is_empty() || !existing.contains(&base) {
        return Ok(base);
    }
    let mut counter = 2;
    while existing.iter().any(|name| *name == format!("{base}_{counter}")) {
        counter += 1;
    }
    Ok(format!("{base}_{counter}"))
}

/// `shortenPart` : the text without what is not `[a-zA-Z0-9 _-]`, its first characters (`substring(0, length || 6)`).
fn shortened(text: &str, length: &Bson) -> String {
    let clean: String = am_value::js::value::trim(text)
        .chars()
        .filter(|letter| letter.is_ascii_alphanumeric() || matches!(letter, ' ' | '_' | '-'))
        .collect();
    let length = if is_truthy(length) { to_number(length) } else { f64::from(PART_LENGTH) };
    // `substring` takes a length which is no number as 0, and never more than the text.
    let length = if length.is_nan() { 0.0 } else { length.clamp(0.0, clean.len() as f64) };
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "between 0 and the length of the text")]
    clean[..length as usize].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether a kind of item is code which runs : the others describe something (settings).
    fn runs(kind: &str) -> bool {
        matches!(
            kind,
            "CUSTOM_APIS"
                | "EVENTS"
                | "SCHEDULERS"
                | "MIGRATION_SCRIPT"
                | "PROCESS_INITIALIZER"
                | "REDIS"
                | "HOOKS_CODE_JSON"
                | "WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE"
                | "TOKEN_GENERATOR_FIELDS_GENERATOR"
                | "CUSTOM_TOKEN_GENERATOR_FUN"
                | "CUSTOM_TOKEN_VALIDATOR_FUN"
                | "UTILITY_CLASS"
                | "UTILITY_CLASSES"
                | "AM_TEST_CASE"
                | "TEST_CASES"
        )
    }

    /// The default code of every kind of settings : the kinds which run nothing (the Basic Info of a custom API and
    /// of the token generators, the settings of the APIs of a table, of a database and of a system API, a secret),
    /// and a schema, as their forms start them. What is made by chance in them is one value.
    fn defaults_of_settings() -> Document {
        let read = defaults();
        let templates = read.get_document("templates").expect("the templates");
        let mut defaults = Document::new();
        for (kind, template) in templates {
            if runs(kind) {
                continue;
            }
            let code = template
                .as_document()
                .and_then(|template| template.get_str("code").ok())
                .unwrap_or_else(|| panic!("{kind} has no code"));
            defaults.insert(
                kind,
                code.replace("\u{0}uuid", "1b9d6bcd-bbfd-4b2d-9b5d-ab8dfbbd4bed").replace("\u{0}apiUserPass", "pass"),
            );
        }
        defaults.insert("SCHEMA", include_str!("../../assets/DefaultEmptyMongoSchema.ts"));
        defaults
    }

    #[test]
    fn the_defaults_of_settings_are_typescript_which_describes() {
        let defaults = defaults_of_settings();
        let kinds: Vec<&str> = defaults.keys().map(String::as_str).collect();
        assert_eq!(
            kinds,
            [
                "SYSTEM_APIS",
                "SECRET_JSON",
                "INSTANCE_API_SETTINGS_JSON",
                "CUSTOM_API_JSON",
                "TOKEN_GENERATOR_JSON",
                "AWS_TOKEN_GENERATOR_JSON",
                "AZURE_TOKEN_GENERATOR_JSON",
                "GOOGLE_TOKEN_GENERATOR_JSON",
                "CUSTOM_TOKEN_GENERATOR_BASIC_INFO_JSON",
                "DATABASE_SETTINGS_JSON",
                "COLLECTION_SETTINGS_JSON",
                "SCHEMA",
            ]
        );
        for (kind, code) in &defaults {
            let code = code.as_str().expect("code");
            assert!(code.contains("module.exports = "), "{kind} : {code}");
            assert!(!code.contains('\u{0}'), "{kind} : a mark was left");
            // Settings ask for `types` only : the server, which runs them itself, has no package for them.
            for line in code.lines().filter(|line| line.trim_start().starts_with("import ")) {
                assert!(line.trim_end().ends_with("from 'types';"), "{kind} : {line}");
            }
            assert!(!code.contains("require("), "{kind}");
        }
    }

    #[test]
    fn every_kind_has_a_default_in_typescript() {
        let defaults = defaults();
        let kinds: Vec<&String> = defaults.get_document("templates").expect("the templates").keys().collect();
        assert!(
            kinds.iter().all(|kind| !kind.starts_with("STORE_")),
            "the AM Store is not in this backend : {kinds:?}"
        );
        assert!(kinds.len() >= 20, "{kinds:?}");
        for kind in kinds {
            let code = code_of(kind, None, "pass").unwrap_or_else(|| panic!("{kind}"));
            assert!(!code.contains('\u{0}') && !code.contains("\\u0000"), "{kind} : a mark was left in {code}");
        }
    }

    #[test]
    fn names_are_made_as_the_node_backend_makes_them() {
        let text = |value: &str| Bson::String(value.to_owned());
        let pair = |value: Bson, length: i32| Bson::Array(vec![value, Bson::Int32(length)]);
        let parts = [text("mongodb"), text("auth_testing"), pair(text("default"), COLLECTION_LENGTH), Bson::Undefined];
        assert_eq!(generated(&parts, &[]).ok().as_deref(), Some("mongod_auth_t_default"));
        let taken = ["mongod_auth_t_default".to_owned(), "mongod_auth_t_default_2".to_owned()];
        assert_eq!(generated(&parts, &taken).ok().as_deref(), Some("mongod_auth_t_default_3"));
        let odd = [text(" my.db! "), text(""), pair(text("a very long collection name indeed"), COLLECTION_LENGTH)];
        assert_eq!(generated(&odd, &[]).ok().as_deref(), Some("mydb_a very long collection"));
        // A repeated value of the query is a list : its first value with the second as the length.
        let repeated = [Bson::Array(vec![text("abcdef"), text("3")]), Bson::Array(vec![text("x"), text("b")])];
        assert_eq!(generated(&repeated, &[]).ok().as_deref(), Some("abc_"));
        assert!(generated(&[pair(Bson::Array(vec![text("a")]), 22)], &[]).is_err());
    }

    #[test]
    fn every_uuid_of_the_default_secret_is_new() {
        let first = code_of("SECRET_JSON", None, "the-pass").unwrap_or_default();
        let second = code_of("SECRET_JSON", None, "the-pass").unwrap_or_default();
        assert!(first.contains("default: 'the-pass',"));
        assert!(!first.contains('\u{0}'));
        assert_ne!(first, second);
        let named = code_of("INSTANCE_API_SETTINGS_JSON", Some("mongod_x"), "").unwrap_or_default();
        assert!(named.contains("    name: 'mongod_x', // Folder name of this item in git. It has to be unique."));
        assert_eq!(
            code_of("INSTANCE_API_SETTINGS_JSON", Some(""), ""),
            code_of("INSTANCE_API_SETTINGS_JSON", None, "")
        );
        assert!(code_of("NOT_A_CATEGORY", None, "").is_none());
    }
}
