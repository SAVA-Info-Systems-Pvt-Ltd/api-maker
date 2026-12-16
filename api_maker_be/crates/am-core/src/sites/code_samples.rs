//! Code made for the person of the panel by the JavaScript libraries api_maker_be uses, run by QuickJS in the program
//! `am_tools` ([`crate::tools`]) : the languages a request can be written in and the request written in one
//! (`PostmanApi`, `PostmanCGUtils` : postman-code-generators), and the models of a JSON value
//! (`InstancesMUtils.getModelFromJSON`, `QuickTypeUtils` : quicktype-core). The answers are the ones of the libraries,
//! byte for byte (am-tools' `tests/node_vectors.rs`).

use std::sync::{Arc, OnceLock};

use am_tools_client::Library;

use bson::{Bson, doc};

use am_value::js::value::{is_truthy, to_text};

use super::instances::js_error;
use crate::app::App;
use crate::consts::status;
use crate::error::Thrown;
use crate::request::ApiRequest;

/// A page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Name {
    /// `POST /api/sites/postman/language-list` : the languages and variants of the snippets.
    SnippetLanguages,
    /// `POST /api/sites/postman/get-snippet` : a request written in a language.
    Snippet,
    /// `POST /api/sites/mock/get-model-from-json` : the models of a JSON value in a language, open to all.
    ModelFromJson,
}

impl Name {
    /// The models are answered without the token of the panel, as every route under `/api/sites/mock`.
    #[must_use]
    pub fn is_public(self) -> bool {
        matches!(self, Self::ModelFromJson)
    }

    /// The page of the models catches what it throws and answers it as errors; what the pages of the snippets
    /// throw reaches the error handler of the server.
    #[must_use]
    pub fn catches(self) -> bool {
        matches!(self, Self::ModelFromJson)
    }
}

/// The longest JSON value the models are made of : the page is open to all, and a model is made of a sample.
const MOST_JSON: usize = 2 * 1024 * 1024;

/// Does what a page asks.
///
/// # Errors
///
/// What the library threw, or that it could not run.
pub async fn handle(_app: &Arc<App>, request: &ApiRequest, name: Name) -> Result<Bson, Thrown> {
    match name {
        Name::SnippetLanguages => {
            // The list is the library's own : asked once, kept for the life of the process.
            static LIST: OnceLock<serde_json::Value> = OnceLock::new();
            let list = match LIST.get() {
                Some(list) => list.clone(),
                None => {
                    let list = called(Library::Postman, "languageList", serde_json::json!([])).await?;
                    LIST.get_or_init(|| list).clone()
                }
            };
            Ok(am_value::json5::from_json(list))
        }
        Name::Snippet => {
            let payload = json_of(&request.body);
            match called(Library::Postman, "snippet", serde_json::Value::Array(vec![payload])).await? {
                serde_json::Value::String(code) => Ok(Bson::String(code)),
                serde_json::Value::Null => Ok(Bson::String(String::new())),
                other => Ok(Bson::String(other.to_string())),
            }
        }
        Name::ModelFromJson => {
            let body = request.body.as_document().cloned().unwrap_or_default();
            let json = body.get("json").cloned().unwrap_or(Bson::Undefined);
            let json_text = am_value::json::to_string(&json);
            if json_text.len() > MOST_JSON {
                let message = format!(
                    "The JSON value is too large to make a model of : {} bytes, {MOST_JSON} at most.",
                    json_text.len()
                );
                return Err(Thrown::Errors(vec![doc! { "code": status::BAD_REQUEST, "message": message }]));
            }
            let language = body.get("language").filter(|language| is_truthy(language)).map(to_text).unwrap_or_default();
            // `body.className || ''`
            let class_name = body.get("className").filter(|name| is_truthy(name)).map(to_text).unwrap_or_default();
            let json: serde_json::Value = serde_json::from_str(&json_text).unwrap_or(serde_json::Value::Null);
            let lines =
                match called(Library::Quicktype, "model", serde_json::json!([language, class_name, json])).await? {
                    serde_json::Value::Array(lines) => lines,
                    other => return Err(Thrown::exception(format!("quicktype answered no lines : {other}"))),
                };
            Ok(Bson::Array(
                lines
                    .into_iter()
                    .map(|line| Bson::String(line.as_str().map(str::to_owned).unwrap_or_default()))
                    .collect(),
            ))
        }
    }
}

/// A value of the body as JSON, as the library is given it.
fn json_of(value: &Bson) -> serde_json::Value {
    serde_json::from_str(&am_value::json::to_string(value)).unwrap_or(serde_json::Value::Null)
}

/// A call of a function of a library, in the program `am_tools` : what it threw is an `Error` of JavaScript (a
/// `TypeError` when it read a property of nothing).
async fn called(library: Library, function: &str, arguments: serde_json::Value) -> Result<serde_json::Value, Thrown> {
    match crate::tools::tools().library(library, function, arguments).await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(message)) => {
            let kind = if message.starts_with("Cannot read properties of ") { "TypeError" } else { "Error" };
            Err(js_error(kind, message))
        }
        Err(unavailable) => Err(crate::tools::unavailable(&format!("{} could not run", library.name()), &unavailable)),
    }
}
