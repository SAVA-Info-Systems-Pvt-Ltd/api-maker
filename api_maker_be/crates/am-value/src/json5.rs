//! JSON5, read into values.
//!
//! Query strings carry filters, selections and sort orders as JSON5 (`{name:'x', $or:[{a:1},]}`), which the
//! Node.js backend reads with the `json5` package. The values come out like the ones of [`crate::json::parse`] :
//! whole numbers of 32 bits as integers, array index keys first.

use bson::{Bson, Document};
use serde_json::Value;

use crate::json::array_index;

/// Why a text is not JSON5.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("JSON5: {0}")]
pub struct ParseError(pub String);

/// Reads one JSON5 value.
///
/// # Errors
///
/// When the text is not JSON5, or nests deeper than [`crate::json::MAX_DEPTH`].
pub fn parse(text: &str) -> Result<Bson, ParseError> {
    if let Some(at) = too_deep(text) {
        let letters: Vec<char> = text.chars().collect();
        let (line, column) = place_of(&letters, at);
        return Err(ParseError(format!("nested deeper than {} levels at {line}:{column}", crate::json::MAX_DEPTH)));
    }
    let value: Value = json5::from_str(text).map_err(|error| ParseError(npm_message(text, &error)))?;
    Ok(from_json(value))
}

