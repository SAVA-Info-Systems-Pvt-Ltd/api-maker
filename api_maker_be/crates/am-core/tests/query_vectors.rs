//! The `find` of a query of a table with a schema, against what the Node.js backend makes of it
//! (`tests/data/query_vectors.json`, recorded from the Node.js edition under `TZ=UTC`) : nested objects as paths,
//! and values as the types of their columns.
//!
//! A query is written as MongoDB writes a filter, and the Node.js backend breaks some MongoDB takes : it reads
//! whatever follows an operator as a value of its column (`{ $ne: null }` of a number is `{ $ne: 0 }` there,
//! `$type` and `$exists` are refused, `$not` is not converted). This backend takes every operator of MongoDB for
//! what it is, and `$like`, which is none of MongoDB, for the pattern of `LIKE` it is in an SQL database (the
//! Node.js backend reads it as a regular expression there). Where that makes something else of a vector,
//! `tests/data/query_vectors_beyond.json` says so : the place of the vector, the rule, and what is made of it
//! here. Every other vector is made what the Node.js backend makes of it.
//!
//! `AM_QUERY_VECTORS=<file>` checks another, larger, file of vectors (against the Node.js backend alone).

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers state what they expect, like the tests themselves"
)]

use am_core::engine::Family;
use am_core::error::Thrown;
use am_core::instance::{flat, to_schema};
use am_value::js::value::{as_number, js_regex};
use bson::{Bson, Document, oid::ObjectId};

fn vectors() -> Document {
    let text = match std::env::var("AM_QUERY_VECTORS") {
        Ok(path) => std::fs::read_to_string(path).expect("the file of vectors"),
        Err(_) => include_str!("data/query_vectors.json").to_owned(),
    };
    match am_value::json::parse(&text).expect("valid JSON") {
        Bson::Document(file) => file,
        other => panic!("an object, not {other:?}"),
    }
}

/// The values JSON has no words for, as the vectors write them.
fn decode(value: Bson) -> Bson {
    match value {
        Bson::Array(items) => Bson::Array(items.into_iter().map(decode).collect()),
        Bson::Document(object) => {
            if object.len() == 1 {
                match object.iter().next() {
                    Some((key, Bson::String(hex))) if key == "$$oid" => {
                        return Bson::ObjectId(ObjectId::parse_str(hex).expect("an id"));
                    }
                    Some((key, millis)) if key == "$$date" => {
                        let millis = as_number(millis).expect("milliseconds");
                        #[expect(clippy::cast_possible_truncation, reason = "milliseconds of a date")]
                        return Bson::DateTime(bson::DateTime::from_millis(millis as i64));
                    }
                    Some((key, Bson::Array(parts))) if key == "$$regex" => {
                        let part = |index: usize| parts.get(index).and_then(Bson::as_str).unwrap_or_default();
                        return js_regex(part(0), part(1));
                    }
                    Some((key, _)) if key == "$$undefined" => return Bson::Undefined,
                    Some((key, _)) if key == "$$nan" => return Bson::Double(f64::NAN),
                    Some((key, _)) if key == "$$negativeZero" => return Bson::Double(-0.0),
                    _ => {}
                }
            }
            Bson::Document(object.into_iter().map(|(key, value)| (key, decode(value))).collect())
        }
        other => other,
    }
}

/// Whether two values are the same for JavaScript : a number is a number, whatever its width.
fn same(left: &Bson, right: &Bson) -> bool {
    match (left, right) {
        (Bson::Document(left), Bson::Document(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right.iter())
                    .all(|((left_key, left), (right_key, right))| left_key == right_key && same(left, right))
        }
        (Bson::Array(left), Bson::Array(right)) => {
            left.len() == right.len() && left.iter().zip(right).all(|(left, right)| same(left, right))
        }
        _ => match (as_number(left), as_number(right)) {
            (Some(left), Some(right)) => {
                (left.is_nan() && right.is_nan())
                    || (left == right && left.is_sign_negative() == right.is_sign_negative())
            }
            (None, None) => left == right,
            _ => false,
        },
    }
}

