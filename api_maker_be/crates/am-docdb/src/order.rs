//! MongoDB's order of values (`BSONElement::compareElements`, `BSONObj::woCompare`).
//!
//! The types come first, in the order of their canonical classes : MinKey, undefined, null, numbers, strings
//! (and symbols), documents, lists, binaries, ObjectIds, booleans, dates, timestamps, regular expressions,
//! DBPointers, code, code with a scope, MaxKey. Within a class the values decide :
//!
//! - numbers by their value, across their types ([`crate::number`]) ;
//! - strings by their bytes (MongoDB's simple collation) ;
//! - documents field by field : the class of the values, then the names, then the values ; the shorter first ;
//! - lists element by element ;
//! - binaries by their length, then their subtype, then their bytes ;
//! - dates by their milliseconds, timestamps by their time then their increment.

use std::cmp::Ordering;

use bson::{Bson, Document};

use crate::number::{self, Number};

/// The canonical class of the type of a value : values of different classes never compare equal, and the class
/// orders them. A missing field has the class of `undefined`.
#[must_use]
pub fn canonical(value: &Bson) -> u8 {
    match value {
        Bson::MinKey => 1,
        Bson::Undefined => 2,
        Bson::Null => 3,
        Bson::Double(_) | Bson::Int32(_) | Bson::Int64(_) | Bson::Decimal128(_) => 10,
        Bson::String(_) | Bson::Symbol(_) => 15,
        Bson::Document(_) => 20,
        Bson::Array(_) => 25,
        Bson::Binary(_) => 30,
        Bson::ObjectId(_) => 35,
        Bson::Boolean(_) => 40,
        Bson::DateTime(_) => 45,
        Bson::Timestamp(_) => 47,
        Bson::RegularExpression(_) => 50,
        Bson::DbPointer(_) => 55,
        Bson::JavaScriptCode(_) => 60,
        Bson::JavaScriptCodeWithScope(_) => 65,
        Bson::MaxKey => 127,
    }
}

/// The class of a missing field : the class of `undefined`.
pub const MISSING: u8 = 2;

/// MongoDB's order of two values.
#[must_use]
pub fn compare(left: &Bson, right: &Bson) -> Ordering {
    let (left_class, right_class) = (canonical(left), canonical(right));
    if left_class != right_class {
        return left_class.cmp(&right_class);
    }
    match (left, right) {
        (Bson::String(left) | Bson::Symbol(left), Bson::String(right) | Bson::Symbol(right)) => {
            left.as_bytes().cmp(right.as_bytes())
        }
        (Bson::Document(left), Bson::Document(right)) => compare_documents(left, right),
        (Bson::Array(left), Bson::Array(right)) => compare_arrays(left, right),
        (Bson::Binary(left), Bson::Binary(right)) => left
            .bytes
            .len()
            .cmp(&right.bytes.len())
            .then_with(|| u8::from(left.subtype).cmp(&u8::from(right.subtype)))
            .then_with(|| left.bytes.cmp(&right.bytes)),
        (Bson::ObjectId(left), Bson::ObjectId(right)) => left.bytes().cmp(&right.bytes()),
        (Bson::Boolean(left), Bson::Boolean(right)) => left.cmp(right),
        (Bson::DateTime(left), Bson::DateTime(right)) => left.timestamp_millis().cmp(&right.timestamp_millis()),
        (Bson::Timestamp(left), Bson::Timestamp(right)) => {
            (left.time, left.increment).cmp(&(right.time, right.increment))
        }
        (Bson::RegularExpression(left), Bson::RegularExpression(right)) => left
            .pattern
            .as_str()
            .as_bytes()
            .cmp(right.pattern.as_str().as_bytes())
            .then_with(|| left.options.as_str().as_bytes().cmp(right.options.as_str().as_bytes())),
        (Bson::DbPointer(_), Bson::DbPointer(_)) => {
            let (left, right) = (raw_value(left), raw_value(right));
            left.len().cmp(&right.len()).then_with(|| left.cmp(&right))
        }
        (Bson::JavaScriptCode(left), Bson::JavaScriptCode(right)) => left.as_bytes().cmp(right.as_bytes()),
        (Bson::JavaScriptCodeWithScope(left), Bson::JavaScriptCodeWithScope(right)) => {
            left.code.as_bytes().cmp(right.code.as_bytes()).then_with(|| compare_documents(&left.scope, &right.scope))
        }
        _ => match (Number::of(left), Number::of(right)) {
            (Some(left), Some(right)) => number::compare(left, right),
            // MinKey, MaxKey, null, undefined : one value each.
            _ => Ordering::Equal,
        },
    }
}

