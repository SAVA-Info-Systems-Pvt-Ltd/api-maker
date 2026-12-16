//! Reading JSON into values.
//!
//! The result is the value the Node.js backend would hand to the MongoDB driver after `JSON.parse` :
//!
//! - a number is a 32 bit integer when it is a whole number in that range, a double otherwise (`1.0` and `1e2` are
//!   integers, `3000000000` and `-0` are doubles, `1e400` is infinity), which is what gets stored;
//! - the keys of an object which are array indexes come first, in ascending order, then the others as written;
//! - a key written twice keeps its first position and its last value.
//!
//! Two things `JSON.parse` accepts are refused : an escaped surrogate without its pair (`"\ud800"`), which is not
//! text, and values nested deeper than [`MAX_DEPTH`], which nothing after the parser could process.

use bson::{Bson, Document};

use super::write::array_index;

/// Arrays and objects can be nested this deep.
pub const MAX_DEPTH: usize = 512;

/// How JSON is read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ParseOptions {
    /// Refuses an object with a `__proto__` key, or with a `constructor` which is an object with a `prototype`
    /// key, the way the body of a request is checked.
    pub forbid_prototype_keys: bool,
}

/// Why text could not be read as JSON.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ParseError {
    /// The text is not JSON.
    #[error("{message} in JSON at position {position}")]
    Syntax {
        /// What was found, or what is missing.
        message: &'static str,
        /// Byte offset in the text.
        position: usize,
    },
    /// The text is JSON, with a key [`ParseOptions::forbid_prototype_keys`] refuses.
    #[error("Object contains forbidden prototype property")]
    ForbiddenPrototypeProperty,
}

/// Reads one JSON value.
///
/// # Errors
///
/// [`ParseError::Syntax`] when the text is not exactly one JSON value.
pub fn parse(text: &str) -> Result<Bson, ParseError> {
    parse_with(text, ParseOptions::default())
}

/// What `JSON.parse` of Node.js says about a text which is not JSON (the message of its `SyntaxError`). `None`
/// for a text which is JSON.
///
/// The two things this reader refuses and `JSON.parse` takes (see the top of this file) are answered in the
/// words of this reader.
#[must_use]
pub fn message_like_node(text: &str) -> Option<String> {
    match parse(text) {
        Ok(_) | Err(ParseError::ForbiddenPrototypeProperty) => None,
        Err(ParseError::Syntax { message, position }) => Some(node_message(text, message, position)),
    }
}

/// How many letters around what was not expected `JSON.parse` shows (`kMaxContextCharacters`).
const CONTEXT: usize = 10;

fn node_message(text: &str, message: &'static str, position: usize) -> String {
    let message = match (message, text.as_bytes().get(position)) {
        ("Unexpected end of JSON input", _) => return message.to_owned(),
        // What was not expected is named by its kind when it starts a number or a text.
        ("Unexpected token", Some(b'-' | b'0'..=b'9')) => "Unexpected number",
        ("Unexpected token", Some(b'"')) => "Unexpected string",
        ("Unexpected token", _) => return unexpected_token(text, position),
        (message, _) => message,
    };
    // What follows a value says by itself that it is about JSON.
    let about = if message.ends_with("after JSON") { "" } else { " in JSON" };
    // The place is counted in the units JavaScript counts a text in, the lines by `\n`, `\r` and `\r\n`.
    let before = &text[..position];
    let at = before.encode_utf16().count();
    let mut line = 1;
    let mut line_start = 0;
    let mut units = 0;
    let mut letters = before.chars().peekable();
    while let Some(letter) = letters.next() {
        units += letter.len_utf16();
        if letter == '\r' && letters.peek() == Some(&'\n') {
            letters.next();
            units += 1;
        }
        if letter == '\r' || letter == '\n' {
            line += 1;
            line_start = units;
        }
    }
    format!("{message}{about} at position {at} (line {line} column {})", at - line_start + 1)
}

