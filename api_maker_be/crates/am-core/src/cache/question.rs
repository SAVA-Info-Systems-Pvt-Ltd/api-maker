//! What a request asks, as the text the key of its kept answer is made of ([`super::key`]).
//!
//! The same question comes in more than one form : the clients of some languages send the properties of an object in any
//! order, and the ids of a search as a set. And two questions can look alike : `$subtract: ["$a", "$b"]` is not
//! `$subtract: ["$b", "$a"]`, rows sorted by `a` and `b` are not the ones sorted by `b` and `a`, and an id is not the text of
//! the same letters. So everything is written as it was sent, with its type, but for the places where the order is known to say
//! nothing : there it is always the same one.
//!
//! The text is only hashed, nobody reads it back. Every part of it says how long it is, or ends with its own mark : no two
//! questions have the same text.

use std::fmt::Write as _;

use am_value::js::value::to_text;
use bson::{Bson, Document};

/// Where a value stands, which says what the order of the properties of an object means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    /// Parameters by their names, or what nothing is known about : their order says nothing.
    Named,
    /// The conditions of a search : all of them hold, in any order. What a column is compared with is a value.
    Conditions,
    /// The stages of an aggregation : they run one after the other.
    Stages,
    /// What an aggregation works out for each document. An object is a document it makes : documents are compared property
    /// by property, in their order.
    Expression,
    /// A value as it is.
    Value,
}

/// What the rows are sorted by : the first column goes before the second.
const SORTS: [&str; 6] = ["sort", "$sort", "sortBy", "orderBy", "order", "$orderby"];
/// The conditions of a search.
const SEARCHES: [&str; 4] = ["find", "query", "filter", "having"];
/// Lists which are sets : a value is one of them, or it is not.
const SETS: [&str; 3] = ["$in", "$nin", "$all"];
/// The stages of an aggregation which take parameters by their names, or name the columns they make. (What any other stage is
/// given can be a document : `$replaceWith: { a: "$a", b: "$b" }`.)
#[rustfmt::skip]
const WITH_PARAMETERS: [&str; 18] = [
    "$addFields", "$bucket", "$bucketAuto", "$densify", "$fill", "$geoNear", "$graphLookup", "$group", "$lookup", "$merge", "$out",
    "$project", "$replaceRoot", "$sample", "$set", "$setWindowFields", "$unionWith", "$unwind",
];
/// The operators of an aggregation which take arguments by their names. (What any other operator is given can be a document :
/// `$max: { day: "$day", total: "$total" }` is the one of the last day.)
#[rustfmt::skip]
const WITH_ARGUMENTS: [&str; 37] = [
    "$bottom", "$bottomN", "$cond", "$convert", "$dateAdd", "$dateDiff", "$dateFromParts", "$dateFromString", "$dateSubtract",
    "$dateToParts", "$dateToString", "$dateTrunc", "$filter", "$firstN", "$getField", "$lastN", "$let", "$ltrim", "$map",
    "$maxN", "$median", "$minN", "$percentile", "$reduce", "$regexFind", "$regexFindAll", "$regexMatch", "$replaceAll",
    "$replaceOne", "$rtrim", "$setField", "$sortArray", "$switch", "$top", "$topN", "$trim", "$zip",
];

/// Writes a text with how long it is.
pub(super) fn text(out: &mut String, text: &str) {
    let _ = write!(out, "{}:", text.len());
    out.push_str(text);
}

/// Writes a value.
pub(super) fn write(out: &mut String, value: &Bson, place: Place) {
    match value {
        Bson::Document(object) => write_object(out, object, place),
        Bson::Array(items) => {
            out.push('[');
            for item in items {
                write(out, item, place);
            }
            out.push(']');
        }
        other => write_plain(out, other),
    }
}

/// Writes parameters by their names.
pub(super) fn write_named(out: &mut String, object: &Document) {
    write_object(out, object, Place::Named);
}

