//! What Node.js answered for the models of JSON values and the snippets of requests : the bundles run by QuickJS
//! answer the same, byte for byte, errors included.
//!
//! `tests/data/vectors.json` is what the same libraries answer in Node.js, at the versions of the bundles
//! (`assets/versions.json` : `quicktype-core` 26.0.0, `postman-code-generators` 2.1.1), called the way the Node.js
//! edition calls them (`QuickTypeUtils`, `PostmanCGUtils`) : the 20 languages of the page of the models over JSON
//! values, the 35 languages and variants of the snippets over the requests the page of the APIs sends, with the
//! default options and with others. The Node.js edition itself has `quicktype-core` 23 : about half of the
//! models are written otherwise by 26 (`unknown[]` for `any[]`, data classes of Python, only the types where 23
//! wrote the readers of JSON too), the snippets are the same.

use serde_json::Value as Json;

/// The vectors : nothing when the file is no JSON, which the tests then notice.
fn vectors() -> Json {
    serde_json::from_str(include_str!("data/vectors.json")).unwrap_or(Json::Null)
}

/// What a vector says was answered : the value, or the message of what was thrown.
fn wanted(vector: &Json) -> Result<Json, String> {
    match vector.get("error").and_then(Json::as_str) {
        Some(error) => Err(error.to_owned()),
        None => Ok(vector.get("value").cloned().unwrap_or(Json::Null)),
    }
}

#[test]
fn the_languages_of_the_snippets_are_the_ones_of_node() {
    let vectors = vectors();
    assert_eq!(am_tools::libraries::snippet_languages().expect("the languages"), vectors["languages"]);
    assert_eq!(vectors["languages"].as_array().map(Vec::len), Some(35));
}

#[test]
fn every_model_is_the_one_node_made() {
    let vectors = vectors();
    let models = vectors["quicktype"].as_array().expect("the models");
    assert!(models.len() > 100, "{} vectors", models.len());
    let mut failures = Vec::new();
    for (index, vector) in models.iter().enumerate() {
        let language = vector["language"].as_str().unwrap_or_default();
        let class_name = vector["className"].as_str().unwrap_or_default();
        let made = am_tools::libraries::model_from_json(language, class_name, &vector["json"]).map(Json::from);
        let wanted = wanted(vector);
        if made != wanted {
            failures.push(format!("#{index} {language} {class_name:?}\n  wanted {wanted:?}\n  made   {made:?}"));
        }
    }
    assert!(failures.is_empty(), "{} of {} differ :\n{}", failures.len(), models.len(), failures.join("\n"));
}

#[test]
fn every_snippet_is_the_one_node_made() {
    let vectors = vectors();
    let snippets = vectors["snippets"].as_array().expect("the snippets");
    assert!(snippets.len() > 400, "{} vectors", snippets.len());
    let mut failures = Vec::new();
    for (index, vector) in snippets.iter().enumerate() {
        let payload = &vector["payload"];
        let made = am_tools::libraries::snippet(payload).map(Json::from);
        let wanted = wanted(vector);
        if made != wanted {
            let name = format!("{} {} {}", payload["key"], payload["variant"], payload["method"]);
            failures.push(format!("#{index} {name}\n  wanted {wanted:?}\n  made   {made:?}"));
        }
    }
    assert!(failures.is_empty(), "{} of {} differ :\n{}", failures.len(), snippets.len(), failures.join("\n"));
}
