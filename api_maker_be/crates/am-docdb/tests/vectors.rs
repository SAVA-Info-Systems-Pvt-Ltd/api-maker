//! Holds the crate to what a real MongoDB 8.0 answered (`tests/data/vectors.bson`, written by `tests/record.rs`) :
//! filters, projections, sorts, updates, upserts, expressions, pipelines, the keys of indexes and the order of values.
//! Every answer must be the same, byte for byte (the types of the values and the order of the fields), and every
//! refusal must have MongoDB's code.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::print_stdout,
    clippy::too_many_lines,
    clippy::panic,
    missing_docs
)]

use std::collections::BTreeMap;

use am_docdb::expr::Variables;
use am_docdb::keys::IndexSpec;
use am_docdb::pipeline::{Pipeline, Source};
use am_docdb::projection::{Kind, Projection};
use am_docdb::update::{Context, Modifications, Update, Upsert};
use am_docdb::{Error, Filter, Sort};
use bson::{Bson, Document, doc};

fn vectors() -> Vec<Document> {
    let bytes: &[u8] = include_bytes!("data/vectors.bson");
    let mut reader = bytes;
    let mut out = Vec::new();
    while !reader.is_empty() {
        out.push(Document::from_reader(&mut reader).expect("a vector"));
    }
    out
}

/// The same value, byte for byte (`1` and `1.0` are not ; NaN is NaN).
fn same(left: &Bson, right: &Bson) -> bool {
    let wrap = |value: &Bson| doc! { "v": value.clone() }.to_vec().expect("bytes");
    wrap(left) == wrap(right)
}

/// What a refusal of the crate says, as a code.
fn code_of(error: &Error) -> String {
    match error {
        Error::Refused { code, .. } => code.to_string(),
        Error::Unsupported { what, name } => format!("unsupported {what} {name}"),
    }
}

/// A value with the fields of its documents in the order of their names, at every level.
fn sorted_fields(value: &Bson) -> Bson {
    match value {
        Bson::Document(document) => {
            let mut fields: Vec<(&String, &Bson)> = document.iter().collect();
            fields.sort_by(|left, right| left.0.cmp(right.0));
            Bson::Document(fields.into_iter().map(|(name, value)| (name.clone(), sorted_fields(value))).collect())
        }
        Bson::Array(items) => Bson::Array(items.iter().map(sorted_fields).collect()),
        other => other.clone(),
    }
}

/// The indexes the plans are checked with.
static INDEXES: std::sync::LazyLock<Vec<Document>> = std::sync::LazyLock::new(|| {
    vec![
        doc! { "key": { "_id": 1 }, "name": "_id_", "unique": true },
        doc! { "key": { "a": 1 } },
        doc! { "key": { "b": -1 } },
        doc! { "key": { "c.d": 1 } },
        doc! { "key": { "l.x": 1 } },
        doc! { "key": { "s": 1, "n": -1 } },
        doc! { "key": { "n": 1 } },
        doc! { "key": { "b": 1, "s": 1 } },
        doc! { "key": { "s": 1 }, "sparse": true },
        doc! { "key": { "n": 1 }, "partialFilterExpression": { "n": { "$exists": true } } },
    ]
});

/// Whether a path of an index goes through a list of a document (the index is then multikey).
fn path_goes_through_list(document: &Document, path: &str) -> bool {
    let mut current = Some(Bson::Document(document.clone()));
    for part in path.split('.') {
        current = match current {
            Some(Bson::Document(inner)) => inner.get(part).cloned(),
            Some(Bson::Array(_)) => return true,
            _ => return false,
        };
    }
    matches!(current, Some(Bson::Array(_)))
}

/// The ids of the documents a plan of one index finds : the documents with a key in its ranges, which the filter
/// matches. `None` when the index is not used.
fn planned_ids(filter: &Document, spec: &IndexSpec, multikey: bool, corpus: &[Document]) -> Option<Vec<Bson>> {
    let parsed = Filter::parse(filter).ok()?;
    let plan = am_docdb::plan::plan(&parsed, &[am_docdb::plan::Candidate { spec, multikey }], None)?;
    let mut ids = Vec::new();
    for document in corpus {
        let keys = spec.keys_of(document).ok()?;
        let read = keys.iter().any(|key| plan.ranges.iter().any(|range| range.low <= *key && *key < range.high));
        if read && parsed.matches(document).ok()? {
            ids.push(document.get("_id").cloned().unwrap_or(Bson::Null));
        }
    }
    Some(ids)
}

struct Corpus(Vec<Document>);