/// Whether two values are equal in MongoDB's order (`1`, `1.0` and `NumberLong(1)` are).
#[must_use]
pub fn equal(left: &Bson, right: &Bson) -> bool {
    compare(left, right) == Ordering::Equal
}

/// MongoDB's order of two documents : field by field, the class of the values first, then the names, then the
/// values ; a document which ends first is the smaller.
#[must_use]
pub fn compare_documents(left: &Document, right: &Document) -> Ordering {
    let mut left_fields = left.iter();
    let mut right_fields = right.iter();
    loop {
        match (left_fields.next(), right_fields.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some((left_name, left_value)), Some((right_name, right_value))) => {
                let order = canonical(left_value)
                    .cmp(&canonical(right_value))
                    .then_with(|| left_name.as_bytes().cmp(right_name.as_bytes()))
                    .then_with(|| compare(left_value, right_value));
                if order != Ordering::Equal {
                    return order;
                }
            }
        }
    }
}

/// MongoDB's order of two lists : element by element, the shorter first.
#[must_use]
pub fn compare_arrays(left: &[Bson], right: &[Bson]) -> Ordering {
    for (left_item, right_item) in left.iter().zip(right) {
        let order = compare(left_item, right_item);
        if order != Ordering::Equal {
            return order;
        }
    }
    left.len().cmp(&right.len())
}

/// The order of two values which may be missing (`None`) : a missing value is in the class of `undefined`, equal
/// to `undefined`.
#[must_use]
pub fn compare_maybe(left: Option<&Bson>, right: Option<&Bson>) -> Ordering {
    match (left, right) {
        (Some(left), Some(right)) => compare(left, right),
        (None, None) => Ordering::Equal,
        (None, Some(right)) => MISSING.cmp(&canonical(right)),
        (Some(left), None) => canonical(left).cmp(&MISSING),
    }
}

/// The bytes of a value as BSON writes it (without its type and name) : how DBPointers are compared, and how
/// "binary equal" values are told apart (`1` and `1.0` are equal, not binary equal).
#[must_use]
pub fn raw_value(value: &Bson) -> Vec<u8> {
    let mut document = Document::new();
    document.insert("", value.clone());
    let bytes = document.to_vec().unwrap_or_default();
    // length (4), type (1), the empty name and its end (1) ; the end of the document (1).
    if bytes.len() < 7 {
        return Vec::new();
    }
    bytes[6..bytes.len() - 1].to_vec()
}

/// Whether two values have the same type and the same bytes (MongoDB's `binaryEqualValues`) : an update which
/// writes such a value changes nothing.
#[must_use]
pub fn binary_equal(left: &Bson, right: &Bson) -> bool {
    std::mem::discriminant(left) == std::mem::discriminant(right) && raw_value(left) == raw_value(right)
}

/// MongoDB's name of the type of a value, as `$type` reads and the expression `$type` gives it.
#[must_use]
pub fn type_name(value: &Bson) -> &'static str {
    match value {
        Bson::Double(_) => "double",
        Bson::String(_) => "string",
        Bson::Document(_) => "object",
        Bson::Array(_) => "array",
        Bson::Binary(_) => "binData",
        Bson::Undefined => "undefined",
        Bson::ObjectId(_) => "objectId",
        Bson::Boolean(_) => "bool",
        Bson::DateTime(_) => "date",
        Bson::Null => "null",
        Bson::RegularExpression(_) => "regex",
        Bson::DbPointer(_) => "dbPointer",
        Bson::JavaScriptCode(_) => "javascript",
        Bson::Symbol(_) => "symbol",
        Bson::JavaScriptCodeWithScope(_) => "javascriptWithScope",
        Bson::Int32(_) => "int",
        Bson::Timestamp(_) => "timestamp",
        Bson::Int64(_) => "long",
        Bson::Decimal128(_) => "decimal",
        Bson::MinKey => "minKey",
        Bson::MaxKey => "maxKey",
    }
}

/// The number of the BSON type of a value (`1` double, `2` string…, `-1` MinKey, `127` MaxKey).
#[must_use]
pub fn type_number(value: &Bson) -> i32 {
    match value {
        Bson::Double(_) => 1,
        Bson::String(_) => 2,
        Bson::Document(_) => 3,
        Bson::Array(_) => 4,
        Bson::Binary(_) => 5,
        Bson::Undefined => 6,
        Bson::ObjectId(_) => 7,
        Bson::Boolean(_) => 8,
        Bson::DateTime(_) => 9,
        Bson::Null => 10,
        Bson::RegularExpression(_) => 11,
        Bson::DbPointer(_) => 12,
        Bson::JavaScriptCode(_) => 13,
        Bson::Symbol(_) => 14,
        Bson::JavaScriptCodeWithScope(_) => 15,
        Bson::Int32(_) => 16,
        Bson::Timestamp(_) => 17,
        Bson::Int64(_) => 18,
        Bson::Decimal128(_) => 19,
        Bson::MinKey => -1,
        Bson::MaxKey => 127,
    }
}

