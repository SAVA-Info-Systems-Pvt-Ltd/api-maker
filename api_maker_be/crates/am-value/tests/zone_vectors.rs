//! `am_value::js::date::to_string_of_zone` against `String(date)` of Node.js under every time zone
//! (`tests/data/zone_vectors.json`, recorded from Node.js 22.17.0 : `[zone, time, String(date)]`, six times per zone).
//!
//! `AM_ZONE_VECTORS=<file>` checks another, larger, file of vectors.

use am_value::js::date::to_string_of_zone;
use am_value::js::value::as_number;
use bson::Bson;

#[test]
fn dates_print_as_javascript_prints_them_in_every_zone() {
    let text = match std::env::var("AM_ZONE_VECTORS") {
        Ok(path) => std::fs::read_to_string(path).expect("the file of vectors"),
        Err(_) => include_str!("data/zone_vectors.json").to_owned(),
    };
    let Bson::Array(vectors) = am_value::json::parse(&text).expect("valid JSON") else { panic!("a list") };
    let mut failures = Vec::new();
    let mut zones = std::collections::BTreeSet::new();
    for vector in &vectors {
        let Bson::Array(vector) = vector else { panic!("a vector") };
        let zone = vector[0].as_str().expect("a zone");
        #[expect(clippy::cast_possible_truncation, reason = "milliseconds of a date")]
        let millis = as_number(&vector[1]).expect("a time") as i64;
        let expected = vector[2].as_str().expect("the printed date");
        let got = to_string_of_zone(millis, zone).unwrap_or_else(|| "(zone not known)".to_owned());
        if got != expected {
            zones.insert(zone.to_owned());
            failures.push(format!("{zone} {millis}\n  expected {expected}\n  got      {got}"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} dates print differently, in {} zones ({}), the first ones :\n{}",
        failures.len(),
        vectors.len(),
        zones.len(),
        zones.iter().take(40).cloned().collect::<Vec<_>>().join(", "),
        failures.iter().take(12).cloned().collect::<Vec<_>>().join("\n")
    );
}