/// Writes what is no object and no list. Every number of the same value is the same one : JavaScript has one kind of them.
fn write_plain(out: &mut String, value: &Bson) {
    match value {
        Bson::String(value) => {
            out.push('s');
            text(out, value);
        }
        Bson::Int32(number) => {
            let _ = write!(out, "n{number};");
        }
        Bson::Int64(_) | Bson::Double(_) => {
            out.push('n');
            out.push_str(&to_text(value));
            out.push(';');
        }
        Bson::Boolean(value) => out.push(if *value { 't' } else { 'f' }),
        Bson::Null => out.push('z'),
        Bson::Undefined => out.push('u'),
        Bson::ObjectId(id) => {
            out.push('o');
            out.push_str(&id.to_hex());
        }
        Bson::DateTime(at) => {
            let _ = write!(out, "d{};", at.timestamp_millis());
        }
        other => {
            out.push('x');
            text(out, &format!("{other:?}"));
        }
    }
}

/// Writes the properties of an object, in their own order when it means something.
fn write_object(out: &mut String, object: &Document, place: Place) {
    // (A stage, and an operator of an expression, is alone in its object.)
    let is_as_it_is = matches!(place, Place::Value | Place::Expression | Place::Stages);
    write_properties(out, object, is_as_it_is, |out, name, value| write_property(out, name, value, place));
}

/// Writes properties as `write` says, in their own order or in the one of their names. A property without a value is none.
fn write_properties(out: &mut String, object: &Document, is_as_it_is: bool, write: impl Fn(&mut String, &str, &Bson)) {
    let property = |out: &mut String, name: &str, value: &Bson| {
        if !matches!(value, Bson::Undefined) {
            text(out, name);
            write(out, name, value);
        }
    };
    out.push('{');
    if is_as_it_is || object.len() < 2 {
        for (name, value) in object {
            property(out, name, value);
        }
    } else {
        let mut properties: Vec<(&String, &Bson)> = object.iter().collect();
        properties.sort_unstable_by_key(|(name, _)| *name);
        for (name, value) in properties {
            property(out, name, value);
        }
    }
    out.push('}');
}

/// Writes the value of a property : where the object stands and the name say what it is.
fn write_property(out: &mut String, name: &str, value: &Bson, place: Place) {
    if let Bson::Array(items) = value
        && SETS.contains(&name)
        && is_set(items)
    {
        return write_set(out, items);
    }
    let inside = match place {
        Place::Value => Place::Value,
        Place::Conditions => match name {
            "$and" | "$or" | "$nor" | "$not" | "$elemMatch" => Place::Conditions,
            "$expr" => Place::Expression,
            _ if name.starts_with('$') => Place::Value,
            // `{ age: { $gt: 5, $lt: 9 } }` are conditions, `{ place: { city: "x", zip: 1 } }` is a value.
            _ => match value {
                Bson::Document(of) if of.keys().next().is_some_and(|first| first.starts_with('$')) => Place::Conditions,
                _ => Place::Value,
            },
        },
        Place::Stages => return write_stage(out, name, value),
        Place::Named if name.starts_with('$') => return write_stage(out, name, value),
        Place::Named if SORTS.contains(&name) => Place::Value,
        Place::Named if SEARCHES.contains(&name) => Place::Conditions,
        Place::Named if matches!(name, "pipeline" | "aggregateQuery") => Place::Stages,
        Place::Named => Place::Named,
        Place::Expression => match value {
            _ if name == "$literal" => Place::Value,
            Bson::Document(arguments) if WITH_ARGUMENTS.contains(&name) => {
                return write_properties(out, arguments, false, |out, name, value| {
                    write(out, value, of_argument(name));
                });
            }
            _ => Place::Expression,
        },
    };
    write(out, value, inside);
}

