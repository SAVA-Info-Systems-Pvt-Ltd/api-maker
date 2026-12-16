//! Walking rows along a path like `orders.items.product_id`.
//!
//! A list on the way stands for its items, so a path names every value it reaches in every row. That is how the
//! ids of the rows a reference points to are collected (`GetArrayFromPath`), and how the rows found for them are
//! put in their place afterwards (`FillObjectInPath`).

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

use am_value::js::object;
use am_value::js::value::{as_number, get_path, is_truthy, to_text};
use bson::{Bson, Document};

/// One step of a path : what is left of the path at this step, which can be a key of its own (`"a.b": 1`), and
/// the first part of it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Step {
    literal: String,
    key: String,
    /// Without brackets the key names a property. `a[0]` is a path of its own.
    plain: bool,
    last: bool,
}

/// The steps of a path. `.$`, which MongoDB writes for "the item of the list", is no step.
fn compile(path: &str) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut remaining = path.to_owned();
    loop {
        let cleaned = remaining.replace(".$", "");
        let mut segments = cleaned.split('.');
        let key = segments.next().unwrap_or_default().to_owned();
        let rest: Vec<&str> = segments.collect();
        let last = rest.is_empty();
        steps.push(Step { literal: remaining, plain: !key.contains('['), key, last });
        if last {
            return steps;
        }
        remaining = rest.join(".");
    }
}

/// Every value `path` reaches in `data`, an object or a list of objects : each one once, and without the ones
/// which say nothing (`null`, `undefined`, an empty text). An id of MongoDB and the text of it are the same
/// value : the first one found stays.
#[must_use]
pub fn values_at<'a>(data: &'a Bson, path: &str) -> Vec<Cow<'a, Bson>> {
    let steps = compile(path);
    let mut found = Vec::new();
    walk(data, &steps, 0, &mut found);
    unique(found)
}

fn walk<'a>(data: &'a Bson, steps: &[Step], index: usize, found: &mut Vec<Option<Cow<'a, Bson>>>) {
    match data {
        Bson::Array(items) => {
            for item in items {
                walk_object(item, steps, index, found);
            }
        }
        Bson::Document(_) => walk_object(data, steps, index, found),
        _ => {}
    }
}

fn walk_object<'a>(data: &'a Bson, steps: &[Step], index: usize, found: &mut Vec<Option<Cow<'a, Bson>>>) {
    let Some(step) = steps.get(index) else { return };
    // What is left of the path is a key of its own.
    if let Some(value) = object::get(data, &step.literal).filter(|value| is_truthy(value)) {
        push(Some(value), found);
        return;
    }
    let value = if step.plain { object::get(data, &step.key) } else { get_path(data, &step.key).map(Cow::Borrowed) };
    if step.last {
        push(value, found);
    } else if let Some(Cow::Borrowed(value)) = value {
        walk(value, steps, index + 1, found);
    }
}

fn push<'a>(value: Option<Cow<'a, Bson>>, found: &mut Vec<Option<Cow<'a, Bson>>>) {
    match value {
        Some(Cow::Borrowed(Bson::Array(items))) => found.extend(items.iter().map(|item| Some(Cow::Borrowed(item)))),
        Some(Cow::Owned(Bson::Array(items))) => found.extend(items.into_iter().map(|item| Some(Cow::Owned(item)))),
        other => found.push(other),
    }
}

/// What makes two values the same value for JavaScript's `Set`.
#[derive(Debug, PartialEq, Eq, Hash)]
enum Identity {
    Text(String),
    Number(u64),
    Boolean(bool),
    /// An object is itself only : two objects with the same content are two values.
    Object(usize),
}

