//! JSON schema validation which answers like Ajv.
//!
//! The Node.js backend validates requests and its own documents with Ajv 8 (`allErrors`, `allowUnionTypes`), the
//! `transform`, `oneRequired` and `regexp` keywords of ajv-keywords, the `date-time` format of ajv-formats and the
//! `errorMessage` keyword of ajv-errors (`singleError`). Clients see the messages, and their order, so this crate
//! does not only decide whether a value is valid : it produces the errors Ajv produces, in the order Ajv produces
//! them. It follows the code Ajv generates, keyword by keyword, including the places where that code surprises.
//!
//! Values are [`bson::Bson`], the value type of the backend. `Bson::Undefined` is JavaScript's `undefined` : a
//! property holding it is missing for `required` and `properties`, and present for `additionalProperties`.
//!
//! Schemas are compiled once ([`Ajv::add_schema`], [`Ajv::compile`]) and shared between threads.

mod compile;
mod format;
mod validate;
mod value;

pub use compile::{Ajv, CompileError, Validator};
pub use validate::ValidationError;

use bson::Bson;

/// Turns what stands for "not given" into `undefined`, the way the backend does before it validates : an entry of
/// an object or of an array which is `null`, or a text of white space only.
///
/// It follows `ValidationUtils.setUndefinedInNotPresentValues` of the Node.js backend, which is not even handed :
/// the entries of the value itself and of every object below it are replaced, an array which is the entry of
/// something is only walked for what its items hold. So in `{ a: [null, [null]] }` the first `null` stays and the
/// second one becomes `undefined`.
pub fn blank_to_undefined(value: &mut Bson) {
    match value {
        Bson::Document(object) => object.iter_mut().for_each(|(_, entry)| blank_entry(entry)),
        Bson::Array(items) => items.iter_mut().for_each(blank_entry),
        _ => {}
    }
}

fn blank_entry(entry: &mut Bson) {
    match entry {
        Bson::Null => *entry = Bson::Undefined,
        Bson::String(text) if value::js_trim(text).is_empty() => *entry = Bson::Undefined,
        Bson::Array(items) => items.iter_mut().for_each(blank_to_undefined),
        Bson::Document(_) => blank_to_undefined(entry),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use bson::{Bson, bson};

    use super::blank_to_undefined;

    #[test]
    fn null_and_blank_texts_become_undefined_where_the_backend_looks() {
        let mut value = bson!({
            "a": null, "b": "  ", "c": "x", "d": { "e": null },
            "list": [null, "", { "f": "\t" }, [null, " ", { "g": null }]],
        });
        blank_to_undefined(&mut value);
        let u = Bson::Undefined;
        assert_eq!(
            value,
            bson!({
                "a": u.clone(), "b": u.clone(), "c": "x", "d": { "e": u.clone() },
                "list": [null, "", { "f": u.clone() }, [u.clone(), u.clone(), { "g": u.clone() }]],
            })
        );

        let mut list = bson!([null, " ", { "a": null }, [null]]);
        blank_to_undefined(&mut list);
        assert_eq!(list, bson!([u.clone(), u.clone(), { "a": u }, [null]]));

        let mut text = Bson::String(" ".to_owned());
        blank_to_undefined(&mut text);
        assert_eq!(text, Bson::String(" ".to_owned()));
    }
}
