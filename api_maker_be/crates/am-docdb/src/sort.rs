//! The order of a sort (`{ a: 1, b: -1 }`), as MongoDB sorts.
//!
//! - Each key in turn ; values in MongoDB's order ([`crate::order`]).
//! - A field which is a list sorts by its smallest element going up, by its largest going down. An empty list is
//!   below `null` ; a missing field is `null`.
//! - Documents of equal keys keep the order they came in (the order of the collection).

use std::cmp::Ordering;

use bson::{Bson, Document};

use crate::order::compare;
use crate::{Error, Result};

/// A parsed sort.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sort {
    keys: Vec<Key>,
    natural: Option<bool>,
}

#[derive(Debug, Clone, PartialEq)]
struct Key {
    path: String,
    parts: Vec<String>,
    descending: bool,
}

impl Sort {
    /// Parses a sort. An empty one sorts nothing.
    ///
    /// # Errors
    ///
    /// A direction which is neither 1 nor -1 (15975) ; `$meta` (not run here) ; `$natural` with other keys.
    pub fn parse(spec: &Document) -> Result<Self> {
        let mut keys = Vec::with_capacity(spec.len());
        let mut natural = None;
        for (path, direction) in spec {
            if let Bson::Document(meta) = direction
                && meta.contains_key("$meta")
            {
                return Err(Error::unsupported("sort", format!("{{ {path}: {meta} }}")));
            }
            let descending = match crate::number::Number::of(direction).map(crate::number::Number::to_f64) {
                Some(1.0) => false,
                Some(-1.0) => true,
                _ => {
                    return Err(Error::location(
                        15975,
                        "$sort key ordering must be 1 (for ascending) or -1 (for descending)",
                    ));
                }
            };
            if path == "$natural" {
                natural = Some(!descending);
                continue;
            }
            if path.is_empty() || path.split('.').any(str::is_empty) {
                return Err(Error::location(40352, "FieldPath cannot be constructed with empty string"));
            }
            if path.starts_with('$') {
                return Err(Error::location(16410, "FieldPath field names may not start with '$'."));
            }
            keys.push(Key { path: path.clone(), parts: path.split('.').map(str::to_owned).collect(), descending });
        }
        if natural.is_some() && !keys.is_empty() {
            return Err(Error::bad_value("$natural can not be sorted with other keys"));
        }
        Ok(Self { keys, natural })
    }

    /// Whether the sort orders nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// `Some(true)` for `{ $natural: 1 }`, `Some(false)` for `{ $natural: -1 }`.
    #[must_use]
    pub fn natural(&self) -> Option<bool> {
        self.natural
    }

    /// The paths and whether each goes down.
    #[must_use]
    pub fn fields(&self) -> Vec<(&str, bool)> {
        self.keys.iter().map(|key| (key.path.as_str(), key.descending)).collect()
    }

    /// The values a document sorts by, one per key : of every key MongoDB's key generator gives the document for
    /// the fields of the sort (one per element of a list), the first in the order of the sort.
    ///
    /// # Errors
    ///
    /// Two keys of the sort through two different lists (2, `cannot sort with keys that are parallel arrays`).
    pub fn key_of(&self, document: &Document) -> Result<Vec<Bson>> {
        // `_id` is never a list in a stored document : MongoDB takes its value whole (a list in the `_id` of the
        // output of a `$group` sorts as a list).
        if self.keys.len() == 1 && self.keys[0].path == "_id" {
            return Ok(vec![document.get("_id").cloned().unwrap_or(Bson::Null)]);
        }
        let paths: Vec<&str> = self.keys.iter().map(|key| key.path.as_str()).collect();
        let keys = crate::keys::key_values(&paths, document, false).map_err(|error| match error.code() {
            Some(171) => Error::bad_value("cannot sort with keys that are parallel arrays"),
            _ => error,
        })?;
        let mut best: Option<Vec<Bson>> = None;
        for key in keys {
            if best.as_ref().is_none_or(|known| self.compare_keys(&key, known) == Ordering::Less) {
                best = Some(key);
            }
        }
        Ok(best.unwrap_or_else(|| vec![Bson::Null; self.keys.len()]))
    }

    /// The order of two keys made by [`Sort::key_of`].
    #[must_use]
    pub fn compare_keys(&self, left: &[Bson], right: &[Bson]) -> Ordering {
        for (key, (left, right)) in self.keys.iter().zip(left.iter().zip(right)) {
            let order = compare(left, right);
            let order = if key.descending { order.reverse() } else { order };
            if order != Ordering::Equal {
                return order;
            }
        }
        Ordering::Equal
    }

    /// The order of two documents (keys which can not be made compare equal).
    #[must_use]
    pub fn compare(&self, left: &Document, right: &Document) -> Ordering {
        match (self.key_of(left), self.key_of(right)) {
            (Ok(left), Ok(right)) => self.compare_keys(&left, &right),
            _ => Ordering::Equal,
        }
    }

