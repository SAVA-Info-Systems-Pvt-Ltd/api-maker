//! What a caller gives for a document of API Maker's own collections is stored, cast or refused, never a panic :
//! documents, filters and updates made by chance for every model, with its own paths and with names it does not
//! have, and values of any kind where a value of one kind belongs.

#![expect(clippy::expect_used, reason = "tests state what they expect")]

#[path = "../../am-value/tests/common/chance.rs"]
mod chance;

use am_models::schema::{Kind, Path, Schema};
use am_models::{
    Context, Error, Refused, cast, create, error, filter, inspect, json_of, model, replacement, schema, update,
};
use bson::oid::ObjectId;
use bson::{Bson, Document};
use chance::{Chance, never_panics};

const TEXTS: [&str; 24] = [
    "",
    " ",
    "a",
    "  padded  ",
    "true",
    "false",
    "0",
    "1",
    "-1.5e3",
    "1e400",
    "NaN",
    "5f1a2b3c4d5e6f7a8b9c0d1e",
    "5f1a2b3c4d5e",
    "2026-01-02T03:04:05.678Z",
    "2026-13-45",
    "é😀",
    "\u{0}",
    "null",
    "undefined",
    "[object Object]",
    "{\"a\":1}",
    "__proto__",
    "constructor",
    "0x10",
];

/// The names a filter or an update may have in the place of a path.
const OPERATORS: [&str; 26] = [
    "$or",
    "$and",
    "$nor",
    "$not",
    "$in",
    "$nin",
    "$eq",
    "$ne",
    "$gt",
    "$gte",
    "$lt",
    "$lte",
    "$exists",
    "$regex",
    "$options",
    "$elemMatch",
    "$size",
    "$all",
    "$type",
    "$set",
    "$unset",
    "$push",
    "$inc",
    "$",
    "",
    "id",
];

/// A value of any kind, `depth` deep at most.
fn any(chance: &mut Chance, depth: usize) -> Bson {
    match chance.below(if depth == 0 { 13 } else { 16 }) {
        0 => Bson::Null,
        1 => Bson::Undefined,
        2 => Bson::Boolean(chance.once_in(2)),
        3 => Bson::Int32(*chance.pick(&[0, 1, -1, i32::MAX, i32::MIN])),
        4 => Bson::Int64(*chance.pick(&[0, i64::MAX, i64::MIN, 9_007_199_254_740_993, 1_700_000_000_000])),
        5 => Bson::Double(*chance.pick(&[
            0.0,
            -0.0,
            0.5,
            -2.5,
            1e21,
            1e-7,
            f64::MAX,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ])),
        6 | 7 => Bson::String((*chance.pick(&TEXTS)).to_owned()),
        8 => Bson::DateTime(bson::DateTime::from_millis(*chance.pick(&[
            0,
            1_700_000_000_000,
            8_640_000_000_000_001,
            i64::MIN,
            i64::MAX,
        ]))),
        9 => Bson::ObjectId(ObjectId::from_bytes([chance.below(256) as u8; 12])),
        10 => am_value::js::value::regex(chance.pick(&["^a", "", "(", "é"]), chance.pick(&["", "i", "x"])),
        11 => Bson::Binary(bson::Binary { subtype: bson::spec::BinarySubtype::Generic, bytes: chance.bytes(13) }),
        12 => match chance.below(4) {
            0 => Bson::Timestamp(bson::Timestamp { time: 1, increment: u32::MAX }),
            1 => Bson::MinKey,
            2 => Bson::Decimal128("-0.5".parse().expect("a decimal")),
            _ => Bson::JavaScriptCode("x".to_owned()),
        },
        13 | 14 => Bson::Array((0..chance.below(4)).map(|_| any(chance, depth - 1)).collect()),
        _ => {
            let mut object = Document::new();
            for _ in 0..chance.below(4) {
                let key = if chance.once_in(3) { *chance.pick(&OPERATORS) } else { *chance.pick(&TEXTS) };
                object.insert(key, any(chance, depth - 1));
            }
            Bson::Document(object)
        }
    }
}

/// A value for a path : one of its kind more often than not, as a caller who means well sends it.
fn value_for(chance: &mut Chance, path: &Path, depth: usize) -> Bson {
    if chance.once_in(3) || depth == 0 {
        return any(chance, depth.min(2));
    }
    match &path.kind {
        Kind::String => Bson::String((*chance.pick(&TEXTS)).to_owned()),
        Kind::Number => Bson::Double(*chance.pick(&[0.0, 1.0, -7.25, 1e21])),
        Kind::Boolean => Bson::Boolean(chance.once_in(2)),
        Kind::Date => Bson::DateTime(bson::DateTime::from_millis(1_700_000_000_000)),
        Kind::ObjectId => Bson::ObjectId(ObjectId::from_bytes([3; 12])),
        Kind::Mixed => any(chance, 2),
        Kind::Array(of) => Bson::Array((0..chance.below(3)).map(|_| value_for(chance, of, depth - 1)).collect()),
        Kind::Documents(sub) => {
            Bson::Array((0..chance.below(3)).map(|_| Bson::Document(given_for(chance, sub, depth - 1))).collect())
        }
    }
}

