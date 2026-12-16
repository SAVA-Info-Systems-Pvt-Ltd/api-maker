//! Writing documents as JSON straight from their BSON bytes, as a database sends them : no value is made of them
//! on the way, so a list of rows costs no allocation but the text itself.
//!
//! The text is the one [`super::write_document`] writes for the document the same bytes are read into, byte for
//! byte. Only what is common is written here : numbers, texts, booleans, `null`, ids, dates, documents, lists
//! and binary data of the generic and UUID kinds. A document which holds anything else, a name twice, or a name
//! which is an index of an array (JavaScript lists those first) is not written : [`write_document`] says so, and
//! the caller reads that document into a value the way it always did and writes that.
//!
//! The same bytes can be written in the form the runners of the code of the accounts read ([`Form::Tagged`]) :
//! what JSON has no text for is an object with the one key `$am` there, as `am_sandbox::value` writes it.

use bson::raw::RawDocument;
use bson::spec::BinarySubtype;

use super::write::{array_index, write_binary, write_date, write_f64, write_i64, write_object_id, write_string};

/// The depth of documents in documents this writes, at most : what is deeper is left to the caller.
const MAX_DEPTH: usize = 100;

/// The form documents are written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// The JSON `JSON.stringify` writes of what the drivers of Node.js give.
    Json,
    /// The JSON the runners of code read : `undefined`, ids, dates, bytes, numbers JSON has no text for and whole
    /// numbers past 2^53 are objects with the one key `$am` (`{"$am":"d","v":1577934245678}`).
    Tagged,
}

/// The largest whole number JavaScript counts exactly : 2^53.
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_992;

/// Appends `document` as a JSON object, and says whether it did. When it did not, `out` is as it was.
#[must_use]
pub fn write_document(out: &mut Vec<u8>, document: &RawDocument) -> bool {
    write_document_as(out, document, Form::Json)
}

/// [`write_document`] in a form of JSON.
#[must_use]
pub fn write_document_as(out: &mut Vec<u8>, document: &RawDocument, form: Form) -> bool {
    let mark = out.len();
    if write_object(out, document.as_bytes(), 0, false, form).is_some() {
        true
    } else {
        out.truncate(mark);
        false
    }
}

/// Reads what the bytes hold, from the start, and never past their end.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Option<u8> {
        let byte = *self.bytes.get(self.at)?;
        self.at += 1;
        Some(byte)
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(count)?;
        let taken = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(taken)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    fn i32(&mut self) -> Option<i32> {
        self.array().map(i32::from_le_bytes)
    }

    fn i64(&mut self) -> Option<i64> {
        self.array().map(i64::from_le_bytes)
    }

    /// A name : UTF-8 up to a zero byte.
    fn name(&mut self) -> Option<&'a str> {
        let rest = self.bytes.get(self.at..)?;
        let length = rest.iter().position(|byte| *byte == 0)?;
        let name = std::str::from_utf8(&rest[..length]).ok()?;
        self.at += length + 1;
        Some(name)
    }

    /// A text : its length with the zero byte which ends it, its UTF-8, that zero byte.
    fn text(&mut self) -> Option<&'a str> {
        let length = usize::try_from(self.i32()?).ok()?.checked_sub(1)?;
        let text = self.take(length)?;
        (self.byte()? == 0).then_some(())?;
        std::str::from_utf8(text).ok()
    }

    /// The bytes of a document inside this one, its length and the zero byte which ends it included.
    fn document(&mut self) -> Option<&'a [u8]> {
        let length =
            usize::try_from(i32::from_le_bytes(self.bytes.get(self.at..self.at.checked_add(4)?)?.try_into().ok()?))
                .ok()?;
        self.take(length)
    }
}

