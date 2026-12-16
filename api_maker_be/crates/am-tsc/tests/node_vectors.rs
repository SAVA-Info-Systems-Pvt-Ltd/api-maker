//! TypeScript for which `@swc/core` gave the JavaScript, the source map or the error.
//!
//! `tests/data/vectors.json` was recorded with `@swc/core` 1.16.13 (`swc.transform` of every text, with the options
//! of `TypescriptUtils.convertTsToJs` of the Node.js backend). Every byte is compared : what runs is the JavaScript
//! kept at the moment code is saved, and the lines of an error are found through the source map.
//!
//! The Node.js backend itself has `@swc/core` 1.15.7 : for 59 of the 345 texts that one writes other letters (the
//! helpers of classes with more brackets, three source maps), for the same code.

use serde_json::Value as Json;

#[test]
fn every_vector_compiles_to_what_node_made() {
    // AM_TSC_VECTORS names another file of vectors of the same form.
    let vectors = match std::env::var("AM_TSC_VECTORS") {
        Ok(path) => std::fs::read_to_string(path).expect("the file of AM_TSC_VECTORS can be read"),
        Err(_) => include_str!("data/vectors.json").to_owned(),
    };
    let vectors: Vec<Json> = serde_json::from_str(&vectors).expect("the vectors are JSON");
    assert!(vectors.len() > 100, "{} vectors", vectors.len());

    let mut failures = Vec::new();
    for (index, vector) in vectors.iter().enumerate() {
        let code = vector["ts"].as_str().expect("the TypeScript");
        let wanted = match vector.get("error").and_then(Json::as_str) {
            Some(error) => Err(error.to_owned()),
            None => Ok((
                vector["js"].as_str().expect("the JavaScript").to_owned(),
                vector["map"].as_str().expect("the source map").to_owned(),
            )),
        };
        let made = am_tsc::to_javascript(code).map(|made| (made.code, made.map));
        if made != wanted {
            failures.push(format!("#{index} {:?}\n  wanted {wanted:?}\n  made   {made:?}", shortened(code)));
        }
    }
    assert!(failures.is_empty(), "{} of {} differ :\n{}", failures.len(), vectors.len(), failures.join("\n"));
}

fn shortened(code: &str) -> String {
    code.chars().take(80).collect()
}
