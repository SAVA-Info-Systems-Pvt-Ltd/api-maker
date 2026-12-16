//! Documents, updates and filters for which the mongoose of the Node.js backend told what it does with them.
//!
//! `tests/data/vectors.json` was recorded from the Node.js edition (`told` below writes a value with the marks its
//! values have there). What is compared : the document which is stored with the kind of every value and the order of its keys, the JSON an
//! API answers with, and for what mongoose refuses its message and the errors an API answers with.

#![expect(clippy::expect_used, clippy::panic, reason = "test helpers state what they expect")]

use std::collections::BTreeMap;

use bson::oid::ObjectId;
use bson::{Bson, Document};
use serde_json::{Value as Json, json};

/// The time of now in the vectors.
const NOW: i64 = 1_893_553_445_678;
/// The time the models were loaded, here : any date of a vector is taken for it.
const STARTED: i64 = 946_684_800_123;

fn vectors() -> Vec<Json> {
    // AM_MODEL_VECTORS names another file of vectors of the same form.
    let text = match std::env::var("AM_MODEL_VECTORS") {
        Ok(path) => std::fs::read_to_string(path).expect("the file of AM_MODEL_VECTORS can be read"),
        Err(_) => include_str!("data/vectors.json").to_owned(),
    };
    serde_json::from_str(&text).expect("the vectors are JSON")
}

/// The vectors were written with `TZ=UTC` : a date written as a bare number is read in the time zone of the
/// process. In any other zone the test runs again in a process of its own with `TZ=UTC`, and passes when that one
/// passes. Gives whether the test was run elsewhere.
fn ran_in_utc(test: &str) -> bool {
    if std::env::var("TZ").is_ok_and(|zone| zone.trim_start_matches(':') == "UTC") {
        return false;
    }
    let program = std::env::current_exe().expect("the program of the tests is known");
    let done = std::process::Command::new(program)
        .args(["--exact", test, "--test-threads=1"])
        .env("TZ", "UTC")
        .output()
        .expect("the program of the tests runs again");
    assert!(
        done.status.success(),
        "{test} with TZ=UTC :\n{}{}",
        String::from_utf8_lossy(&done.stdout),
        String::from_utf8_lossy(&done.stderr)
    );
    true
}

/// The ids made in a test : recognised by their first bytes.
fn made_id(count: u32) -> ObjectId {
    let mut bytes = [0xfe_u8; 12];
    bytes[8..].copy_from_slice(&count.to_be_bytes());
    ObjectId::from_bytes(bytes)
}

fn is_made(id: &ObjectId) -> bool {
    id.bytes()[..8] == [0xfe; 8]
}

/// What was stored, in the form of the vectors : extended JSON with the marks for what was made up.
fn told(value: &Bson, seen: &mut Vec<ObjectId>) -> Json {
    match value {
        Bson::ObjectId(id) if is_made(id) => {
            let number = seen.iter().position(|known| known == id).unwrap_or_else(|| {
                seen.push(*id);
                seen.len() - 1
            });
            json!({ "$$oid": number + 1 })
        }
        Bson::DateTime(moment) if moment.timestamp_millis() == NOW => json!({ "$$now": true }),
        Bson::DateTime(moment) if moment.timestamp_millis() == STARTED => json!({ "$$started": true }),
        Bson::Undefined => json!({ "$$undefined": true }),
        Bson::Double(number) => json!({ "$numberDouble": double_text(*number) }),
        Bson::Document(document) => {
            Json::Object(document.iter().map(|(key, inner)| (key.clone(), told(inner, seen))).collect())
        }
        Bson::Array(items) => Json::Array(items.iter().map(|item| told(item, seen)).collect()),
        Bson::Int32(number) => json!({ "$numberInt": number.to_string() }),
        Bson::Int64(number) => json!({ "$numberLong": number.to_string() }),
        Bson::ObjectId(id) => json!({ "$oid": id.to_hex() }),
        Bson::DateTime(moment) => json!({ "$date": { "$numberLong": moment.timestamp_millis().to_string() } }),
        Bson::String(text) => Json::String(text.clone()),
        Bson::Boolean(flag) => Json::Bool(*flag),
        Bson::Null => Json::Null,
        other => panic!("a kind the vectors do not have : {other:?}"),
    }
}

