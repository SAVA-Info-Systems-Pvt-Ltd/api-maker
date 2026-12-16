//! Values on their way between the backend and the code of an account.
//!
//! The two sides exchange JSON, and JSON has no text for `undefined`, a date, a regular expression, bytes, the
//! numbers which are not finite or the ids of MongoDB. So that a date arrives as a date, such a value is written as
//! an object with the one key `$am` which says what it is (`{"$am":"d","v":1577934245678}`); an object of the
//! account which happens to have that key is wrapped (`{"$am":"w","v":{...}}`). `assets/runner.js` reads and
//! writes the same form (`enc` / `dec`).

use am_value::json::{write_f64, write_integer, write_string};
use base64::Engine as _;
use bson::{Bson, Document, spec::BinarySubtype};

/// The largest whole number JavaScript counts exactly : 2^53.
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_992;

/// Appends a value in the form the runner reads.
pub fn write(out: &mut Vec<u8>, value: &Bson) {
    match value {
        Bson::Undefined => out.extend_from_slice(br#"{"$am":"u"}"#),
        Bson::Boolean(true) => out.extend_from_slice(b"true"),
        Bson::Boolean(false) => out.extend_from_slice(b"false"),
        Bson::String(text) | Bson::Symbol(text) => write_string(out, text),
        // The digits are written where they go : rows are full of numbers, and a text made for each costs more than
        // writing it.
        Bson::Int32(number) => write_integer(out, i64::from(*number)),
        Bson::Int64(number) if number.unsigned_abs() <= MAX_SAFE_INTEGER => write_integer(out, *number),
        // The driver of Node.js hands such a number over as a `Long` : the runner gets its digits.
        Bson::Int64(number) => tagged_as(out, "Long", &number.to_string()),
        Bson::Double(number) if number.is_finite() => write_f64(out, *number),
        Bson::Double(number) => {
            let text = if number.is_nan() {
                "NaN"
            } else if *number > 0.0 {
                "Infinity"
            } else {
                "-Infinity"
            };
            tagged_text(out, "n", text);
        }
        Bson::DateTime(date) => {
            out.extend_from_slice(br#"{"$am":"d","v":"#);
            write_integer(out, date.timestamp_millis());
            out.push(b'}');
        }
        Bson::ObjectId(id) => tagged_text(out, "o", &id.to_hex()),
        Bson::RegularExpression(regex) => {
            out.extend_from_slice(br#"{"$am":"r","v":["#);
            write_string(out, regex.pattern.as_str());
            out.push(b',');
            write_string(out, regex.options.as_str());
            out.extend_from_slice(b"]}");
        }
        Bson::Binary(binary) => tagged_text(out, "b", &base64::engine::general_purpose::STANDARD.encode(&binary.bytes)),
        Bson::Decimal128(decimal) => tagged_as(out, "Decimal128", &decimal.to_string()),
        Bson::Array(items) => {
            out.push(b'[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                write(out, item);
            }
            out.push(b']');
        }
        Bson::Document(object) => write_document(out, object),
        // What JavaScript has no value for.
        _ => out.extend_from_slice(b"null"),
    }
}

/// Appends an object in the form the runner reads.
pub fn write_document(out: &mut Vec<u8>, object: &Document) {
    let wrapped = object.contains_key("$am");
    if wrapped {
        out.extend_from_slice(br#"{"$am":"w","v":"#);
    }
    out.push(b'{');
    for (index, (key, value)) in object.iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        write_string(out, key);
        out.push(b':');
        write(out, value);
    }
    out.push(b'}');
    if wrapped {
        out.push(b'}');
    }
}

/// `{"$am":"<kind>","v":"<text>"}`
fn tagged_text(out: &mut Vec<u8>, kind: &str, text: &str) {
    out.extend_from_slice(br#"{"$am":""#);
    out.extend_from_slice(kind.as_bytes());
    out.extend_from_slice(br#"","v":"#);
    write_string(out, text);
    out.push(b'}');
}

/// `{"$am":"x","k":"<class>","v":"<text>"}` : a value of a class of the drivers, as the text it prints.
fn tagged_as(out: &mut Vec<u8>, class: &str, text: &str) {
    out.extend_from_slice(br#"{"$am":"x","k":""#);
    out.extend_from_slice(class.as_bytes());
    out.extend_from_slice(br#"","v":"#);
    write_string(out, text);
    out.push(b'}');
}

/// The value the runner wrote, as the value it stands for.
#[must_use]
pub fn read(value: Bson) -> Bson {
    match value {
        Bson::Array(items) => Bson::Array(items.into_iter().map(read).collect()),
        Bson::Document(object) => match object.get("$am") {
            Some(Bson::String(kind)) => tagged(kind.clone().as_str(), object),
            _ => Bson::Document(object.into_iter().map(|(key, value)| (key, read(value))).collect()),
        },
        other => other,
    }
}

/// The `output` of `g.res` a runner of plain JSON answered with, when it is bytes (a picture a proxy of files sends) :
/// plain JSON has nothing which stands for bytes, so every runner writes them there in the form of a run which is not
/// plain, `{"$am":"b","v":"<base64>"}`. Only there, and only in that form : anything else is what it says.
pub(crate) fn plain_output_bytes(res: &mut Document) {
    let Some(Bson::Document(output)) = res.get("output") else { return };
    let (2, Ok("b"), Ok(text)) = (output.len(), output.get_str("$am"), output.get_str("v")) else { return };
    if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(text.as_bytes()) {
        res.insert("output", Bson::Binary(bson::Binary { subtype: BinarySubtype::Generic, bytes }));
    }
}

fn tagged(kind: &str, mut object: Document) -> Bson {
    let value = object.remove("v").unwrap_or(Bson::Null);
    match (kind, value) {
        ("u", _) => Bson::Undefined,
        ("d", value) => match am_value::js::value::as_number(&value) {
            #[expect(clippy::cast_possible_truncation, reason = "the milliseconds of a date are a whole number")]
            Some(millis) if millis.is_finite() => Bson::DateTime(bson::DateTime::from_millis(millis as i64)),
            // A date which is no moment (`new Date('x')`) : JSON writes `null` for it.
            _ => Bson::Null,
        },
        ("r", Bson::Array(parts)) => {
            let part = |index: usize| parts.get(index).and_then(Bson::as_str).unwrap_or_default();
            am_value::js::value::regex(part(0), part(1))
        }
        ("b", Bson::String(text)) => match base64::engine::general_purpose::STANDARD.decode(text.as_bytes()) {
            Ok(bytes) => Bson::Binary(bson::Binary { subtype: BinarySubtype::Generic, bytes }),
            Err(_) => Bson::Null,
        },
        ("n", Bson::String(text)) => Bson::Double(match text.as_str() {
            "Infinity" => f64::INFINITY,
            "-Infinity" => f64::NEG_INFINITY,
            _ => f64::NAN,
        }),
        ("o", Bson::String(hex)) => bson::oid::ObjectId::parse_str(&hex).map_or(Bson::String(hex), Bson::ObjectId),
        // A whole number too large for a JavaScript number, and the digits of a `Long`.
        ("i", Bson::String(digits)) => digits.parse::<i64>().map_or(Bson::String(digits), Bson::Int64),
        ("x", Bson::String(text)) => match object.get_str("k").unwrap_or_default() {
            "Long" => text.parse::<i64>().map_or(Bson::String(text), Bson::Int64),
            "Decimal128" => text.parse::<bson::Decimal128>().map_or(Bson::String(text), Bson::Decimal128),
            _ => Bson::String(text),
        },
        ("w", Bson::Document(inner)) => {
            Bson::Document(inner.into_iter().map(|(key, value)| (key, read(value))).collect())
        }
        // Not a value of the runner : an object of the account which is not wrapped can not have the key.
        (_, value) => {
            object.insert("v", value);
            Bson::Document(object.into_iter().map(|(key, value)| (key, read(value))).collect())
        }
    }
}

/// What comes back of a value the code of an account was answered and handed on without looking at it
/// (`return await g.sys.db.getAll(…)`), as the backend reads it.
///
/// `value` is what the code is answered, as its text in the form of the runner ([`write`]) is read as JSON. A runner
/// of JavaScript makes values of it (`dec` : a date for `{"$am":"d",…}`), and what the code returns is written as
/// plain JSON (`JSON.stringify`) and read by the backend. This is that reading, made without the runner : a date
/// is the text `toJSON` gives it, an id its hex, what is `undefined` is no part of an object and `null` in a list,
/// a number JSON has no text for is `null`, a whole number past 2^53 its digits as a text, bytes what a `Buffer`
/// writes of itself, and the names of an object which are indexes of an array come first, as JavaScript lists them.
///
/// `None` for what is not sure : a value which is `undefined` itself, a regular expression (the engine may refuse
/// it), a whole number JavaScript holds as a `BigInt` (JSON has no text for it), and a tagged value this backend
/// does not write. Who asks then lets the runner of the code answer.
#[must_use]
pub fn handed(value: Bson) -> Option<Bson> {
    match value {
        Bson::Array(items) => items
            .into_iter()
            .map(|item| if is_undefined(&item) { Some(Bson::Null) } else { handed(item) })
            .collect::<Option<Vec<Bson>>>()
            .map(Bson::Array),
        Bson::Document(object) => match object.get("$am") {
            Some(Bson::String(kind)) => handed_tagged(kind.clone().as_str(), object),
            _ => handed_object(object),
        },
        other => Some(other),
    }
}

/// Whether a value in the form of the runner is `undefined`.
fn is_undefined(value: &Bson) -> bool {
    matches!(value, Bson::Document(object) if matches!(object.get("$am"), Some(Bson::String(kind)) if kind == "u"))
}

/// An object as JavaScript lists and writes it : without what is `undefined`, the names which are indexes of an
/// array first, in their order as numbers.
fn handed_object(object: Document) -> Option<Bson> {
    let mut indexes: Vec<(u32, String, Bson)> = Vec::new();
    let mut named = Document::new();
    for (key, value) in object {
        if is_undefined(&value) {
            continue;
        }
        let value = handed(value)?;
        match am_value::json::array_index(&key) {
            Some(index) => indexes.push((index, key, value)),
            None => {
                named.insert(key, value);
            }
        }
    }
    if indexes.is_empty() {
        return Some(Bson::Document(named));
    }
    indexes.sort_by_key(|(index, _, _)| *index);
    let mut ordered: Document = indexes.into_iter().map(|(_, key, value)| (key, value)).collect();
    ordered.extend(named);
    Some(Bson::Document(ordered))
}

/// A value the runner makes of an object with the key `$am` (`dec` of `runner.js`), as JSON writes that value.
fn handed_tagged(kind: &str, mut object: Document) -> Option<Bson> {
    // A date : the text `toJSON` gives it, `null` for one which is no moment.
    let date = |millis: i64| {
        let mut text = Vec::with_capacity(24);
        if am_value::js::date::write_iso_string(&mut text, millis) {
            String::from_utf8(text).ok().map(Bson::String)
        } else {
            Some(Bson::Null)
        }
    };
    match (kind, object.get("v")) {
        ("d", Some(Bson::Null)) => Some(Bson::Null),
        ("d", Some(Bson::Int32(millis))) => date(i64::from(*millis)),
        ("d", Some(Bson::Int64(millis))) => date(*millis),
        // A number is read as JavaScript reads it : past 32 bits it is a double. A `Date` drops what is less than
        // a millisecond, and holds no moment further than 8.64e15 of them from 1970.
        ("d", Some(Bson::Double(millis))) => {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_precision_loss,
                reason = "a whole number of milliseconds within what a Date holds"
            )]
            let held = (millis.is_finite() && millis.abs() <= am_value::js::date::MAX_TIME as f64)
                .then(|| millis.trunc() as i64);
            held.map_or(Some(Bson::Null), date)
        }
        // An id of MongoDB : its 24 hex digits, which every class of such ids writes of itself.
        ("o", Some(Bson::String(hex)))
            if hex.len() == 24 && hex.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')) =>
        {
            Some(Bson::String(hex.clone()))
        }
        // A number which is not finite : `null`.
        ("n", Some(Bson::String(text))) if matches!(text.as_str(), "NaN" | "Infinity" | "-Infinity") => {
            Some(Bson::Null)
        }
        // A value of a class of the drivers : the text it prints.
        ("x", Some(Bson::String(text))) => Some(Bson::String(text.clone())),
        // Bytes : a `Buffer`, which writes its kind and its bytes.
        ("b", Some(Bson::String(text))) => {
            let bytes = base64::engine::general_purpose::STANDARD.decode(text.as_bytes()).ok()?;
            let data: Vec<Bson> = bytes.into_iter().map(|byte| Bson::Int32(i32::from(byte))).collect();
            let mut buffer = Document::new();
            buffer.insert("type", "Buffer");
            buffer.insert("data", data);
            Some(Bson::Document(buffer))
        }
        // An object of the account which has the key itself.
        ("w", Some(Bson::Document(_))) => match object.remove("v") {
            Some(Bson::Document(inner)) => handed_object(inner),
            _ => None,
        },
        // `undefined` itself, a regular expression, a `BigInt`, and what this backend does not write so.
        ("u" | "d" | "o" | "n" | "x" | "b" | "w" | "r" | "i", _) => None,
        // Not a value of the runner : an object like any other, which the runner leaves what it is.
        _ => handed_object(object),
    }
}

/// [`handed`] for a list of rows, from text to text : `tagged` is the JSON the code is answered (in the form of the
/// runner, as this backend writes it : nothing between its tokens), and what is given is the JSON which comes back
/// of it when the code hands it on without looking at it, with the number of its rows. Nothing is made of the rows
/// on the way : they are read once and written as they are read.
///
/// `None` where [`handed`] gives none, and for what is left to it : an answer which is no list, a name which is an
/// index of an array (JavaScript lists those first), a text which is not written the way this backend writes.
#[must_use]
pub fn handed_text(tagged: &[u8]) -> Option<(Vec<u8>, usize)> {
    let mut out = Vec::with_capacity(tagged.len());
    let mut scan = Scan { bytes: tagged, at: 0 };
    let rows = scan.list(&mut out, 0)?;
    (scan.at == tagged.len()).then_some((out, rows))
}

/// How deep rows are read as text : deeper ones are left to [`handed`].
const HANDED_DEPTH: usize = 64;

/// Reads JSON in the form of the runner from its start, and writes what comes back of it ([`handed_text`]).
struct Scan<'a> {
    bytes: &'a [u8],
    at: usize,
}

/// What a value was, once it was read.
enum Read {
    /// A value, which was written.
    Written,
    /// `undefined` : nothing was written. It is no part of an object, and `null` in a list.
    Undefined,
}

impl<'a> Scan<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    /// The bytes which follow are these : they are passed.
    fn take(&mut self, expected: &[u8]) -> bool {
        let found = self.bytes.get(self.at..).is_some_and(|rest| rest.starts_with(expected));
        if found {
            self.at += expected.len();
        }
        found
    }

    /// A text, with its quotes : as it is written.
    fn text(&mut self) -> Option<&'a [u8]> {
        let start = self.at;
        if self.peek()? != b'"' {
            return None;
        }
        let mut at = start + 1;
        loop {
            match *self.bytes.get(at)? {
                b'"' => break,
                b'\\' => at += 2,
                _ => at += 1,
            }
        }
        self.at = at + 1;
        self.bytes.get(start..=at)
    }

    /// A number, as it is written.
    fn number(&mut self) -> Option<&'a [u8]> {
        let start = self.at;
        while self.peek().is_some_and(|byte| matches!(byte, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')) {
            self.at += 1;
        }
        (self.at > start).then(|| &self.bytes[start..self.at])
    }

    fn value(&mut self, out: &mut Vec<u8>, depth: usize) -> Option<Read> {
        match self.peek()? {
            b'"' => out.extend_from_slice(self.text()?),
            b'{' => return self.object(out, depth),
            b'[' => {
                self.list(out, depth)?;
            }
            b't' if self.take(b"true") => out.extend_from_slice(b"true"),
            b'f' if self.take(b"false") => out.extend_from_slice(b"false"),
            b'n' if self.take(b"null") => out.extend_from_slice(b"null"),
            b'-' | b'0'..=b'9' => out.extend_from_slice(self.number()?),
            _ => return None,
        }
        Some(Read::Written)
    }

    /// A list : how many items it has.
    fn list(&mut self, out: &mut Vec<u8>, depth: usize) -> Option<usize> {
        if depth > HANDED_DEPTH || !self.take(b"[") {
            return None;
        }
        out.push(b'[');
        let mut items = 0;
        if self.take(b"]") {
            out.push(b']');
            return Some(0);
        }
        loop {
            if items > 0 {
                out.push(b',');
            }
            if matches!(self.value(out, depth + 1)?, Read::Undefined) {
                out.extend_from_slice(b"null");
            }
            items += 1;
            if self.take(b"]") {
                out.push(b']');
                return Some(items);
            }
            if !self.take(b",") {
                return None;
            }
        }
    }

    /// An object : one of the account, or a value which says what it is (`{"$am":"d","v":…}`).
    fn object(&mut self, out: &mut Vec<u8>, depth: usize) -> Option<Read> {
        if depth > HANDED_DEPTH || !self.take(b"{") {
            return None;
        }
        if !self.take(br#""$am":""#) {
            return self.members(out, depth).map(|()| Read::Written);
        }
        let kind = self.peek()?;
        self.at += 1;
        if !self.take(b"\"") {
            return None;
        }
        match kind {
            b'u' => return self.take(b"}").then_some(Read::Undefined),
            // A date : the text `toJSON` gives it, `null` for one which is no moment.
            b'd' => {
                if !self.take(br#","v":"#) {
                    return None;
                }
                if self.take(b"null") {
                    out.extend_from_slice(b"null");
                } else {
                    let millis: f64 = std::str::from_utf8(self.number()?).ok()?.parse().ok()?;
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_precision_loss,
                        reason = "a whole number of milliseconds within what a Date holds"
                    )]
                    let held = (millis.is_finite() && millis.abs() <= am_value::js::date::MAX_TIME as f64)
                        .then(|| millis.trunc() as i64);
                    out.push(b'"');
                    if held.is_some_and(|millis| am_value::js::date::write_iso_string(out, millis)) {
                        out.push(b'"');
                    } else {
                        out.pop();
                        out.extend_from_slice(b"null");
                    }
                }
            }
            // An id of MongoDB : its 24 hex digits.
            b'o' => {
                if !self.take(br#","v":"#) {
                    return None;
                }
                let hex = self.text()?;
                if hex.len() != 26 || !hex[1..25].iter().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')) {
                    return None;
                }
                out.extend_from_slice(hex);
            }
            // A number which is not finite : `null`.
            b'n' => {
                if !(self.take(br#","v":"NaN""#)
                    || self.take(br#","v":"Infinity""#)
                    || self.take(br#","v":"-Infinity""#))
                {
                    return None;
                }
                out.extend_from_slice(b"null");
            }
            // A value of a class of the drivers : the text it prints.
            b'x' => {
                if !self.take(br#","k":"#) {
                    return None;
                }
                self.text()?;
                if !self.take(br#","v":"#) {
                    return None;
                }
                out.extend_from_slice(self.text()?);
            }
            // Bytes : a `Buffer`, which writes its kind and its bytes.
            b'b' => {
                if !self.take(br#","v":"#) {
                    return None;
                }
                let text = self.text()?;
                let bytes = base64::engine::general_purpose::STANDARD.decode(&text[1..text.len() - 1]).ok()?;
                out.extend_from_slice(br#"{"type":"Buffer","data":["#);
                for (index, byte) in bytes.iter().enumerate() {
                    if index > 0 {
                        out.push(b',');
                    }
                    out.extend_from_slice(byte.to_string().as_bytes());
                }
                out.extend_from_slice(b"]}");
            }
            // An object of the account which has the key itself.
            b'w' => {
                if !self.take(br#","v":{"#) {
                    return None;
                }
                self.members(out, depth + 1)?;
            }
            // A regular expression, a `BigInt`, what this backend does not write so.
            _ => return None,
        }
        self.take(b"}").then_some(Read::Written)
    }

    /// The names and values of an object of the account, after its `{` and up to its `}`.
    fn members(&mut self, out: &mut Vec<u8>, depth: usize) -> Option<()> {
        out.push(b'{');
        if self.take(b"}") {
            out.push(b'}');
            return Some(());
        }
        let mut written = false;
        loop {
            let name = self.text()?;
            // A name which is an index of an array is listed before the others by JavaScript, and one which is
            // written with `\` is not looked into here : both are left to who reads the rows as values.
            let inside = &name[1..name.len() - 1];
            if inside.contains(&b'\\')
                || std::str::from_utf8(inside).ok().is_none_or(|inside| am_value::json::array_index(inside).is_some())
            {
                return None;
            }
            if !self.take(b":") {
                return None;
            }
            let before = out.len();
            if written {
                out.push(b',');
            }
            out.extend_from_slice(name);
            out.push(b':');
            match self.value(out, depth + 1)? {
                Read::Written => written = true,
                // What is `undefined` is no part of an object.
                Read::Undefined => out.truncate(before),
            }
            if self.take(b"}") {
                out.push(b'}');
                return Some(());
            }
            if !self.take(b",") {
                return None;
            }
        }
    }
}

/// [`read`] of a list, from text to text : `tagged` is the JSON of a list in the form of the runner, as a runner of
/// JavaScript writes it (`JSON.stringify` of what `enc` made of the values : nothing between its tokens), and what is
/// given is the JSON this backend writes of the values it stands for (`am_value::json::write_bson` of what [`read`]
/// makes of it as `am_value::json::parse` reads it), with the number of its items. Nothing is made of the items on the
/// way : they are read once, and written as they are read. A date is written as the text of its moment, an id as its
/// hex, what is `undefined` is no part of an object and `null` in a list.
///
/// `None` for what is not sure, which is then read into values : a text which is not written the way `JSON.stringify`
/// writes it (spaces, an escape it does not write, bytes which are no UTF-8, a number JSON has no text for), an object
/// with a name written twice, or with `\` in it, or with an index of an array after another name (the reader moves
/// those first), the name `$am` where no value of the runner stands, a regular expression, a tagged value this backend
/// does not read, and what is nested deeper than [`HANDED_DEPTH`].
#[must_use]
pub fn read_text(tagged: &[u8]) -> Option<(Vec<u8>, usize)> {
    // The texts in it are copied as they are : they have to be text.
    std::str::from_utf8(tagged).ok()?;
    let mut out = Vec::with_capacity(tagged.len());
    let mut scan = Retext { bytes: tagged, at: 0, names: Vec::new() };
    let items = scan.list(&mut out, 0)?;
    (scan.at == tagged.len()).then_some((out, items))
}

/// Reads JSON in the form of the runner as `JSON.stringify` writes it, and writes what this backend writes of the
/// values it stands for ([`read_text`]).
struct Retext<'a> {
    bytes: &'a [u8],
    at: usize,
    /// The names of the objects which are being read, the ones of the inner objects last : a name an object has twice
    /// is found.
    names: Vec<&'a [u8]>,
}

impl<'a> Retext<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    /// The bytes which follow are these : they are passed.
    fn take(&mut self, expected: &[u8]) -> bool {
        let found = self.bytes.get(self.at..).is_some_and(|rest| rest.starts_with(expected));
        if found {
            self.at += expected.len();
        }
        found
    }

    /// A text, with its quotes, when it is written the way `JSON.stringify` writes it, which is the way this backend
    /// writes it again ([`write_string`]) : no escape but `\"`, `\\`, `\b`, `\f`, `\n`, `\r`, `\t`, and `\u00xx` for the
    /// other characters below U+0020. (Half of a pair of UTF-16 is written `\udxxx` : the reader refuses it.)
    fn text(&mut self) -> Option<&'a [u8]> {
        let start = self.at;
        if self.peek()? != b'"' {
            return None;
        }
        let mut at = start + 1;
        loop {
            match *self.bytes.get(at)? {
                b'"' => break,
                b'\\' => {
                    at += match self.bytes.get(at + 1..at + 6) {
                        Some([b'"' | b'\\' | b'b' | b'f' | b'n' | b'r' | b't', ..]) => 2,
                        // (The ones which have a letter of their own are written with it.)
                        Some([b'u', b'0', b'0', b'0', b'8' | b'9' | b'a' | b'c' | b'd']) => return None,
                        Some([b'u', b'0', b'0', b'0' | b'1', b'0'..=b'9' | b'a'..=b'f']) => 6,
                        // At the end of the text a short escape is all there is room for.
                        None if matches!(
                            self.bytes.get(at + 1),
                            Some(b'"' | b'\\' | b'b' | b'f' | b'n' | b'r' | b't')
                        ) =>
                        {
                            2
                        }
                        _ => return None,
                    };
                }
                0..=0x1f => return None,
                _ => at += 1,
            }
        }
        self.at = at + 1;
        self.bytes.get(start..=at)
    }

    /// What is inside the quotes of a text, when nothing in it is escaped : it is the text it says.
    fn plain_text(&mut self) -> Option<(&'a [u8], &'a [u8])> {
        let text = self.text()?;
        let inside = text.get(1..text.len() - 1)?;
        (!inside.contains(&b'\\')).then_some((text, inside))
    }

    /// A number as the reader of this backend takes it (`-? (0 | [1-9] digits) (. digits)? ([eE] [+-]? digits)?`), and
    /// whether it is a whole number of the 32 bit integers it reads without reading a float.
    fn literal(&mut self) -> Option<(&'a [u8], bool)> {
        let start = self.at;
        let digits = |scan: &mut Self| {
            let from = scan.at;
            while scan.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                scan.at += 1;
            }
            scan.at > from
        };
        self.take(b"-");
        match self.peek()? {
            b'0' => self.at += 1,
            b'1'..=b'9' => {
                digits(self);
            }
            _ => return None,
        }
        let mut whole = true;
        if self.take(b".") {
            whole = false;
            if !digits(self) {
                return None;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            whole = false;
            self.at += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            if !digits(self) {
                return None;
            }
        }
        let literal = &self.bytes[start..self.at];
        Some((literal, whole && literal.len() <= 9 && literal != b"-0"))
    }

    /// A number, as this backend writes the number it is read into : the text `JSON.stringify` wrote of it, but for
    /// what JavaScript writes another way (`-0`, `1.0`, `1e2`, which no runner of JavaScript writes).
    fn number(&mut self, out: &mut Vec<u8>) -> Option<()> {
        let (literal, short) = self.literal()?;
        if short {
            out.extend_from_slice(literal);
        } else {
            write_f64(out, std::str::from_utf8(literal).ok()?.parse().ok()?);
        }
        Some(())
    }

    fn value(&mut self, out: &mut Vec<u8>, depth: usize) -> Option<Read> {
        match self.peek()? {
            b'"' => out.extend_from_slice(self.text()?),
            b'{' => return self.object(out, depth),
            b'[' => {
                self.list(out, depth)?;
            }
            b't' if self.take(b"true") => out.extend_from_slice(b"true"),
            b'f' if self.take(b"false") => out.extend_from_slice(b"false"),
            b'n' if self.take(b"null") => out.extend_from_slice(b"null"),
            b'-' | b'0'..=b'9' => self.number(out)?,
            _ => return None,
        }
        Some(Read::Written)
    }

    /// A list : how many items it has.
    fn list(&mut self, out: &mut Vec<u8>, depth: usize) -> Option<usize> {
        if depth > HANDED_DEPTH || !self.take(b"[") {
            return None;
        }
        out.push(b'[');
        let mut items = 0;
        if self.take(b"]") {
            out.push(b']');
            return Some(0);
        }
        loop {
            if items > 0 {
                out.push(b',');
            }
            if matches!(self.value(out, depth + 1)?, Read::Undefined) {
                out.extend_from_slice(b"null");
            }
            items += 1;
            if self.take(b"]") {
                out.push(b']');
                return Some(items);
            }
            if !self.take(b",") {
                return None;
            }
        }
    }

    /// An object : one of the account, or a value which says what it is (`{"$am":"d","v":…}`), written the way `enc`
    /// of `runner.js` writes it.
    fn object(&mut self, out: &mut Vec<u8>, depth: usize) -> Option<Read> {
        if depth > HANDED_DEPTH || !self.take(b"{") {
            return None;
        }
        if !self.take(br#""$am":""#) {
            return self.members(out, depth, false).map(|()| Read::Written);
        }
        let kind = self.peek()?;
        self.at += 1;
        if !self.take(b"\"") {
            return None;
        }
        if kind == b'u' {
            return self.take(b"}").then_some(Read::Undefined);
        }
        if kind == b'x' {
            self.class_value(out)?;
            return self.take(b"}").then_some(Read::Written);
        }
        if !self.take(br#","v":"#) {
            return None;
        }
        match kind {
            // A date : the text of its moment, `null` for one which is none (or which a date can not hold).
            b'd' if self.take(b"null") => out.extend_from_slice(b"null"),
            b'd' => {
                let (literal, _) = self.literal()?;
                let millis: f64 = std::str::from_utf8(literal).ok()?.parse().ok()?;
                if millis.is_finite() {
                    #[expect(clippy::cast_possible_truncation, reason = "as `read` takes the milliseconds of a date")]
                    am_value::json::write_date(out, millis as i64);
                } else {
                    out.extend_from_slice(b"null");
                }
            }
            // An id of MongoDB : its hex, in small letters. What is no id is the text it is.
            b'o' => {
                let text = self.text()?;
                let inside = text.get(1..text.len() - 1)?;
                if inside.len() == 24 && inside.iter().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')) {
                    out.extend_from_slice(text);
                } else if inside.contains(&b'\\') {
                    return None;
                } else {
                    match bson::oid::ObjectId::parse_str(std::str::from_utf8(inside).ok()?) {
                        Ok(id) => am_value::json::write_object_id(out, id.bytes()),
                        Err(_) => out.extend_from_slice(text),
                    }
                }
            }
            // A number which is not finite, whatever its text : `null`.
            b'n' => {
                self.text()?;
                out.extend_from_slice(b"null");
            }
            // Bytes : their Base64 as this backend writes it, `null` for a text which is none.
            b'b' => {
                let (_, inside) = self.plain_text()?;
                match base64::engine::general_purpose::STANDARD.decode(inside) {
                    Ok(bytes) => am_value::json::write_binary(out, BinarySubtype::Generic, &bytes),
                    Err(_) => out.extend_from_slice(b"null"),
                }
            }
            // A whole number too large for a JavaScript number : a 64 bit integer, or the text of its digits.
            b'i' => {
                let (text, inside) = self.plain_text()?;
                match std::str::from_utf8(inside).ok()?.parse::<i64>() {
                    Ok(number) => am_value::json::write_i64(out, number),
                    Err(_) => out.extend_from_slice(text),
                }
            }
            // An object of the account which has the key itself.
            b'w' => {
                if !self.take(b"{") {
                    return None;
                }
                self.members(out, depth + 1, true)?;
            }
            // A regular expression, and what this backend does not read so.
            _ => return None,
        }
        self.take(b"}").then_some(Read::Written)
    }

    /// A value of a class of the drivers, after its `"$am":"x"` : `,"k":"<class>","v":"<the text it prints>"`. A
    /// `Long` is the 64 bit integer it says, a `Decimal128` the decimal, anything else its text.
    fn class_value(&mut self, out: &mut Vec<u8>) -> Option<()> {
        if !self.take(br#","k":"#) {
            return None;
        }
        let (_, class) = self.plain_text()?;
        if !self.take(br#","v":"#) {
            return None;
        }
        let text = self.text()?;
        let inside = text.get(1..text.len() - 1)?;
        let read = || (!inside.contains(&b'\\')).then(|| std::str::from_utf8(inside).ok()).flatten();
        match class {
            b"Long" => match read()?.parse::<i64>() {
                Ok(number) => am_value::json::write_i64(out, number),
                Err(_) => out.extend_from_slice(text),
            },
            b"Decimal128" => match read()?.parse::<bson::Decimal128>() {
                Ok(decimal) => am_value::json::write_bson(out, &Bson::Decimal128(decimal)),
                Err(_) => out.extend_from_slice(text),
            },
            _ => out.extend_from_slice(text),
        }
        Some(())
    }

    /// The names and values of an object, after its `{` and up to its `}`, as the reader of this backend leaves them.
    /// `am` : the object is one of the account which has the name `$am` itself (it came wrapped).
    fn members(&mut self, out: &mut Vec<u8>, depth: usize, am: bool) -> Option<()> {
        out.push(b'{');
        if self.take(b"}") {
            out.push(b'}');
            return Some(());
        }
        let first = self.names.len();
        let mut last_index = None;
        let mut named = false;
        let mut written = false;
        loop {
            let (name, inside) = self.plain_text()?;
            if inside == b"$am" && !am {
                return None;
            }
            // The reader lists the names which are indexes of an array first, in their order : they have to stand so.
            let index = inside
                .first()
                .is_some_and(u8::is_ascii_digit)
                .then(|| std::str::from_utf8(inside).ok().and_then(am_value::json::array_index))
                .flatten();
            match index {
                Some(index) => {
                    if named || last_index.is_some_and(|last| last >= index) {
                        return None;
                    }
                    last_index = Some(index);
                }
                None => {
                    // A name written twice is one name for the reader, at the first place, with the last value.
                    if self.names[first..].contains(&inside) {
                        return None;
                    }
                    self.names.push(inside);
                    named = true;
                }
            }
            if !self.take(b":") {
                return None;
            }
            let before = out.len();
            if written {
                out.push(b',');
            }
            out.extend_from_slice(name);
            out.push(b':');
            match self.value(out, depth + 1)? {
                Read::Written => written = true,
                // What is `undefined` is no part of an object.
                Read::Undefined => out.truncate(before),
            }
            if self.take(b"}") {
                out.push(b'}');
                self.names.truncate(first);
                return Some(());
            }
            if !self.take(b",") {
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bson::{bson, doc};

    use super::*;

    fn written(value: &Bson) -> String {
        let mut out = Vec::new();
        write(&mut out, value);
        String::from_utf8(out).unwrap_or_default()
    }

    fn round_trip(value: &Bson) -> Bson {
        read(am_value::json::parse(&written(value)).unwrap_or(Bson::Null))
    }

    #[test]
    fn plain_values_are_plain_json() {
        let value = bson!({ "a": 1, "b": [true, null, "x", 1.5], "c": { "d": "é" } });
        assert_eq!(written(&value), r#"{"a":1,"b":[true,null,"x",1.5],"c":{"d":"é"}}"#);
        assert_eq!(round_trip(&value), value);
    }

    #[test]
    fn values_json_has_no_text_for_say_what_they_are() {
        let id = bson::oid::ObjectId::parse_str("608ea15e890e0c4d20101a4d").unwrap_or_default();
        let value = doc! {
            "nothing": Bson::Undefined,
            "at": bson::DateTime::from_millis(1_577_934_245_678),
            "id": id,
            "pattern": am_value::js::value::regex("^a", "i"),
            "bytes": bson::Binary { subtype: BinarySubtype::Generic, bytes: vec![1, 2, 255] },
            "infinite": f64::INFINITY,
            "negative": f64::NEG_INFINITY,
            "long": 9_007_199_254_740_993_i64,
            "list": [Bson::Undefined, bson::DateTime::from_millis(0)],
        };
        assert_eq!(
            written(&Bson::Document(value.clone())),
            concat!(
                r#"{"nothing":{"$am":"u"},"at":{"$am":"d","v":1577934245678},"#,
                r#""id":{"$am":"o","v":"608ea15e890e0c4d20101a4d"},"pattern":{"$am":"r","v":["^a","i"]},"#,
                r#""bytes":{"$am":"b","v":"AQL/"},"infinite":{"$am":"n","v":"Infinity"},"#,
                r#""negative":{"$am":"n","v":"-Infinity"},"long":{"$am":"x","k":"Long","v":"9007199254740993"},"#,
                r#""list":[{"$am":"u"},{"$am":"d","v":0}]}"#
            )
        );
        assert_eq!(round_trip(&Bson::Document(value.clone())), Bson::Document(value));
        assert!(matches!(round_trip(&Bson::Double(f64::NAN)), Bson::Double(number) if number.is_nan()));
    }

    #[test]
    fn whole_numbers_and_dates_are_written_with_the_digits_of_their_text() {
        let safe = i64::try_from(MAX_SAFE_INTEGER).unwrap_or(i64::MAX);
        for number in [0, 1, -1, 9, 10, -10, 999, 1000, i64::from(i32::MIN), i64::from(i32::MAX), safe, -safe] {
            if let Ok(small) = i32::try_from(number) {
                assert_eq!(written(&Bson::Int32(small)), small.to_string());
            }
            assert_eq!(written(&Bson::Int64(number)), number.to_string());
            let date = Bson::DateTime(bson::DateTime::from_millis(number));
            assert_eq!(written(&date), format!(r#"{{"$am":"d","v":{number}}}"#));
        }
        // Past 2^53 a whole number is a `Long` of the driver, as before.
        assert_eq!(written(&Bson::Int64(safe + 1)), format!(r#"{{"$am":"x","k":"Long","v":"{}"}}"#, safe + 1));
        assert_eq!(written(&Bson::Int64(i64::MIN)), format!(r#"{{"$am":"x","k":"Long","v":"{}"}}"#, i64::MIN));
    }

    /// What `handed` makes of a value, from the text the runner is sent of it.
    fn handed_of(value: &Bson) -> Option<String> {
        let read = am_value::json::parse(&written(value)).unwrap_or(Bson::Null);
        handed(read).map(|handed| am_value::json::to_string(&handed))
    }

    #[test]
    fn what_is_handed_back_unseen_is_read_as_the_runner_would_have_written_it() {
        let id = bson::oid::ObjectId::parse_str("608ea15e890e0c4d20101a4d").unwrap_or_default();
        let rows = bson!([
            { "_id": id, "name": "Ä \"q\"", "at": bson::DateTime::from_millis(1_577_934_245_678), "n": 5, "price": 1.5, "big": 9_007_199_254_740_992_i64, "ok": true, "none": null },
            { "nothing": Bson::Undefined, "list": [1, Bson::Undefined, { "deep": Bson::Undefined, "kept": 1 }], "after": 2 },
        ]);
        assert_eq!(
            handed_of(&rows).as_deref(),
            Some(concat!(
                r#"[{"_id":"608ea15e890e0c4d20101a4d","name":"Ä \"q\"","at":"2020-01-02T03:04:05.678Z","n":5,"price":1.5,"big":9007199254740992,"ok":true,"none":null},"#,
                r#"{"list":[1,null,{"kept":1}],"after":2}]"#
            ))
        );
        // A date which is no moment a `Date` holds, and the years which have six digits.
        let dates = bson!({ "far": bson::DateTime::from_millis(i64::MAX), "edge": bson::DateTime::from_millis(8_640_000_000_000_000), "before": bson::DateTime::from_millis(-62_198_755_200_000), "year0": bson::DateTime::from_millis(-62_167_219_200_000) });
        assert_eq!(
            handed_of(&dates).as_deref(),
            Some(
                r#"{"far":null,"edge":"+275760-09-13T00:00:00.000Z","before":"-000001-01-01T00:00:00.000Z","year0":"0000-01-01T00:00:00.000Z"}"#
            )
        );
        // Numbers JSON has no text for, a whole number past 2^53 (the digits of a `Long`), a decimal, bytes.
        let rare = bson!({
            "nan": f64::NAN, "inf": f64::INFINITY, "zero": -0.0, "long": 9_007_199_254_740_993_i64, "least": i64::MIN,
            "decimal": "12.50".parse::<bson::Decimal128>().unwrap_or_else(|_| bson::Decimal128::from_bytes([0; 16])),
            "bytes": bson::Binary { subtype: BinarySubtype::Generic, bytes: vec![1, 2, 255] }, "none": bson::Binary { subtype: BinarySubtype::Generic, bytes: Vec::new() },
            "symbol": Bson::Symbol("sym".to_owned()), "max": Bson::MaxKey,
        });
        assert_eq!(
            handed_of(&rare).as_deref(),
            Some(concat!(
                r#"{"nan":null,"inf":null,"zero":0,"long":"9007199254740993","least":"-9223372036854775808","decimal":"12.50","#,
                r#""bytes":{"type":"Buffer","data":[1,2,255]},"none":{"type":"Buffer","data":[]},"symbol":"sym","max":null}"#
            ))
        );
        // The names which are indexes of an array come first, in their order : JavaScript lists them so.
        let indexed = bson!({ "b": 1, "10": 2, "2": 3, "a": { "z": 1, "0": 2 }, "01": 4, "4294967295": 5, "-1": 6 });
        assert_eq!(
            handed_of(&indexed).as_deref(),
            Some(r#"{"2":3,"10":2,"b":1,"a":{"0":2,"z":1},"01":4,"4294967295":5,"-1":6}"#)
        );
        // An object of the account which has the key of the runner itself is what it is, whatever it says.
        let own =
            bson!({ "$am": "d", "v": 5, "inner": { "$am": "u" }, "list": [{ "$am": "o", "v": "x" }, { "$am": 1 }] });
        assert_eq!(
            handed_of(&own).as_deref(),
            Some(r#"{"$am":"d","v":5,"inner":{"$am":"u"},"list":[{"$am":"o","v":"x"},{"$am":1}]}"#)
        );
        // What is not sure : the runner answers.
        assert_eq!(handed_of(&Bson::Undefined), None);
        assert_eq!(handed_of(&bson!({ "pattern": am_value::js::value::regex("^a", "i") })), None);
        assert_eq!(handed_of(&bson!([[{ "deep": am_value::js::value::regex("(", "") }]])), None);
        // What this backend never writes so : a tag it does not know is an object like any other, and a tag it knows
        // with a value which is not the one of its kind is not sure.
        let parse = |text: &str| am_value::json::parse(text).unwrap_or(Bson::Null);
        assert_eq!(
            handed(parse(r#"{"a":{"$am":"zz","v":{"$am":"u"},"k":1}}"#))
                .map(|value| am_value::json::to_string(&value))
                .as_deref(),
            Some(r#"{"a":{"$am":"zz","k":1}}"#)
        );
        assert_eq!(
            handed(parse(r#"[{"$am":"d","v":1.5},{"$am":"d","v":-0.5},{"$am":"d","v":1e300}]"#))
                .map(|value| am_value::json::to_string(&value))
                .as_deref(),
            Some(r#"["1970-01-01T00:00:00.001Z","1970-01-01T00:00:00.000Z",null]"#)
        );
        for unsure in [
            r#"{"$am":"i","v":"5"}"#,
            r#"{"$am":"d","v":"2020"}"#,
            r#"{"$am":"d","v":true}"#,
            r#"{"$am":"o","v":"XYZ"}"#,
            r#"{"$am":"n","v":"5"}"#,
            r#"{"$am":"x","v":5}"#,
            r#"{"$am":"b","v":"*"}"#,
            r#"{"$am":"w","v":5}"#,
            r#"{"$am":"d"}"#,
        ] {
            assert_eq!(handed(parse(&format!("[{unsure}]"))), None, "{unsure}");
        }
        // Values which are no object are what they were read as.
        for plain in [bson!(5), bson!("text"), bson!(true), Bson::Null, bson!(1.25), bson!([])] {
            assert_eq!(handed(plain.clone()), Some(plain));
        }
    }

    #[test]
    fn an_object_with_the_key_of_the_runner_is_wrapped() {
        let value = bson!({ "$am": "d", "v": 5, "inner": { "$am": "u" } });
        assert_eq!(written(&value), r#"{"$am":"w","v":{"$am":"d","v":5,"inner":{"$am":"w","v":{"$am":"u"}}}}"#);
        assert_eq!(round_trip(&value), value);
    }

    use bson::{Binary, DateTime, oid::ObjectId};

    /// Numbers which look random and are the same every time.
    struct Random(u64);
    impl Random {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, limit: u64) -> u64 {
            self.next() % limit
        }
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss,
        reason = "random values"
    )]
    fn value(random: &mut Random, depth: u32) -> Bson {
        let texts = ["", "a", "Ä€ ok", "\"q\"", "line\nbreak", "😀", "\u{0}inside", "tab\t", "\u{7f}\u{1f}", "$am"];
        match random.below(if depth > 3 { 11 } else { 14 }) {
            0 => Bson::Double(f64::from_bits(random.next())),
            1 => Bson::Double((random.below(2_000_001) as f64 - 1_000_000.0) / 8.0),
            2 => Bson::String(texts[random.below(texts.len() as u64) as usize].to_owned()),
            3 => Bson::Boolean(random.below(2) == 1),
            4 => Bson::Null,
            5 => Bson::Undefined,
            6 => Bson::Int32(random.next() as i32),
            7 => Bson::Int64(random.next() as i64 >> random.below(64)),
            8 => Bson::ObjectId(ObjectId::from_bytes(
                random.next().to_le_bytes().repeat(2)[..12].try_into().unwrap_or_default(),
            )),
            9 => Bson::DateTime(DateTime::from_millis(random.next() as i64 >> random.below(64))),
            10 => Bson::Double([f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.0][random.below(4) as usize]),
            11 => Bson::Document(document(random, depth + 1)),
            12 => Bson::Array((0..random.below(5)).map(|_| value(random, depth + 1)).collect()),
            _ => Bson::Binary(Binary {
                subtype: if random.below(2) == 0 { BinarySubtype::Generic } else { BinarySubtype::Uuid },
                bytes: (0..random.below(20)).map(|_| random.next() as u8).collect(),
            }),
        }
    }
    fn document(random: &mut Random, depth: u32) -> Document {
        let mut document = Document::new();
        for position in 0..random.below(12) {
            let name = match random.below(8) {
                0 => format!("{position}"),
                1 => format!("n{position} é"),
                2 if random.below(4) == 0 => "$am".to_owned(),
                _ => format!("field_{position}"),
            };
            document.insert(name, value(random, depth));
        }
        document
    }

    /// Rows which are handed back as text are the rows which are handed back as values ([`handed`], which is held
    /// against the runner of Node.js in `am-core`) : and where the values are none, the text is none.
    #[test]
    fn rows_handed_back_as_text_are_the_rows_handed_back_as_values() {
        let mut random = Random(0x9E37_79B9_7F4A_7C15);
        let (mut as_text, mut as_values, mut neither) = (0, 0, 0);
        for round in 0..6000 {
            let rows: Vec<Bson> = (0..random.below(4))
                .map(|_| {
                    if random.below(8) == 0 { value(&mut random, 0) } else { Bson::Document(document(&mut random, 0)) }
                })
                .collect();
            let tagged = written(&Bson::Array(rows.clone()));
            let of_values = handed(am_value::json::parse(&tagged).unwrap_or(Bson::Null));
            match handed_text(tagged.as_bytes()) {
                Some((text, count)) => {
                    as_text += 1;
                    let text = String::from_utf8(text).unwrap_or_default();
                    assert_eq!(count, rows.len(), "{tagged}");
                    assert_eq!(am_value::json::parse(&text).ok(), of_values, "round {round} : {tagged} → {text}");
                    // And it is the text JSON writes of those values : nothing is written again when it goes out.
                    assert_eq!(
                        Some(text),
                        of_values.as_ref().map(am_value::json::to_string),
                        "round {round} : {tagged}"
                    );
                }
                None if of_values.is_some() => as_values += 1,
                None => neither += 1,
            }
        }
        // Half of these rows go as text ; the ones with a name which is an index of an array (one name in eight here)
        // or with the name `$am` go as values. (What is never handed back is below.)
        assert!(
            as_text > 2000 && as_values > 2000 && neither == 0,
            "{as_text} as text, {as_values} as values, {neither} not at all"
        );
        // What is no list, or not written the way this backend writes, is left to the values.
        for other in [
            r#"{"a":1}"#,
            r#"{"$am":"d","v":5}"#,
            "5",
            "null",
            r#""text""#,
            "[1, 2]",
            "[1,2] ",
            "[1,2",
            r#"[{"a":1,}]"#,
            r#"[{"$am":"q"}]"#,
            r#"[{"$am":"i","v":"5"}]"#,
            r#"[{"$am":"r","v":["a","g"]}]"#,
            r#"[{"1":2}]"#,
            r#"[{"a\u0062":2}]"#,
            r#"[{"line\nbreak":2}]"#,
            "",
        ] {
            assert_eq!(handed_text(other.as_bytes()), None, "{other}");
        }
        let (text, rows) = handed_text(br#"[{"_id":{"$am":"o","v":"608ea15e890e0c4d20101a4d"},"at":{"$am":"d","v":1577934245678},"gone":{"$am":"u"},"n":{"$am":"n","v":"NaN"},"big":{"$am":"x","k":"Long","v":"9007199254740993"},"own":{"$am":"w","v":{"$am":"d","v":{"$am":"u"},"k":[{"$am":"u"},1.5e-7,"a\"b"]}},"bytes":{"$am":"b","v":"AQL/"}},[],{}]"#).expect("as text");
        assert_eq!(rows, 3);
        assert_eq!(
            String::from_utf8_lossy(&text),
            r#"[{"_id":"608ea15e890e0c4d20101a4d","at":"2020-01-02T03:04:05.678Z","n":null,"big":"9007199254740993","own":{"$am":"d","k":[null,1.5e-7,"a\"b"]},"bytes":{"type":"Buffer","data":[1,2,255]}},[],{}]"#
        );
    }

    /// Rows written straight from their bytes in the form of the runner ([`am_value::json::raw::Form::Tagged`]) are
    /// what this writes of the documents the driver reads the same bytes into.
    #[test]
    fn rows_written_from_their_bytes_are_the_ones_written_from_their_values() {
        use am_value::json::raw::{Form, write_document_as};
        use bson::RawDocumentBuf;

        let mut random = Random(0x2545_F491_4F6C_DD1D);
        let mut written_from_bytes = 0;
        for _ in 0..5000 {
            let row = document(&mut random, 0);
            let raw = RawDocumentBuf::try_from(&row).unwrap_or_default();
            let Ok(read) = Document::try_from(&raw) else { continue };
            let mut expected = Vec::new();
            write_document(&mut expected, &read);
            let mut out = b"[".to_vec();
            if write_document_as(&mut out, &raw, Form::Tagged) {
                written_from_bytes += 1;
                assert_eq!(String::from_utf8_lossy(&out[1..]), String::from_utf8_lossy(&expected), "{row:?}");
            } else {
                assert_eq!(out, b"[", "nothing is left behind : {row:?}");
            }
        }
        // Most documents are written from their bytes : the ones with `$am` somewhere are not.
        assert!(written_from_bytes > 3000, "{written_from_bytes}");
    }

    /// A runner which reads plain JSON is given rows written as JSON straight from their bytes
    /// ([`am_value::json::raw::Form::Json`]) : what a caller of the API of the table is given. They are what such a
    /// runner was given before, when the rows were written in the form of the runner of JavaScript, read back and
    /// written as JSON : but for an id of the kind UUID, which the form of the runner carries as bytes (the code was
    /// given their base64) and JSON as the text of the id, as a caller reads it.
    #[test]
    fn rows_written_as_json_from_their_bytes_are_what_a_plain_runner_reads() {
        use am_value::json::raw::{Form, write_document_as};
        use bson::RawDocumentBuf;

        fn has_uuid(value: &Bson) -> bool {
            match value {
                Bson::Binary(binary) => binary.subtype == BinarySubtype::Uuid && binary.bytes.len() == 16,
                Bson::Document(document) => document.values().any(has_uuid),
                Bson::Array(values) => values.iter().any(has_uuid),
                _ => false,
            }
        }
        let mut random = Random(0x9E37_79B9_7F4A_7C15);
        let (mut compared, mut with_uuid) = (0, 0);
        for _ in 0..5000 {
            let row = document(&mut random, 0);
            let raw = RawDocumentBuf::try_from(&row).unwrap_or_default();
            let Ok(values) = Document::try_from(&raw) else { continue };
            let (mut tagged, mut plain) = (Vec::new(), Vec::new());
            if !write_document_as(&mut tagged, &raw, Form::Tagged) || !write_document_as(&mut plain, &raw, Form::Json) {
                continue;
            }
            // As JSON is written of the values the driver reads the same bytes into.
            let mut of_values = Vec::new();
            am_value::json::write_document(&mut of_values, &values);
            assert_eq!(String::from_utf8_lossy(&plain), String::from_utf8_lossy(&of_values), "{row:?}");
            compared += 1;
            if has_uuid(&Bson::Document(values)) {
                with_uuid += 1;
                continue;
            }
            let read_back = read(am_value::json::parse(&String::from_utf8_lossy(&tagged)).unwrap_or(Bson::Null));
            let mut before = Vec::new();
            am_value::json::write_bson(&mut before, &read_back);
            assert_eq!(String::from_utf8_lossy(&plain), String::from_utf8_lossy(&before), "{row:?}");
        }
        // Rows which hold what JSON has no text for are left to the writer of values by one form or the other.
        assert!(compared > 1500 && with_uuid > 3, "{compared} {with_uuid}");
        // The id of the kind UUID : its text, where the form of the runner of JavaScript has its bytes.
        let row = bson::doc! { "id": Binary { subtype: BinarySubtype::Uuid, bytes: (0_u8..16).collect() } };
        let raw = RawDocumentBuf::try_from(&row).unwrap_or_default();
        let (mut tagged, mut plain) = (Vec::new(), Vec::new());
        assert!(write_document_as(&mut tagged, &raw, Form::Tagged) && write_document_as(&mut plain, &raw, Form::Json));
        assert_eq!(String::from_utf8_lossy(&plain), r#"{"id":"00010203-0405-0607-0809-0a0b0c0d0e0f"}"#);
        assert_eq!(String::from_utf8_lossy(&tagged), r#"{"id":{"$am":"b","v":"AAECAwQFBgcICQoLDA0ODw=="}}"#);
    }

    #[test]
    fn what_the_runner_writes_is_read() {
        let read_text = |text: &str| read(am_value::json::parse(text).unwrap_or(Bson::Null));
        // A date which is no moment, a whole number as a `BigInt`, an id which is none.
        assert_eq!(read_text(r#"{"$am":"d","v":null}"#), Bson::Null);
        assert_eq!(read_text(r#"{"$am":"i","v":"12345678901234567890"}"#), bson!("12345678901234567890"));
        assert_eq!(read_text(r#"{"$am":"i","v":"42"}"#), Bson::Int64(42));
        assert_eq!(read_text(r#"{"$am":"o","v":"nope"}"#), bson!("nope"));
        assert_eq!(read_text(r#"{"$am":"x","k":"Timestamp","v":"7"}"#), bson!("7"));
        assert_eq!(read_text(r#"[{"$am":"u"},{"a":{"$am":"n","v":"NaN"}}]"#).as_array().map(Vec::len), Some(2));
    }

    /// What the server writes of the values a list in the form of the runner stands for, when it reads the list whole
    /// : the JSON of what [`read`] makes of it, and how many items it holds.
    fn read_whole(tagged: &str) -> Option<(String, usize)> {
        let values = read(am_value::json::parse(tagged).ok()?);
        let items = values.as_array()?.len();
        Some((am_value::json::to_string(&values), items))
    }

    /// [`read_text`] of a list, which has to be what reading it whole gives when it gives anything.
    fn retext(tagged: &str) -> Option<String> {
        let (json, items) = read_text(tagged.as_bytes())?;
        let json = String::from_utf8(json).expect("JSON is text");
        assert_eq!(Some((json.clone(), items)), read_whole(tagged), "{tagged}");
        Some(json)
    }

    /// Whether an object somewhere in a value has a name which is an index of an array.
    fn has_index_name(value: &Bson) -> bool {
        match value {
            Bson::Document(object) => {
                object.iter().any(|(name, value)| am_value::json::array_index(name).is_some() || has_index_name(value))
            }
            Bson::Array(items) => items.iter().any(has_index_name),
            _ => false,
        }
    }

    #[test]
    fn a_list_of_the_runner_is_written_from_its_text_as_the_values_it_stands_for() {
        // Rows as the runner of JavaScript writes them : ids, dates (one before 1970, one after the year 9999, one a
        // date can not hold, one which is no moment), texts with what JSON escapes, numbers, `undefined`.
        let rows = concat!(
            r#"[{"_id":{"$am":"o","v":"60ae24c8c37cd955cc144162"},"name":"é \"q\" \\ \n\u0001\u001f😀","#,
            r#""dob":{"$am":"d","v":1577934245678},"before":{"$am":"d","v":-1},"far":{"$am":"d","v":253402300800000},"#,
            r#""gone":{"$am":"d","v":8640000000000001},"never":{"$am":"d","v":null},"n":1.5,"big":1e+21,"#,
            r#""small":1.5e-7,"whole":123456789012,"none":{"$am":"u"},"list":[1,{"$am":"u"},null,true,false,[]],"#,
            r#""o":{}},null,"text",-7,0]"#
        );
        assert_eq!(
            retext(rows).as_deref(),
            Some(concat!(
                r#"[{"_id":"60ae24c8c37cd955cc144162","name":"é \"q\" \\ \n\u0001\u001f😀","#,
                r#""dob":"2020-01-02T03:04:05.678Z","before":"1969-12-31T23:59:59.999Z","#,
                r#""far":"+010000-01-01T00:00:00.000Z","gone":null,"never":null,"n":1.5,"big":1e+21,"small":1.5e-7,"#,
                r#""whole":123456789012,"list":[1,null,null,true,false,[]],"o":{}},null,"text",-7,0]"#
            ))
        );
        assert_eq!(read_text(rows.as_bytes()).map(|(_, items)| items), Some(5));
        // Every value of the runner, as the server reads it.
        for (tagged, written) in [
            (
                r#"[{"$am":"o","v":"60AE24C8C37CD955CC144162"},{"$am":"o","v":"nope"}]"#,
                r#"["60ae24c8c37cd955cc144162","nope"]"#,
            ),
            (r#"[{"$am":"n","v":"NaN"},{"$am":"n","v":"-Infinity"},{"$am":"n","v":"other"}]"#, "[null,null,null]"),
            (r#"[{"$am":"b","v":"AQL/"},{"$am":"b","v":""},{"$am":"b","v":"no base64"}]"#, r#"["AQL/","",null]"#),
            (
                r#"[{"$am":"i","v":"42"},{"$am":"i","v":"9007199254740993"},{"$am":"i","v":"12345678901234567890"}]"#,
                r#"[42,{"high":2097152,"low":1,"unsigned":false},"12345678901234567890"]"#,
            ),
            (
                r#"[{"$am":"x","k":"Long","v":"-9007199254740993"},{"$am":"x","k":"Long","v":"x"},{"$am":"x","k":"Timestamp","v":"7"}]"#,
                r#"[{"high":-2097153,"low":-1,"unsigned":false},"x","7"]"#,
            ),
            (r#"[{"$am":"w","v":{"$am":"d","v":{"$am":"u"},"k":[{"$am":"u"},1]}}]"#, r#"[{"$am":"d","k":[null,1]}]"#),
            // Numbers no runner of JavaScript writes are written as the server writes the number it reads.
            ("[1.0,1e2,-0,1E+2,0.5e1,1e400,-1e400]", "[1,100,0,100,5,null,null]"),
            // Names which are indexes of an array, where the reader puts them : first, in their order.
            (r#"[{"0":1,"2":2,"10":3,"a":4}]"#, r#"[{"0":1,"2":2,"10":3,"a":4}]"#),
            // One name in objects inside each other, a character JSON does not escape, nothing.
            (r#"[{"a":{"a":{"a":1}}}]"#, r#"[{"a":{"a":{"a":1}}}]"#),
            ("[\"a\u{7f}b\"]", "[\"a\u{7f}b\"]"),
            ("[]", "[]"),
        ] {
            assert_eq!(retext(tagged).as_deref(), Some(written), "{tagged}");
        }
        assert!(retext(r#"[{"$am":"x","k":"Decimal128","v":"1.50"},{"$am":"x","k":"Decimal128","v":"no"}]"#).is_some());
        let deep = |depth: usize| format!("{}1{}", "[".repeat(depth), "]".repeat(depth));
        assert!(retext(&deep(HANDED_DEPTH)).is_some());

        // What is not sure to be written so is left to the values : it is read whole.
        for tagged in [
            // Not written the way `JSON.stringify` writes.
            "[1, 2]",
            r#"[{"a":1} ]"#,
            r#"["\/"]"#,
            r#"["\u0041"]"#,
            r#"["\u001F"]"#,
            r#"["\u0008"]"#,
            r#"["\u007f"]"#,
            // Half of a pair of UTF-16, which the reader refuses, and a whole pair.
            r#"["\ud800"]"#,
            r#"["\ud83d\ude00"]"#,
            "[\"a\u{1}b\"]",
            // Names which are read otherwise than they stand.
            r#"[{"a":1,"a":2}]"#,
            r#"[{"a":1,"b":{"a":1},"a":2}]"#,
            r#"[{"a":1,"0":2}]"#,
            r#"[{"1":1,"0":2}]"#,
            r#"[{"0":1,"0":2}]"#,
            r#"[{"a\"b":1}]"#,
            r#"[{"a\u0001":1}]"#,
            // `$am` where no value of the runner is, and values of the runner this does not read or which are no such
            // value.
            r#"[{"$am":5}]"#,
            r#"[{"a":1,"$am":"d","v":5}]"#,
            r#"[{"$am":"q","v":1}]"#,
            r#"[{"$am":"dd","v":1}]"#,
            r#"[{"$am":"r","v":["a","g"]}]"#,
            r#"[{"$am":"d","v":5,"x":1}]"#,
            r#"[{"$am":"d"}]"#,
            r#"[{"$am":"u","v":1}]"#,
            r#"[{"$am":"d","v":"5"}]"#,
            r#"[{"$am":"w","v":5}]"#,
            r#"[{"$am":"o","v":"a\"b"}]"#,
            r#"[{"$am":"x","k":"Long","v":"1\n"}]"#,
            r#"[{"$am":"x","v":"7"}]"#,
            // Numbers which are none.
            "[01]",
            "[1.]",
            "[-]",
            "[1e]",
            "[+1]",
            "[.5]",
            // What is no list of JSON, or not only one.
            "{}",
            "5",
            "[1,2]x",
            "[1][2]",
            "[1,,2]",
            "[",
            "",
            r#"[{"a":1,}]"#,
            r#"[{"a"}]"#,
        ] {
            assert_eq!(read_text(tagged.as_bytes()), None, "{tagged}");
        }
        assert_eq!(read_text(&deep(2 * HANDED_DEPTH).into_bytes()), None);
        assert_eq!(read_text(b"[\"\xff\"]"), None);
        assert_eq!(read_text(b"[\"a\xc3\"]"), None);
    }

    /// Whatever values are written in the form of the runner, a list of them written from its text is what the server
    /// writes once it read them : and only what has names which are indexes of an array may be left to the values.
    #[test]
    fn values_of_every_kind_written_from_their_text_are_the_values_written() {
        let mut random = Random(0xD1B5_4A32_D192_ED03);
        let (mut as_text, mut whole) = (0, 0);
        for round in 0..6000 {
            let rows: Vec<Bson> = (0..random.below(5))
                .map(|_| {
                    if random.below(8) == 0 { value(&mut random, 0) } else { Bson::Document(document(&mut random, 0)) }
                })
                .collect();
            let rows = Bson::Array(rows);
            let tagged = written(&rows);
            match retext(&tagged) {
                Some(_) => as_text += 1,
                None => {
                    assert!(has_index_name(&rows), "round {round} : {tagged}");
                    whole += 1;
                }
            }
        }
        assert!(as_text > 2000 && whole > 1000, "{as_text} as text, {whole} whole");
    }
}
