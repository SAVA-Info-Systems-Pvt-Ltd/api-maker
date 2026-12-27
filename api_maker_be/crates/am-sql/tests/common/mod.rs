//! What the tests against the vectors of json-sql-builder2 share (`tests/data`, recorded with its version 1.0.24).
//!
//! This crate answers a filter of MongoDB where json-sql-builder2 refuses it, or writes what no database takes
//! ([`beyond`] says for which queries). There the vectors are still compared, and a difference is counted, not
//! a failure : what this crate writes for those queries is held by the tests of `tests/mongo.rs`.

#![expect(clippy::expect_used, clippy::panic, reason = "test helpers state what they expect")]

use am_sql::{Built, Dialect, Error, Options, Result};
use am_value::js::value::as_number;
use bson::{Bson, Document};

/// A value of a vector as the value it stands for : `{"$$date": millis}` is a date, `{"$$undefined": true}` is
/// `undefined`, `{"$$regex": [source, flags]}` is a regular expression.
pub(crate) fn decode(value: &Bson) -> Bson {
    match value {
        Bson::Array(items) => Bson::Array(items.iter().map(decode).collect()),
        Bson::Document(object) => {
            if object.len() == 1 {
                match object.iter().next() {
                    Some((key, millis)) if key == "$$date" => {
                        #[expect(clippy::cast_possible_truncation, reason = "milliseconds of a date")]
                        let millis = as_number(millis).expect("milliseconds") as i64;
                        return Bson::DateTime(bson::DateTime::from_millis(millis));
                    }
                    Some((key, _)) if key == "$$undefined" => return Bson::Undefined,
                    Some((key, Bson::Array(parts))) if key == "$$regex" => {
                        let part = |index: usize| parts.get(index).and_then(Bson::as_str).expect("a text");
                        return am_value::js::value::regex(part(0), part(1));
                    }
                    _ => {}
                }
            }
            Bson::Document(object.iter().map(|(key, value)| (key.clone(), decode(value))).collect())
        }
        other => other.clone(),
    }
}

fn same(left: &Bson, right: &Bson) -> bool {
    match (left, right) {
        (Bson::Array(left), Bson::Array(right)) => {
            left.len() == right.len() && left.iter().zip(right).all(|(left, right)| same(left, right))
        }
        _ => match (as_number(left), as_number(right)) {
            (Some(left), Some(right)) => left == right,
            (None, None) => left == right,
            _ => false,
        },
    }
}

/// The values of a vector as a list.
fn values_of(values: &Bson) -> Vec<Bson> {
    match decode(values) {
        Bson::Array(values) => values,
        Bson::Document(named) => {
            (1..=named.len()).map(|number| named.get(format!("param{number}")).cloned().expect("a value")).collect()
        }
        other => panic!("values, not {other:?}"),
    }
}

/// Whether a query says what this crate answers otherwise than json-sql-builder2 1.0.24, on purpose. Its conditions (`$where`) :
///
/// - an operator of MongoDB the builder of Node.js does not know (`$nor`, `$expr`, `$comment`, `$exists`,
///   `$regex` with `$options`, `$mod`, the operators of bits), or a regular expression in the place of a value ;
/// - `null` which is compared : `= NULL` is true of no row, `IS NULL` is what is meant ;
/// - a list without values, or with `null` among them : `IN ()` is no SQL ;
/// - `$not` before anything but `IN`, `LIKE` and `BETWEEN` alone : `NOT > ?` is no SQL, `NOT (a > ?)` is ;
/// - an object without operators, and a list without conditions among others : the column is left alone, and `()` is no SQL ;
/// - an object or a list where one value stands : it is refused in words ;
/// - a character of a text which `LIKE` reads as more than itself.
///
/// And everywhere in it, when a text stands for no more than itself : `~~column`, and the names `@variable` and `ALL`.
pub(crate) fn beyond(dialect: Dialect, query: &Document, options: Options) -> bool {
    query.get("$where").is_some_and(|conditions| goes_beyond(dialect, conditions))
        || (!options.allow_inline_sql && stands_for_more(&Bson::Document(query.clone())))
}