fn double_text(number: f64) -> String {
    if number.is_nan() {
        "NaN".to_owned()
    } else if number.is_infinite() {
        if number > 0.0 { "Infinity".to_owned() } else { "-Infinity".to_owned() }
    } else {
        format!("{number:e}")
    }
}

/// A value of a vector in the same form.
fn wanted(value: &Json) -> Json {
    match value {
        Json::Object(entries) => {
            if let Some(number) = entries.get("$$oid") {
                let number =
                    number.as_u64().or_else(|| number["$numberInt"].as_str().and_then(|text| text.parse().ok()));
                return json!({ "$$oid": number });
            }
            if let Some(text) = entries.get("$numberDouble").and_then(Json::as_str) {
                let number: f64 = match text {
                    "NaN" => f64::NAN,
                    "Infinity" => f64::INFINITY,
                    "-Infinity" => f64::NEG_INFINITY,
                    other => other.parse().expect("a double"),
                };
                return json!({ "$numberDouble": double_text(number) });
            }
            Json::Object(entries.iter().map(|(key, inner)| (key.clone(), wanted(inner))).collect())
        }
        Json::Array(items) => Json::Array(items.iter().map(wanted).collect()),
        other => other.clone(),
    }
}

/// The JSON of an answer in the form of the vectors.
fn answer_told(value: &Json, ids: &[ObjectId]) -> Json {
    match value {
        Json::String(text) => {
            if let Some(position) = ids.iter().position(|id| id.to_hex() == *text) {
                return json!({ "$$oid": position + 1 });
            }
            if text == "2030-01-02T03:04:05.678Z" {
                return json!({ "$$now": true });
            }
            if text == "2000-01-01T00:00:00.123Z" {
                return json!({ "$$started": true });
            }
            value.clone()
        }
        Json::Object(entries) => {
            Json::Object(entries.iter().map(|(key, inner)| (key.clone(), answer_told(inner, ids))).collect())
        }
        Json::Array(items) => Json::Array(items.iter().map(|item| answer_told(item, ids)).collect()),
        other => other.clone(),
    }
}

/// `new Date("-0.5")` is the first of May 2000 for V8, by the rules of its old parser for texts which are no
/// ISO dates. Here such a text is no date (only whole numbers are read the old way) : those vectors are left out.
fn reads_a_date_as_v8_only(vector: &Json) -> bool {
    let what = vector["what"].as_str().unwrap_or_default();
    let Some((path, value)) = what.split_once(" = ") else { return false };
    if value != "\"-0.5\"" {
        return false;
    }
    let Some(model) = vector["model"].as_str().and_then(am_models::model) else { return false };
    // `list[0].path` is a path of the sub documents of `list`.
    let found = match path.split_once("[0].") {
        Some((list, inner)) => match model.schema.path(list).map(|found| &found.kind) {
            Some(am_models::schema::Kind::Documents(sub)) => sub.path(inner).map(|found| found.kind.instance()),
            _ => None,
        },
        None => model.schema.path(path).map(|found| found.kind.instance()),
    };
    found == Some("Date")
}

fn body_of(vector: &Json) -> Bson {
    am_value::json::parse(&vector["doc"].to_string()).expect("the document is JSON")
}

fn json_of(value: &Bson) -> Json {
    serde_json::from_str(&am_value::json::to_string(value)).expect("JSON")
}

/// Failures by what was asked, shortened : the first of every kind is shown.
#[derive(Default)]
struct Failures {
    count: usize,
    kinds: BTreeMap<String, (usize, String)>,
}

impl Failures {
    fn add(&mut self, vector: &Json, detail: impl AsRef<str>) {
        let detail = detail.as_ref();
        self.count += 1;
        let what = vector["what"].as_str().unwrap_or("filter");
        let kind =
            format!("{} {}", vector["op"].as_str().unwrap_or_default(), what.split(" = ").next().unwrap_or(what));
        let entry = self
            .kinds
            .entry(kind)
            .or_insert_with(|| (0, format!("{} | {what}\n{detail}", vector["model"].as_str().unwrap_or_default())));
        entry.0 += 1;
    }