/// The message for a letter which can not be where it is : the letter, and the text around it
/// (`GetErrorMessageWithEllipses`).
fn unexpected_token(text: &str, position: usize) -> String {
    // What JavaScript prints for a value which is no text, handed to `JSON.parse`.
    if matches!(text, "undefined" | "NaN" | "Infinity" | "[object Object]") {
        return format!("\"{text}\" is not valid JSON");
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let at = text[..position].encode_utf16().count();
    let part = |units: &[u16]| String::from_utf16_lossy(units);
    let token = part(&units[at..=at]);
    if units.len() <= 2 * CONTEXT {
        format!("Unexpected token '{token}', \"{text}\" is not valid JSON")
    } else if at < CONTEXT {
        format!("Unexpected token '{token}', \"{}\"... is not valid JSON", part(&units[..at + CONTEXT]))
    } else if at < units.len() - CONTEXT {
        format!("Unexpected token '{token}', ...\"{}\"... is not valid JSON", part(&units[at - CONTEXT..at + CONTEXT]))
    } else {
        format!("Unexpected token '{token}', ...\"{}\" is not valid JSON", part(&units[at - CONTEXT..]))
    }
}

/// Reads one JSON value with the given options.
///
/// # Errors
///
/// [`ParseError::Syntax`] when the text is not exactly one JSON value, [`ParseError::ForbiddenPrototypeProperty`]
/// when it holds a key the options refuse.
pub fn parse_with(text: &str, options: ParseOptions) -> Result<Bson, ParseError> {
    let mut parser = Parser { text, bytes: text.as_bytes(), position: 0, depth: 0, has_prototype_key: false };
    let value = parser.value()?;
    parser.skip_white_space();
    if parser.position < parser.bytes.len() {
        return Err(parser.error("Unexpected non-whitespace character after JSON"));
    }
    if options.forbid_prototype_keys && parser.has_prototype_key {
        return Err(ParseError::ForbiddenPrototypeProperty);
    }
    Ok(value)
}

struct Parser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    position: usize,
    depth: usize,
    has_prototype_key: bool,
}

