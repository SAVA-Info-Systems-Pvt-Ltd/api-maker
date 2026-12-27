//! `am_sql::delete`, `insert` and `update` against what json-sql-builder2 itself gives
//! (`tests/data/write_vectors.json`, recorded with its version 1.0.24).
//!
//! Where the real builder gives a statement, this crate gives the same text and values, or says that it does
//! not build that form yet. Where the real builder throws, this crate gives no statement, and when it gives a
//! message it is the same message.
//!
//! `AM_SQL_WRITE_VECTORS=<file>` checks another, larger, file of vectors, and `AM_SQL_REPORT=1` prints the forms
//! which are not built yet.

#![expect(clippy::panic, reason = "a test states what it expects")]

mod common;

use am_sql::{Dialect, Options, delete, insert, update};
use bson::{Bson, Document};
use common::{Tally, beyond, decode};

#[test]
fn statements_which_write_are_the_ones_of_json_sql_builder() {
    let text = match std::env::var("AM_SQL_WRITE_VECTORS") {
        Ok(path) => std::fs::read_to_string(path).expect("the file of vectors"),
        Err(_) => include_str!("data/write_vectors.json").to_owned(),
    };
    check(&text);
}

/// Updates written for MongoDB (`$set`, `$unset`, ... among the columns), as the SQL kinds get them
/// (`tests/data/setops_vectors.json`).
#[test]
fn updates_with_operators_are_written_as_json_sql_builder_writes_them() {
    check(include_str!("data/setops_vectors.json"));
}

#[expect(clippy::expect_used, reason = "a test states what it expects")]
fn check(text: &str) {
    let Bson::Array(vectors) = am_value::json::parse(text).expect("valid JSON") else { panic!("a list") };

    let mut tally = Tally::default();
    let mut checked = 0;
    for vector in &vectors {
        let Bson::Array(vector) = vector else { panic!("a vector") };
        // The vectors are of the dialects of the databases API Maker has : one of another database is skipped.
        let Some(dialect) = Dialect::parse(vector[0].as_str().expect("a dialect")) else { continue };
        checked += 1;
        let options = Options { allow_inline_sql: vector[1] != Bson::Boolean(true) };
        let Bson::Document(query) = decode(&vector[2]) else { panic!("a query") };
        let expected: &Document = vector[3].as_document().expect("a result");
        let operator = vector[4].as_str().expect("an operator");
        let got = match operator {
            "$delete" => delete(dialect, &query, options),
            "$insert" => insert(dialect, &query, options),
            "$update" => update(dialect, &query, options),
            other => panic!("an operator which writes, not {other}"),
        };
        tally.compare(
            &format!("{operator} {} {}", dialect.name, vector[2]),
            expected,
            got,
            beyond(dialect, &query, options),
        );
    }
    assert!(checked > 0, "no vector of a known dialect");
    tally.check(checked);
}
