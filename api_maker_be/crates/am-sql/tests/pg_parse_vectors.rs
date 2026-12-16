//! `am_sql::postgres::parse` of the types node-postgres reads into objects (point, circle, interval, their lists,
//! bytea and its lists) against what the text parsers of `pg-types` make of them
//! (`tests/data/pg_parse_vectors.json`, recorded with `pg-types` 2.2.0).
//!
//! `AM_PG_PARSE_VECTORS=<file>` checks another, larger, file of vectors.

#![expect(clippy::panic, reason = "the vectors are what the test expects")]

use bson::Bson;

#[test]
fn values_are_read_as_pg_types_reads_them() {
    let text = match std::env::var("AM_PG_PARSE_VECTORS") {
        Ok(path) => std::fs::read_to_string(path).expect("the file of vectors"),
        Err(_) => include_str!("data/pg_parse_vectors.json").to_owned(),
    };
    let Bson::Array(vectors) = am_value::json::parse(&text).expect("valid JSON") else { panic!("a list") };
    let mut failures = Vec::new();
    for vector in &vectors {
        let Bson::Array(parts) = vector else { panic!("a vector") };
        let oid = am_value::js::value::as_number(&parts[0]).expect("an oid");
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "an oid")]
        let oid = oid as u32;
        let (Some(text), Some(expected)) = (parts[1].as_str(), parts[2].as_str()) else { panic!("texts") };
        let got = am_sql::postgres::parse(oid, text, |millis| millis).map(|value| am_value::json::to_string(&value));
        if got.as_deref() != Ok(expected) {
            failures.push(format!("{oid} {text:?}\n  expected {expected}\n  got      {got:?}"));
        }
    }
    assert!(failures.is_empty(), "{} of {} differ :\n{}", failures.len(), vectors.len(), failures.join("\n"));
}