/// Writes a document (or a list : `as_list`) from its bytes. `None` for what this does not write.
fn write_object(out: &mut Vec<u8>, bytes: &[u8], depth: usize, as_list: bool, form: Form) -> Option<()> {
    if depth > MAX_DEPTH {
        return None;
    }
    let mut reader = Reader { bytes, at: 0 };
    let length = usize::try_from(reader.i32()?).ok()?;
    // A document is its length, its elements and a zero byte, and is exactly as long as it says.
    if length != bytes.len() || length < 5 || bytes[length - 1] != 0 {
        return None;
    }
    let body_end = length - 1;
    out.push(if as_list { b'[' } else { b'{' });
    let mut names = Names::default();
    let mut first = true;
    while reader.at < body_end {
        let kind = reader.byte()?;
        let name = reader.name()?;
        // A tagged object which has the name `$am` itself is wrapped : that is left to the caller.
        if !as_list && (!names.add(name, form) || (form == Form::Tagged && name == "$am")) {
            return None;
        }
        // `undefined` is no part of an object, and `null` in a list. Tagged, it is a value of its own.
        if kind == 0x06 && form == Form::Json {
            if as_list {
                if !std::mem::take(&mut first) {
                    out.push(b',');
                }
                out.extend_from_slice(b"null");
            }
            continue;
        }
        if !std::mem::take(&mut first) {
            out.push(b',');
        }
        if !as_list {
            write_string(out, name);
            out.push(b':');
        }
        write_value(out, &mut reader, kind, depth, form)?;
    }
    (reader.at == body_end).then_some(())?;
    out.push(if as_list { b']' } else { b'}' });
    Some(())
}

