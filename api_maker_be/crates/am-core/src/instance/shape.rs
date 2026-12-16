//! The shape of the rows of an answer, when the caller asks for another one than the database has.
//!
//! `x-am-response-object-type: make_flat` writes nested objects as columns of the row itself
//! (`address: { city }` as `address_city`, `MakeFlatObjectForResponse`), and `x-am-response-case` writes the names
//! of all columns in another case (`first_name` as `firstName`, `ChangeResponseCase`, with the rules of the
//! `change-case` package).

use am_value::js::object::in_js_order;
use am_value::js::value::{is_empty, is_truthy};
use bson::{Bson, Document};

/// The value of `x-am-response-object-type` which leaves the rows as they are.
const NO_ACTION: &str = "no_action";

/// A case the names of the columns of an answer can be written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    /// `firstName`
    Camel,
    /// `First Name`
    Capital,
    /// `FIRST_NAME`
    Constant,
    /// `first.name`
    Dot,
    /// `First-Name`
    Header,
    /// `first name`
    No,
    /// `first-name`
    Param,
    /// `FirstName`
    Pascal,
    /// `first/name`
    Path,
    /// `First name`
    Sentence,
    /// `first_name`
    Snake,
}

impl Case {
    /// The case a value of the `x-am-response-case` header names. `noChange`, and anything which is no case, is
    /// none.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "camelCase" => Self::Camel,
            "capitalCase" => Self::Capital,
            "constantCase" => Self::Constant,
            "dotCase" => Self::Dot,
            "headerCase" => Self::Header,
            "noCase" => Self::No,
            "paramCase" => Self::Param,
            "pascalCase" => Self::Pascal,
            "pathCase" => Self::Path,
            "sentenceCase" => Self::Sentence,
            "snakeCase" => Self::Snake,
            _ => return None,
        })
    }

    /// A name in this case (`change-case` 4.1.2).
    #[must_use]
    pub fn of(self, name: &str) -> String {
        let words = words_of(name);
        let delimiter = match self {
            Self::Camel | Self::Pascal => "",
            Self::Capital | Self::No | Self::Sentence => " ",
            Self::Constant | Self::Snake => "_",
            Self::Dot => ".",
            Self::Header | Self::Param => "-",
            Self::Path => "/",
        };
        let mut out = String::with_capacity(name.len() + words.len());
        for (index, word) in words.iter().enumerate() {
            if index > 0 {
                out.push_str(delimiter);
            }
            match self {
                Self::Camel if index == 0 => out.push_str(&word.to_ascii_lowercase()),
                Self::Camel | Self::Pascal => {
                    // A word which starts with a digit would run into the word before it.
                    if index > 0 && word.starts_with(|first: char| first.is_ascii_digit()) {
                        out.push('_');
                    }
                    push_capitalized(&mut out, word);
                }
                Self::Capital | Self::Header => push_capitalized(&mut out, word),
                Self::Sentence if index == 0 => push_capitalized(&mut out, word),
                Self::Constant => out.push_str(&word.to_ascii_uppercase()),
                Self::Dot | Self::No | Self::Param | Self::Path | Self::Sentence | Self::Snake => {
                    out.push_str(&word.to_ascii_lowercase());
                }
            }
        }
        out
    }
}

fn push_capitalized(out: &mut String, word: &str) {
    let mut letters = word.chars();
    if let Some(first) = letters.next() {
        out.push(first.to_ascii_uppercase());
        out.push_str(&letters.as_str().to_ascii_lowercase());
    }
}

/// The words of a name (`no-case`) : `firstName`, `first_name` and `FIRSTName` are `first` and `name`. A word is
/// made of the letters a to z and of digits; everything else separates words. A name without any is one empty
/// word.
fn words_of(name: &str) -> Vec<String> {
    let letters: Vec<char> = name.chars().collect();
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    for (index, letter) in letters.iter().enumerate() {
        if !letter.is_ascii_alphanumeric() {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            continue;
        }
        if let Some(previous) = index.checked_sub(1).and_then(|at| letters.get(at)) {
            // `camelCase` is `camel Case`, and `CAMELCase` is `CAMEL Case`.
            let after_small =
                (previous.is_ascii_lowercase() || previous.is_ascii_digit()) && letter.is_ascii_uppercase();
            let before_small = previous.is_ascii_uppercase()
                && letter.is_ascii_uppercase()
                && letters.get(index + 1).is_some_and(char::is_ascii_lowercase);
            if (after_small || before_small) && !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
        }
        word.push(*letter);
    }
    if !word.is_empty() || words.is_empty() {
        words.push(word);
    }
    words
}