impl Parser<'_> {
    fn error(&self, message: &'static str) -> ParseError {
        ParseError::Syntax { message, position: self.position }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.position).copied()
    }

    fn skip_white_space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.position += 1;
        }
    }

    fn value(&mut self) -> Result<Bson, ParseError> {
        self.skip_white_space();
        match self.peek() {
            Some(b'{') => self.nested(Self::object),
            Some(b'[') => self.nested(Self::array),
            Some(b'"') => self.string().map(Bson::String),
            Some(b't') => self.literal("true", Bson::Boolean(true)),
            Some(b'f') => self.literal("false", Bson::Boolean(false)),
            Some(b'n') => self.literal("null", Bson::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(_) => Err(self.error("Unexpected token")),
            None => Err(self.error("Unexpected end of JSON input")),
        }
    }

    fn nested(&mut self, container: fn(&mut Self) -> Result<Bson, ParseError>) -> Result<Bson, ParseError> {
        if self.depth >= MAX_DEPTH {
            return Err(self.error("Too many nested arrays and objects"));
        }
        self.depth += 1;
        let value = container(self);
        self.depth -= 1;
        value
    }

    fn literal(&mut self, word: &'static str, value: Bson) -> Result<Bson, ParseError> {
        let rest = &self.bytes[self.position..];
        if rest.starts_with(word.as_bytes()) {
            self.position += word.len();
            return Ok(value);
        }
        // What is wrong is the first letter which is not the one of the word, or that the text ends in it.
        let same = word.bytes().zip(rest).take_while(|(expected, found)| expected == *found).count();
        self.position += same;
        Err(self.error(if same == rest.len() { "Unexpected end of JSON input" } else { "Unexpected token" }))
    }

    /// `-? (0 | [1-9] digits) (. digits)? ([eE] [+-]? digits)?`
    fn number(&mut self) -> Result<Bson, ParseError> {
        let start = self.position;
        if self.peek() == Some(b'-') {
            self.position += 1;
        }
        match self.peek() {
            Some(b'0') => {
                self.position += 1;
                // A zero in front is only the whole number before a point or an exponent.
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(self.error("Unexpected number"));
                }
            }
            Some(b'1'..=b'9') => self.skip_digits(),
            _ => return Err(self.error("No number after minus sign")),
        }
        let mut is_integer_literal = true;
        if self.peek() == Some(b'.') {
            is_integer_literal = false;
            self.position += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.error("Unterminated fractional number"));
            }
            self.skip_digits();
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            is_integer_literal = false;
            self.position += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.position += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.error("Exponent part is missing a number"));
            }
            self.skip_digits();
        }

        let literal = &self.text[start..self.position];
        // Most numbers are short integers : no float is parsed for those. "-0" is not one of them.
        if is_integer_literal
            && literal.len() <= 9
            && literal != "-0"
            && let Ok(integer) = literal.parse::<i32>()
        {
            return Ok(Bson::Int32(integer));
        }
        // The grammar above is a subset of the one of Rust floats, which round to nearest like JavaScript does.
        literal.parse::<f64>().map(number).map_err(|_| self.error("Unexpected number"))
    }

    fn skip_digits(&mut self) {
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.position += 1;
        }
    }

    fn string(&mut self) -> Result<String, ParseError> {
        self.position += 1; // the opening quote.
        let start = self.position;
        // Strings without escapes, nearly all of them, are one copy.
        loop {
            match self.peek() {
                Some(b'"') => {
                    let text = self.text[start..self.position].to_owned();
                    self.position += 1;
                    return Ok(text);
                }
                Some(b'\\') => break,
                Some(0..=0x1f) => return Err(self.error("Bad control character in string literal")),
                Some(_) => self.position += 1,
                None => return Err(self.error("Unterminated string")),
            }
        }

        let mut text = String::with_capacity(self.position - start + 16);
        let mut copied = start;
        loop {
            match self.peek() {
                Some(b'"') => {
                    text.push_str(&self.text[copied..self.position]);
                    self.position += 1;
                    return Ok(text);
                }
                Some(b'\\') => {
                    text.push_str(&self.text[copied..self.position]);
                    self.position += 1;
                    text.push(self.escape()?);
                    copied = self.position;
                }
                Some(0..=0x1f) => return Err(self.error("Bad control character in string literal")),
                Some(_) => self.position += 1,
                None => return Err(self.error("Unterminated string")),
            }
        }
    }

    /// The character of an escape, after its backslash.
    fn escape(&mut self) -> Result<char, ParseError> {
        let Some(escape) = self.peek() else {
            return Err(self.error("Unexpected end of JSON input"));
        };
        self.position += 1;
        Ok(match escape {
            b'"' => '"',
            b'\\' => '\\',
            b'/' => '/',
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => return self.unicode_escape(),
            _ => {
                self.position -= 1;
                // A letter beyond U+00FF (its UTF-8 starts with 0xC4 or more) is no escape at all, a letter
                // up to there is a wrong one : `JSON.parse` has a message for each.
                return Err(self.error(if escape >= 0xc4 { "Unexpected token" } else { "Bad escaped character" }));
            }
        })
    }

    /// `XXXX` after `\u`, with the second half of a surrogate pair when the first half was read.
    fn unicode_escape(&mut self) -> Result<char, ParseError> {
        let first = self.hex4()?;
        if let Some(character) = char::from_u32(first) {
            return Ok(character);
        }
        // A surrogate : only a high one followed by an escaped low one is a character.
        let is_high = (0xd800..0xdc00).contains(&first);
        if is_high && self.bytes[self.position..].starts_with(b"\\u") {
            self.position += 2;
            let second = self.hex4()?;
            if (0xdc00..0xe000).contains(&second) {
                let code_point = 0x1_0000 + ((first - 0xd800) << 10) + (second - 0xdc00);
                if let Some(character) = char::from_u32(code_point) {
                    return Ok(character);
                }
            }
        }
        Err(self.error("Lone surrogate in string"))
    }

    fn hex4(&mut self) -> Result<u32, ParseError> {
        let mut value = 0;
        for _ in 0..4 {
            let digit = self.peek().and_then(|byte| char::from(byte).to_digit(16));
            let Some(digit) = digit else {
                return Err(self.error("Bad Unicode escape"));
            };
            value = value << 4 | digit;
            self.position += 1;
        }
        Ok(value)
    }

    fn array(&mut self) -> Result<Bson, ParseError> {
        self.position += 1; // the opening bracket.
        let mut items = Vec::new();
        self.skip_white_space();
        if self.peek() == Some(b']') {
            self.position += 1;
            return Ok(Bson::Array(items));
        }
        loop {
            items.push(self.value()?);
            self.skip_white_space();
            match self.peek() {
                Some(b',') => self.position += 1,
                Some(b']') => {
                    self.position += 1;
                    return Ok(Bson::Array(items));
                }
                _ => return Err(self.error("Expected ',' or ']' after array element")),
            }
        }
    }

    fn object(&mut self) -> Result<Bson, ParseError> {
        self.position += 1; // the opening brace.
        let mut document = Document::new();
        let mut has_index_key = false;
        self.skip_white_space();
        if self.peek() == Some(b'}') {
            self.position += 1;
            return Ok(Bson::Document(document));
        }
        let mut first = true;
        loop {
            self.skip_white_space();
            match self.peek() {
                Some(b'"') => {}
                _ if first => return Err(self.error("Expected property name or '}'")),
                _ => return Err(self.error("Expected double-quoted property name")),
            }
            first = false;
            let key = self.string()?;
            self.skip_white_space();
            if self.peek() != Some(b':') {
                return Err(self.error("Expected ':' after property name"));
            }
            self.position += 1;
            let value = self.value()?;

            match key.as_str() {
                "__proto__" => self.has_prototype_key = true,
                "constructor"
                    if value.as_document().is_some_and(|constructor| constructor.contains_key("prototype")) =>
                {
                    self.has_prototype_key = true;
                }
                _ => has_index_key |= array_index(&key).is_some(),
            }
            document.insert(key, value); // a key written again keeps its position and takes the new value.

            self.skip_white_space();
            match self.peek() {
                Some(b',') => self.position += 1,
                Some(b'}') => {
                    self.position += 1;
                    return Ok(Bson::Document(if has_index_key { index_keys_first(document) } else { document }));
                }
                _ => return Err(self.error("Expected ',' or '}' after property value")),
            }
        }
    }
}

