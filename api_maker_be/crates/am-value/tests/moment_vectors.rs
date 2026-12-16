//! `am_value::moment` against what moment 2.29.4 itself reads (`tests/data/moment_vectors.json`, recorded under
//! `TZ=UTC`).
//!
//! `AM_MOMENT_VECTORS=<file>` checks another, larger, file of vectors.

use am_value::moment::{Zone, parse_iso_in};
use bson::Bson;

#[test]
fn dates_are_read_as_moment_reads_them() {
    let text = match std::env::var("AM_MOMENT_VECTORS") {
        Ok(path) => std::fs::read_to_string(path).expect("the file of vectors"),
        Err(_) => include_str!("data/moment_vectors.json").to_owned(),
    };
    let Bson::Document(file) = am_value::json::parse(&text).expect("valid JSON") else { panic!("an object") };
    let part = |index: usize| -> i64 {
        let today = file.get_array("today").expect("today");
        am_value::js::value::as_number(&today[index]).map_or(0, |number| number as i64)
    };
    let today = (part(0), part(1), part(2));
    let zone = Zone { to_utc: |local| local, to_local: |utc| utc, today_local: today, today_utc: today };

    let vectors = file.get_array("vectors").expect("vectors");
    let mut failures = Vec::new();
    for vector in vectors {
        let Bson::Array(pair) = vector else { panic!("a pair") };
        let expected = am_value::js::value::as_number(&pair[1]).map(|number| number as i64);
        let got = parse_iso_in(&pair[0], &zone);
        if got != expected {
            failures.push(format!("{:?} : expected {expected:?}, got {got:?}", pair[0]));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ :\n{}",
        failures.len(),
        vectors.len(),
        failures[..failures.len().min(40)].join("\n")
    );
}
