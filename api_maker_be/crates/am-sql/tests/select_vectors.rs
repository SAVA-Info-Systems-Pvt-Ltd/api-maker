//! `am_sql::select` against what json-sql-builder2 itself gives (`tests/data`, recorded with its version 1.0.24).
//!
//! Where the real builder gives a statement, this crate gives the same text and values, or says that it does
//! not build that form yet. Where the real builder throws, this crate gives no statement, and when it gives a
//! message it is the same message.
//!
//! `AM_SQL_VECTORS=<file>` checks another, larger, file of vectors, and `AM_SQL_REPORT=1` prints the forms which
//! are not built yet.

#![expect(clippy::panic, clippy::expect_used, reason = "a test states what it expects")]

mod common;

use am_sql::{Dialect, Options, select};
use bson::{Bson, Document};
use common::{Tally, beyond, decode};

#[test]
fn statements_are_the_ones_of_json_sql_builder() {
    let text = match std::env::var("AM_SQL_VECTORS") {
        Ok(path) => std::fs::read_to_string(path).expect("the file of vectors"),
        Err(_) => include_str!("data/select_vectors.json").to_owned(),
    };
    check(&text);
}

/// The query string of a request gives a regular expression for `?name=/^a/i` : the builder reads it as an
/// object without operators.
#[test]
fn regular_expressions_are_read_as_json_sql_builder_reads_them() {
    check(include_str!("data/regex_vectors.json"));
}

/// `GROUP BY`, with `ROLLUP`, `CUBE` and `GROUPING SETS` where the dialect has them.
#[test]
fn groupings_are_written_as_json_sql_builder_writes_them() {
    check(include_str!("data/groupby_vectors.json"));
}

/// `$not` says `NOT` before what each of its operators says.
#[test]
fn negations_are_written_as_json_sql_builder_writes_them() {
    check(include_str!("data/not_vectors.json"));
}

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
        let beyond = beyond(dialect, &query, options);
        tally.compare(&format!("{} {}", dialect.name, vector[2]), expected, select(dialect, &query, options), beyond);
    }
    assert!(checked > 0, "no vector of a known dialect");
    tally.check(checked);
}
