//! What JavaScript does with a value : whether it counts as true, what its text is, what `typeof` says.
//!
//! A value is [`bson::Bson`]. `Bson::Undefined` is JavaScript's `undefined`, and the numbers of all three widths are
//! its one number type.

use bson::{Bson, Document};

use super::date::iso_string;
use super::number::{number_to_string, string_to_number};

/// The value as a JavaScript number, when it is a number.
#[must_use]
pub fn as_number(value: &Bson) -> Option<f64> {
    match value {
        Bson::Int32(number) => Some(f64::from(*number)),
        #[expect(clippy::cast_precision_loss, reason = "a JavaScript number is a double")]
        Bson::Int64(number) => Some(*number as f64),
        Bson::Double(number) => Some(*number),
        _ => None,
    }
}

/// Whether the value is `null` or `undefined`.
#[must_use]
pub fn is_nullish(value: &Bson) -> bool {
    matches!(value, Bson::Null | Bson::Undefined)
}

/// `!!value`
#[must_use]
pub fn is_truthy(value: &Bson) -> bool {
    match value {
        Bson::Null | Bson::Undefined => false,
        Bson::Boolean(flag) => *flag,
        Bson::String(text) | Bson::Symbol(text) => !text.is_empty(),
        other => as_number(other).is_none_or(|number| number != 0.0 && !number.is_nan()),
    }
}

/// `typeof value`
#[must_use]
pub fn type_of(value: &Bson) -> &'static str {
    match value {
        Bson::Undefined => "undefined",
        Bson::Boolean(_) => "boolean",
        Bson::String(_) | Bson::Symbol(_) => "string",
        Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_) => "number",
        _ => "object",
    }
}

/// The text of an object id : its 24 hex digits, what `to_hex` of the driver gives. That one is written digit by digit.
#[must_use]
pub fn id_text(id: &bson::oid::ObjectId) -> String {
    str::from_utf8(&crate::json::object_id_digits(id.bytes())).unwrap_or_default().to_owned()
}

/// `String(value)` : the text a template literal or a concatenation gives.
#[must_use]
pub fn to_text(value: &Bson) -> String {
    match value {
        Bson::String(text) | Bson::Symbol(text) => text.clone(),
        Bson::Int32(number) => number.to_string(),
        Bson::Int64(number) => number.to_string(),
        Bson::Double(number) => number_to_string(*number),
        Bson::Boolean(flag) => flag.to_string(),
        Bson::Null => "null".to_owned(),
        Bson::Undefined => "undefined".to_owned(),
        Bson::ObjectId(id) => id_text(id),
        // A date prints in the time zone of the process in JavaScript. The ISO text says the same moment.
        Bson::DateTime(date) => iso_string(date.timestamp_millis()).unwrap_or_else(|| "Invalid Date".to_owned()),
        Bson::Array(items) => {
            // Array.prototype.join : null and undefined are empty.
            let texts: Vec<String> =
                items.iter().map(|item| if is_nullish(item) { String::new() } else { to_text(item) }).collect();
            texts.join(",")
        }
        Bson::RegularExpression(regex) => format!("/{}/{}", regex.pattern, regex.options),
        Bson::Decimal128(decimal) => decimal.to_string(),
        Bson::Binary(binary) => String::from_utf8_lossy(&binary.bytes).into_owned(),
        _ => "[object Object]".to_owned(),
    }
}

/// `Number(value)`
#[must_use]
pub fn to_number(value: &Bson) -> f64 {
    match value {
        Bson::String(text) | Bson::Symbol(text) => string_to_number(text),
        Bson::Boolean(flag) => f64::from(u8::from(*flag)),
        Bson::Null => 0.0,
        Bson::Undefined => f64::NAN,
        #[expect(clippy::cast_precision_loss, reason = "a JavaScript number is a double")]
        Bson::DateTime(date) => date.timestamp_millis() as f64,
        // A list is the text of its items, joined by commas : `[]` is 0, `["7"]` is 7, `[null]` is 0.
        Bson::Array(_) => string_to_number(&to_text(value)),
        other => as_number(other).unwrap_or(f64::NAN),
    }
}

