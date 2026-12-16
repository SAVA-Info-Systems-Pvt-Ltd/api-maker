//! BSON documents and the JSON text Node.js gives for them.
//!
//! `tests/data/bson_vectors.json` was recorded with the BSON library of the Node.js MongoDB driver (`mongodb` 7.5.0,
//! `bson` 7.3.1) : each entry is a document serialized by that library, and `JSON.stringify` of the same
//! bytes read back with the driver's default options. The writer of this crate has to give the same text.

#![expect(clippy::expect_used, reason = "test helpers state what they expect, like the tests themselves")]

use am_value::json::{document_to_string, parse};
use bson::Document;

fn vectors() -> Document {
    let text = include_str!("data/bson_vectors.json");
    match parse(text).expect("the vectors file is JSON") {
        bson::Bson::Document(document) => document,
        other => panic!("the vectors file must hold an object, found {other:?}"),
    }
}

#[test]
fn bson_is_written_as_the_json_node_gives() {
    let vectors = vectors();
    assert!(vectors.len() >= 8, "the vectors file lost entries");

    for (name, vector) in &vectors {
        let vector = vector.as_document().expect("a vector is an object");
        let bytes = hex::decode(vector.get_str("bson").expect("bson hex")).expect("valid hex");
        let expected = vector.get_str("json").expect("expected json");

        let document = Document::from_reader(bytes.as_slice()).expect("valid BSON");
        assert_eq!(document_to_string(&document), expected, "vector '{name}'");
    }
}

#[test]
fn the_json_node_gives_reads_back_to_the_same_text() {
    // Reading the expected text and writing it again changes nothing : keys, numbers and escapes are stable.
    for (name, vector) in &vectors() {
        let expected = vector.as_document().and_then(|vector| vector.get_str("json").ok()).expect("expected json");
        let value = parse(expected).expect("the expected text is JSON");
        assert_eq!(am_value::json::to_string(&value), expected, "vector '{name}'");
    }
}
