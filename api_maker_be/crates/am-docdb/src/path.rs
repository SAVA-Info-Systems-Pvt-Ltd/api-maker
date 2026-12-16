//! The values a dotted path reaches in a document.
//!
//! A query walks a path as MongoDB's `BSONElementIterator` does :
//!
//! - documents are entered field by field ;
//! - a list met before the end of the path is walked : the rest of the path is followed in each of its documents,
//!   and a part which is a number (`a.0.b`) also takes the element at that place ;
//! - a list at the end of the path gives each of its elements, then itself (`{ a: [1, 2] }` matches `{ a: 1 }` and
//!   `{ a: [1, 2] }`), unless the operator wants the list alone (`$size`, `$elemMatch`) ;
//! - a field which is not there gives "missing" once, which `null` matches ; a path through a value which is no
//!   document gives "missing" too, but a path through a list gives nothing for its elements which are not
//!   documents.
//!
//! An expression of a pipeline reads a path another way ([`get_expression_path`]) : through a list, the values of
//! the rest of the path in its documents, as a list.

use bson::{Bson, Document};

/// One value a path reaches : `None` for a missing field.
pub type Reached<'a> = Option<&'a Bson>;

/// Whether the elements of a list at the end of the path are given one by one (and then the list itself), or the
/// list alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaf {
    /// The elements one by one, then the list : equality, comparisons, `$in`, `$type`, `$regex`…
    Expand,
    /// The list alone : `$size`, `$elemMatch`, `$all` with `$elemMatch`.
    Whole,
    /// The elements alone, and `undefined` for an empty list : what a sort and the keys of an index take.
    Elements,
}

/// What an empty list at the end of a path stands for in a sort or a key of an index.
pub static EMPTY_LIST: Bson = Bson::Undefined;

/// Splits a dotted path into its parts.
#[must_use]
pub fn parts(path: &str) -> Vec<&str> {
    path.split('.').collect()
}

/// Every value a path reaches in a document, as a query sees them. A missing field is `None`.
pub fn walk<'a>(document: &'a Document, parts: &[&str], leaf: Leaf, out: &mut Vec<Reached<'a>>) {
    walk_document(document, parts, leaf, out);
}

/// The values of `parts` in `document` : `getFieldDottedOrArray`, then the walk of the first list it stops on.
fn walk_document<'a>(document: &'a Document, parts: &[&str], leaf: Leaf, out: &mut Vec<Reached<'a>>) {
    let mut current = document;
    let mut at = 0;
    loop {
        let Some(name) = parts.get(at) else {
            // An empty path names nothing.
            out.push(None);
            return;
        };
        match current.get(*name) {
            None => {
                out.push(None);
                return;
            }
            Some(Bson::Document(inner)) => {
                if at + 1 == parts.len() {
                    out.push(current.get(*name));
                    return;
                }
                current = inner;
                at += 1;
            }
            Some(list @ Bson::Array(items)) => {
                let rest = &parts[at + 1..];
                if rest.is_empty() {
                    match leaf {
                        Leaf::Expand => {
                            out.extend(items.iter().map(Some));
                            out.push(Some(list));
                        }
                        Leaf::Whole => out.push(Some(list)),
                        Leaf::Elements => {
                            if items.is_empty() {
                                out.push(Some(&EMPTY_LIST));
                            }
                            out.extend(items.iter().map(Some));
                        }
                    }
                    return;
                }
                walk_list(items, rest, leaf, out);
                return;
            }
            Some(other) => {
                // A value which is no document can not be entered : the rest of the path is missing.
                out.push(if at + 1 == parts.len() { Some(other) } else { None });
                return;
            }
        }
    }
}

/// The values of the rest of a path in the elements of a list (`rest` is not empty).
fn walk_list<'a>(items: &'a [Bson], rest: &[&str], leaf: Leaf, out: &mut Vec<Reached<'a>>) {
    let offset = rest.first().filter(|part| is_all_digits(part));
    for (index, item) in items.iter().enumerate() {
        let at_offset = offset.is_some_and(|offset| *offset == index.to_string());
        match item {
            Bson::Document(inner) => {
                walk_document(inner, rest, leaf, out);
                if at_offset {
                    if rest.len() == 1 {
                        out.push(Some(item));
                    } else {
                        walk_document(inner, &rest[1..], leaf, out);
                    }
                }
            }
            _ if at_offset => {
                if rest.len() == 1 {
                    out.push(Some(item));
                } else if let Bson::Array(nested) = item {
                    walk_list(nested, &rest[1..], leaf, out);
                }
            }
            _ => {}
        }
    }
}

/// Whether a part of a path is made of digits only (a place in a list).
#[must_use]
pub fn is_all_digits(part: &str) -> bool {
    !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())
}

/// The value of a path as an expression of a pipeline reads it (`"$a.b"`) : through a list, the values of the rest
/// of the path in its documents, as a list (elements which are no document, or where the rest is missing, are left
/// out). `None` when the path is missing.
#[must_use]
pub fn get_expression_path(value: &Bson, parts: &[&str]) -> Option<Bson> {
    let Some((first, rest)) = parts.split_first() else { return Some(value.clone()) };
    match value {
        Bson::Document(document) => {
            let inner = document.get(*first)?;
            get_expression_path(inner, rest)
        }
        Bson::Array(items) => {
            // Each document of the list gives what the whole path gives in it ; lists in the list are not entered
            // (`ExpressionFieldPath::evaluatePathArray`).
            let found: Vec<Bson> = items
                .iter()
                .filter_map(|item| match item {
                    Bson::Document(_) => get_expression_path(item, parts),
                    _ => None,
                })
                .collect();
            Some(Bson::Array(found))
        }
        _ => None,
    }
}