/// Writes what a stage of an aggregation is given.
fn write_stage(out: &mut String, stage: &str, value: &Bson) {
    let Bson::Document(parameters) = value else { return write_property(out, stage, value, Place::Expression) };
    match stage {
        "$match" => write(out, value, Place::Conditions),
        "$sort" => write(out, value, Place::Value),
        // Aggregations by their names.
        "$facet" => write_properties(out, parameters, false, |out, _, value| write(out, value, Place::Stages)),
        _ if WITH_PARAMETERS.contains(&stage) => write_properties(out, parameters, false, |out, name, value| {
            let inside = match name {
                "pipeline" => Place::Stages,
                "query" if stage == "$geoNear" => Place::Conditions,
                "restrictSearchWithMatch" => Place::Conditions,
                _ => of_argument(name),
            };
            write(out, value, inside);
        }),
        _ => write_property(out, stage, value, Place::Expression),
    }
}

/// What an argument of an operator is.
fn of_argument(name: &str) -> Place {
    if SORTS.contains(&name) { Place::Value } else { Place::Expression }
}

/// Whether the order of a list which stands for a set says nothing : it holds plain values only. (In an aggregation
/// `$in: ["$one", "$many"]` asks whether the one is among the others.)
fn is_set(items: &[Bson]) -> bool {
    items.iter().all(|item| match item {
        Bson::Document(_) | Bson::Array(_) => false,
        Bson::String(text) => !text.starts_with('$'),
        _ => true,
    })
}

/// Writes a set in the order of its texts. Each value is written once for that : the ids a `deep` asks for are thousands.
fn write_set(out: &mut String, items: &[Bson]) {
    out.push('[');
    if items.len() < 2 {
        for item in items {
            write_plain(out, item);
        }
    } else {
        let mut all = String::with_capacity(items.len() * 28);
        let mut ends = Vec::with_capacity(items.len());
        for item in items {
            write_plain(&mut all, item);
            ends.push(all.len());
        }
        let mut written: Vec<&str> = Vec::with_capacity(items.len());
        let mut start = 0;
        for end in ends {
            written.push(&all[start..end]);
            start = end;
        }
        written.sort_unstable();
        for item in written {
            out.push_str(item);
        }
    }
    out.push(']');
}

#[cfg(test)]
mod tests {
    use bson::oid::ObjectId;
    use bson::{bson, doc};

    use super::*;

    fn said(value: &Bson, place: Place) -> String {
        let mut out = String::new();
        write(&mut out, value, place);
        out
    }

    /// Checks that values are one question, or that each is a question of its own.
    #[track_caller]
    fn check(place: Place, are_one: bool, values: &[Bson]) {
        for (at, one) in values.iter().enumerate() {
            for other in &values[at + 1..] {
                assert_eq!(said(one, place) == said(other, place), are_one, "{place:?} : {one} and {other}");
            }
        }
    }

    #[test]
    fn the_order_says_nothing_where_things_have_names() {
        check(
            Place::Named,
            true,
            &[
                bson!({ "find": { "a": 1, "b": { "$gt": 1, "$lt": 9 } }, "limit": 5, "deep": [{ "s_key": "x", "t_col": "y" }] }),
                bson!({ "deep": [{ "t_col": "y", "s_key": "x" }], "limit": 5, "find": { "b": { "$lt": 9, "$gt": 1 }, "a": 1 } }),
                bson!({ "limit": 5.0, "find": { "b": { "$lt": 9_i64, "$gt": 1 }, "a": 1 }, "deep": [{ "t_col": "y", "s_key": "x" }] }),
            ],
        );
        // A property without a value is none.
        check(Place::Named, true, &[bson!({ "a": 1 }), bson!({ "b": Bson::Undefined, "a": 1 })]);
        // Sets.
        for name in SETS {
            let ids: Vec<ObjectId> = (0..30).map(|_| ObjectId::new()).collect();
            let turned: Vec<ObjectId> = ids.iter().rev().copied().collect();
            check(
                Place::Named,
                true,
                &[bson!({ "find": { "a": { name: ids } } }), bson!({ "find": { "a": { name: turned } } })],
            );
        }
        // Stages and what they take.
        check(
            Place::Stages,
            true,
            &[
                bson!([
                    { "$match": { "a": 1, "b": { "$in": [2, 1] } } },
                    { "$lookup": { "from": "x", "as": "y", "pipeline": [{ "$match": { "c": 1, "d": 2 } }] } },
                    { "$group": { "_id": "$a", "sum": { "$sum": "$b" }, "all": { "$push": "$c" } } },
                    { "$project": { "b": { "$cond": { "if": "$a", "then": 1, "else": 2 } }, "c": 1 } },
                ]),
                bson!([
                    { "$match": { "b": { "$in": [1, 2] }, "a": 1 } },
                    { "$lookup": { "pipeline": [{ "$match": { "d": 2, "c": 1 } }], "as": "y", "from": "x" } },
                    { "$group": { "all": { "$push": "$c" }, "sum": { "$sum": "$b" }, "_id": "$a" } },
                    { "$project": { "c": 1, "b": { "$cond": { "else": 2, "then": 1, "if": "$a" } } } },
                ]),
            ],
        );
    }