/// The number JavaScript hands to the driver : an integer of 32 bits when it is one, a double otherwise.
fn number(value: f64) -> Bson {
    let is_negative_zero = value == 0.0 && value.is_sign_negative();
    if !is_negative_zero && value.fract() == 0.0 && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&value) {
        #[expect(clippy::cast_possible_truncation, reason = "a whole number within the range of the type")]
        return Bson::Int32(value as i32);
    }
    Bson::Double(value)
}

/// The document with its array index keys moved to the front, in ascending order.
fn index_keys_first(document: Document) -> Document {
    let (mut indexed, others): (Vec<_>, Vec<_>) = document.into_iter().partition(|(key, _)| array_index(key).is_some());
    indexed.sort_by_key(|(key, _)| array_index(key));
    indexed.into_iter().chain(others).collect()
}

#[cfg(test)]
mod tests {
    use bson::{bson, doc};

    use super::*;
    use crate::json::to_string;

    #[test]
    fn numbers_are_integers_when_they_fit_32_bits() {
        let cases = [
            ("5", Bson::Int32(5)),
            ("-5", Bson::Int32(-5)),
            ("0", Bson::Int32(0)),
            ("1.0", Bson::Int32(1)),
            ("1e2", Bson::Int32(100)),
            ("1E+2", Bson::Int32(100)),
            ("100e-2", Bson::Int32(1)),
            ("999999999", Bson::Int32(999_999_999)),
            ("2147483647", Bson::Int32(i32::MAX)),
            ("-2147483648", Bson::Int32(i32::MIN)),
            ("2147483648", Bson::Double(2_147_483_648.0)),
            ("-2147483649", Bson::Double(-2_147_483_649.0)),
            ("3000000000", Bson::Double(3_000_000_000.0)),
            ("1.5", Bson::Double(1.5)),
            ("9007199254740993", Bson::Double(9_007_199_254_740_992.0)),
            ("12345678901234567890", Bson::Double(12_345_678_901_234_567_000.0)),
            ("123456789012345678901234567890", Bson::Double(1.234_567_890_123_456_8e29)),
            ("1e400", Bson::Double(f64::INFINITY)),
            ("-1e400", Bson::Double(f64::NEG_INFINITY)),
            ("1e-400", Bson::Int32(0)),
            ("0.1", Bson::Double(0.1)),
        ];
        for (text, expected) in cases {
            assert_eq!(parse(text).as_ref(), Ok(&expected), "{text}");
        }
    }

