//! Objects with their keys in order (`SortObjectByKeys`) : what the files of the repository of an account are written
//! from, and what tells two shapes of conditions apart ; names in the order `localeCompare` gives them.

use am_value::js::value::{is_empty, to_text};
use bson::{Bson, Document};

/// An object with its keys in order, and so the objects in it, lists sorted the way JavaScript sorts them, and,
/// with `replace`, every value replaced by it (`SortObjectByKeys` and `GetObjectWithoutValues`). A list stays a
/// list of what its items are, sorted, but with `replace` only the lists of `$or`, `$and`, `$nor` and `$not` do :
/// other lists are values. What is no object, or an empty one, is an empty object.
#[must_use]
pub fn sorted(value: &Bson, replace: Option<&Bson>) -> Bson {
    match value {
        Bson::Array(items) => Bson::Array(
            items
                .iter()
                .map(|item| if is_object(item) { sorted_object(item, replace) } else { item.clone() })
                .collect(),
        ),
        other => sorted_object(other, replace),
    }
}

/// `typeof value === 'object'` : `null` is one.
fn is_object(value: &Bson) -> bool {
    matches!(value, Bson::Document(_) | Bson::Array(_) | Bson::Null)
}

fn sorted_object(value: &Bson, replace: Option<&Bson>) -> Bson {
    let Bson::Document(object) = value else { return Bson::Document(Document::new()) };
    if object.is_empty() {
        return Bson::Document(Document::new());
    }
    let mut keys: Vec<&String> = object.keys().collect();
    keys.sort_by(|left, right| left.encode_utf16().cmp(right.encode_utf16()));
    let mut out = Document::new();
    for key in keys {
        let value = &object[key];
        let made = match value {
            Bson::Array(items) => {
                let logical = matches!(key.as_str(), "$or" | "$and" | "$nor" | "$not");
                match replace {
                    Some(replace) if !logical => replace.clone(),
                    _ => {
                        let mut items: Vec<Bson> = items
                            .iter()
                            .map(
                                |item| if is_filled_object(item) { sorted_object(item, replace) } else { item.clone() },
                            )
                            .collect();
                        js_sort(&mut items);
                        Bson::Array(items)
                    }
                }
            }
            inner if is_filled_object(inner) => sorted_object(inner, replace),
            other => replace.map_or_else(|| other.clone(), Clone::clone),
        };
        out.insert(key.clone(), made);
    }
    Bson::Document(out)
}

/// An object which holds something (`typeof value === 'object' && !isEmpty(value)`).
fn is_filled_object(value: &Bson) -> bool {
    matches!(value, Bson::Document(_) | Bson::Array(_)) && !is_empty(value)
}

/// `Array.prototype.sort` without a function : by what the items print as, in UTF-16 order, `undefined` last.
fn js_sort(items: &mut [Bson]) {
    items.sort_by(|left, right| match (left, right) {
        (Bson::Undefined, Bson::Undefined) => std::cmp::Ordering::Equal,
        (Bson::Undefined, _) => std::cmp::Ordering::Greater,
        (_, Bson::Undefined) => std::cmp::Ordering::Less,
        _ => to_text(left).encode_utf16().cmp(to_text(right).encode_utf16()),
    });
}

/// The punctuation and symbols of ASCII in the order ICU gives them for the root locale.
const ICU_PUNCTUATION: &str = "_-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";

/// `String.prototype.localeCompare` of names as ICU orders them for the root locale : letters without regard to
/// their case first, the case only to tell otherwise equal names apart (small letters first), and punctuation
/// (in the order of ICU : `_ - , ; : ! ? .` ... `| ~ $`) before digits and letters.
#[must_use]
pub fn locale_compare(left: &str, right: &str) -> std::cmp::Ordering {
    let primary = |text: &str| -> Vec<(u8, u32)> {
        text.chars()
            .map(|letter| {
                if letter.is_alphabetic() {
                    (3, letter.to_lowercase().next().map_or(u32::from(letter), u32::from))
                } else if letter.is_numeric() {
                    (2, u32::from(letter))
                } else if letter.is_whitespace() {
                    (0, u32::from(letter))
                } else {
                    let rank = ICU_PUNCTUATION
                        .chars()
                        .position(|known| known == letter)
                        .map_or(u32::from(letter) + 128, |at| u32::try_from(at).unwrap_or(0));
                    (1, rank)
                }
            })
            .collect()
    };
    primary(left).cmp(&primary(right)).then_with(|| {
        // Equal but for the case : the small letter comes first.
        let tertiary = |text: &str| text.chars().map(|letter| u8::from(letter.is_uppercase())).collect::<Vec<u8>>();
        tertiary(left).cmp(&tertiary(right))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bson::{bson, doc};

    #[test]
    fn keys_go_in_order_and_values_are_replaced_when_asked() {
        let value = Bson::Document(doc! { "b": 1, "a": { "d": [3, 1, 2], "c": null }, "$or": [{ "y": 1, "x": 2 }] });
        assert_eq!(
            sorted(&value, None),
            bson!({ "$or": [{ "x": 2, "y": 1 }], "a": { "c": null, "d": [1, 2, 3] }, "b": 1 })
        );
        let blank = Bson::String(String::new());
        assert_eq!(
            sorted(&value, Some(&blank)),
            bson!({ "$or": [{ "x": "", "y": "" }], "a": { "c": "", "d": "" }, "b": "" })
        );
        assert_eq!(sorted(&Bson::Int32(1), None), Bson::Document(Document::new()));
    }

    #[test]
    fn names_are_compared_as_locale_compare_compares_them() {
        use std::cmp::Ordering;
        assert_eq!(locale_compare("apple", "Banana"), Ordering::Less);
        assert_eq!(locale_compare("a", "A"), Ordering::Less, "the small letter first");
        assert_eq!(locale_compare("_x", "1x"), Ordering::Less, "punctuation before digits");
        assert_eq!(locale_compare("9", "a"), Ordering::Less, "digits before letters");
        assert_eq!(locale_compare("same", "same"), Ordering::Equal);
    }
}