fn unique(found: Vec<Option<Cow<'_, Bson>>>) -> Vec<Cow<'_, Bson>> {
    let mut seen: HashSet<Identity> = HashSet::with_capacity(found.len());
    let mut values = Vec::with_capacity(found.len());
    for value in found.into_iter().flatten() {
        let identity = match value.as_ref() {
            Bson::Null | Bson::Undefined => continue,
            Bson::String(text) | Bson::Symbol(text) => {
                if text.is_empty() {
                    continue;
                }
                Identity::Text(text.clone())
            }
            Bson::ObjectId(id) => Identity::Text(id.to_hex()),
            Bson::Boolean(flag) => Identity::Boolean(*flag),
            other => match as_number(other) {
                // All zeros are one value, and so are all values which are not a number.
                Some(0.0) => Identity::Number(0),
                Some(number) if number.is_nan() => Identity::Number(f64::NAN.to_bits()),
                Some(number) => Identity::Number(number.to_bits()),
                None => match &value {
                    Cow::Borrowed(place) => Identity::Object(std::ptr::from_ref::<Bson>(place) as usize),
                    Cow::Owned(_) => {
                        values.push(value);
                        continue;
                    }
                },
            },
        };
        if seen.insert(identity) {
            values.push(value);
        }
    }
    values
}

/// The key a value is filed under : the text JavaScript makes of it.
#[must_use]
pub fn key_of(value: &Bson) -> String {
    match value {
        // The text of a date has no milliseconds in JavaScript : two moments of one second are one key.
        Bson::DateTime(date) => format!("date:{}", date.timestamp_millis().div_euclid(1000)),
        other => to_text(other),
    }
}

/// The key a row is filed under by the value it has at `target_key` : the key as a name of its own first, then as a
/// path.
#[must_use]
pub fn key_of_row(row: &Bson, target_key: &str) -> String {
    let value = object::get(row, target_key).map(Cow::into_owned).or_else(|| get_path(row, target_key).cloned());
    key_of(&value.unwrap_or(Bson::Undefined))
}

/// The rows a reference can point to, by the value of their key.
#[derive(Debug)]
pub enum Targets {
    /// One row per key : the last one of the rows with that key.
    One(HashMap<String, Bson>),
    /// All rows with a key, in their order.
    Many(HashMap<String, Vec<Bson>>),
}

impl Targets {
    /// Files `rows` under the value each has at `target_key` (`getTargetIndex`).
    #[must_use]
    pub fn index(rows: Vec<Bson>, target_key: &str, multiple: bool) -> Self {
        let key_of_row = |row: &Bson| key_of_row(row, target_key);
        if multiple {
            let mut groups: HashMap<String, Vec<Bson>> = HashMap::with_capacity(rows.len());
            for row in rows {
                groups.entry(key_of_row(&row)).or_default().push(row);
            }
            Self::Many(groups)
        } else {
            let mut index = HashMap::with_capacity(rows.len());
            for row in rows {
                index.insert(key_of_row(&row), row);
            }
            Self::One(index)
        }
    }

    /// What is put in the place of an id whose key is `key` : its row, or its rows from `skip` on, `limit` of them at
    /// most. The `last` place of a key takes the rows themselves, a place before it a copy.
    pub(super) fn take(&mut self, key: &str, last: bool, skip: f64, limit: f64) -> Option<Bson> {
        match self {
            Self::One(index) if last => index.remove(key),
            Self::One(index) => index.get(key).cloned(),
            Self::Many(groups) if last => {
                let mut rows = groups.remove(key)?;
                let chosen = chosen(rows.len(), skip, limit);
                rows.truncate(chosen.end);
                rows.drain(..chosen.start);
                Some(Bson::Array(rows))
            }
            Self::Many(groups) => {
                let rows = groups.get(key)?;
                Some(Bson::Array(rows[chosen(rows.len(), skip, limit)].to_vec()))
            }
        }
    }

    /// Whether so many of `places` share a row that a copy for each costs less than finding the last place of each
    /// key, a walk which costs a little for every place and saves one copy per key.
    pub(super) fn widely_shared(&self, places: usize) -> bool {
        let keys = match self {
            Self::One(index) => index.len(),
            Self::Many(groups) => groups.len(),
        };
        keys.saturating_mul(PLACES_PER_KEY) < places
    }
}

/// The places a key has on average above which its rows are copied for each place (measured with rows of a few
/// columns : at 4 the walk cost what it saved).
const PLACES_PER_KEY: usize = 2;

/// The keys of the ids met, each with whether no place after it has the same key.
pub(super) fn with_last_uses(keys: Vec<String>) -> impl Iterator<Item = (String, bool)> {
    let mut seen = HashSet::with_capacity(keys.len());
    let mut lasts: Vec<bool> = keys.iter().rev().map(|key| seen.insert(key.as_str())).collect();
    lasts.reverse();
    keys.into_iter().zip(lasts)
}

/// Which of `length` rows `skip` and `limit` choose.
fn chosen(length: usize, skip: f64, limit: f64) -> Range<usize> {
    match (skip != 0.0, limit != 0.0) {
        (true, true) => slice(length, skip, Some(skip + limit)),
        (false, true) => slice(length, 0.0, Some(limit)),
        (true, false) => slice(length, skip, None),
        (false, false) => 0..length,
    }
}

/// `Array.prototype.slice`, as the range of `length` items it keeps.
fn slice(length: usize, start: f64, end: Option<f64>) -> Range<usize> {
    let position = |at: f64| -> usize {
        #[expect(clippy::cast_precision_loss, reason = "a number of rows")]
        let length = length as f64;
        let at = if at.is_nan() { 0.0 } else { at.trunc() };
        let at = if at < 0.0 { (length + at).max(0.0) } else { at.min(length) };
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "between 0 and the length")]
        let at = at as usize;
        at
    };
    let from = position(start);
    let to = end.map_or(length, position);
    if from >= to { from..from } else { from..to }
}

