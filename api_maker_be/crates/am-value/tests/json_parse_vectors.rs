//! Texts which are not JSON, with what `JSON.parse` of Node.js says about each.
//!
//! `tests/data/json_parse_vectors.json` was recorded from Node.js 22 : texts cut short,
//! with a letter too many or one missing, and texts of other formats, each with the message of the
//! `SyntaxError` Node.js throws. `AM_JSON_PARSE_VECTORS` names a bigger file of the same form.

#![expect(clippy::expect_used, reason = "test helpers state what they expect, like the tests themselves")]

use am_value::json::{message_like_node, parse};
use bson::Bson;

fn check(text: &str) {
    let Bson::Document(file) = parse(text).expect("the vectors file is JSON") else {
        panic!("the vectors file must hold an object")
    };
    let vectors = file.get_array("vectors").expect("the vectors");
    assert!(vectors.len() >= 400, "the vectors file lost entries");
    let mut wrong = Vec::new();
    for vector in vectors {
        let vector = vector.as_document().expect("a vector is an object");
        let text = vector.get_str("text").expect("a text");
        let expected = vector.get_str("message").expect("a message");
        let found = message_like_node(text);
        if found.as_deref() != Some(expected) {
            wrong.push(format!("{text:?}\n   node : {expected}\n   here : {found:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} differ :\n{}",
        wrong.len(),
        vectors.len(),
        wrong[..wrong.len().min(25)].join("\n")
    );
}

#[test]
fn a_text_which_is_not_json_is_refused_in_the_words_of_node() {
    check(include_str!("data/json_parse_vectors.json"));
    if let Ok(path) = std::env::var("AM_JSON_PARSE_VECTORS") {
        check(&std::fs::read_to_string(path).expect("the file of AM_JSON_PARSE_VECTORS"));
    }
}

#[test]
fn a_text_which_is_json_has_no_message() {
    for text in ["{}", "[1, 2]", " \"text\" ", "null", "-0.5e3", "{\"a\":{\"b\":[true,false,null]}}"] {
        assert_eq!(message_like_node(text), None, "{text}");
    }
}
