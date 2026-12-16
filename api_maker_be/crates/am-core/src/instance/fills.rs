//! The places `deep` put rows of other tables in, for answers written as YAML. In the Node.js backend a row which
//! is put in several places is one object of JavaScript, and `yaml` writes such an object once and refers to it
//! elsewhere (`&a1`, `*a1`). This backend copies the row to each place : what is noted here tells which copies
//! are one object there.

use am_value::yaml::Step;
use bson::Bson;

use super::shape::Case;

/// How the rows put in a place were looked up (`FillObjectInPath`, `implementDeepForVirtualField`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// One row by id (`keyBy`) : a row is one object wherever its id is.
    One,
    /// All rows of an id (`groupBy`) : their list is one object wherever the id is.
    All,
    /// Some of the rows of an id (`skip`, `limit`) : a list is made for each place, the rows in it are shared.
    Some,
}

impl How {
    /// How an item of `deep` puts its rows, from what it asks for.
    #[must_use]
    pub fn of(multiple: bool, skip: f64, limit: f64) -> Self {
        if !multiple {
            Self::One
        } else if skip == 0.0 && limit == 0.0 {
            Self::All
        } else {
            Self::Some
        }
    }
}

#[derive(Debug, Clone)]
struct Filled {
    /// The keys of the place, from a row of the answer.
    keys: Vec<String>,
    /// The item of `deep` which filled it : the rows of two items are never the same objects.
    item: usize,
    how: How,
    /// For a virtual field, how many rows of the answer its rows are read for at a time : rows read by two
    /// queries are not the same objects.
    chunk: Option<usize>,
}

/// The places filled for an answer.
#[derive(Debug, Clone, Default)]
pub struct Fills {
    filled: Vec<Filled>,
    items: usize,
}

impl Fills {
    /// Notes that an item of `deep` put rows at the place `keys` lead to.
    pub fn note(&mut self, keys: &[&str], how: How, chunk: Option<usize>) {
        self.items += 1;
        // A path through brackets does not lead where its keys do : the rows there are written in full.
        if keys.is_empty() || keys.iter().any(|key| key.is_empty() || key.contains('[')) {
            return;
        }
        let keys = keys.iter().map(|key| (*key).to_owned()).collect();
        self.filled.push(Filled { keys, item: self.items, how, chunk });
    }

