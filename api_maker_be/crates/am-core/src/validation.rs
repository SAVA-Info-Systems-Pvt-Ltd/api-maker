//! The validations of requests and of API Maker's own documents.
//!
//! The schemas are kept as data (`assets/ajv_schemas.json`, the ones the Node.js backend validates with, where a new
//! validation is added), so a client gets the messages it always got.

use std::collections::HashMap;
use std::sync::{LazyLock, OnceLock};

use am_ajv::{Ajv, Validator};
use am_packed::{Packed, packed};
use bson::Bson;

/// A failed validation : the messages for the client, in the order of the schema.
pub type Messages = Vec<String>;

/// The schemas and the validations, as kept.
static DUMP: Packed = packed!("assets/ajv_schemas.json");

/// A validation : the `$id` of its schema, and its validator, compiled the first time the validation is asked for.
struct Slot {
    id: String,
    validator: OnceLock<Option<Validator>>,
}

/// Every validation, by name (`EValidationDataType`). Each is compiled when it is first asked for, with the schemas it
/// refers to and nothing else : a server compiles what its requests and its admin panel use, the agent of a sandbox the
/// few its calls check, and a validation never waits for a lock once compiled.
static VALIDATIONS: LazyLock<HashMap<String, Slot>> = LazyLock::new(|| {
    let Ok(dump) = serde_json::from_str::<serde_json::Value>(&DUMP.text()) else { return HashMap::new() };
    dump["validations"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, id)| Some((name.clone(), Slot { id: id.as_str()?.to_owned(), validator: OnceLock::new() })))
        .collect()
});

/// The schemas a validation is compiled from, read for each compile : a validation is compiled once in the life of a
/// process, and the schemas read hold a megabyte.
fn schemas() -> Ajv {
    let mut ajv = Ajv::new();
    let Ok(dump) = serde_json::from_str::<serde_json::Value>(&DUMP.text()) else { return ajv };
    for schema in dump["schemas"].as_object().into_iter().flat_map(serde_json::Map::values) {
        let mut schema = schema.clone();
        source_maps_are_optional(&mut schema);
        // The dump is checked by the tests of this module : a schema which can not be added is missing there.
        let _ = ajv.add_schema(schema);
    }
    ajv
}

/// The validator of the validation called `name`, compiled the first time.
fn validator_of(name: &str) -> Option<&'static Validator> {
    let slot = VALIDATIONS.get(name)?;
    slot.validator.get_or_init(|| schemas().compile_one(&slot.id).ok()).as_ref()
}