    #[test]
    fn the_order_of_what_goes_one_after_the_other_is_asked_too() {
        // Lists.
        check(
            Place::Named,
            false,
            &[bson!({ "ids": ["a", "b"] }), bson!({ "ids": ["b", "a"] }), bson!({ "ids": ["a", "b", "b"] })],
        );
        check(Place::Named, false, &[bson!([[1, 2], [3, 4]]), bson!([[3, 4], [1, 2]]), bson!([[1, 2, 3], [4]])]);
        // What rows are sorted by.
        for name in SORTS {
            check(Place::Named, false, &[bson!({ name: { "a": 1, "b": 1 } }), bson!({ name: { "b": 1, "a": 1 } })]);
        }
        // A value which is an object : MongoDB compares it as it is.
        check(
            Place::Named,
            false,
            &[
                bson!({ "find": { "place": { "city": "x", "zip": 1 } } }),
                bson!({ "find": { "place": { "zip": 1, "city": "x" } } }),
            ],
        );
        check(
            Place::Named,
            false,
            &[
                bson!({ "find": { "place": { "$in": [{ "city": "x", "zip": 1 }] } } }),
                bson!({ "find": { "place": { "$in": [{ "zip": 1, "city": "x" }] } } }),
            ],
        );
        // An aggregation : the stages, what is subtracted from what, what is sorted by, the documents it makes.
        let of = |expression: Bson| bson!([{ "$project": { "x": expression } }]);
        check(
            Place::Stages,
            false,
            &[bson!([{ "$limit": 1 }, { "$skip": 1 }]), bson!([{ "$skip": 1 }, { "$limit": 1 }])],
        );
        check(
            Place::Stages,
            false,
            &[of(bson!({ "$subtract": ["$a", "$b"] })), of(bson!({ "$subtract": ["$b", "$a"] }))],
        );
        check(Place::Stages, false, &[of(bson!({ "$in": ["$a", "$b"] })), of(bson!({ "$in": ["$b", "$a"] }))]);
        check(Place::Stages, false, &[of(bson!({ "$gt": [2, 1] })), of(bson!({ "$gt": [1, 2] }))]);
        let last = |of: Bson| bson!([{ "$group": { "_id": "$a", "last": { "$max": of } } }]);
        check(
            Place::Stages,
            false,
            &[last(bson!({ "day": "$d", "sum": "$s" })), last(bson!({ "sum": "$s", "day": "$d" }))],
        );
        let by = |of: Bson| bson!([{ "$group": { "_id": of } }, { "$sort": { "_id": 1 } }]);
        check(Place::Stages, false, &[by(bson!({ "y": "$y", "m": "$m" })), by(bson!({ "m": "$m", "y": "$y" }))]);
        let sorted = |of: Bson| bson!([{ "$lookup": { "from": "x", "as": "y", "pipeline": [{ "$sort": of }] } }]);
        check(Place::Stages, false, &[sorted(bson!({ "a": 1, "b": 1 })), sorted(bson!({ "b": 1, "a": 1 }))]);
        let of_list = |of: Bson| bson!([{ "$set": { "x": { "$sortArray": { "input": "$x", "sortBy": of } } } }]);
        check(Place::Stages, false, &[of_list(bson!({ "a": 1, "b": 1 })), of_list(bson!({ "b": 1, "a": 1 }))]);
    }

