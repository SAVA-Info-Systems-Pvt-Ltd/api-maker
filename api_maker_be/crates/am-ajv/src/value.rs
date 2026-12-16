//! What JavaScript sees in a value.

use bson::Bson;
use serde_json::Value as Json;

/// The types of JSON schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Type {
    Object,
    Array,
    String,
    Number,
    Integer,
    Boolean,
    Null,
}

impl Type {
    pub(crate) fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "object" => Self::Object,
            "array" => Self::Array,
            "string" => Self::String,
            "number" => Self::Number,
            "integer" => Self::Integer,
            "boolean" => Self::Boolean,
            "null" => Self::Null,
            _ => return None,
        })
    }

    /// Ajv's check of a data type, with `strictNumbers`.
    pub(crate) fn matches(self, value: &Bson) -> bool {
        match self {
            Self::Object => is_object(value),
            Self::Array => matches!(value, Bson::Array(_)),
            Self::String => matches!(value, Bson::String(_) | Bson::Symbol(_)),
            Self::Number => number(value).is_some(),
            Self::Integer => number(value).is_some_and(|number| number % 1.0 == 0.0),
            Self::Boolean => matches!(value, Bson::Boolean(_)),
            Self::Null => matches!(value, Bson::Null),
        }
    }
}

/// `typeof value == "object"`, not null and not an array : plain objects, and the instances of classes (an id, a
/// date, a regular expression).
pub(crate) fn is_object(value: &Bson) -> bool {
    !matches!(
        value,
        Bson::Array(_)
            | Bson::String(_)
            | Bson::Symbol(_)
            | Bson::Boolean(_)
            | Bson::Null
            | Bson::Undefined
            | Bson::Int32(_)
            | Bson::Int64(_)
            | Bson::Double(_)
            | Bson::JavaScriptCode(_)
    )
}

/// The value as a finite JavaScript number.
pub(crate) fn number(value: &Bson) -> Option<f64> {
    match value {
        Bson::Int32(number) => Some(f64::from(*number)),
        #[expect(clippy::cast_precision_loss, reason = "a JavaScript number is a double")]
        Bson::Int64(number) => Some(*number as f64),
        Bson::Double(number) if number.is_finite() => Some(*number),
        _ => None,
    }
}

/// `fast-deep-equal` of a value and a value written in a schema (`const`, `enum`).
pub(crate) fn equals(value: &Bson, schema: &Json) -> bool {
    match (value, schema) {
        (Bson::Null, Json::Null) => true,
        (Bson::Boolean(left), Json::Bool(right)) => left == right,
        (Bson::String(left) | Bson::Symbol(left), Json::String(right)) => left == right,
        (_, Json::Number(right)) => match (number(value), right.as_f64()) {
            (Some(left), Some(right)) => left == right,
            _ => false,
        },
        (Bson::Array(left), Json::Array(right)) => {
            left.len() == right.len() && left.iter().zip(right).all(|(left, right)| equals(left, right))
        }
        (Bson::Document(left), Json::Object(right)) => {
            left.len() == right.len()
                && left.iter().all(|(key, left)| right.get(key).is_some_and(|right| equals(left, right)))
        }
        _ => false,
    }
}

/// `ucs2length` : the length of a text in code points.
pub(crate) fn code_points(text: &str) -> u64 {
    text.chars().count() as u64
}

/// `String.prototype.trim` : JavaScript's white space and line terminators.
pub(crate) fn js_trim(text: &str) -> &str {
    text.trim_matches(is_js_space)
}

pub(crate) fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\u{9}'..='\u{d}'
            | ' '
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
            | '\u{feff}'
    )
}

/// One segment of a JSON pointer.
pub(crate) fn push_pointer_segment(out: &mut String, segment: &str) {
    out.push('/');
    for c in segment.chars() {
        match c {
            '~' => out.push_str("~0"),
            '/' => out.push_str("~1"),
            other => out.push(other),
        }
    }
}

/// A segment of a JSON pointer as the text it stands for.
pub(crate) fn unescape_pointer_segment(segment: &str) -> String {
    segment.replace("~1", "/").replace("~0", "~")
}

#[cfg(test)]
mod tests {
    use bson::{Bson, doc, oid::ObjectId};
    use serde_json::json;

    use super::*;

    #[test]
    fn types_are_the_ones_javascript_reports() {
        assert!(Type::Object.matches(&Bson::Document(doc! {})));
        assert!(Type::Object.matches(&Bson::ObjectId(ObjectId::new())));
        assert!(!Type::Object.matches(&Bson::Array(vec![])));
        assert!(!Type::Object.matches(&Bson::Null));
        assert!(!Type::Object.matches(&Bson::Undefined));
        assert!(Type::Integer.matches(&Bson::Double(5.0)));
        assert!(!Type::Integer.matches(&Bson::Double(5.5)));
        assert!(Type::Number.matches(&Bson::Int64(5)));
        assert!(!Type::Number.matches(&Bson::Double(f64::NAN)));
        assert!(!Type::Number.matches(&Bson::String("5".to_owned())));
        assert!(Type::Null.matches(&Bson::Null));
        assert!(!Type::Null.matches(&Bson::Undefined));
    }

    #[test]
    fn values_equal_what_a_schema_wrote() {
        assert!(equals(&Bson::Int32(5), &json!(5)));
        assert!(equals(&Bson::Double(5.0), &json!(5)));
        assert!(!equals(&Bson::String("5".to_owned()), &json!(5)));
        assert!(equals(&Bson::Null, &json!(null)));
        assert!(!equals(&Bson::Undefined, &json!(null)));
        assert!(equals(&Bson::Document(doc! { "a": [1, "x"] }), &json!({ "a": [1, "x"] })));
        assert!(!equals(&Bson::Document(doc! { "a": 1, "b": 2 }), &json!({ "a": 1 })));
    }

    #[test]
    fn pointers_escape_and_unescape() {
        let mut path = String::new();
        push_pointer_segment(&mut path, "a/b~c");
        assert_eq!(path, "/a~1b~0c");
        assert_eq!(unescape_pointer_segment("a~1b~0c"), "a/b~c");
    }

    #[test]
    fn length_counts_code_points_and_trim_knows_javascript_spaces() {
        assert_eq!(code_points("a😀b"), 3);
        assert_eq!(js_trim("\u{feff} a b\u{a0}\n"), "a b");
    }
}