/// `left === right`. Objects and arrays are the same only when they are the same object, which two values here
/// never are : they compare as different.
#[must_use]
pub fn strict_equals(left: &Bson, right: &Bson) -> bool {
    match (left, right) {
        (Bson::Null, Bson::Null) | (Bson::Undefined, Bson::Undefined) => true,
        (Bson::Boolean(left), Bson::Boolean(right)) => left == right,
        (Bson::String(left) | Bson::Symbol(left), Bson::String(right) | Bson::Symbol(right)) => left == right,
        _ => match (as_number(left), as_number(right)) {
            (Some(left), Some(right)) => left == right,
            _ => false,
        },
    }
}

/// lodash `_.isEmpty` : nothing to iterate. `null`, `undefined`, numbers and booleans are empty too.
#[must_use]
pub fn is_empty(value: &Bson) -> bool {
    match value {
        Bson::String(text) | Bson::Symbol(text) => text.is_empty(),
        Bson::Array(items) => items.is_empty(),
        Bson::Document(object) => object.is_empty(),
        _ => true,
    }
}

/// lodash `_.get(object, path)` : the value at a path like `a.b[0].c`. `None` when a step does not exist.
#[must_use]
pub fn get_path<'a>(value: &'a Bson, path: &str) -> Option<&'a Bson> {
    let mut current = value;
    for step in path_steps(path) {
        current = match current {
            Bson::Document(object) => object.get(step)?,
            Bson::Array(items) => items.get(step.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(current)
}

/// [`get_path`] starting at an object.
#[must_use]
pub fn get_in<'a>(object: &'a Document, path: &str) -> Option<&'a Bson> {
    let mut steps = path_steps(path);
    let first = object.get(steps.next()?)?;
    let rest: Vec<&str> = steps.collect();
    if rest.is_empty() {
        return Some(first);
    }
    let mut current = first;
    for step in rest {
        current = match current {
            Bson::Document(object) => object.get(step)?,
            Bson::Array(items) => items.get(step.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(current)
}

/// `new RegExp(pattern, flags)` as a value. The flags are kept in alphabetical order, as BSON stores them. A
/// pattern BSON can not hold (one with a NUL character) is `null`.
#[must_use]
pub fn regex(pattern: &str, flags: &str) -> Bson {
    let mut sorted: Vec<char> = flags.chars().collect();
    sorted.sort_unstable();
    let options: String = sorted.into_iter().collect();
    match (pattern.try_into(), options.as_str().try_into()) {
        (Ok(pattern), Ok(options)) => Bson::RegularExpression(bson::Regex { pattern, options }),
        _ => Bson::Null,
    }
}

/// A JavaScript regular expression as the value the MongoDB driver of Node.js stores for it : `i` and `m` stay,
/// `g` is written as `s`, the other flags are dropped.
#[must_use]
pub fn js_regex(pattern: &str, js_flags: &str) -> Bson {
    let mut options = String::new();
    for (flag, option) in [('i', 'i'), ('m', 'm'), ('g', 's')] {
        if js_flags.contains(flag) {
            options.push(option);
        }
    }
    regex(pattern, &options)
}

/// The steps of a path : `a.b[0].c` is `a`, `b`, `0`, `c`.
pub fn path_steps(path: &str) -> impl Iterator<Item = &str> {
    path.split(['.', '[', ']']).filter(|step| !step.is_empty())
}

/// `String.prototype.trim` : a text without the white space and the ends of lines JavaScript knows, at both of
/// its ends.
#[must_use]
pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// Whether JavaScript takes a character for white space or for the end of a line.
#[must_use]
pub fn is_space(character: char) -> bool {
    matches!(
        character,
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

#[cfg(test)]
mod tests {
    use bson::{bson, doc, oid::ObjectId};

    use super::*;

    #[test]
    fn truthiness() {
        for falsy in
            [bson!(null), Bson::Undefined, bson!(false), bson!(0), bson!(0.0), bson!(""), Bson::Double(f64::NAN)]
        {
            assert!(!is_truthy(&falsy), "{falsy:?}");
        }
        for truthy in [bson!(true), bson!(1), bson!(-0.5), bson!("0"), bson!([]), bson!({}), bson!("false")] {
            assert!(is_truthy(&truthy), "{truthy:?}");
        }
    }

    #[test]
    fn types() {
        assert_eq!(type_of(&Bson::Undefined), "undefined");
        assert_eq!(type_of(&bson!(null)), "object");
        assert_eq!(type_of(&bson!([1])), "object");
        assert_eq!(type_of(&Bson::Int64(5)), "number");
        assert_eq!(type_of(&bson!("x")), "string");
        assert_eq!(type_of(&bson!(true)), "boolean");
    }

    #[test]
    fn texts() {
        assert_eq!(to_text(&bson!(5)), "5");
        assert_eq!(to_text(&bson!(1.5)), "1.5");
        assert_eq!(to_text(&Bson::Double(1e21)), "1e+21");
        assert_eq!(to_text(&bson!(null)), "null");
        assert_eq!(to_text(&Bson::Undefined), "undefined");
        assert_eq!(to_text(&bson!([1, null, "a", [2, 3]])), "1,,a,2,3");
        assert_eq!(to_text(&bson!({ "a": 1 })), "[object Object]");
        let id = ObjectId::parse_str("608ea15e890e0c4d20101a4d").expect("an id");
        assert_eq!(to_text(&Bson::ObjectId(id)), "608ea15e890e0c4d20101a4d");
        // Every value a byte of an id can have.
        for byte in 0..=u8::MAX {
            let id = ObjectId::from_bytes([byte; 12]);
            assert_eq!(id_text(&id), id.to_hex());
        }
    }

    #[test]
    fn numbers() {
        assert_eq!(to_number(&bson!(" 12 ")), 12.0);
        assert_eq!(to_number(&bson!("")), 0.0);
        assert!(to_number(&bson!("12px")).is_nan());
        assert_eq!(to_number(&bson!(true)), 1.0);
        assert_eq!(to_number(&bson!(null)), 0.0);
        assert!(to_number(&Bson::Undefined).is_nan());
        assert_eq!(to_number(&bson!(["7"])), 7.0);
        assert_eq!(to_number(&bson!([])), 0.0);
        assert_eq!(to_number(&bson!([null])), 0.0);
        assert!(to_number(&bson!([1, 2])).is_nan());
        assert!(to_number(&bson!({})).is_nan());
    }

    #[test]
    fn equality() {
        assert!(strict_equals(&bson!(5), &Bson::Double(5.0)));
        assert!(strict_equals(&bson!("a"), &bson!("a")));
        assert!(!strict_equals(&bson!("5"), &bson!(5)));
        assert!(!strict_equals(&bson!(null), &Bson::Undefined));
        assert!(!strict_equals(&bson!([]), &bson!([])));
        assert!(!strict_equals(&Bson::Double(f64::NAN), &Bson::Double(f64::NAN)));
    }

    #[test]
    fn regular_expressions() {
        let Bson::RegularExpression(expression) = regex("^a", "mi") else { panic!("a regular expression") };
        assert_eq!(expression.pattern.as_str(), "^a");
        assert_eq!(expression.options.as_str(), "im");
        assert_eq!(to_text(&regex("^a", "i")), "/^a/i");
        assert_eq!(regex("a\0b", ""), Bson::Null);
        assert_eq!(to_text(&js_regex("abc", "gi")), "/abc/is");
        assert_eq!(to_text(&js_regex("abc", "uy")), "/abc/");
    }

    #[test]
    fn emptiness() {
        for empty in [bson!(null), Bson::Undefined, bson!(""), bson!([]), bson!({}), bson!(5), bson!(true)] {
            assert!(is_empty(&empty), "{empty:?}");
        }
        for filled in [bson!("a"), bson!([null]), bson!({ "a": null })] {
            assert!(!is_empty(&filled), "{filled:?}");
        }
    }

    #[test]
    fn paths() {
        let value = bson!({ "a": { "b": [{ "c": 5 }, 7] }, "x.y": 1 });
        assert_eq!(get_path(&value, "a.b[0].c"), Some(&bson!(5)));
        assert_eq!(get_path(&value, "a.b.1"), Some(&bson!(7)));
        assert_eq!(get_path(&value, "a.b[2]"), None);
        assert_eq!(get_path(&value, "a.z.c"), None);
        assert_eq!(get_path(&value, ""), Some(&value));
        let object = doc! { "a": { "b": 1 } };
        assert_eq!(get_in(&object, "a.b"), Some(&bson!(1)));
        assert_eq!(get_in(&object, "a"), Some(&bson!({ "b": 1 })));
        assert_eq!(get_in(&object, "b"), None);
    }
}