/// What this backend makes of the vectors it answers otherwise than the Node.js backend on purpose, by their
/// place in the list of their kind. Empty for another file of vectors than the one of this repository.
fn beyond(kind: &str) -> std::collections::HashMap<usize, Bson> {
    if std::env::var("AM_QUERY_VECTORS").is_ok() {
        return std::collections::HashMap::new();
    }
    let file = match am_value::json::parse(include_str!("data/query_vectors_beyond.json")).expect("valid JSON") {
        Bson::Document(file) => file,
        other => panic!("an object, not {other:?}"),
    };
    let mut answers = std::collections::HashMap::new();
    for entry in file.get_array(kind).expect("a list") {
        let entry = entry.as_document().expect("an entry");
        let at = as_number(entry.get("at").expect("a place")).expect("a number");
        assert!(!entry.get_str("why").expect("a rule").is_empty(), "{kind} {at} says why");
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "the place of a vector")]
        let previous = answers.insert(at as usize, decode(entry.get("here").expect("an answer").clone()));
        assert!(previous.is_none(), "{kind} {at} is listed once");
    }
    answers
}

/// What a vector has to become : what the Node.js backend made of it, unless this backend answers it otherwise
/// on purpose. A vector which is listed for that and is answered as the Node.js backend answers it is listed
/// for nothing.
fn expected_of(beyond: &std::collections::HashMap<usize, Bson>, index: usize, recorded: Bson) -> Bson {
    match beyond.get(&index) {
        Some(here) => {
            assert!(!same(here, &recorded), "vector {index} is listed as answered otherwise, and is not");
            here.clone()
        }
        None => recorded,
    }
}

fn report(kind: &str, failures: &[String], total: usize) {
    assert!(
        failures.is_empty(),
        "{} of {total} {kind} vectors differ :\n{}",
        failures.len(),
        failures[..failures.len().min(25)].join("\n\n")
    );
}

#[test]
fn nested_objects_become_paths_as_in_the_node_backend() {
    let file = vectors();
    let list = file.get_array("flat").expect("flat vectors");
    let beyond = beyond("flat");
    assert!(beyond.keys().all(|at| *at < list.len()), "every vector which is listed is there");
    let mut failures = Vec::new();
    for (index, vector) in list.iter().enumerate() {
        let Bson::Array(pair) = vector else { panic!("a pair") };
        let mut input = decode(pair[0].clone());
        let expected = expected_of(&beyond, index, decode(pair[1].clone()));
        let got = match flat::flatten(&mut input, true) {
            Ok(flat) => Bson::Document(flat),
            Err(Thrown::Errors(errors)) => {
                Bson::Document(bson::doc! { "error": errors.into_iter().map(Bson::Document).collect::<Vec<_>>() })
            }
            Err(other) => panic!("errors for the client, not {other:?}"),
        };
        if !same(&got, &expected) {
            failures.push(format!("input    {}\nexpected {expected}\ngot      {got}", pair[0]));
        }
    }
    report("flat", &failures, list.len());
}

#[test]
fn values_get_the_types_of_their_columns_as_in_the_node_backend() {
    let file = vectors();
    let schema = file.get_document("schema").expect("the schema");
    let table = to_schema::Table { schema, family: Family::Documents };
    let list = file.get_array("convert").expect("convert vectors");
    let beyond = beyond("convert");
    assert!(beyond.keys().all(|at| *at < list.len()), "every vector which is listed is there");
    let mut failures = Vec::new();
    for (index, vector) in list.iter().enumerate() {
        let Bson::Array(pair) = vector else { panic!("a pair") };
        let mut find = decode(pair[0].clone());
        let expected = expected_of(&beyond, index, decode(pair[1].clone()));
        let got = match to_schema::query(table, &mut find) {
            Ok(()) => find,
            Err(Thrown::Errors(errors)) => {
                Bson::Document(bson::doc! { "errors": errors.into_iter().map(Bson::Document).collect::<Vec<_>>() })
            }
            Err(Thrown::Exception(exception)) => Bson::Document(bson::doc! { "exception": exception.message }),
            Err(other) => panic!("not {other:?}"),
        };
        if !same(&got, &expected) {
            failures.push(format!("input    {}\nexpected {expected}\ngot      {got}", pair[0]));
        }
    }
    report("convert", &failures, list.len());
}