/// The value of a dotted path through documents only (no list is walked) : what an update reads, and the fields
/// of `_id` and of the equalities of an upsert.
#[must_use]
pub fn get_plain<'a>(document: &'a Document, path: &str) -> Option<&'a Bson> {
    let mut parts = path.split('.');
    let first = parts.next()?;
    let mut current = document.get(first)?;
    for part in parts {
        current = match current {
            Bson::Document(inner) => inner.get(part)?,
            Bson::Array(items) => {
                if !is_all_digits(part) {
                    return None;
                }
                items.get(part.parse::<usize>().ok()?)?
            }
            _ => return None,
        };
    }
    Some(current)
}

#[cfg(test)]
#[allow(clippy::needless_pass_by_value, clippy::redundant_clone)]
mod tests {
    use bson::{bson, doc};

    use super::*;

    fn reached(document: &Document, path: &str, leaf: Leaf) -> Vec<Option<Bson>> {
        let mut out = Vec::new();
        walk(document, &parts(path), leaf, &mut out);
        out.into_iter().map(|value| value.cloned()).collect()
    }

    #[test]
    fn a_field_its_list_and_its_missing() {
        assert_eq!(reached(&doc! { "a": 1 }, "a", Leaf::Expand), vec![Some(bson!(1))]);
        assert_eq!(reached(&doc! { "b": 1 }, "a", Leaf::Expand), vec![None]);
        assert_eq!(
            reached(&doc! { "a": [1, [2]] }, "a", Leaf::Expand),
            vec![Some(bson!(1)), Some(bson!([2])), Some(bson!([1, [2]]))]
        );
        assert_eq!(reached(&doc! { "a": [1, 2] }, "a", Leaf::Whole), vec![Some(bson!([1, 2]))]);
        assert_eq!(reached(&doc! { "a": 1 }, "a.b", Leaf::Expand), vec![None]);
        assert_eq!(reached(&doc! { "a": { "b": 2 } }, "a.b", Leaf::Expand), vec![Some(bson!(2))]);
    }

    #[test]
    fn a_list_on_the_way_is_walked_in_its_documents() {
        let document = doc! { "a": [{ "b": 1 }, { "c": 2 }, 3, { "b": [4, 5] }] };
        assert_eq!(
            reached(&document, "a.b", Leaf::Expand),
            vec![Some(bson!(1)), None, Some(bson!(4)), Some(bson!(5)), Some(bson!([4, 5]))]
        );
        // Elements which are no document give nothing.
        assert!(reached(&doc! { "a": [1, 2] }, "a.b", Leaf::Expand).is_empty());
        assert!(reached(&doc! { "a": [] }, "a.b", Leaf::Expand).is_empty());
    }

    #[test]
    fn a_part_which_is_a_number_takes_the_element_at_that_place() {
        assert_eq!(reached(&doc! { "a": [7, 8] }, "a.1", Leaf::Expand), vec![Some(bson!(8))]);
        assert_eq!(reached(&doc! { "a": [[1, 2]] }, "a.0", Leaf::Expand), vec![Some(bson!([1, 2]))]);
        assert_eq!(reached(&doc! { "a": [[{ "b": 1 }]] }, "a.0.b", Leaf::Expand), vec![Some(bson!(1))]);
        // A document of the list is also asked for a field named "0".
        assert_eq!(reached(&doc! { "a": [{ "b": 1 }] }, "a.0.b", Leaf::Expand), vec![None, Some(bson!(1))]);
        assert!(reached(&doc! { "a": [7, 8] }, "a.5", Leaf::Expand).is_empty());
        assert!(reached(&doc! { "a": [7] }, "a.00", Leaf::Expand).is_empty());
    }

    #[test]
    fn an_expression_reads_a_path_through_lists_as_a_list() {
        let document = bson!({ "a": [{ "b": 1 }, { "c": 2 }, 3, { "b": [4] }, [{ "b": 5 }]] });
        assert_eq!(get_expression_path(&document, &["a", "b"]), Some(bson!([1, [4]])));
        assert_eq!(get_expression_path(&document, &["x"]), None);
        assert_eq!(get_expression_path(&bson!({ "a": 1 }), &["a", "b"]), None);
        assert_eq!(get_expression_path(&bson!({ "a": [] }), &["a", "b"]), Some(bson!([])));
    }

    #[test]
    fn a_plain_path_goes_through_documents_and_places() {
        let document = doc! { "a": { "b": [10, { "c": 3 }] } };
        assert_eq!(get_plain(&document, "a.b.0"), Some(&bson!(10)));
        assert_eq!(get_plain(&document, "a.b.1.c"), Some(&bson!(3)));
        assert_eq!(get_plain(&document, "a.b.c"), None);
        assert_eq!(get_plain(&document, "a.x"), None);
    }
}