    /// The order of two documents by the values of the paths through documents only (`getFieldDotted`), a missing
    /// one `null` : how `$push` with `$sort` orders the documents of a list.
    #[must_use]
    pub fn compare_plain(&self, left: &Document, right: &Document) -> Ordering {
        for key in &self.keys {
            let value =
                |document: &Document| crate::path::get_plain(document, &key.path).cloned().unwrap_or(Bson::Null);
            let order = compare(&value(left), &value(right));
            let order = if key.descending { order.reverse() } else { order };
            if order != Ordering::Equal {
                return order;
            }
        }
        Ordering::Equal
    }

    /// Sorts documents, keeping the order of those with equal keys.
    ///
    /// # Errors
    ///
    /// A document whose keys can not be made (parallel lists).
    pub fn sort(&self, documents: &mut Vec<Document>) -> Result<()> {
        if self.keys.is_empty() {
            return Ok(());
        }
        let mut keyed: Vec<(Vec<Bson>, Document)> = Vec::with_capacity(documents.len());
        for document in documents.drain(..) {
            keyed.push((self.key_of(&document)?, document));
        }
        keyed.sort_by(|(left, _), (right, _)| self.compare_keys(left, right));
        documents.extend(keyed.into_iter().map(|(_, document)| document));
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::needless_pass_by_value, clippy::redundant_clone)]
mod tests {
    use bson::doc;

    use super::*;

    fn sorted(spec: Document, documents: Vec<Document>) -> Vec<i32> {
        let sort = Sort::parse(&spec).expect("a sort");
        let mut documents = documents;
        sort.sort(&mut documents).expect("sorted");
        documents.iter().map(|document| document.get_i32("_id").expect("an id")).collect()
    }

    #[test]
    fn by_each_key_in_turn() {
        let documents = vec![
            doc! { "_id": 1, "a": 2, "b": 1 },
            doc! { "_id": 2, "a": 1, "b": 5 },
            doc! { "_id": 3, "a": 2, "b": 3 },
            doc! { "_id": 4, "a": 1, "b": 4 },
        ];
        assert_eq!(sorted(doc! { "a": 1, "b": -1 }, documents.clone()), vec![2, 4, 3, 1]);
        assert_eq!(sorted(doc! { "a": -1 }, documents), vec![1, 3, 2, 4], "equal keys keep their order");
    }

    #[test]
    fn lists_sort_by_their_smallest_or_largest_element() {
        let documents = vec![
            doc! { "_id": 1, "a": [5, 1] },
            doc! { "_id": 2, "a": 3 },
            doc! { "_id": 3, "a": [] },
            doc! { "_id": 4 },
            doc! { "_id": 5, "a": [2, 9] },
        ];
        assert_eq!(sorted(doc! { "a": 1 }, documents.clone()), vec![3, 4, 1, 5, 2]);
        assert_eq!(sorted(doc! { "a": -1 }, documents), vec![5, 1, 2, 4, 3]);
    }

    #[test]
    fn types_sort_in_mongodb_s_order() {
        let documents = vec![
            doc! { "_id": 1, "a": "x" },
            doc! { "_id": 2, "a": 10 },
            doc! { "_id": 3, "a": null },
            doc! { "_id": 4, "a": { "b": 1 } },
            doc! { "_id": 5, "a": true },
        ];
        assert_eq!(sorted(doc! { "a": 1 }, documents), vec![3, 2, 1, 4, 5]);
    }

    #[test]
    fn a_path_through_documents_of_a_list() {
        let documents = vec![
            doc! { "_id": 1, "a": [{ "b": 7 }, { "b": 2 }] },
            doc! { "_id": 2, "a": [{ "b": 3 }] },
            doc! { "_id": 3, "a": [{ "c": 1 }, { "b": 9 }] },
        ];
        assert_eq!(sorted(doc! { "a.b": 1 }, documents.clone()), vec![3, 1, 2], "a document without b is null");
        assert_eq!(sorted(doc! { "a.b": -1 }, documents), vec![3, 1, 2]);
    }

    #[test]
    fn what_is_refused() {
        assert_eq!(Sort::parse(&doc! { "a": 2 }).map_err(|error| error.code()).err(), Some(Some(15975)));
        assert!(matches!(Sort::parse(&doc! { "a": { "$meta": "textScore" } }), Err(Error::Unsupported { .. })));
        assert_eq!(Sort::parse(&doc! { "$natural": -1 }).expect("natural").natural(), Some(false));
        assert!(Sort::parse(&doc! {}).expect("empty").is_empty());
        assert!(!Sort::parse(&doc! { "a": 1.0 }).expect("one").is_empty());
    }
}