fn stands_for_more(value: &Bson) -> bool {
    match value {
        Bson::String(text) => text.starts_with("~~") || text.starts_with('@') || text == "ALL",
        Bson::Array(items) => items.iter().any(stands_for_more),
        Bson::Document(object) => {
            object.iter().any(|(key, value)| key.starts_with('@') || key == "ALL" || stands_for_more(value))
        }
        _ => false,
    }
}

fn goes_beyond(dialect: Dialect, value: &Bson) -> bool {
    match value {
        Bson::Array(items) => items.iter().any(|item| goes_beyond(dialect, item)),
        Bson::Document(object) => object.iter().any(|(key, value)| {
            let column = !key.starts_with('$') && key != "__";
            match (key.as_str(), value) {
                (
                    "$nor" | "$expr" | "$comment" | "$exists" | "$regex" | "$options" | "$mod" | "$bitsAllSet"
                    | "$bitsAnySet" | "$bitsAllClear" | "$bitsAnyClear",
                    _,
                )
                | ("$eq" | "$ne", Bson::Null)
                | ("$not", Bson::RegularExpression(_)) => true,
                (_, Bson::Null | Bson::RegularExpression(_)) if column => true,
                // Nothing is asked : a value which is not there, an object without operators, a list without values.
                (_, Bson::Undefined) | ("$in" | "$nin" | "$not" | "$", Bson::Null) => true,
                (_, Bson::Document(nothing)) if nothing.is_empty() => true,
                (_, Bson::Array(nothing)) if nothing.is_empty() => true,
                ("$and" | "$or", Bson::Array(list))
                    if list.iter().any(|item| *item == Bson::Document(Document::new())) =>
                {
                    true
                }
                (_, Bson::Document(operators))
                    if column && (operators.contains_key("$and") || operators.contains_key("$or")) =>
                {
                    true
                }
                ("$in" | "$nin", Bson::Array(list))
                    if list.contains(&Bson::Null) || list.contains(&Bson::Undefined) =>
                {
                    true
                }
                ("$not", Bson::Document(negated)) if !is_one_word_of_sql(negated) => true,
                ("$eq" | "$ne" | "$gt" | "$gte" | "$lt" | "$lte" | "$in" | "$nin", Bson::Document(_))
                | ("$and" | "$or", Bson::Document(_) | Bson::Boolean(_) | Bson::String(_) | Bson::DateTime(_))
                | ("$not", Bson::Array(_)) => true,
                (_, Bson::String(text)) if text.is_empty() && dialect.empty_text_is_null => true,
                ("$in" | "$nin", Bson::Array(list))
                    if dialect.empty_text_is_null && list.contains(&Bson::String(String::new())) =>
                {
                    true
                }
                ("$like", Bson::String(text)) if text.contains(['\\', '[']) => true,
                ("$contains" | "$startsWith" | "$endsWith", Bson::String(text))
                    if text.contains(['%', '_', '\\', '[']) =>
                {
                    true
                }
                _ => goes_beyond(dialect, value),
            }
        }),
        _ => false,
    }
}

/// Whether what `$not` negates is written with `NOT` as a word of the comparison itself : `NOT IN`, `NOT LIKE`,
/// `NOT BETWEEN`.
fn is_one_word_of_sql(negated: &Document) -> bool {
    negated.len() <= 1
        && negated
            .keys()
            .all(|key| matches!(key.as_str(), "$in" | "$like" | "$contains" | "$startsWith" | "$endsWith" | "$between"))
}