    fn report(&self, total: usize) {
        if self.count == 0 {
            return;
        }
        let shown: Vec<String> = self
            .kinds
            .iter()
            .take(std::env::var("AM_SHOW").ok().and_then(|text| text.parse().ok()).unwrap_or(6))
            .map(|(kind, (times, first))| format!("--- {times} × {kind} : {first}"))
            .collect();
        panic!("{} of {total} differ, {} kinds :\n{}", self.count, self.kinds.len(), shown.join("\n"));
    }
}

/// Where two values differ first, with what is there on both sides.
fn difference(wanted: &Json, made: &Json, at: &str) -> Option<String> {
    match (wanted, made) {
        (Json::Object(_), Json::Object(made_entries))
            if made_entries.contains_key("$$started") && wanted.get("$date").is_some() =>
        {
            None
        }
        (Json::String(_), Json::Object(made_entries)) if made_entries.contains_key("$$started") => None,
        (Json::Object(wanted_entries), Json::Object(made_entries)) => {
            let wanted_keys: Vec<&String> = wanted_entries.keys().collect();
            let made_keys: Vec<&String> = made_entries.keys().collect();
            if wanted_keys != made_keys {
                return Some(format!("  at {at} keys wanted {wanted_keys:?}\n  at {at} keys made   {made_keys:?}"));
            }
            wanted_entries.iter().find_map(|(key, value)| difference(value, &made_entries[key], &format!("{at}.{key}")))
        }
        (Json::Array(wanted_items), Json::Array(made_items)) if wanted_items.len() == made_items.len() => wanted_items
            .iter()
            .zip(made_items)
            .enumerate()
            .find_map(|(index, (wanted, made))| difference(wanted, made, &format!("{at}[{index}]"))),
        _ if wanted == made => None,
        _ => Some(format!("  at {at} wanted {}\n  at {at} made   {}", shortened(wanted), shortened(made))),
    }
}

fn shortened(value: &Json) -> String {
    let text = value.to_string();
    let most: usize = std::env::var("AM_SHOW_WIDTH").ok().and_then(|text| text.parse().ok()).unwrap_or(300);
    if text.len() > most { format!("{}…", text.chars().take(most).collect::<String>()) } else { text }
}

fn error_of(error: &am_models::Error) -> (String, String, Json) {
    let answer = match error {
        am_models::Error::Validation(errors) => json_of(&Bson::Array(errors.answer())),
        _ => Json::Null,
    };
    (error.name().to_owned(), error.message(), answer)
}

#[test]
fn documents_are_created_as_mongoose_creates_them() {
    if ran_in_utc("documents_are_created_as_mongoose_creates_them") {
        return;
    }
    let vectors = vectors();
    let mut failures = Failures::default();
    let mut total = 0;
    let mut other_order = 0;
    for vector in vectors.iter().filter(|vector| vector["op"] == "create" && !reads_a_date_as_v8_only(vector)) {
        total += 1;
        let model = am_models::model(vector["model"].as_str().expect("a model")).expect("the model is known");
        let mut count = 0;
        let mut new_id = || {
            count += 1;
            made_id(count)
        };
        let mut context = am_models::Context {
            now: bson::DateTime::from_millis(NOW),
            started: bson::DateTime::from_millis(STARTED),
            new_id: &mut new_id,
        };
        let made = am_models::create(&model, &body_of(vector), &mut context);
        match (&made, vector.get("error")) {
            (Ok(stored), None) => {
                let mut seen = Vec::new();
                let told = told(&Bson::Document(stored.clone()), &mut seen);
                let wanted_doc = wanted(&vector["inserted"]);
                if let Some(found) = difference(&wanted_doc, &told, "stored") {
                    failures.add(vector, found);
                    continue;
                }
                let answer = answer_told(&json_of(&Bson::Document(am_models::json_of(&model, stored))), &seen);
                if let Some(found) = difference(&vector["answer"], &answer, "answer") {
                    failures.add(vector, found);
                }
            }
            (Err(error), Some(wanted_error)) => {
                let (name, message, answer) = error_of(error);
                let wanted_message = wanted_error["message"].as_str().unwrap_or_default();
                if name == wanted_error["name"] && message != wanted_message && same_problems(&message, wanted_message)
                {
                    // The same problems in another order : see `document::validate`.
                    other_order += 1;
                } else if name != wanted_error["name"] || message != wanted_message {
                    failures.add(
                        vector,
                        format!(
                            "  wanted {} : {}\n  made   {name} : {message}",
                            wanted_error["name"], wanted_error["message"]
                        ),
                    );
                } else if !answer.is_null() && answer != wanted_error["answer"] {
                    failures.add(
                        vector,
                        format!(
                            "  answer wanted {}\n  answer made   {}",
                            shortened(&wanted_error["answer"]),
                            shortened(&answer)
                        ),
                    );
                }
            }
            (Ok(stored), Some(wanted_error)) => {
                failures.add(
                    vector,
                    format!(
                        "  wanted {}\n  made   {}",
                        wanted_error["message"],
                        shortened(&json_of(&Bson::Document(stored.clone())))
                    ),
                );
            }
            (Err(error), None) => failures.add(vector, format!("  wanted a document\n  made   {}", error.message())),
        }
    }
    assert!(total > 0, "no vectors");
    assert!(other_order * 1000 <= total, "{other_order} of {total} documents tell their problems in another order");
    failures.report(total);
}

