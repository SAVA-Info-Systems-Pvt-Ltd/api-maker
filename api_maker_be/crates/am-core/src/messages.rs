//! The texts of API Maker's own errors (`AM_00012`, ...).
//!
//! A text is a template with `{name}` places. The templates of the product are in `assets/messages.json`,
//! where a new text is added.

use std::collections::HashMap;
use std::sync::LazyLock;

use am_value::js::value::to_text;
use bson::Bson;

static TEMPLATES: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    let mut templates = HashMap::new();
    let Ok(serde_json::Value::Object(entries)) = serde_json::from_str(include_str!("../assets/messages.json")) else {
        return templates;
    };
    for (id, entry) in entries {
        if let Some(template) = entry.get("template").and_then(serde_json::Value::as_str) {
            templates.insert(id, template.to_owned());
        }
    }
    templates
});

/// The message with the id `id`, with `data` filled into its places.
#[must_use]
pub fn message(id: &str, data: &[(&str, &Bson)]) -> String {
    filled(TEMPLATES.get(id).map(String::as_str).unwrap_or_default(), data)
}

/// A template given by an account (a message of a schema for a language, `TU.getTUString` with its template), with
/// `data` filled into its places as into the templates of the product.
#[must_use]
pub fn filled(template: &str, data: &[(&str, &Bson)]) -> String {
    if data.is_empty() {
        return template.to_owned();
    }
    fill(template, |name| {
        let (_, value) = data.iter().find(|(key, _)| *key == name)?;
        // `null` and `undefined` print as nothing.
        match value {
            Bson::Null | Bson::Undefined => None,
            shown => Some(to_text(shown)),
        }
    })
}

/// The message with texts filled in, for the usual case of places holding texts.
#[must_use]
pub fn message_with(id: &str, data: &[(&str, &str)]) -> String {
    let values: Vec<(&str, Bson)> =
        data.iter().map(|(name, value)| (*name, Bson::String((*value).to_owned()))).collect();
    let borrowed: Vec<(&str, &Bson)> = values.iter().map(|(name, value)| (*name, value)).collect();
    message(id, &borrowed)
}

/// lodash `_.template` with `{...}` as the place : every `{name}` is replaced by the value of `name`, by nothing
/// when there is none.
fn fill(template: &str, value_of: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let Some(length) = rest[start + 1..].find('}') else { break };
        out.push_str(&rest[..start]);
        let name = rest[start + 1..start + 1 + length].trim();
        // `null` and `undefined` print as nothing.
        if let Some(value) = value_of(name) {
            out.push_str(&value);
        }
        rest = &rest[start + length + 2..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_of_the_product() {
        assert_eq!(message("AM_00012", &[]), "Please provide id param value");
        assert_eq!(
            message_with("AM_00099", &[("value", "nouser")]),
            "Please provide valid API path. Can not find any user with path 'nouser'."
        );
        assert_eq!(
            message("AM_00053", &[("value", &Bson::Int32(1))]),
            "Unable to convert '1' to objectId based on your schema type."
        );
        assert_eq!(message("AM_NO_SUCH", &[]), "");
    }

    #[test]
    fn a_missing_value_prints_as_nothing() {
        assert_eq!(message_with("AM_00031", &[("other", "x")]), "Instance with name '' does not exist.");
    }

    #[test]
    fn braces_which_are_not_places_stay() {
        assert_eq!(fill("a {b} c { d", |_| Some("X".to_owned())), "a X c { d");
        assert_eq!(fill("{a}{b}", |name| (name == "a").then(|| "1".to_owned())), "1");
    }
}
