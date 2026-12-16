//! The validations of API Maker, on values for which the Ajv of the Node.js backend gave the errors.
//!
//! `tests/data/vectors.json` was recorded from the Node.js edition, with the schemas of
//! `am-core/assets/ajv_schemas.json`. Every error is compared : its keyword, where it is in the value and in the schema,
//! and its message, in the order Ajv gave them.

use std::collections::HashMap;

use am_ajv::Ajv;
use serde_json::Value as Json;

#[test]
fn every_vector_gets_the_errors_ajv_gave() {
    let schemas: Json =
        serde_json::from_str(include_str!("../../am-core/assets/ajv_schemas.json")).expect("the schemas are JSON");
    // AM_AJV_VECTORS names another file of vectors of the same form.
    let vectors = match std::env::var("AM_AJV_VECTORS") {
        Ok(path) => std::fs::read_to_string(path).expect("the file of AM_AJV_VECTORS can be read"),
        Err(_) => include_str!("data/vectors.json").to_owned(),
    };
    let vectors: Vec<Json> = serde_json::from_str(&vectors).expect("the vectors are JSON");

    let mut ajv = Ajv::new();
    for schema in schemas["schemas"].as_object().expect("schemas").values() {
        ajv.add_schema(schema.clone()).expect("a schema with an id");
    }
    ajv.compile().expect("every schema compiles");
    let ids: HashMap<&str, &str> = schemas["validations"]
        .as_object()
        .expect("validations")
        .iter()
        .map(|(name, id)| (name.as_str(), id.as_str().expect("an id")))
        .collect();

    let mut failures = Vec::new();
    for (index, vector) in vectors.iter().enumerate() {
        let name = vector["v"].as_str().expect("the name of a validation");
        let validator = ajv.validator(ids[name]).expect("the validation is compiled");
        let mut data = am_value::json::parse(&vector["d"].to_string()).expect("the value is JSON");
        am_ajv::blank_to_undefined(&mut data);

        let expected: Vec<[String; 4]> = vector["e"]
            .as_array()
            .expect("errors")
            .iter()
            .map(|error| std::array::from_fn(|part| error[part].as_str().expect("a text").to_owned()))
            .collect();
        let actual: Vec<[String; 4]> = match validator.validate(&mut data) {
            Ok(()) => Vec::new(),
            Err(errors) => errors
                .into_iter()
                .map(|error| [error.keyword, error.instance_path, error.schema_path, error.message])
                .collect(),
        };
        if actual != expected {
            failures.push(format!(
                "#{index} {name}\n  value    {}\n  expected {expected:?}\n  actual   {actual:?}",
                vector["d"]
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} vectors differ. The first ones :\n{}",
        failures.len(),
        vectors.len(),
        failures.iter().take(8).cloned().collect::<Vec<_>>().join("\n")
    );
}
