//! Which index a query reads, and which ranges of its keys.
//!
//! **The index narrows, the matcher decides** : the ranges hold every document the filter can match (and maybe
//! more) ; the filter is asked of each document read. So a range never has to be exact, it has to miss nothing :
//!
//! - equalities (`{ a: 1 }`, `$eq`, `$in`) on the first fields of an index are points ; a comparison on the next
//!   field is a range within its class of types (`$gt: 5` reads numbers only) ;
//! - an index whose documents gave a key from a list (multikey) is read by its first field only, and by one side
//!   of a range : `{ a: { $gt: 5, $lt: 8 } }` matches `{ a: [1, 10] }`, which no key between 5 and 8 holds ;
//! - a sparse or partial index is read only when every document the filter matches is in it ;
//! - a path with a place in a list (`a.0`) never uses an index.
//!
//! When the first fields of the index are fixed by one point each and the next ones are the keys of the sort,
//! the keys come out in the order of the sort : the plan says so ([`Plan::sorted`]), and the reader can stop at
//! the limit.

use bson::{Bson, Document};

use crate::filter::{Comparison, Filter, Node, Predicate};
use crate::keys::{IndexSpec, encode, encode_descending, type_byte};
use crate::order::canonical;
use crate::sort::Sort;

/// What the planner knows of an index.
#[derive(Debug, Clone, Copy)]
pub struct Candidate<'a> {
    /// The index.
    pub spec: &'a IndexSpec,
    /// A document gave it more than one key, or a key from a list.
    pub multikey: bool,
}

/// A range of keys : from `low` (included) to `high` (left out).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Range {
    /// The first key of the range.
    pub low: Vec<u8>,
    /// The first key after the range.
    pub high: Vec<u8>,
}

/// The index a query reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The place of the index in the list given to [`plan`].
    pub index: usize,
    /// The ranges of keys to read, each once.
    pub ranges: Vec<Range>,
    /// `Some(true)` : the keys read going up come in the order of the sort ; `Some(false)` : going down.
    pub sorted: Option<bool>,
    /// Every key of the ranges is one point of each field of a unique index : one document at most.
    pub single: bool,
}

/// The most ranges a plan makes (the points of several `$in`) ; more and the index is read by fewer fields.
const MOST_RANGES: usize = 200;

/// What the filter says of one path.
#[derive(Debug, Clone, Default)]
struct Constraint {
    points: Option<Vec<Bson>>,
    lower: Option<(Bson, bool)>,
    upper: Option<(Bson, bool)>,
}

