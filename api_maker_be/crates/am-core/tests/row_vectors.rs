//! `to_row::rows` against what the Node.js backend makes of rows before it writes them
//! (`tests/data/row_vectors.json`, recorded from the Node.js edition under `TZ=UTC`).
//!
//! A row comes out as the Node.js backend leaves it, or is refused with the same errors in the same order, or
//! fails with the same message.
//!
//! `AM_ROW_VECTORS=<file>` checks another, larger, file of vectors.

#![expect(clippy::expect_used, clippy::panic, reason = "test helpers state what they expect")]

use am_core::engine::Family;
use am_core::error::Thrown;
use am_core::instance::to_row::{Mode, With, rows};
use am_core::instance::to_schema::Table;
use am_value::js::number::string_to_number;
use am_value::js::value::as_number;
use bson::{Bson, Document, oid::ObjectId};
use futures_util::FutureExt as _;

fn decode(value: &Bson) -> Bson {
    match value {
        Bson::Array(items) => Bson::Array(items.iter().map(decode).collect()),
        Bson::Document(object) => {
            if object.len() == 1 {
                match object.iter().next() {
                    Some((key, millis)) if key == "$$date" => {
                        #[expect(clippy::cast_possible_truncation, reason = "milliseconds of a date")]
                        let millis = as_number(millis).expect("milliseconds") as i64;
                        return Bson::DateTime(bson::DateTime::from_millis(millis));
                    }
                    Some((key, Bson::String(hex))) if key == "$$oid" => {
                        return Bson::ObjectId(ObjectId::parse_str(hex).expect("an id"));
                    }
                    Some((key, Bson::Array(parts))) if key == "$$regex" => {
                        let part = |index: usize| parts[index].as_str().expect("a text");
                        return am_value::js::value::js_regex(part(0), part(1));
                    }
                    Some((key, _)) if key == "$$undefined" => return Bson::Undefined,
                    Some((key, _)) if key == "$$nan" => return Bson::Double(f64::NAN),
                    Some((key, _)) if key == "$$negativeZero" => return Bson::Double(-0.0),
                    Some((key, Bson::String(text))) if key == "$$n" => return Bson::Double(string_to_number(text)),
                    _ => {}
                }
            }
            Bson::Document(object.iter().map(|(key, value)| (key.clone(), decode(value))).collect())
        }
        other => other.clone(),
    }
}

/// Whether two values are the same for JavaScript : numbers by their value, `NaN` is `NaN`, 0 is not -0.
fn same(left: &Bson, right: &Bson) -> bool {
    match (left, right) {
        (Bson::Array(left), Bson::Array(right)) => {
            left.len() == right.len() && left.iter().zip(right).all(|(left, right)| same(left, right))
        }
        (Bson::Document(left), Bson::Document(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|((left_key, left), (right_key, right))| left_key == right_key && same(left, right))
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

/// The vectors were made with `TZ=UTC` : a date a row holds as a text is read in the time zone of the process, by
/// Node.js as by this crate. In any other zone the test runs again in a process of its own with `TZ=UTC`, and passes
/// when that one passes. Gives whether the test was run elsewhere.
fn ran_in_utc(test: &str) -> bool {
    if std::env::var("TZ").is_ok_and(|zone| zone.trim_start_matches(':') == "UTC") {
        return false;
    }
    let program = std::env::current_exe().expect("the program of the tests is known");
    let done = std::process::Command::new(program)
        .args(["--exact", test, "--test-threads=1"])
        .env("TZ", "UTC")
        .output()
        .expect("the program of the tests runs again");
    let printed = String::from_utf8_lossy(&done.stdout);
    // `--exact` with a name which is no test runs nothing, and passes.
    assert!(
        done.status.success() && printed.contains("test result: ok. 1 passed;"),
        "{test} with TZ=UTC :\n{printed}{}",
        String::from_utf8_lossy(&done.stderr)
    );
    true
}

#[test]
fn rows_become_what_the_node_backend_makes_of_them() {
    if ran_in_utc("rows_become_what_the_node_backend_makes_of_them") {
        return;
    }
    let text = match std::env::var("AM_ROW_VECTORS") {
        Ok(path) => std::fs::read_to_string(path).expect("the file of vectors"),
        Err(_) => include_str!("data/row_vectors.json").to_owned(),
    };
    let Bson::Document(file) = am_value::json::parse(&text).expect("valid JSON") else { panic!("an object") };
    let schema: Document = file.get_document("schema").expect("a schema").clone();
    let table = Table { schema: &schema, family: Family::Documents };
    let vectors = file.get_array("rows").expect("vectors");

    let mut failures = Vec::new();
    let (mut converted, mut refused, mut thrown) = (0, 0, 0);
    for vector in vectors {
        let Bson::Array(vector) = vector else { panic!("a vector") };
        let mode = match vector[0].as_str() {
            Some("SAVE") => Mode::Save,
            Some("UPDATE") => Mode::Update,
            other => panic!("a mode, not {other:?}"),
        };
        let mut data = decode(&vector[1]);
        let expected = decode(&vector[2]);
        // Nothing in these rows waits for anything : no schema of the vectors has a function.
        let outcome = rows(table, mode, &mut data, With::default()).now_or_never().expect("nothing to wait for");
        let label = format!("{mode:?} {}", vector[1]);

        let expected_errors = expected.as_document().and_then(|expected| expected.get("errors"));
        let expected_exception = expected.as_document().and_then(|expected| expected.get_str("exception").ok());
        match (outcome, expected_errors, expected_exception) {
            (Ok(()), None, None) => {
                if same(&data, &expected) {
                    converted += 1;
                } else {
                    failures.push(format!("{label}\n  expected {expected}\n  got      {data}"));
                }
            }
            (Err(Thrown::Errors(errors)), Some(expected), _) => {
                let got = Bson::Array(errors.into_iter().map(Bson::Document).collect());
                if same(&got, expected) {
                    refused += 1;
                } else {
                    failures.push(format!("{label}\n  expected the errors {expected}\n  got the errors      {got}"));
                }
            }
            (Err(Thrown::Exception(exception)), _, Some(expected)) => {
                if exception.message == expected {
                    thrown += 1;
                } else {
                    failures.push(format!(
                        "{label}\n  expected to throw {expected}\n  threw             {}",
                        exception.message
                    ));
                }
            }
            (outcome, _, _) => {
                let got = match outcome {
                    Ok(()) => format!("the row {data}"),
                    Err(thrown) => format!("{thrown:?}"),
                };
                failures.push(format!("{label}\n  expected {}\n  got      {got}", vector[2]));
            }
        }
    }
    eprintln!(
        "{converted} converted, {refused} refused, {thrown} thrown, {} wrong, of {}",
        failures.len(),
        vectors.len()
    );
    assert!(
        failures.is_empty(),
        "{} of {} differ :\n{}",
        failures.len(),
        vectors.len(),
        failures.iter().take(12).cloned().collect::<Vec<_>>().join("\n\n")
    );
}