    #[test]
    fn negative_zero_stays_a_double() {
        for text in ["-0", "-0.0", "-0e5", "-1e-400"] {
            let value = parse(text).expect("valid JSON");
            assert!(matches!(value, Bson::Double(zero) if zero == 0.0 && zero.is_sign_negative()), "{text}: {value:?}");
        }
    }

    #[test]
    fn floats_are_read_exactly() {
        let cases =
            [("2.2250738585072011e-308", 2.225_073_858_507_201e-308), ("0.3", 0.3), ("7.038531e-26", 7.038_531e-26)];
        for (text, expected) in cases {
            assert_eq!(parse(text), Ok(Bson::Double(expected)), "{text}");
        }
        assert_eq!(to_string(&parse("0.30000000000000004").expect("valid JSON")), "0.30000000000000004");
    }

    #[test]
    fn values() {
        assert_eq!(parse("null"), Ok(Bson::Null));
        assert_eq!(parse(" \t\r\n true \n"), Ok(Bson::Boolean(true)));
        assert_eq!(parse("false"), Ok(Bson::Boolean(false)));
        assert_eq!(parse("[]"), Ok(bson!([])));
        assert_eq!(parse("[ ]"), Ok(bson!([])));
        assert_eq!(parse("{}"), Ok(bson!({})));
        assert_eq!(parse("{ }"), Ok(bson!({})));
        assert_eq!(
            parse(r#" { "a" : [ 1 , [ 2 , { "b" : null } ] , "x" ] , "e" : { } , "t" : true } "#),
            Ok(bson!({ "a": [1, [2, { "b": null }], "x"], "e": {}, "t": true }))
        );
    }

    #[test]
    fn strings() {
        assert_eq!(parse(r#""""#), Ok(bson!("")));
        assert_eq!(parse(r#""plain é ગુ ✓ 😀""#), Ok(bson!("plain é ગુ ✓ 😀")));
        assert_eq!(parse(r#""a\"b\\c\/d\b\f\n\r\t""#), Ok(bson!("a\"b\\c/d\u{8}\u{c}\n\r\t")));
        assert_eq!(parse(r#""éé\u0000 ""#), Ok(bson!("éé\u{0}\u{2028}")));
        assert_eq!(parse(r#""😀 and 😀""#), Ok(bson!("😀 and 😀")));
        assert_eq!(parse(r#""before\nafter é""#), Ok(bson!("before\nafter é")));
        assert_eq!(parse("\"del \u{7f} is fine\""), Ok(bson!("del \u{7f} is fine")));
    }

    #[test]
    fn array_index_keys_come_first_in_ascending_order() {
        let value =
            parse(r#"{"b":1,"2":1,"10":1,"1":1,"01":1,"-1":1,"a":1,"4294967294":1,"4294967295":1,"1.5":1,"":1}"#);
        let keys: Vec<String> = value.expect("valid JSON").as_document().expect("an object").keys().cloned().collect();
        assert_eq!(keys, ["1", "2", "10", "4294967294", "b", "01", "-1", "a", "4294967295", "1.5", ""]);

        let nested = parse(r#"{"x":{"b":1,"0":2}}"#).expect("valid JSON");
        assert_eq!(nested, bson!({ "x": { "0": 2, "b": 1 } }));
        let keys: Vec<&String> =
            nested.as_document().and_then(|x| x.get_document("x").ok()).expect("x").keys().collect();
        assert_eq!(keys, ["0", "b"]);
    }

    #[test]
    fn a_key_written_twice_keeps_its_first_position_and_last_value() {
        let value = parse(r#"{"a":1,"b":2,"a":3}"#).expect("valid JSON");
        assert_eq!(to_string(&value), r#"{"a":3,"b":2}"#);
    }

    #[test]
    fn text_which_is_not_json() {
        let cases = [
            "",
            " ",
            "{",
            "[",
            "{'a':1}",
            "{a:1}",
            "[1,]",
            "[,1]",
            "{\"a\":1,}",
            "{\"a\"}",
            "{\"a\":}",
            "{,}",
            "01",
            "1.",
            ".5",
            "1e",
            "1e+",
            "-",
            "+1",
            "1 2",
            "nul",
            "nulll",
            "tru",
            "True",
            "\u{feff}{}",
            "undefined",
            "NaN",
            "Infinity",
            "'x'",
            "\"unterminated",
            "\"bad \\x escape\"",
            "\"bad \\u12 escape\"",
            "\"raw \n newline\"",
            "\"raw \t tab\"",
            "[1] x",
            "{}{}",
        ];
        for text in cases {
            assert!(matches!(parse(text), Err(ParseError::Syntax { .. })), "{text:?}");
        }
    }

    #[test]
    fn a_surrogate_without_its_pair_is_refused() {
        for text in [r#""\ud800""#, r#""\ud800x""#, r#""\ud800A""#, r#""\udc00""#, r#""\udc00\ud800""#] {
            assert_eq!(
                parse(text).expect_err("not text").to_string().split(" in JSON").next(),
                Some("Lone surrogate in string"),
                "{text}"
            );
        }
    }

    #[test]
    fn errors_say_where() {
        assert_eq!(
            parse(r#"{"a":1,}"#).expect_err("invalid").to_string(),
            "Expected double-quoted property name in JSON at position 7"
        );
        assert_eq!(
            parse("[1 2]").expect_err("invalid").to_string(),
            "Expected ',' or ']' after array element in JSON at position 3"
        );
        assert_eq!(parse("").expect_err("invalid").to_string(), "Unexpected end of JSON input in JSON at position 0");
    }

    #[test]
    fn nesting_is_limited() {
        let deep = |depth: usize| format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        assert!(parse(&deep(MAX_DEPTH)).is_ok());
        assert!(matches!(parse(&deep(MAX_DEPTH + 1)), Err(ParseError::Syntax { .. })));
        let objects = format!("{}1{}", r#"{"a":"#.repeat(MAX_DEPTH + 1), "}".repeat(MAX_DEPTH + 1));
        assert!(matches!(parse(&objects), Err(ParseError::Syntax { .. })));
    }

    #[test]
    fn prototype_keys_are_refused_only_when_asked() {
        let forbid = ParseOptions { forbid_prototype_keys: true };
        let poisoned = [
            r#"{"__proto__":{"admin":true}}"#,
            r#"{"a":[{"b":{"__proto__":1}}]}"#,
            r#"{"constructor":{"prototype":{"admin":true}}}"#,
            r#"{"a":{"constructor":{"prototype":null}}}"#,
        ];
        for text in poisoned {
            assert_eq!(parse_with(text, forbid), Err(ParseError::ForbiddenPrototypeProperty));
            assert!(parse(text).is_ok(), "an ordinary key without the option");
        }

        let harmless = [
            r#"{"constructor":"text"}"#,
            r#"{"constructor":{"name":"x"}}"#,
            r#"{"prototype":1}"#,
            r#"{"a":"__proto__"}"#,
            r#"{"constructor":null}"#,
        ];
        for text in harmless {
            assert!(parse_with(text, forbid).is_ok());
        }
        assert_eq!(parse(r#"{"__proto__":1}"#), Ok(Bson::Document(doc! { "__proto__": 1 })));
    }

    #[test]
    fn what_is_read_is_written_back_the_same() {
        let texts = [
            r#"{"a":1,"b":[true,false,null],"c":{"d":"e"},"f":1.5,"g":-3,"h":"é ✓"}"#,
            r#"[1,2.5,"x",{"y":[]}]"#,
            r#"{"big":3000000000,"small":1e-7,"huge":1e+21}"#,
            r#"{"esc":"a\"b\\c\n\u0001"}"#,
        ];
        for text in texts {
            assert_eq!(to_string(&parse(text).expect("valid JSON")), text);
        }
    }
}
