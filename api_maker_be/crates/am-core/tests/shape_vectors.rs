//! The shape of answers, against what the Node.js backend makes of the same rows
//! (`tests/data/shape_vectors.json`, recorded from the Node.js edition) : nested objects as columns, and the names of
//! columns in another case.
//!
//! `AM_SHAPE_VECTORS=<file>` checks another, larger, file of vectors.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers state what they expect, like the tests themselves"
)]

use am_core::instance::shape::{self, Case};
use am_value::js::object::in_js_order;
use am_value::js::value::as_number;
use bson::{Bson, Document, oid::ObjectId};

fn vectors() -> Document {
    let text = match std::env::var("AM_SHAPE_VECTORS") {
        Ok(path) => std::fs::read_to_string(path).expect("the file of vectors"),
        Err(_) => include_str!("data/shape_vectors.json").to_owned(),
    };
    match am_value::json::parse(&text).expect("valid JSON") {
        Bson::Document(file) => file,
        other => panic!("an object, not {other:?}"),
    }
}

/// Objects are written as lists of pairs in the vectors, which keeps the order of their keys.
fn decode(value: &Bson) -> Bson {
    match value {
        Bson::Array(items) => Bson::Array(items.iter().map(decode).collect()),
        Bson::Document(object) => match object.iter().next() {
            Some((key, Bson::String(hex))) if key == "$$oid" => {
                Bson::ObjectId(ObjectId::parse_str(hex).expect("an id"))
            }
            Some((key, millis)) if key == "$$date" => {
                #[expect(clippy::cast_possible_truncation, reason = "milliseconds of a date")]
                let millis = as_number(millis).expect("milliseconds") as i64;
                Bson::DateTime(bson::DateTime::from_millis(millis))
            }
            Some((key, _)) if key == "$$undefined" => Bson::Undefined,
            Some((key, Bson::Array(pairs))) if key == "$$object" => {
                let mut out = Document::new();
                for pair in pairs {
                    let Bson::Array(pair) = pair else { panic!("a pair") };
                    out.insert(pair[0].as_str().expect("a key"), decode(&pair[1]));
                }
                Bson::Document(out)
            }
            other => panic!("a marked value, not {other:?}"),
        },
        other => other.clone(),
    }
}

/// Whether two values are written the same : JavaScript lists the keys which are numbers first, which the writer
/// of answers does too, whatever the order they were added in.
fn same(left: &Bson, right: &Bson) -> bool {
    match (left, right) {
        (Bson::Document(left), Bson::Document(right)) => {
            let (left, right) = (in_js_order(left.clone()), in_js_order(right.clone()));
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
            (Some(left), Some(right)) => left == right,
            (None, None) => left == right,
            _ => false,
        },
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
fn names_are_written_in_a_case_as_change_case_writes_them() {
    let file = vectors();
    let list = file.get_array("names").expect("names");
    let mut failures = Vec::new();
    for vector in list {
        let Bson::Array(pair) = vector else { panic!("a pair") };
        let name = pair[0].as_str().expect("a name");
        for (case, expected) in pair[1].as_document().expect("the cases") {
            let got = Case::parse(case).expect("a case").of(name);
            if Some(got.as_str()) != expected.as_str() {
                failures.push(format!("{case} of {name:?} : expected {expected}, got {got:?}"));
            }
        }
    }
    report("name", &failures, list.len());
}

#[test]
fn nested_objects_become_columns_as_in_the_node_backend() {
    let file = vectors();
    let list = file.get_array("flat").expect("flat vectors");
    let mut failures = Vec::new();
    for vector in list {
        let Bson::Array(pair) = vector else { panic!("a pair") };
        let (rows, expected) = (decode(&pair[0]), decode(&pair[1]));
        let got = shape::flat(rows.clone(), Some("make_flat"));
        if !same(&got, &expected) {
            failures.push(format!("rows     {rows}\nexpected {expected}\ngot      {got}"));
        }
    }
    report("flat", &failures, list.len());
}

#[test]
fn the_names_of_rows_change_case_as_in_the_node_backend() {
    let file = vectors();
    let list = file.get_array("cases").expect("case vectors");
    let mut failures = Vec::new();
    for vector in list {
        let Bson::Array(triple) = vector else { panic!("a triple") };
        let (rows, expected) = (decode(&triple[0]), decode(&triple[2]));
        let case = triple[1].as_str().expect("a case");
        let mut got = rows.clone();
        shape::change_case(&mut got, Case::parse(case).expect("a case"));
        if !same(&got, &expected) {
            failures.push(format!("{case}\nrows     {rows}\nexpected {expected}\ngot      {got}"));
        }
    }
    report("case", &failures, list.len());
}