/// Writes the value of an element of this kind, which the reader is at.
fn write_value(out: &mut Vec<u8>, reader: &mut Reader<'_>, kind: u8, depth: usize, form: Form) -> Option<()> {
    let tagged = form == Form::Tagged;
    match kind {
        0x01 => {
            let number = f64::from_le_bytes(reader.array()?);
            if tagged && !number.is_finite() {
                let text = if number.is_nan() {
                    "NaN"
                } else if number > 0.0 {
                    "Infinity"
                } else {
                    "-Infinity"
                };
                out.extend_from_slice(br#"{"$am":"n","v":"#);
                write_string(out, text);
                out.push(b'}');
            } else {
                write_f64(out, number);
            }
        }
        0x02 => write_string(out, reader.text()?),
        0x03 => write_object(out, reader.document()?, depth + 1, false, form)?,
        0x04 => write_object(out, reader.document()?, depth + 1, true, form)?,
        0x05 => {
            let length = usize::try_from(reader.i32()?).ok()?;
            let subtype = BinarySubtype::from(reader.byte()?);
            // Binary data of the other kinds is read the way the caller reads it.
            if !matches!(subtype, BinarySubtype::Generic | BinarySubtype::Uuid) {
                return None;
            }
            let bytes = reader.take(length)?;
            if tagged {
                out.extend_from_slice(br#"{"$am":"b","v":"#);
                write_binary(out, BinarySubtype::Generic, bytes);
                out.push(b'}');
            } else {
                write_binary(out, subtype, bytes);
            }
        }
        0x06 => out.extend_from_slice(br#"{"$am":"u"}"#),
        0x07 => {
            if tagged {
                out.extend_from_slice(br#"{"$am":"o","v":"#);
                write_object_id(out, reader.array()?);
                out.push(b'}');
            } else {
                write_object_id(out, reader.array()?);
            }
        }
        0x08 => match reader.byte()? {
            0 => out.extend_from_slice(b"false"),
            1 => out.extend_from_slice(b"true"),
            _ => return None,
        },
        0x09 => {
            let millis = reader.i64()?;
            if tagged {
                out.extend_from_slice(br#"{"$am":"d","v":"#);
                out.extend_from_slice(itoa::Buffer::new().format(millis).as_bytes());
                out.push(b'}');
            } else {
                write_date(out, millis);
            }
        }
        0x0A => out.extend_from_slice(b"null"),
        0x10 => out.extend_from_slice(itoa::Buffer::new().format(reader.i32()?).as_bytes()),
        0x12 => {
            let number = reader.i64()?;
            if !tagged {
                write_i64(out, number);
            } else if number.unsigned_abs() <= MAX_SAFE_INTEGER {
                out.extend_from_slice(itoa::Buffer::new().format(number).as_bytes());
            } else {
                // The driver of Node.js hands such a number over as a `Long` : the runner gets its digits.
                out.extend_from_slice(br#"{"$am":"x","k":"Long","v":""#);
                out.extend_from_slice(itoa::Buffer::new().format(number).as_bytes());
                out.extend_from_slice(br#""}"#);
            }
        }
        // Decimals, timestamps, expressions, code, symbols, keys and pointers : read the way the caller reads
        // them.
        _ => return None,
    }
    Some(())
}

/// The names of a document seen so far : each there once, none an index of an array.
#[derive(Default)]
struct Names<'a> {
    /// Rows have a few names : comparing each with the ones before it is cheaper than hashing them.
    few: [&'a str; FEW_NAMES],
    count: usize,
    /// A document with many names is checked with a set.
    many: Option<std::collections::HashSet<&'a str>>,
}

/// The names a document can have before they are checked with a set.
const FEW_NAMES: usize = 32;

impl<'a> Names<'a> {
    /// Notes a name, and says whether it may be written. JavaScript lists the names which are indexes of an array
    /// first : JSON written for it can not have them in the order of the bytes. Tagged JSON is written in the order
    /// of the document the driver reads the bytes into, which is the order of the bytes.
    fn add(&mut self, name: &'a str, form: Form) -> bool {
        if form == Form::Json && array_index(name).is_some() {
            return false;
        }
        if let Some(seen) = self.many.as_mut() {
            return seen.insert(name);
        }
        if self.few[..self.count].contains(&name) {
            return false;
        }
        if self.count == FEW_NAMES {
            let mut seen: std::collections::HashSet<&'a str> = self.few.iter().copied().collect();
            seen.insert(name);
            self.many = Some(seen);
            return true;
        }
        self.few[self.count] = name;
        self.count += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use bson::raw::RawDocument;
    use bson::spec::BinarySubtype;
    use bson::{Binary, Bson, DateTime, Decimal128, Document, RawDocumentBuf, Timestamp, doc, oid::ObjectId};

    use super::*;

    /// What the writer of values gives for the document the bytes are read into.
    fn expected(document: &Document) -> Vec<u8> {
        let mut out = Vec::new();
        super::super::write_document(&mut out, document);
        out
    }

    fn written(document: &Document) -> Option<Vec<u8>> {
        let raw = RawDocumentBuf::try_from(document).expect("a document");
        let mut out = Vec::new();
        write_document(&mut out, &raw).then_some(out)
    }

    #[test]
    fn rows_are_written_as_the_writer_of_values_writes_them() {
        let id = ObjectId::parse_str("60ae2488c37cd955cc144161").expect("an id");
        let rows = [
            doc! {
                "_id": id, "customer_id": 2, "first_name": "NICK", "last_name": "WAHLBERG", "phone": 1_123_456_789_i64,
                "last_update": DateTime::from_millis(1_139_978_040_330), "pincode": 111_111, "shipping_id": 2,
                "dob": DateTime::from_millis(1_667_100_303_000), "country": "India",
            },
            doc! {
                "text": "quote \" backslash \\ new line \n tab \t control \u{1} unicode é 😀 \u{2028}",
                "empty": "", "zero": 0.0, "negative zero": -0.0, "half": 0.5, "big": 1e21, "small": 1e-7,
                "nan": f64::NAN, "infinity": f64::INFINITY, "max": i64::MAX, "min": i64::MIN, "safe": 9_007_199_254_740_992_i64,
                "int min": i32::MIN, "true": true, "false": false, "null": Bson::Null, "undefined": Bson::Undefined,
                "old date": DateTime::from_millis(-62_198_755_200_000), "far date": DateTime::from_millis(8_640_000_000_000_001),
            },
            doc! {
                "nested": { "a": { "b": [1, "two", { "c": Bson::Undefined, "d": [Bson::Undefined, Bson::Null] }] } },
                "list": [[], {}, [[1]], 2.5],
                "bytes": Binary { subtype: BinarySubtype::Generic, bytes: vec![0, 1, 2, 250, 251, 252, 253] },
                "uuid": Binary { subtype: BinarySubtype::Uuid, bytes: (0..16).collect() },
                "short uuid": Binary { subtype: BinarySubtype::Uuid, bytes: vec![1, 2, 3] },
                "empty bytes": Binary { subtype: BinarySubtype::Generic, bytes: Vec::new() },
                "only undefined": { "x": Bson::Undefined },
            },
            doc! {},
            doc! { "x": Bson::Undefined, "y": 1 },
            doc! { "01": 1, "4294967295": 2, "-1": 3, "1.5": 4, "1e3": 5 },
        ];
        for row in &rows {
            assert_eq!(written(row).as_deref(), Some(expected(row).as_slice()), "{row:?}");
        }
    }

    #[test]
    fn what_is_rare_is_left_to_the_caller() {
        let rare = [
            doc! { "decimal": Decimal128::from_bytes([1; 16]) },
            doc! { "timestamp": Timestamp { time: 1, increment: 2 } },
            doc! { "deep": { "deeper": [{ "decimal": Decimal128::from_bytes([0; 16]) }] } },
            doc! { "regex": bson::Regex { pattern: "a".to_owned().try_into().expect("a pattern"), options: "i".to_owned().try_into().expect("options") } },
            doc! { "code": Bson::JavaScriptCode("x".into()) },
            doc! { "symbol": Bson::Symbol("s".into()) },
            doc! { "min": Bson::MinKey },
            doc! { "max": Bson::MaxKey },
            doc! { "old binary": Binary { subtype: BinarySubtype::BinaryOld, bytes: vec![1] } },
            doc! { "md5": Binary { subtype: BinarySubtype::Md5, bytes: vec![1] } },
            // A name which is an index of an array comes first in JavaScript.
            doc! { "a": 1, "0": 2 },
            doc! { "list of rows": [{ "7": 1 }] },
        ];
        for row in &rare {
            let raw = RawDocumentBuf::try_from(row).expect("a document");
            let mut out = b"before".to_vec();
            assert!(!write_document(&mut out, &raw), "{row:?}");
            assert_eq!(out, b"before", "nothing is left behind : {row:?}");
        }
    }

    #[test]
    fn a_name_which_is_there_twice_is_left_to_the_caller() {
        // Built by hand : a document of values can not hold a name twice.
        let mut raw = RawDocumentBuf::new();
        raw.append(bson::raw::cstr!("a"), 1);
        raw.append(bson::raw::cstr!("b"), 2);
        raw.append(bson::raw::cstr!("a"), 3);
        let mut out = Vec::new();
        assert!(!write_document(&mut out, &raw));
        assert!(out.is_empty());
        // In a document inside the row too.
        let mut inner = RawDocumentBuf::new();
        inner.append(bson::raw::cstr!("x"), 1);
        inner.append(bson::raw::cstr!("x"), 2);
        let mut row = RawDocumentBuf::new();
        row.append(bson::raw::cstr!("inner"), inner);
        assert!(!write_document(&mut out, &row));
        assert!(out.is_empty());
    }

    #[test]
    fn wide_documents_are_checked_for_names_which_are_there_twice() {
        let mut row = Document::new();
        for position in 0..40 {
            row.insert(format!("column_{position}"), position);
        }
        assert_eq!(written(&row).as_deref(), Some(expected(&row).as_slice()));
        let mut raw = RawDocumentBuf::try_from(&row).expect("a document");
        raw.append(bson::raw::cstr!("column_35"), 1);
        let mut out = Vec::new();
        assert!(!write_document(&mut out, &raw));
        assert!(out.is_empty());
    }

    #[test]
    fn bytes_which_are_no_document_are_left_to_the_caller() {
        let good =
            RawDocumentBuf::try_from(&doc! { "a": "text", "b": true, "c": { "d": [1, 2] } }).expect("a document");
        let bytes = good.as_bytes().to_vec();
        let mut broken: Vec<Vec<u8>> = Vec::new();
        // Cut anywhere, with the length it said.
        for end in 0..bytes.len() {
            let mut cut = bytes[..end].to_vec();
            cut.extend(std::iter::repeat_n(0, bytes.len() - end));
            broken.push(cut);
        }
        // Every byte changed in turn to what makes it wrong.
        for position in 0..bytes.len() {
            for value in [0x00, 0x02, 0x7f, 0xff] {
                let mut changed = bytes.clone();
                changed[position] = value;
                broken.push(changed);
            }
        }
        for bytes in broken {
            let Ok(raw) = RawDocument::from_bytes(&bytes) else { continue };
            let mut out = b"before".to_vec();
            let wrote = write_document(&mut out, raw);
            // Whatever it wrote is what the document the driver reads the bytes into gives; when the driver
            // can not read them, nothing was written.
            match bson::deserialize_from_slice::<Document>(&bytes) {
                Ok(document) if wrote => {
                    let mut expected_out = b"before".to_vec();
                    super::super::write_document(&mut expected_out, &document);
                    assert_eq!(out, expected_out);
                }
                _ => {
                    assert!(!wrote || bson::deserialize_from_slice::<Document>(&bytes).is_ok());
                    if !wrote {
                        assert_eq!(out, b"before");
                    }
                }
            }
        }
    }

    #[test]
    fn many_documents_made_at_random_are_written_as_the_driver_reads_them() {
        // A small generator of numbers, the same every run.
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
        fn value(random: &mut Random, depth: u32) -> Bson {
            let texts = ["", "a", "Ä€ ok", "\"q\"", "line\nbreak", "😀", "\u{0}inside", "tab\t", "\u{7f}\u{1f}"];
            match random.below(if depth > 3 { 10 } else { 13 }) {
                0 => Bson::Double(f64::from_bits(random.next())),
                1 => Bson::Double((random.below(2_000_001) as f64 - 1_000_000.0) / 8.0),
                2 => Bson::String(texts[random.below(texts.len() as u64) as usize].to_owned()),
                3 => Bson::Boolean(random.below(2) == 1),
                4 => Bson::Null,
                5 => Bson::Undefined,
                6 => Bson::Int32(random.next() as i32),
                7 => Bson::Int64(random.next() as i64 >> random.below(64)),
                8 => Bson::ObjectId(ObjectId::from_bytes(
                    random.next().to_le_bytes().repeat(2)[..12].try_into().expect("12 bytes"),
                )),
                9 => Bson::DateTime(DateTime::from_millis(random.next() as i64 >> random.below(64))),
                10 => Bson::Document(document(random, depth + 1)),
                11 => Bson::Array((0..random.below(5)).map(|_| value(random, depth + 1)).collect()),
                _ => Bson::Binary(Binary {
                    subtype: if random.below(2) == 0 { BinarySubtype::Generic } else { BinarySubtype::Uuid },
                    bytes: (0..random.below(20)).map(|_| random.next() as u8).collect(),
                }),
            }
        }
        fn document(random: &mut Random, depth: u32) -> Document {
            let mut document = Document::new();
            for position in 0..random.below(12) {
                let name = match random.below(6) {
                    0 => format!("{position}"),
                    1 => format!("n{position} é"),
                    _ => format!("field_{position}"),
                };
                document.insert(name, value(random, depth));
            }
            document
        }
        let mut random = Random(0x9E37_79B9_7F4A_7C15);
        let mut written_here = 0;
        for _ in 0..5000 {
            let row = document(&mut random, 0);
            let raw = RawDocumentBuf::try_from(&row).expect("a document");
            let read = bson::deserialize_from_slice::<Document>(raw.as_bytes()).expect("the driver reads it");
            let mut out = Vec::new();
            if write_document(&mut out, &raw) {
                written_here += 1;
                assert_eq!(out, expected(&read), "{row:?}");
            } else {
                assert!(out.is_empty());
            }
        }
        // Most documents are written here : the ones with a name which is an index of an array are not.
        assert!(written_here > 1500, "{written_here}");
    }

    #[test]
    fn documents_deeper_than_the_limit_are_left_to_the_caller() {
        let mut row = doc! { "leaf": 1 };
        for _ in 0..=MAX_DEPTH {
            row = doc! { "d": row };
        }
        let raw = RawDocumentBuf::try_from(&row).expect("a document");
        let mut out = Vec::new();
        assert!(!write_document(&mut out, &raw));
        let mut row = doc! { "leaf": 1 };
        for _ in 0..MAX_DEPTH {
            row = doc! { "d": row };
        }
        assert_eq!(written(&row).as_deref(), Some(expected(&row).as_slice()));
    }
}
