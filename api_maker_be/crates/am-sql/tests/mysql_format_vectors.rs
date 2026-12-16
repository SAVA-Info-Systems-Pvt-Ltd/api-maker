//! `am_sql::mysql::format` against what sql-escaper, the formatter of mysql2, writes
//! (`tests/data/mysql_format_vectors.json`, recorded with sql-escaper 1.5.1 under `TZ=UTC`).
//!
//! `AM_MYSQL_FORMAT_VECTORS=<file>` checks another, larger, file of vectors.

#![expect(clippy::expect_used, clippy::panic, reason = "test helpers state what they expect")]

use am_sql::mysql::format;
use am_value::js::value::as_number;
use bson::{Binary, Bson, Document, spec::BinarySubtype};

fn decode(value: &Bson) -> Bson {
    match value {
        Bson::Array(items) => Bson::Array(items.iter().map(decode).collect()),
        Bson::Document(object) => match object.iter().next() {
            Some((key, millis)) if key == "$$date" => {
                #[expect(clippy::cast_possible_truncation, reason = "milliseconds of a date")]
                let millis = as_number(millis).expect("milliseconds") as i64;
                Bson::DateTime(bson::DateTime::from_millis(millis))
            }
            Some((key, _)) if key == "$$undefined" => Bson::Undefined,
            Some((key, _)) if key == "$$negativeZero" => Bson::Double(-0.0),
            Some((key, Bson::String(hex))) if key == "$$bytes" => {
                let bytes = (0..hex.len() / 2)
                    .map(|at| u8::from_str_radix(&hex[at * 2..at * 2 + 2], 16).expect("hex"))
                    .collect();
                Bson::Binary(Binary { subtype: BinarySubtype::Generic, bytes })
            }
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
fn values_are_written_as_mysql2_writes_them() {
    let text = match std::env::var("AM_MYSQL_FORMAT_VECTORS") {
        Ok(path) => std::fs::read_to_string(path).expect("the file of vectors"),
        Err(_) => include_str!("data/mysql_format_vectors.json").to_owned(),
    };
    let Bson::Array(vectors) = am_value::json::parse(&text).expect("valid JSON") else { panic!("a list") };
    let mut failures = Vec::new();
    for vector in &vectors {
        let Bson::Array(vector) = vector else { panic!("a vector") };
        let sql = vector[0].as_str().expect("sql");
        let Bson::Array(values) = decode(&vector[1]) else { panic!("values") };
        let expected = vector[2].as_str().expect("the formatted text");
        let got = format(sql, &values, |millis| millis);
        if got != expected {
            failures.push(format!("{sql:?} with {}\n  expected {expected:?}\n  got      {got:?}", vector[1]));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ :\n{}",
        failures.len(),
        vectors.len(),
        failures[..failures.len().min(25)].join("\n\n")
    );
}
