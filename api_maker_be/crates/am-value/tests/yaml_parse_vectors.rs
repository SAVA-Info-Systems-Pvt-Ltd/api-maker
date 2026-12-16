//! `am_value::yaml_parse::parse` against what `YAML.parse` of the `yaml` package (2.8) makes of the same texts
//! (`tests/data/yaml_parse_vectors.json`, recorded with `yaml` 2.8.3).
//!
//! `AM_YAML_PARSE_VECTORS=<file>` checks another, larger, file of vectors.

#![expect(clippy::panic, reason = "the vectors are what the test expects")]

use bson::{Bson, Document};

/// The value with the numbers JSON can not hold as the generator writes them.
fn canonical(value: &Bson) -> Bson {
    match value {
        Bson::Double(number) if number.is_nan() => Bson::Document(bson::doc! { "$nan": 1 }),
        Bson::Double(number) if *number == f64::INFINITY => Bson::Document(bson::doc! { "$inf": 1 }),
        Bson::Double(number) if *number == f64::NEG_INFINITY => Bson::Document(bson::doc! { "$ninf": 1 }),
        Bson::Double(number) if *number == 0.0 && number.is_sign_negative() => {
            Bson::Document(bson::doc! { "$negzero": 1 })
        }
        Bson::Array(items) => Bson::Array(items.iter().map(canonical).collect()),
        Bson::Document(object) => {
            Bson::Document(object.iter().map(|(key, value)| (key.clone(), canonical(value))).collect::<Document>())
        }
        other => other.clone(),
    }
}

#[test]
fn texts_are_read_as_yaml_reads_them() {
    let text = match std::env::var("AM_YAML_PARSE_VECTORS") {
        Ok(path) => std::fs::read_to_string(path).expect("the file of vectors"),
        Err(_) => include_str!("data/yaml_parse_vectors.json").to_owned(),
    };
    let Bson::Array(vectors) = am_value::json::parse(&text).expect("valid JSON") else { panic!("a list") };
    let mut failures = Vec::new();
    for vector in &vectors {
        let Bson::Array(parts) = vector else { panic!("a vector") };
        let Some(yaml) = parts[0].as_str() else { panic!("a text") };
        let expected = parts[1].as_str();
        let got = am_value::yaml_parse::parse(yaml).ok().map(|value| am_value::json::to_string(&canonical(&value)));
        if got.as_deref() != expected {
            failures.push(format!("{yaml:?}\n  expected {expected:?}\n  got      {got:?}"));
        }
    }
    assert!(failures.is_empty(), "{} of {} differ :\n{}", failures.len(), vectors.len(), failures.join("\n"));
}