/// The truth of a value as the expressions take it : `false`, `null`, a missing value, `undefined` and every zero
/// are false, everything else is true (an empty text or list too).
#[must_use]
pub fn truthy(value: Option<&Bson>) -> bool {
    match value {
        None | Some(Bson::Null | Bson::Undefined | Bson::Boolean(false)) => false,
        Some(other) => Number::of(other).is_none_or(|number| !number.is_zero()),
    }
}

/// A value written as MongoDB writes it in its messages (`BSONElement::toString`) : `{ a: 1, b: "x" }`,
/// `[ 1, 2 ]`, `ObjectId('…')`, `new Date(…)`.
#[must_use]
pub fn shell(value: &Bson) -> String {
    match value {
        Bson::Double(number) => {
            if number.is_nan() {
                "nan.0".to_owned()
            } else if number.is_infinite() {
                if *number > 0.0 { "inf.0".to_owned() } else { "-inf.0".to_owned() }
            } else if number.fract() == 0.0 && number.abs() < 1e16 {
                format!("{number:.1}")
            } else {
                format!("{number}")
            }
        }
        Bson::String(text) => format!("\"{text}\""),
        Bson::Document(document) => {
            if document.is_empty() {
                return "{}".to_owned();
            }
            let fields: Vec<String> =
                document.iter().map(|(name, value)| format!("{name}: {}", shell(value))).collect();
            format!("{{ {} }}", fields.join(", "))
        }
        Bson::Array(items) => {
            if items.is_empty() {
                return "[]".to_owned();
            }
            let items: Vec<String> = items.iter().map(shell).collect();
            format!("[ {} ]", items.join(", "))
        }
        Bson::Boolean(flag) => flag.to_string(),
        Bson::Null => "null".to_owned(),
        Bson::Undefined => "undefined".to_owned(),
        Bson::RegularExpression(regex) => format!("/{}/{}", regex.pattern.as_str(), regex.options.as_str()),
        Bson::JavaScriptCode(code) => code.clone(),
        Bson::JavaScriptCodeWithScope(code) => {
            format!("CodeWScope( {}, {})", code.code, shell(&Bson::Document(code.scope.clone())))
        }
        Bson::Int32(number) => number.to_string(),
        Bson::Int64(number) => number.to_string(),
        Bson::Timestamp(stamp) => format!("Timestamp({}, {})", stamp.time, stamp.increment),
        Bson::Binary(binary) => {
            let hex: String = binary.bytes.iter().map(|byte| format!("{byte:02X}")).collect();
            format!("BinData({}, {hex})", u8::from(binary.subtype))
        }
        Bson::ObjectId(id) => format!("ObjectId('{}')", id.to_hex()),
        Bson::DateTime(date) => format!("new Date({})", date.timestamp_millis()),
        Bson::Symbol(text) => text.clone(),
        Bson::Decimal128(number) => format!("NumberDecimal(\"{number}\")"),
        Bson::MaxKey => "MaxKey".to_owned(),
        Bson::MinKey => "MinKey".to_owned(),
        Bson::DbPointer(_) => "DBRef(…)".to_owned(),
    }
}

/// A field written as MongoDB writes it in its messages : `{name: value}`.
#[must_use]
pub fn shell_element(name: &str, value: &Bson) -> String {
    format!("{{{name}: {}}}", shell(value))
}

#[cfg(test)]
#[allow(clippy::needless_pass_by_value, clippy::redundant_clone)]
mod tests {
    use bson::oid::ObjectId;
    use bson::{Binary, Timestamp, bson, doc, spec::BinarySubtype};

    use super::*;