/// Puts the rows of `targets` where `path` finds their ids in `data` (`FillObjectInPath.main`). `skip` and `limit`
/// choose among the rows of an id which has many; 0 means all.
pub fn fill(data: &mut Bson, path: &str, mut targets: Targets, skip: f64, limit: f64) {
    if !is_truthy(data) || path.is_empty() {
        return;
    }
    let segments: Vec<&str> = path.split('.').collect();
    let places = match data {
        Bson::Array(rows) => rows.len(),
        _ => 1,
    };
    if targets.widely_shared(places) {
        fill_at(data, &segments, 0, &mut |id| targets.take(&key_of(id), false, skip, limit));
        return;
    }
    // The ids are met once to know the last place of each : a row is copied only for the places before it.
    let mut keys = Vec::new();
    fill_at(data, &segments, 0, &mut |id| {
        keys.push(key_of(id));
        None
    });
    let mut keys = with_last_uses(keys);
    fill_at(data, &segments, 0, &mut |_| {
        let (key, last) = keys.next()?;
        targets.take(&key, last, skip, limit)
    });
}

/// What `look` gives for an id is put in its place; nothing leaves it as it is.
type Look<'a> = dyn FnMut(&Bson) -> Option<Bson> + 'a;

fn fill_at(data: &mut Bson, segments: &[&str], index: usize, look: &mut Look<'_>) {
    // What is left of the path is nothing : `a.` fills nothing.
    if index > 0 && index == segments.len() - 1 && segments[index].is_empty() {
        return;
    }
    match data {
        Bson::Array(items) => {
            for item in items {
                fill_item(item, segments, index, look);
            }
        }
        Bson::Document(_) => fill_item(data, segments, index, look),
        _ => {}
    }
}

fn fill_item(data: &mut Bson, segments: &[&str], index: usize, look: &mut Look<'_>) {
    let key = segments[index];
    if index < segments.len() - 1 {
        if let Some(next) = value_mut(data, key) {
            fill_at(next, segments, index + 1, look);
        }
        return;
    }

    // The last step : the id, or the list of ids, is replaced by what was found for it.
    let Some(place) = value_mut(data, key) else { return };
    let found = match &*place {
        Bson::Array(ids) => {
            let rows: Vec<Bson> = ids.iter().filter_map(&mut *look).collect();
            (!rows.is_empty()).then_some(Bson::Array(rows))
        }
        // A key with brackets is read as a path, and looked up as the name it is.
        id if is_truthy(id) && !key.contains('[') => look(id),
        _ => None,
    };
    if let Some(found) = found {
        *place = found;
    }
}

