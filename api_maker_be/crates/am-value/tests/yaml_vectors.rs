//! `am_value::yaml::write` against what the Node.js backend writes with the `yaml` package
//! (`tests/data/yaml_vectors.json`, recorded with `yaml` 2.8.3).
//!
//! `AM_YAML_VECTORS=<file>` checks another, larger, file of vectors.

#![expect(clippy::expect_used, clippy::panic, reason = "test helpers state what they expect")]

use am_value::js::number::string_to_number;
use am_value::js::value::as_number;
use am_value::yaml::write;
use bson::{Bson, Document, oid::ObjectId};

fn decode(value: &Bson) -> Bson {
    match value {
        Bson::Array(items) => Bson::Array(items.iter().map(decode).collect()),
        Bson::Document(object) => match object.iter().next() {
            Some((key, millis)) if key == "$$date" => match as_number(millis) {
                #[expect(clippy::cast_possible_truncation, reason = "milliseconds of a date")]
                Some(millis) => Bson::DateTime(bson::DateTime::from_millis(millis as i64)),
                // An invalid date : a time no date has.
                None => Bson::DateTime(bson::DateTime::from_millis(i64::MAX)),
            },
            Some((key, Bson::String(text))) if key == "$$n" => Bson::Double(string_to_number(text)),
            Some((key, Bson::String(hex))) if key == "$$oid" => {
                Bson::ObjectId(ObjectId::parse_str(hex).expect("an id"))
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

#[test]
fn values_are_written_as_the_yaml_package_writes_them() {
    let text = match std::env::var("AM_YAML_VECTORS") {
        Ok(path) => std::fs::read_to_string(path).expect("the file of vectors"),
        Err(_) => include_str!("data/yaml_vectors.json").to_owned(),
    };
    let Bson::Array(vectors) = am_value::json::parse(&text).expect("valid JSON") else { panic!("a list") };
    let mut failures = Vec::new();
    for vector in &vectors {
        let Bson::Array(vector) = vector else { panic!("a vector") };
        let value = decode(&vector[0]);
        let expected = vector[1].as_str().expect("the document");
        let got = write(&value).unwrap_or_else(|_| "(not supported)".to_owned());
        if got != expected {
            failures.push(format!("{}\n  expected {expected:?}\n  got      {got:?}", vector[0]));
        }
    }
    failures.sort_by_key(String::len);
    assert!(
        failures.is_empty(),
        "{} of {} values are written differently, the shortest ones :\n{}",
        failures.len(),
        vectors.len(),
        failures.iter().take(14).cloned().collect::<Vec<_>>().join("\n")
    );
}
