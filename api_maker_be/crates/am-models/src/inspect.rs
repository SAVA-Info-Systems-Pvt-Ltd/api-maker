//! A value as `util.inspect` of Node.js prints it : mongoose names the value of a cast error that way.
//!
//! What is printed here is what a body of a request can hold (JSON values) and what a cast makes of it (ids,
//! dates). Arrays of more than six short items, which Node.js lays out in columns, are printed one after the
//! other.

use bson::Bson;

/// Lines are broken beyond this width.
const BREAK_LENGTH: usize = 80;
/// Objects nested deeper than this are `[Object]`.
const DEPTH: usize = 2;
/// The innermost levels which share one line when they fit.
const COMPACT: usize = 3;
/// An array shows this many items.
const MAX_ITEMS: usize = 100;

/// `util.inspect(value)`.
#[must_use]
pub fn inspect(value: &Bson) -> String {
    format_value(value, 0, 0, &mut 0)
}

/// `current` is the depth of the list or object whose entries were printed last, as Node.js keeps it : the
/// entries of an object share one line only when nothing printed inside it is too many levels further down.
fn format_value(value: &Bson, depth: usize, indentation: usize, current: &mut usize) -> String {
    match value {
        Bson::Null => "null".to_owned(),
        Bson::Undefined => "undefined".to_owned(),
        Bson::Boolean(flag) => flag.to_string(),
        Bson::Int32(number) => number.to_string(),
        Bson::Int64(number) => number.to_string(),
        Bson::Double(number) => number_text(*number),
        Bson::String(text) => quoted(text),
        Bson::ObjectId(id) => format!("new ObjectId('{}')", id.to_hex()),
        Bson::DateTime(date) => {
            am_value::js::date::iso_string(date.timestamp_millis()).unwrap_or_else(|| "Invalid Date".to_owned())
        }
        // What is empty is printed whole, however deep it is.
        Bson::Array(items) if items.is_empty() => "[]".to_owned(),
        Bson::Document(document) if document.is_empty() => "{}".to_owned(),
        Bson::Array(_) if depth > DEPTH => "[Array]".to_owned(),
        Bson::Document(_) if depth > DEPTH => "[Object]".to_owned(),
        Bson::Array(items) => {
            *current = depth + 1;
            let mut output: Vec<String> = items
                .iter()
                .take(MAX_ITEMS)
                .map(|item| format_value(item, depth + 1, indentation + 2, current))
                .collect();
            if items.len() > MAX_ITEMS {
                let more = items.len() - MAX_ITEMS;
                output.push(format!("... {more} more item{}", if more == 1 { "" } else { "s" }));
            }
            reduce(&output, ("[", "]"), *current - (depth + 1), indentation)
        }
        Bson::Document(document) => {
            *current = depth + 1;
            let output: Vec<String> = am_value::js::object::keys(value)
                .iter()
                .filter_map(|key| document.get(key).map(|item| (key, item)))
                .map(|(key, item)| {
                    format!("{}: {}", key_text(key), format_value(item, depth + 1, indentation + 2, current))
                })
                .collect();
            reduce(&output, ("{", "}"), *current - (depth + 1), indentation)
        }
        other => am_value::json::to_string(other),
    }
}

/// The entries of an array or an object on one line when they fit, one per line otherwise.
fn reduce(output: &[String], braces: (&str, &str), levels_below: usize, indentation: usize) -> String {
    if levels_below < COMPACT {
        // As Node.js counts : the entries and what is around them have to fit the width.
        let start = output.len() + indentation + braces.0.len() + 10;
        let total: usize = output.len() + start + output.iter().map(|entry| entry.chars().count()).sum::<usize>();
        let joined = output.join(", ");
        if 2 * output.len() + start <= BREAK_LENGTH && total <= BREAK_LENGTH && !joined.contains('\n') {
            return format!("{} {joined} {}", braces.0, braces.1);
        }
    }
    let line = format!("\n{}", " ".repeat(indentation));
    format!("{}{line}  {}{line}{}", braces.0, output.join(&format!(",{line}  ")), braces.1)
}

fn number_text(number: f64) -> String {
    if number == 0.0 && number.is_sign_negative() {
        "-0".to_owned()
    } else {
        am_value::js::number::number_to_string(number)
    }
}

/// A key as it is : a name without quotes, anything else quoted.
fn key_text(key: &str) -> String {
    let mut characters = key.chars();
    let name = characters.next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_');
    if name { key.to_owned() } else { quoted(key) }
}

/// A text in the quotes Node.js picks : single ones, unless the text has them and has no double ones (or back
/// ticks, when it has both).
#[must_use]
pub fn quoted(text: &str) -> String {
    let quote = if !text.contains('\'') {
        '\''
    } else if !text.contains('"') {
        '"'
    } else if !text.contains('`') && !text.contains("${") {
        '`'
    } else {
        '\''
    };
    let mut out = String::with_capacity(text.len() + 2);
    out.push(quote);
    for character in text.chars() {
        match character {
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\u{b}' => out.push_str("\\v"),
            '\\' => out.push_str("\\\\"),
            found if found == quote => {
                out.push('\\');
                out.push(found);
            }
            control if u32::from(control) < 0x20 || u32::from(control) == 0x7f => {
                out.push_str(&format!("\\x{:02X}", u32::from(control)));
            }
            other => out.push(other),
        }
    }
    out.push(quote);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use bson::{bson, doc};

    #[test]
    fn values_are_printed_as_node_prints_them() {
        assert_eq!(inspect(&bson!([1])), "[ 1 ]");
        assert_eq!(inspect(&bson!([[1]])), "[ [ 1 ] ]");
        assert_eq!(inspect(&bson!([])), "[]");
        assert_eq!(inspect(&bson!({})), "{}");
        assert_eq!(inspect(&bson!({"x": 1})), "{ x: 1 }");
        assert_eq!(inspect(&bson!({"$x": 1})), "{ '$x': 1 }");
        assert_eq!(inspect(&bson!(["a", " b "])), "[ 'a', ' b ' ]");
        assert_eq!(inspect(&bson!([null, true, 1.5])), "[ null, true, 1.5 ]");
        assert_eq!(inspect(&Bson::String("it's".to_owned())), "\"it's\"");
        assert_eq!(inspect(&Bson::String("a\nb".to_owned())), "'a\\nb'");
        assert_eq!(inspect(&Bson::Document(doc! {"a": {"b": {"c": {"d": 1}}}})), "{ a: { b: { c: [Object] } } }");
        assert_eq!(
            inspect(&Bson::Document(doc! {"a": {"b": {"c": [], "d": {}, "e": [1]}}})),
            "{ a: { b: { c: [], d: {}, e: [Array] } } }"
        );
    }

    #[test]
    fn what_does_not_fit_a_line_is_broken() {
        let long = "x".repeat(40);
        let value = bson!({"first": long.clone(), "second": long.clone()});
        assert_eq!(inspect(&value), format!("{{\n  first: '{long}',\n  second: '{long}'\n}}"));
    }
}