/// What became of the vectors of a file.
#[derive(Default)]
pub(crate) struct Tally {
    /// Statements which are the ones of the real builder.
    built: usize,
    /// Queries the real builder gives a statement for, and this crate does not yet.
    not_yet: Vec<String>,
    /// Queries both refuse.
    refused: usize,
    /// Queries the real builder refuses with a message, which this crate refuses without one.
    refused_silently: Vec<(String, String)>,
    /// Where this crate says something else than the real builder on purpose ([`beyond`]).
    beyond: usize,
    /// Where this crate says something else than the real builder.
    failures: Vec<String>,
}

impl Tally {
    /// Compares what this crate made of a query with what the real builder made of it. `beyond` : the query
    /// says what this crate answers otherwise on purpose, so a difference is one more of those.
    pub(crate) fn compare(&mut self, label: &str, expected: &Document, got: Result<Built>, beyond: bool) {
        let before = self.failures.len();
        self.compare_strictly(label, expected, got);
        if beyond && self.failures.len() > before {
            self.failures.truncate(before);
            self.beyond += 1;
        }
    }

    fn compare_strictly(&mut self, label: &str, expected: &Document, got: Result<Built>) {
        match (expected.get_str("error").ok(), got) {
            (None, Ok(got)) => {
                let sql = expected.get_str("sql").expect("sql");
                let values = values_of(expected.get("values").expect("values"));
                if got.sql == sql && same(&Bson::Array(got.values.clone()), &Bson::Array(values.clone())) {
                    self.built += 1;
                } else {
                    self.failures
                        .push(format!("{label}\n  expected {sql} {values:?}\n  got      {} {:?}", got.sql, got.values));
                }
            }
            (None, Err(Error::Unsupported)) => {
                self.not_yet.push(format!("{label}\n  → {}", expected.get_str("sql").unwrap_or_default()));
            }
            (None, Err(Error::Message(text) | Error::TypeError(text))) => {
                self.failures.push(format!("{label}\n  expected a statement\n  got the error {text}"));
            }
            (None, Err(Error::Refused(text))) => {
                self.failures.push(format!("{label}\n  expected a statement\n  refused : {text}"));
            }
            // (Refused in other words than the real builder has.)
            (Some(error), Err(Error::Unsupported | Error::Refused(_))) => {
                self.refused += 1;
                self.refused_silently.push((label.to_owned(), error.to_owned()));
            }
            (Some(error), Err(Error::Message(text) | Error::TypeError(text))) => {
                if text == error {
                    self.refused += 1;
                } else {
                    self.failures.push(format!("{label}\n  expected the error {error}\n  got the error      {text}"));
                }
            }
            (Some(error), Ok(got)) => {
                self.failures
                    .push(format!("{label}\n  expected the error {error}\n  got {} {:?}", got.sql, got.values));
            }
        }
    }

    /// Says what was found, and fails when something differs.
    #[expect(clippy::print_stderr, reason = "the counts are what a run of the vectors is read for")]
    pub(crate) fn check(&self, total: usize) {
        eprintln!(
            "{} built, {} not built yet, {} refused, {} beyond the real builder, {} wrong, of {total}",
            self.built,
            self.not_yet.len(),
            self.refused,
            self.beyond,
            self.failures.len()
        );
        if std::env::var("AM_SQL_REPORT").is_ok() {
            eprintln!("not built yet :\n{}", self.not_yet[..self.not_yet.len().min(40)].join("\n"));
        }
        // `AM_SQL_REPORT_REFUSED=<text>` : the refusals without the message of the real builder, whose message
        // holds the text.
        if let Ok(text) = std::env::var("AM_SQL_REPORT_REFUSED") {
            let found: Vec<_> = self.refused_silently.iter().filter(|(_, error)| error.contains(&text)).collect();
            eprintln!("{} refused without its message :", found.len());
            for (label, error) in found.iter().take(40) {
                eprintln!("{label}\n  → {error}");
            }
        }
        assert!(
            self.failures.is_empty(),
            "{} of {total} differ :\n{}",
            self.failures.len(),
            self.failures[..self.failures.len().min(30)].join("\n\n")
        );
    }
}