/// The schemas of the Node.js backend ask for the source map of every piece of compiled code (`hookCodeMap` of a
/// hook, `apiCodeStrMap` of a listener) : there all code is TypeScript. Code written in JavaScript is kept as it was
/// written, and has no map : a map is asked for nowhere.
fn source_maps_are_optional(schema: &mut serde_json::Value) {
    match schema {
        serde_json::Value::Object(object) => {
            if let Some(serde_json::Value::Array(required)) = object.get_mut("required") {
                required.retain(|name| !name.as_str().is_some_and(|name| name.ends_with("Map")));
            }
            object.values_mut().for_each(source_maps_are_optional);
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(source_maps_are_optional),
        _ => {}
    }
}

/// Whether there is a validation called `name`.
#[must_use]
pub fn is_known(name: &str) -> bool {
    VALIDATIONS.contains_key(name)
}

/// Validates `data` with the validation called `name` (a name of `EValidationDataType` of the Node.js backend).
///
/// `data` itself is not changed : like the Node.js backend, a copy of it is validated, in which `null` and blank
/// texts count as not given. With `each_item`, an array is validated item by item, and the first item with errors
/// ends the validation.
///
/// # Errors
///
/// The messages of the errors. A validation which is not known gives no error : the Node.js backend skips those.
pub fn validate(name: &str, data: &Bson, each_item: bool) -> Result<(), Messages> {
    // `if (!dataType || !data) return;`
    if name.is_empty() || !is_truthy(data) || !VALIDATIONS.contains_key(name) {
        return Ok(());
    }
    validate_owned(name, data.clone(), each_item)
}

/// [`validate`] for data the caller made for it : validating changes it, so the caller's own copy is the one.
///
/// # Errors
///
/// See [`validate`].
pub fn validate_owned(name: &str, mut copy: Bson, each_item: bool) -> Result<(), Messages> {
    // `if (!dataType || !data) return;`
    if name.is_empty() || !is_truthy(&copy) {
        return Ok(());
    }
    let Some(validator) = validator_of(name) else { return Ok(()) };

    am_ajv::blank_to_undefined(&mut copy);
    let check = |value: &mut Bson| {
        validator.validate(value).map_err(|errors| {
            // ajv-errors writes errors without a message, which say nothing : they are left out.
            errors.into_iter().map(|error| error.message).filter(|message| !message.is_empty()).collect::<Messages>()
        })
    };
    match &mut copy {
        Bson::Array(items) if each_item => items.iter_mut().try_for_each(check),
        value => check(value),
    }
}

/// JavaScript's truthiness.
fn is_truthy(value: &Bson) -> bool {
    match value {
        Bson::Null | Bson::Undefined => false,
        Bson::Boolean(flag) => *flag,
        Bson::String(text) => !text.is_empty(),
        Bson::Int32(number) => *number != 0,
        Bson::Int64(number) => *number != 0,
        Bson::Double(number) => *number != 0.0 && !number.is_nan(),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use bson::{bson, doc};

    use super::*;

    #[test]
    fn code_written_in_javascript_is_valid_without_a_source_map() {
        // A hook in JavaScript inside a version of a custom API : its code is kept as written, its map is empty, which
        // a validation reads as not given.
        let hook = bson!({ "_id": "608ea15e890e0c4d20101a4d", "name": "js", "hookCode": "module.exports = async g => null;", "hookCodeJS": "module.exports = async g => null;", "hookCodeMap": "", "codeLanguage": "javascript" });
        let api = bson!({
            "name": "lang_hooks", "path": "/lang_hooks", "user": "608ea15e890e0c4d20101a4d", "requestMethod": "POST",
            "functionCode": "x", "functionCodeJS": "x", "functionBasicInfo": "x", "functionBasicInfoJS": "x", "guid": "g",
            "versions": [{ "version": "-1", "name": "Original", "apiCodeStr": "x", "apiCodeStrJS": "x", "isActive": true, "preHooks": [hook.clone()], "postHooks": [hook] }],
        });
        let said = validate("MongooseCustomApis", &api, true).err().unwrap_or_default();
        assert!(!said.iter().any(|message| message.contains("Map")), "{said:?}");
        // What is compiled is still asked for.
        let mut schema = serde_json::json!({ "required": ["name", "hookCodeJS", "hookCodeMap"], "items": { "required": ["apiCodeStrMap", "apiCodeStrJS"] }, "properties": { "hookCodeMap": { "type": "string" } } });
        source_maps_are_optional(&mut schema);
        assert_eq!(schema["required"], serde_json::json!(["name", "hookCodeJS"]));
        assert_eq!(schema["items"]["required"], serde_json::json!(["apiCodeStrJS"]));
        assert!(schema["properties"]["hookCodeMap"].is_object(), "the property itself stays described");
    }

    /// How long the validations of every request of a table API take (`cargo test --release -p am-core --lib
    /// validation::tests::time_of_the_validations -- --ignored --nocapture`).
    #[test]
    #[ignore = "a measure, not a check"]
    fn time_of_the_validations() {
        let query =
            bson!({ "limit": "10", "skip": "0", "sort": "name", "select": "name,email", "find": "{\"name\":\"a\"}" });
        let body = bson!({ "find": { "name": "a", "age": { "$gt": 5 } }, "limit": 10, "skip": 0, "sort": { "name": 1 }, "select": { "name": 1 } });
        let wrong = bson!({ "find": 5, "limit": "many", "sort": [1] });
        for (name, data) in [("CrudGenAqp", &query), ("CrudGenQuery", &body), ("CrudGenQuery", &wrong)] {
            let _ = validate(name, data, true);
            let rounds = 200_000;
            let started = std::time::Instant::now();
            for _ in 0..rounds {
                let _ = std::hint::black_box(validate(name, std::hint::black_box(data), true));
            }
            let each = started.elapsed().as_nanos() / rounds;
            println!(
                "{name} {} : {each} ns each, errors {:?}",
                if std::ptr::eq(data, &wrong) { "invalid" } else { "valid" },
                validate(name, data, true).err()
            );
        }
    }

    #[test]
    fn every_validation_of_the_dump_is_loaded() {
        let dump: serde_json::Value = serde_json::from_str(include_str!("../assets/ajv_schemas.json")).expect("JSON");
        let names = dump["validations"].as_object().expect("validations");
        assert!(names.len() >= 90, "{} validations", names.len());
        for name in names.keys() {
            assert!(VALIDATIONS.contains_key(name), "{name} is not loaded");
            assert!(validator_of(name).is_some(), "{name} does not compile");
        }
    }

    #[test]
    fn messages_are_the_ones_of_the_schemas() {
        let query = Bson::Document(doc! { "find": "x", "limit": 0, "skip": 5 });
        assert_eq!(
            validate("CrudGenAqp", &query, true),
            Err(vec![
                "Please provide find property value as object.".to_owned(),
                "You can provide limit value as positive number greater than or equal to 1.".to_owned(),
            ])
        );
        assert_eq!(validate("CrudGenAqp", &Bson::Document(doc! { "find": {}, "limit": 5 }), true), Ok(()));
    }

    #[test]
    fn nothing_to_validate_is_valid() {
        assert_eq!(validate("CrudGenAqp", &Bson::Null, true), Ok(()));
        assert_eq!(validate("CrudGenAqp", &Bson::Undefined, true), Ok(()));
        assert_eq!(validate("", &Bson::Document(doc! { "find": 5 }), true), Ok(()));
        assert_eq!(validate("NoSuchValidation", &Bson::Document(doc! { "find": 5 }), true), Ok(()));
    }

    #[test]
    fn an_array_is_validated_item_by_item_and_stops_at_the_first_bad_one() {
        let items = bson!([{ "find": {} }, { "find": 1 }, { "limit": 0 }]);
        assert_eq!(
            validate("CrudGenAqp", &items, true),
            Err(vec!["Please provide find property value as object.".to_owned()])
        );
    }

    #[test]
    fn the_value_handed_in_is_not_changed() {
        let data = Bson::Document(doc! { "name": "  padded  ", "note": Bson::Null });
        let before = data.clone();
        let _ = validate("MongooseSecrets", &data, true);
        assert_eq!(data, before);
    }
}