/// `data[key]`, or the value at the path a key with brackets is.
fn value_mut<'a>(data: &'a mut Bson, key: &str) -> Option<&'a mut Bson> {
    if !key.contains('[') {
        return match data {
            Bson::Document(object) => object.get_mut(key),
            Bson::Array(items) => items.get_mut(key.parse::<usize>().ok()?),
            _ => None,
        };
    }
    let mut current = data;
    for step in am_value::js::value::path_steps(key) {
        current = match current {
            Bson::Document(object) => object.get_mut(step)?,
            Bson::Array(items) => items.get_mut(step.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(current)
}

/// The objects of `rows` as a document each, for the callers which know their rows are objects.
#[must_use]
pub fn documents(rows: Vec<Bson>) -> Vec<Document> {
    rows.into_iter()
        .filter_map(|row| match row {
            Bson::Document(row) => Some(row),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use bson::{bson, doc, oid::ObjectId};

    use super::*;

    fn at(data: &Bson, path: &str) -> Vec<Bson> {
        values_at(data, path).into_iter().map(Cow::into_owned).collect()
    }

    #[test]
    fn a_path_is_compiled_into_its_steps() {
        let steps = compile("orders.$.items.id");
        let keys: Vec<(&str, &str, bool)> =
            steps.iter().map(|step| (step.literal.as_str(), step.key.as_str(), step.last)).collect();
        assert_eq!(keys, [("orders.$.items.id", "orders", false), ("items.id", "items", false), ("id", "id", true)]);
        assert!(!compile("a[0].b")[0].plain);
        assert_eq!(compile("")[0], Step { literal: String::new(), key: String::new(), plain: true, last: true });
    }

    #[test]
    fn values_are_found_through_lists_and_objects() {
        let rows = bson!([
            { "customer_id": 1, "orders": [{ "product_id": 10 }, { "product_id": 11 }], "tags": ["a", "b"] },
            { "customer_id": 2, "orders": [{ "product_id": 10 }], "tags": ["b"], "a.b": 7 },
            { "customer_id": null, "orders": null },
            null,
            5,
        ]);
        assert_eq!(at(&rows, "customer_id"), [bson!(1), bson!(2)]);
        assert_eq!(at(&rows, "orders.product_id"), [bson!(10), bson!(11)]);
        assert_eq!(at(&rows, "orders.$.product_id"), [bson!(10), bson!(11)]);
        assert_eq!(at(&rows, "tags"), [bson!("a"), bson!("b")]);
        assert_eq!(at(&rows, "a.b"), [bson!(7)]);
        assert_eq!(at(&rows, "orders[0].product_id"), [bson!(10)]);
        assert!(at(&rows, "nope.x").is_empty());

        let row = bson!({ "a": { "b": { "c": 1 } } });
        assert_eq!(at(&row, "a.b.c"), [bson!(1)]);
        assert_eq!(at(&row, "a.b"), [bson!({ "c": 1 })]);
    }

    #[test]
    fn a_schema_is_read_like_rows_are() {
        let properties =
            bson!({ "colors": ["string"], "sizes": ["number"], "name": "string", "orders": [{ "qty": "number" }] });
        assert_eq!(at(&properties, "orders.qty"), [bson!("number")]);
        assert_eq!(at(&properties, "colors"), [bson!("string")]);
        // As the Node.js backend has it : the position of an item reads a letter of the name of the type.
        assert_eq!(at(&properties, "colors.2"), [bson!("r")]);
        assert!(at(&properties, "colors.9").is_empty());
    }

    #[test]
    fn each_value_is_found_once() {
        let id = ObjectId::parse_str("60ae24c8c37cd955cc144162").expect("an id");
        let rows = bson!([
            { "id": id }, { "id": "60ae24c8c37cd955cc144162" }, { "id": 1 }, { "id": 1.0 }, { "id": "1" },
            { "id": "" }, { "id": true }, { "id": { "a": 1 } }, { "id": { "a": 1 } },
        ]);
        assert_eq!(
            at(&rows, "id"),
            [bson!(id), bson!(1), bson!("1"), bson!(true), bson!({ "a": 1 }), bson!({ "a": 1 })]
        );
    }

    #[test]
    fn rows_are_put_where_their_ids_are() {
        let customers = vec![bson!({ "id": 1, "name": "one" }), bson!({ "id": 2, "name": "two" })];
        let targets = || Targets::index(customers.clone(), "id", false);
        let mut rows = bson!([
            { "customer_id": 1, "nested": { "customer_id": "2" } },
            { "customer_id": [2, 9, 1] },
            { "customer_id": 9 },
            { "customer_id": null },
        ]);
        fill(&mut rows, "customer_id", targets(), 0.0, 0.0);
        fill(&mut rows, "nested.customer_id", targets(), 0.0, 0.0);
        assert_eq!(
            rows,
            bson!([
                { "customer_id": { "id": 1, "name": "one" }, "nested": { "customer_id": { "id": 2, "name": "two" } } },
                { "customer_id": [{ "id": 2, "name": "two" }, { "id": 1, "name": "one" }] },
                { "customer_id": 9 },
                { "customer_id": null },
            ])
        );
    }

    #[test]
    fn many_rows_of_an_id_are_a_list_which_can_be_cut() {
        let orders = vec![
            bson!({ "customer": 1, "n": 1 }),
            bson!({ "customer": 1, "n": 2 }),
            bson!({ "customer": 1, "n": 3 }),
            bson!({ "customer": 2, "n": 4 }),
        ];
        let targets = || Targets::index(orders.clone(), "customer", true);
        let mut rows = bson!([{ "id": 1 }, { "id": 2 }, { "id": 3 }]);
        fill(&mut rows, "id", targets(), 1.0, 1.0);
        assert_eq!(rows, bson!([{ "id": [{ "customer": 1, "n": 2 }] }, { "id": [] }, { "id": 3 }]));

        let mut rows = bson!([{ "id": 1 }]);
        fill(&mut rows, "id", targets(), 0.0, 2.0);
        assert_eq!(rows, bson!([{ "id": [{ "customer": 1, "n": 1 }, { "customer": 1, "n": 2 }] }]));
        let mut rows = bson!([{ "id": 1 }]);
        fill(&mut rows, "id", targets(), 2.0, 0.0);
        assert_eq!(rows, bson!([{ "id": [{ "customer": 1, "n": 3 }] }]));
    }

    #[test]
    fn ids_of_mongodb_and_their_text_are_one_key() {
        let id = ObjectId::parse_str("60ae24c8c37cd955cc144162").expect("an id");
        let targets = Targets::index(vec![bson!({ "_id": id, "name": "x" })], "_id", false);
        let mut row = bson!({ "ref": "60ae24c8c37cd955cc144162" });
        fill(&mut row, "ref", targets, 0.0, 0.0);
        assert_eq!(row, bson!({ "ref": { "_id": id, "name": "x" } }));
        // And the other way round : an id of MongoDB finds the row whose key is its text.
        let targets = Targets::index(vec![bson!({ "code": "60ae24c8c37cd955cc144162" })], "code", false);
        let mut row = bson!({ "ref": id });
        fill(&mut row, "ref", targets, 0.0, 0.0);
        assert_eq!(row, bson!({ "ref": { "code": "60ae24c8c37cd955cc144162" } }));
    }

    #[test]
    fn ids_inside_lists_of_objects_are_replaced_in_each_object() {
        let products = vec![bson!({ "id": 10, "name": "pen" }), bson!({ "id": 11, "name": "ink" })];
        let targets = Targets::index(products, "id", false);
        let mut rows = bson!([
            { "lines": [{ "product_id": 10, "qty": 1 }, { "product_id": 11, "qty": 2 }, { "product_id": 12 }] },
            { "lines": [] },
            { "lines": null },
        ]);
        assert_eq!(at(&rows, "lines.product_id"), [bson!(10), bson!(11), bson!(12)]);
        fill(&mut rows, "lines.product_id", targets, 0.0, 0.0);
        assert_eq!(
            rows,
            bson!([
                { "lines": [
                    { "product_id": { "id": 10, "name": "pen" }, "qty": 1 },
                    { "product_id": { "id": 11, "name": "ink" }, "qty": 2 },
                    { "product_id": 12 },
                ] },
                { "lines": [] },
                { "lines": null },
            ])
        );
    }

    #[test]
    fn a_list_of_ids_which_finds_nothing_stays_as_it_is() {
        let targets = || Targets::index(vec![bson!({ "id": 1 })], "id", false);
        let mut row = bson!({ "refs": [7, 8], "empty": [] });
        fill(&mut row, "refs", targets(), 0.0, 0.0);
        fill(&mut row, "empty", targets(), 0.0, 0.0);
        assert_eq!(row, bson!({ "refs": [7, 8], "empty": [] }));
        // Many rows of ids in a list : a list of the lists of each id.
        let targets = Targets::index(vec![bson!({ "c": 1, "n": 1 }), bson!({ "c": 2, "n": 2 })], "c", true);
        let mut row = bson!({ "refs": [2, 1, 3] });
        fill(&mut row, "refs", targets, 0.0, 0.0);
        assert_eq!(row, bson!({ "refs": [[{ "c": 2, "n": 2 }], [{ "c": 1, "n": 1 }]] }));
    }

    #[test]
    fn nothing_is_filled_without_data_or_a_path() {
        let targets = || Targets::index(vec![bson!({ "id": 1 })], "id", false);
        for mut nothing in [Bson::Null, Bson::Undefined, bson!(""), bson!(0)] {
            let before = nothing.clone();
            fill(&mut nothing, "id", targets(), 0.0, 0.0);
            assert_eq!(nothing, before);
        }
        let mut row = bson!({ "id": 1, "a": { "id": 1 } });
        fill(&mut row, "", targets(), 0.0, 0.0);
        // `a.` names nothing after `a`.
        fill(&mut row, "a.", targets(), 0.0, 0.0);
        assert_eq!(row, bson!({ "id": 1, "a": { "id": 1 } }));
    }

    #[test]
    fn a_key_with_brackets_is_a_path_of_its_own() {
        let targets = || Targets::index(vec![bson!({ "id": 1, "name": "one" })], "id", false);
        // A list at such a path has its ids replaced, a single id is left : it is looked up as the name it is.
        let mut row = bson!({ "a": [[1], 1], "b": [{ "ids": 1 }] });
        fill(&mut row, "a[0]", targets(), 0.0, 0.0);
        fill(&mut row, "a[1]", targets(), 0.0, 0.0);
        // On the way to a plain last key it leads where it says.
        fill(&mut row, "b[0].ids", targets(), 0.0, 0.0);
        assert_eq!(
            row,
            bson!({ "a": [[{ "id": 1, "name": "one" }], 1], "b": [{ "ids": { "id": 1, "name": "one" } }] })
        );
        // A position on the way of a plain path is an item of a list.
        let mut rows = bson!([[{ "id": 1 }], { "x": 1 }]);
        fill(&mut rows, "0.id", targets(), 0.0, 0.0);
        assert_eq!(rows, bson!([[{ "id": { "id": 1, "name": "one" } }], { "x": 1 }]));
    }

    #[test]
    fn the_key_of_a_row_can_be_a_path_and_the_last_row_of_a_key_wins() {
        let rows = vec![
            bson!({ "of": { "id": 1 }, "n": 1 }),
            bson!({ "of": { "id": 1 }, "n": 2 }),
            bson!({ "of.id": 2, "n": 3 }),
        ];
        let mut targets = Targets::index(rows, "of.id", false);
        assert_eq!(of(&mut targets, &bson!(1), 0.0, 0.0), Some(bson!({ "of": { "id": 1 }, "n": 2 })));
        // A key which is a name of its own comes first.
        assert_eq!(of(&mut targets, &bson!("2"), 0.0, 0.0), Some(bson!({ "of.id": 2, "n": 3 })));
        assert_eq!(of(&mut targets, &bson!(3), 0.0, 0.0), None);
        // A row without the key is filed under `undefined`.
        let mut targets = Targets::index(vec![bson!({ "n": 1 })], "id", false);
        assert_eq!(of(&mut targets, &Bson::Undefined, 0.0, 0.0), Some(bson!({ "n": 1 })));
    }

    #[test]
    fn two_moments_of_one_second_are_one_key() {
        let at = |millis: i64| Bson::DateTime(bson::DateTime::from_millis(millis));
        assert_eq!(key_of(&at(1_700_000_000_100)), key_of(&at(1_700_000_000_900)));
        assert_ne!(key_of(&at(1_700_000_000_900)), key_of(&at(1_700_000_001_000)));
        assert_eq!(key_of(&bson!(5)), key_of(&bson!(5.0)));
        assert_eq!(key_of(&bson!(5)), key_of(&bson!("5")));
    }

    #[test]
    fn rows_are_cut_as_a_list_of_javascript_is() {
        let rows = [bson!(1), bson!(2), bson!(3), bson!(4)];
        let slice = |start: f64, end: Option<f64>| &rows[slice(rows.len(), start, end)];
        assert_eq!(slice(1.0, Some(3.0)), [bson!(2), bson!(3)]);
        assert_eq!(slice(-2.0, None), [bson!(3), bson!(4)]);
        assert_eq!(slice(0.0, Some(-1.0)), [bson!(1), bson!(2), bson!(3)]);
        assert_eq!(slice(1.7, Some(2.2)), [bson!(2)]);
        assert_eq!(slice(f64::NAN, Some(1.0)), [bson!(1)]);
        assert!(slice(3.0, Some(1.0)).is_empty());
        assert!(slice(9.0, None).is_empty());
        assert_eq!(slice(-9.0, Some(9.0)).len(), 4);
        // A negative `skip` or `limit` cuts from the end, as `slice` does.
        let mut targets = Targets::index(rows.iter().map(|n| bson!({ "c": 1, "n": n.clone() })).collect(), "c", true);
        assert_eq!(of(&mut targets, &bson!(1), -1.0, 0.0), Some(bson!([{ "c": 1, "n": 4 }])));
        assert_eq!(of(&mut targets, &bson!(1), 0.0, -3.0), Some(bson!([{ "c": 1, "n": 1 }])));
    }

    /// The row a place before the last one of its key gets.
    fn of(targets: &mut Targets, id: &Bson, skip: f64, limit: f64) -> Option<Bson> {
        targets.take(&key_of(id), false, skip, limit)
    }

    #[test]
    fn the_last_place_of_a_key_takes_its_rows_and_the_places_before_it_a_copy() {
        let keys = ["a", "b", "a", "c", "b"].map(String::from).to_vec();
        let lasts: Vec<bool> = with_last_uses(keys).map(|(_, last)| last).collect();
        assert_eq!(lasts, [false, false, true, true, true]);

        let mut targets = Targets::index(vec![bson!({ "id": 1, "n": 1 })], "id", false);
        assert_eq!(targets.take("1", false, 0.0, 0.0), Some(bson!({ "id": 1, "n": 1 })));
        assert_eq!(targets.take("1", true, 0.0, 0.0), Some(bson!({ "id": 1, "n": 1 })));
        assert_eq!(targets.take("1", true, 0.0, 0.0), None, "taken");
        // A taken list is cut as a copy is.
        let rows = (1..=4).map(|n| bson!({ "c": 1, "n": n })).collect::<Vec<_>>();
        for (skip, limit) in [(0.0, 0.0), (1.0, 2.0), (-1.0, 0.0), (0.0, -3.0), (2.0, 0.0), (9.0, 1.0)] {
            let mut targets = Targets::index(rows.clone(), "c", true);
            let copy = targets.take("1", false, skip, limit);
            assert_eq!(targets.take("1", true, skip, limit), copy, "skip {skip} limit {limit}");
        }

        // Every place of an id is filled, the same row in each, rows of other ids too : rows found by the last place
        // of their key, and rows so widely shared that each place gets a copy.
        let customers = vec![bson!({ "id": 1, "name": "one" }), bson!({ "id": 2, "name": "two" })];
        let targets = || Targets::index(customers.clone(), "id", false);
        let (one, two) = (bson!({ "id": 1, "name": "one" }), bson!({ "id": 2, "name": "two" }));
        let mut rows = bson!([{ "c": 1 }, { "c": [2, 1] }, { "c": 2 }, { "c": 3 }]);
        assert!(!targets().widely_shared(4));
        fill(&mut rows, "c", targets(), 0.0, 0.0);
        assert_eq!(
            rows,
            bson!([{ "c": one.clone() }, { "c": [two.clone(), one.clone()] }, { "c": two.clone() }, { "c": 3 }])
        );
        let mut rows = bson!([{ "c": 1 }, { "c": [2, 1] }, { "c": 2 }, { "c": 3 }, { "c": 1 }]);
        assert!(targets().widely_shared(5));
        fill(&mut rows, "c", targets(), 0.0, 0.0);
        assert_eq!(
            rows,
            bson!([{ "c": one.clone() }, { "c": [two.clone(), one.clone()] }, { "c": two }, { "c": 3 }, { "c": one }])
        );
        let orders = vec![bson!({ "c": 1, "n": 1 }), bson!({ "c": 1, "n": 2 }), bson!({ "c": 2, "n": 3 })];
        let mut rows = bson!([{ "id": 1 }, { "id": 2 }, { "id": 1 }]);
        fill(&mut rows, "id", Targets::index(orders, "c", true), 0.0, 0.0);
        let (one, two) = (bson!([{ "c": 1, "n": 1 }, { "c": 1, "n": 2 }]), bson!([{ "c": 2, "n": 3 }]));
        assert_eq!(rows, bson!([{ "id": one.clone() }, { "id": two }, { "id": one }]));
    }

    #[test]
    fn a_single_row_is_walked_like_a_list_of_one() {
        let row = bson!({ "customer_id": [1, 2, 1], "nested": { "ids": [3] } });
        assert_eq!(at(&row, "customer_id"), [bson!(1), bson!(2)]);
        assert_eq!(at(&row, "nested.ids"), [bson!(3)]);
        assert!(at(&Bson::Null, "customer_id").is_empty());
        assert!(at(&bson!(5), "customer_id").is_empty());
        assert_eq!(documents(vec![bson!({ "a": 1 }), bson!(2), Bson::Null]), [doc! { "a": 1 }]);
    }
}