    #[test]
    fn types_come_first_then_values() {
        let ordered = [
            Bson::MinKey,
            Bson::Undefined,
            Bson::Null,
            Bson::Double(f64::NAN),
            Bson::Int32(-5),
            Bson::Double(1.5),
            Bson::Int64(2),
            Bson::String(String::new()),
            Bson::String("a".into()),
            Bson::String("b".into()),
            bson!({}),
            bson!({ "a": 1 }),
            bson!([]),
            bson!([1]),
            Bson::Binary(Binary { subtype: BinarySubtype::Generic, bytes: vec![9] }),
            Bson::Binary(Binary { subtype: BinarySubtype::Generic, bytes: vec![0, 0] }),
            Bson::ObjectId(ObjectId::from_bytes([0; 12])),
            Bson::ObjectId(ObjectId::from_bytes([1; 12])),
            Bson::Boolean(false),
            Bson::Boolean(true),
            Bson::DateTime(bson::DateTime::from_millis(-1)),
            Bson::DateTime(bson::DateTime::from_millis(0)),
            Bson::Timestamp(Timestamp { time: 1, increment: 5 }),
            Bson::Timestamp(Timestamp { time: 2, increment: 0 }),
            Bson::JavaScriptCode("a".into()),
            Bson::MaxKey,
        ];
        for (at, value) in ordered.iter().enumerate() {
            for later in &ordered[at + 1..] {
                assert_eq!(compare(value, later), Ordering::Less, "{value:?} < {later:?}");
                assert_eq!(compare(later, value), Ordering::Greater, "{later:?} > {value:?}");
            }
            assert_eq!(compare(value, value), Ordering::Equal, "{value:?}");
        }
    }

    #[test]
    fn documents_compare_by_the_class_of_their_values_before_their_names() {
        // { a: "x" } is above { b: 1 } : a string is above a number, whatever the names.
        assert_eq!(compare_documents(&doc! { "a": "x" }, &doc! { "b": 1 }), Ordering::Greater);
        assert_eq!(compare_documents(&doc! { "a": 1 }, &doc! { "b": 1 }), Ordering::Less);
        assert_eq!(compare_documents(&doc! { "a": 1 }, &doc! { "a": 1.0 }), Ordering::Equal);
        assert_eq!(compare_documents(&doc! { "a": 1, "b": 2 }, &doc! { "b": 2, "a": 1 }), Ordering::Less);
        assert_eq!(compare_documents(&doc! { "a": 1 }, &doc! { "a": 1, "b": 0 }), Ordering::Less);
    }

    #[test]
    fn strings_compare_by_their_bytes() {
        assert_eq!(compare(&Bson::String("B".into()), &Bson::String("a".into())), Ordering::Less);
        assert_eq!(compare(&Bson::String("a".into()), &Bson::String("a\0".into())), Ordering::Less);
        assert_eq!(compare(&Bson::String("é".into()), &Bson::String("z".into())), Ordering::Greater);
        assert_eq!(compare(&Bson::Symbol("a".into()), &Bson::String("a".into())), Ordering::Equal);
    }

    #[test]
    fn a_missing_value_is_in_the_class_of_undefined() {
        assert_eq!(compare_maybe(None, Some(&Bson::Null)), Ordering::Less);
        assert_eq!(compare_maybe(None, Some(&Bson::Undefined)), Ordering::Equal);
        assert_eq!(compare_maybe(Some(&Bson::MinKey), None), Ordering::Less);
        assert_eq!(compare_maybe(None, None), Ordering::Equal);
    }

    #[test]
    fn binary_equal_values_have_the_same_type_and_bytes() {
        assert!(binary_equal(&Bson::Int32(1), &Bson::Int32(1)));
        assert!(!binary_equal(&Bson::Int32(1), &Bson::Double(1.0)));
        assert!(equal(&Bson::Int32(1), &Bson::Double(1.0)));
        assert!(!binary_equal(&bson!({ "a": 1, "b": 2 }), &bson!({ "b": 2, "a": 1 })));
        assert!(binary_equal(&Bson::Double(-0.0), &Bson::Double(-0.0)));
        assert!(!binary_equal(&Bson::Double(0.0), &Bson::Double(-0.0)));
    }

    #[test]
    fn the_truth_of_values() {
        for falsy in [
            None,
            Some(Bson::Null),
            Some(Bson::Boolean(false)),
            Some(Bson::Int32(0)),
            Some(Bson::Double(-0.0)),
            Some(Bson::Undefined),
        ] {
            assert!(!truthy(falsy.as_ref()), "{falsy:?}");
        }
        for true_value in [Bson::String(String::new()), bson!([]), bson!({}), Bson::Double(f64::NAN), Bson::Int64(-1)] {
            assert!(truthy(Some(&true_value)), "{true_value:?}");
        }
    }

    #[test]
    fn type_names_and_numbers() {
        assert_eq!(type_name(&Bson::Int32(1)), "int");
        assert_eq!(type_name(&bson!([])), "array");
        assert_eq!(type_number(&Bson::Int64(1)), 18);
        assert_eq!(type_number(&Bson::MinKey), -1);
    }
}