    /// Whether nothing was filled.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.filled.is_empty()
    }

    /// Forgets the places : the rows of the answer were made anew.
    pub fn clear(&mut self) {
        self.filled.clear();
    }

    /// The keys of the places in the case the names of the answer were changed to (`ChangeResponseCase` renames
    /// the keys of the objects where they are).
    pub fn in_case(&mut self, case: Case) {
        for filled in &mut self.filled {
            for key in &mut filled.keys {
                *key = case.of(key);
            }
        }
    }

    /// The name of the object of JavaScript an object or a list of the data of an answer is, when it may be at
    /// other places too. `steps` lead to it from the data.
    #[must_use]
    pub fn identity(&self, steps: &[Step<'_>], value: &Bson) -> Option<String> {
        // The keys on the way, and the positions in lists after the last of them.
        let mut keys: Vec<&str> = Vec::with_capacity(steps.len());
        let mut after: Vec<usize> = Vec::new();
        for step in steps {
            match step {
                Step::Key(key) => {
                    keys.push(key);
                    after.clear();
                }
                Step::Position(position) => after.push(*position),
            }
        }
        let filled =
            self.filled.iter().find(|filled| filled.keys.iter().map(String::as_str).eq(keys.iter().copied()))?;
        let depth = after.len();
        let shared = match (filled.how, value) {
            // The row, or one of the list made for a list of ids.
            (How::One, Bson::Document(_)) => depth <= 1,
            // The rows of an id, alone or in the list made for a list of ids. That list is a list of lists.
            (How::All, Bson::Array(rows)) => {
                depth <= 1 && !rows.is_empty() && rows.iter().all(|row| matches!(row, Bson::Document(_)))
            }
            // A row of the list made for an id, alone or in the list made for a list of ids.
            (How::Some, Bson::Document(_)) => (1..=2).contains(&depth),
            _ => false,
        };
        if !shared {
            return None;
        }
        // The row of the answer the place is in decides the query of a virtual field.
        let row = match steps.first() {
            Some(Step::Position(row)) => *row,
            _ => 0,
        };
        let chunk = filled.chunk.map_or(0, |size| row / size.max(1));
        // The rows of an id are the same objects at the same position of the lists made for it.
        let position = if filled.how == How::Some { after.last().copied().unwrap_or(0) } else { 0 };
        Some(format!("{}/{chunk}/{position}/{}", filled.item, am_value::json::to_string(value)))
    }
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    fn named(fills: &Fills, data: &Bson) -> String {
        am_value::yaml::write_with_shared(data, &|steps: &[Step<'_>], value: &Bson| fills.identity(steps, value))
            .unwrap_or_else(|_| panic!("written"))
    }

    #[test]
    fn rows_of_one_item_are_named_and_rows_of_two_items_are_not() {
        let address = bson!({ "id": 5, "city": "A" });
        let data = bson!([
            { "id": 1, "billing": address.clone(), "shipping": address.clone() },
            { "id": 2, "billing": address, "shipping": { "id": 6, "city": "B" } },
        ]);
        let mut fills = Fills::default();
        fills.note(&["billing"], How::One, None);
        fills.note(&["shipping"], How::One, None);
        assert_eq!(
            named(&fills, &data),
            "- id: 1\n  billing: &a1\n    id: 5\n    city: A\n  shipping:\n    id: 5\n    city: A\n- id: 2\n  billing: *a1\n  shipping:\n    id: 6\n    city: B\n"
        );
    }

    #[test]
    fn lists_of_rows_are_named_as_their_kind_of_lookup_has_them() {
        let orders = bson!([{ "id": 10, "customer": 1 }, { "id": 11, "customer": 1 }]);
        let data = bson!([{ "id": 1, "orders": orders.clone() }, { "id": 1, "orders": orders }]);
        // All the rows of an id : the list is one object.
        let mut fills = Fills::default();
        fills.note(&["orders"], How::All, None);
        assert_eq!(
            named(&fills, &data),
            "- id: 1\n  orders: &a1\n    - id: 10\n      customer: 1\n    - id: 11\n      customer: 1\n- id: 1\n  orders: *a1\n"
        );
        // Some of them : a list for each place, the same rows in it.
        let mut fills = Fills::default();
        fills.note(&["orders"], How::Some, None);
        assert_eq!(
            named(&fills, &data),
            "- id: 1\n  orders:\n    - &a1\n      id: 10\n      customer: 1\n    - &a2\n      id: 11\n      customer: 1\n- id: 1\n  orders:\n    - *a1\n    - *a2\n"
        );
    }

    #[test]
    fn rows_of_a_virtual_field_are_shared_inside_a_chunk_only() {
        let orders = bson!([{ "id": 10 }]);
        let data = bson!([{ "orders": orders.clone() }, { "orders": orders.clone() }, { "orders": orders }]);
        let mut fills = Fills::default();
        fills.note(&["orders"], How::All, Some(2));
        let written = named(&fills, &data);
        assert_eq!(written.matches("&a1").count() + written.matches("*a1").count(), 2);
        assert!(!written.contains("a2"));
    }

    #[test]
    fn how_rows_are_put_follows_what_the_item_asks_for() {
        assert_eq!(How::of(false, 0.0, 0.0), How::One);
        // `skip` and `limit` cut the rows of an id only.
        assert_eq!(How::of(false, 3.0, 4.0), How::One);
        assert_eq!(How::of(true, 0.0, 0.0), How::All);
        assert_eq!(How::of(true, 1.0, 0.0), How::Some);
        assert_eq!(How::of(true, 0.0, 2.0), How::Some);
    }

    #[test]
    fn an_item_without_a_place_still_counts_and_forgotten_places_name_nothing() {
        let mut fills = Fills::default();
        assert!(fills.is_empty());
        fills.note(&[], How::One, None);
        fills.note(&["a", ""], How::One, None);
        assert!(fills.is_empty());
        fills.note(&["customer_id"], How::One, None);
        assert_eq!(fills.filled[0].item, 3, "the items before it count");
        let row = bson!({ "id": 1 });
        assert!(fills.identity(&[Step::Position(0), Step::Key("customer_id")], &row).is_some());
        fills.clear();
        assert!(fills.is_empty());
        assert!(fills.identity(&[Step::Position(0), Step::Key("customer_id")], &row).is_none());
    }

    #[test]
    fn only_rows_and_lists_of_rows_at_their_depth_are_shared() {
        let mut fills = Fills::default();
        fills.note(&["customer_id"], How::One, None);
        fills.note(&["orders"], How::All, None);
        fills.note(&["lines"], How::Some, None);
        let at = |key: &'static str, positions: &[usize]| {
            let mut steps = vec![Step::Position(0), Step::Key(key)];
            steps.extend(positions.iter().map(|position| Step::Position(*position)));
            steps
        };
        let row = bson!({ "id": 1 });
        // A row in its place, or in the list made for a list of ids ; not deeper.
        assert!(fills.identity(&at("customer_id", &[]), &row).is_some());
        assert!(fills.identity(&at("customer_id", &[1]), &row).is_some());
        assert!(fills.identity(&at("customer_id", &[1, 0]), &row).is_none());
        assert!(fills.identity(&at("customer_id", &[]), &bson!(5)).is_none());
        // The rows of an id : a list of rows, never an empty one or one of other values.
        assert!(fills.identity(&at("orders", &[]), &bson!([{ "id": 1 }])).is_some());
        assert!(fills.identity(&at("orders", &[]), &bson!([])).is_none());
        assert!(fills.identity(&at("orders", &[]), &bson!([1])).is_none());
        // Some of the rows of an id : each row of the list made for its place.
        assert!(fills.identity(&at("lines", &[0]), &row).is_some());
        assert!(fills.identity(&at("lines", &[]), &row).is_none());
        assert_ne!(fills.identity(&at("lines", &[0]), &row), fills.identity(&at("lines", &[1]), &row));
        // A place no item filled.
        assert!(fills.identity(&at("other", &[]), &row).is_none());
    }

    #[test]
    fn places_follow_the_case_of_the_answer_and_brackets_are_left_out() {
        let mut fills = Fills::default();
        fills.note(&["shipping_id"], How::One, None);
        fills.note(&["a[0]", "b"], How::One, None);
        fills.in_case(Case::Camel);
        let row = bson!({ "id": 1 });
        assert!(fills.identity(&[Step::Position(0), Step::Key("shippingId")], &row).is_some());
        assert!(fills.identity(&[Step::Position(0), Step::Key("shipping_id")], &row).is_none());
        assert_eq!(fills.filled.len(), 1);
        assert_eq!(fills.filled[0].item, 1);
    }
}