impl Source for Corpus {
    fn find(&self, collection: &str, filter: &Document) -> am_docdb::Result<Vec<Document>> {
        assert_eq!(collection, "corpus");
        let filter = Filter::parse(filter)?;
        let mut found = Vec::new();
        for document in &self.0 {
            if filter.matches(document)? {
                found.push(document.clone());
            }
        }
        Ok(found)
    }
}

#[derive(Default)]
struct Tally {
    passed: BTreeMap<String, usize>,
    failed: BTreeMap<String, Vec<String>>,
}

impl Tally {
    fn check(&mut self, kind: &str, ok: bool, detail: impl FnOnce() -> String) {
        if ok {
            *self.passed.entry(kind.to_owned()).or_default() += 1;
        } else {
            self.failed.entry(kind.to_owned()).or_default().push(detail());
        }
    }
}

/// Compares an answer of the crate with the recorded one : the same value, or a refusal with the same code.
fn compare(expected: &Document, key: &str, got: Result<Bson, Error>) -> (bool, String) {
    let wanted_code = expected.get_i32("code").ok();
    match (wanted_code, got) {
        (Some(code), Err(error)) => (
            Some(code) == error.code(),
            format!(
                "code {code} ({}), got {} ({error})",
                expected.get_str("message").unwrap_or_default(),
                code_of(&error)
            ),
        ),
        (Some(code), Ok(value)) => {
            (false, format!("code {code} ({}), got {value}", expected.get_str("message").unwrap_or_default()))
        }
        (None, Err(error)) => (
            false,
            format!(
                "{}, got the error {} ({error})",
                expected.get(key).map(ToString::to_string).unwrap_or_default(),
                code_of(&error)
            ),
        ),
        (None, Ok(value)) => {
            let wanted = expected.get(key).cloned().unwrap_or(Bson::Null);
            let ok = same(&wanted, &value);
            let detail = match (&wanted, &value) {
                (Bson::Array(wanted), Bson::Array(got)) if !ok => {
                    let at = wanted
                        .iter()
                        .zip(got)
                        .position(|(left, right)| !same(left, right))
                        .unwrap_or(wanted.len().min(got.len()));
                    format!(
                        "{} and {} items, first difference at {at} :\n  wanted {}\n  got    {}",
                        wanted.len(),
                        got.len(),
                        wanted.get(at).map(ToString::to_string).unwrap_or_default(),
                        got.get(at).map(ToString::to_string).unwrap_or_default()
                    )
                }
                _ => format!("\n  wanted {wanted}\n  got    {value}"),
            };
            (ok, detail)
        }
    }
}

fn modifications(update: &Bson) -> Modifications {
    match update {
        Bson::Array(stages) => Modifications::Pipeline(stages.iter().filter_map(Bson::as_document).cloned().collect()),
        Bson::Document(document) => Modifications::Document(document.clone()),
        other => panic!("an update : {other}"),
    }
}

fn parse_update(update: &Bson) -> am_docdb::Result<Update> {
    match update {
        Bson::Document(document) if !document.keys().next().is_some_and(|first| first.starts_with('$')) => {
            Update::replacement(document)
        }
        other => Update::parse(&modifications(other)),
    }
}