/// Where a text opens one list or object more than [`crate::json::MAX_DEPTH`] inside each other, as an offset of
/// characters : `None` for a text which does not.
///
/// The reader of the `json5` crate walks lists and objects one inside the other on the stack of its thread, and so
/// does everything which reads a value afterwards : a text nested deeper than a stack is tall (`[[[[…` a few
/// thousand times, which fits in a query string) would end the process, not the request. So such a text is refused
/// before it is read, at the depth [`crate::json::parse`] refuses its own.
fn too_deep(text: &str) -> Option<usize> {
    let mut depth = 0_usize;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut letters = text.chars().enumerate().peekable();
    while let Some((at, letter)) = letters.next() {
        if let Some(open) = quote {
            if escaped {
                escaped = false;
            } else if letter == '\\' {
                escaped = true;
            } else if letter == open {
                quote = None;
            }
            continue;
        }
        match letter {
            '"' | '\'' => quote = Some(letter),
            '/' if letters.peek().is_some_and(|(_, next)| *next == '/') => {
                // A comment of one line : to the end of the line.
                while letters.next_if(|(_, next)| !matches!(next, '\n' | '\r' | '\u{2028}' | '\u{2029}')).is_some() {}
            }
            '/' if letters.peek().is_some_and(|(_, next)| *next == '*') => {
                letters.next();
                let mut star = false;
                for (_, next) in letters.by_ref() {
                    if star && next == '/' {
                        break;
                    }
                    star = next == '*';
                }
            }
            '[' | '{' => {
                depth += 1;
                if depth > crate::json::MAX_DEPTH {
                    return Some(at);
                }
            }
            ']' | '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}

/// What the `json5` package says about a text it can not read : the character it stopped at, or the end of the
/// text, with its line and column (both from 1).
fn npm_message(text: &str, error: &json5::Error) -> String {
    let at_end = error.code().is_some_and(|code| format!("{code:?}").starts_with("EofParsing"));
    // Where the reader stopped, as an offset of characters in the text.
    let stopped = error.position().and_then(|position| {
        let mut offset = 0;
        for (index, row) in text.split('\n').enumerate() {
            if index == position.line {
                return (position.column <= row.chars().count()).then_some(offset + position.column);
            }
            offset += row.chars().count() + 1;
        }
        None
    });
    let letters: Vec<char> = text.chars().collect();
    // A new line in a text of quotes is refused where it is, before anything after it.
    if let Some(found) = raw_new_line_in_text(&letters, stopped.unwrap_or(letters.len())) {
        return found;
    }
    let stopped = match stopped {
        Some(stopped) if !at_end && stopped < letters.len() => npm_stop(&letters, stopped),
        _ => None,
    };
    let (line, column) = place_of(&letters, stopped.unwrap_or(letters.len()));
    match stopped.and_then(|at| letters.get(at)) {
        Some(letter) => format!("invalid character '{}' at {line}:{column}", npm_char(*letter)),
        None => format!("invalid end of input at {line}:{column}"),
    }
}

/// The line and the column (from 1, in units of JavaScript) of the character at an offset.
fn place_of(letters: &[char], at: usize) -> (usize, usize) {
    let before = &letters[..at.min(letters.len())];
    let line = before.iter().filter(|letter| **letter == '\n').count() + 1;
    let start = before.iter().rposition(|letter| *letter == '\n').map_or(0, |at| at + 1);
    let column = before[start..].iter().map(|letter| letter.len_utf16()).sum::<usize>() + 1;
    (line, column)
}

/// The `json5` package reads a number, or an escape of a text, to its end before it says what is wrong : the
/// character it stops at, from where the reader of this crate stopped. `None` for the end of the text.
fn npm_stop(letters: &[char], at: usize) -> Option<usize> {
    let digit = |at: usize| letters.get(at).is_some_and(char::is_ascii_digit);
    let hex = |at: usize| letters.get(at).is_some_and(char::is_ascii_hexdigit);
    match letters[at] {
        '\\' if matches!(letters.get(at + 1), Some('u' | 'x')) => {
            let count = if letters[at + 1] == 'u' { 4 } else { 2 };
            (at + 2..at + 2 + count).find(|index| !hex(*index)).or(Some(at))
        }
        '+' | '-' | '.' | '0'..='9' => {
            let mut index = at;
            if matches!(letters[index], '+' | '-') {
                index += 1;
            }
            if letters.get(index) == Some(&'0') && matches!(letters.get(index + 1), Some('x' | 'X')) {
                index += 2;
                return if hex(index) { Some(at) } else { (index < letters.len()).then_some(index) };
            }
            let leading_point = letters.get(index) == Some(&'.');
            while digit(index) {
                index += 1;
            }
            if letters.get(index) == Some(&'.') {
                index += 1;
                if leading_point && !digit(index) {
                    return (index < letters.len()).then_some(index);
                }
                while digit(index) {
                    index += 1;
                }
            }
            if matches!(letters.get(index), Some('e' | 'E')) {
                index += 1;
                if matches!(letters.get(index), Some('+' | '-')) {
                    index += 1;
                }
                if !digit(index) {
                    return (index < letters.len()).then_some(index);
                }
            }
            Some(at)
        }
        _ => Some(at),
    }
}

/// A new line in a text of quotes before an offset : the `json5` package refuses it as the first character of
/// the next line (its column is 0 there), and a carriage return where it is.
fn raw_new_line_in_text(letters: &[char], before: usize) -> Option<String> {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut comment: Option<bool> = None;
    let mut index = 0;
    while index < letters.len().min(before + 1) {
        let letter = letters[index];
        match (quote, comment) {
            (None, None) => match letter {
                '"' | '\'' => quote = Some(letter),
                '/' if letters.get(index + 1) == Some(&'/') => comment = Some(true),
                '/' if letters.get(index + 1) == Some(&'*') => comment = Some(false),
                _ => {}
            },
            (None, Some(true)) => {
                if letter == '\n' {
                    comment = None;
                }
            }
            (None, Some(false)) => {
                if letter == '*' && letters.get(index + 1) == Some(&'/') {
                    comment = None;
                    index += 1;
                }
            }
            (Some(open), _) => {
                if escaped {
                    escaped = false;
                } else if letter == '\\' {
                    escaped = true;
                } else if letter == open {
                    quote = None;
                } else if letter == '\n' {
                    let (line, _) = place_of(letters, index);
                    return Some(format!("invalid character '\\n' at {}:0", line + 1));
                } else if letter == '\r' {
                    let (line, column) = place_of(letters, index);
                    return Some(format!("invalid character '\\r' at {line}:{column}"));
                }
            }
        }
        index += 1;
    }
    None
}

/// A character as the messages of the `json5` package write it (`formatChar`).
fn npm_char(letter: char) -> String {
    match letter {
        '\'' => "\\'".to_owned(),
        '"' => "\\\"".to_owned(),
        '\\' => "\\\\".to_owned(),
        '\u{8}' => "\\b".to_owned(),
        '\u{c}' => "\\f".to_owned(),
        '\n' => "\\n".to_owned(),
        '\r' => "\\r".to_owned(),
        '\t' => "\\t".to_owned(),
        '\u{b}' => "\\v".to_owned(),
        '\0' => "\\0".to_owned(),
        '\u{2028}' => "\\u2028".to_owned(),
        '\u{2029}' => "\\u2029".to_owned(),
        control if control < ' ' => format!("\\x{:02x}", u32::from(control)),
        other => other.to_string(),
    }
}

/// A value of `serde_json` as the value JavaScript would hold for it. The lists and objects it is inside of are kept
/// on a list of their own, not on the stack of the thread : a value as deep as [`crate::json::MAX_DEPTH`] took more
/// than the 2 MiB of a thread in a build which is not optimised (LLVM), one call a level.
#[must_use]
pub fn from_json(value: Value) -> Bson {
    let mut open: Vec<OpenJson> = Vec::new();
    let mut value = value;
    loop {
        let mut made = match value {
            Value::Null => Some(Bson::Null),
            Value::Bool(flag) => Some(Bson::Boolean(flag)),
            Value::Number(number) => Some(number.as_f64().map_or(Bson::Null, number_value)),
            Value::String(text) => Some(Bson::String(text)),
            Value::Array(items) => {
                open.push(OpenJson::Array { made: Vec::with_capacity(items.len()), rest: items.into_iter() });
                None
            }
            Value::Object(object) => {
                open.push(OpenJson::Object {
                    rest: object.into_iter(),
                    key: String::new(),
                    indexed: Vec::new(),
                    others: Document::new(),
                });
                None
            }
        };
        // What was made goes into the list or object it is in ; the next value of that one is made next, and a list
        // or object which has no more is made in its turn.
        value = loop {
            let Some(inside) = open.last_mut() else {
                return made.unwrap_or(Bson::Null);
            };
            if let Some(made) = made.take() {
                inside.take(made);
            }
            if let Some(next) = inside.next() {
                break next;
            }
            made = open.pop().map(OpenJson::finish);
        };
    }
}

/// A list or an object [`from_json`] is inside of, with what it made of it so far.
enum OpenJson {
    Array {
        rest: std::vec::IntoIter<Value>,
        made: Vec<Bson>,
    },
    /// `key` : the key of the value which is being made.
    Object {
        rest: serde_json::map::IntoIter,
        key: String,
        indexed: Vec<(u32, String, Bson)>,
        others: Document,
    },
}

impl OpenJson {
    fn next(&mut self) -> Option<Value> {
        match self {
            Self::Array { rest, .. } => rest.next(),
            Self::Object { rest, key, .. } => rest.next().map(|(next_key, value)| {
                *key = next_key;
                value
            }),
        }
    }

    fn take(&mut self, value: Bson) {
        match self {
            Self::Array { made, .. } => made.push(value),
            Self::Object { key, indexed, others, .. } => {
                let key = std::mem::take(key);
                match array_index(&key) {
                    Some(index) => indexed.push((index, key, value)),
                    None => {
                        others.insert(key, value);
                    }
                }
            }
        }
    }

    fn finish(self) -> Bson {
        match self {
            Self::Array { made, .. } => Bson::Array(made),
            Self::Object { mut indexed, others, .. } => {
                if indexed.is_empty() {
                    return Bson::Document(others);
                }
                indexed.sort_by_key(|(index, _, _)| *index);
                let mut document = Document::new();
                for (_, key, value) in indexed {
                    document.insert(key, value);
                }
                document.extend(others);
                Bson::Document(document)
            }
        }
    }
}

/// The number JavaScript hands on : an integer of 32 bits when it is one, a double otherwise.
#[must_use]
pub fn number_value(value: f64) -> Bson {
    let is_negative_zero = value == 0.0 && value.is_sign_negative();
    if !is_negative_zero && value.fract() == 0.0 && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&value) {
        #[expect(clippy::cast_possible_truncation, reason = "a whole number within the range of the type")]
        return Bson::Int32(value as i32);
    }
    Bson::Double(value)
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    #[test]
    fn json5_is_read_like_the_json5_package_reads_it() {
        assert_eq!(
            parse("{name:'x', $or:[{a:1},], n: .5, h: 0x10, /* c */ s: \"q\"}").expect("JSON5"),
            bson!({
                "name": "x", "$or": [{ "a": 1 }], "n": 0.5, "h": 16, "s": "q"
            })
        );
        assert_eq!(parse("'text'").expect("JSON5"), bson!("text"));
        assert_eq!(parse("[1, 2.0, 3000000000]").expect("JSON5"), bson!([1, 2, 3_000_000_000.0]));
        assert_eq!(parse("null").expect("JSON5"), bson!(null));
        assert!(parse("first_name,pin_code").is_err());
        assert!(parse("{a:}").is_err());
        assert!(parse("").is_err());
    }

    #[test]
    fn keys_which_are_positions_come_first_at_every_depth() {
        let read =
            parse("{b: 1, '2': {z: [{a: 1, '3': 0}, [], {}], '1': null}, '1': [[1, [2]], {}], c: {}}").expect("JSON5");
        let keys = |value: &Bson| value.as_document().expect("an object").keys().cloned().collect::<Vec<_>>();
        assert_eq!(keys(&read), ["1", "2", "b", "c"]);
        assert_eq!(keys(read.as_document().and_then(|top| top.get("2")).expect("2")), ["1", "z"]);
        assert_eq!(
            read,
            bson!({ "1": [[1, [2]], {}], "2": { "1": null, "z": [{ "3": 0, "a": 1 }, [], {}] }, "b": 1, "c": {} })
        );
        let first =
            read.as_document().and_then(|top| top.get_document("2").ok()).and_then(|two| two.get_array("z").ok());
        assert_eq!(first.and_then(|z| z.first()).map(keys), Some(vec!["3".to_owned(), "a".to_owned()]));
        assert_eq!(from_json(serde_json::json!([])), bson!([]));
        assert_eq!(from_json(serde_json::json!(7)), bson!(7));
    }

    #[test]
    fn nesting_is_limited_as_it_is_for_json() {
        use crate::json::MAX_DEPTH;
        let lists = |depth: usize| format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        let objects = |depth: usize| format!("{}1{}", "{a:".repeat(depth), "}".repeat(depth));
        // The deepest text which is read is read on the stack of a worker of the server (2 MiB), with room to spare.
        let read = |text: String| {
            std::thread::Builder::new()
                .stack_size(2 << 20)
                .spawn(move || parse(&text).map(|_| ()))
                .expect("a thread")
                .join()
                .expect("no panic")
        };
        assert_eq!(read(lists(MAX_DEPTH)), Ok(()));
        assert_eq!(read(objects(MAX_DEPTH)), Ok(()));
        assert_eq!(
            read(lists(MAX_DEPTH + 1)),
            Err(ParseError(format!("nested deeper than {MAX_DEPTH} levels at 1:{}", MAX_DEPTH + 1)))
        );
        assert!(read(objects(MAX_DEPTH + 1)).is_err());
        // What would end the process if it were read : a few kilobytes of a query string.
        for text in
            ["[".repeat(200_000), "{a:".repeat(200_000), lists(200_000), format!("\n\n{}", "[{a:".repeat(50_000))]
        {
            let refused = read(text).expect_err("refused");
            assert!(refused.0.starts_with("nested deeper than 512 levels at "), "{refused}");
        }
        // Brackets which open nothing are not counted : in a text, in a comment.
        let quoted = format!("['{}', \"{}\", '\\'{}']", "[".repeat(2000), "{".repeat(2000), "[".repeat(2000));
        assert!(read(quoted).is_ok());
        let commented = format!("[1, // {}\n 2, /* {} */ 3]", "[".repeat(2000), "{[".repeat(2000));
        assert_eq!(parse(&commented).expect("JSON5"), bson!([1, 2, 3]));
        // Lists which close again are no deeper for it.
        assert!(read(format!("[{}]", "[],".repeat(5000))).is_ok());
    }

    #[test]
    fn index_keys_come_first() {
        let value = parse("{b: 1, '10': 2, '2': 3, a: 4}").expect("JSON5");
        let Bson::Document(document) = value else { panic!("an object") };
        assert_eq!(document.keys().map(String::as_str).collect::<Vec<_>>(), ["2", "10", "b", "a"]);
    }
}