/// Writes the names of all columns of rows in a case, in place. A column whose name changes goes to the end of
/// its row, as the Node.js backend has it.
pub fn change_case(data: &mut Bson, case: Case) {
    match data {
        Bson::Array(items) => items.iter_mut().for_each(|item| change_case(item, case)),
        Bson::Document(row) => {
            // In the order JavaScript reads the keys : it decides which of two names that become the same wins.
            *row = in_js_order(std::mem::take(row));
            let keys: Vec<String> = row.keys().cloned().collect();
            // The names a renamed column took the place of. The value such a name had is gone : what is there now
            // was converted with the column it came from.
            let mut replaced: crate::FastSet<String> = crate::FastSet::default();
            for key in keys {
                let renamed = case.of(&key);
                let was_replaced = replaced.contains(&key);
                let place = if renamed == key {
                    row.get_mut(&key)
                } else {
                    let Some(value) = row.remove(&key) else { continue };
                    row.insert(renamed.clone(), value);
                    replaced.insert(renamed.clone());
                    row.get_mut(&renamed)
                };
                if was_replaced {
                    continue;
                }
                if let Some(value @ (Bson::Document(_) | Bson::Array(_))) = place {
                    change_case(value, case);
                }
            }
        }
        _ => {}
    }
}

/// The rows of an answer with their nested objects written as columns of the row, when the header asks for it.
#[must_use]
pub fn flat(data: Bson, object_type: Option<&str>) -> Bson {
    if flattens(object_type) { flatten(data) } else { data }
}

/// Whether [`flat`] changes data for this kind of object (`x-am-response-object-type`).
#[must_use]
pub fn flattens(object_type: Option<&str>) -> bool {
    object_type.is_some_and(|kind| !kind.is_empty() && kind != NO_ACTION)
}

fn flatten(data: Bson) -> Bson {
    if is_empty(&data) {
        return data;
    }
    match data {
        Bson::Array(items) => Bson::Array(items.into_iter().map(flatten).collect()),
        Bson::Document(row) => {
            let mut flat_row = Document::new();
            flatten_into(&mut flat_row, row, &mut Vec::new());
            Bson::Document(flat_row)
        }
        other => other,
    }
}

fn flatten_into(flat_row: &mut Document, row: Document, prefix: &mut Vec<String>) {
    for (key, value) in in_js_order(row) {
        match value {
            // A list stays a list, under the name it has in its own object.
            Bson::Array(_) => {
                flat_row.insert(key, flatten(value));
            }
            Bson::Document(nested) => {
                prefix.push(key);
                flatten_into(flat_row, nested, prefix);
                prefix.pop();
            }
            other => set(flat_row, prefix, &key, other),
        }
    }
}

/// Puts a value under the names of the objects it was in, joined by `_`. A name which is taken gets one more `_`.
fn set(flat_row: &mut Document, prefix: &[String], key: &str, value: Bson) {
    let mut name = prefix.join("_");
    if !prefix.is_empty() {
        name.push('_');
    }
    name.push_str(key);
    while flat_row.get(&name).is_some_and(is_truthy) {
        // One more empty part between the names of the objects and the name of the column.
        let at = name.len() - key.len();
        name.insert(at, '_');
    }
    flat_row.insert(name, value);
}

#[cfg(test)]
mod tests {
    use bson::{bson, oid::ObjectId};

    use super::*;

    #[test]
    fn names_are_split_into_words() {
        assert_eq!(words_of("firstName"), ["first", "Name"]);
        assert_eq!(words_of("first_name"), ["first", "name"]);
        assert_eq!(words_of("FIRSTName"), ["FIRST", "Name"]);
        assert_eq!(words_of("XMLHttpRequest"), ["XML", "Http", "Request"]);
        assert_eq!(words_of("version2Beta"), ["version2", "Beta"]);
        assert_eq!(words_of("a1B2c"), ["a1", "B2c"]);
        assert_eq!(words_of("__a--b  c__"), ["a", "b", "c"]);
        assert_eq!(words_of("_id"), ["id"]);
        assert_eq!(words_of(""), [""]);
        assert_eq!(words_of("$%"), [""]);
        assert_eq!(words_of("größe"), ["gr", "e"]);
    }