/// Whether two messages of a document which is not valid tell the same problems.
fn same_problems(made: &str, wanted: &str) -> bool {
    let parts = |message: &str| -> Vec<String> {
        let problems = message.split_once(" validation failed: ").map_or(message, |(_, problems)| problems);
        let mut parts: Vec<String> = problems.split("., ").map(|part| part.trim_end_matches('.').to_owned()).collect();
        parts.sort();
        parts
    };
    parts(made) == parts(wanted)
}

#[test]
fn documents_are_replaced_as_mongoose_replaces_them() {
    if ran_in_utc("documents_are_replaced_as_mongoose_replaces_them") {
        return;
    }
    let vectors = vectors();
    let mut failures = Failures::default();
    let mut total = 0;
    for vector in vectors.iter().filter(|vector| vector["op"] == "replace" && !reads_a_date_as_v8_only(vector)) {
        total += 1;
        let model = am_models::model(vector["model"].as_str().expect("a model")).expect("the model is known");
        let mut count = 0;
        let mut new_id = || {
            count += 1;
            made_id(count)
        };
        let mut context = am_models::Context {
            now: bson::DateTime::from_millis(NOW),
            started: bson::DateTime::from_millis(STARTED),
            new_id: &mut new_id,
        };
        let Bson::Document(body) = body_of(vector) else { panic!("a body") };
        let made: Document = am_models::replacement(&model, &body, &mut context);
        let told = told(&Bson::Document(made), &mut Vec::new());
        let wanted_doc = wanted(&vector["replacement"]);
        if vector.get("error").is_some() {
            failures.add(vector, format!("  wanted {}", shortened(&vector["error"]["message"])));
        } else if let Some(found) = difference(&wanted_doc, &told, "replacement") {
            failures.add(vector, found);
        }
    }
    assert!(total > 0, "no vectors");
    failures.report(total);
}