    #[test]
    fn values_of_two_types_are_two_questions() {
        let id = ObjectId::new();
        let at = bson::DateTime::from_millis(1_700_000_000_000);
        let values = vec![
            Bson::ObjectId(id),
            Bson::String(id.to_hex()),
            Bson::DateTime(at),
            Bson::Int64(1_700_000_000_000),
            Bson::String("1700000000000".to_owned()),
            Bson::Null,
            Bson::String("null".to_owned()),
            Bson::Boolean(true),
            Bson::Boolean(false),
            Bson::String("true".to_owned()),
            Bson::Int32(1),
            Bson::String("1".to_owned()),
            Bson::Double(1.5),
            Bson::String(String::new()),
            bson!([]),
            bson!({}),
            bson!([[]]),
            Bson::Binary(bson::Binary { subtype: bson::spec::BinarySubtype::Generic, bytes: vec![1, 2] }),
            Bson::Binary(bson::Binary { subtype: bson::spec::BinarySubtype::Generic, bytes: vec![1, 3] }),
        ];
        for place in [Place::Named, Place::Conditions, Place::Stages, Place::Expression, Place::Value] {
            check(place, false, &values);
            let inside: Vec<Bson> = values.iter().map(|value| bson!({ "find": { "a": value.clone() } })).collect();
            check(place, false, &inside);
            let listed: Vec<Bson> = values.iter().map(|value| bson!({ "a": { "$in": [value.clone(), 7] } })).collect();
            check(place, false, &listed);
        }
        check(Place::Named, true, &[bson!(1), bson!(1_i64), bson!(1.0)]);
    }

    #[test]
    fn where_one_part_ends_and_the_next_begins_is_said() {
        check(
            Place::Named,
            false,
            &[
                bson!({ "a": "b", "c": "d" }),
                bson!({ "a": "b1:cs1:d" }),
                bson!({ "a": ["b", "c"] }),
                bson!({ "a": ["bs1:c"] }),
                bson!({ "a": [["b"], "c"] }),
                bson!({ "a": { "b": "c" } }),
                bson!({ "a": 1, "b": 23 }),
                bson!({ "a": 12, "b": 3 }),
                bson!({ "a": [1, 23] }),
                bson!({ "a": [12, 3] }),
                bson!({ "a": [123] }),
            ],
        );
        // Letters of more than one byte.
        check(Place::Named, false, &[bson!({ "é": "ü" }), bson!({ "é": "u" }), bson!({ "e": "ü" })]);
    }

    #[test]
    fn a_search_in_a_search_is_one_too() {
        let of = |inner: Document| bson!({ "find": { "$or": [{ "a": 1 }, { "list": { "$elemMatch": inner } }] } });
        check(Place::Named, true, &[of(doc! { "x": 1, "y": { "$ne": 2 } }), of(doc! { "y": { "$ne": 2 }, "x": 1 })]);
        check(Place::Named, false, &[of(doc! { "x": { "a": 1, "b": 2 } }), of(doc! { "x": { "b": 2, "a": 1 } })]);
        // (`$or` is read from its first to its last, and gives the same rows either way : each is a question of its own.)
        let or = |first: Document, second: Document| bson!({ "find": { "$or": [first, second] } });
        check(Place::Named, false, &[or(doc! { "a": 1 }, doc! { "b": 1 }), or(doc! { "b": 1 }, doc! { "a": 1 })]);
    }
}