    #[test]
    fn names_are_written_in_every_case() {
        let name = "first_name2 ofUSER";
        for (case, expected) in [
            (Case::Camel, "firstName2OfUser"),
            (Case::Capital, "First Name2 Of User"),
            (Case::Constant, "FIRST_NAME2_OF_USER"),
            (Case::Dot, "first.name2.of.user"),
            (Case::Header, "First-Name2-Of-User"),
            (Case::No, "first name2 of user"),
            (Case::Param, "first-name2-of-user"),
            (Case::Pascal, "FirstName2OfUser"),
            (Case::Path, "first/name2/of/user"),
            (Case::Sentence, "First name2 of user"),
            (Case::Snake, "first_name2_of_user"),
        ] {
            assert_eq!(case.of(name), expected, "{case:?}");
        }
        assert_eq!(Case::Camel.of("_id"), "id");
        assert_eq!(Case::Camel.of("version 2 beta"), "version_2Beta");
        assert_eq!(Case::Pascal.of("2 fast"), "2Fast");
        assert_eq!(Case::parse("camelCase"), Some(Case::Camel));
        assert_eq!(Case::parse("noChange"), None);
    }

    #[test]
    fn the_names_of_rows_change_case_and_changed_ones_go_to_the_end() {
        let mut rows = bson!([
            { "_id": 1, "first_name": "a", "id": 2, "home_address": { "zip_code": 5, "geo": [{ "lat_value": 1 }] } },
            null,
            5,
        ]);
        change_case(&mut rows, Case::Camel);
        assert_eq!(
            rows,
            bson!([
                { "id": 1, "firstName": "a", "homeAddress": { "zipCode": 5, "geo": [{ "latValue": 1 }] } },
                null,
                5,
            ])
        );
    }

    #[test]
    fn two_names_which_become_the_same_keep_the_later_value() {
        // `xYZ` is not written again as `xYz` : the row which took the place of `firstName` is converted once.
        let mut row = bson!({ "first-name": { "x_y_z": 1 }, "firstName": { "a_b": 2 } });
        change_case(&mut row, Case::Camel);
        assert_eq!(row, bson!({ "firstName": { "xYZ": 1 } }));

        let mut row = bson!({ "aB": [{ "a_b": 0 }], "AB": false });
        change_case(&mut row, Case::Pascal);
        assert_eq!(row, bson!({ "Ab": [{ "AB": 0 }] }));
    }

    #[test]
    fn nested_objects_become_columns_of_the_row() {
        let id = ObjectId::parse_str("60ae24c8c37cd955cc144162").expect("an id");
        let rows = bson!([{
            "_id": id, "name": "a",
            "address": { "city": "Pune", "geo": { "lat": 1 }, "tags": ["x", { "a": { "b": 1 } }] },
            "empty": {},
        }]);
        assert_eq!(
            flat(rows.clone(), Some("make_flat")),
            bson!([{ "_id": id, "name": "a", "address_city": "Pune", "address_geo_lat": 1, "tags": ["x", { "a_b": 1 }] }])
        );
        assert_eq!(flat(rows.clone(), Some("no_action")), rows);
        assert_eq!(flat(rows.clone(), None), rows);
        assert_eq!(flat(bson!(5), Some("make_flat")), bson!(5));
    }

    #[test]
    fn a_name_which_is_taken_gets_one_more_underscore() {
        let row = bson!({ "a_b": 1, "a": { "b": 2 }, "zero": 0, "x": { "zero": 7 } });
        assert_eq!(flat(row, Some("make_flat")), bson!({ "a_b": 1, "a__b": 2, "zero": 0, "x_zero": 7 }));
        let row = bson!({ "b": 0, "c": { "b": 5 }, "d": 1 });
        assert_eq!(flat(row, Some("make_flat")), bson!({ "b": 0, "c_b": 5, "d": 1 }));
    }
}