/// Chooses the index which reads the fewest documents for a filter (and a sort) ; `None` : read the collection.
#[must_use]
pub fn plan(filter: &Filter, candidates: &[Candidate<'_>], sort: Option<&Sort>) -> Option<Plan> {
    let constraints = constraints_of(&filter.root);
    let mut best: Option<(i64, Plan)> = None;
    for (index, candidate) in candidates.iter().enumerate() {
        let Some((score, plan)) = plan_index(index, candidate, &constraints, sort) else { continue };
        if best.as_ref().is_none_or(|(known, _)| score > *known) {
            best = Some((score, plan));
        }
    }
    best.map(|(_, plan)| plan)
}

/// The conditions of the top level (and of `$and`) on single paths.
fn constraints_of(root: &Node) -> Vec<(String, Constraint)> {
    let mut conjuncts = Vec::new();
    flatten(root, &mut conjuncts);
    let mut constraints: Vec<(String, Constraint)> = Vec::new();
    for node in conjuncts {
        let Node::Path { path, predicate, .. } = node else { continue };
        if path.split('.').any(crate::path::is_all_digits) {
            continue;
        }
        let entry = match constraints.iter().position(|(known, _)| known == path) {
            Some(at) => &mut constraints[at].1,
            None => {
                constraints.push((path.clone(), Constraint::default()));
                let last = constraints.len() - 1;
                &mut constraints[last].1
            }
        };
        match predicate {
            Predicate::Eq(value) if is_point(value) => {
                if entry.points.is_none() {
                    entry.points = Some(vec![value.clone()]);
                }
            }
            Predicate::In { values, patterns }
                if patterns.is_empty() && !values.is_empty() && values.iter().all(is_point) =>
            {
                if entry.points.is_none() {
                    entry.points = Some(values.clone());
                }
            }
            Predicate::Compare(comparison, value) if is_bound(value) => {
                let inclusive = matches!(comparison, Comparison::Lte | Comparison::Gte);
                match comparison {
                    Comparison::Gt | Comparison::Gte => {
                        if entry.lower.is_none() {
                            entry.lower = Some((value.clone(), inclusive));
                        }
                    }
                    Comparison::Lt | Comparison::Lte => {
                        if entry.upper.is_none() {
                            entry.upper = Some((value.clone(), inclusive));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    constraints
}

fn flatten<'a>(node: &'a Node, out: &mut Vec<&'a Node>) {
    match node {
        Node::And(nodes) => {
            for node in nodes {
                flatten(node, out);
            }
        }
        other => out.push(other),
    }
}

/// A value an equality can be read as a point of an index for : no list (a list is matched by its elements and
/// itself), no `undefined`, no NaN.
fn is_point(value: &Bson) -> bool {
    !matches!(value, Bson::Array(_) | Bson::Undefined | Bson::MinKey | Bson::MaxKey)
        && !crate::number::Number::of(value).is_some_and(crate::number::Number::is_nan)
}

/// A value a comparison can be read as a range for.
fn is_bound(value: &Bson) -> bool {
    is_point(value) && !matches!(value, Bson::Null | Bson::Document(_) | Bson::RegularExpression(_))
}

fn plan_index(
    index: usize,
    candidate: &Candidate<'_>,
    constraints: &[(String, Constraint)],
    sort: Option<&Sort>,
) -> Option<(i64, Plan)> {
    let spec = candidate.spec;
    if spec.fields.iter().any(|(path, _)| path.split('.').any(crate::path::is_all_digits)) {
        return None;
    }
    let constraint_of =
        |path: &str| constraints.iter().find(|(known, _)| known == path).map(|(_, constraint)| constraint);
    let mut prefixes: Vec<Vec<u8>> = vec![Vec::new()];
    let mut fixed = 0_usize;
    let mut all_single_points = true;
    let mut ranged = false;
    let mut ranges: Vec<Range> = Vec::new();
    let usable_fields = if candidate.multikey { 1 } else { spec.fields.len() };
    for (path, descending) in spec.fields.iter().take(usable_fields) {
        let Some(constraint) = constraint_of(path) else { break };
        if let Some(points) = &constraint.points {
            if !holds_every_document(spec) && points.iter().any(|point| matches!(point, Bson::Null)) {
                // A sparse or partial index leaves out documents a `null` matches.
                break;
            }
            if prefixes.len() * points.len() > MOST_RANGES {
                break;
            }
            if points.len() > 1 {
                all_single_points = false;
            }
            let mut next = Vec::with_capacity(prefixes.len() * points.len());
            for prefix in &prefixes {
                for point in points {
                    let mut key = prefix.clone();
                    if *descending {
                        encode_descending(point, &mut key);
                    } else {
                        encode(point, &mut key);
                    }
                    next.push(key);
                }
            }
            prefixes = next;
            fixed += 1;
            continue;
        }
        if constraint.lower.is_some() || constraint.upper.is_some() {
            let (lower, upper) = if candidate.multikey {
                // One side only : the elements of a list may meet the two sides apart.
                match (&constraint.lower, &constraint.upper) {
                    (Some(lower), _) => (Some(lower.clone()), None),
                    (None, upper) => (None, upper.clone()),
                }
            } else {
                (constraint.lower.clone(), constraint.upper.clone())
            };
            // The two sides must be of one class of types, else the range is empty or wrong : one side then.
            let (lower, upper) = match (&lower, &upper) {
                (Some((low, _)), Some((high, _))) if canonical(low) != canonical(high) => (lower, None),
                _ => (lower, upper),
            };
            for prefix in &prefixes {
                ranges.push(range_of(prefix, lower.as_ref(), upper.as_ref(), *descending));
            }
            ranged = true;
        }
        break;
    }
    if fixed == 0 && !ranged {
        return None;
    }
    if !ranged {
        ranges = prefixes
            .iter()
            .map(|prefix| {
                let mut high = prefix.clone();
                high.push(0xFF);
                Range { low: prefix.clone(), high }
            })
            .collect();
    }
    if !covers_partial(spec, constraints) {
        return None;
    }
    ranges.sort_by(|left, right| left.low.cmp(&right.low));
    ranges.dedup();
    let single = spec.unique && !ranged && fixed == spec.fields.len() && all_single_points;
    let sorted = if all_single_points && !candidate.multikey { sort_order(spec, fixed, sort) } else { None };
    let mut score = i64::try_from(fixed).unwrap_or(0) * 10 + if ranged { 5 } else { 0 };
    if single {
        score += 1_000;
    }
    if sorted.is_some() {
        score += 3;
    }
    // Fewer fields to read for the same use : a smaller index.
    score -= i64::try_from(spec.fields.len()).unwrap_or(0);
    Some((score, Plan { index, ranges, sorted, single }))
}

/// Whether the index holds every document (neither sparse nor partial).
fn holds_every_document(spec: &IndexSpec) -> bool {
    !spec.sparse && spec.partial.is_none()
}

/// Whether every document the constraints can match is in a sparse or partial index : the filter fixes each
/// field the index needs to a value (not `null`).
fn covers_partial(spec: &IndexSpec, constraints: &[(String, Constraint)]) -> bool {
    let constrained = |path: &str| {
        constraints.iter().any(|(known, constraint)| {
            known == path
                && (constraint
                    .points
                    .as_ref()
                    .is_some_and(|points| points.iter().all(|point| !matches!(point, Bson::Null)))
                    || constraint.lower.is_some()
                    || constraint.upper.is_some())
        })
    };
    if spec.sparse && !spec.fields.iter().any(|(path, _)| constrained(path)) {
        return false;
    }
    match &spec.partial_document {
        None => true,
        Some(partial) => partial_is_implied(partial, constraints),
    }
}

/// Whether the constraints imply the filter of a partial index. Only the forms API Maker's indexes use :
/// `{ field: { $exists: true } }`, `{ field: value }`, `{ field: { $eq: value } }`, and a `$and` of them.
fn partial_is_implied(partial: &Document, constraints: &[(String, Constraint)]) -> bool {
    partial.iter().all(|(path, wanted)| {
        if path == "$and" {
            return match wanted {
                Bson::Array(entries) => entries.iter().all(|entry| match entry {
                    Bson::Document(entry) => partial_is_implied(entry, constraints),
                    _ => false,
                }),
                _ => false,
            };
        }
        let Some(constraint) = constraints.iter().find(|(known, _)| known == path).map(|(_, constraint)| constraint)
        else {
            return false;
        };
        match wanted {
            Bson::Document(operators) if operators.keys().next().is_some_and(|first| first.starts_with('$')) => {
                operators.iter().all(|(operator, argument)| match operator.as_str() {
                    "$exists" if crate::order::truthy(Some(argument)) => {
                        constraint
                            .points
                            .as_ref()
                            .is_some_and(|points| points.iter().all(|point| !matches!(point, Bson::Null)))
                            || constraint.lower.is_some()
                            || constraint.upper.is_some()
                    }
                    "$eq" => constraint
                        .points
                        .as_ref()
                        .is_some_and(|points| points.iter().all(|point| crate::order::equal(point, argument))),
                    _ => false,
                })
            }
            value => constraint
                .points
                .as_ref()
                .is_some_and(|points| points.iter().all(|point| crate::order::equal(point, value))),
        }
    })
}

/// The range of keys after `prefix` for a comparison of the next field.
fn range_of(prefix: &[u8], lower: Option<&(Bson, bool)>, upper: Option<&(Bson, bool)>, descending: bool) -> Range {
    // The class of types of the range : that of its sides.
    let class_value = lower.or(upper).map(|(value, _)| value);
    let class = class_value.map_or(0, type_byte);
    // Going up : [class start, class end) ; a side narrows it.
    let mut low = prefix.to_vec();
    let mut high = prefix.to_vec();
    if descending {
        // Bytes turned over : the largest values first.
        match upper {
            Some((value, inclusive)) => {
                encode_descending(value, &mut low);
                if !inclusive {
                    low.push(0xFF);
                }
            }
            None => low.push(!class),
        }
        match lower {
            Some((value, inclusive)) => {
                encode_descending(value, &mut high);
                if *inclusive {
                    high.push(0xFF);
                }
            }
            None => high.push(!class + 1),
        }
    } else {
        match lower {
            Some((value, inclusive)) => {
                encode(value, &mut low);
                if !inclusive {
                    low.push(0xFF);
                }
            }
            None => low.push(class),
        }
        match upper {
            Some((value, inclusive)) => {
                encode(value, &mut high);
                if *inclusive {
                    high.push(0xFF);
                }
            }
            None => high.push(class + 1),
        }
    }
    Range { low, high }
}

/// Whether reading the keys after `fixed` single points gives the documents in the order of the sort.
fn sort_order(spec: &IndexSpec, fixed: usize, sort: Option<&Sort>) -> Option<bool> {
    let sort = sort?;
    let wanted = sort.fields();
    if wanted.is_empty() || fixed + wanted.len() > spec.fields.len() {
        return None;
    }
    let mut forward: Option<bool> = None;
    for ((path, descending), (index_path, index_descending)) in wanted.iter().zip(&spec.fields[fixed..]) {
        if path != index_path {
            return None;
        }
        let same = descending == index_descending;
        match forward {
            None => forward = Some(same),
            Some(known) if known != same => return None,
            _ => {}
        }
    }
    forward
}

#[cfg(test)]
#[allow(clippy::needless_pass_by_value, clippy::redundant_clone)]
mod tests {
    use bson::{bson, doc};

    use super::*;

    fn index(spec: Document) -> IndexSpec {
        IndexSpec::parse(&spec).expect("an index")
    }

    fn planned(filter: Document, indexes: &[(IndexSpec, bool)], sort: Option<Document>) -> Option<Plan> {
        let candidates: Vec<Candidate<'_>> =
            indexes.iter().map(|(spec, multikey)| Candidate { spec, multikey: *multikey }).collect();
        let sort = sort.map(|sort| Sort::parse(&sort).expect("a sort"));
        plan(&Filter::parse(&filter).expect("a filter"), &candidates, sort.as_ref())
    }

    /// Every document the filter matches has a key in the ranges of the plan.
    fn holds(filter: Document, spec: &IndexSpec, multikey: bool, documents: &[Document]) {
        let indexes = [(spec.clone(), multikey)];
        let Some(plan) = planned(filter.clone(), &indexes, None) else { return };
        let parsed = Filter::parse(&filter).expect("a filter");
        for document in documents {
            if !parsed.matches(document).expect("an answer") {
                continue;
            }
            let keys = spec.keys_of(document).expect("keys");
            let found = keys.iter().any(|key| plan.ranges.iter().any(|range| range.low <= *key && *key < range.high));
            assert!(found, "{document} matches {filter} but no key of it is read");
        }
    }

    #[test]
    fn the_index_which_fixes_the_most_fields() {
        let indexes = [
            (index(doc! { "key": { "_id": 1 }, "name": "_id_", "unique": true }), false),
            (index(doc! { "key": { "user": 1 } }), false),
            (index(doc! { "key": { "user": 1, "name": 1 }, "unique": true }), false),
        ];
        let plan = planned(doc! { "user": 1, "name": "x" }, &indexes, None).expect("a plan");
        assert_eq!(plan.index, 2);
        assert!(plan.single);
        assert_eq!(planned(doc! { "user": 1 }, &indexes, None).expect("a plan").index, 1);
        assert_eq!(planned(doc! { "_id": 5, "user": 1 }, &indexes, None).expect("a plan").index, 0);
        assert!(planned(doc! { "other": 1 }, &indexes, None).is_none());
        assert!(planned(doc! { "$or": [{ "user": 1 }, { "user": 2 }] }, &indexes, None).is_none());
        assert_eq!(planned(doc! { "user": { "$in": [1, 2, 3] } }, &indexes, None).expect("a plan").ranges.len(), 3);
    }

    #[test]
    fn ranges_hold_every_match() {
        let documents = vec![
            doc! { "a": 1 },
            doc! { "a": 5.5 },
            doc! { "a": [1, 10] },
            doc! { "a": "x" },
            doc! { "a": null },
            doc! {},
            doc! { "a": [] },
            doc! { "a": Bson::DateTime(bson::DateTime::from_millis(5)) },
            doc! { "a": { "b": 1 } },
        ];
        for descending in [false, true] {
            let spec = index(doc! { "key": { "a": if descending { -1 } else { 1 } } });
            for multikey in [false, true] {
                for filter in [
                    doc! { "a": { "$gt": 5, "$lt": 8 } },
                    doc! { "a": { "$gte": 1 } },
                    doc! { "a": { "$lt": 6 } },
                    doc! { "a": { "$lte": 10, "$gt": 1 } },
                    doc! { "a": 1 },
                    doc! { "a": null },
                    doc! { "a": { "$in": [1, "x", null] } },
                    doc! { "a": { "$gt": "a" } },
                    doc! { "a": { "b": 1 } },
                    doc! { "a": { "$gte": Bson::DateTime(bson::DateTime::from_millis(0)) } },
                ] {
                    if multikey {
                        holds(filter, &spec, true, &documents);
                    } else {
                        let flat: Vec<Document> = documents
                            .iter()
                            .filter(|document| !matches!(document.get("a"), Some(Bson::Array(_))))
                            .cloned()
                            .collect();
                        holds(filter, &spec, false, &flat);
                    }
                }
            }
        }
    }

    #[test]
    fn a_multikey_index_is_read_by_its_first_field_and_one_side() {
        let spec = index(doc! { "key": { "a.x": 1, "a.y": 1 } });
        let documents = vec![doc! { "a": [{ "x": 1, "y": 5 }, { "x": 2, "y": 6 }] }];
        holds(doc! { "a.x": 1, "a.y": 6 }, &spec, true, &documents);
        let plan = planned(doc! { "a.x": 1, "a.y": 6 }, &[(spec, true)], None).expect("a plan");
        assert_eq!(plan.ranges.len(), 1);
        assert!(!plan.single);
    }

    #[test]
    fn sparse_and_partial_indexes_only_when_they_hold_every_match() {
        let partial = index(doc! { "key": { "name": 1 }, "partialFilterExpression": { "name": { "$exists": true } } });
        assert!(planned(doc! { "name": "x" }, &[(partial.clone(), false)], None).is_some());
        assert!(planned(doc! { "name": null }, &[(partial.clone(), false)], None).is_none());
        let by_value = index(doc! { "key": { "name": 1 }, "partialFilterExpression": { "kind": "a" } });
        assert!(planned(doc! { "name": "x" }, &[(by_value.clone(), false)], None).is_none());
        assert!(planned(doc! { "name": "x", "kind": "a" }, &[(by_value, false)], None).is_some());
        let sparse = index(doc! { "key": { "name": 1 }, "sparse": true });
        assert!(planned(doc! { "name": { "$gt": "a" } }, &[(sparse.clone(), false)], None).is_some());
        assert!(planned(doc! { "name": null }, &[(sparse, false)], None).is_none());
        let _ = bson!(1);
    }

    #[test]
    fn the_keys_come_in_the_order_of_the_sort() {
        let logs = index(doc! { "key": { "user": 1, "createdAt": -1, "_id": -1 } });
        let plan = planned(
            doc! { "user": 1, "createdAt": { "$gte": 5 } },
            &[(logs.clone(), false)],
            Some(doc! { "createdAt": -1, "_id": -1 }),
        )
        .expect("a plan");
        assert_eq!(plan.sorted, Some(true));
        let plan = planned(doc! { "user": 1 }, &[(logs.clone(), false)], Some(doc! { "createdAt": 1, "_id": 1 }))
            .expect("a plan");
        assert_eq!(plan.sorted, Some(false));
        let plan = planned(doc! { "user": 1 }, &[(logs.clone(), false)], Some(doc! { "createdAt": 1, "_id": -1 }))
            .expect("a plan");
        assert_eq!(plan.sorted, None);
        let plan = planned(doc! { "user": { "$in": [1, 2] } }, &[(logs, false)], Some(doc! { "createdAt": -1 }))
            .expect("a plan");
        assert_eq!(plan.sorted, None, "two points give two runs of keys, each sorted, not one");
    }

    #[test]
    fn positional_paths_never_use_an_index() {
        let spec = index(doc! { "key": { "a.0": 1 } });
        assert!(planned(doc! { "a.0": 5 }, &[(spec, false)], None).is_none());
    }
}