#[test]
fn every_answer_is_mongodb_s() {
    let vectors = vectors();
    let mut corpus = Vec::new();
    let mut indexes: Vec<(IndexSpec, bool)> = Vec::new();
    let mut tally = Tally::default();
    let context = Context { now: bson::DateTime::from_millis(1_700_000_000_000), positional: None };
    for (at, vector) in vectors.iter().enumerate() {
        let kind = vector.get_str("kind").expect("a kind");
        match kind {
            "corpus" => {
                corpus = vector
                    .get_array("documents")
                    .expect("documents")
                    .iter()
                    .filter_map(Bson::as_document)
                    .cloned()
                    .collect();
                indexes = INDEXES
                    .iter()
                    .map(|key| {
                        let spec = IndexSpec::parse(key).expect("an index");
                        // Multikey : a document gave more than one key, or a key from a list.
                        let multikey = corpus.iter().any(|document| {
                            spec.key_values_of(document).is_ok_and(|keys| {
                                keys.len() > 1 || keys.iter().flatten().any(|value| matches!(value, Bson::Array(_)))
                            })
                        }) || corpus
                            .iter()
                            .any(|document| spec.fields.iter().any(|(path, _)| path_goes_through_list(document, path)));
                        (spec, multikey)
                    })
                    .collect();
            }
            "filter" => {
                let filter = vector.get_document("filter").expect("a filter");
                let got = Filter::parse(filter).and_then(|parsed| {
                    let mut ids = Vec::new();
                    for document in &corpus {
                        if parsed.matches(document)? {
                            ids.push(document.get("_id").cloned().unwrap_or(Bson::Null));
                        }
                    }
                    Ok(Bson::Array(ids))
                });
                let (ok, detail) = compare(vector, "ids", got);
                tally.check(kind, ok, || format!("#{at} {filter} : {detail}"));
                // The plan of every index : the documents its ranges hold, filtered, are the documents of the scan.
                if let Ok(ids) = vector.get_array("ids") {
                    for (spec, multikey) in &indexes {
                        let wrong = planned_ids(filter, spec, *multikey, &corpus).filter(|found| found != ids);
                        tally.check("plan", wrong.is_none(), || {
                            format!(
                                "#{at} {filter} on {:?} (multikey {multikey}) : {:?} instead of {ids:?}",
                                spec.spec, wrong
                            )
                        });
                    }
                }
            }
            "projection" => {
                let projection = vector.get_document("projection").expect("a projection");
                let got = Projection::parse(projection, Kind::Find).and_then(|parsed| {
                    let mut out = Vec::new();
                    for document in corpus.iter().filter(|document| document.get_i32("_id").is_ok_and(|id| id < 60)) {
                        out.push(Bson::Document(parsed.apply(document, &Variables::default())?));
                    }
                    Ok(Bson::Array(out))
                });
                let (ok, detail) = compare(vector, "documents", got);
                tally.check(kind, ok, || format!("#{at} {projection} : {detail}"));
            }
            "sort" => {
                let sort = vector.get_document("sort").expect("a sort");
                let got = Sort::parse(sort).and_then(|parsed| {
                    let mut documents = corpus.clone();
                    parsed.sort(&mut documents)?;
                    Ok(Bson::Array(
                        documents.iter().map(|document| document.get("_id").cloned().unwrap_or(Bson::Null)).collect(),
                    ))
                });
                let (ok, detail) = compare(vector, "ids", got);
                tally.check(kind, ok, || format!("#{at} {sort} : {detail}"));
            }
            "update" => {
                let document = vector.get_document("document").expect("a document");
                let update = vector.get("update").expect("an update");
                let got =
                    parse_update(update).and_then(|parsed| parsed.apply(document, &context, false)).map(Bson::Document);
                let (ok, detail) = compare(vector, "result", got);
                tally.check(kind, ok, || format!("#{at} {document} with {update} : {detail}"));
            }
            "upsert" => {
                let filter = vector.get_document("filter").expect("a filter");
                let update = vector.get("update").expect("an update");
                let recorded_id = vector
                    .get_document("result")
                    .ok()
                    .and_then(|result| result.get("_id").cloned())
                    .unwrap_or(Bson::Null);
                let got = parse_update(update)
                    .and_then(|parsed| Upsert::document(filter, &parsed, &context, || recorded_id.clone()))
                    .map(Bson::Document);
                // MongoDB seeds an upsert with the equalities of its filter in the order of a hash table : the
                // order of the fields is not compared, `_id` first and every value (with its type) are.
                let first_is_id = |value: &Bson| matches!(value, Bson::Document(document) if document.keys().next().is_some_and(|key| key == "_id"));
                let ordered = |value: Bson| sorted_fields(&value);
                let ok_id = match (&got, vector.get("result")) {
                    (Ok(got), Some(wanted)) => first_is_id(got) == first_is_id(wanted),
                    _ => true,
                };
                let mut sorted_vector = vector.clone();
                if let Some(result) = vector.get("result") {
                    sorted_vector.insert("result", ordered(result.clone()));
                }
                let (ok, detail) = compare(&sorted_vector, "result", got.map(ordered));
                let ok = ok && ok_id;
                tally.check(kind, ok, || format!("#{at} {filter} with {update} : {detail}"));
            }
            "expression" => {
                let expression = vector.get("expression").expect("an expression");
                let got =
                    Projection::parse(&doc! { "_id": 1, "r": expression.clone() }, Kind::Project).and_then(|parsed| {
                        let mut out = Vec::new();
                        for document in corpus.iter().filter(|document| document.get_i32("_id").is_ok_and(|id| id < 40))
                        {
                            out.push(Bson::Document(parsed.apply(document, &Variables::default())?));
                        }
                        Ok(Bson::Array(out))
                    });
                let (ok, detail) = compare(vector, "documents", got);
                tally.check(kind, ok, || format!("#{at} {expression} : {detail}"));
            }
            "pipeline" => {
                let stages: Vec<Document> = vector
                    .get_array("pipeline")
                    .expect("stages")
                    .iter()
                    .filter_map(Bson::as_document)
                    .cloned()
                    .collect();
                let source = Corpus(corpus.clone());
                let got = Pipeline::parse(&stages)
                    .and_then(|parsed| parsed.run(corpus.clone(), &source, &Variables::default()))
                    .map(|documents| Bson::Array(documents.into_iter().map(Bson::Document).collect()));
                if std::env::var("AM_DOCDB_DETAIL").ok().and_then(|wanted| wanted.parse::<usize>().ok()) == Some(at) {
                    let ids = |value: Option<&Bson>| -> Vec<String> {
                        match value {
                            Some(Bson::Array(items)) => items
                                .iter()
                                .map(|item| {
                                    item.as_document()
                                        .map(|document| {
                                            format!(
                                                "{} {:?}",
                                                document.get("_id").map(ToString::to_string).unwrap_or_default(),
                                                document.get("count")
                                            )
                                        })
                                        .unwrap_or_default()
                                })
                                .collect(),
                            other => vec![format!("{other:?}")],
                        }
                    };
                    println!("wanted {:#?}", ids(vector.get("documents")));
                    println!("got    {:#?}", ids(got.as_ref().ok()));
                    if let (Some(Bson::Array(wanted)), Ok(Bson::Array(found))) = (vector.get("documents"), got.as_ref())
                    {
                        for (left, right) in wanted.iter().zip(found) {
                            if !same(left, right) {
                                println!("first different document :\n  wanted {left:?}\n  got    {right:?}");
                                break;
                            }
                        }
                    }
                }
                let (ok, detail) = compare(vector, "documents", got);
                tally.check(kind, ok, || format!("#{at} {stages:?} : {detail}"));
            }
            "keys" => {
                let document = vector.get_document("document").expect("a document");
                let other = vector.get_document("other").expect("another document");
                let index = vector.get_document("index").expect("an index");
                let spec = IndexSpec::parse(index);
                let got = spec.as_ref().map_err(Clone::clone).and_then(|spec| {
                    let keys = spec.keys_of(document)?;
                    Ok(Bson::Int64(i64::try_from(keys.len()).expect("a count")))
                });
                let (ok, detail) = compare(vector, "count", got);
                tally.check(kind, ok, || format!("#{at} {document} on {index} : {detail}"));
                // A unique index : the second document is refused when it gives a key the first one gave.
                let wanted = vector.get_i32("conflict").expect("a conflict");
                let got = spec.and_then(|spec| {
                    let first = spec.keys_of(document)?;
                    let second = spec.keys_of(other)?;
                    Ok(if second.iter().any(|key| first.contains(key)) { 11000 } else { 0 })
                });
                let got = match got {
                    Ok(code) => code,
                    Err(error) => error.code().unwrap_or(-1),
                };
                tally.check("unique", wanted == got, || {
                    format!("#{at} {document} then {other} on {index} : wanted {wanted}, got {got}")
                });
            }
            "compare" => {
                let values = vector.get_array("values").expect("values");
                let rows = vector.get_array("rows").expect("rows");
                for (row, left) in rows.iter().zip(values) {
                    let row = row.as_document().expect("a row");
                    for (cell, right) in row.get_array("c").expect("cells").iter().zip(values) {
                        let wanted = cell.as_i32().expect("a comparison");
                        let got = match am_docdb::compare(left, right) {
                            std::cmp::Ordering::Less => -1,
                            std::cmp::Ordering::Equal => 0,
                            std::cmp::Ordering::Greater => 1,
                        };
                        tally.check(kind, wanted == got, || format!("{left} vs {right} : wanted {wanted}, got {got}"));
                    }
                }
            }
            other => panic!("an unknown kind of vector : {other}"),
        }
    }
    let mut report = String::new();
    for (kind, passed) in &tally.passed {
        report.push_str(&format!("{kind} : {passed} passed, {} failed\n", tally.failed.get(kind).map_or(0, Vec::len)));
    }
    for (kind, failures) in &tally.failed {
        if !tally.passed.contains_key(kind) {
            report.push_str(&format!("{kind} : 0 passed, {} failed\n", failures.len()));
        }
    }
    let shown = std::env::var("AM_DOCDB_SHOW").ok().and_then(|count| count.parse().ok()).unwrap_or(5_usize);
    for (kind, failures) in &tally.failed {
        report.push_str(&format!("\n── {kind} ──\n"));
        for failure in failures.iter().take(shown) {
            report.push_str(failure);
            report.push('\n');
        }
    }
    println!("{report}");
    assert!(tally.failed.is_empty(), "{report}");
}