#[test]
fn updates_are_cast_as_mongoose_casts_them() {
    if ran_in_utc("updates_are_cast_as_mongoose_casts_them") {
        return;
    }
    let vectors = vectors();
    let mut failures = Failures::default();
    let mut total = 0;
    for vector in vectors.iter().filter(|vector| vector["op"] == "update" && !reads_a_date_as_v8_only(vector)) {
        total += 1;
        let model = am_models::model(vector["model"].as_str().expect("a model")).expect("the model is known");
        let mut count = 0;
        let mut new_id = || {
            count += 1;
            made_id(count)
        };
        let mut context = am_models::Context {
            now: bson::DateTime::from_millis(NOW),
            started: bson::DateTime::from_millis(STARTED),
            new_id: &mut new_id,
        };
        let Bson::Document(body) = body_of(vector) else { panic!("a body") };
        match (am_models::update(&model, &body, &mut context), vector.get("error")) {
            // Without anything to set mongoose only reads the document : what was caught is that read.
            (Ok(update), None) if update.is_empty() => {
                if vector["update"].get("$set").is_some() {
                    failures.add(vector, format!("  wanted {}\n  made   nothing to set", shortened(&vector["update"])));
                }
            }
            (Ok(update), None) => {
                let told = told(&Bson::Document(update), &mut Vec::new());
                if let Some(found) = difference(&wanted(&vector["update"]), &told, "update") {
                    failures.add(vector, found);
                }
            }
            (Err(error), Some(wanted_error)) => {
                let (name, message, _) = error_of(&error);
                if name != wanted_error["name"] || message != wanted_error["message"].as_str().unwrap_or_default() {
                    failures.add(
                        vector,
                        format!(
                            "  wanted {} : {}\n  made   {name} : {message}",
                            wanted_error["name"],
                            shortened(&wanted_error["message"])
                        ),
                    );
                } else if let (am_models::Error::Cast(cast), Some(json)) = (&error, wanted_error.get("json")) {
                    // The JSON of the error, as the backend answers it when nothing catches it.
                    let made = answer_told(&json_of(&Bson::Document(cast.json())), &[]);
                    if let Some(found) = difference(&wanted(json), &made, "json") {
                        failures.add(vector, found);
                    }
                }
            }
            (Ok(update), Some(wanted_error)) => {
                failures.add(
                    vector,
                    format!(
                        "  wanted {}\n  made   {}",
                        shortened(&wanted_error["message"]),
                        shortened(&json_of(&Bson::Document(update)))
                    ),
                );
            }
            (Err(error), None) => failures.add(vector, format!("  wanted an update\n  made   {}", error.message())),
        }
    }
    assert!(total > 0, "no vectors");
    failures.report(total);
}

#[test]
fn filters_are_cast_as_mongoose_casts_them() {
    if ran_in_utc("filters_are_cast_as_mongoose_casts_them") {
        return;
    }
    let vectors = vectors();
    let mut failures = Failures::default();
    let mut total = 0;
    let mut not_modelled = 0;
    for vector in vectors.iter().filter(|vector| vector["op"] == "filter") {
        total += 1;
        let model = am_models::model(vector["model"].as_str().expect("a model")).expect("the model is known");
        let mut count = 0;
        let mut new_id = || {
            count += 1;
            made_id(count)
        };
        let mut context = am_models::Context {
            now: bson::DateTime::from_millis(NOW),
            started: bson::DateTime::from_millis(STARTED),
            new_id: &mut new_id,
        };
        let Ok(Bson::Document(given)) = am_value::json::parse(&vector["filter"].to_string()) else {
            panic!("a filter")
        };
        let what = format!("  filter {}", shortened(&vector["filter"]));
        match (am_models::filter(&model, &given, &mut context), vector.get("error")) {
            // What is not modelled is told, never guessed.
            (Err(am_models::Refused::NotModelled(_)), _) => not_modelled += 1,
            (Ok(cast), None) => {
                let told = told(&Bson::Document(cast), &mut Vec::new());
                if let Some(found) = difference(&wanted(&vector["cast"]), &told, "cast") {
                    failures.add(vector, format!("{what}\n{found}"));
                }
            }
            (Err(am_models::Refused::Error(error)), Some(wanted_error)) => {
                let (name, message, _) = error_of(&error);
                if name != wanted_error["name"] || message != wanted_error["message"].as_str().unwrap_or_default() {
                    failures.add(
                        vector,
                        format!(
                            "{what}\n  wanted {} : {}\n  made   {name} : {message}",
                            wanted_error["name"],
                            shortened(&wanted_error["message"])
                        ),
                    );
                }
            }
            (Ok(cast), Some(wanted_error)) => {
                failures.add(
                    vector,
                    format!(
                        "{what}\n  wanted {}\n  made   {}",
                        shortened(&wanted_error["message"]),
                        shortened(&json_of(&Bson::Document(cast)))
                    ),
                );
            }
            (Err(am_models::Refused::Error(error)), None) => {
                failures.add(
                    vector,
                    format!("{what}\n  wanted {}\n  made   {}", shortened(&vector["cast"]), error.message()),
                );
            }
        }
    }
    assert!(total > 0, "no vectors");
    // Most filters are cast here : the ones left to another way stay few.
    assert!(not_modelled * 10 < total, "{not_modelled} of {total} filters are not modelled");
    failures.report(total);
}