/// What a caller gives for a document of a schema : its paths by their whole names or as objects in objects, an
/// operator where a path belongs, and names it does not have.
fn given_for(chance: &mut Chance, schema: &Schema, depth: usize) -> Document {
    let mut given = Document::new();
    if schema.paths.is_empty() {
        return given;
    }
    for _ in 0..chance.below(7) {
        let path = &schema.paths[chance.below(schema.paths.len())];
        let value = value_for(chance, path, depth);
        match chance.below(8) {
            // Objects in objects, as a document is written.
            0..=3 => {
                let mut value = value;
                for part in path.parts.iter().skip(1).rev() {
                    let mut inner = Document::new();
                    inner.insert(part.clone(), value);
                    value = Bson::Document(inner);
                }
                let first = path.parts.first().cloned().unwrap_or_default();
                match (given.get_mut(&first), value) {
                    (Some(Bson::Document(known)), Bson::Document(more)) => known.extend(more),
                    (_, value) => drop(given.insert(first, value)),
                }
            }
            // The whole name, as an update and a filter have it.
            4 | 5 => drop(given.insert(path.name.clone(), value)),
            // The whole name with an operator, or with a place in a list.
            6 => {
                let mut inner = Document::new();
                inner.insert(*chance.pick(&OPERATORS), value);
                given.insert(path.name.clone(), inner);
            }
            _ => drop(given.insert(format!("{}.{}", path.name, chance.pick(&["0", "$", "x", "", "-1", "$[]"])), value)),
        }
    }
    if chance.once_in(3) {
        given.insert(*chance.pick(&OPERATORS), any(chance, 3));
    }
    if chance.once_in(4) {
        given.insert(*chance.pick(&TEXTS), any(chance, 2));
    }
    given
}

#[test]
fn anything_given_to_a_model_is_stored_cast_or_refused() {
    let mut names: Vec<String> = schema::names();
    names.sort_unstable();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    assert!(names.len() > 20, "the models of API Maker");
    never_panics(
        "the models",
        600,
        20_000,
        |chance| {
            let name = *chance.pick(&names);
            let schema = model(name).expect("a model").schema.clone();
            let given = if chance.once_in(12) { any(chance, 3) } else { Bson::Document(given_for(chance, &schema, 3)) };
            (name, given)
        },
        |(name, given)| {
            let model = model(name).expect("a model");
            let mut made = 0_u8;
            let mut new_id = || {
                made = made.wrapping_add(1);
                ObjectId::from_bytes([made; 12])
            };
            let mut context = Context {
                now: bson::DateTime::from_millis(1_893_553_445_678),
                started: bson::DateTime::from_millis(946_684_800_123),
                new_id: &mut new_id,
            };
            let said = |error: &Error| drop((error.message(), error.name()));
            match create(&model, given, &mut context) {
                Ok(stored) => drop(json_of(&model, &stored)),
                Err(Error::Validation(errors)) => drop((errors.message(), errors.answer(), errors.is_empty())),
                Err(Error::Cast(cast)) => drop((cast.message(), cast.json())),
                Err(other) => said(&other),
            }
            if let Bson::Document(given) = given {
                let stored = replacement(&model, given, &mut context);
                let _ = json_of(&model, &stored);
                let _ = json_of(&model, given);
                match filter(&model, given, &mut context) {
                    Ok(_) | Err(Refused::NotModelled(_)) => {}
                    Err(Refused::Error(error)) => said(&error),
                }
                if let Err(error) = update(&model, given, &mut context) {
                    said(&error);
                }
            }
            // What an error says of a value.
            let _ = (
                inspect::inspect(given),
                error::no_object_message(given),
                error::string_value(given),
                error::value_type(given),
            );
            for path in model.schema.paths.iter().take(6) {
                if let Err(refused) = cast::scalar(path, given, &path.name) {
                    let _ = (refused.message(), refused.json());
                }
            }
        },
    );
}

#[test]
fn any_text_is_quoted_and_any_number_is_a_value() {
    never_panics(
        "what an error says of a value",
        601,
        10_000,
        |chance| {
            (
                chance.text(&TEXTS, 6),
                any(chance, 4),
                *chance.pick(&[
                    0.0,
                    -0.0,
                    0.5,
                    4_294_967_296.0,
                    -2_147_483_649.0,
                    9_007_199_254_740_993.0,
                    1e300,
                    f64::NAN,
                    f64::INFINITY,
                ]),
            )
        },
        |(text, value, number)| {
            let _ = inspect::quoted(text);
            let _ = inspect::inspect(value);
            let _ = cast::js_number(*number);
            let _ = cast::is_nullish(value);
        },
    );
}
