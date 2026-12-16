//! Reading values the way JavaScript reads the properties of an object : `value[key]` and the keys of a value.
//!
//! A list has its positions and its `length`, and so has a text, whose positions are its UTF-16 units.

use std::borrow::Cow;

use bson::Bson;

/// `value[key]` for an own property. `None` is `undefined`.
#[must_use]
pub fn get<'a>(value: &'a Bson, key: &str) -> Option<Cow<'a, Bson>> {
    match value {
        Bson::Document(object) => object.get(key).map(Cow::Borrowed),
        Bson::Array(items) => {
            if key == "length" {
                return Some(Cow::Owned(length(items.len())));
            }
            items.get(index_of(key)?).map(Cow::Borrowed)
        }
        Bson::String(text) | Bson::Symbol(text) => {
            if key == "length" {
                return Some(Cow::Owned(length(text.encode_utf16().count())));
            }
            let unit = text.encode_utf16().nth(index_of(key)?)?;
            Some(Cow::Owned(Bson::String(String::from_utf16_lossy(&[unit]))))
        }
        _ => None,
    }
}

/// lodash `_.keys(value)` : the names of an object, the positions of a list or of a text. Anything else has none.
#[must_use]
pub fn keys(value: &Bson) -> Vec<String> {
    match value {
        Bson::Document(object) => object.keys().cloned().collect(),
        Bson::Array(items) => (0..items.len()).map(|index| index.to_string()).collect(),
        Bson::String(text) | Bson::Symbol(text) => {
            (0..text.encode_utf16().count()).map(|index| index.to_string()).collect()
        }
        _ => Vec::new(),
    }
}

/// An object with its keys in the order JavaScript lists them : the keys which are positions of a list (`0`, `1`,
/// ...) first, in ascending order, then the others as they were added.
#[must_use]
pub fn in_js_order(object: bson::Document) -> bson::Document {
    use crate::json::array_index;
    if !object.keys().any(|key| array_index(key).is_some()) {
        return object;
    }
    type Entries = Vec<(String, Bson)>;
    let (mut positions, others): (Entries, Entries) =
        object.into_iter().partition(|(key, _)| array_index(key).is_some());
    positions.sort_by_key(|(key, _)| array_index(key));
    positions.into_iter().chain(others).collect()
}

/// A key which is the position of an item : digits without a leading zero.
fn index_of(key: &str) -> Option<usize> {
    if key.is_empty() || (key.len() > 1 && key.starts_with('0')) || !key.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    key.parse().ok()
}

fn length(count: usize) -> Bson {
    i32::try_from(count).map_or_else(
        |_| {
            #[expect(clippy::cast_precision_loss, reason = "a JavaScript number is a double")]
            let count = count as f64;
            Bson::Double(count)
        },
        Bson::Int32,
    )
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    fn read(value: &Bson, key: &str) -> Option<Bson> {
        get(value, key).map(Cow::into_owned)
    }

    #[test]
    fn properties_are_read_as_javascript_reads_them() {
        let object = bson!({ "a": 1, "b.c": 2, "0": "zero" });
        assert_eq!(read(&object, "a"), Some(bson!(1)));
        assert_eq!(read(&object, "b.c"), Some(bson!(2)));
        assert_eq!(read(&object, "0"), Some(bson!("zero")));
        assert_eq!(read(&object, "x"), None);

        let list = bson!(["a", "b"]);
        assert_eq!(read(&list, "1"), Some(bson!("b")));
        assert_eq!(read(&list, "2"), None);
        assert_eq!(read(&list, "01"), None);
        assert_eq!(read(&list, "length"), Some(bson!(2)));

        let text = bson!("string");
        assert_eq!(read(&text, "2"), Some(bson!("r")));
        assert_eq!(read(&text, "9"), None);
        assert_eq!(read(&text, "length"), Some(bson!(6)));
        assert_eq!(read(&bson!(5), "a"), None);
        assert_eq!(read(&bson!(null), "a"), None);
    }

    #[test]
    fn keys_which_are_positions_come_first() {
        let object = bson::doc! { "b": 1, "10": 2, "a": 3, "2": 4, "01": 5 };
        let ordered: Vec<String> = in_js_order(object).keys().cloned().collect();
        assert_eq!(ordered, ["2", "10", "b", "a", "01"]);
        let object = bson::doc! { "b": 1, "a": 3 };
        assert_eq!(in_js_order(object.clone()), object);
    }

    #[test]
    fn keys_are_listed_as_lodash_lists_them() {
        assert_eq!(keys(&bson!({ "b": 1, "a": 2 })), ["b", "a"]);
        assert_eq!(keys(&bson!([5, 6])), ["0", "1"]);
        assert_eq!(keys(&bson!("ab")), ["0", "1"]);
        assert!(keys(&bson!(5)).is_empty());
        assert!(keys(&bson!(null)).is_empty());
        assert!(keys(&Bson::DateTime(bson::DateTime::from_millis(0))).is_empty());
    }
}
